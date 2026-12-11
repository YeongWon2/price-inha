//! server 89차(작업 2026-12-11-basis-card-text, 1-1 ~ 1-11): 근거 카드(`GET /api/trades/{id}/basis` · 매매 하나의
//! `basis`)의 담당 줄 · 팀장 칸 · 찬반 수 · 자료에 서버가 정한 화면 글(`*_text`)이 더해지고, 근거 카드 칸의 형은
//! 화면 형 파일(`web/src/api/types.gen.ts`)에서 서버 구조체로 만든다. 옛 칸은 그대로다. 발판은 50차 것을 함께 쓴다
//! (실제 AI · 증권사를 부르지 않는다).

#[path = "round50/common.rs"]
pub mod common;

use pi_store::{
    AccountKind, Amount, Conviction, Judgment, NewTrade, RoleOpinion, RoleScore, SourceRef, Stance,
    TradeId, TradeSide, TradeSummary, UnixMillis,
};
use price_inha::{TRADE_BASIS_PATH, TRADE_PATH, web_types};
use serde_json::{Value, json};

use crate::common::{Bench, HYNIX, get, kst, monday};

/// 화면 형 파일(저장소 안 자리).
const TYPES_FILE: &str = "web/src/api/types.gen.ts";

/// 이 값이 `1`이면 화면 형 파일을 다시 쓴다.
const WRITE_ENV: &str = "PI_WRITE_WEB_TYPES";

async fn start() -> Bench {
    Bench::start(kst(monday(), 10, 0)).await
}

/// 담당 의견 하나.
fn opinion(
    role: &str,
    stance: Option<Stance>,
    conviction: Option<Conviction>,
    reason: &str,
    horizon: Option<u32>,
) -> RoleOpinion {
    RoleOpinion {
        role: role.to_string(),
        stance,
        conviction,
        reason: reason.to_string(),
        horizon_days: horizon,
        abstained: stance.is_none(),
    }
}

/// 자료 이름 `sources`로 판단된 매매(방향 `side`). 담당 의견은 다섯:
/// 뉴스 기권 · 전략 강세 높음 20일 · 리스크 중립 보통(이유 빈 글) · 복기 약세 낮음(기간 없음) · 매매 강세 보통 3일.
fn judged(bench: &Bench, side: TradeSide, sources: &[&str]) -> TradeId {
    let at = UnixMillis(bench.now().timestamp_millis());
    let trade = bench
        .store()
        .create_trade(NewTrade {
            symbol: HYNIX.to_string(),
            account: AccountKind::Paper,
            at,
        })
        .unwrap()
        .id;
    let judgment = Judgment {
        decided_at: at,
        rationale: pi_store::Rationale {
            hypothesis: Some("실적 개선".to_string()),
            trigger: Some("거래량 증가".to_string()),
            entry: Some(Amount(100_000)),
            stop: Some(Amount(95_000)),
            target: Some(Amount(110_000)),
            expected_value: Some(Amount(5_000)),
        },
        sources: sources
            .iter()
            .map(|name| SourceRef {
                name: (*name).to_string(),
                known_at: at,
            })
            .collect(),
        // 저장소는 담당 점수에 있는 담당의 의견만 받는다.
        scores: ["scout", "strategy", "risk", "review", "trader"]
            .iter()
            .map(|role| RoleScore {
                role: (*role).to_string(),
                score: 50,
                reason: "근거 충분".to_string(),
            })
            .collect(),
        consensus_score: 70,
    };
    let opinions = vec![
        opinion("scout", None, None, "자료를 받지 못했다", None),
        opinion(
            "strategy",
            Some(Stance::Bullish),
            Some(Conviction::High),
            "실적 개선이 이어진다",
            Some(20),
        ),
        opinion(
            "risk",
            Some(Stance::Neutral),
            Some(Conviction::Medium),
            "  ",
            Some(5),
        ),
        opinion(
            "review",
            Some(Stance::Bearish),
            Some(Conviction::Low),
            "지난번 판단이 틀렸다",
            None,
        ),
        opinion(
            "trader",
            Some(Stance::Bullish),
            Some(Conviction::Medium),
            "체결이 쉽다",
            Some(3),
        ),
    ];
    let summary = TradeSummary {
        summary: "비중은 작게 시작한다".to_string(),
        reversal: "거래량이 줄면 뒤집힌다".to_string(),
    };
    bench
        .store()
        .judge_trade_with_opinions(trade, judgment, side, &opinions, &summary)
        .unwrap();
    trade
}

