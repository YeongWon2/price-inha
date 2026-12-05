//! 화면 범위: vitest · 빌드 · e2e. 옛 affected.py 의 `ts_imports` · `pages_of` · `specs_for` · `web_plan`.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use regex::Regex;

use super::graph::{Graph, closure};

/// 화면 페이지 폴더(web/src/<폴더>)와 주소.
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
const HTTP_RX: &str = r"^crates/server/src/(.*(^|/)(page|reach|app|demo|main|lib)(\.rs$|/)|.*http.*\.rs$|.*demo.*\.rs$)";
const FS_RX: &str = r#"readFileSync|readdirSync|existsSync|statSync|node:fs|from ["']fs["']|import\.meta\.glob|\?raw"#;

fn is_page(p: &str) -> bool {
    PAGES.iter().any(|(k, _)| *k == p)
}

/// 화면 모듈 하나의 계획.
pub struct WebPlan {
    /// none · related · tests · all
    pub vitest: String,
    /// vitest 에 줄 파일들.
    pub vfiles: Vec<String>,
    /// 화면 빌드를 하는지.
    pub build: bool,
    /// none · specs · all
    pub e2e: String,
    /// 돌릴 e2e spec.
    pub specs: Vec<String>,
}

fn read_lossy(p: &Path) -> String {
    std::fs::read(p)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
}

/// 파이썬 `PurePath.suffix` 와 같은 끝 이름.
fn suffix(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 && i < name.len() - 1 => &name[i..],
        _ => "",
    }
}

fn all_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            all_files(&p, out);
        } else if p.is_file() {
            out.push(p);
        }
    }
}

/// 한 폴더 바로 아래에서 이름이 `end` 로 끝나는 파일들(이름 차례).
fn files_ending(dir: &Path, end: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && name_of(p).ends_with(end))
        .collect();
    out.sort();
    out
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// 글자 그대로 `.` · `..` 를 푼 경로.
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn rel_posix(p: &Path, base: &Path) -> Option<String> {
    let r = p.strip_prefix(base).ok()?;
    let parts: Vec<String> = r
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    Some(parts.join("/"))
}

fn candidates(t: &Path) -> Vec<PathBuf> {
    let name = name_of(t);
    let stem = &name[..name.len() - suffix(&name).len()];
    let mut out = vec![t.to_path_buf(), t.with_file_name(format!("{stem}.ts"))];
    let s = t.to_string_lossy();
    if let Some(head) = s.strip_suffix(".js") {
        out.push(PathBuf::from(format!("{head}.ts")));
    }
    out.push(t.join("index.ts"));
    out
}

