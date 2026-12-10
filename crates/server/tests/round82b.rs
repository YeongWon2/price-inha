//! server 82차 b(작업 2026-12-10-demo-live, 1-4 ~ 1-9): 체험판의 자료를 받아 오는 말과 담당 의견이 실제 운용처럼
//! 읽힌다. 뉴스 공시 시세 담당은 종목 이름과 공시 종류 · 뉴스 제목을 말하고, 공시 · 뉴스 · 자료 글에 체험판 표시
//! 말("시연" · "가짜" · "실제가 아닙니다")이 없으며, 자료 자리마다 숫자가 든 값을 받는다. 담당 의견에는 종목 이름이나
//! 현재가가 들어가고 종목마다 다르다. 실제 AI · 증권사 · 자료를 부르지 않는다.

#[path = "round82/common.rs"]
pub mod common;

use std::time::Duration;

use pi_store::FactValue;

use crate::common::{Bench, HYNIX, Plan, SAMSUNG, banned_in, day, kst, talks, trades, wait_for};

/// 지켜보는 종목 이름들.
const NAMES: [&str; 3] = ["삼성전자", "SK하이닉스", "NAVER"];
/// 흔한 공시 종류를 이루는 말.
const DISCLOSURE_KINDS: [&str; 7] = [
    "실적",
    "공급계약",
    "자기주식",
    "배당",
    "투자",
    "증자",
    "주주총회",
];

/// 뉴스 공시 시세 담당의 사무실 글들.
fn scout_talks(bench: &Bench) -> Vec<String> {
    talks(&bench.store())
        .into_iter()
        .filter(|(agent, _)| agent == "news" || agent == "scout")
        .map(|(_, text)| text)
        .collect()
}

/// 그 담당의 사무실 글들.
fn talks_of(bench: &Bench, agent: &str) -> Vec<String> {
    talks(&bench.store())
        .into_iter()
        .filter(|(who, _)| who == agent)
        .map(|(_, text)| text)
        .collect()
}

/// 장중에 시계를 2분씩 옮기며 조건이 될 때까지 기다린다(체험판 공시 · 뉴스가 1분마다 온다).
async fn advance_until(bench: &Bench, what: &str, mut done: impl FnMut(&Bench) -> bool) {
    let mut at = kst(day(0), 9, 0);
    let deadline = std::time::Instant::now() + Duration::from_secs(90);
    while !done(bench) {
        assert!(
            std::time::Instant::now() < deadline,
            "시간 안에 되지 않았다: {what}"
        );
        at += chrono::Duration::minutes(2);
        bench.set(at);
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

// 검증: 1-4 1-5 1-6 1-7
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn 체험판의_공시_뉴스_자료는_종목_이름과_종류_제목_숫자를_담고_표시_말이_없다() {
    let bench = Plan::demo()
        .every(Duration::from_secs(60))
        .start(kst(day(0), 8, 55))
        .await;
    bench.ready().await;
    advance_until(&bench, "공시와 뉴스를 받아 온 말", |bench| {
        let said = scout_talks(bench);
        said.iter().any(|text| text.contains("공시"))
            && said
                .iter()
                .any(|text| text.contains("뉴스") && text.contains("가져"))
    })
    .await;
    let said = scout_talks(&bench);
    let disclosure = said.iter().find(|text| text.contains("공시")).unwrap();
    assert!(
        NAMES.iter().any(|name| disclosure.contains(name)),
        "공시 말에 종목 이름이 있다: {disclosure}"
    );
    assert!(
        DISCLOSURE_KINDS
            .iter()
            .any(|kind| disclosure.contains(kind)),
        "공시 말에 공시 종류가 있다: {disclosure}"
    );
    let news = said
        .iter()
        .find(|text| text.contains("뉴스") && text.contains("가져"))
        .unwrap();
    assert!(
        NAMES.iter().any(|name| news.contains(name)),
        "뉴스 말에 종목 이름이 있다: {news}"
    );

    // 1-6: 공시 · 뉴스 · 자료 글(사무실 글 · 담당이 받은 글 · 근거 자료)에 체험판 표시 말이 없다.
    for (_, text) in talks(&bench.store()) {
        assert_eq!(banned_in(&text), None, "사무실 글: {text}");
    }
    for prompt in bench.prompts() {
        assert_eq!(banned_in(&prompt), None, "담당이 받은 글: {prompt}");
    }
    // 1-7: 논의가 받은 자료 자리마다 숫자가 든 값이다.
    let store = bench.store();
    let mut seen = 0;
    for trade in trades(&store) {
        for fact in store.trade_facts(trade.id).unwrap() {
            let value = match &fact.value {
                FactValue::Text(text) => text.clone(),
                other => format!("{other:?}"),
            };
            let all = format!(
                "{} {} {} {}",
                fact.label, value, fact.source_name, fact.source_url
            );
            assert_eq!(banned_in(&all), None, "근거 자료: {all}");
            assert!(
                value.chars().any(|c| c.is_ascii_digit()),
                "자료 값에 숫자가 있다: {all}"
            );
            seen += 1;
        }
    }
    assert!(seen > 0, "논의가 자료를 받았다");
    bench.close().await;
}

// 검증: 1-8 1-9
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn 체험판_담당_의견은_종목_이름이나_현재가를_담고_종목마다_다르다() {
    let bench = Plan::demo().start(kst(day(0), 9, 0)).await;
    bench.ready().await;
    bench.price(SAMSUNG, 50_000).await;
    bench.price(HYNIX, 120_000).await;

    let before = talks_of(&bench, "strategy").len() + talks_of(&bench, "risk").len();
    bench
        .discuss(SAMSUNG, "새 공시: 삼성전자 영업실적 공시")
        .await;
    let strategy_a = talks_of(&bench, "strategy");
    let risk_a = talks_of(&bench, "risk");
    assert!(
        strategy_a.len() + risk_a.len() > before,
        "전략 · 리스크 담당이 의견을 냈다"
    );
    for text in strategy_a.iter().chain(risk_a.iter()) {
        assert!(
            text.contains("삼성전자") || text.contains("50,000") || text.contains("50000"),
            "의견에 종목 이름이나 현재가가 있다: {text}"
        );
        assert_eq!(banned_in(text), None, "{text}");
    }

    let seen_strategy = strategy_a.len();
    bench
        .discuss(HYNIX, "새 공시: SK하이닉스 단일판매ㆍ공급계약체결")
        .await;
    wait_for("둘째 종목의 전략 의견", || {
        talks_of(&bench, "strategy").len() > seen_strategy
    })
    .await;
    let strategy_b: Vec<String> = talks_of(&bench, "strategy")
        .into_iter()
        .skip(seen_strategy)
        .collect();
    for text in &strategy_b {
        assert!(
            !strategy_a.contains(text),
            "같은 날 두 종목의 전략 의견이 다르다: {text}"
        );
    }
    bench.close().await;
}
