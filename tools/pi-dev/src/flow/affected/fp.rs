//! 지문과 통과 캐시(`.git/pi-dev/cache/passed.json`).
//! 한 검사 단위가 읽는 파일 · 규칙 · 도구 판이 지난번 통과 때와 같으면 다시 돌리지 않는다.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::core::proc::Cmd;
use crate::core::{Repo, git, kit, util};

/// `.cargo/`는 cargo가 읽는 설정만(`audit.toml`은 공급망 검사만 읽는다).
pub const ROOT_INPUTS: [&str; 7] = [
    "Cargo.toml",
    "Cargo.lock",
    "clippy.toml",
    "rust-toolchain",
    "rust-toolchain.toml",
    ".cargo/config.toml",
    ".cargo/config",
];
/// 규칙 지문에 드는 것: 실행기 소스 · 잠금, 저장소가 선언한 규칙 · 그래프 파일, 공급망 규칙.
#[must_use]
pub fn rule_inputs(repo: &crate::core::Repo) -> Vec<String> {
    vec![kit("src"), kit("Cargo.lock"), repo.rules_toml(), repo.graph_toml(), "deny.toml".into()]
}
const KEEP: usize = 40;

/// 크레이트 검사(1 모양 · 2 clippy · 3 테스트)의 지문에 드는 검사기 파일: 그 명령을 만드는 곳만.
/// 검사기의 다른 파일은 크레이트 시험의 결과를 바꾸지 않는다 — 그 동작은 자체 시험(0)과 검사기 시험(0b)이 본다.
#[must_use]
pub fn rust_run() -> Vec<String> {
    vec![kit("src/check/cargo_tests.rs"), kit("src/flow/verify/rust.rs")]
}
/// 화면 검사(3w · 3l · 3e)의 지문에 드는 검사기 파일.
#[must_use]
pub fn web_run() -> Vec<String> {
    vec![kit("src/flow/verify/web.rs")]
}

/// 작업 트리(커밋 안 된 것 · 새 파일 포함, .gitignore 밖)를 git 트리로 적는다. 진짜 색인은 건드리지 않는다.
#[must_use]
pub fn work_tree(root: &Path) -> String {
    let Ok(idx) = git::out(root, &["rev-parse", "--git-path", "index"]) else { return String::new() };
    let real = Path::new(idx.trim());
    let real = if real.is_absolute() { real.to_path_buf() } else { root.join(real) };
    let Ok(tmp) = util::TempDir::new("pi-index") else { return String::new() };
    let index = tmp.path().join("index");
    let idx_env = index.to_string_lossy().into_owned();
    let g = |args: &[&str]| git::cmd(root).args(args.iter().copied()).env("GIT_INDEX_FILE", &idx_env).run();
    if real.exists() {
        if std::fs::copy(&real, &index).is_err() {
            return String::new();
        }
    } else {
        g(&["read-tree", "HEAD"]);
    }
    g(&["add", "-A", "--", "."]);
    let o = g(&["write-tree"]);
    if o.ok() { o.stdout.trim().to_string() } else { String::new() }
}

/// 우리 크레이트의 판 줄을 뺀 글: `Cargo.toml`은 `[workspace.package]`의 `version`, `Cargo.lock`은 `source`가
/// 없는(작업 공간 안) 패키지의 `version`. 판 올리기만 한 커밋은 검사 입력이 같다고 보려고 쓴다.
/// 바깥 의존(`source`가 있는 패키지)의 판 · 지문은 그대로 남는다.
#[must_use]
pub fn without_own_versions(name: &str, text: &str) -> String {
    let mut out = Vec::new();
    if name == "Cargo.toml" {
        let mut in_pkg = false;
        for l in text.lines() {
            if l.starts_with('[') {
                in_pkg = l.trim() == "[workspace.package]";
            }
            if in_pkg && is_version_line(l) {
                continue;
            }
            out.push(l);
        }
        return out.join(
            "
",
        );
    }
    for block in text.split("[[package]]") {
        let lines: Vec<&str> = block.lines().collect();
        let local = !lines.iter().any(|l| l.starts_with("source = "));
        out.extend(lines.into_iter().filter(|l| !(local && is_version_line(l))));
        out.push("[[package]]");
    }
    out.join(
        "
",
    )
}

fn is_version_line(l: &str) -> bool {
    l.strip_prefix("version").is_some_and(|r| r.trim_start().starts_with('='))
}

