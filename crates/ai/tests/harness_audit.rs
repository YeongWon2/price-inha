//! 2026-12-06 하네스 점검 개선(작업 2026-12-06-ai-harness-audit 1번 ai).
//!
//! 캐시 · 사용량 기록 · adaptive thinking · thinking 블록 되돌리기 · effort · 서버 쪽 대체 모델.
//! 로컬 가짜 서버(wiremock)만 쓴다. 실제 AI 서버를 부르지 않는다.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use pi_ai::{
    AiProvider, AnthropicConfig, AnthropicProvider, CallUsage, CompletionRequest, Credential,
    CredentialSource, Effort, Message, Role, Secret, StopReason, UsageSink,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const TEST_API_KEY: &str = "SIHEOM-AI-KEY-0012";
const THINKING_MODEL: &str = "claude-sonnet-5-5";
const OLD_MODEL: &str = "claude-haiku-4-5";
const NO_FALLBACK_MODEL: &str = "claude-haiku-5-5";
const BINDING_BETA: &str = "thinking-binding-controls-2026-08-01";
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

struct FixedSource;

#[async_trait]
impl CredentialSource for FixedSource {
    async fn current(&self) -> Option<Credential> {
        Some(Credential::ApiKey(Secret::new(TEST_API_KEY)))
    }
}

/// 받은 사용량을 모아 두는 기록 자리.
#[derive(Default)]
struct Collect(Mutex<Vec<CallUsage>>);

impl UsageSink for Collect {
    fn record(&self, call: &CallUsage) {
        self.0.lock().unwrap().push(call.clone());
    }
}

fn config_for(base_url: &str) -> AnthropicConfig {
    AnthropicConfig {
        base_url: base_url.to_string(),
        timeout: Duration::from_secs(5),
        max_retries: 0,
        retry_base_delay: Duration::from_millis(1),
    }
}

fn provider(server: &MockServer) -> AnthropicProvider {
    AnthropicProvider::new(config_for(&server.uri()), Arc::new(FixedSource))
}

fn request_for(model: &str, assistant: &str) -> CompletionRequest {
    CompletionRequest {
        model: model.to_string(),
        system: Some("너는 시험용 도우미다.".to_string()),
        messages: vec![
            Message {
                role: Role::User,
                content: "첫 질문".to_string(),
            },
            Message {
                role: Role::Assistant,
                content: assistant.to_string(),
            },
            Message {
                role: Role::User,
                content: "둘째 질문".to_string(),
            },
        ],
        max_tokens: 321,
    }
}

fn single_request(model: &str) -> CompletionRequest {
    CompletionRequest {
        model: model.to_string(),
        system: None,
        messages: vec![Message {
            role: Role::User,
            content: "첫 질문".to_string(),
        }],
        max_tokens: 321,
    }
}

/// 공식 문서의 Message 응답 모양. `content`는 그대로 넣는다.
fn body_with(content: Value, stop_reason: &str, usage: Value) -> Value {
    json!({
        "id": "msg_siheom_0012",
        "type": "message",
        "role": "assistant",
        "model": THINKING_MODEL,
        "content": content,
        "stop_reason": stop_reason,
        "stop_sequence": null,
        "usage": usage
    })
}

fn plain_usage() -> Value {
    json!({"input_tokens": 10, "output_tokens": 3})
}

fn text_content(text: &str) -> Value {
    json!([{"type": "text", "text": text}])
}

