//! 영향 범위 자동 선택(QMIT 결정 6 · pipeline.md 5장, PD17). 옛 `scripts/affected.py`와 같은 규칙.
//!
//! 기준(기본 origin/main, 없으면 HEAD~1)과 작업 트리(커밋 안 된 것 · 새 파일 포함)의 차이로 고른다.
//!
//! 이어진 것만 검사한다(2026-12-08 결정 27): 이어짐은 import(크레이트 · 화면 import 그래프), 실제로 지난 코드
//! (실측 기록), 실제로 읽은 파일 · 값(실측 기록의 지나간 줄, `reads`)으로만 정한다. 어떤 변경에도 전체로 넓히지
//! 않는다 — 근거를 만들 수 없으면(기준 · Cargo · 그래프를 못 읽음, 바뀌지 않은 시험에 실측 기록이 없음) 멈추고 알린다.
//! 정적 검사(구조 · 문서 · 설정 보호 · 순서 · 공급망)는 바뀐 파일과 상관없이 늘 돈다.

pub mod checker;
mod fill;
pub mod fp;
pub mod graph;
pub mod items;
pub mod lock;
pub mod manifest;
pub mod measured;
pub mod reads;
mod root;
pub mod runtime;
pub mod scan;
pub mod targets;
pub mod web;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::core::args::Args;
use crate::core::{Repo, git, util};
use crate::model::{self, Graph as Rules};
use fp::{Ids, Tools};
use graph::{Graph, closure};
use web::is_web_source;

/// 시험 파일만 바뀐 크레이트의 까닭 글(이 까닭이면 바뀐 시험 대상만 돈다).
const TEST_ONLY: &str = "시험만 바뀜(그 크레이트만)";
/// 크레이트 코드가 바뀐 까닭 글 · 기대는 크레이트 까닭 글의 앞부분(이 둘은 바뀐 항목에 닿는 대상만 돈다).
const CODE_CHANGED: &str = "코드가 바뀜";
const REV_DEP: &str = "기댐(";
/// 바뀐 파일을 실제로 읽거나(실측 기록의 지나간 줄) 실행 파일에 넣은 코드를 지나간 시험 대상만 도는 까닭 글.
const READS: &str = "읽는 파일이 바뀜(그 시험 대상만)";
/// 검사기. 바뀌어도 크레이트 시험 범위는 그대로다 — 자체 시험(0, 쓰는 파일이 바뀌었을 때) · 검사기 시험(0b)이 본다.
fn is_checker(f: &str) -> bool {
    f.strip_prefix(crate::core::kit_dir()).is_some_and(|r| r.starts_with('/'))
}
/// 설치 스크립트. 바뀌면 설치 스크립트 시험(11)만 돈다.
const INSTALL_FILES: [&str; 2] = ["install.sh", "install.ps1"];

/// 검사 계획: 이름 → 값(옛 셸 대입문과 같은 순서)과 알림 줄.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub vars: Vec<(String, String)>,
    pub notes: Vec<String>,
}

impl Plan {
    fn set(&mut self, k: impl Into<String>, v: impl Into<String>) {
        self.vars.push((k.into(), v.into()));
    }

    #[must_use]
    pub fn get(&self, k: &str) -> &str {
        self.vars.iter().find(|(n, _)| n == k).map_or("", |(_, v)| v.as_str())
    }

    /// 빈칸으로 나눈 목록 값.
    #[must_use]
    pub fn list(&self, k: &str) -> Vec<String> {
        self.get(k).split_whitespace().map(str::to_string).collect()
    }
}

/// 계획 입력.
#[derive(Debug, Clone, Default)]
pub struct Opts {
    pub base: Option<String>,
    pub focus: Vec<String>,
    pub wip: Vec<String>,
    pub full: bool,
    pub no_cache: bool,
}

