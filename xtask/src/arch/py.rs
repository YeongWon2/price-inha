//! 옛 파이썬 검사기와 같은 판정을 내려고 파이썬의 글자 · 경로 다루기를 그대로 흉내 낸 도움 함수들.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

/// 파이썬 `str.isspace()`와 같은 공백 판정(유니코드 공백 + 0x1C~0x1F).
pub fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// 파이썬 `str.strip()`.
pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

/// 파이썬 `str.rstrip()`.
pub fn rstrip(s: &str) -> &str {
    s.trim_end_matches(is_space)
}

/// 파이썬 `str.strip("\"'")`.
pub fn strip_quotes(s: &str) -> &str {
    s.trim_matches(|c| c == '"' || c == '\'')
}

/// 파이썬 `str.splitlines()`: `\r\n` · `\r` · `\n` 과 그 밖의 줄 나눔 글자로 나누고, 끝의 빈 줄은 만들지 않는다.
pub fn splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        let brk = matches!(
            c,
            '\n' | '\r'
                | '\u{0b}'
                | '\u{0c}'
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
        let mut next = i + c.len_utf8();
        if c == '\r' && matches!(it.peek(), Some((_, '\n'))) {
            it.next();
            next += 1;
        }
        start = next;
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

/// 파이썬 `Path.read_text(encoding="utf-8")`: 엄격한 UTF-8, 줄 끝(`\r\n` · `\r`)은 `\n` 으로 바꾼다.
pub fn read_text(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = String::from_utf8(bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}

/// 주석(`//` 뒤)을 뗀 줄.
pub fn strip_comment(line: &str) -> &str {
    line.find("//").map_or(line, |i| &line[..i])
}

/// 파이썬 리스트의 `repr` (`['a', 'b']`).
pub fn list_repr(items: &[String]) -> String {
    let parts: Vec<String> = items.iter().map(|s| str_repr(s)).collect();
    format!("[{}]", parts.join(", "))
}

fn str_repr(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// 파이썬 `Path` 끼리의 순서: 경로 조각별로 비교한다(윈도는 대소문자를 가리지 않는다).
pub fn path_cmp(a: &str, b: &str) -> Ordering {
    let key = |s: &str| -> Vec<String> {
        let s = if cfg!(windows) {
            s.to_lowercase()
        } else {
            s.to_string()
        };
        s.split('/').map(str::to_string).collect()
    };
    key(a).cmp(&key(b))
}

/// 뿌리에서 본 상대 경로(`/`). 뿌리 밖이면 링크를 푼 실제 경로로 한 번 더 본다(맥의 `/var` → `/private/var`
/// 처럼 같은 폴더를 두 이름으로 부를 때 — 파이썬 `Path.resolve()` 뒤 `relative_to` 와 같다). 그래도 밖이면
/// 받은 경로를 `/` 로 바꿔 그대로 둔다.
pub fn rel_to(root: &Path, path: &str) -> String {
    if let Some(rest) = rel_plain(root, path) {
        return rest;
    }
    let real = resolve(Path::new(path));
    rel_plain(&resolve(root), &real.to_string_lossy()).unwrap_or_else(|| path.replace('\\', "/"))
}

/// 글자 그대로 `root` 아래면 그 뒤 부분.
fn rel_plain(root: &Path, path: &str) -> Option<String> {
    let norm = |s: &str| s.replace('\\', "/");
    let p = norm(path);
    let r = norm(&root.to_string_lossy());
    let r = r.trim_end_matches('/');
    let head = p.get(..r.len()).unwrap_or("");
    let same = if cfg!(windows) {
        head.eq_ignore_ascii_case(r)
    } else {
        head == r
    };
    match p.get(r.len()..) {
        Some(rest) if same && rest.starts_with('/') => Some(rest[1..].to_string()),
        _ => None,
    }
}

/// `root/base` 아래(하위 폴더까지)의 `*.rs` 파일을 파이썬 `sorted(rglob("*.rs"))` 순서로 (경로, 상대 경로) 로 돌려준다.
/// 링크된 폴더 안으로는 들어가지 않는다(파이썬 rglob 과 같다).
pub fn rglob_rs(root: &Path, base: &str) -> Vec<(PathBuf, String)> {
    let parts: Vec<&str> = base
        .split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    let rel = parts.join("/");
    let dir = parts.iter().fold(root.to_path_buf(), |acc, p| acc.join(p));
    let mut out = Vec::new();
    if dir.is_dir() {
        walk(&dir, &rel, &mut out);
    }
    out.sort_by(|a, b| path_cmp(&a.1, &b.1));
    out
}

fn walk(dir: &Path, rel: &str, out: &mut Vec<(PathBuf, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let child = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_dir() {
            walk(&path, &child, out);
            continue;
        }
        let is_file = ft.is_file() || (ft.is_symlink() && path.is_file());
        if is_file && name.ends_with(".rs") {
            out.push((path, child));
        }
    }
}

/// 옛 `rs_files`: `/target/` 안은 빼고, `tests` 가 거짓이면 `/tests/` 안도 뺀다.
pub fn rs_files(root: &Path, base: &str, tests: bool) -> Vec<(PathBuf, String)> {
    rglob_rs(root, base)
        .into_iter()
        .filter(|(_, rel)| !rel.contains("/target/") && (tests || !rel.contains("/tests/")))
        .collect()
}

/// 경로를 파이썬 `Path.resolve()` 처럼 절대 · 정규 경로로. 윈도의 `\\?\` 머리는 뗀다.
pub fn resolve(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|d| d.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let canon = std::fs::canonicalize(&abs).unwrap_or(abs);
    let s = canon.to_string_lossy().into_owned();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        canon
    }
}

/// 파이썬의 참 거짓(`bool(x)`)으로 본 TOML 값.
pub fn truthy(v: Option<&toml::Value>) -> bool {
    match v {
        None => false,
        Some(toml::Value::Boolean(b)) => *b,
        Some(toml::Value::Integer(i)) => *i != 0,
        Some(toml::Value::Float(f)) => *f != 0.0,
        Some(toml::Value::String(s)) => !s.is_empty(),
        Some(toml::Value::Array(a)) => !a.is_empty(),
        Some(toml::Value::Table(t)) => !t.is_empty(),
        Some(toml::Value::Datetime(_)) => true,
    }
}

/// 표의 글자 값(없으면 빈 글자).
pub fn tstr<'a>(t: &'a toml::Table, key: &str) -> &'a str {
    t.get(key).and_then(toml::Value::as_str).unwrap_or("")
}

