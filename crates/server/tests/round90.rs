//! server 90차(작업 2026-12-11-phone-types, 1-1 ~ 1-4): 주문 승인 카드(`GET /api/approvals/{id}` · 사무실
//! `office.approval`)에 서버가 정한 투표 글(`votes_text`)과 한도 줄 글(`clamps[].text`)이 더해지고, 폰 화면이 받는
//! 응답(푸시 키 · 알림 · 승인 카드 · 승인 결과)의 형은 화면 형 파일(`web/src/api/types.gen.ts`)에서 서버 구조체로
//! 만든다. 옛 칸(`votes` · `clamps`)은 그대로다. 발판은 50차 것을 함께 쓴다(실제 AI · 증권사를 부르지 않는다).

#[path = "round50/common.rs"]
pub mod common;

use pi_approval::ApprovalNumber;
use pi_store::TradeSide;
use price_inha::{APPROVAL_PATH, KIND_OFFICE_APPROVAL, web_types};
use serde_json::{Value, json};

use crate::common::{Bench, HYNIX, events, get, kst, monday, wait_for};

/// 화면 형 파일(저장소 안 자리).
const TYPES_FILE: &str = "web/src/api/types.gen.ts";

/// 이 값이 `1`이면 화면 형 파일을 다시 쓴다.
const WRITE_ENV: &str = "PI_WRITE_WEB_TYPES";

async fn start() -> Bench {
    let bench = Bench::start(kst(monday(), 10, 0)).await;
    bench.ready_for_approval().await;
    bench
}

/// 폰이 읽는 승인 카드(200이어야 한다).
async fn card(bench: &Bench, number: &ApprovalNumber) -> Value {
    let reply = get(
        bench.addr(),
        &APPROVAL_PATH.replace("{id}", number.as_str()),
    )
    .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    reply.body
}

/// 그 승인의 사무실 승인 알림(처음 것).
async fn office_card(bench: &Bench, number: &ApprovalNumber) -> Value {
    let cards = || {
        events(&bench.store(), KIND_OFFICE_APPROVAL)
            .into_iter()
            .filter(|c| c["number"] == number.as_str())
            .collect::<Vec<_>>()
    };
    wait_for("사무실 승인 카드 이벤트", || !cards().is_empty()).await;
    cards()[0].clone()
}

// 검증: 1-1
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 투표_수가_있는_요청의_승인_카드에_투표_글이_실린다() {
    let bench = start().await;
    let trade = bench.judged_with_opinions(HYNIX, TradeSide::Buy);
    let (number, _) = bench.awaiting(trade, "15").await;
    let body = card(&bench, &number).await;
    assert_eq!(
        body["votes"],
        json!({"bull": 1, "bear": 1, "neutral": 1, "abstain": 1}),
        "옛 칸은 그대로다: {body}"
    );
    assert_eq!(
        body["votes_text"], "강세 1 · 약세 1 · 중립 1 · 기권 1",
        "{body}"
    );
    let office = office_card(&bench, &number).await;
    assert_eq!(office["votes_text"], body["votes_text"], "{office}");
    bench.close().await;
}

// 검증: 1-2
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 한도_적용_기록이_있으면_한도_줄마다_글이_실린다() {
    let bench = start().await;
    let trade = bench.judged_with_opinions(HYNIX, TradeSide::Buy);
    let (number, _) = bench.awaiting(trade, "15").await;
    let body = card(&bench, &number).await;
    let clamps = body["clamps"]
        .as_array()
        .unwrap_or_else(|| panic!("한도로 줄였으면 clamps가 있다: {body}"));
    assert!(!clamps.is_empty(), "{body}");
    for clamp in clamps {
        let want = format!(
            "{}주 → {}주({})",
            clamp["before"].as_str().unwrap(),
            clamp["after"].as_str().unwrap(),
            clamp["reason"].as_str().unwrap()
        );
        assert_eq!(clamp["text"], want, "{clamp}");
    }
    assert!(
        clamps[0]["text"].as_str().unwrap().starts_with("15주 → "),
        "AI 수량에서 시작한다: {body}"
    );
    let office = office_card(&bench, &number).await;
    assert_eq!(office["clamps"], body["clamps"], "{office}");
    bench.close().await;
}

// 검증: 1-3
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 투표_수도_한도_기록도_없는_요청이면_두_글_칸이_없다() {
    let bench = start().await;
    let trade = bench.judged_plain(HYNIX);
    let (number, _) = bench.awaiting(trade, "5").await;
    let body = card(&bench, &number).await;
    for key in ["votes", "votes_text", "clamps"] {
        assert!(body.get(key).is_none(), "{key} 칸이 없어야 한다: {body}");
    }
    assert_eq!(body["status"], "pending", "{body}");
    assert_eq!(
        body["short_code"].as_str().map(str::len),
        Some(6),
        "짧은 코드는 그대로다: {body}"
    );
    bench.close().await;
}

// 검증: 1-4
#[test]
fn 화면_형_파일은_폰_응답_형에서_만든_것과_같다() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(TYPES_FILE);
    let made = web_types();
    for name in [
        "PushKey",
        "NoticeLine",
        "ApprovalCard",
        "ClampLine",
        "DecideReply",
    ] {
        assert!(
            made.contains(&format!("export type {name} ")),
            "{name} 형이 있어야 한다:\n{made}"
        );
    }
    assert!(made.contains("votes_text"), "{made}");
    assert!(made.contains("short_code"), "{made}");
    if std::env::var(WRITE_ENV).as_deref() == Ok("1") {
        std::fs::write(&path, &made).expect("화면 형 파일을 써야 한다");
    }
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        committed == made,
        "{TYPES_FILE} 이 서버 응답 형과 다르다 — 다시 만들기: {WRITE_ENV}=1 cargo test -p price-inha --test round90 화면_형"
    );
}
