//! server 88차(작업 2026-12-11-history-list-types, 1-1 ~ 1-5): 매매 목록(`GET /api/trades`) · 매매 하나 · 근거의
//! 끝난 논의 칸(`watched` · `failed`)에 서버가 정한 쉬운 말 까닭 글(`reason_text`)이 실리고, 매매 목록 · 승인 기록
//! 응답의 형은 화면 형 파일(`web/src/api/types.gen.ts`)에서 서버 구조체로 만든다. 발판은 69차 것을 함께 쓴다
//! (실제 AI · 증권사를 부르지 않는다).

#[path = "round69/common.rs"]
pub mod common;

use pi_store::TradeId;
use price_inha::{TRADE_BASIS_PATH, TRADE_PATH, TRADES_PATH, web_types};
use serde_json::{Value, json};

use crate::common::{Bench, get};

/// 화면 형 파일(저장소 안 자리).
const TYPES_FILE: &str = "web/src/api/types.gen.ts";

/// 이 값이 `1`이면 화면 형 파일을 다시 쓴다.
const WRITE_ENV: &str = "PI_WRITE_WEB_TYPES";

/// 매매 목록에서 그 매매의 줄.
async fn row(bench: &Bench, trade: TradeId) -> Value {
    let (status, list) = get(bench.addr(), TRADES_PATH).await;
    assert_eq!(status, 200, "{list}");
    list["trades"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == json!(trade.0))
        .cloned()
        .unwrap_or_else(|| panic!("매매 {}가 목록에 있어야 한다: {list}", trade.0))
}

// 검증: 1-1
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 지켜보기로_끝난_매매는_목록의_끝난_논의_칸에_까닭_글이_실린다() {
    let bench = Bench::start().await;
    let trade = bench.discussing(1_000);
    bench.watched(trade, "missing_data", 1_200);
    let row = row(&bench, trade).await;
    assert_eq!(
        row["watched"],
        json!({"reason_code": "missing_data", "reason_text": "자료가 모자라 지켜봄", "at": 1_200}),
        "{row}"
    );
    bench.close().await;
}

// 검증: 1-2
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 오류로_끝난_매매는_목록의_끝난_논의_칸에_오류_까닭_글이_실린다() {
    let bench = Bench::start().await;
    let trade = bench.discussing(1_000);
    bench.failed(trade, "gather_failed", 1_300);
    let row = row(&bench, trade).await;
    assert_eq!(
        row["failed"],
        json!({"reason_code": "gather_failed", "reason_text": "자료를 모으다 오류가 났음", "at": 1_300}),
        "{row}"
    );
    bench.close().await;
}

// 검증: 1-3
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 서버가_모르는_까닭_코드면_까닭_글은_비어_실린다() {
    let bench = Bench::start().await;
    let trade = bench.discussing(1_000);
    bench.watched(trade, "brand_new_reason", 1_200);
    let row = row(&bench, trade).await;
    assert_eq!(
        row["watched"],
        json!({"reason_code": "brand_new_reason", "reason_text": null, "at": 1_200}),
        "{row}"
    );
    bench.close().await;
}

// 검증: 1-4
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 매매_하나와_근거의_끝난_논의_칸에도_목록과_같은_까닭_글이_실린다() {
    let bench = Bench::start().await;
    let trade = bench.discussing(1_000);
    bench.watched(trade, "leader_watch", 1_200);
    let id = trade.0.to_string();
    let expected = json!({"reason_code": "leader_watch", "reason_text": "팀장이 지켜보기로 정함", "at": 1_200});
    let (status, detail) = get(bench.addr(), &TRADE_PATH.replace("{id}", &id)).await;
    assert_eq!(status, 200, "{detail}");
    assert_eq!(detail["watched"], expected, "{detail}");
    let (status, basis) = get(bench.addr(), &TRADE_BASIS_PATH.replace("{id}", &id)).await;
    assert_eq!(status, 200, "{basis}");
    assert_eq!(basis["watched"], expected, "{basis}");
    bench.close().await;
}

// 검증: 1-5
#[test]
fn 화면_형_파일은_매매_목록_승인_기록_응답_형에서_만든_것과_같다() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(TYPES_FILE);
    let made = web_types();
    for name in [
        "TradeItem",
        "TradesReply",
        "ApprovalItem",
        "ApprovalsReply",
        "DiscussionEnd",
    ] {
        assert!(
            made.contains(&format!("export type {name} ")),
            "{name} 형이 있어야 한다:\n{made}"
        );
    }
    assert!(made.contains("\"awaiting_approval\""), "{made}");
    assert!(made.contains("\"no_answer\""), "{made}");
    if std::env::var(WRITE_ENV).as_deref() == Ok("1") {
        std::fs::write(&path, &made).expect("화면 형 파일을 써야 한다");
    }
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        committed == made,
        "{TYPES_FILE} 이 서버 응답 형과 다르다 — 다시 만들기: {WRITE_ENV}=1 cargo test -p price-inha --test round88 화면_형"
    );
}
