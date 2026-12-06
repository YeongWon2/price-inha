//! 옛 파이썬 스크립트와 같은 글자 · 경로 처리. 출력이 바이트 단위로 같아야 해서 파이썬의 규칙을 그대로 옮긴다.

use std::fmt::Write;
use std::path::{Path, PathBuf};

/// 파이썬 `str.isspace()`: 유니코드 공백에 `\x1c`~`\x1f`가 더해진다.
#[must_use]
pub fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// 파이썬 `str.strip()`.
#[must_use]
pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

/// 파이썬 `str.rstrip()`.
#[must_use]
pub fn rstrip(s: &str) -> &str {
    s.trim_end_matches(is_space)
}

/// 파이썬 `read_text()` 뒤 `splitlines()`: `\r\n` · `\r` · `\n` 말고도 `\x0b` `\x0c` `\x1c`~`\x1e` `\x85` `\u2028` `\u2029`에서 끊는다.
#[must_use]
pub fn splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        let brk = matches!(
            c,
            '\n' | '\r'
                | '\u{b}'
                | '\u{c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if !brk {
            continue;
        }
        out.push(&s[start..i]);
        let mut end = i + c.len_utf8();
        if c == '\r' && it.peek().is_some_and(|&(_, n)| n == '\n') {
            it.next();
            end += 1;
        }
        start = end;
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

/// 줄에서 `//` 앞까지(문자열 안의 `//`도 자른다 — 옛 단순함 그대로).
#[must_use]
pub fn strip_comment(line: &str) -> &str {
    line.find("//").map_or(line, |i| &line[..i])
}

/// 파이썬 `repr(str)`.
#[must_use]
pub fn repr_str(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut o = String::new();
    o.push(q);
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if c == q => {
                o.push('\\');
                o.push(c);
            }
            c if (c as u32) < 0x20 || (0x7f..=0xa0).contains(&(c as u32)) => {
                let _ = write!(o, "\\x{:02x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push(q);
    o
}

/// 파이썬 `Path.resolve()`: 링크를 푼 절대 경로. 윈도의 `\\?\` 머리는 뗀다(cargo가 내는 경로와 맞춘다).
pub fn resolve(p: &Path) -> Result<PathBuf, String> {
    let abs = std::fs::canonicalize(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let s = abs.to_string_lossy().to_string();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return Ok(PathBuf::from(format!(r"\\{rest}")));
    }
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        return Ok(PathBuf::from(rest));
    }
    Ok(abs)
}

/// `p.relative_to(root).as_posix()`. 루트 밖이면 `None`.
#[must_use]
pub fn rel(root: &Path, p: &Path) -> Option<String> {
    let r = p.strip_prefix(root).ok()?;
    let parts: Vec<String> = r
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    Some(parts.join("/"))
}

/// 파이썬 `sorted(paths)`의 열쇠: 경로 조각 목록(윈도는 대소문자를 가리지 않는다).
fn sort_key(rel: &str) -> Vec<String> {
    rel.split('/')
        .map(|s| {
            if cfg!(windows) {
                s.to_lowercase()
            } else {
                s.to_string()
            }
        })
        .collect()
}

/// 경로 목록을 파이썬 `sorted()`와 같은 순서로.
pub fn sort_paths(v: &mut [(String, PathBuf)]) {
    v.sort_by_cached_key(|(r, _)| sort_key(r));
}

fn is_rs(name: &str) -> bool {
    let tail = name.get(name.len().saturating_sub(3)..).unwrap_or("");
    if cfg!(windows) {
        tail.eq_ignore_ascii_case(".rs")
    } else {
        tail == ".rs"
    }
}

/// `base.rglob("*.rs")`(링크된 폴더는 따라가지 않는다). `skip_target`이면 상대 경로에 `/target/`이 들어갈 폴더는 들어가지 않는다.
fn walk(root: &Path, dir: &Path, skip_target: bool, out: &mut Vec<(String, PathBuf)>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(ft) = e.file_type() else { continue };
        let Some(r) = rel(root, &p) else { continue };
        if ft.is_dir() {
            if skip_target && format!("{r}/").contains("/target/") {
                continue;
            }
            walk(root, &p, skip_target, out);
        } else if is_rs(&e.file_name().to_string_lossy()) && p.is_file() {
            out.push((r, p));
        }
    }
}

/// 옛 `rs_files(base, tests)`: 정렬된 `.rs` 파일(상대 경로, 경로). `/target/`은 늘, `tests`가 거짓이면 `/tests/`도 뺀다.
#[must_use]
pub fn rs_files(root: &Path, base: &str, tests: bool) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    walk(root, &root.join(base), true, &mut out);
    sort_paths(&mut out);
    out.retain(|(r, _)| !r.contains("/target/") && (tests || !r.contains("/tests/")));
    out
}

/// `src.rglob("*.rs")`를 거르지 않고 전부(순서는 상관없을 때).
#[must_use]
pub fn rs_all(root: &Path, dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(root, dir, false, &mut out);
    out.into_iter().map(|(_, p)| p).collect()
}

/// UTF-8 글로 읽는다(파이썬 `read_text(encoding="utf-8")`).
pub fn read(p: &Path) -> Result<String, String> {
    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::{repr_str, sort_key, splitlines, strip};

    #[test]
    fn splitlines_like_python() {
        assert_eq!(
            splitlines("a\r\nb\rc\nd\u{c}e\u{2028}f\n"),
            vec!["a", "b", "c", "d", "e", "f"]
        );
        assert_eq!(splitlines("a\n\n"), vec!["a", ""]);
        assert!(splitlines("").is_empty());
    }

    #[test]
    fn strip_and_repr() {
        assert_eq!(strip("\u{1f} x \t"), "x");
        assert_eq!(repr_str("pi-store"), "'pi-store'");
        assert_eq!(repr_str("it's"), "\"it's\"");
    }

    #[test]
    fn sort_by_parts() {
        let mut v = vec!["src/a-b.rs", "src/a/x.rs"];
        v.sort_by_key(|s| sort_key(s));
        assert_eq!(v, vec!["src/a/x.rs", "src/a-b.rs"]);
    }
}
