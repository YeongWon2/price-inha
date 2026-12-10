//! 항목 이름 도달(2026-12-07 결정 13): 크레이트 코드(`src/`)가 바뀌어도 바뀐 항목에 닿는 시험 대상만 고른다.
//!
//! 1. 바뀐 `src` 파일의 옛 글 · 새 글에서 맨 앞 칸에 정의한 이름(fn · struct · enum · trait · type · const ·
//!    static · `impl` 대상 · `pub use`)을 모은다 — 지운 이름도 들어가 깨진 컴파일을 놓치지 않는다.
//! 2. 같은 크레이트에서 그 이름을 글로 쓰는 파일로 번진다(그 파일의 정의도 더한다). 늘지 않을 때까지.
//! 3. 그 크레이트의 시험 대상 중 모은 이름을 쓰는 것과 단위 시험(`lib` · `bins`)을 돈다.
//! 4. 기대는 크레이트는 기댄 크레이트들이 모은 이름에서 다시 시작한다. 하나도 닿지 않으면 건너뛴다.
//! 5. 크레이트 전체로: `lib.rs` · `main.rs` · `mod.rs` · Rust가 아닌 파일이 바뀜, 매크로를 정의한 파일에 닿음,
//!    이름을 못 읽음. 문서 시험이 있는 크레이트는 코드에 닿으면 `doc`(따로 `--doc`)도 돈다. 고르기가 놓친 위험은 받아들인다 — 전체는 사람이 `cargo pi verify --full --no-cache`로 돌린다(결정 17).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::Graph;
use crate::core::{git, util};

/// 크레이트마다 고른 것.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    /// 크레이트 시험 전부.
    Whole,
    /// 이 대상들만(`lib` · `bins` · 시험 대상 이름). 비면 그 크레이트는 닿지 않았다.
    Targets(BTreeSet<String>),
}

/// 표준 트레이트: `impl Display for X`는 X만 이름에 넣는다(넣으면 거의 모든 파일이 닿는다).
const STD_TRAITS: [&str; 26] = [
    "Display",
    "Debug",
    "From",
    "Into",
    "TryFrom",
    "TryInto",
    "Default",
    "Clone",
    "Copy",
    "PartialEq",
    "Eq",
    "PartialOrd",
    "Ord",
    "Hash",
    "Error",
    "Drop",
    "Iterator",
    "IntoIterator",
    "FromStr",
    "AsRef",
    "Deref",
    "DerefMut",
    "Serialize",
    "Deserialize",
    "Send",
    "Sync",
];

static ITEM: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"(?m)^(?:pub(?:\([^)]*\))?\s+)?(?:(?:async|const|unsafe|extern\s+"[^"]*")\s+)*(?:fn|struct|enum|trait|type|const|static|union)\s+([A-Za-z_][A-Za-z0-9_]*)"#,
    )
    .ok()
});
static IMPL: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?m)^(?:unsafe\s+)?impl\b(?:<[^{]*?>)?\s+(?:!?([A-Za-z_][\w:]*)(?:<[^{]*?>)?\s+for\s+)?&?(?:mut\s+)?(?:dyn\s+)?([A-Za-z_][\w:]*)").ok()
});
static USE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?m)^pub(?:\([^)]*\))?\s+use\s+([^;]+);").ok());
static WORD: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"[A-Za-z_][A-Za-z0-9_]*").ok());

/// 파일이 정의한 이름들. 매크로를 정의하면 `None`(어디서 쓰는지 이름으로 못 따라간다).
/// `reexports`면 `pub use`로 다시 내보내는 이름도 — 바뀐 파일에만 쓴다. 번질 때 세면 lib.rs가 닿는 순간
/// 크레이트의 모든 이름으로 번진다(다시 내보내기는 동작을 바꾸지 않는다).
#[must_use]
pub fn defined(text: &str, reexports: bool) -> Option<BTreeSet<String>> {
    if text.contains("macro_rules!") {
        return None;
    }
    let (item, imp, used, word) = (ITEM.as_ref()?, IMPL.as_ref()?, USE.as_ref()?, WORD.as_ref()?);
    let mut out = BTreeSet::new();
    out.extend(item.captures_iter(text).filter_map(|c| c.get(1)).map(|m| m.as_str().to_string()));
    for c in imp.captures_iter(text) {
        let last = |i: usize| c.get(i).and_then(|m| m.as_str().rsplit("::").next().map(str::to_string));
        out.extend(last(2));
        out.extend(last(1).filter(|t| !STD_TRAITS.contains(&t.as_str())));
    }
    for c in used.captures_iter(text).filter(|_| reexports) {
        let list = c.get(1).map_or("", |m| m.as_str());
        let names = word.find_iter(list).map(|m| m.as_str()).filter(|w| !["crate", "self", "super", "as"].contains(w));
        out.extend(names.map(str::to_string));
    }
    Some(out)
}