/// 트리 안 경로의 객체 id. 같은 폴더의 것은 `ls-tree` 한 번으로 읽는다.
#[derive(Default)]
pub struct Ids {
    seen: HashSet<(String, String)>,
    ids: HashMap<(String, String), String>,
    /// 판 줄을 뺀 Cargo.toml · Cargo.lock 지문(객체 id → 지문).
    manifests: HashMap<String, String>,
    /// lock을 크레이트마다 나눈 것.
    locks: super::lock::Closures,
    /// 객체 id → 글(Cargo.toml들).
    blobs: HashMap<String, String>,
}

impl Ids {
    pub fn get<S: AsRef<str>>(&mut self, root: &Path, tree: &str, paths: &[S]) -> Vec<String> {
        paths
            .iter()
            .map(|p| {
                let p = p.as_ref();
                let parent = p.rsplit_once('/').map_or("", |(a, _)| a);
                if !self.seen.contains(&(tree.to_string(), parent.to_string())) {
                    self.prefetch(root, tree, parent);
                }
                let id = self.ids.get(&(tree.to_string(), p.to_string())).map_or("-", String::as_str).to_string();
                if (p == "Cargo.toml" || p == "Cargo.lock") && id != "-" {
                    // 우리 크레이트 판 줄만 바뀐 것(판 올리기)은 검사 입력이 바뀐 것으로 치지 않는다.
                    let n = self.manifests.entry(id.clone()).or_insert_with(|| {
                        let text = git::run(root, &["cat-file", "blob", &id]).stdout;
                        format!("n{}", util::digest(&[without_own_versions(p, &text)]))
                    });
                    return format!("{p}={n}");
                }
                format!("{p}={id}")
            })
            .collect()
    }

    /// 작업 공간 패키지 `pkg`가 닿는 `Cargo.lock` 부분만의 지문 — 다른 크레이트의 의존만 바뀐 lock은 같다.
    pub fn lock_of(&mut self, root: &Path, tree: &str, pkg: &str) -> String {
        if !self.seen.contains(&(tree.to_string(), String::new())) {
            self.prefetch(root, tree, "");
        }
        let Some(id) = self.ids.get(&(tree.to_string(), "Cargo.lock".to_string())).cloned() else {
            return "Cargo.lock=-".into();
        };
        let text = || git::run(root, &["cat-file", "blob", &id]).stdout;
        format!("Cargo.lock[{pkg}]={}", util::digest(&[self.locks.get(&id, text, pkg)]))
    }

    /// 루트 Cargo.toml 중 공통 설정과 `manifests`(크레이트 Cargo.toml 경로들)가 쓰는 공통 의존 항목만의 지문.
    pub fn manifest_of(&mut self, root: &Path, tree: &str, manifests: &[String]) -> String {
        let mut texts = Vec::new();
        for p in std::iter::once("Cargo.toml").chain(manifests.iter().map(String::as_str)) {
            let parent = p.rsplit_once('/').map_or("", |(a, _)| a).to_string();
            if !self.seen.contains(&(tree.to_string(), parent.clone())) {
                self.prefetch(root, tree, &parent);
            }
            let id = self.ids.get(&(tree.to_string(), p.to_string())).cloned().unwrap_or_default();
            let text = self.blobs.entry(id.clone()).or_insert_with(|| {
                if id.is_empty() { String::new() } else { git::run(root, &["cat-file", "blob", &id]).stdout }
            });
            texts.push(text.clone());
        }
        match super::manifest::fp_part(&texts[0], &texts[1..]) {
            Some(part) => format!("Cargo.toml[공통+쓰는 의존]={}", util::digest(&[part])),
            None => self.get(root, tree, &["Cargo.toml"]).concat(),
        }
    }

    fn prefetch(&mut self, root: &Path, tree: &str, parent: &str) {
        let dir = format!("{parent}/");
        let mut args = vec!["ls-tree", "-z", tree];
        if !parent.is_empty() {
            args.push(&dir);
        }
        let o = git::run(root, &args);
        for ent in o.stdout.split('\0') {
            if let Some((meta, name)) = ent.split_once('\t')
                && let Some(id) = meta.split_whitespace().nth(2)
            {
                self.ids.insert((tree.to_string(), name.to_string()), id.to_string());
            }
        }
        self.seen.insert((tree.to_string(), parent.to_string()));
    }
}

/// 도구 판(지문에 넣는다). 부를 수 없으면 `-`.
#[derive(Default)]
pub struct Tools(HashMap<String, String>);

