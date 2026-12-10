//! server 82차 g(작업 2026-12-10-demo-live, 1-16): 체험판을 여섯 거래일 넘게 돌리면 사무실의 어제 메모에
//! 수익률과 교훈이 정산된 결정 메모가 보이고, 교훈은 수익률 수치를 인용하며 체험판 표시 말이 없다.
//! 체험 시세는 [`price_inha::DemoMarket`]으로 정한다. 실제 AI · 증권사 · 자료를 부르지 않는다.

#[path = "round82/common.rs"]
pub mod common;

use std::time::Duration;

use price_inha::{KIND_DAY_CLOSE, KIND_DAY_PLAN, MEMOS_PATH};

use crate::common::{Plan, SAMSUNG, day, get, kst, on_date, wait_for};

// 검증: 1-16
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn 체험판을_여섯_거래일_넘게_돌리면_어제_메모에_수익률과_교훈이_정산된다() {
    let bench = Plan::demo().start(kst(day(0), 8, 50)).await;
    bench.ready().await;
    bench.set(kst(day(0), 9, 0));
    bench.price(SAMSUNG, 50_000).await;
    let first = bench.discuss(SAMSUNG, "새 공시: 삼성전자 실적 발표").await;
    assert_eq!(
        first.outcome.decision,
        pi_agent::Decision::Buy,
        "처음 논의는 사기로 정한다"
    );
    for n in 0..8 {
        let date = day(n);
        bench.set(kst(date, 9, 0));
        bench.price(SAMSUNG, 50_000 + n * 300).await;
        let store = bench.store();
        wait_for("그 날의 하루 판단", || {
            on_date(&store, KIND_DAY_PLAN, date) >= 1
        })
        .await;
        bench.set(kst(date, 23, 57));
        wait_for("그 날의 마감", || {
            on_date(&store, KIND_DAY_CLOSE, date) >= 1
        })
        .await;
    }
    bench.set(kst(day(8), 9, 0));
    let mut settled = None;
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while settled.is_none() {
        assert!(
            std::time::Instant::now() < deadline,
            "정산된 결정 메모가 보이지 않는다"
        );
        let reply = get(bench.addr(), &format!("{MEMOS_PATH}?days=30")).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        settled = reply
            .body
            .as_array()
            .into_iter()
            .flatten()
            .find(|memo| memo["state"] == "settled")
            .cloned();
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let memo = settled.unwrap();
    assert!(
        memo["return_pct"].is_string() || memo["return_pct"].is_number(),
        "수익률이 있다: {memo}"
    );
    let lesson = memo["lesson"].as_str().unwrap_or_default();
    assert!(!lesson.is_empty(), "교훈이 있다: {memo}");
    assert!(
        lesson.chars().any(|c| c.is_ascii_digit()),
        "교훈이 수익률 수치를 인용한다: {lesson}"
    );
    assert!(
        crate::common::banned_in(lesson).is_none(),
        "교훈에 체험판 표시 말이 없다: {lesson}"
    );
    bench.close().await;
}