/// 글에 나오는 낱말들.
fn words(text: &str) -> BTreeSet<&str> {
    WORD.as_ref().map_or_default(|w| w.find_iter(text).map(|m| m.as_str()).collect())
}

/// 크레이트 하나의 소스 · 시험 글.
struct Crate {
    /// `src/` 아래 파일(저장소 기준 경로 → 글).
    src: BTreeMap<String, String>,
    /// 시험 대상 → 그 대상과 `mod`로 부르는 파일들의 글.
    tests: BTreeMap<String, String>,
    lib: bool,
    bins: bool,
    /// 문서 시험(백틱 세 개로 연 코드 블록)이 있다 — 코드에 닿으면 대상 `doc`(따로 `--doc`)을 더한다.
    doctests: bool,
}

impl Crate {
    fn load(root: &Path, m: &str) -> Self {
        let dir = root.join(crate::core::mdir(root, m));
        let mut src = BTreeMap::new();
        for p in rs_files(&dir.join("src")) {
            if let Ok(t) = util::read(&p) {
                src.insert(util::rel(root, &p), t);
            }
        }
        let doctests = src.values().any(|t| t.lines().any(|l| is_doc_fence(l.trim_start())));
        Self {
            tests: test_texts(&dir.join("tests")),
            lib: dir.join("src/lib.rs").is_file(),
            bins: dir.join("src/main.rs").is_file() || dir.join("src/bin").is_dir(),
            doctests,
            src,
        }
    }
}

fn is_doc_fence(l: &str) -> bool {
    let rest = l.strip_prefix("///").or_else(|| l.strip_prefix("//!")).map(str::trim_start);
    // 확실히 Rust가 아닌 블록만 뺀다(`no_run` · `should_panic` 등도 문서 시험이다).
    let not_rust = ["text", "ignore", "sh", "bash", "console", "toml", "json", "yaml", "sql", "ts", "js", "html", "md"];
    rest.and_then(|r| r.strip_prefix("```"))
        .is_some_and(|lang| !not_rust.contains(&lang.split(',').next().unwrap_or("").trim()))
}

/// 고르기. `files`는 바뀐 크레이트 파일(`crates/…`), `start`는 기준 커밋, `code`는 코드가 바뀐 크레이트,
/// `whole`은 처음부터 전체인 크레이트(공통 의존 · lock이 바뀜), `fwd`는 크레이트 → 기대는 크레이트(직접).
pub struct Input<'a> {
    pub files: &'a [String],
    pub start: &'a str,
    pub code: &'a BTreeSet<String>,
    pub whole: &'a BTreeSet<String>,
    pub fwd: &'a Graph,
}

/// 크레이트마다 고른 것(코드가 바뀌었거나 그것에 기대는 크레이트만).
#[must_use]
pub fn pick(root: &Path, order: &[String], i: &Input<'_>) -> BTreeMap<String, Pick> {
    let mut names: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut out = BTreeMap::new();
    for m in order {
        let seeds: BTreeSet<String> =
            i.fwd.get(m).into_iter().flatten().filter_map(|d| names.get(d)).flatten().cloned().collect();
        if seeds.is_empty() && !i.code.contains(m) {
            continue; // 이 크레이트에 닿는 것이 없다
        }
        let c = Crate::load(root, m);
        let (pick, reached) = one(root, m, &c, &seeds, i);
        names.insert(m.clone(), reached);
        out.insert(m.clone(), pick);
    }
    out
}

