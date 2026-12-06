//! 2026-12-06 docs 정리 마무리(작업 2026-12-06-docs-restructure-rest 1번 server): 문서가 `docs/domain` ·
//! `docs/tasks` 둘로 줄었으니, 코드 주석이 지워진 문서 폴더를 가리키지 않는다.
//!
//! 저장소의 파일만 읽는다. 바깥에 닿지 않는다.

use std::path::{Path, PathBuf};

/// 지워진 문서 폴더.
const GONE: [&str; 4] = ["docs/dev", "docs/product", "docs/research", "docs/images"];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

// 검증: 1-1
#[test]
fn 크레이트_src는_지워진_문서_폴더를_가리키지_않는다() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(crates).unwrap() {
        let src = entry.unwrap().path().join("src");
        if src.is_dir() {
            rust_files(&src, &mut files);
        }
    }
    assert!(files.len() > 100, "크레이트 src를 읽었다: {}", files.len());
    let mut found = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap();
        for (n, line) in text.lines().enumerate() {
            if GONE.iter().any(|gone| line.contains(gone)) {
                found.push(format!("{}:{}: {}", file.display(), n + 1, line.trim()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "옛 문서 경로 {}곳:\n{}",
        found.len(),
        found.join("\n")
    );
}