/// 바뀐 파일을 나눈 것.
#[derive(Default)]
struct Data {
    files: Vec<String>,
    code: BTreeSet<String>,
    test: BTreeSet<String>,
    ignored: BTreeMap<String, String>,
    order: Vec<String>,
    existing: Vec<String>,
    /// 실측 기록으로 읽는 시험을 찾을 파일(크레이트 밖 · 크레이트 안 Rust가 아닌 것 · 시험 도움 Rust 파일 등).
    loose: Vec<String>,
    /// 루트 `Cargo.toml`의 공통 의존 · `Cargo.lock`에서 닿는 의존이 바뀐 크레이트(`code`에도 든다).
    deps: BTreeSet<String>,
    /// 시험 없이 빌드 · clippy만 모든 크레이트에서(컴파일러 판 · Cargo.toml 공통 설정이 바뀜). 까닭.
    build_all: Option<String>,
    /// 바뀐 도구 설정(설정 보호 검사만).
    tool_cfg: Vec<String>,
    /// 크레이트 → 공백 · 일반 주석만 바뀐 Rust 파일: 그것뿐이면 clippy만(시험은 결과가 같다, 결정 20).
    quiet: BTreeMap<String, Vec<String>>,
    /// 기준 커밋(바뀐 파일의 옛 글을 읽는다).
    start: String,
}

fn changed_files(root: &std::path::Path, base: &str) -> (String, Vec<String>) {
    let mb = git::out(root, &["merge-base", base, "HEAD"]).unwrap_or_default();
    let start = if mb.trim().is_empty() { base.to_string() } else { mb.trim().to_string() };
    let mut set: BTreeSet<String> = BTreeSet::new();
    set.extend(git::run(root, &["diff", "--name-only", &start]).stdout.lines().map(str::to_string));
    set.extend(git::run(root, &["ls-files", "-o", "--exclude-standard"]).stdout.lines().map(str::to_string));
    set.remove("");
    (start, set.into_iter().collect())
}

/// `Err(까닭)`이면 근거를 만들 수 없다 — 넓히지 않고 멈춘다.
fn classify(repo: &Repo, rules: &Rules, base: &str, o: &Opts) -> Result<Data, String> {
    if !git::is_commit(&repo.root, base) {
        return Err(format!(
            "기준 {base} 이 커밋이 아니다 — 고치기: --base <기준 커밋>을 준다(git fetch 뒤 origin/main 등)"
        ));
    }
    let (start, files) = changed_files(&repo.root, base);
    let existing = model::existing(repo, rules);
    let mut d = Data { order: rules.order.clone(), existing, start: start.clone(), ..Data::default() };
    let mut quiet_ok: Option<BTreeSet<String>> = None; // 주석 판정을 쓸 수 있는 크레이트(처음 쓸 때 셈)
    for f in files {
        if root::classify(repo, &start, o, &mut d, &f)? {
            continue; // 저장소 맨 위 설정 파일(Cargo.toml · Cargo.lock · clippy.toml 등)
        }
        if is_checker(&f) || INSTALL_FILES.contains(&f.as_str()) {
            continue; // 크레이트 시험과 상관없다 — 0 · 0b · 11이 본다(`Side`)
        }
        if f.strip_prefix(measured::DIR).is_some_and(|r| r.starts_with('/')) {
            continue; // 실측 기록(결정 26) — 시험을 고르는 데만 쓰고 시험 결과는 바꾸지 않는다
        }
        if let Some((c, rest)) = repo.split_module(&f) {
            let (c, rest) = (c.as_str(), rest.as_str());
            if !d.existing.iter().any(|e| e == c) {
                d.loose.push(f); // 크레이트가 아닌 곳 · 지운 크레이트 — 읽는 시험만(구조 검사는 늘 돈다)
                continue;
            }
            if o.wip.iter().any(|w| w == c) {
                d.ignored.entry(c.into()).or_insert_with(|| "다른 노드가 작업 중 — 그 모듈의 G2 가 본다".into());
                continue;
            }
            if !o.focus.is_empty() && !o.focus.iter().any(|x| x == c) {
                d.ignored
                    .entry(c.into())
                    .or_insert_with(|| "다른 모듈의 변경 — 그 모듈의 G2 와 push 전 검사가 본다".into());
                continue;
            }
            if !is_web_source(rest) && runtime::quiet(&repo.root, &start, &f, c, &d.existing, &mut quiet_ok) {
                d.quiet.entry(c.into()).or_default().push(f);
                continue;
            }
            if rest == "Cargo.toml" {
                // 크레이트 의존 설정: 그 크레이트(와 기대는 크레이트)가 판이 바뀐 의존을 쓴다.
                d.code.insert(c.into());
                d.deps.insert(c.into());
            } else if !rest.ends_with(".rs") || is_web_source(rest) {
                d.loose.push(f.clone()); // Rust가 아닌 파일 · 화면 소스: 읽는(넣는) 시험만, 화면 검사는 web이 고른다
            } else if rest.starts_with("tests/") {
                if targets::target_of(&repo.root, c, rest).is_some() {
                    d.test.insert(c.into());
                } else {
                    d.loose.push(f.clone()); // 여러 대상이 쓰는 시험 도움 파일 — 쓰는 대상만
                }
            } else {
                d.code.insert(c.into());
            }
            d.files.push(f);
            continue;
        }
        d.loose.push(f); // 크레이트 밖(문서 · 워크플로 · 모르는 파일): 읽는 시험만, 없으면 정적 검사만
    }
    Ok(d)
}

