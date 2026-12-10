//! round82 시험(작업 2026-12-10-demo-live)이 함께 쓰는 발판: 시계 · 날짜 · "실제" 주소 자리의 로컬 가짜 서버 ·
//! 실행 파일의 체험판(`--demo`) 조립으로 띄우기 · 이벤트 읽기 · HTTP. round26의 발판을 본떴고(그 폴더는 고치지
//! 않는다), 가짜 AI의 뜸을 0으로 줄이고 지켜볼 종목을 셋으로 늘렸다.
//!
//! 서버는 임시 보관 폴더 · `127.0.0.1:0`으로 띄운다. 바깥 주소는 모두 로컬 가짜 서버(무엇을 물어도 503)다.
//! 체험 시세는 [`price_inha::DemoMarket`]으로 정한다(실제 증권사를 부르지 않는다).

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::{DateTime, FixedOffset, NaiveDate, TimeZone, Utc};
use pi_ai::AnthropicConfig;
use pi_data::{DataConfig, NaverNewsConfig};
use pi_market::{Clock, Symbol, TossConfig};
use pi_store::{Store, TradeId, TradeState};
use price_inha::{
    App, Crew, DayPlan, DemoMarket, Discussed, RunAssembly, Settings, TEMPLATE_ADJUST_PATH,
    TEMPLATE_PATH, Upstreams, run_assembly, save_watchlist,
};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use tempfile::TempDir;
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, ResponseTemplate};

/// 한 걸음을 기다리는 가장 긴 시간.
pub const STEP: Duration = Duration::from_secs(30);
/// 지켜볼 종목들(보관 폴더에 저장한다). 삼성전자.
pub const SAMSUNG: &str = "005930";
/// SK하이닉스.
pub const HYNIX: &str = "000660";
/// NAVER.
pub const NAVER: &str = "035420";
/// 체험판 글에 나오면 안 되는 말.
pub const BANNED: [&str; 3] = ["시연", "가짜", "실제가 아닙니다"];

// ───────────── 시계 · 날짜 ─────────────

/// 시험이 정하는 시계. 자는 것은 짧게만 잔다.
pub struct TestClock(AtomicI64);

impl TestClock {
    fn at(time: DateTime<Utc>) -> Arc<Self> {
        Arc::new(Self(AtomicI64::new(time.timestamp_millis())))
    }

    fn set(&self, time: DateTime<Utc>) {
        self.0.store(time.timestamp_millis(), Ordering::SeqCst);
    }

    fn read(&self) -> DateTime<Utc> {
        Utc.timestamp_millis_opt(self.0.load(Ordering::SeqCst))
            .unwrap()
    }
}

#[async_trait]
impl Clock for TestClock {
    fn now(&self) -> DateTime<Utc> {
        self.read()
    }

    async fn sleep(&self, duration: Duration) {
        tokio::time::sleep(duration.min(Duration::from_millis(10))).await;
    }
}

/// 2026-11-17 화요일부터 센 날(0이면 화요일).
pub fn day(n: i64) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, 17).unwrap() + chrono::Duration::days(n)
}

/// 그 날의 한국 시각.
pub fn kst(date: NaiveDate, hour: u32, minute: u32) -> DateTime<Utc> {
    FixedOffset::east_opt(9 * 3600)
        .unwrap()
        .from_local_datetime(&date.and_hms_opt(hour, minute, 0).unwrap())
        .unwrap()
        .with_timezone(&Utc)
}

// ───────────── "실제" 주소 자리의 가짜 서버 ─────────────

async fn refusing_server() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    server
}

/// 증권사 · AI · 자료 · 뉴스 주소 자리의 가짜 서버들.
pub struct Outside {
    /// 증권사 자리.
    pub broker: MockServer,
    /// AI 자리.
    pub ai: MockServer,
    /// 자료 자리.
    pub data: MockServer,
    /// 뉴스 자리.
    pub news: MockServer,
}

impl Outside {
    async fn start() -> Outside {
        Outside {
            broker: refusing_server().await,
            ai: refusing_server().await,
            data: refusing_server().await,
            news: refusing_server().await,
        }
    }
}

// ───────────── 보관 폴더 · 설정 · 조립 ─────────────

fn no_env(_name: &str) -> Option<String> {
    None
}

/// 설정: 임시 보관 폴더 · 빈 포트 · 짧은 시세 간격. `demo`면 `--demo`.
pub fn settings(home: &Path, demo: bool) -> Settings {
    let home = home.to_str().unwrap();
    let mut list = vec![
        "--home",
        home,
        "--port",
        "0",
        "--interval-ms",
        "20",
        "--retry-initial-ms",
        "20",
        "--retry-max-ms",
        "40",
    ];
    if demo {
        list.push("--demo");
    }
    let args: Vec<String> = list.iter().map(|s| (*s).to_string()).collect();
    Settings::parse(&args, &no_env, None).expect("설정을 읽어야 한다")
}

