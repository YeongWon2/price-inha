//! 2026-12-07 릴리스를 파이프라인으로(작업 2026-12-07-release-pipeline 1번 server): 릴리스 워크플로
//! (`.github/workflows/release.yml`)가 태그 push로만 돌고, 바깥 액션을 커밋 지문으로 고정하고,
//! 맨 위 권한은 읽기뿐이다.
//!
//! 저장소의 파일만 읽는다. 바깥에 닿지 않는다.

use std::path::Path;

fn workflow() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    std::fs::read_to_string(root.join(".github/workflows/release.yml")).unwrap()
}

/// 맨 위(들여쓰기 없는) 키 `key:`의 몸통 줄들.
fn top_block(text: &str, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') {
            inside = line.trim_end() == format!("{key}:");
            continue;
        }
        if inside {
            out.push(line.trim().to_string());
        }
    }
    out
}

// 검증: 1-1
#[test]
fn 릴리스_워크플로는_판_태그_push로만_돈다() {
    let on = top_block(&workflow(), "on");
    assert!(!on.is_empty(), "맨 위 on: 이 있다");
    let joined = on.join("\n");
    assert!(joined.contains("push:"), "push 로 돈다: {joined}");
    assert!(joined.contains("tags:"), "태그로 돈다: {joined}");
    assert!(
        joined.contains("v[0-9]+.[0-9]+.[0-9]+"),
        "판 태그 모양만: {joined}"
    );
    for other in [
        "branches",
        "pull_request",
        "schedule",
        "workflow_dispatch",
        "workflow_run",
        "issue",
        "release:",
    ] {
        assert!(
            !joined.contains(other),
            "다른 계기({other})로 돌지 않는다: {joined}"
        );
    }
}

// 검증: 1-2
#[test]
fn 릴리스_워크플로의_바깥_액션은_커밋_지문으로_고정된다() {
    let text = workflow();
    let uses: Vec<&str> = text
        .lines()
        .filter_map(|l| {
            l.trim_start()
                .trim_start_matches("- ")
                .strip_prefix("uses:")
        })
        .map(str::trim)
        .collect();
    assert!(!uses.is_empty(), "바깥 액션을 쓴다");
    for u in uses {
        let pin = u.split_whitespace().next().unwrap_or_default();
        let sha = pin.rsplit_once('@').map(|(_, s)| s).unwrap_or_default();
        assert!(
            sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()),
            "커밋 지문 40자로 고정: {u}"
        );
    }
}

// 검증: 1-3
#[test]
fn 릴리스_워크플로의_맨_위_권한은_읽기뿐이다() {
    let text = workflow();
    let perms = top_block(&text, "permissions");
    assert!(
        perms.iter().any(|p| p == "contents: read"),
        "맨 위 권한에 contents: read: {perms:?}"
    );
    for p in &perms {
        assert!(p.ends_with(": read"), "맨 위 권한은 읽기뿐: {p}");
    }
    assert!(
        !text.lines().any(|l| l.starts_with("permissions: write")),
        "맨 위 write-all 없음"
    );
}