/// 크레이트 밖에서 바뀐 것 중 따로 보는 것(전체 범위여도 본다).
#[derive(Default)]
struct Side {
    /// 바뀐 검사기 파일(0b 검사기 시험).
    checker: Vec<String>,
    /// 설치 스크립트 시험의 입력(설치 스크립트 · 그 시험이 쓰는 검사기 파일)이 바뀜.
    install: bool,
}

fn side_changes(root: &std::path::Path, base: &str) -> Side {
    if !git::is_commit(root, base) {
        return Side::default();
    }
    let files = changed_files(root, base).1;
    let install_in = checker::module_files(root, &["flow", "install_test"]);
    Side {
        install: files.iter().any(|f| INSTALL_FILES.contains(&f.as_str()) || install_in.contains(f)),
        checker: files.into_iter().filter(|f| is_checker(&f)).collect(),
    }
}

/// 기준 ref: 준 것, 없으면 origin/main, 그것도 없으면 HEAD~1.
#[must_use]
pub fn default_base(repo: &Repo, base: Option<&str>) -> String {
    base.map_or_else(
        || if git::is_commit(&repo.root, "origin/main") { "origin/main".into() } else { "HEAD~1".into() },
        str::to_string,
    )
}

/// 멈춤 글의 머리(계획 대신 이것으로 끝난다).
pub const STOP: &str = "멈춤(이어진 근거를 만들 수 없음)";

/// 계획을 세운다. 근거를 만들 수 없으면(`Err`) 넓히지 않고 멈춘다. `--full`(사람이 손으로 부르는 전체 검사)만 전부를 고른다.
pub fn plan(repo: &Repo, o: &Opts) -> Result<Plan, String> {
    let rules = Rules::load(repo)?;
    let base = default_base(repo, o.base.as_deref());
    let why_all = o.full.then(|| "전체 검사(사람이 --full 로 부름)".to_string());
    let data = if o.full {
        let existing = model::existing(repo, &rules);
        let code = existing.iter().cloned().collect();
        Data { code, order: rules.order.clone(), existing, start: base.clone(), ..Data::default() }
    } else {
        classify(repo, &rules, &base, o).map_err(|e| format!("{STOP}: {e}"))?
    };
    let rev = graph::reverse(&repo.root);
    let fwd = graph::forward(&repo.root, &data.existing);
    let (rev, fwd) = match (rev, fwd) {
        (Some(r), Some(f)) => (r, f),
        (r, f) if why_all.is_some() => (
            r.unwrap_or_default(),
            f.unwrap_or_else(|| {
                data.existing.iter().map(|m| (m.clone(), data.existing.iter().cloned().collect())).collect()
            }),
        ),
        _ => {
            return Err(format!(
                "{STOP}: 크레이트 의존 그래프(cargo metadata)를 읽지 못함 — 고치기: cargo metadata 오류를 고친다"
            ));
        }
    };
    let mut p = Plan::default();
    if let Some(w) = &why_all {
        p.notes.push(format!("범위: 전체 — {w}"));
    }
    let side = side_changes(&repo.root, &base);
    let outside = targets::outside_reads(&repo.root, &data.existing, &[".github/"]);
    let tree = fp::work_tree(&repo.root);
    let found = if why_all.is_some() {
        scan::Found::default()
    } else {
        scan::readers(repo, &tree, &data, o).map_err(|e| format!("{STOP}: {e}"))?
    };
    let ctx = Ctx {
        repo,
        o,
        why_all: why_all.as_deref(),
        data: &data,
        rev: &rev,
        fwd: &fwd,
        side: &side,
        outside: &outside,
        found: &found,
    };
    ctx.fill(&mut p);
    let stop = p.get("STOP").to_string();
    if !stop.is_empty() {
        return Err(format!("{STOP}: {stop}"));
    }
    Ok(p)
}