/// 실행 파일 조립에서 시계 · 바깥 주소 · CLI 찾는 자리 · 가짜 AI 뜸 · 공시 간격만 바꾼다.
fn bend(
    mut assembly: RunAssembly,
    clock: &Arc<TestClock>,
    outside: &Outside,
    every: Option<Duration>,
) -> RunAssembly {
    assembly.wiring.clock = Arc::clone(clock) as Arc<dyn Clock>;
    assembly.wiring.cli_locations = Vec::new();
    assembly.wiring.upstreams = Upstreams {
        toss: TossConfig {
            base_url: outside.broker.uri(),
            timeout: Duration::from_secs(3),
            token_failure_cooldown: Duration::ZERO,
            ..TossConfig::default()
        },
        anthropic: AnthropicConfig {
            base_url: outside.ai.uri(),
            timeout: Duration::from_secs(3),
            max_retries: 0,
            retry_base_delay: Duration::from_millis(1),
        },
    };
    if let Some(team) = assembly.launch.team.as_mut() {
        let data = outside.data.uri();
        team.data = DataConfig::new(data.clone(), data.clone(), data);
        team.data.timeout = Duration::from_secs(3);
        team.news = NaverNewsConfig::new(outside.news.uri()).with_timeout(Duration::from_secs(3));
    }
    assembly.demo_ai_pause = Duration::ZERO;
    if let Some(short) = every {
        assembly.demo.disclosure_every = assembly.demo.disclosure_every.map(|_| short);
    }
    assembly
}

/// 띄울 모양.
pub struct Plan {
    demo: bool,
    every: Option<Duration>,
}

impl Plan {
    /// 실행 파일의 `--demo` 조립(공시 간격은 조립 그대로).
    pub fn demo() -> Plan {
        Plan {
            demo: true,
            every: None,
        }
    }

    /// 실행 파일의 실제판(체험판 아님) 조립.
    pub fn live() -> Plan {
        Plan {
            demo: false,
            every: None,
        }
    }

    /// 체험판 공시 간격을 줄인다(시계 기준).
    pub fn every(self, short: Duration) -> Plan {
        Plan {
            every: Some(short),
            ..self
        }
    }

    /// 그 시각에 띄운다.
    pub async fn start(self, at: DateTime<Utc>) -> Bench {
        let dir = tempfile::tempdir().unwrap();
        save_watchlist(
            dir.path(),
            &[Symbol::new(SAMSUNG), Symbol::new(HYNIX), Symbol::new(NAVER)],
        )
        .unwrap();
        let clock = TestClock::at(at);
        let outside = Outside::start().await;
        let settings = settings(dir.path(), self.demo);
        let assembly = bend(run_assembly(&settings, None), &clock, &outside, self.every);
        let app = tokio::time::timeout(STEP, App::launch_run(settings, assembly))
            .await
            .expect("서버가 시간 안에 떠야 한다")
            .expect("서버가 떠야 한다");
        Bench {
            _dir: dir,
            clock,
            app,
            outside,
        }
    }
}

/// 떠 있는 서버 하나와 그 보관 폴더 · 시계 · 가짜 서버들.
pub struct Bench {
    _dir: TempDir,
    clock: Arc<TestClock>,
    /// 띄운 앱.
    pub app: App,
    /// 바깥 주소 자리의 가짜 서버들.
    pub outside: Outside,
}

impl Bench {
    /// 끈다.
    pub async fn close(self) {
        tokio::time::timeout(STEP, self.app.shutdown())
            .await
            .expect("시간 안에 꺼져야 한다")
            .expect("끄기가 성공해야 한다");
    }

    /// 저장소.
    pub fn store(&self) -> Store {
        self.app.store()
    }

    /// 투자 팀.
    pub fn crew(&self) -> Arc<Crew> {
        self.app.crew().expect("실행 파일 조립은 팀을 잇는다")
    }

    /// 연 주소.
    pub fn addr(&self) -> SocketAddr {
        self.app.local_addr()
    }

    /// 시계를 그 시각으로 옮긴다.
    pub fn set(&self, at: DateTime<Utc>) {
        self.clock.set(at);
    }

    /// 체험 시세 손잡이.
    pub fn market(&self) -> DemoMarket {
        self.app.demo_market().expect("체험판은 체험 시세를 쓴다")
    }

