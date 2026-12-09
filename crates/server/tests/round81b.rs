//! server 81차 b(작업 2026-12-09-demo-fixed-keys): 실제판은 그대로다 — 키가 없으면 증권사 키가 빠진 필수 항목이다.
//! 지금 동작을 잠근다. 발판은 round67의 도우미를 그대로 쓴다(그 폴더는 고치지 않는다).
//! 실제 AI · 증권사 · 자료를 부르지 않는다(바깥 주소 자리는 모두 로컬 가짜 서버).

#[path = "round67/common.rs"]
pub mod common;

use std::net::SocketAddr;

use price_inha::{App, SETUP_PATH, Settings};
use serde_json::{Value, json};

use crate::common::{Outside, args, assembly, no_env};

fn origin_of(addr: SocketAddr) -> String {
    format!("http://127.0.0.1:{}", addr.port())
}

async fn get(addr: SocketAddr, path: &str) -> (u16, Value) {
    let origin = origin_of(addr);
    let client = reqwest::Client::new();
    let reply = client
        .post(format!("{origin}{}", pi_gate::SESSION_PATH))
        .header("Origin", &origin)
        .send()
        .await
        .expect("세션 요청이 닿아야 한다");
    let cookie = reply
        .headers()
        .get("set-cookie")
        .expect("세션 쿠키가 있어야 한다")
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .trim()
        .to_string();
    let reply = client
        .get(format!("{origin}{path}"))
        .header("Cookie", cookie)
        .header("Origin", &origin)
        .send()
        .await
        .expect("요청이 닿아야 한다");
    let status = reply.status().as_u16();
    (status, reply.json().await.unwrap_or(Value::Null))
}

// 1-8
// 검증: V54
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 실제판에서_키가_없으면_증권사_키가_빠진_필수_항목이다() {
    let dir = tempfile::tempdir().unwrap();
    let outside = Outside::start().await;
    let home = dir.path().to_str().unwrap();
    let list = ["--home", home, "--port", "0", "--interval-ms", "50"];
    let settings = Settings::parse(&args(&list), &no_env, None).expect("설정을 읽어야 한다");
    let built = assembly(&settings, &outside);
    let app = App::launch_run(settings, built).await.unwrap();
    let (status, setup) = get(app.local_addr(), SETUP_PATH).await;
    assert_eq!(status, 200, "{setup}");
    assert_eq!(setup["ready"], json!(false), "{setup}");
    assert!(
        setup.get("trial").is_none(),
        "실제판에는 trial이 없다: {setup}"
    );
    let broker = setup["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["name"] == json!("broker"))
        .cloned()
        .unwrap();
    assert_eq!(broker["required"], json!(true), "{setup}");
    assert_eq!(broker["registered"], json!(false), "{setup}");
    app.shutdown().await.unwrap();
}