struct Ctx<'a> {
    repo: &'a Repo,
    o: &'a Opts,
    why_all: Option<&'a str>,
    data: &'a Data,
    rev: &'a Graph,
    fwd: &'a Graph,
    /// 크레이트 밖에서 바뀐 검사기 · 설치 스크립트.
    side: &'a Side,
    /// 크레이트 → 그 시험이 읽는 크레이트 밖 파일(지문에만 쓴다 — 고르기는 `found`).
    outside: &'a Graph,
    /// 바뀐 파일을 실제로 읽거나 넣은 코드를 지나간 시험 대상(실측 기록).
    found: &'a scan::Found,
}

impl Ctx<'_> {
    /// 모듈마다 시험을 도는 까닭.
    fn reasons(&self) -> BTreeMap<String, String> {
        let d = self.data;
        let mut why = BTreeMap::new();
        for c in &d.code {
            let own_files = d.files.iter().any(|f| f.starts_with(&format!("{}/", self.repo.module_dir(c))));
            let r = match () {
                () if self.why_all.is_some() => "전체",
                () if d.deps.contains(c) && !own_files => "쓰는 의존이 바뀜(Cargo.toml · Cargo.lock)",
                () => CODE_CHANGED,
            };
            why.insert(c.clone(), r.to_string());
        }
        for c in &d.test {
            why.entry(c.clone()).or_insert_with(|| TEST_ONLY.into());
        }
        let code: Vec<&String> = d.code.iter().collect();
        for c in closure(&code, self.rev) {
            if let std::collections::btree_map::Entry::Vacant(v) = why.entry(c) {
                let c = v.key();
                let src: Vec<&str> =
                    code.iter().filter(|x| closure(&[x.as_str()], self.rev).contains(c)).map(|x| x.as_str()).collect();
                v.insert(format!("{REV_DEP}{})", src.join(", ")));
            }
        }
        for m in self.found.by_target.keys().map(|(m, _)| m) {
            why.entry(m.clone()).or_insert_with(|| READS.into());
        }
        for r in model::Graph::load(self.repo).map(|g| g.risk).unwrap_or_default() {
            if d.existing.contains(&r) && !self.o.wip.contains(&r) && !d.code.contains(&r) {
                let hit: Vec<String> = closure(&[&r], self.fwd).intersection(&d.code).cloned().collect();
                if !hit.is_empty() {
                    why.insert(r, format!("돈 · 안전 — {} 에 기댐(늘 돈다)", hit.join(", ")));
                }
            }
        }
        for f in &self.o.focus {
            why.entry(f.clone()).or_insert_with(|| "이 노드의 모듈".into());
        }
        for w in &self.o.wip {
            why.remove(w);
        }
        why
    }

    fn rust_fp(&self, ids: &mut Ids, tools: &mut Tools, tree: &str, m: &str, refs: &Graph) -> String {
        let mut deps = closure(&[m], self.fwd);
        let manifests: Vec<String> = deps.iter().map(|x| format!("{}/Cargo.toml", self.repo.module_dir(x))).collect();
        deps.extend(refs.get(m).into_iter().flatten().cloned());
        let mut paths: Vec<String> = deps.iter().map(|x| self.repo.module_dir(x)).collect();
        paths.extend(self.outside.get(m).into_iter().flatten().cloned());
        // Cargo.lock은 이 크레이트가 닿는 부분만(lock_of) — 다른 크레이트의 의존 판만 바뀌면 지문이 같다.
        // 루트 Cargo.toml은 공통 설정 + 이 크레이트(와 기대는 크레이트)가 쓰는 공통 의존 항목만(manifest_of).
        // clippy.toml은 clippy 지문에만(fill의 FPC_).
        let whole = ["Cargo.lock", "Cargo.toml", "clippy.toml"];
        paths.extend(fp::ROOT_INPUTS.iter().filter(|s| !whole.contains(*s)).map(|s| (*s).to_string()));
        paths.extend(fp::rust_run());
        let root = &self.repo.root;
        let mut parts = ids.get(root, tree, &paths);
        parts.push(ids.lock_of(root, tree, &self.repo.package(m)));
        parts.push(ids.manifest_of(root, tree, &manifests));
        parts.push(tools.version(root, &["rustc", "-vV"]));
        parts.push(tools.version(root, &["cargo", "-V"]));
        util::digest(&parts)
    }
}

