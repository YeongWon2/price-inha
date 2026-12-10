//! 화면 범위(결정 16, 2026-12-08 결정 27 "이어진 것만"): 바뀐 화면 파일과 import로 이어진 것만 고른다.
//!
//! - import 그래프: `web/src` · `tests/web` · `tests/e2e`의 `.ts` · `.mjs` · `.js` · `.css`(글자 그대로인 상대 import).
//! - `ESLint` · tsc: 바뀐 파일과 그것을 (거슬러) import하는 파일만(`LINTF_<m>` — tsc는 전부 돌리되 이 파일의 오류만 막는다).
//! - vitest: import로 이어진 시험(`vitest related`) + 바뀐 시험 + 바뀐 파일 경로를 글로 담은(읽는) 시험.
//! - e2e: 바뀐 코드가 닿는 화면을 여는 spec만 — spec(과 spec이 부르는 도움 함수)의 주소 글로 연 화면을 안다.
//!   서버 Rust 코드는 바뀐 줄의 주소 글(`/office/` · `/api/…`)을 쓰는 화면만.
//! - 도구 설정(`eslint.config.js` · `tsconfig.json` · `vite.config.ts` · `playwright.config.mjs` 등, 의존 말고 바뀐
//!   `package.json`): 설정 보호 검사만. 의존 판이 바뀐 `package.json` · `package-lock.json`: 그 라이브러리를 import하는 파일과
//!   이어진 것만.
//! - 근거를 만들 수 없으면(글자 그대로가 아닌 import · 주소 글이 없는 spec) 넓히지 않고 멈춘다(`Err`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::graph::{Graph, closure};
use crate::core::git;

mod e2e;
mod glob;

/// 페이지 폴더(`web/src/<폴더>`)와 주소. 페이지 밖 파일(ui/ · paths.ts 등)은 import 그래프로 그것을 쓰는 페이지에 잇는다.
const PAGES: [(&str, &str); 8] = [
    ("setup", "/"),
    ("keys", "/keys"),
    ("office", "/office/"),
    ("phone", "/phone/"),
    ("account", "/account/"),
    ("templates", "/templates/"),
    ("rules", "/rules/"),
    ("history", "/history/"),
];
const HTML_PAGE: [(&str, &str); 2] = [("index.html", "setup"), ("keys.html", "keys")];

/// 크레이트 안 경로(`crates/<m>/` 뒤)가 화면 소스인가(빌드 결과 dist는 실행 파일에 들어가므로 코드로 본다).
pub(super) fn is_web_source(rest: &str) -> bool {
    rest.starts_with("web/") && !rest.starts_with("web/dist/")
}

static IMPORT_RX: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"(?:import|export)\s[^'"]*?from\s*['"]([^'"]+)['"]|import\s*\(?\s*['"]([^'"]+)['"]"#).ok()
});
/// 글자 그대로가 아닌 import(`import(x)` · 글자가 아닌 `import.meta.glob(x)`) — 있으면 그래프를 믿을 수 없다(멈춤).
static DYN_IMPORT_RX: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"import\s*\(\s*[^'"\s)]|import\.meta\.glob\s*(?:<[^>]*>)?\(\s*[^'"\s\[]"#).ok());

fn is_match(rx: &LazyLock<Option<Regex>>, s: &str) -> bool {
    rx.as_ref().is_some_and(|r| r.is_match(s))
}

fn page_of(name: &str) -> bool {
    PAGES.iter().any(|(p, _)| *p == name)
}

fn read(p: &Path) -> String {
    std::fs::read(p).map_or_default(|b| String::from_utf8_lossy(&b).into_owned())
}

/// 화면 모듈 하나의 계획.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebPlan {
    pub vitest: &'static str,
    pub vfiles: Vec<String>,
    pub build: bool,
    pub e2e: &'static str,
    pub specs: Vec<String>,
    /// `ESLint` · tsc가 볼 파일(크레이트 기준 `web/src/…` · `tests/…`). 비면 돌지 않는다.
    pub lint: Vec<String>,
}

impl WebPlan {
    #[must_use]
    pub fn all() -> Self {
        Self { vitest: "all", vfiles: Vec::new(), build: true, e2e: "all", specs: Vec::new(), lint: vec!["*".into()] }
    }
}

/// 폴더 아래 파일 전부(재귀).
fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.file_name().is_some_and(|n| n == "node_modules" || n == "dist") {
                continue;
            }
            if p.is_dir() { stack.push(p) } else { out.push(p) }
        }
    }
    out.sort();
    out
}

