//! 모듈 · 크레이트 그래프와 바뀐 파일 나누기. 옛 affected.py 의 `module_order` … `classify`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::process::{Command, Stdio};

use regex::Regex;

use super::sys::{Ctx, text};
use super::{ALL_PREFIXES, NO_CODE_FILES, NO_CODE_PREFIXES};

/// 모듈 → 모듈들.
pub type Graph = HashMap<String, BTreeSet<String>>;

/// scripts/lib.sh 의 `ALL_MODULES` 차례.
pub fn module_order(root: &Path) -> Result<Vec<String>, String> {
    let path = root.join("scripts/lib.sh");
    let t = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let rx = Regex::new(r#"(?m)^ALL_MODULES="([^"]*)""#).map_err(|e| e.to_string())?;
    let caps = rx
        .captures(&t)
        .ok_or("scripts/lib.sh 에 ALL_MODULES 가 없다")?;
    Ok(caps[1].split_whitespace().map(String::from).collect())
}

/// 차례 가운데 크레이트(crates/<모듈>/Cargo.toml)가 있는 모듈.
pub fn existing_modules(root: &Path) -> Result<Vec<String>, String> {
    Ok(module_order(root)?
        .into_iter()
        .filter(|m| root.join(format!("crates/{m}/Cargo.toml")).is_file())
        .collect())
}

/// (기준점, 바뀐 파일들) — 기준과 작업 트리(커밋 안 된 것 · 새 파일 포함)의 차이.
pub fn changed_files(ctx: &Ctx, base: &str) -> (String, Vec<String>) {
    let (code, mb) = ctx.git(&["merge-base", base, "HEAD"]);
    let start = if code == 0 && !mb.trim().is_empty() {
        mb.trim().to_string()
    } else {
        base.to_string()
    };
    let (_, diff) = ctx.git(&["diff", "--name-only", &start]);
    let (_, new) = ctx.git(&["ls-files", "-o", "--exclude-standard"]);
    let set: BTreeSet<String> = diff
        .split('\n')
        .chain(new.split('\n'))
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    (start, set.into_iter().collect())
}

fn lock_versions_changed(ctx: &Ctx, start: &str) -> bool {
    let (_, d) = ctx.git(&["diff", "-U0", start, "--", "Cargo.lock"]);
    let Ok(rx) = Regex::new(r"^[+-](version|checksum|source) = ") else {
        return true;
    };
    d.lines().any(|l| rx.is_match(l))
}

/// 경로의 마지막 이름(`/` · `\` 둘 다 가른다).
fn last_name(p: &str) -> &str {
    let p = p.trim_end_matches(['/', '\\']);
    p.rsplit(['/', '\\']).next().unwrap_or(p)
}

fn parent_name(p: &str) -> &str {
    let p = p.trim_end_matches(['/', '\\']);
    match p.rfind(['/', '\\']) {
        Some(i) => last_name(&p[..i]),
        None => "",
    }
}

/// 크레이트 폴더 이름(모듈) → 그것에 기대는 모듈들. path 의존만 본다(cargo metadata).
pub fn reverse_graph(root: &Path) -> Option<Graph> {
    let out = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let meta: serde_json::Value = serde_json::from_str(&text(&out.stdout)).ok()?;
    let mut rev = Graph::new();
    for pkg in meta.get("packages")?.as_array()? {
        let me = parent_name(pkg.get("manifest_path")?.as_str()?).to_string();
        for dep in pkg.get("dependencies")?.as_array()? {
            if let Some(p) = dep.get("path").and_then(|v| v.as_str())
                && !p.is_empty()
            {
                rev.entry(last_name(p).to_string())
                    .or_default()
                    .insert(me.clone());
            }
        }
    }
    Some(rev)
}

/// 모듈 → 기대는 내부 모듈들. 각 Cargo.toml 을 직접 읽는다(돈 · 안전 규칙의 근거).
pub fn forward_graph(root: &Path, mods: &[String]) -> Option<Graph> {
    let names: HashMap<String, String> = mods
        .iter()
        .map(|m| {
            let n = if m == "server" {
                "price-inha".to_string()
            } else {
                format!("pi-{m}")
            };
            (n, m.clone())
        })
        .collect();
    let kinds = ["dependencies", "dev-dependencies", "build-dependencies"];
    let mut fwd = Graph::new();
    for m in mods {
        let raw = std::fs::read_to_string(root.join(format!("crates/{m}/Cargo.toml"))).ok()?;
        let t: toml::Table = toml::from_str(&raw).ok()?;
        let mut tables: Vec<&toml::Table> = kinds
            .iter()
            .filter_map(|k| t.get(*k).and_then(|v| v.as_table()))
            .collect();
        if let Some(targets) = t.get("target").and_then(|v| v.as_table()) {
            for tgt in targets.values().filter_map(|v| v.as_table()) {
                tables.extend(
                    kinds
                        .iter()
                        .filter_map(|k| tgt.get(*k).and_then(|v| v.as_table())),
                );
            }
        }
        let mut deps = BTreeSet::new();
        for tab in tables {
            for (key, val) in tab {
                let name = match val.as_table() {
                    Some(d) => match d.get("package") {
                        Some(p) => p.as_str(),
                        None => Some(key.as_str()),
                    },
                    None => Some(key.as_str()),
                };
                if let Some(dep) = name.and_then(|n| names.get(n)) {
                    deps.insert(dep.clone());
                }
            }
        }
        fwd.insert(m.clone(), deps);
    }
    Some(fwd)
}

/// 시작점과 그래프로 닿는 모든 것(시작점 포함).
pub fn closure<'a>(start: impl IntoIterator<Item = &'a String>, graph: &Graph) -> BTreeSet<String> {
    let mut seen: BTreeSet<String> = start.into_iter().cloned().collect();
    let mut todo: Vec<String> = seen.iter().cloned().collect();
    while let Some(n) = todo.pop() {
        for x in graph.get(&n).into_iter().flatten() {
            if seen.insert(x.clone()) {
                todo.push(x.clone());
            }
        }
    }
    seen
}

