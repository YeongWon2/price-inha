//! 범위 검사: 노드가 고칠 수 있는 곳 · 작업 트리에서 바뀐 파일 · 맡지 않은 곳.

use super::{Ctx, Res, Stop, dirs, out};
use regex::Regex;

/// 노드가 고칠 수 있는 곳.
pub(crate) fn allowed(cx: &Ctx, node: &str, m: &str) -> Res<Vec<String>> {
    let n = cx.g.nodes.get(node).ok_or(Stop::Usage)?;
    let mut v = Vec::new();
    for w in &n.writes {
        let xs = if w.contains("{dir}") {
            dirs(m)
        } else {
            vec![String::new()]
        };
        for x in xs {
            v.push(w.replace("{dir}", &x).replace("{module}", m));
        }
    }
    Ok(v)
}

/// 파이썬 `fnmatch.fnmatchcase`: `*` 는 무엇이든(/ 포함), `?` 는 한 글자, `[…]` 는 글자 모음.
pub(crate) fn fnmatch(name: &str, pat: &str) -> bool {
    let mut rx = String::from("(?s)^");
    let chars: Vec<char> = pat.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        match c {
            '*' => rx.push_str(".*"),
            '?' => rx.push('.'),
            '[' => {
                let mut j = i;
                if j < chars.len() && chars[j] == '!' {
                    j += 1;
                }
                if j < chars.len() && chars[j] == ']' {
                    j += 1;
                }
                while j < chars.len() && chars[j] != ']' {
                    j += 1;
                }
                if j >= chars.len() {
                    rx.push_str("\\[");
                } else {
                    let mut body: String =
                        chars[i..j].iter().collect::<String>().replace('\\', "\\\\");
                    if let Some(rest) = body.strip_prefix('!') {
                        body = format!("^{rest}");
                    } else if body.starts_with('^') {
                        body = format!("\\{body}");
                    }
                    rx.push_str(&format!("[{body}]"));
                    i = j + 1;
                }
            }
            c => rx.push_str(&regex::escape(&c.to_string())),
        }
    }
    rx.push('$');
    Regex::new(&rx).is_ok_and(|r| r.is_match(name))
}

/// 작업 트리에서 바뀐 파일(커밋 안 된 것 · 새 파일).
pub(crate) fn changed_files(cx: &Ctx) -> Vec<String> {
    let (_, o) = cx.git(&["status", "--porcelain", "--untracked-files=all"]);
    o.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let rest: String = l.chars().skip(3).collect();
            let last = rest.rsplit(" -> ").next().unwrap_or("").to_string();
            last.trim_matches('"').to_string()
        })
        .collect()
}

/// 진행 중인 노드가 맡지 않은 곳을 고친 파일들.
pub(crate) fn scope_problems(cx: &Ctx) -> Res<Vec<String>> {
    let mut globs = Vec::new();
    for m in cx.state_modules() {
        let s = cx.stage(&m);
        if ["r", "n1", "n2"].contains(&s.as_str()) {
            globs.extend(allowed(cx, &s.to_uppercase(), &m)?);
        }
    }
    globs.extend(cx.g.outside_graph.iter().cloned());
    Ok(changed_files(cx)
        .into_iter()
        .filter(|f| !globs.iter().any(|g| fnmatch(f, g)))
        .collect())
}

/// 맡지 않은 곳을 고쳤는지.
pub(crate) fn scope(cx: &mut Ctx) -> Res {
    let bad = scope_problems(cx)?;
    if !bad.is_empty() {
        out(
            "✗ 맡지 않은 곳을 고쳤다 — 고치기: 그 변경을 되돌린다 (진행 중인 노드는 자기 모듈 폴더만 고친다)",
        );
        for f in bad {
            out(&format!("   {f}"));
        }
        return Err(Stop::Code(1));
    }
    out("✓ 고친 곳이 모두 맡은 범위 안이다");
    Ok(())
}