fn name(p: &Path) -> String {
    p.file_name().map_or_default(|n| n.to_string_lossy().into_owned())
}

fn rel(base: &Path, p: &Path) -> Option<String> {
    Some(p.strip_prefix(base).ok()?.to_string_lossy().replace('\\', "/"))
}

const CODE_EXT: [&str; 4] = ["ts", "mjs", "js", "css"];

/// 크레이트 `cdir`의 화면 · 화면 시험 파일 → 그 파일이 import하는 파일들(크레이트 기준, 상대 import만)과
/// 글자 그대로인 바깥 패키지 import 이름들.
struct Imports {
    graph: Graph,
    bare: BTreeMap<String, BTreeSet<String>>,
    dynamic: Vec<String>,
}

fn imports(cdir: &Path) -> Imports {
    let mut im = Imports { graph: Graph::new(), bare: BTreeMap::new(), dynamic: Vec::new() };
    let Ok(cr) = std::fs::canonicalize(cdir) else { return im };
    for dir in ["web/src", "tests/web", "tests/e2e"] {
        for f in walk(&cdir.join(dir)) {
            let ext = f.extension().map_or_default(|e| e.to_string_lossy().into_owned());
            if !CODE_EXT.contains(&ext.as_str()) {
                continue;
            }
            let Ok(fr) = std::fs::canonicalize(&f) else { continue };
            let Some(me) = rel(&cr, &fr) else { continue };
            let text = if ext == "css" { String::new() } else { read(&f) };
            // 주석 줄은 빼고 본다(설명 글의 `import(ts · css)` 등).
            let code: String = text
                .lines()
                .filter(|l| !["//", "/*", "*"].iter().any(|c| l.trim_start().starts_with(c)))
                .collect::<Vec<_>>()
                .join("\n");
            if is_match(&DYN_IMPORT_RX, &code) {
                im.dynamic.push(me.clone());
            }
            let mut deps = BTreeSet::new();
            for c in IMPORT_RX.as_ref().map_or_default(|r| r.captures_iter(&text).collect::<Vec<_>>()) {
                let spec = c.get(1).or_else(|| c.get(2)).map_or("", |m| m.as_str());
                let spec = spec.split('?').next().unwrap_or_default();
                if !spec.starts_with('.') {
                    let pkg: Vec<&str> = spec.splitn(3, '/').collect();
                    let root = if spec.starts_with('@') && pkg.len() > 1 {
                        format!("{}/{}", pkg[0], pkg[1])
                    } else {
                        pkg[0].to_string()
                    };
                    let root = root.trim_start_matches("node:").to_string();
                    im.bare.entry(me.clone()).or_default().insert(root);
                    continue;
                }
                let t = fr.parent().unwrap_or(&fr).join(spec);
                let cands = [
                    t.clone(),
                    t.with_extension("ts"),
                    t.with_extension("mjs"),
                    t.with_extension("js"),
                    t.join("index.ts"),
                ];
                for cand in cands {
                    if cand.is_file()
                        && let Ok(c2) = std::fs::canonicalize(&cand)
                        && let Some(r) = rel(&cr, &c2)
                    {
                        deps.insert(r);
                        break;
                    }
                }
            }
            for g in glob::specs(&code) {
                deps.extend(glob::files(&cr, fr.parent().unwrap_or(&fr), &g));
            }
            im.graph.insert(me, deps);
        }
    }
    im
}

fn reverse(g: &Graph) -> Graph {
    let mut rev = Graph::new();
    for (f, deps) in g {
        for d in deps {
            rev.entry(d.clone()).or_default().insert(f.clone());
        }
    }
    rev
}

