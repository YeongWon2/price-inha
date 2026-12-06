//! 2026-12-06 하네스 점검 개선(작업 2026-12-06-ai-harness-audit 3번 server): 담당 시스템 글에 도구 사용법
//! (`knowledge_search` 인자 모양)과 고장 신고 도구(`report_problem`)가 담기고, 고장 신고는 언제나 같은 고정
//! 확인 글을 돌려준다.
//!
//! 잠긴 테스트 파일을 고치지 않으려고 따로 둔 최상위 테스트 바이너리다. 조립 도우미는 round12의 것을 그대로
//! 쓴다. AI는 시연 모드의 가짜 공급자, 자료는 로컬 가짜 서버, 계좌는 모의계좌뿐이다.
//! 실제 증권사 · AI · 자료 서버를 부르지 않는다.

#[path = "../round12/common.rs"]
pub mod common;

use pi_agent::Role;
use price_inha::{DemoTurn, KNOWLEDGE_TOOL};
use serde_json::json;

use crate::common::*;

const REPORT_TOOL: &str = "report_problem";
const RESULT_HEAD: &str = "[도구 결과 report_problem]";

/// 팀장의 지켜보기 판단.
fn watch_verdict() -> String {
    json!({"decision": "watch", "reason": "더 지켜본다", "revisit": "실적 발표 뒤"}).to_string()
}

fn report(problem: &str) -> String {
    json!({"action": REPORT_TOOL, "args": {"problem": problem}}).to_string()
}

// 검증: 3-1
#[tokio::test]
async fn 담당_시스템_글에_지식_검색_인자_모양과_고장_신고_도구가_담긴다() {
    let bench = Bench::start(kst(monday(), 10, 0)).await;
    bench.ready().await;
    bench.script(DemoTurn::Verdict, &watch_verdict());
    bench.quote(HYNIX, ENTRY, bench.now()).await;

    bench.crew().discuss(HYNIX, "도구 사용법").await.unwrap();

    let systems = bench.ai().systems();
    let scout = systems
        .iter()
        .find(|system| system.contains("담당 id: scout"))
        .expect("뉴스 공시 시세 담당의 시스템 글");
    let tools_line = scout
        .lines()
        .find(|line| line.starts_with("부를 수 있는 도구: "))
        .expect("도구 목록 줄");
    assert!(tools_line.contains(KNOWLEDGE_TOOL), "{tools_line}");
    assert!(tools_line.contains(REPORT_TOOL), "{tools_line}");
    for shape in ["\"mode\"", "keyword", "condition", "semantic", "\"query\""] {
        assert!(scout.contains(shape), "인자 모양 {shape}: {scout}");
    }
    assert!(scout.contains("\"problem\""), "고장 신고 인자: {scout}");
    bench.close().await;
}

// 검증: 3-2
#[tokio::test]
async fn 고장_신고를_부르면_매번_같은_고정_확인_글을_받는다() {
    let bench = Bench::start(kst(monday(), 10, 0)).await;
    bench.ready().await;
    bench.script(DemoTurn::Verdict, &watch_verdict());
    let ai = bench.ai();
    ai.script_once(DemoTurn::Talk(Role::Scout), report("공시 자료가 비어 있다"));
    ai.script_once(DemoTurn::Talk(Role::Scout), report("시세가 오래됐다"));
    bench.quote(HYNIX, ENTRY, bench.now()).await;

    bench.crew().discuss(HYNIX, "고장 신고").await.unwrap();

    let results: Vec<String> = ai
        .prompts()
        .into_iter()
        .filter(|prompt| prompt.contains(RESULT_HEAD))
        .collect();
    assert_eq!(results.len(), 2, "두 번 불렀다: {results:?}");
    assert_eq!(results[0], results[1], "신고 글과 상관없이 같은 확인 글");
    assert!(!results[0].contains("오류"), "{}", results[0]);
    assert!(
        !results[0].contains("공시 자료가 비어 있다"),
        "신고 글을 되돌려 주지 않는다"
    );
    bench.close().await;
}
