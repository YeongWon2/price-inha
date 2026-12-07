//! 화면 범위: 바뀐 화면 파일로 vitest(import 그래프 · 파일을 읽는 시험) · 빌드 · e2e(대응 spec)를 고른다.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::graph::{Graph, closure};

/// 페이지 폴더(`web/src/<폴더>`)와 주소. 페이지 밖 파일(ui/ · paths.ts 등)은 import 그래프로 그것을 쓰는
/// 페이지에 잇는다(결정 16). 설정 · 시험 도움 파일이 바뀌면 전체.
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

/// 화면 소스(`web/`, 빌드 결과 `web/dist/` 말고)만 바뀜: 실행 파일에는 커밋된 dist만 들어가므로(build.rs)
/// Rust 시험은 web 경로를 읽는 대상만 돈다(결정 16). 화면 시험 · e2e는 아래 [`plan`]이 고른다.
pub(super) const WEB_ONLY: &str = "화면 소스만 바뀜(web 경로를 읽는 시험 대상만)";

/// 크레이트 안 경로(`crates/<m>/` 뒤)가 화면 소스인가(빌드 결과 dist는 실행 파일에 들어가므로 코드로 본다).
pub(super) fn is_web_source(rest: &str) -> bool {
    rest.starts_with("web/") && !rest.starts_with("web/dist/")
}

static HTTP_RX: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^crates/server/src/(.*(^|/)(page|reach|app|demo|main|lib)(\.rs$|/)|.*http.*\.rs$|.*demo.*\.rs$)").ok()
});
static FS_RX: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"readFileSync|readdirSync|existsSync|statSync|node:fs|from ["']fs["']|import\.meta\.glob|\?raw"#).ok()
});
static IMPORT_RX: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"(?:import|export)\s[^'"]*?from\s*['"]([^'"]+)['"]|import\s*\(?\s*['"]([^'"]+)['"]"#).ok()
});
/// 글자 그대로가 아닌 import(`import(x)` · `import.meta.glob`) — 있으면 그래프를 믿지 않는다.
static DYN_IMPORT_RX: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"import\s*\(\s*[^'"\s)]|import\.meta\.glob"#).ok());
static GOTO_LIT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r#"goto\(\s*['"]([^'"]*)['"]"#).ok());
static GOTO_DYN: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r#"goto\(\s*[^'"\s)]"#).ok());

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
    p.file_name().map_or_default(|n| n.to_string_lossy().into_owned())
}

fn rel(base: &Path, p: &Path) -> Option<String> {
    Some(p.strip_prefix(base).ok()?.to_string_lossy().replace('\\', "/"))
}

/// web/src의 .ts · .css 파일 → 그 파일이 import하는 web/src 안 파일들(상대 경로만).
fn ts_imports(web: &Path) -> Graph {
    let mut graph = Graph::new();
    let Ok(webr) = std::fs::canonicalize(web) else { return graph };
    for f in walk(&web.join("src")) {
        let ext = f.extension().map_or_default(|e| e.to_string_lossy().into_owned());
        if ext != "ts" && ext != "css" {
            continue;
        }
        let Ok(fr) = std::fs::canonicalize(&f) else { continue };
        let text = if ext == "ts" { read(&f) } else { String::new() };
        let mut deps = BTreeSet::new();
        for c in IMPORT_RX.as_ref().map_or_default(|r| r.captures_iter(&text).collect::<Vec<_>>()) {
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

/// 바뀐 web/src 파일들을 (import를 거슬러) 가져다 쓰는 페이지 폴더들. 페이지 밖 파일(ui/ 등)은 거쳐 가는
/// 곳이고, 아무 페이지에도 닿지 않으면(지운 파일 · 아무도 안 쓰는 파일) 비어 있다. 모르면 `None`(= 전체):
/// 글자 그대로가 아닌 import가 있거나, 아무도 import하지 않는 CSS(HTML이 직접 걸 수 있다)가 바뀜.
fn pages_of(web: &Path, changed_src: &[String]) -> Option<BTreeSet<String>> {
    let graph = ts_imports(web);
    if graph.keys().any(|f| f.ends_with(".ts") && is_match(&DYN_IMPORT_RX, &read(&web.join(f)))) {
        return None;
    }
    let mut rev = Graph::new();
    for (f, deps) in &graph {
        for d in deps {
            rev.entry(d.clone()).or_default().insert(f.clone());
        }
    }
    if changed_src.iter().any(|f| f.ends_with(".css") && web.join(f).is_file() && !rev.contains_key(f)) {
        return None;
    }
    let mut pages = BTreeSet::new();
    for f in closure(changed_src, &rev) {
        let parts: Vec<&str> = f.split('/').collect();
        if parts.len() >= 3 && page_of(parts[1]) {
            pages.insert(parts[1].to_string());
        }
    }
    Some(pages)
}

/// 페이지들에 대응하는 e2e spec. 주소를 글로 갖지 않거나 변수로 여는 spec은 늘 넣는다.
fn specs_for(e2e: &Path, pages: &BTreeSet<String>) -> Vec<String> {
    let mut out = Vec::new();
    for spec in glob(e2e, ".spec.ts") {
        let text = read(&spec);
        let lits: BTreeSet<String> =
            GOTO_LIT.as_ref().map_or_default(|r| r.captures_iter(&text).map(|c| c[1].to_string()).collect());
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
        .map(|h| h.file_stem().map_or_default(|s| s.to_string_lossy().into_owned()))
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
    let src_like =
        wf.iter().any(|f| ["src/", "dist/", "public/"].iter().any(|x| f.starts_with(x)) || f.ends_with(".html"));
    let config = wf.iter().any(|f| !f.contains('/') && !f.ends_with(".html"));
    // 지운 파일은 vitest related에 넘기지 않는다(쓰던 곳이 남았으면 형 검사가 잡는다).
    let live: BTreeSet<String> = src.iter().filter(|f| web.join(f).is_file()).cloned().collect();
    if config || helpers {
        p.vitest = "all";
        notes.push(format!("  화면 시험 범위: {m} — 전체 (설정 · 시험 도움 파일이 바뀜)"));
    } else if src_like || !tf.is_empty() {
        let mut tests: BTreeSet<String> =
            tf.iter().filter(|f| f.ends_with(".test.ts")).map(|f| format!("../tests/web/{f}")).collect();
        if src_like {
            tests.extend(fs_tests(&root.join(&pre_t)));
        }
        p.vitest = match (live.is_empty(), tests.is_empty()) {
            (true, true) => "none",
            (true, false) => "tests",
            _ => "related",
        };
        p.vfiles = live.iter().cloned().chain(tests.iter().cloned()).collect();
        let lead = if live.is_empty() {
            String::new()
        } else {
            format!("import 그래프로 이어진 시험(vitest related {}개 파일) + ", live.len())
        };
        if p.vitest != "none" {
            notes.push(format!("  화면 시험 범위: {m} — {lead}시험 {}개(바뀐 시험 · 파일을 읽는 시험)", tests.len()));
        }
    }
    e2e_plan(root, m, &web, (&wf, &ef, &src), http, &mut p);
    if p.e2e == "all" {
        notes.push(format!(
            "  e2e 범위: {m} — 전체 (공통 화면 · 설정 · HTTP 경로 · 시험 도움 파일이 바뀜, 또는 대응을 모름)"
        ));
    } else if p.e2e == "specs" && !p.specs.is_empty() {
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
        if let (Some(pg), Some(ps)) = (pg, pages.as_mut()) {
            ps.insert(pg.to_string());
        } else {
            pages = None;
            break;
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
