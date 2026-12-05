//! 영향 범위 자동 선택 (QMIT 결정 6 · 2026-11-28 영향 시험). docs/dev/pipeline.md 5장. 옛 scripts/affected.py.
//!
//! ```text
//! cargo xtask affected [--base <ref>]          돌릴 Rust 시험 모듈을 한 줄로 (ALL · 빈 줄 · 모듈들)
//! cargo xtask affected --plan [--full] [--no-cache] [--base <ref>] [--focus a,b] [--wip c,d]
//!                                              verify 가 읽는 계획(셸 대입문)
//! cargo xtask affected --record <단위> <지문> [항목…]   통과한 검사 단위를 .pipeline/cache/passed.json 에 적는다
//! cargo xtask affected --deps <모듈>            그 모듈이 기대거나 파일을 읽는 모듈들
//! cargo xtask affected --tree-fp <경로…>        작업 트리(커밋 안 된 것 포함)에서 그 경로들의 지문
//! ```
//!
//! 기준(기본 origin/main, 없으면 HEAD~1)과 작업 트리의 차이로 고른다. 판정 · 출력 · 캐시 파일은 옛것과 같다.

use std::path::Path;

pub mod cache;
pub mod graph;
pub mod ojson;
pub mod plan;
pub mod sys;
pub mod web;

use graph::{Class, classify, closure, existing_modules, file_refs, forward_graph};
use sys::Ctx;

/// 모듈 차례(옛 scripts/lib.sh 의 `ALL_MODULES`). 새 모듈은 여기와 graph.toml 에 더한다.
pub const MODULE_ORDER: [&str; 20] = [
    "store",
    "secrets",
    "ai",
    "market",
    "paper",
    "gate",
    "server",
    "template",
    "rules",
    "approval",
    "exec",
    "data",
    "trigger",
    "agent",
    "journal",
    "knowledge",
    "backup",
    "office",
    "notify",
    "channel",
];
/// 바뀌면 전체를 도는 곳(앞부분이 같으면).
pub const ALL_PREFIXES: [&str; 10] = [
    "Cargo.toml",
    "clippy.toml",
    "scripts/",
    "xtask/",
    ".github/",
    ".cargo/",
    "docs/dev/architecture.toml",
    "docs/dev/graph.toml",
    "rust-toolchain",
    "deny.toml",
];
/// 코드 검사와 상관없는 곳.
pub const NO_CODE_PREFIXES: [&str; 3] = ["docs/", ".githooks/", ".pipeline/"];
/// 코드 검사와 상관없는 파일.
pub const NO_CODE_FILES: [&str; 2] = [".gitignore", "LICENSE"];
/// 돈 · 안전 크레이트(모듈 이름). 이것이나 이것이 기대는 크레이트의 코드가 바뀌면 이 크레이트의 시험은 늘 돈다.
pub const RISK: [&str; 7] = [
    "store", "rules", "approval", "exec", "paper", "gate", "secrets",
];
/// Rust 시험 단위의 지문에 넣는 루트 파일(있는 것만).
pub const ROOT_INPUTS: [&str; 6] = [
    "Cargo.toml",
    "Cargo.lock",
    "clippy.toml",
    "rust-toolchain",
    "rust-toolchain.toml",
    ".cargo",
];
/// 모든 지문에 넣는 규칙 · 검사 파일.
pub const RULE_INPUTS: [&str; 5] = [
    "scripts",
    "xtask",
    "docs/dev/architecture.toml",
    "docs/dev/graph.toml",
    "deny.toml",
];

fn rule_inputs() -> Vec<String> {
    RULE_INPUTS.iter().map(|s| s.to_string()).collect()
}

/// 한 번 돈 결과: 끝 코드, 표준 출력, 표준 오류(각각 LF 로 끝나는 줄들).
#[derive(Debug, Default)]
pub struct Report {
    /// 끝 코드.
    pub code: i32,
    /// 표준 출력.
    pub out: String,
    /// 표준 오류.
    pub err: String,
}

impl Report {
    fn line(&mut self, s: &str) {
        self.out.push_str(s);
        self.out.push('\n');
    }
}

const USAGE: &str =
    "쓰는 법: affected.py [--plan] [--full] [--no-cache] [--base <ref>] [--focus a,b] [--wip c,d]";

/// 명령 입구. 종료 코드를 돌려준다.
pub fn main(args: &[String]) -> i32 {
    let r = run_in(&crate::common::root(), args);
    if !r.out.is_empty() {
        crate::common::say(r.out.strip_suffix('\n').unwrap_or(&r.out));
    }
    if !r.err.is_empty() {
        crate::common::say_err(r.err.strip_suffix('\n').unwrap_or(&r.err));
    }
    r.code
}

/// 작업 트리(커밋 안 된 것 포함)를 git 트리 id 로(verify 가 계획 때 적어 두는 PLAN_TREE). 못 하면 빈 글.
pub fn work_tree(root: &Path) -> String {
    Ctx::new(root).work_tree()
}

