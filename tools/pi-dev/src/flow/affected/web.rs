//! 화면 범위: 바뀐 화면 파일로 vitest(import 그래프 · 파일을 읽는 시험) · 빌드 · e2e(대응 spec)를 고른다.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::graph::{Graph, closure};

/// 페이지 폴더(`web/src/<폴더>`)와 주소. 여기 없는 곳(ui/ · paths.ts · 설정)이 바뀌면 e2e 전체.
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
const WEB_COMMON: [&str; 2] = ["src/ui/", "src/paths.ts"];

static HTTP_RX: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^crates/server/src/(.*(^|/)(page|reach|app|demo|main|lib)(\.rs$|/)|.*http.*\.rs$|.*demo.*\.rs$)").ok()
});
static FS_RX: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"readFileSync|readdirSync|existsSync|statSync|node:fs|from ["']fs["']|import\.meta\.glob|\?raw"#).ok()
});
static IMPORT_RX: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"(?:import|export)\s[^'"]*?from\s*['"]([^'"]+)['"]|import\s*\(?\s*['"]([^'"]+)['"]"#).ok()
});
static GOTO_LIT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r#"goto\(\s*['"]([^'"]*)['"]"#).ok());
static GOTO_DYN: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r#"goto\(\s*[^'"\s)]"#).ok());

fn is_match(rx: &LazyLock<Option<Regex>>, s: &str) -> bool {
    rx.as_ref().is_some_and(|r| r.is_match(s))
}

fn page_of(name: &str) -> bool {
    PAGES.iter().any(|(p, _)| *p == name)
}

fn read(p: &Path) -> String {
    std::fs::read(p).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}

/// 화면 모듈 하나의 계획.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebPlan {
    pub vitest: &'static str,
    pub vfiles: Vec<String>,
    pub build: bool,
    pub e2e: &'static str,
    pub specs: Vec<String>,
}

impl WebPlan {
    #[must_use]
    pub fn all() -> Self {
        Self { vitest: "all", vfiles: Vec::new(), build: true, e2e: "all", specs: Vec::new() }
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
            if p.is_dir() { stack.push(p) } else { out.push(p) }
        }
    }
    out
}

/// 폴더 바로 아래에서 이름이 `suffix`로 끝나는 파일(이름 순).
fn glob(dir: &Path, suffix: &str) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut v: Vec<PathBuf> =
        rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && name(p).ends_with(suffix)).collect();
    v.sort();
    v
}

fn name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn rel(base: &Path, p: &Path) -> Option<String> {
    Some(p.strip_prefix(base).ok()?.to_string_lossy().replace('\\', "/"))
}

/// web/src의 .ts · .css 파일 → 그 파일이 import하는 web/src 안 파일들(상대 경로만).
fn ts_imports(web: &Path) -> Graph {
    let mut graph = Graph::new();
    let Ok(webr) = std::fs::canonicalize(web) else { return graph };
    for f in walk(&web.join("src")) {
        let ext = f.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
        if ext != "ts" && ext != "css" {
            continue;
        }
        let Ok(fr) = std::fs::canonicalize(&f) else { continue };
        let text = if ext == "ts" { read(&f) } else { String::new() };
        let mut deps = BTreeSet::new();
        for c in IMPORT_RX.as_ref().map(|r| r.captures_iter(&text).collect::<Vec<_>>()).unwrap_or_default() {
            let spec = c.get(1).or_else(|| c.get(2)).map_or("", |m| m.as_str());
            let spec = spec.split('?').next().unwrap_or_default();
            if !spec.starts_with('.') {
                continue;
            }
            let t = fr.parent().unwrap_or(&fr).join(spec);
            let cands = [Some(t.clone()), Some(t.with_extension("ts")), Some(t.join("index.ts"))];
            for cand in cands.into_iter().flatten() {
                if cand.is_file()
                    && let Ok(cr) = std::fs::canonicalize(&cand)
                    && let Some(r) = rel(&webr, &cr)
                {
                    deps.insert(r);
                    break;
                }
            }
        }
        if let Some(r) = rel(&webr, &fr) {
            graph.insert(r, deps);
        }
    }
    graph
}

/// 바뀐 web/src 파일들을 가져다 쓰는 페이지 폴더들. 모르는 곳(공통)에 닿으면 None(= 전체).
fn pages_of(web: &Path, changed_src: &[String]) -> Option<BTreeSet<String>> {
    let mut rev = Graph::new();
    for (f, deps) in ts_imports(web) {
        for d in deps {
            rev.entry(d).or_default().insert(f.clone());
        }
    }
    let mut pages = BTreeSet::new();
    for f in closure(changed_src, &rev) {
        let parts: Vec<&str> = f.split('/').collect();
        if parts.len() < 3 || !page_of(parts[1]) {
            return None;
        }
        pages.insert(parts[1].to_string());
    }
    Some(pages)
}

/// 페이지들에 대응하는 e2e spec. 주소를 글로 갖지 않거나 변수로 여는 spec은 늘 넣는다.
fn specs_for(e2e: &Path, pages: &BTreeSet<String>) -> Vec<String> {
    let mut out = Vec::new();
    for spec in glob(e2e, ".spec.ts") {
        let text = read(&spec);
        let lits: BTreeSet<String> = GOTO_LIT
            .as_ref()
            .map(|r| r.captures_iter(&text).map(|c| c[1].to_string()).collect())
            .unwrap_or_default();
        let dynamic = is_match(&GOTO_DYN, &text);
        let hit = PAGES.iter().any(|(p, url)| {
            pages.contains(*p) && ((*url != "/" && text.contains(url)) || (*url == "/" && lits.contains("/")))
        });
        if dynamic || lits.is_empty() || hit {
            out.push(name(&spec));
        }
    }
    out
}

