//! server 83차(작업 2026-12-11-account-types, 1-1 ~ 1-6): 계좌 응답(`GET /api/account`)의 오름내림 · 낙폭 비율을
//! 서버가 십진수로 계산해 싣고, 화면 형 파일(`web/src/api/types.gen.ts`)은 서버 구조체에서 만든다.
//! 실제 AI · 증권사 · 자료를 부르지 않는다(모의계좌 · 시험이 넣는 시세만).

#[path = "round32/common.rs"]
pub mod common;

use price_inha::{ACCOUNT_PATH, Trend, drawdown_ratio, web_types};
use rust_decimal::Decimal;
use serde_json::Value;

use crate::common::{Bench, HYNIX, d, dec, get, kst, monday, row};

/// 화면 형 파일(저장소 안 자리).
const TYPES_FILE: &str = "web/src/api/types.gen.ts";

/// 이 값이 `1`이면 화면 형 파일을 다시 쓴다.
const WRITE_ENV: &str = "PI_WRITE_WEB_TYPES";

async fn start() -> Bench {
    Bench::start(kst(monday(), 10, 0)).await
}

/// 계좌를 읽는다(200이어야 한다).
async fn account(bench: &Bench) -> Value {
    let reply = get(bench.addr(), ACCOUNT_PATH).await;
    assert_eq!(reply.status, 200, "계좌를 읽어야 한다: {}", reply.body);
    reply.body
}

/// 십진수의 오름내림 글자.
fn trend_word(value: Decimal) -> &'static str {
    if value.is_zero() {
        "flat"
    } else if value.is_sign_negative() {
        "down"
    } else {
        "up"
    }
}

// 검증: 1-1
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 보유_줄에는_평가_손익의_오름내림이_실린다() {
    let bench = start().await;
    bench.ready().await;
    bench.bought(HYNIX).await;
    for (price, want) in [(97_000, "down"), (105_000, "up")] {
        let later = bench.now() + chrono::Duration::seconds(5);
        bench.quote(HYNIX, price, later).await;
        let body = account(&bench).await;
        let held = row(&body, "holdings", "symbol", HYNIX);
        assert_eq!(held["trend"], want, "{price}원: {body}");
        assert_eq!(
            held["trend"],
            trend_word(dec(&held["pnl"])),
            "평가 손익의 부호를 따른다: {body}"
        );
    }
}

// 검증: 1-2
#[test]
fn 지금_값을_못_받은_보유는_오름내림이_비어_있다() {
    assert_eq!(Trend::of(None), None);
    assert_eq!(Trend::of(Some(d("-1"))), Some(Trend::Down));
    assert_eq!(Trend::of(Some(d("0.00"))), Some(Trend::Flat));
    assert_eq!(Trend::of(Some(d("3"))), Some(Trend::Up));
    assert_eq!(serde_json::to_value(Trend::of(None)).unwrap(), Value::Null);
    assert_eq!(serde_json::to_value(Trend::Down).unwrap(), "down");
}

// 검증: 1-3
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 평가액_줄에는_오늘_손익의_오름내림이_실린다() {
    let bench = start().await;
    let body = account(&bench).await;
    for currency in ["KRW", "USD"] {
        let equity = row(&body, "equity", "currency", currency);
        assert_eq!(
            equity["day_trend"], "flat",
            "막 켠 계좌는 그대로다({currency}): {body}"
        );
    }
    bench.ready().await;
    bench.bought(HYNIX).await;
    let later = bench.now() + chrono::Duration::seconds(5);
    bench.quote(HYNIX, 95_000, later).await;
    let body = account(&bench).await;
    let equity = row(&body, "equity", "currency", "KRW");
    assert_eq!(equity["day_trend"], "down", "{body}");
    assert_eq!(
        equity["day_trend"],
        trend_word(dec(&equity["day_pnl"])),
        "{body}"
    );
}

// 검증: 1-4
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 낙폭_한도를_알면_낙폭_나누기_한도_비율이_0과_1_사이로_실린다() {
    let bench = start().await;
    bench.ready().await;
    bench.bought(HYNIX).await;
    let later = bench.now() + chrono::Duration::seconds(5);
    bench.quote(HYNIX, 60_000, later).await;
    let body = account(&bench).await;
    let equity = row(&body, "equity", "currency", "KRW");
    let drawdown = dec(&equity["drawdown_pct"]);
    let limit = dec(&equity["drawdown_limit_pct"]);
    assert!(drawdown > Decimal::ZERO, "{body}");
    assert!(
        equity["drawdown_ratio"].is_string(),
        "비율은 십진수 글자다: {body}"
    );
    assert_eq!(
        dec(&equity["drawdown_ratio"]),
        (drawdown / limit).round_dp(4),
        "{body}"
    );
    // 자르기: 한도를 넘으면 1, 음수면 0, 사이는 소수 넷째 자리.
    assert_eq!(drawdown_ratio(d("30"), Some(d("20"))), Some(Decimal::ONE));
    assert_eq!(drawdown_ratio(d("-1"), Some(d("20"))), Some(Decimal::ZERO));
    assert_eq!(drawdown_ratio(d("5"), Some(d("20"))), Some(d("0.25")));
    assert_eq!(drawdown_ratio(d("1"), Some(d("3"))), Some(d("0.3333")));
}

// 검증: 1-5
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 낙폭_한도를_모르면_낙폭_비율이_비어_있다() {
    let bench = start().await;
    let body = account(&bench).await;
    for currency in ["KRW", "USD"] {
        let equity = row(&body, "equity", "currency", currency);
        assert_eq!(equity["drawdown_limit_pct"], Value::Null, "{body}");
        let line = equity.as_object().expect("평가액 줄");
        assert_eq!(
            line.get("drawdown_ratio"),
            Some(&Value::Null),
            "칸은 있고 비어 있다: {body}"
        );
    }
    assert_eq!(drawdown_ratio(d("5"), None), None);
    assert_eq!(
        drawdown_ratio(d("5"), Some(Decimal::ZERO)),
        None,
        "한도가 0 이하면 비어 있다"
    );
}

// 검증: 1-6
#[test]
fn 화면_형_파일은_서버_응답_형에서_만든_것과_같다() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(TYPES_FILE);
    let made = web_types();
    for name in [
        "AccountReply",
        "CashLine",
        "HoldingLine",
        "EquityLine",
        "Trend",
    ] {
        assert!(
            made.contains(&format!("export type {name} ")),
            "{name} 형이 있어야 한다:\n{made}"
        );
    }
    assert!(made.contains("drawdown_ratio: string | null"), "{made}");
    if std::env::var(WRITE_ENV).as_deref() == Ok("1") {
        std::fs::write(&path, &made).expect("화면 형 파일을 써야 한다");
    }
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        committed == made,
        "{TYPES_FILE} 이 서버 응답 형과 다르다 — 다시 만들기: {WRITE_ENV}=1 cargo test -p price-inha --test round83 화면_형"
    );
}
