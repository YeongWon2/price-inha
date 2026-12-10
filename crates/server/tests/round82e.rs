//! server 82차 e(작업 2026-12-10-demo-live, 1-21): 실제판은 그대로다 — 체험판이 아닌 실행 파일 조립으로 띄우면
//! 팀은 가짜 AI가 아니라 고른 실제 공급자를 쓴다. 지금 동작을 잠근다. 실제 AI를 부르지 않는다(띄우기만 한다).

#[path = "round82/common.rs"]
pub mod common;

use crate::common::{Plan, day, kst};

// 검증: 1-21
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 실제판에서는_가짜_ai가_아닌_고른_공급자를_쓴다() {
    let bench = Plan::live().start(kst(day(0), 9, 0)).await;
    assert!(
        bench.crew().demo_ai().is_none(),
        "실제판의 팀은 가짜 AI를 쓰지 않는다"
    );
    assert!(
        bench.app.demo_market().is_none(),
        "실제판은 체험 시세를 쓰지 않는다"
    );
    bench.close().await;
}
