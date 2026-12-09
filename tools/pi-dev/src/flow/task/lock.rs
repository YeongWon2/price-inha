//! 잠긴 시험의 지문: 모양(공백 · 줄바꿈)을 빼고 잰다 — 모양 맞추기는 시험을 바꾼 것이 아니다(AGENTS 3).

use crate::core::proc::{Cmd, tail};
use crate::core::{Repo, util};

/// 모양(공백 · 줄바꿈 · 들여쓰기)을 빼고 잰 지문, 앞에 `ws:`. 모양 맞추기(`cargo fmt` 등)는 잠긴 시험을
/// 바꾼 것으로 보지 않는다(사용자 "앞으로 이런 잠그는건 안했으면" — 모양 때문에 다시 잠그기를 사람에게 묻지 않는다).
#[must_use]
pub fn shape_hash(text: &str) -> String {
    let bare: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    format!("ws:{}", util::sha256_hex(bare.as_bytes()))
}

/// 잠근 시험이 잠근 때 그대로인가(모양 차이는 같게 본다). 파일이 없으면 `None`.
/// 예전 지문(글자 그대로)은 같으면 그대로, 다르면 그 파일의 커밋된 판 가운데 그 지문인 판을 찾아 지금과 모양만
/// 다를 때 그대로로 본다(잠근 판을 커밋한 뒤 모양만 맞춰 다시 커밋한 경우).
#[must_use]
pub fn lock_holds(repo: &Repo, file: &str, locked: &str) -> Option<bool> {
    let bytes = std::fs::read(repo.path(file)).ok()?;
    let text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
    if locked.starts_with("ws:") {
        return Some(shape_hash(&text) == locked);
    }
    if util::sha256_hex(text.as_bytes()) == locked {
        return Some(true);
    }
    let now = shape_hash(&text);
    let log = crate::core::git::run(&repo.root, &["log", "--format=%H", "-n", "50", "--", file]);
    for commit in log.stdout.lines() {
        let shown = crate::core::git::run(&repo.root, &["show", &format!("{commit}:{file}")]);
        if !shown.ok() {
            continue;
        }
        let old = shown.stdout.replace("\r\n", "\n");
        if util::sha256_hex(old.as_bytes()) == locked {
            return Some(shape_hash(&old) == now);
        }
    }
    Some(false)
}

/// 잠그기 전에 Rust 시험 파일의 모양을 맞춘다(잠근 뒤 `cargo fmt`가 바꿀 것이 없게). 실패해도 잠그기는 막지 않는다.
pub(super) fn shape_test(repo: &Repo, file: &str) {
    if file.ends_with(".rs") {
        let path = repo.path(file).to_string_lossy().to_string();
        let _ = Cmd::new("rustfmt").cwd(&repo.root).args(["--edition", "2024", path.as_str()]).run();
    }
}

/// 잠그기 전에 그 패키지의 시험을 검사 2b와 같은 clippy로 본다: 잠근 뒤에는 시험을 고칠 수 없으니(AGENTS 3), 검사 2b(clippy 테스트)에
/// 걸릴 시험(예: 함수 이름의 대문자)은 잠그지 않고 먼저 고치게 한다.
pub(super) fn lint_test(repo: &Repo, package: &str) -> Result<(), String> {
    let o = Cmd::new("cargo")
        .cwd(&repo.root)
        .args(["clippy", "-q", "-p", package, "--tests"])
        .args(crate::flow::verify::rust::TEST_LINTS)
        .run();
    if o.ok() {
        Ok(())
    } else {
        Err(format!("시험이 clippy에 걸려요 — 잠그기 전에 고쳐요\n{}", tail(&o.combined(), 30)))
    }
}

#[cfg(test)]
mod tests {
    use super::shape_hash;

    /// 잠긴 시험의 지문은 모양(줄바꿈 · 들여쓰기)만 다르면 같고, 글자가 다르면 다르다.
    #[test]
    fn shape_hash_ignores_only_layout() {
        let one = "assert!(text.contains(\"a\"), \"msg\");\n";
        let wrapped = "assert!(\n    text.contains(\"a\"),\n    \"msg\"\n);\r\n";
        assert_eq!(shape_hash(one), shape_hash(wrapped));
        assert!(shape_hash(one).starts_with("ws:"));
        assert_ne!(shape_hash(one), shape_hash("assert!(text.contains(\"b\"), \"msg\");\n"));
    }
}