/// 파일을 읽는 화면 시험(직접 fs를 쓰거나, fs를 쓰는 도움 파일 이름을 담은 시험).
fn fs_tests(tdir: &Path) -> Vec<String> {
    let helpers: Vec<String> = glob(tdir, ".ts")
        .into_iter()
        .filter(|h| !name(h).ends_with(".test.ts") && is_match(&FS_RX, &read(h)))
        .map(|h| h.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default())
        .collect();
    glob(tdir, ".test.ts")
        .into_iter()
        .filter(|p| {
            let t = read(p);
            is_match(&FS_RX, &t) || helpers.iter().any(|h| t.contains(h.as_str()))
        })
        .map(|p| format!("../tests/web/{}", name(&p)))
        .collect()
}

fn strip_all(files: &[String], pre: &str) -> Vec<String> {
    files.iter().filter_map(|f| f.strip_prefix(pre)).map(str::to_string).collect()
}

/// 화면 모듈 `m`의 계획: vitest(none · related · tests · all) · 빌드 · e2e(none · specs · all).
pub fn plan(root: &Path, m: &str, files: &[String], notes: &mut Vec<String>) -> WebPlan {
    let web = root.join(format!("crates/{m}/web"));
    let pre_t = format!("crates/{m}/tests/web/");
    let wf = strip_all(files, &format!("crates/{m}/web/"));
    let tf = strip_all(files, &pre_t);
    let ef = strip_all(files, &format!("crates/{m}/tests/e2e/"));
    let http = m == "server" && files.iter().any(|f| is_match(&HTTP_RX, f));
    let mut p = WebPlan { vitest: "none", vfiles: Vec::new(), build: !wf.is_empty(), e2e: "none", specs: Vec::new() };
    let helpers = tf.iter().any(|f| !f.ends_with(".test.ts"));
    let src: Vec<String> = wf.iter().filter(|f| f.starts_with("src/")).cloned().collect();
    let src_like = wf
        .iter()
        .any(|f| ["src/", "dist/", "public/"].iter().any(|x| f.starts_with(x)) || f.ends_with(".html"));
    let config = wf.iter().any(|f| !f.contains('/') && !f.ends_with(".html"));
    let common = src.iter().any(|f| WEB_COMMON.iter().any(|c| f.starts_with(c)) || f.ends_with(".css"));
    if config || helpers || common {
        p.vitest = "all";
        notes.push(format!("  화면 시험 범위: {m} — 전체 (공통 · 설정 · 시험 도움 파일 · CSS 가 바뀜)"));
    } else if src_like || !tf.is_empty() {
        let mut tests: BTreeSet<String> =
            tf.iter().filter(|f| f.ends_with(".test.ts")).map(|f| format!("../tests/web/{f}")).collect();
        if src_like {
            tests.extend(fs_tests(&root.join(&pre_t)));
        }
        p.vitest = if src.is_empty() { "tests" } else { "related" };
        let srcs: BTreeSet<String> = src.iter().cloned().collect();
        p.vfiles = srcs.into_iter().chain(tests.iter().cloned()).collect();
        let lead = if src.is_empty() {
            String::new()
        } else {
            format!("import 그래프로 이어진 시험(vitest related {}개 파일) + ", src.len())
        };
        notes.push(format!("  화면 시험 범위: {m} — {lead}시험 {}개(바뀐 시험 · 파일을 읽는 시험)", tests.len()));
    }
    e2e_plan(root, m, &web, (&wf, &ef, &src), http, &mut p);
    if p.e2e == "all" {
        notes.push(format!(
            "  e2e 범위: {m} — 전체 (공통 화면 · 설정 · HTTP 경로 · 시험 도움 파일이 바뀜, 또는 대응을 모름)"
        ));
    } else if p.e2e == "specs" {
        notes.push(format!("  e2e 범위: {m} — 바뀐 화면에 대응하는 spec {}개: {}", p.specs.len(), p.specs.join(" ")));
    }
    p
}

type Lists<'a> = (&'a [String], &'a [String], &'a [String]);

fn e2e_plan(root: &Path, m: &str, web: &Path, (wf, ef, src): Lists<'_>, http: bool, p: &mut WebPlan) {
    let odd_web = wf.iter().any(|f| !(f.starts_with("src/") || f.ends_with(".html")));
    let odd_e2e = ef.iter().any(|f| !f.ends_with(".spec.ts"));
    if http || odd_web || odd_e2e {
        p.e2e = "all";
        return;
    }
    if wf.is_empty() && ef.is_empty() {
        return;
    }
    let html: BTreeMap<&str, &str> = HTML_PAGE.into_iter().collect();
    let mut pages = Some(BTreeSet::new());
    for f in wf.iter().filter(|f| f.ends_with(".html")) {
        let first = f.split('/').next().unwrap_or_default();
        let pg = html.get(f.as_str()).copied().or_else(|| page_of(first).then_some(first));
        match (pg, pages.as_mut()) {
            (Some(pg), Some(ps)) => {
                ps.insert(pg.to_string());
            }
            _ => {
                pages = None;
                break;
            }
        }
    }
    if let Some(ps) = pages.as_mut()
        && !src.is_empty()
    {
        match pages_of(web, src) {
            Some(got) => ps.extend(got),
            None => pages = None,
        }
    }
    let Some(pages) = pages else {
        p.e2e = "all";
        return;
    };
    let mut specs: BTreeSet<String> = if pages.is_empty() {
        BTreeSet::new()
    } else {
        specs_for(&root.join(format!("crates/{m}/tests/e2e")), &pages).into_iter().collect()
    };
    specs.extend(ef.iter().filter(|f| f.ends_with(".spec.ts")).cloned());
    p.e2e = "specs";
    p.specs = specs.into_iter().collect();
}
