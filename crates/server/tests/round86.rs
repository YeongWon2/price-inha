//! server 86차(작업 2026-12-11-team-action-types, 1-1 ~ 1-4): 다시 시작(`POST /api/team/restart`) · 전체
//! 정지(`POST /api/team/stop`)가 거절되면 까닭 글자(`error`)와 함께 화면에 보일 안내 글(`message`)을 서버가 늘
//! 싣고, 두 응답의 형은 화면 형 파일(`web/src/api/types.gen.ts`)에서 서버 구조체로 만든다. 실제 AI · 증권사를
//! 부르지 않는다(아무도 듣지 않는 로컬 주소 · 시연 모드).

#[path = "round29/common.rs"]
pub mod common;

use pi_store::{TeamCause, TeamChange, TeamState};
use price_inha::{
    RESTART_KEYS_REQUIRED, RESTART_NOT_STOPPED, STOP_ALREADY_STOPPED, TEAM_RESTART_PATH,
    TEAM_STOP_PATH, web_types,
};
use serde_json::json;

use crate::common::{Bench, Reply, now_ms, post};

/// 화면 형 파일(저장소 안 자리).
const TYPES_FILE: &str = "web/src/api/types.gen.ts";

/// 이 값이 `1`이면 화면 형 파일을 다시 쓴다.
const WRITE_ENV: &str = "PI_WRITE_WEB_TYPES";

/// 팀을 전체 정지로 바꾼다(저장소 규칙대로, 사람이 내린 정지).
fn full_stop(bench: &Bench) {
    bench
        .store()
        .change_team_state(TeamChange {
            to: TeamState::FullStop,
            at: now_ms(),
            cause: TeamCause::OwnerStop,
            detail: "시험".to_string(),
            owner_approved: true,
        })
        .unwrap();
    assert_eq!(bench.store().team_state().unwrap(), TeamState::FullStop);
}

/// 거절 응답: 409, 까닭 글자와 안내 글.
fn assert_refused(reply: &Reply, error: &str, message: &str) {
    assert_eq!(reply.status, 409, "{}", reply.text);
    assert_eq!(reply.body["error"], json!(error), "{}", reply.text);
    assert_eq!(reply.body["message"], json!(message), "{}", reply.text);
}

// 검증: 1-1
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 필수_키를_다시_등록하지_않았으면_다시_시작은_키를_먼저_등록하라는_안내와_거절된다() {
    let bench = Bench::start().await;
    full_stop(&bench);
    let reply = post(bench.addr(), TEAM_RESTART_PATH, &json!({}), None).await;
    assert_refused(
        &reply,
        RESTART_KEYS_REQUIRED,
        "증권사 키와 AI 키를 먼저 다시 등록해야 다시 시작할 수 있어요",
    );
    assert_eq!(bench.store().team_state().unwrap(), TeamState::FullStop);
    bench.close().await;
}

// 검증: 1-2
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 팀이_멈춰_있지_않으면_다시_시작은_멈춰_있지_않다는_안내와_거절된다() {
    let bench = Bench::start().await;
    assert_eq!(bench.store().team_state().unwrap(), TeamState::Resting);
    let reply = post(bench.addr(), TEAM_RESTART_PATH, &json!({}), None).await;
    assert_refused(&reply, RESTART_NOT_STOPPED, "팀이 멈춰 있지 않아요");
    bench.close().await;
}

// 검증: 1-3
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 이미_전체_정지면_전체_정지는_이미_정지라는_안내와_거절된다() {
    let bench = Bench::start().await;
    full_stop(&bench);
    let reply = post(bench.addr(), TEAM_STOP_PATH, &json!({}), None).await;
    assert_refused(&reply, STOP_ALREADY_STOPPED, "이미 전체 정지예요");
    bench.close().await;
}

// 검증: 1-4
#[test]
fn 화면_형_파일은_다시_시작_전체_정지_응답_형에서_만든_것과_같다() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(TYPES_FILE);
    let made = web_types();
    for name in ["TeamActionReply", "TeamRefusal", "TeamRefusalCode"] {
        assert!(
            made.contains(&format!("export type {name} ")),
            "{name} 형이 있어야 한다:\n{made}"
        );
    }
    assert!(made.contains("\"already_stopped\""), "{made}");
    if std::env::var(WRITE_ENV).as_deref() == Ok("1") {
        std::fs::write(&path, &made).expect("화면 형 파일을 써야 한다");
    }
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        committed == made,
        "{TYPES_FILE} 이 서버 응답 형과 다르다 — 다시 만들기: {WRITE_ENV}=1 cargo test -p price-inha --test round86 화면_형"
    );
}
