//! 층 규칙(PD8)과 크기 규칙(PD28: 파일 500줄 · 함수 80줄 — architecture.toml [limits]).

use std::path::{Path, PathBuf};

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

fn src() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut v = Vec::new();
    files(&root, &mut v);
    v.into_iter()
        .map(|p| {
            let rel = p.strip_prefix(&root).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default();
            (rel, std::fs::read_to_string(&p).unwrap_or_default())
        })
        .collect()
}

#[test]
fn lower_layers_do_not_use_upper() {
    let rank = |m: &str| match m {
        "core" => 0,
        "model" => 1,
        "check" => 2,
        "flow" => 3,
        _ => 9,
    };
    let mut bad = Vec::new();
    for (rel, text) in src() {
        let me = rel.split('/').next().unwrap_or("");
        let r = rank(me);
        if r == 9 {
            continue;
        }
        for upper in ["model", "check", "flow"] {
            if rank(upper) > r && text.contains(&format!("crate::{upper}")) {
                bad.push(format!("{rel}: crate::{upper}"));
            }
        }
    }
    assert!(bad.is_empty(), "아래 층이 위 층을 쓴다: {bad:?}");
}

#[test]
fn file_and_function_size() {
    let mut bad = Vec::new();
    for (rel, text) in src() {
        let body: Vec<&str> = text.lines().take_while(|l| !l.trim_start().starts_with("#[cfg(test)]")).collect();
        if body.len() > 500 {
            bad.push(format!("{rel}: 파일 {}줄 > 500", body.len()));
        }
        let mut start: Option<(usize, i32)> = None;
        let mut depth = 0i32;
        for (i, line) in body.iter().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            let t = code.trim_start();
            if start.is_none() && (t.starts_with("fn ") || t.contains(" fn ")) && code.contains('(') {
                start = Some((i, depth));
            }
            depth += i32::try_from(code.matches('{').count()).unwrap_or(0);
            depth -= i32::try_from(code.matches('}').count()).unwrap_or(0);
            if let Some((s, d)) = start
                && depth <= d
                && code.contains('}')
            {
                if i - s + 1 > 80 {
                    bad.push(format!("{rel}:{} 함수 {}줄 > 80", s + 1, i - s + 1));
                }
                start = None;
            }
        }
    }
    assert!(bad.is_empty(), "크기 규칙: {bad:?}");
}