fn rs_files(base: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(base) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") && p.is_file() {
            out.push(p);
        }
    }
}

/// 모듈 → 그 모듈의 Rust 코드가 글로 가리키는(파일을 읽는) 다른 모듈들.
pub fn file_refs(root: &Path, mods: &[String]) -> Graph {
    let alt: Vec<String> = mods.iter().map(|m| regex::escape(m)).collect();
    let mut refs = Graph::new();
    let Ok(rx) = Regex::new(&format!(r"(?:\.\./|crates/)({})/", alt.join("|"))) else {
        return refs;
    };
    for m in mods {
        for sub in ["src", "tests", "build.rs"] {
            let base = root.join(format!("crates/{m}/{sub}"));
            let mut files = Vec::new();
            if base.is_file() {
                files.push(base);
            } else if base.is_dir() {
                rs_files(&base, &mut files);
            }
            for f in files {
                let Ok(bytes) = std::fs::read(&f) else {
                    continue;
                };
                let t = String::from_utf8_lossy(&bytes);
                for c in rx.captures_iter(&t) {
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

/// 바뀐 파일을 나눈 것.
pub struct Data {
    /// 범위 안 바뀐 파일(전체 범위면 None).
    pub files: Option<Vec<String>>,
    /// 코드가 바뀐 모듈.
    pub code: BTreeSet<String>,
    /// 시험만 바뀐 모듈.
    pub test: BTreeSet<String>,
    /// 범위 밖 모듈과 까닭.
    pub ignored: BTreeMap<String, String>,
    /// 모듈 차례.
    pub order: Vec<String>,
    /// 있는 모듈.
    pub existing: Vec<String>,
}

/// 나눈 결과: 전체(까닭) 또는 자료.
pub enum Class {
    /// 전체를 돈다.
    All(String),
    /// 영향 범위 자료.
    Some(Data),
}

/// 바뀐 파일을 나눈다.
pub fn classify(ctx: &Ctx, base: &str, focus: &[String], wip: &[String]) -> Result<Class, String> {
    if !ctx.ok_commit(base) {
        return Ok(Class::All(format!("기준 {base} 이 커밋이 아니다")));
    }
    let (start, files) = changed_files(ctx, base);
    let order = module_order(&ctx.root)?;
    let existing = existing_modules(&ctx.root)?;
    let (mut code, mut test, mut ignored, mut used) = (
        BTreeSet::new(),
        BTreeSet::new(),
        BTreeMap::new(),
        Vec::new(),
    );
    let crate_rx = Regex::new(r"^crates/([^/]+)/(.*)$").map_err(|e| e.to_string())?;
    let brief_rx = Regex::new(r"^docs/dev/modules/[^/]+\.md$").map_err(|e| e.to_string())?;
    for f in &files {
        if ALL_PREFIXES.iter().any(|p| f.starts_with(p)) {
            return Ok(Class::All(format!("그래프가 못 따라가는 파일이 바뀜: {f}")));
        }
        if f == "Cargo.lock" {
            if lock_versions_changed(ctx, &start) {
                return Ok(Class::All("Cargo.lock 의 판이 바뀜".into()));
            }
            continue;
        }
        if let Some(mm) = crate_rx.captures(f) {
            let (c, rest) = (mm[1].to_string(), &mm[2]);
            if !existing.contains(&c) {
                return Ok(Class::All(format!(
                    "크레이트가 아닌 곳이거나 지운 크레이트: {f}"
                )));
            }
            if wip.contains(&c) {
                ignored
                    .entry(c)
                    .or_insert_with(|| "다른 노드가 작업 중 — 그 모듈의 G2 가 본다".to_string());
                continue;
            }
            if !focus.is_empty() && !focus.contains(&c) {
                ignored.entry(c).or_insert_with(|| {
                    "다른 모듈의 변경 — 그 모듈의 G2 와 push 전 검사가 본다".to_string()
                });
                continue;
            }
            used.push(f.clone());
            if rest.starts_with("tests/") {
                test.insert(c);
            } else {
                code.insert(c);
            }
            continue;
        }
        if brief_rx.is_match(f) {
            continue;
        }
        if NO_CODE_PREFIXES.iter().any(|p| f.starts_with(p))
            || NO_CODE_FILES.contains(&f.as_str())
            || (!f.contains('/') && f.ends_with(".md"))
        {
            continue;
        }
        return Ok(Class::All(format!("모르는 곳이 바뀜: {f}")));
    }
    Ok(Class::Some(Data {
        files: Some(used),
        code,
        test,
        ignored,
        order,
        existing,
    }))
}

#[cfg(test)]
mod tests {
    use super::{last_name, parent_name};

    #[test]
    fn names_split_both_slashes() {
        assert_eq!(parent_name(r"C:\w\crates\store\Cargo.toml"), "store");
        assert_eq!(parent_name("/w/crates/server/Cargo.toml"), "server");
        assert_eq!(last_name(r"C:\w\crates\secrets"), "secrets");
        assert_eq!(last_name("/w/crates/ai/"), "ai");
    }
}