impl Tools {
    pub fn version(&mut self, root: &Path, cmd: &[&str]) -> String {
        let key = cmd.join(" ");
        self.0
            .entry(key)
            .or_insert_with(|| {
                let o = Cmd::new(cmd[0]).cwd(root).args(cmd[1..].iter().copied()).run();
                if o.code == 127 && o.stdout.is_empty() { "-".into() } else { o.stdout.trim().to_string() }
            })
            .clone()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    fp: String,
    #[serde(default)]
    items: Option<Vec<String>>,
    #[serde(default)]
    at: Option<String>,
}

type Passed = BTreeMap<String, Vec<Entry>>;

fn passed_path(repo: &Repo) -> std::path::PathBuf {
    repo.state("cache/passed.json")
}

fn load(repo: &Repo) -> Passed {
    util::read(&passed_path(repo)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// 통과한 검사 단위를 적는다(같은 지문 · 항목의 옛 기록은 바꾼다). 단위마다 최근 40개만.
pub fn record(repo: &Repo, unit: &str, fp: &str, items: &[String]) -> Result<(), String> {
    let mut d = load(repo);
    let lst = d.entry(unit.to_string()).or_default();
    lst.retain(|e| !(e.fp == fp && e.items.as_deref() == Some(items)));
    lst.push(Entry { fp: fp.into(), items: Some(items.to_vec()), at: Some(util::now_iso()) });
    let cut = lst.len().saturating_sub(KEEP);
    lst.drain(..cut);
    let text = serde_json::to_string_pretty(&d).map_err(|e| e.to_string())?;
    util::write(&passed_path(repo), &text)
}

/// 통과 캐시 읽기. `no_cache`면 늘 없음.
pub struct Cache {
    data: Passed,
    off: bool,
}

impl Cache {
    #[must_use]
    pub fn load(repo: &Repo, no_cache: bool) -> Self {
        Self { data: if no_cache { Passed::new() } else { load(repo) }, off: no_cache }
    }

    /// 같은 지문으로 통과한 때. `items`가 있으면 그때 돈 항목이 지금 필요한 것을 다 덮어야 한다(`*`는 전부).
    #[must_use]
    pub fn passed(&self, unit: &str, fp: &str, items: Option<&[String]>) -> Option<String> {
        if self.off {
            return None;
        }
        self.data.get(unit)?.iter().rev().filter(|e| e.fp == fp).find_map(|e| {
            let got = e.items.as_deref().unwrap_or_default();
            let ok = items.is_none_or(|need| got.iter().any(|g| g == "*") || need.iter().all(|n| got.contains(n)));
            ok.then(|| e.at.clone().unwrap_or_else(|| "?".into()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Cache, Entry, Passed, without_own_versions};

    #[test]
    fn own_version_bump_is_not_an_input_change() {
        let toml = |v: &str| {
            format!(
                "[workspace]
members = [\"crates/*\"]

[workspace.package]
version = \"{v}\"
edition = \"2024\"

[workspace.dependencies]
version_check = {{ version = \"0.9\" }}
"
            )
        };
        assert_eq!(
            without_own_versions("Cargo.toml", &toml("0.1.4")),
            without_own_versions("Cargo.toml", &toml("0.1.5"))
        );
        let lock = |own: &str, dep: &str| {
            format!(
                "[[package]]
name = \"pi-ai\"
version = \"{own}\"

[[package]]
name = \"regex\"
version = \"{dep}\"
source = \"registry+https://github.com/rust-lang/crates.io-index\"
"
            )
        };
        assert_eq!(
            without_own_versions("Cargo.lock", &lock("0.1.4", "1.0.0")),
            without_own_versions("Cargo.lock", &lock("0.1.5", "1.0.0"))
        );
        assert_ne!(
            without_own_versions("Cargo.lock", &lock("0.1.5", "1.0.0")),
            without_own_versions("Cargo.lock", &lock("0.1.5", "1.0.1")),
            "바깥 의존 판은 남는다"
        );
        assert_ne!(
            without_own_versions("Cargo.toml", &toml("0.1.5")),
            without_own_versions("Cargo.toml", &toml("0.1.5").replace("2024", "2021")),
            "다른 줄은 남는다"
        );
    }

    #[test]
    fn passed_needs_covering_items() {
        let mut data = Passed::new();
        data.insert(
            "vitest:office".into(),
            vec![Entry { fp: "f".into(), items: Some(vec!["a".into()]), at: Some("t".into()) }],
        );
        let c = Cache { data, off: false };
        assert_eq!(c.passed("vitest:office", "f", Some(&["a".into()])), Some("t".into()));
        assert_eq!(c.passed("vitest:office", "f", Some(&["a".into(), "b".into()])), None);
        assert_eq!(c.passed("vitest:office", "f", None), Some("t".into()));
        assert_eq!(c.passed("vitest:office", "g", None), None);
    }
}
