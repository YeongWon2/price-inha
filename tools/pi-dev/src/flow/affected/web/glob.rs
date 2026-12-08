//! `import.meta.glob(…)`: 글자 그대로인 패턴은 맞는 파일들을 import한 것으로 본다(결정 27).

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::{quoted, rel, walk};

/// `import.meta.glob(` 의 시작(글자 그대로인 패턴은 그 파일들을 import한 것으로 본다).
static GLOB_RX: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"import\.meta\.glob\s*(?:<[^>]*>)?\(").ok());

/// `import.meta.glob(…)`의 글자 그대로인 상대 패턴들(괄호가 닫힐 때까지, 여러 줄).
pub(super) fn specs(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(rx) = GLOB_RX.as_ref() else { return out };
    for m in rx.find_iter(code) {
        let rest = &code[m.end()..];
        let mut depth = 1i32;
        let end = rest
            .char_indices()
            .find(|(_, c)| {
                depth += match c {
                    '(' => 1,
                    ')' => -1,
                    _ => 0,
                };
                depth == 0
            })
            .map_or(rest.len(), |(i, _)| i);
        out.extend(rest[..end].lines().flat_map(quoted).filter(|l| l.starts_with('.')));
    }
    out
}

/// 글롭 패턴(`*` · `**` · `{a,b}`)을 정규식으로.
fn regex(pat: &str) -> Option<Regex> {
    let mut rx = String::from("^");
    let mut chars = pat.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' if chars.peek() == Some(&'*') => {
                chars.next();
                if chars.peek() == Some(&'/') {
                    chars.next();
                }
                rx.push_str("(?:.*/)?");
            }
            '*' => rx.push_str("[^/]*"),
            '{' => rx.push_str("(?:"),
            '}' => rx.push(')'),
            ',' => rx.push('|'),
            c => rx.push_str(&regex::escape(&c.to_string())),
        }
    }
    rx.push('$');
    Regex::new(&rx).ok()
}

/// 글롭 패턴에 맞는 파일(크레이트 `cr` 기준). `dir`은 패턴을 쓴 파일의 폴더.
pub(super) fn files(cr: &Path, dir: &Path, pat: &str) -> BTreeSet<String> {
    let pat = pat.split('?').next().unwrap_or_default();
    let fixed: Vec<&str> = pat.split('/').take_while(|p| !p.contains(['*', '{'])).collect();
    let base = dir.join(fixed.join("/"));
    let canon = |p: &Path| std::fs::canonicalize(p).ok();
    if base.is_file() {
        return canon(&base).and_then(|c| rel(cr, &c)).into_iter().collect();
    }
    let (Some(bc), Some(re)) = (canon(&base), regex(&pat[fixed.join("/").len()..])) else { return BTreeSet::new() };
    walk(&base)
        .iter()
        .filter_map(|f| canon(f))
        .filter(|fc| rel(&bc, fc).is_some_and(|r| re.is_match(&format!("/{r}"))))
        .filter_map(|fc| rel(cr, &fc))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{files, specs};

    #[test]
    fn literal_globs_are_imports() {
        let code = "const A = import.meta.glob<string>([\n  \"../src/a/main.ts\",\n  \"../src/**/*.css\",\n], { query: \"?raw\" });\n";
        assert_eq!(specs(code), vec!["../src/a/main.ts".to_string(), "../src/**/*.css".to_string()]);
        let d = std::env::temp_dir().join(format!("pi-glob-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for f in ["src/a/main.ts", "src/a/x.css", "src/b/c/y.css", "src/b/z.ts", "t/w.test.ts"] {
            crate::core::util::write(&d.join(f), "").unwrap();
        }
        let cr = std::fs::canonicalize(&d).unwrap();
        let t = cr.join("t");
        let got = |p: &str| files(&cr, &t, p).into_iter().collect::<Vec<_>>();
        assert_eq!(got("../src/a/main.ts"), ["src/a/main.ts"]);
        assert_eq!(got("../src/**/*.css"), ["src/a/x.css", "src/b/c/y.css"]);
        assert_eq!(got("../src/*/main.ts?raw"), ["src/a/main.ts"]);
        assert_eq!(got("../src/{a,b}/*.ts"), ["src/a/main.ts", "src/b/z.ts"]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