/// 근거 경로를 읽는다(200이어야 한다).
async fn basis(bench: &Bench, trade: TradeId) -> Value {
    let path = TRADE_BASIS_PATH.replace("{id}", &trade.0.to_string());
    let reply = get(bench.addr(), &path).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    reply.body
}

/// 매매 하나(`GET /api/trades/{id}`)의 근거 칸.
async fn detail_basis(bench: &Bench, trade: TradeId) -> Value {
    let path = TRADE_PATH.replace("{id}", &trade.0.to_string());
    let reply = get(bench.addr(), &path).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    reply.body["basis"].clone()
}

/// 의견 목록에서 그 담당의 줄.
fn line<'a>(body: &'a Value, agent: &str) -> &'a Value {
    body["opinions"]
        .as_array()
        .unwrap_or_else(|| panic!("opinions 목록이 있다: {body}"))
        .iter()
        .find(|o| o["agent"] == agent)
        .unwrap_or_else(|| panic!("{agent} 줄이 있다: {body}"))
}

// 검증: 1-1
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 의견을_낸_담당은_방향_글이_실린다() {
    let bench = start().await;
    let trade = judged(&bench, TradeSide::Buy, &["시세"]);
    let body = basis(&bench, trade).await;
    for (agent, word, text) in [
        ("strategy", "bull", "강세"),
        ("review", "bear", "약세"),
        ("risk", "neutral", "중립"),
    ] {
        let row = line(&body, agent);
        assert_eq!(row["direction"], word, "옛 칸은 그대로다: {row}");
        assert_eq!(row["direction_text"], text, "{row}");
    }
    let detail = detail_basis(&bench, trade).await;
    assert_eq!(
        line(&detail, "strategy")["direction_text"],
        "강세",
        "{detail}"
    );
    bench.close().await;
}

// 검증: 1-2
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 의견을_낸_담당은_확신도_글과_막대_칸_수가_실린다() {
    let bench = start().await;
    let trade = judged(&bench, TradeSide::Buy, &["시세"]);
    let body = basis(&bench, trade).await;
    for (agent, word, text, level) in [
        ("review", "low", "낮음", 1),
        ("risk", "mid", "보통", 2),
        ("strategy", "high", "높음", 3),
    ] {
        let row = line(&body, agent);
        assert_eq!(row["confidence"], word, "옛 칸은 그대로다: {row}");
        assert_eq!(row["confidence_text"], text, "{row}");
        assert_eq!(row["confidence_level"], level, "{row}");
    }
    bench.close().await;
}

// 검증: 1-3
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 보는_기간이_있으면_보는_기간_글이_실린다() {
    let bench = start().await;
    let trade = judged(&bench, TradeSide::Buy, &["시세"]);
    let body = basis(&bench, trade).await;
    let strategy = line(&body, "strategy");
    assert_eq!(strategy["horizon_days"], 20, "옛 칸은 그대로다: {strategy}");
    assert_eq!(strategy["horizon_text"], "보는 기간 20거래일", "{strategy}");
    assert_eq!(
        line(&body, "trader")["horizon_text"],
        "보는 기간 3거래일",
        "{body}"
    );
    bench.close().await;
}

// 검증: 1-4
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 보는_기간이_없으면_보는_기간_없음_글이_실린다() {
    let bench = start().await;
    let trade = judged(&bench, TradeSide::Buy, &["시세"]);
    let body = basis(&bench, trade).await;
    let review = line(&body, "review");
    assert_eq!(review["horizon_days"], Value::Null, "{review}");
    assert_eq!(review["horizon_text"], "보는 기간 없음", "{review}");
    bench.close().await;
}

// 검증: 1-5
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 이유가_비었으면_이유_글은_없음이다() {
    let bench = start().await;
    let trade = judged(&bench, TradeSide::Buy, &["시세"]);
    let body = basis(&bench, trade).await;
    assert_eq!(line(&body, "risk")["reason_text"], "없음", "{body}");
    let strategy = line(&body, "strategy");
    assert_eq!(
        strategy["reason_text"], "실적 개선이 이어진다",
        "{strategy}"
    );
    bench.close().await;
}

