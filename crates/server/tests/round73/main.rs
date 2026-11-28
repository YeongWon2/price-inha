//! server 49차(server 48차 남은 것 · 보안 검토 5): 시연에서 확인 없이 받아 둔 키가 다음 시연이 아닌 실행의 확인에서
//! 거절되면, 공급자 키만이 아니라 증권사 · AI API 키도 비밀 보관소에서 **지운다**(`removed`). 안내는
//! "시연에서 받아 둔 ○○ 키가 확인되지 않아 지웠습니다 — 다시 등록하세요". `held`(남긴 채 쓰지 않음)는 지우기가
//! 실패한 경우에만 남는다.
//!
//! 가짜 바깥 서버 · 조립 도우미는 round72의 것을 그대로 쓴다. 실제 증권사 · AI 서버를 부르지 않는다.

#[path = "../round72/common.rs"]
pub mod common;

use std::path::Path;

use price_inha::{App, NOTICES_PATH, SETUP_KEYS_PATH, SETUP_PATH, UNVERIFIED_REMOVED};
use serde_json::{Value, json};

use crate::common::{
    AI_KEY, Answer, BROKER_ID, BROKER_SECRET, Outside, QUIET, ai_body, assembly, broker_body, call,
    demo_settings, eventually, live_settings,
};

/// `run --demo`로 띄워 `bodies`를 차례로 등록하고 끈다. 시연은 바깥에 닿지 않는다.
async fn register_in_demo(home: &Path, bodies: &[Value]) {
    let outside = Outside::silent().await;
    let settings = demo_settings(home);
    let built = assembly(&settings, &outside);
    let app = App::launch_run(settings, built).await.unwrap();
    for body in bodies {
        let (status, reply) = call(app.local_addr(), SETUP_KEYS_PATH, Some(body)).await;
        assert_eq!(status, 200, "{reply}");
        assert_eq!(reply["trial"], json!(true), "{reply}");
    }
    app.shutdown().await.unwrap();
    assert_eq!(outside.total().await, 0, "시연은 바깥에 닿지 않는다");
}

/// 설정 상태의 `unverified` 칸에서 그 항목(없으면 `Null`).
fn unverified_of(setup: &Value, item: &str) -> Value {
    setup["unverified"]
        .as_array()
        .and_then(|list| list.iter().find(|entry| entry["item"] == json!(item)))
        .cloned()
        .unwrap_or(Value::Null)
}