    /// 그 종목의 체험 시세를 그 값(원)으로 정하고, 시계를 1초씩 두 번 옮기며 시세 흐름(20ms 간격)이 그 값을
    /// 받게 한다(모의 체결은 시각이 앞선 시세가 와야 일어난다).
    pub async fn price(&self, symbol: &str, won: i64) {
        self.market().set_price(symbol, Decimal::from(won));
        tokio::time::sleep(Duration::from_millis(200)).await;
        self.pass(1).await;
        self.pass(1).await;
    }

    /// 시계를 `seconds`초 옮기고 시세 흐름이 몇 번 받을 만큼 기다린다.
    pub async fn pass(&self, seconds: i64) {
        self.clock
            .set(self.clock.read() + chrono::Duration::seconds(seconds));
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    /// 가짜 AI가 받은 글들(마지막 사용자 글).
    pub fn prompts(&self) -> Vec<String> {
        self.crew().demo_ai().expect("체험판이다").prompts()
    }

    /// 매매하기 좋게 만든다: 스윙 템플릿을 고르고 종목 비중 10%로 맞춘 뒤 오늘 매매하기로 한다.
    pub async fn ready(&self) {
        let reply = post(self.addr(), TEMPLATE_PATH, &json!({"style": "swing"})).await;
        assert_eq!(reply.status, 200, "템플릿을 골라야 한다: {}", reply.body);
        let id = reply.body["id"].as_i64().expect("템플릿 번호");
        let body = json!({"id": id, "changes": {"symbol_weight_pct": "10"}});
        let reply = post(self.addr(), TEMPLATE_ADJUST_PATH, &body).await;
        assert_eq!(reply.status, 200, "상한 안의 값은 저장된다: {}", reply.body);
        self.app
            .trading()
            .decide_day(DayPlan::Trade)
            .expect("매매하기로 정할 수 있다");
    }

    /// 그 종목을 논의한다(팀의 공개 논의 길).
    pub async fn discuss(&self, symbol: &str, topic: &str) -> Discussed {
        tokio::time::timeout(STEP, self.crew().discuss(symbol, topic))
            .await
            .expect("논의가 시간 안에 끝나야 한다")
            .expect("논의가 오류 없이 끝나야 한다")
    }
}

// ───────────── 매매 ─────────────

/// 모의계좌의 원화 총자산.
pub async fn equity(bench: &Bench) -> Decimal {
    let reply = get(bench.addr(), price_inha::ACCOUNT_PATH).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let total = reply.body["equity"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|row| row["currency"] == "KRW")
        .and_then(|row| row["total"].as_str())
        .unwrap_or_else(|| panic!("원화 총자산: {}", reply.body))
        .to_string();
    total.parse().unwrap()
}

/// 그 매매의 상태.
pub fn state(bench: &Bench, trade: TradeId) -> TradeState {
    bench.store().get_trade(trade).unwrap().state
}

/// 시계를 1초씩 옮기며 그 매매가 그 상태들 가운데 하나가 될 때까지 기다린다(가장 길게 30초).
pub async fn until(bench: &Bench, trade: TradeId, what: &str, states: &[TradeState]) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while !states.contains(&state(bench, trade)) {
        assert!(
            std::time::Instant::now() < deadline,
            "시간 안에 되지 않았다: {what} (지금 {:?})",
            state(bench, trade)
        );
        bench.pass(1).await;
    }
}

/// 그 매매가 보유중이 될 때까지 기다린다.
pub async fn held(bench: &Bench, trade: TradeId) {
    until(
        bench,
        trade,
        "산 매매가 보유중이 된다",
        &[TradeState::Holding],
    )
    .await;
}

/// 그 매매가 팔림(또는 복기됨)이 될 때까지 기다린다.
pub async fn sold(bench: &Bench, trade: TradeId) {
    let done = [TradeState::Sold, TradeState::Reviewed];
    until(bench, trade, "보유 매매가 팔린다", &done).await;
}

/// 삼성전자를 그 값에 사기로 정하고 보유중이 될 때까지 기다린다.
pub async fn buy(bench: &Bench, won: i64) -> TradeId {
    bench.price(SAMSUNG, won).await;
    let bought = bench
        .discuss(SAMSUNG, "새 공시: 삼성전자 영업실적 공시")
        .await;
    assert_eq!(
        bought.outcome.decision,
        pi_agent::Decision::Buy,
        "보유하지 않고 오른 종목은 산다"
    );
    held(bench, bought.trade).await;
    bought.trade
}

// ───────────── 기다리기 · 이벤트 ─────────────

