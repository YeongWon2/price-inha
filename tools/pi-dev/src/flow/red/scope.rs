//! 동작 잠금(QMIT 결정 2)에서 기준 판이 있을 때 돌릴 시험 범위.
//! src를 고치지 않는 차수라 바뀌지 않은 시험은 같은 코드에서 이미 통과했고, G2가 모듈 전체를 다시 돈다.
//! src · Cargo.toml · web이 바뀌었거나, 대상을 모르는 시험 파일(도움 모듈 등)이 바뀌면 전부 돈다.

use std::collections::BTreeSet;

use regex::Regex;

use crate::core::{Repo, git};
use crate::flow::affected;

/// 돌릴 범위.
#[derive(Debug)]
pub struct Scope {
    /// Rust 시험 전부.
    pub rfull: bool,
    /// 바뀐 · 새 Rust 시험 대상.
    pub rtargets: BTreeSet<String>,
    /// 화면 시험 전부.
    pub vall: bool,
    /// 바뀐 화면 시험(`tests/web/<파일>`).
    pub vtests: Vec<String>,
}

impl Scope {
    #[must_use]
    pub fn full() -> Self {
        Self { rfull: true, rtargets: BTreeSet::new(), vall: true, vtests: Vec::new() }
    }

    /// 기준 판 `base` 뒤로 바뀐 것에서 범위를 정한다. 기준이 커밋이 아니면 전부.
    pub fn of(repo: &Repo, m: &str, base: &str) -> Self {
        if !git::is_commit(&repo.root, base) {
            return Self::full();
        }
        let mut s = Self { rfull: false, rtargets: BTreeSet::new(), vall: false, vtests: Vec::new() };
        // 기대는 크레이트 · 루트 빌드 파일이 기준 뒤에 바뀌었으면 바뀌지 않은 시험도 결과가 달라질 수 있다 → 전부.
        let deps = affected::deps(repo, m).unwrap_or_else(|_| "ALL".into());
        if deps == "ALL" {
            s.rfull = true;
            s.vall = true;
        } else {
            let mut paths: Vec<String> =
                ["Cargo.toml", "Cargo.lock", "clippy.toml", "rust-toolchain", "rust-toolchain.toml", ".cargo"]
                    .map(String::from)
                    .to_vec();
            paths.extend(deps.split_whitespace().map(|d| format!("crates/{d}")));
            if !changed(repo, base, &paths).is_empty() {
                println!("  동작 잠금 범위: 기대는 크레이트 · 빌드 파일이 기준 뒤에 바뀜 — 모듈 시험 전부");
                s.rfull = true;
                s.vall = true;
            }
        }
        let td = format!("crates/{m}/tests");
        for f in changed(repo, base, &[format!("crates/{m}")]) {
            s.classify(repo, &td, &f);
        }
        s
    }

    fn classify(&mut self, repo: &Repo, td: &str, f: &str) {
        let Some(rest) = f.strip_prefix(&format!("{td}/")) else {
            self.rfull = true;
            self.vall = true;
            return;
        };
        if let Some(w) = rest.strip_prefix("web/") {
            if w.ends_with(".test.ts") {
                if repo.path(f).is_file() {
                    let name = f.rsplit('/').next().unwrap_or(f);
                    self.vtests.push(format!("tests/web/{name}"));
                }
            } else {
                self.vall = true;
            }
        } else if rest.starts_with("e2e/") {
            // G1은 e2e를 돌리지 않는다(G2가 돈다)
        } else if let Some((d, _)) = rest.split_once('/') {
            if repo.path(&format!("{td}/{d}/main.rs")).is_file() {
                self.rtargets.insert(d.to_string());
            } else {
                self.rfull = true;
            }
        } else if let Some(n) = rest.strip_suffix(".rs") {
            if included(repo, td, n) {
                self.rfull = true;
            } else if repo.path(f).is_file() {
                self.rtargets.insert(n.to_string());
            }
        } else {
            self.rfull = true;
        }
    }
}

/// 기준 뒤로 바뀐 파일 + 추적하지 않는 새 파일(이름 순, 겹침 없음).
fn changed(repo: &Repo, base: &str, paths: &[String]) -> Vec<String> {
    let mut a: Vec<&str> = vec!["diff", "--name-only", base, "--"];
    a.extend(paths.iter().map(String::as_str));
    let mut set: BTreeSet<String> = git::out(&repo.root, &a).unwrap_or_default().lines().map(str::to_string).collect();
    let mut b: Vec<&str> = vec!["ls-files", "-o", "--exclude-standard", "--"];
    b.extend(paths.iter().map(String::as_str));
    set.extend(git::out(&repo.root, &b).unwrap_or_default().lines().map(str::to_string));
    set.into_iter().filter(|s| !s.is_empty()).collect()
}

/// 다른 시험 파일이 `mod n;`이나 `n.rs`로 이 파일을 들여 쓰는가(그러면 대상을 모른다 → 전부).
fn included(repo: &Repo, td: &str, n: &str) -> bool {
    let Ok(r) = Regex::new(&format!("(mod {};|{}\\.rs)", regex::escape(n), regex::escape(n))) else { return true };
    let own = format!("/{n}.rs");
    let mut stack = vec![repo.path(td)];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs")
                && !p.to_string_lossy().replace('\\', "/").ends_with(&own)
                && std::fs::read_to_string(&p).is_ok_and(|t| r.is_match(&t))
            {
                return true;
            }
        }
    }
    false
}
