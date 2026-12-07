//! 아무도 부르지 않는 화면 파일 없애기(작업 2026-12-07-dead-web-file 1번 server): 화면 소스(`web/src`)의
//! 스크립트 파일은 모두 다른 소스 · 화면 HTML · 시험 중 하나가 부른다(`import` · `script src` 경로).
//!
//! 저장소의 파일만 읽는다. 브라우저 · 바깥에 닿지 않는다.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

fn server_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

/// `dir` 아래 파일(내려받은 의존 · 지은 결과는 빼고).
fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if !["node_modules", "dist", "test-results", "playwright-report"]
                .contains(&name.as_str())
            {
                files_under(&path, out);
            }
        } else {
            out.push(path);
        }
    }
}

/// `a/./b/../c` → `a/c`.
fn tidy(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// 글에서 부르는 경로들(`from "x"` · `import "x"` · `import("x")` · `src="x"`).
fn specifiers(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for key in [
        "from \"",
        "import \"",
        "import(\"",
        "src=\"",
        "from '",
        "import '",
        "import('",
        "src='",
    ] {
        let quote = &key[key.len() - 1..];
        let mut rest = text;
        while let Some(at) = rest.find(key) {
            rest = &rest[at + key.len()..];
            if let Some(end) = rest.find(quote) {
                out.push(rest[..end].to_string());
            }
        }
    }
    out
}

#[test]
fn every_web_source_file_is_used_by_another_file() {
    // 검증: 1-1
    let root = server_dir();
    let web = root.join("web");
    let mut all = Vec::new();
    files_under(&web, &mut all);
    files_under(&root.join("tests/web"), &mut all);
    files_under(&root.join("tests/e2e"), &mut all);
    let readers: Vec<PathBuf> = all
        .iter()
        .filter(|p| {
            let n = p.to_string_lossy();
            n.ends_with(".ts") || n.ends_with(".js") || n.ends_with(".mjs") || n.ends_with(".html")
        })
        .cloned()
        .collect();
    let mut used: BTreeSet<PathBuf> = BTreeSet::new();
    for reader in &readers {
        let text = std::fs::read_to_string(reader).unwrap();
        let dir = reader.parent().unwrap();
        for spec in specifiers(&text) {
            let base = if let Some(abs) = spec.strip_prefix('/') {
                web.join(abs)
            } else if spec.starts_with('.') {
                dir.join(&spec)
            } else {
                continue; // 바깥 패키지
            };
            let base = tidy(&base);
            let s = base.to_string_lossy().into_owned();
            let as_ts = PathBuf::from(
                s.strip_suffix(".js")
                    .map_or_else(|| format!("{s}.ts"), |x| format!("{x}.ts")),
            );
            for cand in [base.clone(), as_ts, base.join("index.ts")] {
                used.insert(cand);
            }
        }
    }
    let sources: Vec<PathBuf> = all
        .iter()
        .filter(|p| p.starts_with(web.join("src")))
        .filter(|p| {
            let n = p.to_string_lossy();
            n.ends_with(".ts") && !n.ends_with(".d.ts")
        })
        .map(|p| tidy(p))
        .collect();
    assert!(!sources.is_empty(), "화면 소스가 있어야 한다");
    let unused: Vec<String> = sources
        .iter()
        .filter(|p| !used.contains(*p))
        .map(|p| {
            p.strip_prefix(&root)
                .unwrap_or(p)
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    assert!(
        unused.is_empty(),
        "아무도 부르지 않는 화면 파일은 지운다(데드코드): {unused:?}"
    );
}