const USAGE: &str = "\
cargo pi affected plan [--full] [--no-cache] [--base <ref>] [--focus a,b] [--wip c,d]   검사 계획
cargo pi affected mods [--base <ref>] [--focus a,b] [--wip c,d]   돌릴 Rust 시험 모듈 한 줄(빈 줄 · 모듈들 — 전부로 넓히지 않음)
cargo pi affected deps <모듈>                기대는 모듈 · 파일을 읽는 모듈
cargo pi affected checker                    자체 시험 도장에 드는 검사기 파일(+)과 0b 검사기 시험만 보는 파일(-)
cargo pi affected tree-fp <경로…>            작업 트리에서 그 경로들의 지문
cargo pi affected record <단위> <지문> [항목…]  통과한 검사 단위를 캐시에 적기
";

/// 쉼표 · 빈칸으로 나눈 목록.
fn split_list(s: &str) -> Vec<String> {
    s.split([',', ' ', '\t', '\n']).filter(|x| !x.is_empty()).map(str::to_string).collect()
}

/// 계획 옵션을 읽는다.
pub fn opts(a: &mut Args) -> Result<Opts, String> {
    let full = a.flag("--full");
    let no_cache = a.flag("--no-cache");
    let base = a.value("--base")?;
    let focus = split_list(&a.value("--focus")?.unwrap_or_default());
    let wip = split_list(&a.value("--wip")?.unwrap_or_default()).into_iter().filter(|w| !focus.contains(w)).collect();
    Ok(Opts { base, focus, wip, full, no_cache })
}

