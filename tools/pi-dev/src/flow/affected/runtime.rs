//! 동작 영향(2026-12-07 결정 20, QMIT 설계 43 "동작 영향"): Rust 파일이 공백 · 일반 주석만 바뀌었으면 시험 결과가 같다.
//!
//! 공백과 일반 주석(`//` · `/* */`, 중첩 포함)이 이어진 한 덩이를 빈칸 하나로 바꾼 글을 견준다.
//! 문서 주석(`///` · `//!` · `/** */` · `/*! */`)은 문서 시험이 읽으므로 코드로 남긴다.
//! 문자열 · 원시 문자열 · 문자 안의 `//`는 주석이 아니다. 끝나지 않은 문자열 · 주석은 판정하지 못한 것(`None`)이다.
//! 붙인 것과 띄운 것(`a+b` · `a + b`)은 다르게 본다(빠뜨리지 않는 쪽 — 서식은 rustfmt가 맞춘다).
//! 소스 글을 읽는 시험이 있는 크레이트는 주석도 결과를 바꿀 수 있어 이 판정을 쓰지 않는다(`reads_own_source`).

use std::collections::BTreeSet;
use std::path::Path;

use super::graph;
use crate::core::git;

/// 공백 · 일반 주석을 빈칸 하나로 줄인 글. 판정하지 못하면 `None`.
#[must_use]
pub fn normalized(src: &str) -> Option<String> {
    let c: Vec<char> = src.chars().collect();
    let (mut out, mut i, mut gap) = (String::with_capacity(src.len()), 0, false);
    while i < c.len() {
        let at = |k: usize| c.get(i + k).copied();
        if c[i].is_whitespace() {
            gap = true;
            i += 1;
            continue;
        }
        let plain_line =
            c[i] == '/' && at(1) == Some('/') && !(at(2) == Some('!') || (at(2) == Some('/') && at(3) != Some('/')));
        if plain_line {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            gap = true;
            continue;
        }
        let block = c[i] == '/' && at(1) == Some('*');
        let doc_block =
            block && (at(2) == Some('!') || (at(2) == Some('*') && at(3) != Some('*') && at(3) != Some('/')));
        let end = if block { block_end(&c, i)? } else { i };
        if block && !doc_block {
            i = end;
            gap = true;
            continue;
        }
        if gap && !out.is_empty() {
            out.push(' ');
        }
        gap = false;
        let j = if block {
            end
        } else if c[i] == '/' && at(1) == Some('/') {
            line_end(&c, i) // 문서 줄 주석: 줄 끝까지 그대로
        } else {
            literal_end(&c, i)?
        };
        out.extend(&c[i..j]);
        i = j;
    }
    Some(out)
}

fn line_end(c: &[char], mut i: usize) -> usize {
    while i < c.len() && c[i] != '\n' {
        i += 1;
    }
    i
}

/// `/*`에서 시작한 (중첩) 덩이 주석이 끝난 다음 자리.
fn block_end(c: &[char], mut i: usize) -> Option<usize> {
    let mut depth = 0usize;
    while i < c.len() {
        if c[i] == '/' && c.get(i + 1) == Some(&'*') {
            depth += 1;
            i += 2;
        } else if c[i] == '*' && c.get(i + 1) == Some(&'/') {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return Some(i);
            }
        } else {
            i += 1;
        }
    }
    None
}

