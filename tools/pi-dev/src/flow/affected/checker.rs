//! 검사기(`tools/pi-dev`) 파일이 어느 검사 판정에 닿는가(2026-12-07 사용자 "파일이 영향이갈때만 검사").
//!
//! 검사기 소스의 파일 단위 참조 그래프를 글에서 읽는다(주석 · `#[cfg(test)]` 뒤는 뺀다).
//! - 파일은 `crate::…` · `super::…` · `self::…` 경로가 가리키는 모듈 중 가장 깊은 것의 파일에 기댄다(뿌리 `main.rs` 빼고).
//! - 비공개 하위 모듈(`mod x;`)에는 늘 기댄다(그 모듈을 돕는 코드다). 공개 하위 모듈(`pub mod x;`)은 `x::`로 쓸 때만.
//!
//! 자체 시험이 부르는 명령(`tests/selftest`의 `pi(&["명령"`)과 그 명령이 다시 부르는 명령(`self_exe()`를 쓰는 파일의 `.arg("명령")`)을
//! `main.rs`의 분배(`"명령" => 모듈::함수(`)로 모듈에 잇고, 거기서 닿는 파일만 자체 시험 도장에 넣는다.
//! 모르는 명령이 나오면 안전하게 검사기 파일 전부를 넣는다.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

/// 검사기 소스 폴더.
#[must_use]
pub fn src_dir() -> String {
    crate::core::kit("src")
}
/// 자체 시험(통합 시험) 폴더.
#[must_use]
pub fn selftest() -> String {
    crate::core::kit("tests/selftest")
}

static MOD_RX: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*(pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;").ok());
static KW_RX: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?:^|[^\w:])(crate|super|self)::").ok());
static CMD_RX: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r#"pi\(&\["([a-z][a-z-]*)""#).ok());
static DISPATCH_RX: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#""([a-z][a-z-]*)"\s*=>\s*((?:\w+::)+)\w+\("#).ok());
static ARG_RX: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r#"\.arg\("([a-z][a-z-]*)"\)"#).ok());

fn rx(r: &LazyLock<Option<Regex>>) -> Option<&Regex> {
    r.as_ref()
}

/// 검사기 소스: `SRC` 아래 상대 경로 → 주석 · 시험을 뺀 글.
pub struct Src {
    code: BTreeMap<String, String>,
}

impl Src {
    #[must_use]
    pub fn load(root: &Path) -> Self {
        let base = root.join(src_dir());
        let mut code = BTreeMap::new();
        for p in rs_files(&base) {
            let rel = crate::core::util::rel(&base, &p);
            code.insert(rel, strip(&std::fs::read_to_string(&p).unwrap_or_default()));
        }
        Self { code }
    }

    /// 모듈 경로의 파일(`a/b.rs` · `a/b/mod.rs`, 뿌리는 `main.rs`).
    fn file_of(&self, m: &[String]) -> Option<String> {
        if m.is_empty() {
            return Some("main.rs".into()).filter(|f| self.code.contains_key(f));
        }
        let j = m.join("/");
        [format!("{j}.rs"), format!("{j}/mod.rs")].into_iter().find(|f| self.code.contains_key(f))
    }

    /// 파일 하나가 기대는 파일들.
    fn deps(&self, rel: &str) -> BTreeSet<String> {
        let me = module_of(rel);
        let text = self.code.get(rel).map_or("", String::as_str);
        let mut out = BTreeSet::new();
        if let Some(r) = rx(&MOD_RX) {
            for c in r.captures_iter(text) {
                let name = c.get(2).map_or("", |x| x.as_str());
                let public = c.get(1).is_some();
                if !public || uses(text, name) {
                    let mut m = me.clone();
                    m.push(name.to_string());
                    out.extend(self.file_of(&m));
                }
            }
        }
        if let Some(r) = rx(&KW_RX) {
            for c in r.captures_iter(text) {
                let (Some(kw), Some(all)) = (c.get(1), c.get(0)) else { continue };
                let base = match kw.as_str() {
                    "crate" => Vec::new(),
                    "super" => me[..me.len().saturating_sub(1)].to_vec(),
                    _ => me.clone(),
                };
                let mut paths = Vec::new();
                tree(&[], &text[all.end()..], &mut paths);
                for segs in paths {
                    out.extend(self.deepest(&base, &segs));
                }
            }
        }
        out.remove(rel);
        out
    }

    /// `base`에서 `segs`를 따라간 경로 중 파일이 있는 가장 깊은 모듈(뿌리 빼고).
    fn deepest(&self, base: &[String], segs: &[String]) -> Option<String> {
        let mut full = base.to_vec();
        for s in segs {
            match s.as_str() {
                "super" => {
                    full.pop();
                }
                "self" => {}
                _ => full.push(s.clone()),
            }
        }
        (1..=full.len()).rev().find_map(|k| self.file_of(&full[..k]))
    }