fn item_registered(setup: &Value, name: &str) -> bool {
    setup["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["name"] == json!(name) && item["registered"] == json!(true))
}

/// 보관 폴더(바로 아래 파일들)에서 `needle` 바이트가 든 파일 이름들.
fn files_containing(home: &Path, needle: &str) -> Vec<String> {
    std::fs::read_dir(home)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .filter(|path| {
            std::fs::read(path)
                .unwrap()
                .windows(needle.len())
                .any(|window| window == needle.as_bytes())
        })
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect()
}

/// 알림 목록에서 "시연에서 받아 둔"과 `label`이 함께 든 알림 수.
async fn count_notices(addr: std::net::SocketAddr, label: &str) -> usize {
    let (_, list) = call(addr, &format!("{NOTICES_PATH}?max=200"), None).await;
    list.as_array().map_or(0, |list| {
        list.iter()
            .filter(|notice| {
                let body = notice["body"].as_str().unwrap_or_default();
                body.contains("시연에서 받아 둔") && body.contains(label)
            })
            .count()
    })
}

/// 그 항목이 `removed`이고 안내가 "…확인되지 않아 지웠습니다 — 다시 등록하세요"인지 본다.
fn assert_removed(setup: &Value, item: &str, label: &str) {
    let entry = unverified_of(setup, item);
    assert_eq!(entry["state"], json!(UNVERIFIED_REMOVED), "{item}: {setup}");
    let message = entry["message"].as_str().unwrap_or_default();
    assert_eq!(
        message,
        format!("시연에서 받아 둔 {label} 키가 확인되지 않아 지웠습니다 — 다시 등록하세요"),
        "{item}"
    );
}

// 검증: E56, N8
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 거절된_증권사와_인공지능_키는_보관소에서_지우고_지웠다고_안내한다() {
    let dir = tempfile::tempdir().unwrap();
    register_in_demo(dir.path(), &[broker_body(), ai_body()]).await;
    let outside = Outside::start(Answer::Reject, Answer::Reject, Answer::Down).await;
    let settings = live_settings(dir.path());
    let built = assembly(&settings, &outside);
    let app = App::launch_run(settings, built).await.unwrap();
    tokio::time::sleep(QUIET).await;

    let (_, setup) = call(app.local_addr(), SETUP_PATH, None).await;
    assert_removed(&setup, "broker", "증권사");
    assert_removed(&setup, "ai_api_key", "AI API");
    assert!(
        !item_registered(&setup, "broker"),
        "거절된 증권사 키는 지웠다: {setup}"
    );
    assert!(
        !item_registered(&setup, "ai_api_key"),
        "거절된 AI API 키는 지웠다: {setup}"
    );
    for value in [BROKER_ID, BROKER_SECRET, AI_KEY] {
        assert_eq!(
            files_containing(dir.path(), value),
            Vec::<String>::new(),
            "거절된 키 값이 보관 폴더에 남으면 안 된다"
        );
    }
    let calls = outside.broker_calls().await;
    assert_eq!(calls.len(), 1, "증권사에는 확인 한 번뿐이다: {calls:?}");
    assert_eq!(outside.requests(1).await.len(), 1, "AI도 확인 한 번뿐이다");
    let noticed = eventually(|| async {
        count_notices(app.local_addr(), "증권사").await == 1
            && count_notices(app.local_addr(), "AI API").await == 1
    })
    .await;
    assert!(noticed, "거절은 칸마다 알림 한 번");
    app.shutdown().await.unwrap();
}

// 검증: E56
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 지운_키는_다시_켜도_지운_채로_안내하고_바깥에_묻지_않는다() {
    let dir = tempfile::tempdir().unwrap();
    register_in_demo(dir.path(), &[broker_body(), ai_body()]).await;
    let first = Outside::start(Answer::Reject, Answer::Reject, Answer::Down).await;
    let settings = live_settings(dir.path());
    let built = assembly(&settings, &first);
    let app = App::launch_run(settings, built).await.unwrap();
    tokio::time::sleep(QUIET).await;
    app.shutdown().await.unwrap();

    let again = Outside::start(Answer::Accept, Answer::Accept, Answer::Down).await;
    let settings = live_settings(dir.path());
    let built = assembly(&settings, &again);
    let app = App::launch_run(settings, built).await.unwrap();
    tokio::time::sleep(QUIET).await;
    let (_, setup) = call(app.local_addr(), SETUP_PATH, None).await;
    assert_removed(&setup, "broker", "증권사");
    assert_removed(&setup, "ai_api_key", "AI API");
    assert!(
        again.broker_calls().await.is_empty(),
        "지운 키로 증권사에 묻지 않는다"
    );
    assert!(
        again.requests(1).await.is_empty(),
        "지운 키로 AI에 묻지 않는다"
    );
    assert_eq!(
        count_notices(app.local_addr(), "증권사").await,
        1,
        "알림은 한 번"
    );
    app.shutdown().await.unwrap();
}

// 검증: E56, E4
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 지운_뒤_실제판에서_다시_등록하면_안내가_사라지고_등록된다() {
    let dir = tempfile::tempdir().unwrap();
    register_in_demo(dir.path(), &[broker_body()]).await;
    let first = Outside::start(Answer::Reject, Answer::Down, Answer::Down).await;
    let settings = live_settings(dir.path());
    let built = assembly(&settings, &first);
    let app = App::launch_run(settings, built).await.unwrap();
    tokio::time::sleep(QUIET).await;
    app.shutdown().await.unwrap();

    let again = Outside::start(Answer::Accept, Answer::Down, Answer::Down).await;
    let settings = live_settings(dir.path());
    let built = assembly(&settings, &again);
    let app = App::launch_run(settings, built).await.unwrap();
    let (_, before) = call(app.local_addr(), SETUP_PATH, None).await;
    assert_removed(&before, "broker", "증권사");
    let (status, reply) = call(app.local_addr(), SETUP_KEYS_PATH, Some(&broker_body())).await;
    assert_eq!(status, 200, "{reply}");
    assert_eq!(reply["registered"], json!(true), "{reply}");
    let (_, after) = call(app.local_addr(), SETUP_PATH, None).await;
    assert_eq!(unverified_of(&after, "broker"), Value::Null, "{after}");
    assert!(item_registered(&after, "broker"), "{after}");
    app.shutdown().await.unwrap();
}
