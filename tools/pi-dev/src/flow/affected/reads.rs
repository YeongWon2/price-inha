//! 실제로 읽은 파일 · 값(2026-12-08 결정 27 "이어진 것만 검사"): 시험 대상이 실측 기록에서 **지나간 줄**에 적은
//! 경로 글자 그대로를 그 대상이 읽는 파일로 본다. 이름 · 폴더 이름만 같은 시험은 고르지 않는다.
//!
//! - 경로: 글자 `"a/b/c"`(앞의 `/` · `./` · `../`는 뗀다)를 저장소 맨 위 · 크레이트 폴더 · `crates/` 기준으로 놓고,
//!   첫 칸이 거기 있으면 그 경로(파일이든 폴더든, 지금 없어도)를 읽는다고 본다. 한 칸짜리 글(`"docs"`)은
//!   크레이트 폴더 안 것만 본다 — 폴더 이름만 같은 다른 곳은 읽는 근거가 아니다.
//! - 값: 규격 파일(JSON · TOML)은 값이 바뀐 열쇠 이름을 지나간 줄에 글자로 적은 대상만 읽는다고 본다.
//!   그 파일의 열쇠를 하나도 적지 않은 대상은 파일을 통째로 쓰는 것으로 본다.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// 한 시험 대상이 읽는 것.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reads {
    /// 저장소 기준 경로(파일 · 폴더).
    pub paths: BTreeSet<String>,
    /// 지나간 줄의 글자들(규격 열쇠를 찾는다).
    pub lits: BTreeSet<String>,
}

impl Reads {
    /// 파일 `f`를 읽는 경로(그 파일이거나 그 파일을 담은 폴더).
    #[must_use]
    pub fn path_for(&self, f: &str) -> Option<&str> {
        self.paths
            .iter()
            .find(|p| f == p.as_str() || f.strip_prefix(p.as_str()).is_some_and(|r| r.starts_with('/')))
            .map(String::as_str)
    }
}

/// 줄 하나의 큰따옴표 글자들(escape는 그대로 뗀다).
#[must_use]
pub fn literals(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Option<String> = None;
    let mut esc = false;
    for ch in line.chars() {
        match (&mut cur, ch) {
            (Some(s), _) if esc => {
                s.push(ch);
                esc = false;
            }
            (Some(_), '\\') => esc = true,
            (Some(_), '"') => out.push(cur.take().unwrap_or_default()),
            (Some(s), _) => s.push(ch),
            (None, '"') => cur = Some(String::new()),
            (None, _) => {}
        }
    }
    out
}

/// 글자 `lit`이 모듈 `m`의 시험에서 가리키는 저장소 경로들.
#[must_use]
pub fn resolve(root: &Path, m: &str, lit: &str) -> Vec<String> {
    let t = lit.trim().replace('\\', "/");
    if t.is_empty() || t.contains("://") || t.chars().any(|c| c.is_whitespace() || "{}<>|*?$".contains(c)) {
        return Vec::new();
    }
    let comps: Vec<&str> = t.split('/').filter(|c| !c.is_empty() && *c != "." && *c != "..").collect();
    let Some(first) = comps.first() else { return Vec::new() };
    let joined = comps.join("/");
    let mut out = Vec::new();
    let own = crate::core::mdir(root, m);
    let parent = crate::core::mparent(root);
    let mut bases = vec![own.as_str()];
    if comps.len() >= 2 {
        bases.extend(["", parent.as_str()]);
    }
    for b in bases {
        let at = if b.is_empty() { root.join(first) } else { root.join(b).join(first) };
        if at.exists() {
            out.push(if b.is_empty() { joined.clone() } else { format!("{b}/{joined}") });
        }
    }
    out
}

/// 시험 글들(그 글, 지나간 줄 범위들)에서 읽는 것을 모은다.
#[must_use]
pub fn collect(root: &Path, m: &str, texts: &[(String, Vec<(u32, u32)>)]) -> Reads {
    let mut r = Reads::default();
    for (text, hit) in texts {
        for (i, line) in text.lines().enumerate() {
            let n = u32::try_from(i + 1).unwrap_or(u32::MAX);
            if !hit.iter().any(|&(s, e)| s <= n && n <= e) {
                continue;
            }
            for lit in literals(line) {
                r.paths.extend(resolve(root, m, &lit));
                r.lits.insert(lit);
            }
        }
    }
    r
}

/// 규격 파일(JSON · TOML)의 잎 열쇠 → 값 글.
fn leaves(name: &str, text: &str) -> Option<BTreeMap<String, String>> {
    let v: serde_json::Value = if name.ends_with(".json") {
        serde_json::from_str(text).ok()?
    } else if name.ends_with(".toml") {
        serde_json::to_value(toml::from_str::<toml::Table>(text).ok()?).ok()?
    } else {
        return None;
    };
    let mut out = BTreeMap::new();
    walk("", &v, &mut out);
    Some(out)
}

fn walk(at: &str, v: &serde_json::Value, out: &mut BTreeMap<String, String>) {
    let key = |k: &str| if at.is_empty() { k.to_string() } else { format!("{at}.{k}") };
    match v {
        serde_json::Value::Object(o) => o.iter().for_each(|(k, x)| walk(&key(k), x, out)),
        serde_json::Value::Array(a) => a.iter().enumerate().for_each(|(i, x)| walk(&key(&i.to_string()), x, out)),
        _ => {
            out.insert(at.to_string(), v.to_string());
        }
    }
}

