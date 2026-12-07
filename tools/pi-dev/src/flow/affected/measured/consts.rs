//! 함수 밖 상수 변경(2026-12-08 결정 25): 함수 밖 덩어리가 `const` · `static` 항목 하나의 값만 바꾸면
//! "닿는다"를 그 이름이 쓰인 곳으로 다시 판정할 수 있다. 여기는 글만 읽는다 — 이름 찾기는 `Store`가 한다.
//!
//! 값만 바꿈 = 덩어리가 항목 하나의 줄 범위 안에 있고, 반대쪽 글로 바꿔 끼운 조각도 같은 종류 · 같은 이름의
//! 항목 하나로 끝난다(`;` 뒤에 다른 것이 없다). 원시 문자열 · `static mut` · `_` 이름 등 읽기 애매한 것은 모른다(None).

/// 기록 글 `text`의 줄 `start`부터 `len`줄(0이면 `start` 줄 뒤에 끼움)을 `other`로 바꾸는 덩어리가
/// 상수 항목 하나의 값만 바꾸면 (이름, 그 항목의 줄 범위 — 1부터, 끝 포함).
#[must_use]
pub fn value_edit(text: &str, start: u32, len: u32, other: &[String]) -> Option<(String, (u32, u32))> {
    let lines: Vec<&str> = text.lines().collect();
    let a = if len == 0 { start + 1 } else { start }; // 바뀌는 첫 줄(끼움이면 끼운 자리 다음 줄)
    for (s, e, name) in items(&lines) {
        let inside = if len == 0 { s <= start && start < e } else { s <= a && a + len - 1 <= e };
        if !inside {
            continue;
        }
        let (s0, e0, a0) = (s as usize - 1, e as usize, a as usize - 1);
        let b0 = a0 + len as usize;
        let mut frag: Vec<&str> = lines[s0..a0].to_vec();
        frag.extend(other.iter().map(String::as_str));
        frag.extend(&lines[b0..e0]);
        let same = item(&frag, 0).is_some_and(|(n, end)| n == name && end + 1 == frag.len())
            && kind(lines[s0]) == kind(frag[0]);
        return same.then_some((name, (s, e)));
    }
    None
}

/// 글 안의 상수 항목: (첫 줄, 끝 줄, 이름) — 줄은 1부터.
fn items(lines: &[&str]) -> Vec<(u32, u32, String)> {
    let mut out = Vec::new();
    for i in 0..lines.len() {
        if let Some((name, end)) = item(lines, i) {
            let n = |x: usize| u32::try_from(x + 1).unwrap_or(u32::MAX);
            out.push((n(i), n(end), name));
        }
    }
    out
}

/// `lines[i]`가 상수 항목을 열면 (이름, `;`로 끝나는 줄 번호 — 0부터).
fn item(lines: &[&str], i: usize) -> Option<(String, usize)> {
    let name = decl(lines.get(i)?)?.to_string();
    Some((name, end(lines, i)?))
}

/// `const` / `static` 중 무엇인가.
fn kind(line: &str) -> Option<bool> {
    let t = strip_vis(line.trim_start())?;
    if t.starts_with("const ") {
        Some(true)
    } else if t.starts_with("static ") {
        Some(false)
    } else {
        None
    }
}

fn strip_vis(t: &str) -> Option<&str> {
    let Some(r) = t.strip_prefix("pub") else { return Some(t) };
    if let Some(r) = r.strip_prefix('(') {
        return Some(r.split_once(')')?.1.trim_start());
    }
    r.starts_with(char::is_whitespace).then(|| r.trim_start())
}

/// 줄이 `[pub[(..)]] const|static 이름:`으로 시작하면 그 이름. `const fn` · `static mut` · `_`는 아니다.
fn decl(line: &str) -> Option<&str> {
    let t = strip_vis(line.trim_start())?;
    let rest = t.strip_prefix("const ").or_else(|| t.strip_prefix("static "))?.trim_start();
    let n = rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len());
    let (name, after) = rest.split_at(n);
    (!name.is_empty() && name != "_" && after.trim_start().starts_with(':')).then_some(name)
}

