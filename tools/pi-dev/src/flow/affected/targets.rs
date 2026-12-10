//! 시험만 바뀐 크레이트: 바뀐 시험 대상(`tests/<이름>.rs` · `tests/<폴더>/main.rs`)만 고른다.
//!
//! 시험 바이너리는 서로 따로 지어지고 따로 돈다. 그래서 크레이트 코드(`src/`)가 그대로면 바뀌지 않은 시험
//! 대상의 결과도 그대로다. 크레이트 시험 전부(server는 70개 가까이)를 다시 짓고 돌리지 않는다.
//!
//! - `tests/x.rs` → 대상 `x`, `tests/d/…`(`tests/d/main.rs`가 있으면) → 대상 `d`.
//! - Rust가 아닌 파일 · 대상이 아닌 Rust 파일(여러 대상이 `mod`로 쓰는 도움 파일) → 여기서는 고르지 않는다.
//!   실측 기록으로 그 파일을 실제로 읽거나 쓰는 대상만 `scan`이 고른다(2026-12-08 결정 27 — 이름만 같은 대상은 아니다).

use std::collections::BTreeSet;
use std::path::Path;

/// 크레이트 `m`의 바뀐 시험 대상 파일들(`crates/<m>/tests/…`)로 돌릴 시험 대상.
#[must_use]
pub fn for_tests(root: &Path, m: &str, files: &[String]) -> Vec<String> {
    let pre = format!("{}/tests/", crate::core::mdir(root, m));
    let tdir = root.join(format!("{}/tests", crate::core::mdir(root, m)));
    let mut out = BTreeSet::new();
    for f in files {
        let Some(rest) = f.strip_prefix(&pre) else { continue };
        if let Some(t) = target_in(&tdir, rest) {
            out.insert(t);
        }
    }
    // 지운 대상은 돌릴 것이 없다(남은 대상은 그대로다).
    out.retain(|t| tdir.join(format!("{t}.rs")).is_file() || tdir.join(t).join("main.rs").is_file());
    out.into_iter().collect()
}

/// `tests/` 아래 경로 `rest`(시험 폴더 기준)가 시험 대상의 Rust 파일이면 그 대상.
fn target_in(tdir: &Path, rest: &str) -> Option<String> {
    if !rest.ends_with(".rs") {
        return None;
    }
    match rest.split_once('/') {
        None => Some(rest.trim_end_matches(".rs").to_string()),
        Some((dir, _)) if tdir.join(dir).join("main.rs").is_file() => Some(dir.to_string()),
        _ => None,
    }
}

/// 크레이트 `m`의 경로 `rest`(크레이트 기준, `tests/…`)가 시험 대상의 Rust 파일이면 그 대상.
#[must_use]
pub fn target_of(root: &Path, m: &str, rest: &str) -> Option<String> {
    target_in(&root.join(format!("{}/tests", crate::core::mdir(root, m))), rest.strip_prefix("tests/")?)
}

/// 파일 이름(경로 끝).
#[must_use]
pub fn file_name(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

/// 크레이트마다 그 시험이 읽는 크레이트 밖 파일(`dirs` 아래, 시험 글에 파일 이름이 나오는 것).
/// 그 파일들은 크레이트 시험 지문에 들어간다 — 바뀌면 캐시가 맞지 않는다.
#[must_use]
pub fn outside_reads(root: &Path, mods: &[String], dirs: &[&str]) -> super::Graph {
    let mut files = Vec::new();
    for d in dirs {
        let mut stack = vec![root.join(d.trim_end_matches('/'))];
        while let Some(x) = stack.pop() {
            for e in std::fs::read_dir(&x).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else {
                    files.push(crate::core::util::rel(root, &p));
                }
            }
        }
    }
    let mut out = super::Graph::new();
    if files.is_empty() {
        return out;
    }
    for m in mods {
        let texts: Vec<String> = all_targets(&root.join(format!("{}/tests", crate::core::mdir(root, m))))
            .into_iter()
            .flat_map(|(_, fs)| fs)
            .filter_map(|f| std::fs::read(f).ok().map(|b| String::from_utf8_lossy(&b).into_owned()))
            .collect();
        for f in &files {
            if texts.iter().any(|t| t.contains(file_name(f))) {
                out.entry(m.clone()).or_default().insert(f.clone());
            }
        }
    }
    out
}

/// 시험 대상 이름들(`tests/x.rs` · `tests/d/main.rs`)과 그 Rust 파일들.
#[must_use]
pub fn all_targets(tdir: &Path) -> Vec<(String, Vec<std::path::PathBuf>)> {
    let Ok(rd) = std::fs::read_dir(tdir) else { return Vec::new() };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if p.is_file() && name.ends_with(".rs") {
            out.push((name.trim_end_matches(".rs").to_string(), vec![p]));
        } else if p.join("main.rs").is_file() {
            out.push((name, rs_under(&p)));
        }
    }
    out
}

fn rs_under(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{for_tests, outside_reads};
    use std::path::{Path, PathBuf};

    fn tree(files: &[(&str, &str)]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("pi-targets-{}-{}", std::process::id(), files.len()));
        let _ = std::fs::remove_dir_all(&root);
        for (p, text) in files {
            let path = root.join(p);
            std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).unwrap();
            std::fs::write(path, text).unwrap();
        }
        root
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_string()).collect()
    }

    #[test]
    fn picks_changed_targets_and_readers_only() {
        let root = tree(&[
            ("crates/a/tests/one.rs", "fn t() {}"),
            ("crates/a/tests/two.rs", "let d = \"tests/e2e\";"),
            ("crates/a/tests/three/main.rs", "mod h;"),
            ("crates/a/tests/three/h.rs", ""),
            ("crates/a/tests/e2e/x.spec.ts", ""),
            ("crates/a/tests/common.rs", ""),
        ]);
        let got = |f: &[&str]| for_tests(&root, "a", &s(f));
        assert_eq!(got(&["crates/a/tests/one.rs"]), s(&["one"]));
        assert_eq!(got(&["crates/a/tests/three/h.rs"]), s(&["three"]));
        assert_eq!(got(&["crates/a/tests/e2e/x.spec.ts"]), s(&[]), "읽는 대상은 실측 기록으로(scan)");
        assert_eq!(got(&["crates/a/tests/one.rs", "crates/a/tests/gone.rs"]), s(&["one"]));
        assert_eq!(got(&["crates/a/tests/helpers/mod.rs"]), s(&[]), "도움 파일은 쓰는 대상만(scan)");
        assert_eq!(super::target_of(&root, "a", "tests/three/h.rs"), Some("three".into()));
        assert_eq!(super::target_of(&root, "a", "tests/common.rs"), Some("common".into()));
        assert_eq!(super::target_of(&root, "a", "tests/e2e/x.spec.ts"), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn finds_tests_reading_outside_files() {
        let root = tree(&[
            ("crates/a/tests/wf.rs", "let p = \".github/workflows/release.yml\";"),
            ("crates/a/tests/other.rs", ""),
            ("crates/b/tests/t.rs", ""),
            (".github/workflows/release.yml", ""),
            (".github/dependabot.yml", ""),
        ]);
        let mods = s(&["a", "b"]);
        let reads = outside_reads(&root, &mods, &[".github/"]);
        assert_eq!(reads.len(), 1, "{reads:?}");
        assert!(reads["a"].contains(".github/workflows/release.yml"));
        assert!(!reads["a"].contains(".github/dependabot.yml"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