    /// 모듈들의 파일에서 닿는 파일 전부(그 파일들 포함, `SRC` 아래 상대 경로).
    #[must_use]
    pub fn closure(&self, start: &[String]) -> BTreeSet<String> {
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut stack: Vec<String> = start.to_vec();
        while let Some(f) = stack.pop() {
            if seen.insert(f.clone()) {
                stack.extend(self.deps(&f).into_iter().filter(|d| !seen.contains(d)));
            }
        }
        seen
    }

    /// 명령 → 그 명령을 맡은 모듈의 파일(`main.rs`의 분배).
    fn dispatch(&self) -> BTreeMap<String, String> {
        let text = self.code.get("main.rs").map_or("", String::as_str);
        let mut out = BTreeMap::new();
        if let Some(r) = rx(&DISPATCH_RX) {
            for c in r.captures_iter(text) {
                let (Some(cmd), Some(path)) = (c.get(1), c.get(2)) else { continue };
                let m: Vec<String> = path.as_str().trim_end_matches("::").split("::").map(str::to_string).collect();
                if let Some(f) = self.deepest(&[], &m) {
                    out.insert(cmd.as_str().to_string(), f);
                }
            }
        }
        out
    }

    /// 명령들과 그 명령이 다시 부르는 명령의 파일에서 닿는 파일 전부. 모르는 명령이면 `None`.
    #[must_use]
    pub fn for_commands(&self, cmds: &BTreeSet<String>) -> Option<BTreeSet<String>> {
        let table = self.dispatch();
        let (mut done, mut todo): (BTreeSet<String>, Vec<String>) = (BTreeSet::new(), cmds.iter().cloned().collect());
        let mut files = BTreeSet::from(["main.rs".to_string()]);
        while let Some(c) = todo.pop() {
            if !done.insert(c.clone()) {
                continue;
            }
            let more = self.closure(&[table.get(&c)?.clone()]);
            for f in &more {
                // 자기를 다시 부르는 파일: 명령 이름인 `.arg("…")`를 그 명령으로 본다.
                let text = self.code.get(f).map_or("", String::as_str);
                if let (true, Some(r)) = (text.contains("self_exe()"), rx(&ARG_RX)) {
                    let called = r.captures_iter(text).filter_map(|x| x.get(1)).map(|x| x.as_str().to_string());
                    todo.extend(called.filter(|x| table.contains_key(x)));
                }
            }
            files.extend(more);
        }
        Some(files)
    }

    /// 검사기 파일 전부.
    #[must_use]
    pub fn all(&self) -> BTreeSet<String> {
        self.code.keys().cloned().collect()
    }
}

/// 자체 시험이 판정에 쓰는 검사기 파일들(저장소 기준 경로). 모르는 명령이 있으면 검사기 파일 전부.
#[must_use]
pub fn selftest_files(root: &Path) -> BTreeSet<String> {
    let src = Src::load(root);
    let mut cmds = BTreeSet::new();
    for p in rs_files(&root.join(selftest())) {
        let text = std::fs::read_to_string(&p).unwrap_or_default();
        if let Some(r) = rx(&CMD_RX) {
            cmds.extend(r.captures_iter(&text).filter_map(|c| c.get(1)).map(|c| c.as_str().to_string()));
        }
    }
    let files = src.for_commands(&cmds).unwrap_or_else(|| src.all());
    files.into_iter().map(|f| format!("{}/{f}", src_dir())).collect()
}

/// 모듈(예: `["flow", "install_test"]`)의 파일에서 닿는 검사기 파일들(저장소 기준 경로).
#[must_use]
pub fn module_files(root: &Path, m: &[&str]) -> Vec<String> {
    let src = Src::load(root);
    let m: Vec<String> = m.iter().map(|s| (*s).to_string()).collect();
    let Some(start) = src.file_of(&m) else { return Vec::new() };
    src.closure(&[start]).into_iter().map(|f| format!("{}/{f}", src_dir())).collect()
}

/// 파일 → 모듈 경로(`main.rs` → 뿌리, `a/mod.rs` · `a.rs` → `a`).
fn module_of(rel: &str) -> Vec<String> {
    if rel == "main.rs" {
        return Vec::new();
    }
    let mut m: Vec<String> = rel.trim_end_matches(".rs").split('/').map(str::to_string).collect();
    if m.last().is_some_and(|x| x == "mod") {
        m.pop();
    }
    m
}

/// 글에서 `name::`으로 쓰는가(앞이 낱말 글자가 아닐 때).
fn uses(text: &str, name: &str) -> bool {
    let pat = format!("{name}::");
    text.match_indices(&pat)
        .any(|(i, _)| text[..i].chars().next_back().is_none_or(|c| !(c.is_alphanumeric() || c == '_')))
}

