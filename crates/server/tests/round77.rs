//! 근거 패널 e2e가 세션을 기다리게(작업 2026-12-07-basis-e2e-session 1번 server): 화면 API를 직접 부르는
//! (`page.request`) e2e 시험 파일은 `page.goto`로 화면을 열지 않고, 세션을 기다리는 공통 도우미로 연다.
//!
//! 저장소의 파일만 읽는다. 브라우저 · 바깥에 닿지 않는다.

use std::path::{Path, PathBuf};

fn e2e_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/e2e")
}

fn specs() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(e2e_dir()).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.ends_with(".spec.ts") {
            out.push((name, std::fs::read_to_string(&path).unwrap()));
        }
    }
    assert!(!out.is_empty(), "e2e 시험 파일이 있어야 한다");
    out
}

#[test]
fn e2e_files_that_call_the_api_open_screens_through_the_session_helper() {
    // 검증: 1-1
    let bad: Vec<String> = specs()
        .into_iter()
        .filter(|(_, text)| text.contains("page.request."))
        .filter(|(_, text)| text.contains("page.goto("))
        .map(|(name, _)| name)
        .collect();
    assert!(
        bad.is_empty(),
        "API를 직접 부르는 e2e 파일은 openWithSession으로 화면을 연다: {bad:?}"
    );
}

#[test]
fn the_session_helper_waits_for_the_session_response() {
    // 검증: 1-1
    let text = std::fs::read_to_string(e2e_dir().join("support/fixtures.ts")).unwrap();
    let start = text
        .find("export async function openWithSession(")
        .expect("openWithSession 도우미가 있어야 한다");
    let body = &text[start..];
    let body = &body[..body.find("\n}\n").expect("도우미 끝")];
    let wait = body
        .find("waitForResponse(")
        .expect("세션 응답을 기다려야 한다");
    let goto = body.find("page.goto(").expect("화면을 열어야 한다");
    assert!(
        wait < goto,
        "화면을 열기 전에 세션 응답 기다리기를 걸어야 한다(놓치지 않게)"
    );
    assert!(
        body.contains("/api/session"),
        "기다리는 응답은 POST /api/session 이다"
    );
}
