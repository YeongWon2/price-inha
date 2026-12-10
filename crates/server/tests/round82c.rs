//! server 82차 c(작업 2026-12-10-demo-live, 1-10 ~ 1-15 · 1-19): 체험판 가짜 AI의 판단이 시세 · 보유 ·
//! 손익에 따라 달라지고, 사고 · 손절하고 · 목표가에 판 기록과 손익이 모의계좌 · 매매 기록에 쌓인다.
//! 체험 시세는 [`price_inha::DemoMarket`]으로 정한다. 실제 AI · 증권사 · 자료를 부르지 않는다.

#[path = "round82/common.rs"]
pub mod common;

use std::time::Duration;

use pi_agent::Decision;
use price_inha::{KIND_DAY_CLOSE, OFFICE_CHAT_PATH};
use serde_json::{Value, json};

use crate::common::{
    Plan, SAMSUNG, banned_in, buy, day, equity, events, get, kst, on_date, post, sold, state,
    trades, wait_for,
};

// 검증: 1-10 1-11
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn 보유하지_않은_종목은_시세_흐름에_따라_사거나_지켜보고_산_근거에_이름과_가격이_있다() {
    let bench = Plan::demo().start(kst(day(0), 9, 0)).await;
    bench.ready().await;
    bench.price(SAMSUNG, 50_000).await;
    bench.set(kst(day(0), 23, 57));
    let store = bench.store();
    wait_for("첫날 마감(기준가가 남는다)", || {
        on_date(&store, KIND_DAY_CLOSE, day(0)) >= 1
    })
    .await;

    bench.set(kst(day(1), 9, 0));
    bench.ready().await;
    bench.price(SAMSUNG, 47_000).await;
    let down = bench
        .discuss(SAMSUNG, "새 공시: 삼성전자 기업설명회 개최")
        .await;
    assert!(
        matches!(down.outcome.decision, Decision::Watch(_)),
        "기준가보다 내린 종목은 지켜본다: {:?}",
        down.outcome.decision
    );

    // 기준가 대비 ±3% 변동 감시가 이 논의보다 먼저 자동 논의를 열어 살 수 있다: 어느 논의가 샀든 52,000원에
    // 산 매매 하나가 생긴다.
    bench.price(SAMSUNG, 52_000).await;
    let up = bench
        .discuss(SAMSUNG, "새 공시: 삼성전자 영업실적 공시")
        .await;
    let store = bench.store();
    let bought = |store: &pi_store::Store| {
        trades(store).into_iter().find(|trade| {
            trade.symbol == SAMSUNG
                && trade.rationale.entry.map(|entry| entry.0) == Some(52_000)
                && matches!(
                    trade.state,
                    pi_store::TradeState::Ordered
                        | pi_store::TradeState::Holding
                        | pi_store::TradeState::Sold
                        | pi_store::TradeState::Reviewed
                )
        })
    };
    wait_for("기준가보다 오른 종목은 산다", || {
        bought(&store).is_some()
    })
    .await;
    assert!(
        up.outcome.decision == Decision::Buy || bought(&store).is_some_and(|t| t.id != up.trade),
        "기준가보다 오른 종목은 산다: {:?}",
        up.outcome.decision
    );
    let rationale = bought(&store).unwrap().rationale;
    for (what, text) in [("가설", rationale.hypothesis), ("계기", rationale.trigger)] {
        let text = text.unwrap_or_default();
        assert!(
            text.contains("삼성전자"),
            "{what}에 종목 이름이 있다: {text}"
        );
        assert!(
            text.contains("52,000") || text.contains("52000"),
            "{what}에 가격이 있다: {text}"
        );
        assert_eq!(banned_in(&text), None, "{what}: {text}");
    }
    bench.close().await;
}