/// 표의 글자 목록 값(없으면 빈 목록).
pub fn tlist(t: &toml::Table, key: &str) -> Vec<String> {
    t.get(key)
        .and_then(toml::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// TOML 문서에서 `path` 표의 열쇠를 문서에 적힌 순서대로(파이썬 dict 순서) 돌려준다.
pub fn toml_key_order(text: &str, path: &[&str]) -> Vec<String> {
    let Ok(doc) = toml::de::DeTable::parse(text) else {
        return Vec::new();
    };
    let mut table = doc.get_ref();
    for key in path {
        let next = table
            .iter()
            .find(|(k, _)| k.get_ref().as_ref() == *key)
            .map(|(_, v)| v.get_ref());
        match next {
            Some(toml::de::DeValue::Table(t)) => table = t,
            _ => return Vec::new(),
        }
    }
    let mut keys: Vec<(usize, String)> = table
        .iter()
        .map(|(k, _)| (k.span().start, k.get_ref().to_string()))
        .collect();
    keys.sort();
    keys.into_iter().map(|(_, k)| k).collect()
}

/// 표의 열쇠를 문서 순서로 늘어놓는다. 순서 표에 없는 열쇠는 뒤에 붙인다.
pub fn ordered_keys(t: &toml::Table, order: &[String]) -> Vec<String> {
    let mut out: Vec<String> = order
        .iter()
        .filter(|k| t.contains_key(k.as_str()))
        .cloned()
        .collect();
    for k in t.keys() {
        if !out.contains(k) {
            out.push(k.clone());
        }
    }
    out
}
