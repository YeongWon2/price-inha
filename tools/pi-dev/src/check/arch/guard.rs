//! 5. 설정 보호 · 넓히기 막기(2026-12-08 결정 27 "이어진 것만 검사").
//!
//! - `CONFIG-GUARD`: 도구 설정(clippy · lint · 형 검사 설정)은 바뀌어도 시험을 돌리지 않는다(영향 범위가 고르지 않는다).
//!   대신 규칙을 느슨하게 하지 못하게 여기서 늘 본다 — `architecture.toml`의 `[[guard]]`(파일 · 꼭 있어야 할 글).
//! - `ARCH-NO-WIDEN`: 워크플로 · 훅 · 스크립트가 검사 대상을 통째로 넓히지 못하게 한다 — 전체 검사(`cargo pi verify`를
//!   `--affected` 없이, `--full`)나 워크스페이스 전체 시험(`cargo test --workspace`)을 부르는 줄.

use std::path::{Path, PathBuf};

use regex::Regex;

use super::Ctx;
use super::py;

/// 설정 보호: `[[guard]]`마다 `file`(또는 `glob` — `*` 한 칸) 파일에 `must` 정규식이 모두 맞아야 한다. 파일이 없으면 보지 않는다.
pub fn config(ctx: &mut Ctx) -> Result<(), String> {
    let list = ctx.rules.get("guard").map_or_default(|g| g.items().to_vec());
    for g in &list {
        let why = g.get("why").and_then(|v| v.as_str()).unwrap_or("도구 설정이 규칙을 느슨하게 했다").to_string();
        let pat = g.get("file").or_else(|| g.get("glob")).and_then(|v| v.as_str()).unwrap_or_default().to_string();
        let musts: Vec<String> =
            g.get("must").map_or_default(|m| m.items().iter().filter_map(|x| x.as_str().map(str::to_string)).collect());
        for (rel, path) in expand(&ctx.root, &pat) {
            let Ok(text) = py::read(&path) else { continue };
            for m in &musts {
                let rx = Regex::new(m).map_err(|e| format!("정규식 {m}: {e}"))?;
                if !rx.is_match(&text) {
                    ctx.report(
                        "CONFIG-GUARD",
                        &rel,
                        &format!("{why} — 꼭 있어야 할 설정이 없다: {m}"),
                        &format!("설정을 되돌린다. 규칙을 바꾸려면 사람이 {} 의 [[guard]] 를 고친다", ctx.rules_file()),
                    );
                }
            }
        }
    }
    Ok(())
}

/// `a/*/b` 모양(별 한 칸)을 실제 파일들로. 별이 없으면 그 파일 하나.
fn expand(root: &Path, pat: &str) -> Vec<(String, PathBuf)> {
    if pat.is_empty() {
        return Vec::new();
    }
    let Some((head, tail)) = pat.split_once("/*/") else { return vec![(pat.to_string(), root.join(pat))] };
    let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(root.join(head))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| {
            let rel = format!("{head}/{}/{tail}", e.file_name().to_string_lossy());
            let p = root.join(&rel);
            (rel, p)
        })
        .collect();
    out.sort();
    out
}

/// 넓히기 막기: 워크플로(`.github/workflows/`) · git 훅(`.githooks/`) · 스크립트(`scripts/`, 루트 `*.sh` · `*.ps1`)의 줄.
pub fn no_widen(ctx: &mut Ctx) {
    let root = ctx.root.clone();
    let mut files: Vec<PathBuf> = Vec::new();
    for d in [".github/workflows", ".githooks", "scripts"] {
        walk(&root.join(d), &mut files);
    }
    for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_file() && p.extension().is_some_and(|x| x == "sh" || x == "ps1") {
            files.push(p);
        }
    }
    files.sort();
    for f in files {
        let Ok(text) = py::read(&f) else { continue };
        let rel = py::rel(&root, &f).unwrap_or_default();
        for (i, line) in py::splitlines(&text).into_iter().enumerate() {
            if let Some(why) = widens(line) {
                ctx.report(
                    "ARCH-NO-WIDEN",
                    &format!("{rel}:{}", i + 1),
                    why,
                    "`cargo pi verify --affected --base <기준>`처럼 바뀐 것과 이어진 대상만 고르는 명령을 부른다",
                );
            }
        }
    }
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { walk(&p, out) } else { out.push(p) }
    }
}

/// 줄 하나가 검사 대상을 통째로 넓히면 그 까닭.
#[must_use]
pub fn widens(line: &str) -> Option<&'static str> {
    let code = line.split('#').next().unwrap_or(line);
    let words: Vec<&str> = code.split_whitespace().collect();
    let has = |w: &str| words.contains(&w);
    let after = |a: &str, b: &str| words.windows(2).any(|p| p[0] == a && p[1] == b);
    if after("pi", "verify") && (has("--full") || !has("--affected")) {
        return Some(
            "전체 검사(`cargo pi verify` 를 --affected 없이 · --full)를 부른다 — 바뀐 것과 이어지지 않은 대상까지 넓힌다",
        );
    }
    if after("pi", "affected") && has("--full") {
        return Some("영향 범위를 --full 로 넓힌다");
    }
    if after("cargo", "test") && (has("--workspace") || has("--all")) {
        return Some("워크스페이스 전체 시험(`cargo test --workspace`)을 부른다");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::widens;

    #[test]
    fn finds_widening_lines_only() {
        assert!(widens("      - run: cargo pi verify").is_some());
        assert!(widens("cargo pi verify --full --no-cache").is_some());
        assert!(widens("cargo pi affected plan --full").is_some());
        assert!(widens("cargo test --workspace").is_some());
        assert!(widens("exec cargo pi verify --affected --base \"$base\"").is_none());
        assert!(widens("exec cargo pi gate pre-push").is_none());
        assert!(widens("# cargo pi verify 는 사람이 돌린다").is_none());
        assert!(widens("cargo pi release-ci build x").is_none());
    }
}