// 검증: 1-6
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 기권한_담당은_기권_없음_0이_실린다() {
    let bench = start().await;
    let trade = judged(&bench, TradeSide::Buy, &["시세"]);
    let body = basis(&bench, trade).await;
    let scout = line(&body, "scout");
    assert_eq!(scout["abstained"], true, "{scout}");
    assert_eq!(scout["direction"], Value::Null, "옛 칸은 그대로다: {scout}");
    assert_eq!(scout["direction_text"], "기권", "{scout}");
    assert_eq!(scout["confidence_text"], "없음", "{scout}");
    assert_eq!(scout["confidence_level"], 0, "{scout}");
    bench.close().await;
}

// 검증: 1-7
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 팀장_요약_기록이_있으면_팀장_결정_글이_실린다() {
    let bench = start().await;
    let bought = judged(&bench, TradeSide::Buy, &["시세"]);
    let sold = judged(&bench, TradeSide::Sell, &["시세"]);
    let body = basis(&bench, bought).await;
    assert_eq!(
        body["leader"]["decision"], "buy",
        "옛 칸은 그대로다: {body}"
    );
    assert_eq!(body["leader"]["decision_text"], "사기", "{body}");
    let body = basis(&bench, sold).await;
    assert_eq!(body["leader"]["decision_text"], "팔기", "{body}");
    let detail = detail_basis(&bench, sold).await;
    assert_eq!(detail["leader"]["decision_text"], "팔기", "{detail}");
    bench.close().await;
}

// 검증: 1-8
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 찬반_수_글이_실린다() {
    let bench = start().await;
    let trade = judged(&bench, TradeSide::Buy, &["시세"]);
    let body = basis(&bench, trade).await;
    assert_eq!(
        body["votes"],
        json!({"bull": 2, "bear": 1, "neutral": 1, "abstain": 1}),
        "옛 칸은 그대로다: {body}"
    );
    assert_eq!(
        body["votes_text"], "강세 2 · 약세 1 · 중립 1 · 기권 1",
        "{body}"
    );
    let detail = detail_basis(&bench, trade).await;
    assert_eq!(detail["votes_text"], body["votes_text"], "{detail}");
    bench.close().await;
}

// 검증: 1-9
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 자료_이름은_겹친_것을_한_번만_이은_글이_실린다() {
    let bench = start().await;
    let trade = judged(&bench, TradeSide::Buy, &["시세", "공시", "시세"]);
    let body = basis(&bench, trade).await;
    assert_eq!(body["sources_text"], "시세 · 공시", "{body}");
    assert_eq!(
        body["sources"].as_array().map(Vec::len),
        Some(3),
        "옛 칸(자료 목록)은 그대로다: {body}"
    );
    let detail = detail_basis(&bench, trade).await;
    assert_eq!(detail["sources_text"], "시세 · 공시", "{detail}");
    bench.close().await;
}

// 검증: 1-10
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 자료_이름이_없으면_자료_글은_없음이다() {
    let bench = start().await;
    let trade = judged(&bench, TradeSide::Buy, &[]);
    let body = basis(&bench, trade).await;
    assert_eq!(body["sources_text"], "없음", "{body}");
    let detail = detail_basis(&bench, trade).await;
    assert_eq!(detail["sources_text"], "없음", "{detail}");
    bench.close().await;
}

// 검증: 1-11
#[test]
fn 화면_형_파일은_근거_카드_형에서_만든_것과_같다() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(TYPES_FILE);
    let made = web_types();
    for name in ["OpinionLine", "LeaderLine", "VoteCount", "BasisCardFields"] {
        assert!(
            made.contains(&format!("export type {name} ")),
            "{name} 형이 있어야 한다:\n{made}"
        );
    }
    for field in [
        "direction_text",
        "confidence_level",
        "horizon_text",
        "votes_text",
        "sources_text",
    ] {
        assert!(made.contains(field), "{field} 칸이 있어야 한다:\n{made}");
    }
    if std::env::var(WRITE_ENV).as_deref() == Ok("1") {
        std::fs::write(&path, &made).expect("화면 형 파일을 써야 한다");
    }
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        committed == made,
        "{TYPES_FILE} 이 서버 응답 형과 다르다 — 다시 만들기: {WRITE_ENV}=1 cargo test -p price-inha --test round89 화면_형"
    );
}