/// `lines[from]`부터 괄호 밖 첫 `;`가 있는 줄(0부터). 그 줄의 `;` 뒤에는 공백 · 줄 주석만 있어야 한다.
/// 문자열 · 문자 · 주석 안의 괄호와 `;`는 세지 않는다. 원시 문자열은 모른다(None).
fn end(lines: &[&str], from: usize) -> Option<usize> {
    let c: Vec<char> = lines[from..].join("\n").chars().collect();
    let (mut i, mut depth, mut line) = (0usize, 0i32, from);
    while i < c.len() {
        let next = c.get(i + 1).copied();
        match c[i] {
            '\n' => line += 1,
            '/' if next == Some('/') => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            '/' if next == Some('*') => {
                let close = (i + 2..c.len().saturating_sub(1)).find(|&k| c[k] == '*' && c[k + 1] == '/')?;
                line += c[i..close].iter().filter(|&&x| x == '\n').count();
                i = close + 2;
                continue;
            }
            'r' if matches!(next, Some('"' | '#')) && (i == 0 || !ident(c[i - 1])) => return None,
            '"' => {
                let mut k = i + 1;
                while k < c.len() && c[k] != '"' {
                    k += if c[k] == '\\' { 2 } else { 1 };
                }
                line += c[i..k.min(c.len())].iter().filter(|&&x| x == '\n').count();
                i = k + 1;
                continue;
            }
            '\'' => i += char_lit(&c, i),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ';' if depth == 0 => return rest_ok(&c[i + 1..]).then_some(line),
            _ => {}
        }
        if depth < 0 {
            return None;
        }
        i += 1;
    }
    None
}

/// `'`에서 시작하는 문자 글자면 건너뛸 길이 - 1(수명 `'a`면 0).
fn char_lit(c: &[char], i: usize) -> usize {
    match (c.get(i + 1), c.get(i + 2)) {
        (Some('\\'), _) => (i + 2..c.len()).find(|&k| c[k] == '\'').map_or(0, |k| k - i),
        (Some(_), Some('\'')) => 2,
        _ => 0,
    }
}

fn ident(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// `;` 뒤 같은 줄에 공백 · 줄 주석만 있나.
fn rest_ok(c: &[char]) -> bool {
    let tail: String = c.iter().take_while(|&&x| x != '\n').collect();
    let t = tail.trim();
    t.is_empty() || t.starts_with("//")
}

/// 줄에 `name`이 낱말로 나오나(앞뒤가 식별자 글자가 아님).
#[must_use]
pub fn has_word(line: &str, name: &str) -> bool {
    line.match_indices(name).any(|(p, _)| {
        let before = line[..p].chars().next_back();
        let after = line[p + name.len()..].chars().next();
        !before.is_some_and(ident) && !after.is_some_and(ident)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: &[&str]) -> Vec<String> {
        x.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn reads_const_items() {
        assert_eq!(decl("pub(crate) const MAX: u32 = 3;"), Some("MAX"));
        assert_eq!(decl("    static NAMES: [&str; 2] = [\"a\", \"b\"];"), Some("NAMES"));
        assert_eq!(decl("pub const fn f() -> u32 {"), None);
        assert_eq!(decl("static mut N: u32 = 0;"), None);
        assert_eq!(decl("const _: () = assert!(true);"), None);
        assert_eq!(decl("public const X: u8 = 1;"), None);
        let t = "const A: [&str; 2] = [\n    \"x;)\", // ;(\n    'y',\n];\nfn f() {}\n";
        assert_eq!(items(&t.lines().collect::<Vec<_>>()), [(1, 4, "A".to_string())]);
        assert_eq!(end(&["const L: &'static str = \"a\";"], 0), Some(0), "수명은 문자 글자가 아니다");
        assert_eq!(end(&["const R: &str = r\"a\";"], 0), None, "원시 문자열은 모른다");
        assert_eq!(end(&["const X: u8 = 1; fn g() {}"], 0), None, "; 뒤에 다른 항목");
    }

    #[test]
    fn value_edits_only() {
        let t = "use x;\n\nconst M: [&str; 2] = [\n    \"a\",\n    \"b\",\n];\n\nfn f() {}\n";
        let want = Some(("M".to_string(), (3, 6)));
        assert_eq!(value_edit(t, 4, 1, &v(&["    \"z\","])), want, "값 한 줄");
        assert_eq!(value_edit(t, 5, 0, &v(&["    \"c\","])), want, "항목 안에 끼움");
        assert_eq!(value_edit(t, 6, 0, &v(&["fn g() {}"])), None, "항목 뒤에 끼움");
        assert_eq!(value_edit(t, 3, 1, &v(&["const N: [&str; 2] = ["])), None, "이름이 바뀜");
        assert_eq!(value_edit(t, 3, 1, &v(&["static M: [&str; 2] = ["])), None, "종류가 바뀜");
        assert_eq!(value_edit(t, 6, 1, &v(&["];", "impl X {}"])), None, "항목이 하나 더 생김");
        assert_eq!(value_edit(t, 1, 1, &v(&["use y;"])), None, "상수가 아님");
        assert_eq!(value_edit(t, 5, 3, &v(&["];"])), None, "항목 밖까지");
        assert_eq!(value_edit(t, 4, 2, &v(&[])), want, "값 줄을 지움");
    }

    #[test]
    fn words() {
        assert!(has_word("let x = caps::MAX + 1;", "MAX"));
        assert!(has_word("format!(\"{MAX}\")", "MAX"));
        assert!(!has_word("let x = MAX_LEN;", "MAX"));
        assert!(!has_word("let x = A_MAX;", "MAX"));
    }
}