// 검증: 1-12 1-19 1-15 1-14
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn 목표가에_닿은_보유_종목은_팔고_이익이_남으며_복기가_손익과_근거를_되짚는다() {
    let bench = Plan::demo().start(kst(day(0), 9, 0)).await;
    bench.ready().await;
    bench.price(SAMSUNG, 50_000).await;
    let start = equity(&bench).await;
    let trade = buy(&bench, 50_000).await;

    // 변동 감시의 자동 논의가 먼저 팔았으면 그것이 팔기 판단이다(56,000원은 손절가 위라 손절이 아니다).
    bench.price(SAMSUNG, 56_000).await;
    let done = [pi_store::TradeState::Sold, pi_store::TradeState::Reviewed];
    if !done.contains(&state(&bench, trade)) {
        let exit = bench
            .discuss(SAMSUNG, "시세 조건: 삼성전자 목표가 근처")
            .await;
        assert!(
            exit.outcome.decision == Decision::Sell || done.contains(&state(&bench, trade)),
            "목표가에 닿은 보유 종목은 판다: {:?}",
            exit.outcome.decision
        );
    }
    sold(&bench, trade).await;
    let after = equity(&bench).await;
    assert!(after > start, "이익이 계좌에 남는다: {start} → {after}");
    let detail = get(bench.addr(), &format!("/api/trades/{}", trade.0)).await;
    assert_eq!(detail.status, 200, "{}", detail.body);
    assert!(
        detail.body["states"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|change| change["state"] == "sold"),
        "매매 기록에 팔림이 남는다: {}",
        detail.body
    );

    // 1-15 · 1-14: 마감 뒤(체험 달력 23:55 마감 + 30분 = 다음 날 00:25) 복기 담당이 그 매매를 복기하고,
    // 복기 글은 손익과 근거를 되짚는다.
    bench.set(kst(day(1), 0, 30));
    let store = bench.store();
    let review = |store: &pi_store::Store| -> Option<Value> {
        events(store, "journal.review").into_iter().find(|payload| {
            payload["trade"] == json!(trade.0) || payload["trade_id"] == json!(trade.0)
        })
    };
    wait_for("팔린 매매의 복기", || review(&store).is_some()).await;
    let note = review(&store).unwrap()["note"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(
        note.contains('%') && note.chars().any(|c| c.is_ascii_digit()),
        "복기에 손익이 있다: {note}"
    );
    assert!(
        note.contains("삼성전자"),
        "복기가 그 매매를 되짚는다: {note}"
    );
    assert!(
        note.contains("가설") || note.contains("근거"),
        "복기가 근거를 되짚는다: {note}"
    );
    assert_eq!(banned_in(&note), None, "{note}");
    bench.close().await;
}

// 검증: 1-13
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn 사무실에서_담당에게_물으면_지금_보유_손익이나_시세를_담아_답한다() {
    let bench = Plan::demo().start(kst(day(0), 9, 0)).await;
    bench.ready().await;
    buy(&bench, 50_000).await;
    bench.price(SAMSUNG, 51_000).await;

    let body = json!({"room": "direct", "agent": "risk", "text": "지금 어때요?", "sourceMessageId": "m-1"});
    let reply = post(bench.addr(), OFFICE_CHAT_PATH, &body).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let id = reply.body["requestId"]
        .as_str()
        .expect("응답 번호")
        .to_string();
    let store = bench.store();
    let answer = |store: &pi_store::Store| -> Option<String> {
        events(store, pi_office::EVENT_CHAT)
            .into_iter()
            .find(|e| e["requestId"] == id.as_str() && e["status"] == "complete")
            .and_then(|e| e["content"].as_str().map(str::to_string))
    };
    wait_for("담당의 답", || answer(&store).is_some()).await;
    let text = answer(&store).unwrap();
    assert!(text.contains("삼성전자"), "보유 종목을 말한다: {text}");
    assert!(
        text.contains("보유") || text.contains("손익") || text.contains("51,000"),
        "보유 · 손익이나 시세를 담는다: {text}"
    );
    assert!(
        !text.contains("(시연)") && !text.contains("키를 등록하면"),
        "{text}"
    );
    tokio::time::sleep(Duration::from_millis(10)).await;
    bench.close().await;
}
