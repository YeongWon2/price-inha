//! e2e 범위(결정 27): 바뀐 코드가 닿는 화면을 여는 spec만. spec(과 spec이 부르는 도움 함수)의 주소 글로 연 화면을 안다.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::{HTML_PAGE, Imports, PAGES, WebPlan, closure, name, opens, page_of, quoted, read, rel, reverse, walk};
use crate::core::git;

/// 페이지 → 근거.
type Pages = BTreeMap<String, String>;

/// e2e 범위를 정하는 데 쓰는 것들.
pub(super) struct Scope<'a> {
    pub root: &'a Path,
    pub start: &'a str,
    pub m: &'a str,
    pub cdir: &'a Path,
    /// 이 크레이트에서 바뀐 파일(크레이트 기준).
    pub mine: &'a [String],
    pub im: &'a Imports,
    /// 바뀐 파일과 그것을 거슬러 import하는 파일.
    pub reach: &'a BTreeSet<String>,
}

/// 크레이트 기준 경로가 페이지 폴더(`web/src/<페이지>/…`) 안이면 그 페이지.
fn page_dir(f: &str) -> Option<&str> {
    let parts: Vec<&str> = f.split('/').collect();
    (parts.len() >= 4 && parts[0] == "web" && parts[1] == "src" && page_of(parts[2])).then(|| parts[2])
}

pub(super) fn plan(s: &Scope<'_>, p: &mut WebPlan, notes: &mut Vec<String>) -> Result<(), String> {
    let mut pages = Pages::new();
    for f in s.reach {
        if let Some(pg) = page_dir(f) {
            pages.entry(pg.to_string()).or_insert_with(|| format!("화면 코드가 닿음({f})"));
        }
    }
    file_pages(s, &mut pages);
    server_pages(s, &mut pages);
    let specs = pick_specs(s, &pages)?;
    p.e2e = if specs.is_empty() { "none" } else { "specs" };
    p.specs = specs.keys().map(|x| x.trim_start_matches("tests/e2e/").to_string()).collect();
    if !specs.is_empty() {
        let m = s.m;
        notes.push(format!(
            "  e2e 범위: {m} — 바뀐 코드가 닿는 화면을 여는 spec {}개: {}",
            specs.len(),
            p.specs.join(" ")
        ));
        for (x, w) in &specs {
            notes.push(format!("    근거 e2e {m}/{}: {w}", x.trim_start_matches("tests/e2e/")));
        }
    }
    Ok(())
}

/// 화면 HTML · 공개 파일 · HTML이 거는 CSS가 바뀐 페이지.
fn file_pages(s: &Scope<'_>, pages: &mut Pages) {
    let cdir = s.cdir;
    let web_src: Vec<PathBuf> = walk(&cdir.join("web/src"));
    let htmls: Vec<PathBuf> = walk(&cdir.join("web")).into_iter().filter(|x| name(x).ends_with(".html")).collect();
    let html: BTreeMap<&str, &str> = HTML_PAGE.into_iter().collect();
    let html_page = |r: &str| {
        let first = r.split('/').next().unwrap_or_default();
        html.get(r).copied().or_else(|| page_of(first).then_some(first)).map(str::to_string)
    };
    for f in s.mine.iter().filter_map(|f| f.strip_prefix("web/")) {
        if f.ends_with(".html") {
            if let Some(pg) = html_page(f) {
                pages.entry(pg).or_insert_with(|| format!("화면 HTML 이 바뀜(web/{f})"));
            }
        } else if let Some(asset) = f.strip_prefix("public/") {
            // 공개 파일: 그 주소(`/<경로>`)를 글로 담은 화면 코드 · HTML의 페이지.
            let url = format!("/{asset}");
            for x in web_src.iter().chain(&htmls).filter(|x| read(x).contains(&url)) {
                let Some(r) = rel(cdir, x) else { continue };
                let pg = page_dir(&r).map(str::to_string).or_else(|| r.strip_prefix("web/").and_then(html_page));
                if let Some(pg) = pg {
                    pages.entry(pg).or_insert_with(|| format!("공개 파일이 바뀜(web/{f})"));
                }
            }
        } else if f.ends_with(".css")
            && f.starts_with("src/")
            && !s.im.graph.values().any(|d| d.contains(&format!("web/{f}")))
        {
            // 아무도 import하지 않는 CSS: HTML이 직접 건다.
            let base = f.rsplit('/').next().unwrap_or(f);
            for h in htmls.iter().filter(|h| read(h).contains(base)) {
                if let Some(pg) = rel(&cdir.join("web"), h).and_then(|r| html_page(&r)) {
                    pages.entry(pg).or_insert_with(|| format!("HTML 이 거는 CSS 가 바뀜(web/{f})"));
                }
            }
        }
    }
}

/// 서버 Rust 코드의 바뀐 줄(새 파일이면 전부).
fn changed_lines(s: &Scope<'_>, f: &str) -> Vec<String> {
    let path = format!("{}/{f}", crate::core::mdir(s.root, s.m));
    let d = git::run(s.root, &["diff", "-U0", "--no-color", s.start, "--", &path]);
    if d.ok() && !d.stdout.trim().is_empty() {
        d.stdout
            .lines()
            .filter(|l| (l.starts_with('+') || l.starts_with('-')) && !l.starts_with("+++") && !l.starts_with("---"))
            .map(|l| l[1..].to_string())
            .collect()
    } else {
        read(&s.cdir.join(f)).lines().map(str::to_string).collect()
    }
}

