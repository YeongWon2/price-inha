//! server 82차 a(작업 2026-12-10-demo-live, 1-1 · 1-2 · 1-3): 체험판이 날마다 이어서 돈다. 하루를 마치고
//! 다음 거래일이 되면 팀장이 그날의 하루 판단을 다시 내고, 날마다 종목 논의가 열리며, 마감 뒤 하루 정리가 남는다.
//! 지금 동작을 잠근다.
//! 실제 AI · 증권사 · 자료를 부르지 않는다(바깥 주소 자리는 모두 로컬 가짜 서버).

#[path = "round82/common.rs"]
pub mod common;

use std::time::Duration;

use chrono::NaiveDate;
use price_inha::{KIND_DAY_CLOSE, KIND_DAY_PLAN};

use crate::common::{Bench, Plan, day, events, kst, on_date, trades_on, wait_for};

/// 하루 정리 알림 이벤트 종류.
const DAILY_SUMMARY: &str = "notice.daily_summary";

/// 남은 하루 정리 알림(제목 "하루 정리")의 수. 알림에는 날짜 칸이 없어 마감마다 하나씩 느는지로 본다.
fn summaries(bench: &Bench) -> usize {
    events(&bench.store(), DAILY_SUMMARY)
        .iter()
        .filter(|payload| payload.to_string().contains("하루 정리"))
        .count()
}

/// 그 날 하루를 돈다: 장중에 시계를 조금씩 옮겨 체험판 공시가 논의를 열 때까지 기다리고, 23:57에 마감한다.
async fn run_day(bench: &Bench, date: NaiveDate) {
    let store = bench.store();
    bench.set(kst(date, 9, 0));
    wait_for("그 날의 하루 판단", || {
        on_date(&store, KIND_DAY_PLAN, date) >= 1
    })
    .await;
    let mut at = kst(date, 9, 0);
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    while trades_on(&store, date) == 0 {
        assert!(
            std::time::Instant::now() < deadline,
            "{date}: 장중에 종목 논의가 열리지 않았다"
        );
        at += chrono::Duration::minutes(2);
        bench.set(at);
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    bench.set(kst(date, 23, 57));
    wait_for("그 날의 마감", || {
        on_date(&store, KIND_DAY_CLOSE, date) >= 1
    })
    .await;
}

// 검증: 1-1 1-2 1-3
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn 체험판을_사흘_돌리면_날마다_하루_판단_종목_논의_하루_정리가_남는다() {
    let bench = Plan::demo()
        .every(Duration::from_secs(60))
        .start(kst(day(0), 8, 50))
        .await;
    bench.ready().await;
    for n in 0..3 {
        let date = day(n);
        run_day(&bench, date).await;
        let store = bench.store();
        assert!(
            on_date(&store, KIND_DAY_PLAN, date) >= 1,
            "{date}: 팀장이 그날의 하루 판단을 냈다"
        );
        assert!(
            trades_on(&store, date) >= 1,
            "{date}: 종목 논의가 한 번 이상 열렸다"
        );
        let want = usize::try_from(n).unwrap() + 1;
        wait_for("그 날의 하루 정리", || summaries(&bench) >= want).await;
    }
    bench.close().await;
}