/// `use` 나무 하나를 읽어 경로들을 `out`에 더한다(`a::b::{c, d::e}` → `a::b::c` · `a::b::d::e`).
fn tree(prefix: &[String], s: &str, out: &mut Vec<Vec<String>>) {
    let mut path = prefix.to_vec();
    let mut rest = s.trim_start();
    loop {
        if let Some(r) = rest.strip_prefix('{') {
            let end = close(r);
            for item in split_top(&r[..end]) {
                tree(&path, item, out);
            }
            return;
        }
        let n = rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len());
        if n == 0 {
            break;
        }
        path.push(rest[..n].to_string());
        match rest[n..].trim_start().strip_prefix("::") {
            Some(r) => rest = r.trim_start(),
            None => break,
        }
    }
    out.push(path);
}

/// `{` 바로 뒤 글에서 짝이 맞는 `}`의 자리(없으면 끝).
fn close(s: &str) -> usize {
    let mut depth = 0usize;
    for (i, c) in s.char_indices() {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => return i,
            '}' => depth -= 1,
            _ => {}
        }
    }
    s.len()
}

/// 맨 바깥 쉼표로 나눈다.
fn split_top(s: &str) -> Vec<&str> {
    let (mut out, mut depth, mut start) = (Vec::new(), 0usize, 0usize);
    for (i, c) in s.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out.into_iter().filter(|x| !x.trim().is_empty()).collect()
}

/// 시험(`#[cfg(test)]` 뒤)과 `//` 주석을 뺀 글. `://`(주소)는 주석이 아니다.
fn strip(text: &str) -> String {
    let text = text.split("#[cfg(test)]").next().unwrap_or(text);
    text.lines()
        .map(|l| {
            let cut = l.match_indices("//").find(|(i, _)| *i == 0 || !l[..*i].ends_with(':')).map(|(i, _)| i);
            cut.map_or(l, |i| &l[..i])
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn rs_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::{Src, tree};
    use std::collections::BTreeSet;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_string()).collect()
    }

    #[test]
    fn reads_use_trees() {
        let mut out = Vec::new();
        tree(&[], "flow::affected::{self, Plan, fp::{Ids, Tools}};", &mut out);
        assert_eq!(
            out,
            vec![
                s(&["flow", "affected", "self"]),
                s(&["flow", "affected", "Plan"]),
                s(&["flow", "affected", "fp", "Ids"]),
                s(&["flow", "affected", "fp", "Tools"]),
            ]
        );
    }

    #[test]
    fn closure_follows_references_not_neighbours() {
        let root = std::env::temp_dir().join(format!("pi-checker-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let files = [
            (
                "main.rs",
                "mod core;\nmod flow;\nfn main() { match c { \"verify\" => flow::verify::run(), \"hook\" => flow::hook::run(), _ => {} } }",
            ),
            ("core/mod.rs", "pub mod util;\npub struct Repo;"),
            ("core/util.rs", "pub fn sha() {}"),
            ("flow/mod.rs", "pub mod verify;\npub mod hook;\npub mod release;\npub mod install;"),
            (
                "flow/verify.rs",
                "mod web;\nuse crate::core::Repo;\n// crate::flow::hook 는 주석\nfn run() { Cmd::new(&self_exe()).arg(\"test-install\"); }",
            ),
            ("flow/verify/web.rs", "use super::Run;"),
            ("flow/hook.rs", "use crate::core::util;"),
            ("flow/install.rs", "fn t() { crate::core::util::sha(); }"),
            ("flow/release.rs", "mod ci;\nfn r() {}\n#[cfg(test)]\nmod tests { use crate::flow::hook; }"),
            ("flow/release/ci.rs", "use super::r;"),
        ];
        for (f, text) in files {
            let p = root.join(crate::core::kit("src")).join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        let set = |v: &[&str]| v.iter().map(|x| (*x).to_string()).collect::<BTreeSet<String>>();
        let src = Src::load(&root);
        // 분배에 없는 명령을 자체 시험이 부르면 모른다 → None(검사기 파일 전부).
        assert_eq!(src.for_commands(&set(&["nope"])), None);
        // 명령이 아닌 `.arg("…")`(분배에 없는 이름)는 다시 부르는 명령이 아니다.
        let cmds = set(&["verify"]);
        assert_eq!(
            src.for_commands(&cmds),
            Some(set(&["main.rs", "flow/verify.rs", "flow/verify/web.rs", "core/mod.rs"]))
        );
        let main = root.join(crate::core::kit("src/main.rs"));
        let text = std::fs::read_to_string(&main).unwrap();
        std::fs::write(&main, text.replace("_ => {}", "\"test-install\" => flow::install::run(), _ => {}")).unwrap();
        let got = Src::load(&root).for_commands(&cmds).unwrap();
        let want =
            set(&["main.rs", "flow/verify.rs", "flow/verify/web.rs", "core/mod.rs", "core/util.rs", "flow/install.rs"]);
        assert_eq!(got, want);
        let _ = std::fs::remove_dir_all(&root);
    }
}