fn ident(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// `i`의 글자가 문자열 · 원시 문자열 · 문자를 열면 그 끝 다음 자리, 아니면 `i + 1`(글자 하나).
fn literal_end(c: &[char], i: usize) -> Option<usize> {
    let prev_ident = i > 0 && ident(c[i - 1]);
    // 원시 문자열: r"…" · r#"…"# · br · cr 붙임(앞 글자가 낱말 안이 아닐 때).
    if c[i] == 'r' && (!prev_ident || (i >= 1 && matches!(c[i - 1], 'b' | 'c') && !(i >= 2 && ident(c[i - 2])))) {
        let mut k = i + 1;
        while c.get(k) == Some(&'#') {
            k += 1;
        }
        if c.get(k) == Some(&'"') {
            let hashes = k - i - 1;
            let mut j = k + 1;
            while j < c.len() {
                if c[j] == '"' && (0..hashes).all(|h| c.get(j + 1 + h) == Some(&'#')) {
                    return Some(j + 1 + hashes);
                }
                j += 1;
            }
            return None;
        }
    }
    match c[i] {
        '"' => {
            let mut j = i + 1;
            while j < c.len() {
                match c[j] {
                    '\\' => j += 2,
                    '"' => return Some(j + 1),
                    _ => j += 1,
                }
            }
            None
        }
        '\'' if c.get(i + 1) == Some(&'\\') => {
            let mut j = i + 2;
            while j < c.len() && c[j] != '\'' {
                j += 1;
            }
            (j < c.len()).then_some(j + 1)
        }
        '\'' if c.get(i + 2) == Some(&'\'') => Some(i + 3), // 'x' — 아니면 수명 'a
        _ => Some(i + 1),
    }
}

/// 두 글이 공백 · 일반 주석만 다른가(판정하지 못하면 `false` — 바뀐 것으로 본다).
#[must_use]
pub fn same_code(old: &str, new: &str) -> bool {
    match (normalized(old), normalized(new)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// 크레이트 `c`의 바뀐 파일 `f`가 공백 · 일반 주석만 바뀐 Rust 파일이고, `c`가 이 판정을 쓸 수 있는가.
/// 쓸 수 있는 크레이트(`ok`)는 처음 물을 때 한 번 센다.
pub fn quiet(
    root: &Path,
    start: &str,
    f: &str,
    c: &str,
    existing: &[String],
    ok: &mut Option<BTreeSet<String>>,
) -> bool {
    f.ends_with(".rs")
        && ok.get_or_insert_with(|| quiet_crates(root, existing)).contains(c)
        && comment_only(root, start, f)
}

/// 이 판정을 쓸 수 있는 크레이트: 자기 소스 글을 읽는 코드가 없고, 다른 크레이트가 파일을 읽지 않는다.
/// 소스 글을 읽는 시험은 주석 하나로도 결과가 바뀐다(server `round20/source` · notify `feature`).
fn quiet_crates(root: &Path, existing: &[String]) -> BTreeSet<String> {
    let read_by_others: BTreeSet<String> = graph::file_refs(root, existing).into_values().flatten().collect();
    existing
        .iter()
        .filter(|m| !read_by_others.contains(*m))
        .filter(|m| {
            ["src", "tests", "build.rs"].iter().all(|sub| {
                let base = root.join(format!("{}/{sub}", crate::core::mdir(root, m)));
                let files = if base.is_file() { vec![base] } else { graph::rs_files(&base) };
                files.iter().all(|p| std::fs::read_to_string(p).is_ok_and(|t| !reads_own_source(&t)))
            })
        })
        .cloned()
        .collect()
}

/// 기준 커밋과 지금 글이 공백 · 일반 주석만 다른가. 새 파일 · 지운 파일 · 못 읽음은 바뀐 것이다.
fn comment_only(root: &Path, start: &str, f: &str) -> bool {
    let old = git::run(root, &["show", &format!("{start}:{f}")]);
    old.ok() && std::fs::read_to_string(root.join(f)).is_ok_and(|new| same_code(&old.stdout, &new))
}

/// 이 글이 자기 크레이트의 소스 파일을 글로 읽는가(`"src/…"` · `join("src")` · `include_str!(…rs)`).
#[must_use]
pub fn reads_own_source(text: &str) -> bool {
    ["\"src/", "\"../src/", "\"src\"", "/src/"].iter().any(|p| text.contains(p))
        || text
            .match_indices("include_str!(")
            .chain(text.match_indices("include_bytes!("))
            .any(|(at, _)| text[at..].split(')').next().is_some_and(|arg| arg.contains(".rs")))
}

#[cfg(test)]
mod tests {
    use super::{normalized, reads_own_source, same_code};

    #[test]
    fn whitespace_and_plain_comments_are_same() {
        let a = "fn f() -> u8 {\n    1\n}\n";
        assert!(same_code(a, "fn f() -> u8 {\n        1\n}"));
        assert!(same_code(a, "// 머리 주석\nfn f() -> u8 { // 끝 주석\n    /* 사이 /* 중첩 */ 주석 */ 1\n}\n"));
        assert!(same_code("let x = 1;\nlet y = 2;", "let x = 1;\n\n// 줄 사이\nlet y = 2;"));
    }

    #[test]
    fn doc_comments_and_code_differ() {
        let a = "fn f() {}";
        assert!(!same_code(a, "/// 문서\nfn f() {}"), "문서 주석은 코드");
        assert!(!same_code("//! 모듈 문서\nfn f() {}", "//! 다른 문서\nfn f() {}"));
        assert!(!same_code(a, "/** 문서 */ fn f() {}"));
        assert!(!same_code(a, "fn g() {}"));
        assert!(!same_code("a && b()", "a & &b()"), "붙은 연산자와 띄운 것은 다르다");
        assert!(same_code("//// 네 빗금은 일반 주석\nfn f() {}", a));
        assert!(same_code("/**/ fn f() {}", a), "빈 /**/ 는 일반 주석");
    }

    #[test]
    fn comment_marks_inside_literals_are_code() {
        assert!(!same_code(r#"let s = "a // b";"#, r#"let s = "a ";"#));
        assert!(!same_code(r##"let s = r#"x /* y */ "z"#;"##, r##"let s = r#"x  "z"#;"##));
        assert!(!same_code(r#"let s = "\" // 따옴표 뒤";"#, r#"let s = "\" ";"#));
        assert!(same_code("let c = '/'; let l: &'a str = x; // 끝", "let c = '/'; let l: &'a str = x;"));
        assert!(same_code("let q = '\"'; // 주석", "let q = '\"';"), "문자 안의 따옴표는 문자열이 아니다");
        assert!(same_code("let b = br\"// 그대로\"; // 주석", "let b = br\"// 그대로\";"));
    }

    #[test]
    fn unfinished_is_unknown() {
        assert_eq!(normalized("let s = \"끝나지 않음"), None);
        assert_eq!(normalized("/* 끝나지 않음"), None);
        assert!(!same_code("/* 끝나지 않음", "/* 끝나지 않음"), "판정하지 못하면 바뀐 것으로 본다");
    }

    #[test]
    fn finds_source_reading_tests() {
        assert!(reads_own_source(r#"let src = read("src/transport.rs");"#));
        assert!(reads_own_source(r#"rust_files(&root.join("src"), &mut files);"#));
        assert!(reads_own_source(r#"include_str!("../../src/roomlog.rs")"#));
        assert!(!reads_own_source(r#"let p = dir.join("data.json"); // src 폴더 아님"#));
    }
}