async fn mount(server: &MockServer, body: Value) {
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn sent(server: &MockServer) -> Vec<Request> {
    server.received_requests().await.unwrap()
}

fn body_json(request: &Request) -> Value {
    serde_json::from_slice(&request.body).unwrap()
}

/// `anthropic-beta` 헤더의 값들(쉼표로 이은 것을 나눈다).
fn betas(request: &Request) -> Vec<String> {
    request
        .headers
        .get_all("anthropic-beta")
        .iter()
        .flat_map(|value| value.to_str().unwrap().split(','))
        .map(|beta| beta.trim().to_string())
        .filter(|beta| !beta.is_empty())
        .collect()
}

// 검증: 1-1
#[tokio::test]
async fn 요청_본문_맨_위에_캐시_표시가_담긴다() {
    let server = MockServer::start().await;
    mount(
        &server,
        body_with(text_content("답"), "end_turn", plain_usage()),
    )
    .await;

    provider(&server)
        .complete(single_request(OLD_MODEL))
        .await
        .unwrap();

    let body = body_json(&sent(&server).await[0]);
    assert_eq!(body["cache_control"], json!({"type": "ephemeral"}));
}

// 검증: 1-2
#[tokio::test]
async fn 사용량_기록_자리에_호출마다_캐시_토큰까지_넘긴다() {
    let server = MockServer::start().await;
    let usage = json!({
        "input_tokens": 12,
        "output_tokens": 34,
        "cache_creation_input_tokens": 7,
        "cache_read_input_tokens": 5
    });
    mount(&server, body_with(text_content("답"), "max_tokens", usage)).await;
    let sink = Arc::new(Collect::default());
    let provider = provider(&server).with_usage_sink(sink.clone());

    provider.complete(single_request(OLD_MODEL)).await.unwrap();
    provider.complete(single_request(OLD_MODEL)).await.unwrap();

    let calls = sink.0.lock().unwrap().clone();
    assert_eq!(calls.len(), 2, "호출마다 한 번");
    let call = &calls[0];
    assert_eq!(call.model, THINKING_MODEL, "응답이 알려 준 모델");
    assert_eq!(call.input_tokens, 12);
    assert_eq!(call.output_tokens, 34);
    assert_eq!(call.cache_creation_input_tokens, 7);
    assert_eq!(call.cache_read_input_tokens, 5);
    assert_eq!(call.stop_reason, StopReason::MaxTokens);

    // 캐시 칸이 없는 응답은 0으로 센다.
    let server = MockServer::start().await;
    mount(
        &server,
        body_with(text_content("답"), "end_turn", plain_usage()),
    )
    .await;
    let sink = Arc::new(Collect::default());
    let provider = self::provider(&server).with_usage_sink(sink.clone());
    provider.complete(single_request(OLD_MODEL)).await.unwrap();
    let call = sink.0.lock().unwrap()[0].clone();
    assert_eq!(call.cache_creation_input_tokens, 0);
    assert_eq!(call.cache_read_input_tokens, 0);
}

// 검증: 1-3
#[tokio::test]
async fn thinking_모델이면_adaptive와_묶음_설정과_beta를_보낸다() {
    let server = MockServer::start().await;
    mount(
        &server,
        body_with(text_content("답"), "end_turn", plain_usage()),
    )
    .await;

    provider(&server)
        .complete(single_request(THINKING_MODEL))
        .await
        .unwrap();

    let request = &sent(&server).await[0];
    let body = body_json(request);
    assert_eq!(
        body["thinking"],
        json!({
            "type": "adaptive",
            "block_binding": {"prefix_mismatch_behavior": "drop_block"}
        })
    );
    assert!(betas(request).contains(&BINDING_BETA.to_string()));
}

// 검증: 1-4
#[tokio::test]
async fn thinking을_받지_않는_모델이면_thinking과_beta를_보내지_않는다() {
    let server = MockServer::start().await;
    mount(
        &server,
        body_with(text_content("답"), "end_turn", plain_usage()),
    )
    .await;

    provider(&server)
        .with_effort(Effort::High)
        .complete(single_request(OLD_MODEL))
        .await
        .unwrap();

    let request = &sent(&server).await[0];
    let body = body_json(request);
    assert!(
        body.get("thinking").is_none(),
        "thinking: {:?}",
        body["thinking"]
    );
    assert!(
        body.get("output_config").is_none(),
        "effort도 보내지 않는다"
    );
    assert!(body.get("fallbacks").is_none());
    assert!(betas(request).is_empty(), "beta: {:?}", betas(request));
}

// 검증: 1-5
#[tokio::test]
async fn 앞선_응답과_같은_글의_assistant_메시지는_내용_블록을_그대로_되돌려_보낸다() {
    let server = MockServer::start().await;
    let blocks = json!([
        {"type": "thinking", "thinking": "", "signature": "siheom-signature-0012"},
        {"type": "text", "text": "첫 답"}
    ]);
    mount(
        &server,
        body_with(blocks.clone(), "end_turn", plain_usage()),
    )
    .await;
    let provider = provider(&server);

    let first = provider
        .complete(single_request(THINKING_MODEL))
        .await
        .unwrap();
    assert_eq!(first.text, "첫 답");
    provider
        .complete(request_for(THINKING_MODEL, "첫 답"))
        .await
        .unwrap();
    provider
        .complete(request_for(THINKING_MODEL, "다른 답"))
        .await
        .unwrap();

    let requests = sent(&server).await;
    let replayed = body_json(&requests[1]);
    assert_eq!(replayed["messages"][1]["role"], "assistant");
    assert_eq!(
        replayed["messages"][1]["content"], blocks,
        "블록을 바꾸지 않는다"
    );
    let other = body_json(&requests[2]);
    assert_eq!(
        other["messages"][1]["content"],
        json!("다른 답"),
        "모르는 글은 그대로"
    );
}

// 검증: 1-6
#[tokio::test]
async fn effort를_정하면_thinking_모델에_output_config로_보낸다() {
    let server = MockServer::start().await;
    mount(
        &server,
        body_with(text_content("답"), "end_turn", plain_usage()),
    )
    .await;

    provider(&server)
        .with_effort(Effort::Low)
        .complete(single_request(THINKING_MODEL))
        .await
        .unwrap();
    provider(&server)
        .complete(single_request(THINKING_MODEL))
        .await
        .unwrap();

    let requests = sent(&server).await;
    assert_eq!(
        body_json(&requests[0])["output_config"],
        json!({"effort": "low"})
    );
    let unset = body_json(&requests[1]);
    assert!(
        unset.get("output_config").is_none(),
        "안 정하면 보내지 않는다: {:?}",
        unset["output_config"]
    );
    for (effort, name) in [
        (Effort::Medium, "medium"),
        (Effort::High, "high"),
        (Effort::XHigh, "xhigh"),
        (Effort::Max, "max"),
    ] {
        assert_eq!(effort.as_str(), name);
    }
}

// 검증: 1-7
#[tokio::test]
async fn 대체_모델을_받는_모델이면_fallbacks_default와_beta를_보낸다() {
    let server = MockServer::start().await;
    mount(
        &server,
        body_with(text_content("답"), "end_turn", plain_usage()),
    )
    .await;

    provider(&server)
        .complete(single_request(THINKING_MODEL))
        .await
        .unwrap();

    let request = &sent(&server).await[0];
    assert_eq!(body_json(request)["fallbacks"], json!("default"));
    let betas = betas(request);
    assert!(
        betas.contains(&FALLBACK_BETA.to_string()),
        "beta: {betas:?}"
    );
    assert!(betas.contains(&BINDING_BETA.to_string()), "beta: {betas:?}");
}

// 검증: 1-8
#[tokio::test]
async fn 대체_모델을_받지_않는_모델이면_fallbacks를_보내지_않는다() {
    let server = MockServer::start().await;
    mount(
        &server,
        body_with(text_content("답"), "end_turn", plain_usage()),
    )
    .await;

    provider(&server)
        .complete(single_request(NO_FALLBACK_MODEL))
        .await
        .unwrap();

    let request = &sent(&server).await[0];
    let body = body_json(request);
    assert!(
        body.get("fallbacks").is_none(),
        "fallbacks: {:?}",
        body["fallbacks"]
    );
    assert!(!betas(request).contains(&FALLBACK_BETA.to_string()));
    assert!(
        body.get("thinking").is_some(),
        "Haiku 5.5는 thinking 모델이다"
    );
}
