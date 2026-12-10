//! 바뀐 파일과 실제로 이어진 시험 대상 찾기(2026-12-08 결정 27) — 실측 기록으로만:
//!
//! - 읽음: 대상이 지나간 줄에 그 파일(을 담은 폴더) 경로를 적었다(`reads`). 규격 파일(JSON · TOML)은 바뀐 값의
//!   열쇠를 적었거나 파일을 통째로 쓸 때만.
//! - 넣음: 크레이트가 `include_str!` · `include_bytes!` · `build.rs`(`OUT_DIR`)로 실행 파일에 넣는 파일이면,
//!   그 파일을 넣는 Rust 파일의 함수를 지나간 대상.
//! - 시험 도움 파일(여러 대상이 `mod`로 쓰는 것): 그 파일을 지나갔거나 `mod`로 부르는 대상.
//!
//! 바뀌지 않은 시험 대상에 실측 기록이 없으면 읽는지 알 수 없다 — 넓히지 않고 멈춘다(`Err`).

use std::collections::BTreeMap;
use std::path::Path;

use super::measured::Store;
use super::reads::{self, Reads};
use super::{Data, Opts, targets};
use crate::core::{Repo, git, util};

/// 찾은 것: (모듈, 대상) → 근거 한 줄.
#[derive(Debug, Clone, Default)]
pub struct Found {
    pub by_target: BTreeMap<(String, String), String>,
}

impl Found {
    /// 모듈 `m`에서 고른 대상들과 근거.
    pub fn of(&self, m: &str) -> impl Iterator<Item = (&String, &String)> {
        self.by_target.iter().filter(move |((x, _), _)| x == m).map(|((_, t), w)| (t, w))
    }
}

/// 바뀐 파일 하나에 대해 미리 알아 둔 것.
struct Loose {
    path: String,
    /// 규격 파일이면 (바뀐 열쇠, 모든 열쇠 이름).
    keys: Option<(std::collections::BTreeSet<String>, std::collections::BTreeSet<String>)>,
    /// 실행 파일에 넣는 Rust 파일들.
    embedders: Vec<String>,
    /// 시험 도움 Rust 파일이면 (모듈, 파일 줄기 이름).
    helper: Option<(String, String)>,
}

/// `d.loose`의 파일마다 이어진 시험 대상을 찾는다.
pub(super) fn readers(repo: &Repo, tree: &str, d: &Data, o: &Opts) -> Result<Found, String> {
    let mut found = Found::default();
    if d.loose.is_empty() {
        return Ok(found);
    }
    let root = &repo.root;
    let Some(mut store) = Store::open(repo, tree, &d.start) else {
        return Err(format!(
            "실측 기록({})이 없어 바뀐 파일({} 등)을 읽는 시험을 알 수 없다 — 고치기: cargo pi measure --all",
            super::measured::DIR,
            d.loose[0]
        ));
    };
    let loose: Vec<Loose> = d.loose.iter().map(|f| prepare(root, &d.start, f)).collect();
    let mut missing: Vec<String> = Vec::new();
    for m in &d.existing {
        if o.wip.contains(m) || !(o.focus.is_empty() || o.focus.contains(m)) {
            continue;
        }
        for (t, own) in targets::all_targets(&root.join(format!("{}/tests", crate::core::mdir(root, m)))) {
            let changed_own = own.iter().any(|p| d.files.contains(&util::rel(root, p)));
            let Some(r) = store.reads(m, &t) else {
                if !changed_own {
                    missing.push(format!("{m}/{t}"));
                }
                continue;
            };
            if let Some(why) = why_target(&mut store, (m, &t), &r, &own, &loose) {
                found.by_target.insert((m.clone(), t), why);
            }
        }
    }
    if !missing.is_empty() {
        let mods: std::collections::BTreeSet<&str> = missing.iter().filter_map(|x| x.split('/').next()).collect();
        let shown: Vec<&str> = missing.iter().take(5).map(String::as_str).collect();
        let more = if missing.len() > 5 { format!(" 외 {}개", missing.len() - 5) } else { String::new() };
        return Err(format!(
            "바뀌지 않은 시험 대상에 실측 기록이 없어 바뀐 파일({} 등)을 읽는지 알 수 없다: {}{more} — 고치기: cargo pi measure {}",
            d.loose[0],
            shown.join(" "),
            mods.into_iter().collect::<Vec<_>>().join(" ")
        ));
    }
    Ok(found)
}

