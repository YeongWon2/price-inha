//! 2026-12-06 하네스 점검 개선(작업 2026-12-06-ai-harness-audit 2번 agent).
//!
//! 거절 · 잘린 답을 정상 답으로 착각하지 않는다. 도구 사용법을 시스템 글에 담는다.
//! 가짜 AI · 가짜 도구만 쓴다. 실제 AI 서버를 부르지 않는다.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use pi_agent::Clock;
use pi_agent::{
    ActionCall, Error, OrderDraft, Ports, Role, RoleConfig, TimeLimits, ToolError, Tools,
    TurnFailure, TurnRunner,
};
use pi_ai::{
    AiError, AiProvider, CompletionRequest, CompletionResponse, NoRedaction, StopReason, Usage,
};
use pi_store::{Store, UnixMillis};
use tempfile::TempDir;

const GUIDE_MARK: &str = "사용법-표시-0012: quote는 {\"symbol\": 종목 코드}를 받는다";
const TRUNCATED_MARK: &str = "잘린-글-표시-0012";

/// 한 시험의 임시 저장소.
struct Env {
    _dir: TempDir,
    store: Store,
}

impl Env {
    fn new() -> Env {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("agent.db")).unwrap();
        Env { _dir: dir, store }
    }

    /// 담당 id의 모든 세션 메시지 글을 이어 붙인 것.
    fn session_text(&self, agent: &str) -> String {
        let mut all = String::new();
        for session in self.store.sessions_of(agent).unwrap() {
            for message in self.store.session_messages(session.id).unwrap() {
                all.push_str(message.content.as_deref().unwrap_or(""));
                all.push('\n');
            }
        }
        all
    }
}

/// 고정 시계.
struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> UnixMillis {
        UnixMillis(1_763_000_000_000)
    }
}

/// 언제나 같은 글 · 같은 멈춘 이유로 답하는 가짜 AI.
struct StopAi {
    text: String,
    stop: StopReason,
    requests: Mutex<Vec<CompletionRequest>>,
}

impl StopAi {
    fn new(text: &str, stop: StopReason) -> Arc<StopAi> {
        Arc::new(StopAi {
            text: text.to_string(),
            stop,
            requests: Mutex::default(),
        })
    }

    fn requests(&self) -> Vec<CompletionRequest> {
        self.requests.lock().unwrap().clone()
    }
}

#[async_trait]
impl AiProvider for StopAi {
    async fn complete(&self, request: CompletionRequest) -> Result<CompletionResponse, AiError> {
        self.requests.lock().unwrap().push(request);
        Ok(CompletionResponse {
            text: self.text.clone(),
            stop_reason: self.stop.clone(),
            usage: Usage {
                input_tokens: 0,
                output_tokens: 0,
            },
        })
    }
}

/// 사용법을 주는 가짜 도구.
struct GuideTools;

#[async_trait]
impl Tools for GuideTools {
    fn names(&self, _role: Role) -> Vec<String> {
        vec!["quote".into()]
    }

    fn guide(&self, _role: Role) -> String {
        GUIDE_MARK.to_string()
    }

    async fn call(&self, _role: Role, call: &ActionCall) -> Result<String, ToolError> {
        Ok(format!("결과:{}", call.name))
    }

    async fn submit_order_draft(&self, _draft: &OrderDraft) -> Result<(), ToolError> {
        Ok(())
    }
}

fn ports(env: &Env, ai: Arc<StopAi>) -> Ports {
    Ports {
        ai,
        tools: Arc::new(GuideTools),
        store: env.store.clone(),
        redactor: Arc::new(NoRedaction),
        clock: Arc::new(FixedClock),
    }
}

fn config() -> RoleConfig {
    RoleConfig::new(Role::Scout, "model-harness")
}

async fn run(env: &Env, ai: Arc<StopAi>) -> Result<String, Error> {
    TurnRunner::new(ports(env, ai))
        .run_turn(
            &config(),
            TimeLimits::MARKET,
            "하네스 시험",
            "삼성전자를 보세요",
        )
        .await
        .map(|outcome| outcome.text)
}

fn cause(result: Result<String, Error>) -> TurnFailure {
    match result {
        Err(Error::RoleUnavailable { cause, .. }) => cause,
        other => panic!("응답 실패가 아니다: {other:?}"),
    }
}

// 검증: 2-1
#[tokio::test]
async fn 거절로_멈추면_다시_묻지_않고_거절_실패로_끝난다() {
    let env = Env::new();
    // 빈 답은 원래 다시 묻는다. 거절은 다시 묻지 않는다.
    let ai = StopAi::new("", StopReason::Refusal);

    let failure = cause(run(&env, ai.clone()).await);

    assert!(matches!(failure, TurnFailure::Refused), "{failure:?}");
    assert_eq!(ai.requests().len(), 1, "다시 묻지 않는다");
    assert_eq!(failure.to_string(), "AI가 요청을 거절했습니다");
}

// 검증: 2-2
#[tokio::test]
async fn 최대_토큰으로_멈추면_잘린_글을_저장하지_않고_잘림_실패로_끝난다() {
    let env = Env::new();
    let text = format!("{TRUNCATED_MARK}\n{{\"action\": \"quote\", \"args\": {{\"symbol\"");
    let ai = StopAi::new(&text, StopReason::MaxTokens);

    let failure = cause(run(&env, ai.clone()).await);

    assert!(matches!(failure, TurnFailure::Truncated), "{failure:?}");
    assert_eq!(ai.requests().len(), 1, "잘린 답으로 더 돌지 않는다");
    assert!(
        !env.session_text(Role::Scout.id()).contains(TRUNCATED_MARK),
        "잘린 글은 세션에 남기지 않는다"
    );
    assert_eq!(failure.to_string(), "답이 최대 출력 토큰에서 잘렸습니다");
}

// 검증: 2-3
#[tokio::test]
async fn 도구_포트가_준_사용법이_시스템_글에_담긴다() {
    let env = Env::new();
    let ai = StopAi::new("오늘은 볼 것이 없습니다.", StopReason::EndTurn);

    let text = run(&env, ai.clone()).await.unwrap();

    assert_eq!(text, "오늘은 볼 것이 없습니다.");
    let system = ai.requests()[0].system.clone().unwrap();
    assert!(system.contains(GUIDE_MARK), "시스템 글: {system}");
    assert!(
        system.contains("부를 수 있는 도구: quote"),
        "도구 목록도 그대로"
    );
}
