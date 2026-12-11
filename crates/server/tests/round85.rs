//! server 85차(작업 2026-12-11-team-types, 1-1 ~ 1-3): 팀 상태 읽기(`GET /api/team`)에 "전체 정지"(`can_stop`) ·
//! "다시 시작"(`can_restart`) 단추를 띄울지를 서버가 정해 싣고, 화면 형 파일(`web/src/api/types.gen.ts`)은 서버
//! 구조체에서 만든다. 실제 AI · 증권사를 부르지 않는다(아무도 듣지 않는 로컬 주소 · 시연 모드).

#[path = "round29/common.rs"]
pub mod common;

use pi_store::{TeamCause, TeamChange, TeamState};
use price_inha::{TEAM_PATH, web_types};
use serde_json::{Value, json};

use crate::common::{Bench, get, now_ms};

/// 화면 형 파일(저장소 안 자리).
const TYPES_FILE: &str = "web/src/api/types.gen.ts";

/// 이 값이 `1`이면 화면 형 파일을 다시 쓴다.
const WRITE_ENV: &str = "PI_WRITE_WEB_TYPES";

async fn team(bench: &Bench) -> Value {
    let reply = get(bench.addr(), TEAM_PATH, None).await;
    assert_eq!(reply.status, 200, "읽기: {}", reply.text);
    reply.body
}

/// 팀 상태를 바꾼다(저장소 규칙대로).
fn change(bench: &Bench, to: TeamState, cause: TeamCause, owner_approved: bool) {
    bench
        .store()
        .change_team_state(TeamChange {
            to,
            at: now_ms(),
            cause,
            detail: "시험".to_string(),
            owner_approved,
        })
        .unwrap();
    assert_eq!(bench.store().team_state().unwrap(), to);
}

// 검증: 1-1
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 전체_정지가_아니면_전체_정지할_수_있고_다시_시작할_수_없다고_실린다() {
    let bench = Bench::start().await;
    let resting = team(&bench).await;
    assert_eq!(resting["state"], json!("resting"), "{resting}");
    assert_eq!(resting["can_stop"], json!(true), "{resting}");
    assert_eq!(resting["can_restart"], json!(false), "{resting}");

    change(&bench, TeamState::Operating, TeamCause::TradingStart, false);
    let operating = team(&bench).await;
    assert_eq!(operating["state"], json!("operating"), "{operating}");
    assert_eq!(operating["can_stop"], json!(true), "{operating}");
    assert_eq!(operating["can_restart"], json!(false), "{operating}");
    bench.close().await;
}

// 검증: 1-2
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 전체_정지면_다시_시작할_수_있고_전체_정지할_수_없다고_실린다() {
    let bench = Bench::start().await;
    change(&bench, TeamState::FullStop, TeamCause::OwnerStop, true);
    let stopped = team(&bench).await;
    assert_eq!(stopped["state"], json!("full_stop"), "{stopped}");
    assert_eq!(stopped["stop_cause"], json!("owner_stop"), "{stopped}");
    assert_eq!(stopped["can_restart"], json!(true), "{stopped}");
    assert_eq!(stopped["can_stop"], json!(false), "{stopped}");
    bench.close().await;
}

// 검증: 1-3
#[test]
fn 화면_형_파일은_팀_상태_응답_형에서_만든_것과_같다() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(TYPES_FILE);
    let made = web_types();
    for name in ["TeamReply", "TeamStateName", "DayPlanName", "StopCauseName"] {
        assert!(
            made.contains(&format!("export type {name} ")),
            "{name} 형이 있어야 한다:\n{made}"
        );
    }
    assert!(made.contains("can_restart: boolean"), "{made}");
    if std::env::var(WRITE_ENV).as_deref() == Ok("1") {
        std::fs::write(&path, &made).expect("화면 형 파일을 써야 한다");
    }
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        committed == made,
        "{TYPES_FILE} 이 서버 응답 형과 다르다 — 다시 만들기: {WRITE_ENV}=1 cargo test -p price-inha --test round85 화면_형"
    );
}