/// 대상 하나가 바뀐 파일들 중 하나와 이어진 근거(처음 찾은 것).
fn why_target(
    store: &mut Store,
    (m, t): (&str, &str),
    r: &Reads,
    own: &[std::path::PathBuf],
    loose: &[Loose],
) -> Option<String> {
    for l in loose {
        if let Some(p) = r.path_for(&l.path) {
            if let Some((changed, names)) = &l.keys {
                if let Some(k) = reads::reads_value(r, changed, names) {
                    let what = if k == "*" { "통째로 씀".to_string() } else { format!("열쇠 {k}") };
                    return Some(format!("읽는 규격 값이 바뀜 — {} ({what})", l.path));
                }
            } else {
                let via = if p == l.path { String::new() } else { format!(" ({p} 를 읽음)") };
                return Some(format!("읽는 파일이 바뀜 — {}{via}", l.path));
            }
        }
        if let Some(e) = l.embedders.iter().find(|e| store.ran_file(m, t, e)) {
            return Some(format!("실행 파일에 넣는 파일이 바뀜 — {} ({e} 를 지나감)", l.path));
        }
        if let Some((hm, stem)) = &l.helper
            && hm == m
            && (store.has_file(m, t, &l.path) || own.iter().any(|f| declares_mod(f, stem)))
        {
            return Some(format!("쓰는 시험 도움 파일이 바뀜 — {}", l.path));
        }
    }
    None
}

/// 시험 파일 `f`가 `mod stem`을 적었나(작업 트리 글).
fn declares_mod(f: &Path, stem: &str) -> bool {
    let text = std::fs::read(f).map_or_default(|b| String::from_utf8_lossy(&b).into_owned());
    text.lines().any(|l| {
        let l = l.trim_start().trim_start_matches("pub ").trim_start_matches("pub(crate) ");
        l.strip_prefix("mod ").is_some_and(|x| x.trim_end_matches(';').trim() == stem)
    })
}

fn prepare(root: &Path, start: &str, f: &str) -> Loose {
    let name = targets::file_name(f);
    let keys = if name.ends_with(".json") || name.ends_with(".toml") {
        let old = git::run(root, &["show", &format!("{start}:{f}")]);
        let new = util::read(&root.join(f)).unwrap_or_default();
        old.ok().then(|| reads::changed_keys(name, &old.stdout, &new)).flatten()
    } else {
        None
    };
    let mut l = Loose { path: f.to_string(), keys, embedders: Vec::new(), helper: None };
    let Some((c, rest)) = crate::core::project::of(root).split(f) else { return l };
    let (c, rest) = (c.as_str(), rest.as_str());
    if rest.starts_with("tests/") && rest.ends_with(".rs") {
        l.helper = Some((c.to_string(), name.trim_end_matches(".rs").to_string()));
        return l;
    }
    if !rest.ends_with(".rs") {
        l.embedders = embedders(root, c, rest);
    }
    l
}

/// 크레이트 `c`의 파일 `rest`(크레이트 기준)를 실행 파일에 넣는 Rust 파일들(저장소 기준).
fn embedders(root: &Path, c: &str, rest: &str) -> Vec<String> {
    let cdir = root.join(crate::core::mdir(root, c));
    let norm = |lit: &str| -> String {
        lit.replace('\\', "/")
            .split('/')
            .filter(|x| !x.is_empty() && *x != "." && *x != "..")
            .collect::<Vec<_>>()
            .join("/")
    };
    let mut out = Vec::new();
    let mut srcs = super::graph::rs_files(&cdir.join("src"));
    srcs.sort();
    for p in &srcs {
        let text = std::fs::read(p).map_or_default(|b| String::from_utf8_lossy(&b).into_owned());
        let hit = text.lines().filter(|l| l.contains("include_str!") || l.contains("include_bytes!")).any(|l| {
            reads::literals(l)
                .iter()
                .map(|x| norm(x))
                .any(|n| !n.is_empty() && (rest == n || rest.ends_with(&format!("/{n}"))))
        });
        if hit {
            out.push(util::rel(root, p));
        }
    }
    let build = util::read(&cdir.join("build.rs")).unwrap_or_default();
    let built = reads::literals(&build)
        .iter()
        .map(|x| norm(x))
        .any(|n| !n.is_empty() && n.contains('/') && (rest == n || rest.starts_with(&format!("{n}/"))));
    if built {
        for p in &srcs {
            let text = std::fs::read(p).map_or_default(|b| String::from_utf8_lossy(&b).into_owned());
            if text.contains("env!(\"OUT_DIR\")") {
                out.push(util::rel(root, p));
            }
        }
    }
    out.sort();
    out.dedup();
    out
}
