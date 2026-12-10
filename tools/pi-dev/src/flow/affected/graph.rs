//! 크레이트 그래프: 역방향(cargo metadata의 path 의존) · 정방향(Cargo.toml 직접) · 파일 참조.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use regex::Regex;

use crate::core::proc::Cmd;
use crate::core::util;

pub type Graph = BTreeMap<String, BTreeSet<String>>;

/// 크레이트 폴더 이름(모듈) → 그것에 기대는 모듈들. path 의존만 본다(모든 종류). cargo가 실패하면 None.
pub fn reverse(root: &Path) -> Option<Graph> {
    let o = Cmd::new("cargo").cwd(root).args(["metadata", "--no-deps", "--format-version", "1"]).run();
    if !o.ok() {
        return None;
    }
    let meta: serde_json::Value = serde_json::from_str(&o.stdout).ok()?;
    let mut rev = Graph::new();
    for pkg in meta.get("packages")?.as_array()? {
        let me = dir_name(pkg.get("manifest_path")?.as_str()?, true)?;
        for dep in pkg.get("dependencies")?.as_array()? {
            if let Some(p) = dep.get("path").and_then(serde_json::Value::as_str) {
                rev.entry(dir_name(p, false)?).or_default().insert(me.clone());
            }
        }
    }
    Some(rev)
}

/// 경로의 마지막 이름(`parent`면 그 위 폴더의 이름).
fn dir_name(p: &str, parent: bool) -> Option<String> {
    let path = Path::new(p);
    let d = if parent { path.parent()? } else { path };
    Some(d.file_name()?.to_string_lossy().into_owned())
}

/// 모듈 → 기대는 내부 모듈들. cargo metadata와 따로, 각 Cargo.toml을 직접 읽는다(돈 · 안전 규칙의 근거).
/// 읽지 못하는 Cargo.toml이 있으면 None.
pub fn forward(root: &Path, mods: &[String]) -> Option<Graph> {
    let names: BTreeMap<String, &String> =
        mods.iter().map(|m| (crate::core::project::of(root).package(m), m)).collect();
    let kinds = ["dependencies", "dev-dependencies", "build-dependencies"];
    let mut fwd = Graph::new();
    for m in mods {
        let text = util::read(&root.join(format!("{}/Cargo.toml", crate::core::mdir(root, m)))).ok()?;
        let t: toml::Table = toml::from_str(&text).ok()?;
        let mut tables: Vec<&toml::Table> = kinds.iter().filter_map(|k| t.get(*k)?.as_table()).collect();
        if let Some(targets) = t.get("target").and_then(toml::Value::as_table) {
            for tgt in targets.values().filter_map(toml::Value::as_table) {
                tables.extend(kinds.iter().filter_map(|k| tgt.get(*k)?.as_table()));
            }
        }
        let mut deps = BTreeSet::new();
        for tab in tables {
            for (key, val) in tab {
                let name = val.get("package").and_then(toml::Value::as_str).unwrap_or(key);
                if let Some(d) = names.get(name) {
                    deps.insert((*d).clone());
                }
            }
        }
        fwd.insert(m.clone(), deps);
    }
    Some(fwd)
}

/// 시작들과 그래프로 닿는 모든 것(시작 포함).
pub fn closure<S: AsRef<str>>(start: &[S], g: &Graph) -> BTreeSet<String> {
    let mut seen: BTreeSet<String> = start.iter().map(|s| s.as_ref().to_string()).collect();
    let mut todo: Vec<String> = seen.iter().cloned().collect();
    while let Some(x) = todo.pop() {
        for n in g.get(&x).into_iter().flatten() {
            if seen.insert(n.clone()) {
                todo.push(n.clone());
            }
        }
    }
    seen
}

/// 모듈 → 그 모듈의 Rust 코드가 글로 가리키는(파일을 읽는) 다른 모듈들.
pub fn file_refs(root: &Path, mods: &[String]) -> Graph {
    let alt: Vec<String> = mods.iter().map(|m| regex::escape(m)).collect();
    let Ok(rx) = Regex::new(&format!(r"(?:\.\./|crates/)({})/", alt.join("|"))) else { return Graph::new() };
    let mut refs = Graph::new();
    for m in mods {
        for sub in ["src", "tests", "build.rs"] {
            let base = root.join(format!("{}/{sub}", crate::core::mdir(root, m)));
            let files = if base.is_file() { vec![base] } else { rs_files(&base) };
            for f in files {
                let Ok(bytes) = std::fs::read(&f) else { continue };
                let text = String::from_utf8_lossy(&bytes);
                for c in rx.captures_iter(&text) {
                    let other = &c[1];
                    if other != m {
                        refs.entry(m.clone()).or_default().insert(other.to_string());
                    }
                }
            }
        }
    }
    refs
}

/// 폴더 아래 `*.rs` 전부(없으면 빈 목록).
pub fn rs_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Graph, closure};

    #[test]
    fn closure_includes_start_and_reach() {
        let mut g = Graph::new();
        g.entry("a".into()).or_default().insert("b".into());
        g.entry("b".into()).or_default().insert("c".into());
        let got: Vec<String> = closure(&["a"], &g).into_iter().collect();
        assert_eq!(got, ["a", "b", "c"]);
        assert_eq!(closure(&["z"], &g).len(), 1);
    }
}
