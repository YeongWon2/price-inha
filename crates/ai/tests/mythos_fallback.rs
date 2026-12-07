//! Mythos 5.2도 거절 대체 모델 쓰기(작업 2026-12-08-ai-mythos-fallback 1번 ai).
//!
//! 로컬 가짜 서버(wiremock)만 쓴다. 실제 AI 서버를 부르지 않는다.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use pi_ai::{
    AiProvider, AnthropicConfig, AnthropicProvider, CompletionRequest, Credential,
    CredentialSource, Message, Role, Secret,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TEST_API_KEY: &str = "SIHEOM-AI-KEY-0013";
const MYTHOS_MODEL: &str = "claude-mythos-5-2";
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

struct FixedSource;

#[async_trait]
impl CredentialSource for FixedSource {
    async fn current(&self) -> Option<Credential> {
        Some(Credential::ApiKey(Secret::new(TEST_API_KEY)))
    }
}

// 검증: 1-1
#[tokio::test]
async fn mythos_5_2_요청에는_서버_쪽_대체_모델_설정이_붙는다() {
    let server = MockServer::start().await;
    let reply = json!({
        "id": "msg_siheom_0013",
        "type": "message",
        "role": "assistant",
        "model": MYTHOS_MODEL,
        "content": [{"type": "text", "text": "답"}],
        "stop_reason": "end_turn",
        "stop_sequence": null,
        "usage": {"input_tokens": 10, "output_tokens": 3}
    });
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(reply))
        .mount(&server)
        .await;
    let config = AnthropicConfig {
        base_url: server.uri(),
        timeout: Duration::from_secs(5),
        max_retries: 0,
        retry_base_delay: Duration::from_millis(1),
    };
    let provider = AnthropicProvider::new(config, Arc::new(FixedSource));
    let request = CompletionRequest {
        model: MYTHOS_MODEL.to_string(),
        system: None,
        messages: vec![Message {
            role: Role::User,
            content: "첫 질문".to_string(),
        }],
        max_tokens: 321,
    };
    provider.complete(request).await.unwrap();

    let sent = server.received_requests().await.unwrap();
    assert_eq!(sent.len(), 1);
    let body: Value = serde_json::from_slice(&sent[0].body).unwrap();
    assert_eq!(body["fallbacks"], json!("default"));
    let betas: Vec<String> = sent[0]
        .headers
        .get_all("anthropic-beta")
        .iter()
        .flat_map(|value| value.to_str().unwrap().split(','))
        .map(|beta| beta.trim().to_string())
        .collect();
    assert!(betas.iter().any(|beta| beta == FALLBACK_BETA), "{betas:?}");
}