/// 큰따옴표 · 작은따옴표 · 역따옴표 글자들(TS · Rust 줄).
fn quoted(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Option<(char, String)> = None;
    let mut esc = false;
    for ch in line.chars() {
        match &mut cur {
            Some((_, s)) if esc => {
                s.push(ch);
                esc = false;
            }
            Some(_) if ch == '\\' => esc = true,
            Some((q, s)) => {
                if ch == *q {
                    out.push(std::mem::take(s));
                    cur = None;
                } else {
                    s.push(ch);
                }
            }
            None if ch == '"' || ch == '\'' || ch == '`' => cur = Some((ch, String::new())),
            None => {}
        }
    }
    out
}

/// 글이 페이지 주소를 가리키나(`/office/` · `/office/?x` · `/keys` · 루트는 `/` · `/?…`만).
fn opens(lit: &str, url: &str) -> bool {
    if url == "/" {
        return lit == "/" || lit.starts_with("/?") || lit.starts_with("/#");
    }
    lit == url || lit.starts_with(url) || url.trim_end_matches('/') == lit
}

/// 바뀐 의존 이름들: 두 `package.json`(의존 표들) 또는 두 `package-lock.json`(`packages` 판) 사이.
fn changed_packages(name: &str, old: &str, new: &str) -> Option<BTreeSet<String>> {
    let (a, b): (serde_json::Value, serde_json::Value) =
        (serde_json::from_str(old).ok()?, serde_json::from_str(new).ok()?);
    let mut out = BTreeSet::new();
    if name == "package.json" {
        for k in ["dependencies", "devDependencies", "peerDependencies", "optionalDependencies"] {
            let (x, y) = (a.get(k).and_then(|v| v.as_object()), b.get(k).and_then(|v| v.as_object()));
            let keys: BTreeSet<&String> =
                x.into_iter().flatten().chain(y.into_iter().flatten()).map(|(k, _)| k).collect();
            for p in keys {
                if x.and_then(|o| o.get(p)) != y.and_then(|o| o.get(p)) {
                    out.insert(p.clone());
                }
            }
        }
        return Some(out);
    }
    let (x, y) = (a.get("packages")?.as_object()?, b.get("packages")?.as_object()?);
    let keys: BTreeSet<&String> = x.keys().chain(y.keys()).collect();
    for k in keys {
        if x.get(k).and_then(|v| v.get("version")) != y.get(k).and_then(|v| v.get("version")) {
            // node_modules/a/node_modules/b → 바깥에서 import하는 이름은 맨 앞 a(그 판이 바뀐 묶음).
            if let Some(n) = k.strip_prefix("node_modules/") {
                let parts: Vec<&str> = n.split('/').collect();
                let top = if n.starts_with('@') && parts.len() > 1 {
                    format!("{}/{}", parts[0], parts[1])
                } else {
                    parts[0].to_string()
                };
                out.insert(top);
            }
        }
    }
    Some(out)
}

/// 의존 판이 바뀐 `package.json` · `package-lock.json` → 그 라이브러리를 import하는 파일. 나머지 설정은 알림만.
fn dep_users(
    root: &Path,
    start: &str,
    m: &str,
    wf: &[&str],
    im: &Imports,
    notes: &mut Vec<String>,
) -> Result<BTreeSet<String>, String> {
    let web = root.join(crate::core::wdir(root, m));
    let mut out = BTreeSet::new();
    for f in wf.iter().filter(|f| !f.contains('/') && !f.ends_with(".html")) {
        let path = format!("{}/{f}", crate::core::wdir(root, m));
        let pkgs = if *f == "package.json" || *f == "package-lock.json" {
            let old = git::run(root, &["show", &format!("{start}:{path}")]);
            let now = read(&web.join(f));
            if old.ok() {
                Some(
                    changed_packages(f, &old.stdout, &now)
                        .ok_or_else(|| format!("{path} 을 읽지 못해 판이 바뀐 라이브러리를 알 수 없다"))?,
                )
            } else {
                Some(BTreeSet::new())
            }
        } else {
            None
        };
        match pkgs {
            Some(ps) if !ps.is_empty() => {
                let users: Vec<String> =
                    im.bare.iter().filter(|(_, b)| b.iter().any(|x| ps.contains(x))).map(|(f, _)| f.clone()).collect();
                let names: Vec<&str> = ps.iter().take(5).map(String::as_str).collect();
                notes.push(format!(
                    "  화면 의존 판이 바뀜: {path} ({}{}) — 그 라이브러리를 import하는 파일 {}개와 이어진 것만",
                    names.join(" "),
                    if ps.len() > 5 { " 외" } else { "" },
                    users.len()
                ));
                out.extend(users);
            }
            _ => notes.push(format!("- 도구 설정이 바뀜: {path} — 설정 보호 검사만(화면 검사는 고르지 않음)")),
        }
    }
    Ok(out)
}