/// web/src 의 .ts · .css 파일 → 그 파일이 import 하는 web 안 파일들(상대 경로만).
fn ts_imports(web: &Path) -> Graph {
    let web = normalize(web);
    let mut graph = Graph::new();
    let Ok(rx) = Regex::new(
        r#"(?:import|export)\s[^'"]*?from\s*['"]([^'"]+)['"]|import\s*\(?\s*['"]([^'"]+)['"]"#,
    ) else {
        return graph;
    };
    let mut files = Vec::new();
    all_files(&web.join("src"), &mut files);
    for f in files {
        let sfx = suffix(&name_of(&f)).to_string();
        if sfx != ".ts" && sfx != ".css" {
            continue;
        }
        let text = if sfx == ".ts" {
            read_lossy(&f)
        } else {
            String::new()
        };
        let mut deps = BTreeSet::new();
        for c in rx.captures_iter(&text) {
            let raw = c.get(1).or_else(|| c.get(2)).map_or("", |m| m.as_str());
            let spec = raw.split('?').next().unwrap_or("");
            if !spec.starts_with('.') {
                continue;
            }
            let t = normalize(&f.parent().unwrap_or(&web).join(spec));
            for cand in candidates(&t) {
                if cand.is_file() {
                    if let Some(r) = rel_posix(&cand, &web) {
                        deps.insert(r);
                    }
                    break;
                }
            }
        }
        if let Some(key) = rel_posix(&f, &web) {
            graph.insert(key, deps);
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
        if parts.len() < 3 || !is_page(parts[1]) {
            return None;
        }
        pages.insert(parts[1].to_string());
    }
    Some(pages)
}

/// 페이지들에 대응하는 e2e spec. 주소를 글로 갖지 않거나 변수로 여는 spec 은 늘 넣는다.
fn specs_for(e2e_dir: &Path, pages: &BTreeSet<String>) -> Vec<String> {
    let (Ok(lit_rx), Ok(dyn_rx)) = (
        Regex::new(r#"goto\(\s*['"]([^'"]*)['"]"#),
        Regex::new(r#"goto\(\s*[^'"\s)]"#),
    ) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for spec in files_ending(e2e_dir, ".spec.ts") {
        let text = read_lossy(&spec);
        let lits: BTreeSet<&str> = lit_rx
            .captures_iter(&text)
            .filter_map(|c| c.get(1).map(|m| m.as_str()))
            .collect();
        let dynamic = dyn_rx.is_match(&text);
        let mentions = PAGES.iter().any(|(p, url)| {
            ((*url != "/" && text.contains(url)) || (*url == "/" && lits.contains("/")))
                && pages.contains(*p)
        });
        if dynamic || lits.is_empty() || mentions {
            out.push(name_of(&spec));
        }
    }
    out
}

fn strip_all(files: &[String], pre: &str) -> Vec<String> {
    files
        .iter()
        .filter_map(|f| f.strip_prefix(pre).map(String::from))
        .collect()
}

/// 파일을 읽는 시험: 그 자신이 파일을 읽거나, 파일을 읽는 시험 도움 파일의 이름을 담은 시험.
fn fs_tests(tdir: &Path, fs_rx: &Regex) -> Vec<String> {
    let helpers: Vec<String> = files_ending(tdir, ".ts")
        .into_iter()
        .filter(|h| !name_of(h).ends_with(".test.ts") && fs_rx.is_match(&read_lossy(h)))
        .map(|h| {
            let n = name_of(&h);
            n[..n.len() - suffix(&n).len()].to_string()
        })
        .collect();
    files_ending(tdir, ".test.ts")
        .into_iter()
        .filter(|p| {
            let t = read_lossy(p);
            fs_rx.is_match(&t) || helpers.iter().any(|stem| t.contains(stem.as_str()))
        })
        .map(|p| format!("../tests/web/{}", name_of(&p)))
        .collect()
}

/// vitest 범위를 정한다.
fn vitest_plan(
    root: &Path,
    m: &str,
    wf: &[String],
    tf: &[String],
    plan: &mut WebPlan,
    notes: &mut Vec<String>,
) -> Result<(), String> {
    let helpers = tf.iter().any(|f| !f.ends_with(".test.ts"));
    let src: Vec<&String> = wf.iter().filter(|f| f.starts_with("src/")).collect();
    let src_like = wf.iter().any(|f| {
        f.starts_with("src/")
            || f.starts_with("dist/")
            || f.starts_with("public/")
            || f.ends_with(".html")
    });
    let config = wf.iter().any(|f| !f.contains('/') && !f.ends_with(".html"));
    let common = src
        .iter()
        .any(|f| WEB_COMMON.iter().any(|c| f.starts_with(c)) || f.ends_with(".css"));
    if config || helpers || common {
        plan.vitest = "all".into();
        notes.push(format!(
            "  화면 시험 범위: {m} — 전체 (공통 · 설정 · 시험 도움 파일 · CSS 가 바뀜)"
        ));
    } else if src_like || !tf.is_empty() {
        let fs_rx = Regex::new(FS_RX).map_err(|e| e.to_string())?;
        let mut tests: BTreeSet<String> = tf
            .iter()
            .filter(|f| f.ends_with(".test.ts"))
            .map(|f| format!("../tests/web/{f}"))
            .collect();
        if src_like {
            tests.extend(fs_tests(
                &root.join(format!("crates/{m}/tests/web/")),
                &fs_rx,
            ));
        }
        plan.vitest = if src.is_empty() { "tests" } else { "related" }.into();
        let srcs: BTreeSet<String> = src.iter().map(|s| s.to_string()).collect();
        plan.vfiles = srcs.into_iter().chain(tests.iter().cloned()).collect();
        let head = if src.is_empty() {
            String::new()
        } else {
            format!(
                "import 그래프로 이어진 시험(vitest related {}개 파일) + ",
                src.len()
            )
        };
        notes.push(format!(
            "  화면 시험 범위: {m} — {head}시험 {}개(바뀐 시험 · 파일을 읽는 시험)",
            tests.len()
        ));
    }
    Ok(())
}

/// e2e 범위를 정한다.
fn e2e_plan(root: &Path, m: &str, wf: &[String], ef: &[String], http: bool, plan: &mut WebPlan) {
    let odd_web = wf
        .iter()
        .any(|f| !(f.starts_with("src/") || f.ends_with(".html")));
    let odd_e2e = ef.iter().any(|f| !f.ends_with(".spec.ts"));
    if http || odd_web || odd_e2e {
        plan.e2e = "all".into();
        return;
    }
    if wf.is_empty() && ef.is_empty() {
        return;
    }
    let mut pages = Some(BTreeSet::new());
    for f in wf.iter().filter(|f| f.ends_with(".html")) {
        let first = f.split('/').next().unwrap_or("");
        let pg = HTML_PAGE
            .iter()
            .find(|(k, _)| k == f)
            .map(|(_, v)| *v)
            .or(if is_page(first) { Some(first) } else { None });
        match (pg, pages.as_mut()) {
            (Some(p), Some(set)) => {
                set.insert(p.to_string());
            }
            _ => {
                pages = None;
                break;
            }
        }
    }
    let src: Vec<String> = wf
        .iter()
        .filter(|f| f.starts_with("src/"))
        .cloned()
        .collect();
    if let Some(set) = pages.as_mut()
        && !src.is_empty()
    {
        match pages_of(&root.join(format!("crates/{m}/web")), &src) {
            Some(got) => set.extend(got),
            None => pages = None,
        }
    }
    let Some(pages) = pages else {
        plan.e2e = "all".into();
        return;
    };
    let mut specs: BTreeSet<String> = if pages.is_empty() {
        BTreeSet::new()
    } else {
        specs_for(&root.join(format!("crates/{m}/tests/e2e/")), &pages)
            .into_iter()
            .collect()
    };
    specs.extend(ef.iter().filter(|f| f.ends_with(".spec.ts")).cloned());
    plan.e2e = "specs".into();
    plan.specs = specs.into_iter().collect();
}

/// 화면 모듈 m 의 계획: vitest(none · related · tests · all) · 빌드 · e2e(none · specs · all).
pub fn web_plan(
    root: &Path,
    m: &str,
    files: &[String],
    notes: &mut Vec<String>,
) -> Result<WebPlan, String> {
    let wf = strip_all(files, &format!("crates/{m}/web/"));
    let tf = strip_all(files, &format!("crates/{m}/tests/web/"));
    let ef = strip_all(files, &format!("crates/{m}/tests/e2e/"));
    let http = if m == "server" {
        let rx = Regex::new(HTTP_RX).map_err(|e| e.to_string())?;
        files.iter().any(|f| rx.is_match(f))
    } else {
        false
    };
    let mut plan = WebPlan {
        vitest: "none".into(),
        vfiles: Vec::new(),
        build: !wf.is_empty(),
        e2e: "none".into(),
        specs: Vec::new(),
    };
    vitest_plan(root, m, &wf, &tf, &mut plan, notes)?;
    e2e_plan(root, m, &wf, &ef, http, &mut plan);
    if plan.e2e == "all" {
        notes.push(format!(
            "  e2e 범위: {m} — 전체 (공통 화면 · 설정 · HTTP 경로 · 시험 도움 파일이 바뀜, 또는 대응을 모름)"
        ));
    } else if plan.e2e == "specs" {
        notes.push(format!(
            "  e2e 범위: {m} — 바뀐 화면에 대응하는 spec {}개: {}",
            plan.specs.len(),
            plan.specs.join(" ")
        ));
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::{candidates, suffix};
    use std::path::Path;

    #[test]
    fn suffix_like_python() {
        assert_eq!(suffix("a.ts"), ".ts");
        assert_eq!(suffix(".ts"), "");
        assert_eq!(suffix("a.test.ts"), ".ts");
        assert_eq!(suffix("a"), "");
    }

    #[test]
    fn candidates_replace_last_suffix() {
        let c = candidates(Path::new("w/src/a.js"));
        assert_eq!(c[1], Path::new("w/src/a.ts"));
        assert_eq!(c[2], Path::new("w/src/a.ts"));
        let c = candidates(Path::new("w/src/b"));
        assert_eq!(c[1], Path::new("w/src/b.ts"));
    }
}