/// 작업 트리에서 그 경로들(과 규칙 파일)의 지문(pipeline 의 G2 지문).
pub fn tree_fp(root: &Path, paths: &[String]) -> String {
    Ctx::new(root).tree_fp(paths)
}

/// 뿌리 `root` 에서 명령을 돌린다(출력은 돌려준다). 계획 때의 작업 트리는 환경 변수 PLAN_TREE 에서 읽는다.
pub fn run_in(root: &Path, args: &[String]) -> Report {
    run_with(root, args, &std::env::var("PLAN_TREE").unwrap_or_default())
}

/// `run_in` 과 같되 계획 때의 작업 트리(`--record` 가 견주는 PLAN_TREE, 빈 글이면 보지 않음)를 직접 준다.
pub fn run_with(root: &Path, args: &[String], plan_tree: &str) -> Report {
    let mut r = Report::default();
    let mut ctx = Ctx::new(root);
    if let Err(e) = dispatch(&mut ctx, args, plan_tree, &mut r) {
        r.err.push_str(&format!("영향 범위 계산 실패: {e}\n"));
        r.code = 1;
    }
    r
}

fn dispatch(ctx: &mut Ctx, args: &[String], planned: &str, r: &mut Report) -> Result<(), String> {
    let first = args.first().map(String::as_str);
    if first == Some("--record") && args.len() >= 3 {
        // (보안 검토 2) 시험이 도는 사이 작업 트리가 바뀌었으면(계획 때의 PLAN_TREE 와 다르면) 적지 않는다.
        if !planned.is_empty() && ctx.work_tree() != planned {
            r.err.push_str(&format!(
                "캐시에 적지 않음: {} — 시험이 도는 사이 작업 트리가 바뀜\n",
                args[1]
            ));
            return Ok(());
        }
        let items: Vec<String> = if args.len() > 3 {
            args[3..].to_vec()
        } else {
            vec!["*".to_string()]
        };
        return cache::record(ctx, &args[1], &args[2], &items);
    }
    if first == Some("--deps") && args.len() == 2 {
        let ex = existing_modules(&ctx.root)?;
        let Some(fwd) = forward_graph(&ctx.root, &ex) else {
            r.line("ALL");
            return Ok(());
        };
        let refs = file_refs(&ctx.root, &ex);
        let mut deps = closure([&args[1]], &fwd);
        deps.extend(refs.get(&args[1]).into_iter().flatten().cloned());
        deps.remove(&args[1]);
        r.line(&deps.into_iter().collect::<Vec<_>>().join(" "));
        return Ok(());
    }
    if first == Some("--tree-fp") {
        let fp = ctx.tree_fp(&args[1..]);
        r.line(&fp);
        return Ok(());
    }
    scope(ctx, args, r)
}

fn split_list(s: &str) -> Vec<String> {
    s.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|x| !x.is_empty())
        .map(String::from)
        .collect()
}

fn scope(ctx: &mut Ctx, args: &[String], r: &mut Report) -> Result<(), String> {
    let flags = ["--plan", "--full", "--no-cache"];
    let has = |f: &str| args.iter().any(|a| a == f);
    let mut rest = args.iter().filter(|a| !flags.contains(&a.as_str()));
    ctx.no_cache = has("--no-cache");
    let (mut base, mut focus, mut wip) = (None, String::new(), String::new());
    while let Some(k) = rest.next() {
        let known = matches!(k.as_str(), "--base" | "--focus" | "--wip");
        let (true, Some(v)) = (known, rest.next()) else {
            r.err.push_str(&format!("{USAGE}\n"));
            r.code = 2;
            return Ok(());
        };
        match k.as_str() {
            "--base" => base = Some(v.clone()),
            "--focus" => focus = v.clone(),
            _ => wip = v.clone(),
        }
    }
    let base = match base {
        Some(b) if !b.is_empty() => b,
        _ if ctx.ok_commit("origin/main") => "origin/main".to_string(),
        _ => "HEAD~1".to_string(),
    };
    let focus = split_list(&focus);
    let wip: Vec<String> = split_list(&wip)
        .into_iter()
        .filter(|x| !focus.contains(x))
        .collect();
    if !has("--plan") {
        // 옛 쓰임: 돌릴 Rust 시험 모듈 한 줄(캐시는 보지 않는다)
        ctx.no_cache = true;
        if let Class::All(_) = classify(ctx, &base, &focus, &wip)? {
            r.line("ALL");
            return Ok(());
        }
        let (p, _) = plan::plan(ctx, &base, &focus, &wip, false)?;
        r.line(p.get("ALL_TEST_MODS").unwrap_or(""));
        return Ok(());
    }
    let (p, notes) = plan::plan(ctx, &base, &focus, &wip, has("--full"))?;
    for (k, v) in &p.0 {
        r.line(&format!("{k}={}", quote(v)));
    }
    r.line(&format!("NOTES={}", quote(&notes.join("\n"))));
    Ok(())
}

/// 파이썬 `shlex.quote` 와 같다.
pub fn quote(s: &str) -> String {
    if s.is_empty() {
        return "''".to_string();
    }
    let safe = s
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c));
    if safe {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\"'\"'"))
    }
}