/// 바뀐 화면 파일 경로를 글로 담은(읽는) 화면 시험(`../tests/web/…`).
fn reading_tests(cdir: &Path, mine: &[String]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    // 바뀐 화면 파일 경로를 글로 담은(읽는) 화면 시험.
    let any_web: Vec<&str> = mine.iter().filter(|f| f.starts_with("web/")).map(String::as_str).collect();
    if !any_web.is_empty() {
        for t in walk(&cdir.join("tests/web")).into_iter().filter(|t| name(t).ends_with(".test.ts")) {
            let lits: Vec<String> = read(&t).lines().flat_map(quoted).collect();
            let hit = lits.iter().any(|l| {
                let n: String =
                    l.split('/').filter(|x| !x.is_empty() && *x != "." && *x != "..").collect::<Vec<_>>().join("/");
                n.contains('/')
                    && any_web
                        .iter()
                        .any(|f| f.ends_with(&n) || f.starts_with(&format!("{n}/")) || f.contains(&format!("/{n}/")))
            });
            if hit && let Some(r) = rel(cdir, &t) {
                out.insert(format!("../{r}"));
            }
        }
    }
    out
}

/// 화면 모듈 `m`의 계획. `start`는 기준 커밋(옛 글을 읽는다). 근거를 못 만들면 `Err`.
pub fn plan(root: &Path, start: &str, m: &str, files: &[String], notes: &mut Vec<String>) -> Result<WebPlan, String> {
    let cdir = root.join(crate::core::mdir(root, m));
    let pre = format!("{}/", crate::core::mdir(root, m));
    let mine: Vec<String> = files.iter().filter_map(|f| f.strip_prefix(&pre)).map(str::to_string).collect();
    let wf: Vec<&str> =
        mine.iter().filter_map(|f| f.strip_prefix("web/")).filter(|f| !f.starts_with("dist/")).collect();
    let mut p =
        WebPlan { vitest: "none", vfiles: Vec::new(), build: false, e2e: "none", specs: Vec::new(), lint: Vec::new() };
    let im = imports(&cdir);
    // 1. 바뀐 화면 · 화면 시험 코드(크레이트 기준).
    let mut changed: BTreeSet<String> = mine
        .iter()
        .filter(|f| {
            (f.starts_with("web/src/") || f.starts_with("tests/web/") || f.starts_with("tests/e2e/"))
                && f.rsplit('.').next().is_some_and(|e| CODE_EXT.contains(&e))
        })
        .cloned()
        .collect();
    // 2. 설정: 의존이 바뀐 package.json · lock → 그 라이브러리를 import하는 파일. 나머지 설정은 설정 보호만.
    let users = dep_users(root, start, m, &wf, &im, notes)?;
    p.build |= users.iter().any(|u| u.starts_with("web/src/"));
    changed.extend(users);
    if let Some(d) = im.dynamic.first()
        && !changed.is_empty()
    {
        return Err(format!(
            "{}/{d} 에 글자 그대로가 아닌 import가 있어 import로 이어진 파일을 알 수 없다 — 고치기: import 경로를 글자 그대로 쓴다",
            crate::core::mdir(root, m)
        ));
    }
    let rev = reverse(&im.graph);
    let reach: BTreeSet<String> = closure(&changed.iter().cloned().collect::<Vec<_>>(), &rev);
    let live = |f: &String| cdir.join(f).is_file();
    // ESLint · tsc: 바뀐 파일과 그것을 import하는 파일(지운 파일은 빼고, CSS 빼고).
    p.lint = reach.iter().filter(|f| live(f) && !f.ends_with(".css")).cloned().collect();
    // 3. vitest.
    let src_live: Vec<String> = reach
        .iter()
        .filter(|f| f.starts_with("web/src/") && live(f) && !f.ends_with(".css"))
        .map(|f| f[4..].to_string())
        .collect();
    let mut tests: BTreeSet<String> = reach
        .iter()
        .filter(|f| f.starts_with("tests/web/") && f.ends_with(".test.ts") && live(f))
        .map(|f| format!("../{f}"))
        .collect();
    tests.extend(reading_tests(&cdir, &mine));
    p.vitest = match (src_live.is_empty(), tests.is_empty()) {
        (true, true) => "none",
        (true, false) => "tests",
        _ => "related",
    };
    p.vfiles = src_live.iter().cloned().chain(tests.iter().cloned()).collect();
    if p.vitest != "none" {
        notes.push(format!(
            "  화면 시험 범위: {m} — import로 이어진 화면 파일 {}개(vitest related) + 시험 {}개(이어진 · 바뀐 · 읽는 시험)",
            src_live.len(),
            tests.len()
        ));
    }
    // 4. 빌드: 화면 소스(src · html · public)가 바뀌었을 때.
    p.build |= wf.iter().any(|f| f.starts_with("src/") || f.starts_with("public/") || f.ends_with(".html"));
    // 5. e2e.
    e2e::plan(&e2e::Scope { root, start, m, cdir: &cdir, mine: &mine, im: &im, reach: &reach }, &mut p, notes)?;
    if !p.lint.is_empty() {
        notes.push(format!("  화면 린트 · 형 검사 범위: {m} — 바뀐 파일과 그것을 import하는 파일 {}개", p.lint.len()));
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::{changed_packages, opens, quoted};

    #[test]
    fn quoted_strings_any_quote() {
        assert_eq!(quoted(r#"goto("/office/"); f('/keys'); `x`"#), vec!["/office/", "/keys", "x"]);
    }

    #[test]
    fn opens_pages() {
        assert!(opens("/office/", "/office/"));
        assert!(opens("/office/?demo=1", "/office/"));
        assert!(opens("/office", "/office/"));
        assert!(opens("/", "/"));
        assert!(!opens("/keys", "/"));
        assert!(!opens("/api/office", "/office/"));
    }

    #[test]
    fn package_changes() {
        let a = r#"{"dependencies":{"x":"1"},"devDependencies":{"y":"1"},"scripts":{"a":"b"}}"#;
        let b = r#"{"dependencies":{"x":"2"},"devDependencies":{"y":"1"},"scripts":{"a":"c"}}"#;
        assert_eq!(changed_packages("package.json", a, b).unwrap_or_default().into_iter().collect::<Vec<_>>(), ["x"]);
        let c = r#"{"dependencies":{"x":"1"},"scripts":{"a":"c"}}"#;
        let d = r#"{"dependencies":{"x":"1"},"scripts":{"a":"d"}}"#;
        assert!(changed_packages("package.json", c, d).unwrap_or_default().is_empty(), "스크립트만 = 설정");
        let l1 = r#"{"packages":{"":{},"node_modules/@a/b":{"version":"1"},"node_modules/q/node_modules/z":{"version":"1"}}}"#;
        let l2 = r#"{"packages":{"":{},"node_modules/@a/b":{"version":"1"},"node_modules/q/node_modules/z":{"version":"2"}}}"#;
        assert_eq!(
            changed_packages("package-lock.json", l1, l2).unwrap_or_default().into_iter().collect::<Vec<_>>(),
            ["q"]
        );
    }
}