/// 규격 파일의 바뀐 열쇠들과 모든 열쇠 이름(칸마다). 규격 파일이 아니거나 못 읽으면 `None`.
#[must_use]
pub fn changed_keys(name: &str, old: &str, new: &str) -> Option<(BTreeSet<String>, BTreeSet<String>)> {
    let (a, b) = (leaves(name, old)?, leaves(name, new)?);
    let mut changed = BTreeSet::new();
    for k in a.keys().chain(b.keys()) {
        if a.get(k) != b.get(k) {
            changed.insert(k.clone());
        }
    }
    let names = a.keys().chain(b.keys()).flat_map(|k| k.split('.').map(str::to_string)).collect();
    Some((changed, names))
}

/// 대상이 바뀐 규격 값을 읽나: 바뀐 열쇠의 어느 칸이든 글자로 적었거나, 그 파일의 열쇠를 하나도 적지 않았다(통째로 씀).
/// 읽으면 그 열쇠(통째면 `*`).
#[must_use]
pub fn reads_value(r: &Reads, changed: &BTreeSet<String>, names: &BTreeSet<String>) -> Option<String> {
    let named = |k: &str| k.split('.').any(|s| r.lits.contains(s)) || r.lits.contains(k);
    if let Some(k) = changed.iter().find(|k| named(k)) {
        return Some(k.clone());
    }
    let numeric = |s: &String| s.chars().all(|c| c.is_ascii_digit());
    (!names.iter().any(|n| !numeric(n) && r.lits.contains(n))).then(|| "*".to_string())
}

#[cfg(test)]
mod tests {
    use super::{Reads, changed_keys, collect, literals, reads_value, resolve};
    use std::collections::BTreeSet;

    fn tree(files: &[&str]) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("pi-reads-{}-{}", std::process::id(), files.len()));
        let _ = std::fs::remove_dir_all(&root);
        for f in files {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap_or(&root)).unwrap();
            std::fs::write(p, "").unwrap();
        }
        root
    }

    fn set(v: &[&str]) -> BTreeSet<String> {
        v.iter().map(|x| (*x).to_string()).collect()
    }

    #[test]
    fn literals_on_a_line() {
        assert_eq!(literals(r#"a.join("docs/x.md").join("b\"c")"#), vec!["docs/x.md", "b\"c"]);
        assert_eq!(literals("let x = 1;"), Vec::<String>::new());
    }

    #[test]
    fn resolves_paths_not_bare_folder_names() {
        let root = tree(&["docs/domain/d.md", "crates/a/tests/fx/s.json", "crates/b/tests/f.db", ".github/w.yml"]);
        assert_eq!(resolve(&root, "a", "docs/domain/d.md"), vec!["docs/domain/d.md"]);
        assert_eq!(resolve(&root, "a", "docs"), Vec::<String>::new(), "폴더 이름만");
        assert_eq!(resolve(&root, "a", "tests/fx/s.json"), vec!["crates/a/tests/fx/s.json"]);
        assert_eq!(resolve(&root, "a", "/../b/tests/f.db"), vec!["crates/b/tests/f.db"]);
        assert_eq!(resolve(&root, "a", "docs/gone"), vec!["docs/gone"], "지금 없는 경로도 읽는 자리");
        assert_eq!(resolve(&root, "a", "../../etc/passwd"), Vec::<String>::new());
        assert_eq!(resolve(&root, "a", "https://x/y"), Vec::<String>::new());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn only_lines_that_ran_count() {
        let root = tree(&["docs/a.md", "docs/b.md"]);
        let text = "fn t() {\n    let _ = \"docs/a.md\";\n}\nfn u() {\n    let _ = \"docs/b.md\";\n}\n".to_string();
        let r = collect(&root, "x", &[(text, vec![(1, 3)])]);
        assert_eq!(r.paths, set(&["docs/a.md"]));
        assert_eq!(r.path_for("docs/a.md"), Some("docs/a.md"));
        assert_eq!(r.path_for("docs/b.md"), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn value_readers() {
        let (changed, names) = changed_keys("s.json", r#"{"alpha":1,"beta":{"c":2}}"#, r#"{"alpha":3,"beta":{"c":2}}"#)
            .unwrap_or_default();
        assert_eq!(changed, set(&["alpha"]));
        let reads = |lits: &[&str]| Reads { paths: BTreeSet::new(), lits: set(lits) };
        assert_eq!(reads_value(&reads(&["alpha"]), &changed, &names), Some("alpha".into()));
        assert_eq!(reads_value(&reads(&["beta", "c"]), &changed, &names), None, "다른 값만 읽음");
        assert_eq!(reads_value(&reads(&["s.json"]), &changed, &names), Some("*".into()), "통째로 씀");
        assert!(changed_keys("x.md", "a", "b").is_none());
        let t = changed_keys("c.toml", "[a]\nb = 1\n", "[a]\nb = 2\n").unwrap_or_default();
        assert_eq!(t.0, set(&["a.b"]));
    }
}
