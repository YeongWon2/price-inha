//! server 91차(작업 2026-12-11-office-types, 1-1 ~ 1-4): 사무실 화면이 받는 응답(접속 스냅샷 · 말하기 응답 ·
//! 기다리는 승인 줄 · 승인 알림)의 형을 화면 형 파일(`web/src/api/types.gen.ts`)에서 서버 구조체로 만든다.
//! 응답의 칸 이름 · 값은 그대로다: 시험은 실제 응답의 칸 이름이 만든 형의 칸 이름과 같은지 본다.
//! 발판은 34차 것을 함께 쓴다(실제 AI · 증권사를 부르지 않는다).

#[path = "round36/common.rs"]
pub mod common;

use pi_approval::Subject;
use price_inha::{OFFICE_CHAT_PATH, OFFICE_PENDING_APPROVALS, web_types};
use serde_json::{Value, json};

use crate::common::{Bench, kst, monday, post};

/// 화면 형 파일(저장소 안 자리).
const TYPES_FILE: &str = "web/src/api/types.gen.ts";

/// 이 값이 `1`이면 화면 형 파일을 다시 쓴다.
const WRITE_ENV: &str = "PI_WRITE_WEB_TYPES";

async fn start() -> Bench {
    Bench::start(kst(monday(), 10, 0)).await
}

/// 객체의 칸 이름들(정렬).
fn keys_of(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value
        .as_object()
        .unwrap_or_else(|| panic!("객체여야 한다: {value}"))
        .keys()
        .cloned()
        .collect();
    keys.sort_unstable();
    keys
}

/// 만든 화면 형 파일에서 `export type NAME = { … };`의 칸 이름들(정렬). 없으면 시험이 실패한다.
fn type_keys(name: &str) -> Vec<String> {
    let made = web_types();
    let head = format!("export type {name} = {{");
    let start = made
        .find(&head)
        .unwrap_or_else(|| panic!("{name} 형이 화면 형 파일에 있어야 한다"));
    let rest = &made[start + head.len()..];
    let block = &rest[..rest.find("};").expect("형 끝")];
    let mut keys: Vec<String> = block
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with("/**") && !line.starts_with('*'))
        .flat_map(|line| line.split(", "))
        .filter_map(|part| {
            let (key, _) = part.trim().split_once(':')?;
            let key = key.trim_end_matches('?');
            (!key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
                .then(|| key.to_string())
        })
        .collect();
    keys.sort_unstable();
    keys
}

// 검증: 1-1
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 접속_스냅샷의_칸_이름은_그대로이고_스냅샷_형과_같다() {
    let bench = start().await;
    let body = bench.office().await;
    let want = [
        "agents",
        "last_seq",
        "pending",
        OFFICE_PENDING_APPROVALS,
        "progress",
        "talk",
    ];
    let mut want: Vec<String> = want.iter().map(|k| (*k).to_string()).collect();
    want.sort_unstable();
    assert_eq!(keys_of(&body), want, "옛 칸 그대로: {body}");
    assert_eq!(type_keys("OfficeSnapshot"), want);
    let agent = &body["agents"][0];
    assert_eq!(
        keys_of(agent),
        type_keys("OfficeAgentLine"),
        "담당 줄: {agent}"
    );
    assert_eq!(
        keys_of(agent),
        ["agent", "phase", "place", "reason", "work"],
        "{agent}"
    );
    bench.close().await;
}

// 검증: 1-2
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 기다리는_승인_줄은_다섯_칸이고_승인_줄_형과_같다() {
    let bench = start().await;
    bench.ask(Subject::Restart, "전체 정지 뒤 다시 시작 요청");
    let body = bench.office().await;
    let row = &body[OFFICE_PENDING_APPROVALS][0];
    let want = ["agent", "created_at", "number", "short_code", "summary"];
    assert_eq!(keys_of(row), want, "{row}");
    assert_eq!(type_keys("OfficePendingApproval"), want);
    bench.close().await;
}

// 검증: 1-3
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 말하기_응답의_칸_이름은_그대로이고_응답_형과_같다() {
    let bench = start().await;
    let reply = post(
        bench.addr(),
        OFFICE_CHAT_PATH,
        &json!({"room": "direct", "agent": "risk", "text": "지금 위험은?", "sourceMessageId": "m-91"}),
    )
    .await;
    assert_eq!(reply.status, 200, "{}", reply.text);
    let want = [
        "agent",
        "content",
        "error",
        "requestId",
        "room",
        "sourceMessageId",
        "status",
        "updatedAt",
    ];
    assert_eq!(keys_of(&reply.body), want, "{}", reply.body);
    assert_eq!(reply.body["status"], "queued");
    assert_eq!(type_keys("ChatResponse"), want);
    bench.close().await;
}

// 검증: 1-4
#[test]
fn 화면_형_파일은_사무실_응답_형에서_만든_것과_같다() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(TYPES_FILE);
    let made = web_types();
    for name in [
        "OfficeSnapshot",
        "OfficeAgentLine",
        "OfficePendingApproval",
        "ChatResponse",
        "OfficeApproval",
    ] {
        assert!(
            made.contains(&format!("export type {name} ")),
            "{name} 형이 있어야 한다:\n{made}"
        );
    }
    if std::env::var(WRITE_ENV).as_deref() == Ok("1") {
        std::fs::write(&path, &made).expect("화면 형 파일을 써야 한다");
    }
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        committed == made,
        "{TYPES_FILE} 이 서버 응답 형과 다르다 — 다시 만들기: {WRITE_ENV}=1 cargo test -p price-inha --test round91 화면_형"
    );
}
