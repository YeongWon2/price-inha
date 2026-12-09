//! server 81차(작업 2026-12-09-demo-fixed-keys): 체험판은 가짜 키가 이미 등록된 채로 돈다.
//! 설정 상태 · 진단은 키가 모두 등록됨이고, 키 등록 · AI 연결 바꾸기는 "체험판은 키를 바꿀 수 없다"로 거절되며
//! 보관 폴더에 키 파일이 생기지 않는다. 발판은 round67의 도우미를 그대로 쓴다(그 폴더는 고치지 않는다).
//! 실제 AI · 증권사 · 자료를 부르지 않는다(바깥 주소 자리는 모두 로컬 가짜 서버).

#[path = "round67/common.rs"]
pub mod common;

use std::net::SocketAddr;

use price_inha::{
    App, DemoRequest, SETUP_AI_PATH, SETUP_DOCTOR_PATH, SETUP_KEYS_PATH, SETUP_PATH,
    SETUP_PROVIDERS_PATH, SETUP_SLOTS_PATH, start_demo,
};
use serde_json::{Value, json};

use crate::common::{Outside, Recorder, STEP, assembly, demo_run_settings};

fn origin_of(addr: SocketAddr) -> String {
    format!("http://127.0.0.1:{}", addr.port())
}

async fn login(addr: SocketAddr) -> String {
    let origin = origin_of(addr);
    let reply = reqwest::Client::new()
        .post(format!("{origin}{}", pi_gate::SESSION_PATH))
        .header("Origin", &origin)
        .send()
        .await
        .expect("세션 요청이 닿아야 한다");
    let raw = reply
        .headers()
        .get("set-cookie")
        .expect("세션 쿠키가 있어야 한다")
        .to_str()
        .unwrap()
        .to_string();
    raw.split(';').next().unwrap().trim().to_string()
}

/// 세션을 받아 같은 출처에서 부른다(`body`가 있으면 POST). (상태, JSON 본문).
async fn call(addr: SocketAddr, path: &str, body: Option<&Value>) -> (u16, Value) {
    let cookie = login(addr).await;
    let client = reqwest::Client::new();
    let url = format!("{}{path}", origin_of(addr));
    let request = match body {
        Some(body) => client
            .post(url)
            .header("Content-Type", "application/json")
            .body(body.to_string()),
        None => client.get(url),
    };
    let reply = request
        .header("Cookie", cookie)
        .header("Origin", origin_of(addr))
        .send()
        .await
        .expect("요청이 닿아야 한다");
    let status = reply.status().as_u16();
    let bytes = reply.bytes().await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// `price-inha demo`로 체험판을 띄운다.
async fn start_trial(home: &std::path::Path, outside: &Outside) -> App {
    let settings = demo_run_settings(home);
    let built = assembly(&settings, outside);
    let mut printed = Vec::new();
    let request = DemoRequest { no_open: true };
    tokio::time::timeout(
        STEP,
        start_demo(
            settings,
            built,
            &request,
            &mut printed,
            &Recorder::default(),
        ),
    )
    .await
    .expect("시간 안에 떠야 한다")
    .expect("체험 서버가 떠야 한다")
}

fn item<'a>(setup: &'a Value, name: &str) -> &'a Value {
    setup["items"]
        .as_array()
        .expect("항목 목록이 있어야 한다")
        .iter()
        .find(|item| item["name"] == json!(name))
        .unwrap_or_else(|| panic!("{name} 항목이 있어야 한다: {setup}"))
}

/// 거절 답이 409이고 "체험판은 키를 바꿀 수 없다"는 글이 실려 있는가.
fn assert_fixed(status: u16, body: &Value) {
    assert_eq!(status, 409, "{body}");
    let text = body.to_string();
    assert!(text.contains("체험판"), "체험판 글이 있어야 한다: {body}");
    assert!(
        text.contains("바꿀 수 없"),
        "바꿀 수 없다는 글이 있어야 한다: {body}"
    );
}

fn broker_body() -> Value {
    json!({"item": "broker", "fields": {"client_id": "test-client-id-0081", "client_secret": "test-client-secret-not-real-81"}})
}

fn dart_body() -> Value {
    json!({"item": "dart", "fields": {"api_key": "test-dart-key-not-real-0081"}})
}

// 1-1
// 검증: E56, V54
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 체험판_설정_상태는_시작됨이고_빠진_필수_항목이_없다() {
    let dir = tempfile::tempdir().unwrap();
    let outside = Outside::start().await;
    let app = start_trial(dir.path(), &outside).await;
    let (status, setup) = call(app.local_addr(), SETUP_PATH, None).await;
    assert_eq!(status, 200, "{setup}");
    assert_eq!(setup["started"], json!(true), "{setup}");
    assert_eq!(setup["ready"], json!(true), "{setup}");
    for item in setup["items"].as_array().unwrap() {
        if item["required"] == json!(true) {
            assert_eq!(item["registered"], json!(true), "빠진 필수 항목: {item}");
        }
    }
    app.shutdown().await.unwrap();
}