/// 크레이트 하나: (고른 것, 기대는 크레이트로 넘길 이름들).
fn one(root: &Path, m: &str, c: &Crate, seeds: &BTreeSet<String>, i: &Input<'_>) -> (Pick, BTreeSet<String>) {
    let all_names = || c.src.values().filter_map(|t| defined(t, true)).flatten().collect::<BTreeSet<_>>();
    let whole = || (Pick::Whole, all_names().into_iter().chain(seeds.iter().cloned()).collect());
    if i.whole.contains(m) {
        return whole();
    }
    let pre = format!("{}/", crate::core::mdir(root, m));
    let mut n = seeds.clone();
    let mut reached: BTreeSet<String> = BTreeSet::new();
    for f in i.files.iter().filter(|f| f.starts_with(&pre)) {
        let rest = &f[pre.len()..];
        if rest.starts_with("tests/") || super::is_web_source(rest) {
            continue; // 시험은 targets::for_tests가, 화면 소스는 web 계획과 그 경로를 읽는 대상(scan)이 고른다
        }
        let base = rest.rsplit('/').next().unwrap_or(rest);
        if !rest.starts_with("src/") || !rest.ends_with(".rs") || ["lib.rs", "main.rs", "mod.rs"].contains(&base) {
            return whole();
        }
        let old = git::run(root, &["show", &format!("{}:{f}", i.start)]);
        let old = if old.ok() { old.stdout } else { String::new() };
        let new = c.src.get(f.as_str()).cloned().unwrap_or_default();
        match (defined(&old, true), defined(&new, true)) {
            (Some(a), Some(b)) if !(a.is_empty() && b.is_empty()) => n.extend(a.into_iter().chain(b)),
            _ => return whole(),
        }
        reached.insert(f.clone());
    }
    loop {
        let before = reached.len();
        for (f, text) in &c.src {
            if reached.contains(f) || !words(text).iter().any(|w| n.contains(*w)) {
                continue;
            }
            let Some(d) = defined(text, false) else { return whole() };
            n.extend(d);
            reached.insert(f.clone());
        }
        if reached.len() == before {
            break;
        }
    }
    let mut t: BTreeSet<String> =
        c.tests.iter().filter(|(_, text)| words(text).iter().any(|w| n.contains(*w))).map(|(k, _)| k.clone()).collect();
    if !reached.is_empty() {
        t.extend(c.lib.then(|| "lib".to_string()));
        t.extend(c.bins.then(|| "bins".to_string()));
        t.extend((c.lib && c.doctests).then(|| "doc".to_string())); // 문서 시험은 따로 한 번(`--doc`)
    }
    (Pick::Targets(t), n)
}

/// 시험 대상(`tests/x.rs` · `tests/d/main.rs`) → 그 대상과 `mod x;`로 부르는 `tests/` 안 파일들의 글.
fn test_texts(tdir: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Ok(rd) = std::fs::read_dir(tdir) else { return out };
    let rx = Regex::new(r"(?m)^\s*(?:pub\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;").ok();
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        let files = if p.is_file() && name.ends_with(".rs") {
            vec![p.clone()]
        } else if p.join("main.rs").is_file() {
            rs_files(&p)
        } else {
            continue;
        };
        let mut text: String = files.iter().filter_map(|f| util::read(f).ok()).collect::<Vec<_>>().join("\n");
        let mods: Vec<String> = rx
            .iter()
            .flat_map(|r| r.captures_iter(&text))
            .filter_map(|c| c.get(1))
            .map(|m| m.as_str().to_string())
            .collect();
        for md in mods {
            for f in [tdir.join(format!("{md}.rs")), tdir.join(&md).join("mod.rs")] {
                if let Ok(t) = util::read(&f) {
                    text.push('\n');
                    text.push_str(&t);
                }
            }
        }
        out.insert(name.trim_end_matches(".rs").to_string(), text);
    }
    out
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
    use super::*;

    #[test]
    fn reads_top_level_items_impls_and_reexports() {
        let text = "pub fn open() {}\nfn helper() {}\npub(crate) struct Store;\nimpl Store {\n    fn inner() {}\n}\n\
                    impl std::fmt::Display for Order {}\nimpl<T: Clone> Ledger for Book<T> {}\npub use a::{Quote, Tick as T2};\n";
        let d = defined(text, true).unwrap_or_default();
        for want in ["open", "helper", "Store", "Order", "Ledger", "Book", "Quote", "Tick", "T2"] {
            assert!(d.contains(want), "{want} 없음: {d:?}");
        }
        assert!(!d.contains("inner") && !d.contains("Display"), "{d:?}");
        assert_eq!(defined("macro_rules! m { () => {} }", true), None);
        let lib = "pub use memo::{Memo, Note};
pub fn open() {}
";
        assert_eq!(defined(lib, false), Some(BTreeSet::from(["open".to_string()])));
    }

    #[test]
    fn doc_fences_count_only_rust_blocks() {
        assert!(is_doc_fence("/// ```"));
        assert!(is_doc_fence("//! ```rust"));
        assert!(is_doc_fence("/// ```no_run"));
        assert!(!is_doc_fence("/// ```text"));
        assert!(!is_doc_fence("// ```"));
    }
}