/// 서버 코드: 바뀐 줄의 주소 글(`/office/` · `/api/…`)을 여는 · 쓰는 화면.
fn server_pages(s: &Scope<'_>, pages: &mut Pages) {
    let web_src: Vec<PathBuf> = walk(&s.cdir.join("web/src"));
    let rev = reverse(&s.im.graph);
    for f in s.mine.iter().filter(|f| f.starts_with("src/") && f.ends_with(".rs")) {
        let path = format!("{}/{f}", crate::core::mdir(s.root, s.m));
        let urls: BTreeSet<String> =
            changed_lines(s, f).iter().flat_map(|l| quoted(l)).filter(|l| l.starts_with('/') && l.len() > 1).collect();
        for u in &urls {
            for (pg, url) in PAGES {
                if opens(u, url) {
                    pages.entry(pg.to_string()).or_insert_with(|| format!("서버가 여는 주소가 바뀜({path}: {u})"));
                }
            }
            if !u.starts_with("/api/") {
                continue;
            }
            for x in &web_src {
                let Some(r) = rel(s.cdir, x) else { continue };
                if !read(x).lines().flat_map(quoted).any(|l| l.len() > 5 && (l == *u || u.starts_with(&l))) {
                    continue;
                }
                for user in closure(std::slice::from_ref(&r), &rev).iter().chain(std::iter::once(&r)) {
                    if let Some(pg) = page_dir(user) {
                        pages.entry(pg.to_string()).or_insert_with(|| format!("서버 API 가 바뀜({path}: {u})"));
                    }
                }
            }
        }
    }
}

/// spec: 바뀐 spec · 바뀐 도움 파일을 import하는 spec · 설정이 쓰는 도움 파일이 바뀜 · 닿은 페이지를 여는 spec.
fn pick_specs(s: &Scope<'_>, pages: &Pages) -> Result<BTreeMap<String, String>, String> {
    let cdir = s.cdir;
    let mut specs: BTreeMap<String, String> = BTreeMap::new();
    let all_specs: Vec<String> = walk(&cdir.join("tests/e2e"))
        .iter()
        .filter(|x| name(x).ends_with(".spec.ts"))
        .filter_map(|x| rel(cdir, x))
        .collect();
    let config = read(&cdir.join("web/playwright.config.mjs"));
    for f in s.mine.iter().filter(|f| f.starts_with("tests/e2e/")) {
        if f.ends_with(".spec.ts") {
            if cdir.join(f).is_file() {
                specs.insert(f.clone(), "spec 이 바뀜".into());
            }
        } else if config.contains(f.rsplit('/').next().unwrap_or(f)) {
            for x in &all_specs {
                specs.entry(x.clone()).or_insert_with(|| format!("e2e 설정이 쓰는 도움 파일이 바뀜({f})"));
            }
        }
    }
    for x in all_specs.iter().filter(|x| s.reach.contains(*x)) {
        specs.entry(x.clone()).or_insert_with(|| "import한 도움 파일 · 라이브러리가 바뀜".into());
    }
    if pages.is_empty() {
        return Ok(specs);
    }
    for x in all_specs.iter().filter(|x| !specs.contains_key(*x)).collect::<Vec<_>>() {
        let opened = spec_pages(cdir, x, s.im);
        if opened.is_empty() {
            return Err(format!(
                "{}/{x} 가 여는 화면 주소를 글로 찾지 못해 바뀐 화면과 이어지는지 알 수 없다 — 고치기: goto 에 주소 글을 쓰거나 도움 함수에 주소 글을 둔다",
                crate::core::mdir(s.root, s.m)
            ));
        }
        if let Some(pg) = opened.iter().find(|pg| pages.contains_key(*pg)) {
            specs.insert(x.clone(), format!("{pg} 화면을 염 — {}", pages[pg]));
        }
    }
    Ok(specs)
}

/// spec 파일(크레이트 기준) → 그 spec이 여는 페이지들: spec의 주소 글 + spec이 import한 도움 파일에서 spec이 부르는
/// 이름의 정의 덩어리(`export` 줄부터 다음 `export` 줄 앞까지)의 주소 글.
fn spec_pages(cdir: &Path, spec: &str, im: &Imports) -> BTreeSet<String> {
    let text = read(&cdir.join(spec));
    let mut lits: Vec<String> = text.lines().flat_map(quoted).collect();
    for h in im.graph.get(spec).into_iter().flatten() {
        let mut chunks: Vec<(String, String)> = Vec::new(); // (이름, 덩어리)
        for l in read(&cdir.join(h)).lines() {
            if let Some(rest) = l.strip_prefix("export ") {
                let n = rest
                    .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .find(|w| {
                        !w.is_empty() && !["async", "function", "const", "let", "class", "default", "type"].contains(w)
                    })
                    .unwrap_or_default()
                    .to_string();
                chunks.push((n, String::new()));
            }
            if let Some((_, c)) = chunks.last_mut() {
                c.push_str(l);
                c.push('\n');
            }
        }
        for (n, c) in &chunks {
            if !n.is_empty() && text.contains(n.as_str()) {
                lits.extend(c.lines().flat_map(quoted));
            }
        }
    }
    PAGES.iter().filter(|(_, url)| lits.iter().any(|l| opens(l, url))).map(|(p, _)| (*p).to_string()).collect()
}