// 1-2
// 검증: E56, V54
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 체험판은_증권사_키_ai_연결_바깥_키가_모두_등록됨이다() {
    let dir = tempfile::tempdir().unwrap();
    let outside = Outside::start().await;
    let app = start_trial(dir.path(), &outside).await;
    let (_, setup) = call(app.local_addr(), SETUP_PATH, None).await;
    for name in ["broker", "ai", "data"] {
        assert_eq!(
            item(&setup, name)["registered"],
            json!(true),
            "{name}: {setup}"
        );
    }
    let (status, slots) = call(app.local_addr(), SETUP_SLOTS_PATH, None).await;
    assert_eq!(status, 200, "{slots}");
    let slots = slots["slots"].as_array().expect("칸 목록");
    assert!(!slots.is_empty());
    for slot in slots {
        assert_eq!(slot["registered"], json!(true), "바깥 키 칸: {slot}");
    }
    let (status, providers) = call(app.local_addr(), SETUP_PROVIDERS_PATH, None).await;
    assert_eq!(status, 200, "{providers}");
    let providers = providers["providers"].as_array().expect("공급자 목록");
    assert!(!providers.is_empty());
    for provider in providers {
        assert_eq!(provider["registered"], json!(true), "공급자 칸: {provider}");
    }
    app.shutdown().await.unwrap();
}

// 1-3
// 검증: E56, V54
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 체험판은_지켜볼_종목이_등록됨이다() {
    let dir = tempfile::tempdir().unwrap();
    let outside = Outside::start().await;
    let app = start_trial(dir.path(), &outside).await;
    let (_, setup) = call(app.local_addr(), SETUP_PATH, None).await;
    assert_eq!(
        item(&setup, "symbols")["registered"],
        json!(true),
        "{setup}"
    );
    assert!(
        !setup["symbols"].as_array().unwrap().is_empty(),
        "지켜볼 종목이 있어야 한다: {setup}"
    );
    app.shutdown().await.unwrap();
}

// 1-4
// 검증: E56, V54
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 체험판_진단의_키_등록은_문제_없음이다() {
    let dir = tempfile::tempdir().unwrap();
    let outside = Outside::start().await;
    let app = start_trial(dir.path(), &outside).await;
    let (status, doctor) = call(app.local_addr(), SETUP_DOCTOR_PATH, None).await;
    assert_eq!(status, 200, "{doctor}");
    let keys = doctor["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["key"] == json!("keys"))
        .cloned()
        .expect("키 등록 항목이 있어야 한다");
    assert_eq!(keys["status"], json!("ok"), "{keys}");
    assert_eq!(keys["todo"], Value::Null, "{keys}");
    app.shutdown().await.unwrap();
}

// 1-5
// 검증: E56, C3, V54
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 체험판에서_증권사_키_바깥_키_등록은_거절된다() {
    let dir = tempfile::tempdir().unwrap();
    let outside = Outside::start().await;
    let app = start_trial(dir.path(), &outside).await;
    let (status, body) = call(app.local_addr(), SETUP_KEYS_PATH, Some(&broker_body())).await;
    assert_fixed(status, &body);
    let (status, body) = call(app.local_addr(), SETUP_KEYS_PATH, Some(&dart_body())).await;
    assert_fixed(status, &body);
    app.shutdown().await.unwrap();
}

// 1-6
// 검증: E56, V54
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 체험판에서_ai_연결_바꾸기는_거절된다() {
    let dir = tempfile::tempdir().unwrap();
    let outside = Outside::start().await;
    let app = start_trial(dir.path(), &outside).await;
    let body = json!({"method": "api_key"});
    let (status, reply) = call(app.local_addr(), SETUP_AI_PATH, Some(&body)).await;
    assert_fixed(status, &reply);
    app.shutdown().await.unwrap();
}

// 1-7
// 검증: E56, C3
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 체험판에서_거절한_키는_보관_폴더에_파일로_남지_않는다() {
    let dir = tempfile::tempdir().unwrap();
    let outside = Outside::start().await;
    let app = start_trial(dir.path(), &outside).await;
    let _ = call(app.local_addr(), SETUP_KEYS_PATH, Some(&broker_body())).await;
    let _ = call(app.local_addr(), SETUP_KEYS_PATH, Some(&dart_body())).await;
    app.shutdown().await.unwrap();
    assert!(
        !dir.path().join(pi_secrets::ENV_FILE).exists(),
        "체험판은 키 파일을 쓰지 않는다"
    );
}