/// 셸 한 낱말로 감싼다(옛 `shlex.quote`와 같음).
#[must_use]
pub fn shell_quote(s: &str) -> String {
    if s.is_empty() {
        return "\'\'".into();
    }
    if s.chars().all(|c| c.is_ascii_alphanumeric() || "@%+=:,./-_".contains(c)) {
        return s.into();
    }
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

/// `cargo pi affected …`.
pub fn run(repo: &Repo, mut a: Args) -> i32 {
    let sub = a.next().unwrap_or_default();
    match cmd(repo, &sub, a) {
        Ok(out) => {
            print!("{out}");
            0
        }
        Err(e) => {
            eprintln!("{e}");
            2
        }
    }
}

fn cmd(repo: &Repo, sub: &str, mut a: Args) -> Result<String, String> {
    match sub {
        "plan" => {
            let o = opts(&mut a)?;
            a.rest()?;
            let p = plan(repo, &o)?;
            let notes = [("NOTES".to_string(), p.notes.join("\n"))];
            Ok(p.vars.iter().chain(notes.iter()).fold(String::new(), |mut out, (k, v)| {
                let _ = writeln!(out, "{k}={}", shell_quote(v));
                out
            }))
        }
        "mods" => {
            let o = Opts { no_cache: true, ..opts(&mut a)? };
            a.rest()?;
            Ok(format!("{}\n", plan(repo, &o)?.get("ALL_TEST_MODS")))
        }
        "checker" => {
            a.rest()?;
            let inside = checker::selftest_files(&repo.root);
            let all = checker::Src::load(&repo.root).all();
            Ok(all.into_iter().fold(String::new(), |mut out, f| {
                let f = format!("{}/{f}", checker::src_dir());
                let _ = writeln!(out, "{} {f}", if inside.contains(&f) { "+" } else { "-" });
                out
            }))
        }
        "deps" => {
            let m = a.next().ok_or(USAGE)?;
            Ok(format!("{}\n", deps(repo, &m)?))
        }
        "tree-fp" => {
            let paths = a.rest()?;
            Ok(format!("{}\n", tree_fp(repo, &paths)))
        }
        "record" => {
            let unit = a.next().ok_or(USAGE)?;
            let f = a.next().ok_or(USAGE)?;
            let mut items = a.rest()?;
            if items.is_empty() {
                items.push("*".into());
            }
            record_checked(repo, &unit, &f, &items)?;
            Ok(String::new())
        }
        _ => Err(USAGE.into()),
    }
}

/// 기대는 모듈 · 파일을 읽는 모듈(자신 빼고). 그래프를 읽지 못하면 멈춘다(`Err`).
pub fn deps(repo: &Repo, m: &str) -> Result<String, String> {
    let rules = Rules::load(repo)?;
    let ex = model::existing(repo, &rules);
    let Some(fwd) = graph::forward(&repo.root, &ex) else {
        return Err(format!("{STOP}: 크레이트 의존 그래프(cargo metadata)를 읽지 못함"));
    };
    let refs = graph::file_refs(&repo.root, &ex);
    let mut set = closure(&[m], &fwd);
    set.extend(refs.get(m).into_iter().flatten().cloned());
    set.remove(m);
    Ok(set.into_iter().collect::<Vec<_>>().join(" "))
}

/// 작업 트리에서 그 경로들(+ 규칙 입력)의 지문.
#[must_use]
pub fn tree_fp(repo: &Repo, paths: &[String]) -> String {
    let tree = fp::work_tree(&repo.root);
    let mut ids = Ids::default();
    let mut parts = ids.get(&repo.root, &tree, paths);
    parts.extend(ids.get(&repo.root, &tree, &fp::rule_inputs(repo)));
    util::digest(&parts)
}

/// (보안 검토 2) 시험이 도는 사이 작업 트리가 바뀌었으면(계획 때의 `PLAN_TREE`와 다르면) 적지 않는다.
pub fn record_checked(repo: &Repo, unit: &str, f: &str, items: &[String]) -> Result<(), String> {
    let planned = std::env::var("PLAN_TREE").unwrap_or_default();
    if !planned.is_empty() && fp::work_tree(&repo.root) != planned {
        eprintln!("캐시에 적지 않음: {unit} — 시험이 도는 사이 작업 트리가 바뀜");
        return Ok(());
    }
    fp::record(repo, unit, f, items)
}

#[cfg(test)]
mod tests {
    use super::{shell_quote, split_list};

    #[test]
    fn quote_like_shlex() {
        assert_eq!(shell_quote(""), "''");
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote("store paper"), "'store paper'");
        assert_eq!(shell_quote("x/y.z-1_@%+=:,"), "x/y.z-1_@%+=:,");
        assert_eq!(shell_quote("it's"), "'it'\"'\"'s'");
        assert_eq!(shell_quote("한"), "'한'");
    }

    #[test]
    fn lists_split_on_comma_and_space() {
        assert_eq!(split_list("a, b,,c"), ["a", "b", "c"]);
    }
}