/// 조건이 될 때까지 기다린다(가장 길게 [`STEP`]).
pub async fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + STEP;
    while !done() {
        assert!(Instant::now() < deadline, "시간 안에 되지 않았다: {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// 저장된 이벤트 가운데 그 종류인 것의 내용(번호 순서).
pub fn events(store: &Store, kind: &str) -> Vec<Value> {
    store
        .read_after(0, 100_000)
        .unwrap()
        .into_iter()
        .filter(|event| event.kind == kind)
        .map(|event| event.payload)
        .collect()
}

/// 그 종류이고 그 날짜(`date` 칸)인 이벤트의 수.
pub fn on_date(store: &Store, kind: &str, date: NaiveDate) -> usize {
    let date = json!(date.format("%Y-%m-%d").to_string());
    events(store, kind)
        .into_iter()
        .filter(|payload| payload["date"] == date)
        .count()
}

/// 저장된 모든 매매(번호 순서).
pub fn trades(store: &Store) -> Vec<pi_store::Trade> {
    let mut all: Vec<pi_store::Trade> = pi_store::TradeState::ALL
        .into_iter()
        .flat_map(|state| store.trades_in_state(state).unwrap())
        .collect();
    all.sort_by_key(|trade| trade.id.0);
    all
}

/// 그 날(한국 날짜)에 만든 매매 수.
pub fn trades_on(store: &Store, date: NaiveDate) -> usize {
    let (from, to) = (kst(date, 0, 0), kst(date + chrono::Duration::days(1), 0, 0));
    trades(store)
        .into_iter()
        .filter(|trade| {
            let at = trade.created_at.0;
            at >= from.timestamp_millis() && at < to.timestamp_millis()
        })
        .count()
}

/// 사무실 팀 대화(`office.talk`)의 (담당, 글)들.
pub fn talks(store: &Store) -> Vec<(String, String)> {
    events(store, "office.talk")
        .into_iter()
        .map(|talk| {
            (
                talk["agent"].as_str().unwrap_or_default().to_string(),
                talk["text"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect()
}

/// 글에 체험판에서 나오면 안 되는 말이 있으면 그 말.
pub fn banned_in(text: &str) -> Option<&'static str> {
    BANNED.into_iter().find(|word| text.contains(word))
}

// ───────────── HTTP ─────────────

fn origin_of(addr: SocketAddr) -> String {
    format!("http://127.0.0.1:{}", addr.port())
}

/// HTTP 응답 하나: 상태 · JSON 본문(JSON이 아니면 `Null`).
pub struct Reply {
    /// HTTP 상태.
    pub status: u16,
    /// JSON 본문.
    pub body: Value,
}

async fn login(addr: SocketAddr) -> String {
    let origin = origin_of(addr);
    let reply = reqwest::Client::new()
        .post(format!("{origin}{}", pi_gate::SESSION_PATH))
        .header("Origin", &origin)
        .send()
        .await
        .expect("세션 요청이 닿아야 한다");
    assert!(reply.status().is_success(), "세션을 받아야 한다");
    let raw = reply
        .headers()
        .get("set-cookie")
        .expect("세션 쿠키가 있어야 한다")
        .to_str()
        .unwrap();
    raw.split(';').next().unwrap().trim().to_string()
}

/// 세션을 받아 같은 출처에서 보낸다.
pub async fn post(addr: SocketAddr, path: &str, body: &Value) -> Reply {
    let cookie = login(addr).await;
    let request = reqwest::Client::new()
        .post(format!("{}{path}", origin_of(addr)))
        .header("Cookie", cookie)
        .header("Origin", origin_of(addr))
        .header("Content-Type", "application/json")
        .body(body.to_string());
    let reply = tokio::time::timeout(STEP, request.send())
        .await
        .expect("응답이 시간 안에 와야 한다")
        .expect("요청이 닿아야 한다");
    let status = reply.status().as_u16();
    let bytes = reply.bytes().await.expect("본문을 읽어야 한다");
    Reply {
        status,
        body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    }
}

/// 세션을 받아 같은 출처에서 읽는다.
pub async fn get(addr: SocketAddr, path: &str) -> Reply {
    let cookie = login(addr).await;
    let request = reqwest::Client::new()
        .get(format!("{}{path}", origin_of(addr)))
        .header("Cookie", cookie)
        .header("Origin", origin_of(addr));
    let reply = tokio::time::timeout(STEP, request.send())
        .await
        .expect("응답이 시간 안에 와야 한다")
        .expect("요청이 닿아야 한다");
    let status = reply.status().as_u16();
    let bytes = reply.bytes().await.expect("본문을 읽어야 한다");
    Reply {
        status,
        body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    }
}
