//! 로컬 pre-push 관문(옛 `.githooks/pre-push`의 몸통, QMIT 결정 4). `docs/dev/pipeline.md` 5장.
//!
//! git 이 표준 입력으로 주는 `<로컬 ref> <로컬 sha> <원격 ref> <원격 sha>` 줄마다, push 되는 범위에서
//! 바뀐 모듈과 그것에 기대는 모듈만 G2(`verify --affected`)로 돌리고, 실패하면 push 를 막는다.
//! 켜기(한 번): `git config core.hooksPath .githooks` — 훅은 `cargo xtask pre-push`를 부르기만 한다.

use std::io::BufRead;
use std::path::Path;

use regex::Regex;

use crate::common::say;
use crate::verify::sys::{capture, cmd, git, stream, strs, sub, which};

/// push 한 줄에서 (기준, 로컬 sha). 지우는 push · 빈 줄은 `None`.
pub fn push_range(line: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    let lsha = parts.get(1)?;
    if lsha.chars().all(|c| c == '0') {
        return None; // 지우는 push 는 검사할 것이 없다
    }
    let rsha = parts.get(3).copied().unwrap_or("");
    let base = if rsha.chars().any(|c| c != '0') {
        rsha.to_string()
    } else {
        "origin/main".to_string() // 새 브랜치
    };
    Some((base, (*lsha).to_string()))
}

/// 명령 입구. 종료 코드를 돌려준다.
pub fn main(_args: &[String]) -> i32 {
    let root = crate::common::root();
    let mut fail = false;
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Some((base, lsha)) = push_range(&line) else {
            continue;
        };
        say(&format!("pre-push 관문: 기준 {base}"));
        let args = strs(&["--affected", "--base", &base]);
        if crate::verify::main(&args) != 0 {
            fail = true;
        }
        fail |= lock_checks(&root, &base, &lsha);
    }
    if fail {
        say("");
        say("pre-push 관문 실패 — push를 막았다. 위 ✗ 안내대로 고치고 다시 push한다.");
        say(
            "흔들리는 시험 때문이면 cargo xtask verify --affected --base origin/main 을 다시 돌려 확인한다.",
        );
        return 1;
    }
    0
}

/// lock 파일이 바뀐 push 에서만: 공급망 발행일(QMIT 결정 8)과 보안 공지. 네트워크가 없으면 경고만. 실패면 `true`.
fn lock_checks(root: &Path, base: &str, lsha: &str) -> bool {
    let a = [
        "diff",
        "--name-only",
        base,
        lsha,
        "--",
        "Cargo.lock",
        "crates/*/web/package-lock.json",
    ];
    let (_, changed) = git(root, &a);
    if changed.trim().is_empty() {
        return false;
    }
    let mut fail = false;
    let supply = sub(root, "supply", &strs(&["--since", base, "--head", lsha]));
    match stream(supply) {
        0 => {}
        3 => say(&format!(
            "- 경고: 발행일을 확인하지 못했다(네트워크). 네트워크가 되면 cargo xtask supply --since {base} 를 돌린다"
        )),
        _ => fail = true,
    }
    // 보안 공지(RustSec): GitHub CI 대신 여기서 본다(2026-11-24 사용자 "로컬에서 다해결").
    if which("cargo-deny").is_none() {
        say("- 경고: cargo-deny 가 없어 보안 공지 검사를 건너뛴다");
        return fail;
    }
    let (code, out) = capture(cmd(root, "cargo", &strs(&["deny", "check", "advisories"])));
    if code == 0 {
        say("✓ 보안 공지 (cargo deny check advisories)");
        return fail;
    }
    let net =
        Regex::new(r"(?i)fetch|network|resolve host|timed out").is_ok_and(|rx| rx.is_match(&out));
    if net {
        say(
            "- 경고: 보안 공지를 받지 못했다(네트워크). 네트워크가 되면 cargo xtask nightly audit 를 돌린다",
        );
        return fail;
    }
    out.lines()
        .filter(|l| l.starts_with("error") || l.starts_with("warning"))
        .take(20)
        .for_each(say);
    say(
        "✗ 보안 공지 — 고치기: 판을 올리거나 결정 문서에 수용 사유를 적고 deny.toml · .cargo/audit.toml 에 같은 사유로 더한다",
    );
    true
}
