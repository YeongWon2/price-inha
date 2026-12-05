//! 동작 잠금(QMIT 결정 2)의 범위: 기준 판(`PI_RED_BASE`) 뒤에 바뀐 · 새 시험 대상만 돌린다.
//!
//! src 를 고치지 않는 차수라 바뀌지 않은 시험은 같은 코드에서 이미 통과했고, G2 가 모듈 전체를 다시 돈다.
//! src · Cargo.toml · web 이 바뀌었거나, 대상을 모르는 시험 파일(도움 모듈 등)이 바뀌면 전부 돈다.

use std::collections::BTreeSet;
use std::path::Path;

use regex::Regex;

use crate::common::say;
use crate::verify::shared::walk_files;
use crate::verify::sys::{capture, git, strs, sub};

/// 돌릴 범위.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    /// Rust 시험 전부를 돈다.
    pub rust_full: bool,
    /// Rust 시험 대상(`--test <이름>`)들 — `rust_full` 이 아닐 때.
    pub rust_targets: Vec<String>,
    /// 화면 시험(vitest) 전부를 돈다.
    pub web_full: bool,
    /// 화면 시험 파일(`tests/web/<이름>`)들 — `web_full` 이 아닐 때.
    pub web_tests: Vec<String>,
}

impl Scope {
    /// 전부 도는 범위.
    pub fn full() -> Scope {
        Scope {
            rust_full: true,
            rust_targets: Vec::new(),
            web_full: true,
            web_tests: Vec::new(),
        }
    }
}

/// 기준 뒤에 바뀐 · 새 파일(이름순, 중복 없음).
fn changed(root: &Path, base: &str, paths: &[String]) -> Vec<String> {
    let mut a = vec!["diff", "--name-only", base, "--"];
    a.extend(paths.iter().map(String::as_str));
    let mut set: BTreeSet<String> = git(root, &a).1.lines().map(str::to_string).collect();
    let mut b = vec!["ls-files", "-o", "--exclude-standard", "--"];
    b.extend(paths.iter().map(String::as_str));
    set.extend(git(root, &b).1.lines().map(str::to_string));
    set.into_iter().filter(|l| !l.is_empty()).collect()
}

/// 기대는 크레이트(`affected --deps <모듈>`). 모르면 `None`(전부).
fn deps(root: &Path, m: &str) -> Option<Vec<String>> {
    let (code, out) = capture(sub(root, "affected", &strs(&["--deps", m])));
    let out = out.trim();
    if code != 0 || out == "ALL" {
        return None;
    }
    Some(out.split_whitespace().map(str::to_string).collect())
}

/// 범위를 정한다. 기준 판이 없거나 커밋이 아니면 전부.
pub fn lock_scope(root: &Path, m: &str, base: Option<&str>) -> Scope {
    let Some(base) = base.filter(|b| !b.is_empty()) else {
        return Scope::full();
    };
    let commit = format!("{base}^{{commit}}");
    if git(root, &["rev-parse", "-q", "--verify", &commit]).0 != 0 {
        return Scope::full();
    }
    scope_with_deps(root, m, base, deps(root, m))
}

/// 기대는 크레이트(`None`이면 모름 → 전부)를 받아 범위를 정한다. `base`는 있는 커밋이어야 한다.
pub fn scope_with_deps(root: &Path, m: &str, base: &str, deps: Option<Vec<String>>) -> Scope {
    let mut s = Scope {
        rust_full: false,
        rust_targets: Vec::new(),
        web_full: false,
        web_tests: Vec::new(),
    };
    // 기대는 크레이트 · 루트 빌드 파일이 기준 뒤에 바뀌었으면 바뀌지 않은 시험도 결과가 달라질 수 있다 → 전부.
    match deps {
        None => {
            s.rust_full = true;
            s.web_full = true;
        }
        Some(ds) => {
            let mut dpaths = strs(&["Cargo.toml", "Cargo.lock", "clippy.toml", "rust-toolchain"]);
            dpaths.extend(strs(&["rust-toolchain.toml", ".cargo"]));
            dpaths.extend(ds.iter().map(|d| format!("crates/{d}")));
            if !changed(root, base, &dpaths).is_empty() {
                say(
                    "  동작 잠금 범위: 기대는 크레이트 · 빌드 파일이 기준 뒤에 바뀜 — 모듈 시험 전부",
                );
                s.rust_full = true;
                s.web_full = true;
            }
        }
    }
    for f in changed(root, base, &[format!("crates/{m}")]) {
        classify(root, m, &f, &mut s);
    }
    s.rust_targets.sort();
    s.rust_targets.dedup();
    s
}

/// 바뀐 파일 하나를 범위에 넣는다(옛 red.sh 의 `case` 와 같은 순서 · 같은 판정).
fn classify(root: &Path, m: &str, f: &str, s: &mut Scope) {
    let td = format!("crates/{m}/tests");
    let Some(rest) = f.strip_prefix(&format!("{td}/")) else {
        s.rust_full = true;
        s.web_full = true;
        return;
    };
    let exists = |p: &str| root.join(p).is_file();
    if let Some(w) = rest.strip_prefix("web/") {
        if w.ends_with(".test.ts") {
            if exists(f) {
                let name = f.rsplit('/').next().unwrap_or(f);
                s.web_tests.push(format!("tests/web/{name}"));
            }
        } else {
            s.web_full = true;
        }
    } else if rest.starts_with("e2e/") {
        // G1 은 e2e 를 돌리지 않는다(G2 가 돈다)
    } else if let Some((d, _)) = rest.split_once('/') {
        if exists(&format!("{td}/{d}/main.rs")) {
            s.rust_targets.push(d.to_string());
        } else {
            s.rust_full = true;
        }
    } else if let Some(n) = rest.strip_suffix(".rs") {
        if is_submodule(root, &td, n) {
            s.rust_full = true;
        } else if exists(f) {
            s.rust_targets.push(n.to_string());
        }
    } else {
        s.rust_full = true;
    }
}

/// 다른 시험 파일이 `mod <n>;` · `<n>.rs` 로 이 파일을 가져다 쓰는가(그러면 대상을 모른다).
fn is_submodule(root: &Path, td: &str, n: &str) -> bool {
    let Ok(rx) = Regex::new(&format!(r"(mod {n};|{n}\.rs)")) else {
        return false;
    };
    let own = format!("/{n}.rs");
    walk_files(root, td, &[])
        .iter()
        .filter(|f| f.ends_with(".rs") && !f.ends_with(&own))
        .any(|f| crate::verify::shared::read_text(root, f).is_some_and(|t| rx.is_match(&t)))
}
