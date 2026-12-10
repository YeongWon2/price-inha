//! server 82차 f(작업 2026-12-10-demo-live, 1-18): 체험판의 보유 종목 시세가 손절가 아래로 내려가면 실제판과 같은
//! 손절 감시로 팔리고, 손실이 계좌 · 매매 기록(손절 연출의 수익률)에 남는다. 지금 동작을 잠근다.
//! 체험 시세는 [`price_inha::DemoMarket`]으로 정한다. 실제 AI · 증권사를 부르지 않는다.

#[path = "round82/common.rs"]
pub mod common;

use rust_decimal::Decimal;
use serde_json::json;

use crate::common::{Plan, SAMSUNG, buy, day, equity, events, kst, sold, wait_for};

// 검증: 1-18
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn 보유_종목_시세가_손절가_아래로_내려가면_손절로_팔리고_손실이_남는다() {
    let bench = Plan::demo().start(kst(day(0), 9, 0)).await;
    bench.ready().await;
    bench.price(SAMSUNG, 50_000).await;
    let start = equity(&bench).await;
    let trade = buy(&bench, 50_000).await;

    bench.price(SAMSUNG, 46_000).await;
    sold(&bench, trade).await;
    let store = bench.store();
    wait_for("손절 연출", || {
        events(&store, "office.effect")
            .iter()
            .any(|e| e["kind"] == "stop_loss" && e["trade"] == json!(trade.0))
    })
    .await;
    let effect = events(&store, "office.effect")
        .into_iter()
        .find(|e| e["kind"] == "stop_loss" && e["trade"] == json!(trade.0))
        .unwrap();
    let ret: Decimal = effect["return_pct"]
        .as_str()
        .unwrap_or("0")
        .parse()
        .unwrap();
    assert!(ret < Decimal::ZERO, "손절의 수익률은 손실이다: {effect}");
    let after = equity(&bench).await;
    assert!(after < start, "손실이 계좌에 남는다: {start} → {after}");
    bench.close().await;
}
