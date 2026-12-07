//! G2 기계 검사(옛 `scripts/verify.sh`, pipeline.md 5장). 0으로 끝나야 "끝났다"고 말할 수 있다.
//!
//!   cargo pi verify [--full]          전체
//!   cargo pi verify <모듈>…           그 모듈만(다른 모듈이 아직 red일 때)
//!   cargo pi verify --affected [--base R] [--focus a,b] [--wip c,d]   영향 범위만
//!   --no-cache                        통과 캐시를 쓰지 않는다
//!
//! 계획은 `affected::plan`을 구조체로 받는다(옛 `eval`한 셸 대입문 대신, cli.md 2장).

pub mod statics;
pub mod web;

use crate::check::cargo_tests;
use std::cell::Cell;
use std::time::Instant;

use crate::core::Repo;
use crate::core::args::Args;
use crate::core::proc::{Cmd, Output, tail};
use crate::core::util;
use crate::flow::affected::{self, Plan, fp};
use crate::model::{self, Graph, package};

/// 검사 하나하나의 결과를 찍고 실패를 모은다.
pub struct Run<'a> {
    pub repo: &'a Repo,
    pub fail: bool,
    /// 계획 때의 작업 트리 — 기록할 때 같은지 본다(보안 검토 2).
    pub plan_tree: String,
    /// 앞 줄을 찍은 때 — 줄마다 그 사이에 걸린 시간을 붙인다.
    pub mark: Cell<Instant>,
}

impl Run<'_> {
    /// 앞 줄 뒤로 걸린 시간(0.1초가 안 되면 빈 글 — 캐시 줄은 시간을 붙이지 않는다).
    fn lap(&self) -> String {
        let d = self.mark.replace(Instant::now()).elapsed();
        if d.as_millis() < 100 { String::new() } else { format!(" ({})", util::took(d)) }
    }

    /// 시간을 재지 않은 일(다른 곳이 찍은 줄)이 끝났다 — 다음 줄의 시간을 여기서부터 잰다.
    pub fn reset_lap(&self) {
        self.mark.set(Instant::now());
    }

    pub fn ok(&self, s: &str) {
        println!("✓ {s}{}", self.lap());
    }

    pub fn bad(&mut self, s: &str) {
        println!("✗ {s}{}", self.lap());
        self.fail = true;
    }

    /// 명령을 돌려 ✓ · ✗를 찍는다. 실패면 출력 끝 60줄을 함께.
    pub fn run(&mut self, name: &str, cmd: &Cmd) -> bool {
        self.run_fix(name, None, cmd)
    }

    pub fn run_fix(&mut self, name: &str, fix: Option<&str>, cmd: &Cmd) -> bool {
        let o = cmd.run_merged();
        self.show(name, fix, &o)
    }

    /// 이미 돌린 결과를 ✓ · ✗로 찍는다.
    pub fn show(&mut self, name: &str, fix: Option<&str>, o: &Output) -> bool {
        if o.ok() {
            self.ok(name);
            return true;
        }
        match fix {
            Some(f) => self.bad(&format!("{name} — 고치기: {f}")),
            None => self.bad(name),
        }
        println!("{}", tail(o.combined().trim_end_matches('\n'), 60));
        false
    }

    /// 통과한 검사 단위를 캐시에 적는다(실패는 적지 않는다).
    pub fn rec(&self, unit: &str, f: &str, items: &[String]) {
        if !self.plan_tree.is_empty() && fp::work_tree(&self.repo.root) != self.plan_tree {
            return;
        }
        let items = if items.is_empty() { vec!["*".to_string()] } else { items.to_vec() };
        let _ = fp::record(self.repo, unit, f, &items);
    }

    pub fn cargo(&self) -> Cmd {
        Cmd::new("cargo").cwd(&self.repo.root)
    }
}

fn inter(a: &str, picks: &[String]) -> String {
    a.split_whitespace().filter(|x| picks.iter().any(|p| p == x)).collect::<Vec<_>>().join(" ")
}

fn set(p: &mut Plan, k: &str, v: &str) {
    match p.vars.iter_mut().find(|(n, _)| n == k) {
        Some(e) => e.1 = v.to_string(),
        None => p.vars.push((k.to_string(), v.to_string())),
    }
}

/// `cargo pi verify …`.
pub fn run(repo: &Repo, mut a: Args) -> i32 {
    match go(repo, &mut a) {
        Ok(code) => code,
        Err((code, e)) => {
            println!("{e}");
            code
        }
    }
}

fn go(repo: &Repo, a: &mut Args) -> Result<i32, (i32, String)> {
    let bad_arg = |e: String| (2, e);
    let affected_mode = a.flag("--affected");
    let _ = a.flag("--full");
    let mut o = affected::opts(a).map_err(bad_arg)?;
    let picks = std::mem::take(a).rest().map_err(|e| (2, e))?;
    let rules = Graph::load(repo).map_err(bad_arg)?;
    for m in &picks {
        if !rules.order.contains(m) {
            return Err((2, format!("모르는 모듈: {m}")));
        }
    }
    o.full = !affected_mode;
    let mut p = affected::plan(repo, &o).map_err(|e| (2, format!("✗ 범위 계산 실패: {e}")))?;
    let t0 = Instant::now();
    let mut r = Run { repo, fail: false, plan_tree: fp::work_tree(&repo.root), mark: Cell::new(t0) };
    header(&mut p, &picks);
    r.reset_lap();
    selftest_check(&mut r);
    rust_checks(&mut r, &p, &picks);
    for m in p.list("WEB_MODS") {
        web::module(&mut r, &p, &m);
    }
    let statics = p.list("STATIC_MODS");
    statics::locked(&mut r, &statics);
    statics::origins(&mut r, &statics);
    statics::arch(&mut r, &picks);
    statics::secrets(&mut r);
    statics::outside(&mut r, &statics);
    statics::off(&mut r, &picks);
    statics::deny(&mut r);
    statics::install(&mut r, &p);
    println!();
    println!("{} (모두 {})", if r.fail { "G2 실패" } else { "G2 통과" }, util::took(t0.elapsed()));
    Ok(i32::from(r.fail))
}

/// 범위 머리말(옛 verify.sh와 같은 글).
fn header(p: &mut Plan, picks: &[String]) {
    let notes = p.notes.clone();
    if !picks.is_empty() {
        let tm = inter(p.get("TEST_MODS"), picks);
        let cm = inter(p.get("CLIPPY_MODS"), picks);
        let wm = inter(p.get("WEB_MODS"), picks);
        let joined = picks.join(" ");
        for (k, v) in [
            ("TEST_MODS", tm.as_str()),
            ("CLIPPY_MODS", cm.as_str()),
            ("ALL_TEST_MODS", joined.as_str()),
            ("STATIC_MODS", joined.as_str()),
            ("WEB_MODS", wm.as_str()),
            ("INSTALL", "none"),
            ("FMT", "run"),
        ] {
            set(p, k, v);
        }
        println!("범위: {joined}");
        let alt: Vec<String> = picks.iter().map(|m| regex::escape(m)).collect();
        if let Ok(rx) = regex::Regex::new(&format!("^캐시: .* ({})( |:|$)", alt.join("|"))) {
            for n in notes.iter().filter(|n| rx.is_match(n)) {
                println!("{n}");
            }
        }
    } else if p.get("MODE") == "affected" {
        let busy = p.list("WEB_MODS").iter().any(|m| {
            [format!("VITEST_{m}"), format!("BUILD_{m}"), format!("E2E_{m}")]
                .iter()
                .any(|k| matches!(p.get(k), "run" | "all" | "related" | "tests" | "specs" | "done"))
        });
        if p.get("ALL_TEST_MODS").is_empty() && !busy {
            println!("범위: 바뀐 코드 없음 (영향 범위) — 시험은 돌 것이 없고, 정적 검사만 돈다");
        } else {
            let a = p.get("ALL_TEST_MODS");
            println!("영향 범위: {}", if a.is_empty() { "(Rust 시험 없음)" } else { a });
        }
        println!("{}", notes.join("\n"));
    } else {
        println!("범위: 전체");
        for n in notes.iter().filter(|n| !n.starts_with("  ")) {
            println!("{n}");
        }
    }
}

/// 검사기 자체 시험이 지금 규칙으로 통과한 도장이 있는가(`cargo pi selftest`가 남긴 것).
/// 자체 시험 안에서 부르면(`PI_SELFTEST=1`) 도장을 보지 않는다.
#[must_use]
pub fn selftest_stamped(repo: &Repo) -> bool {
    if std::env::var("PI_SELFTEST").is_ok_and(|v| v == "1") {
        return true;
    }
    let now = crate::flow::selftest::rules_hash(repo);
    crate::core::util::read(&repo.state("selftest.ok")).unwrap_or_default().trim() == now
}

/// 검사기 자체 시험이 지금 규칙으로 통과했는가(`cargo pi selftest`가 남긴 도장).
fn selftest_check(r: &mut Run<'_>) {
    if std::env::var("PI_SELFTEST").is_ok_and(|v| v == "1") {
        return;
    }
    if selftest_stamped(r.repo) {
        r.ok("0 검사기 자체 시험 (지금 규칙으로 통과함)");
    } else {
        r.bad("0 검사기 자체 시험이 없거나 낡았다 — 고치기: cargo pi selftest 를 돌려 통과시킨다");
    }
    let hooks = crate::core::git::out(&r.repo.root, &["config", "core.hooksPath"]).unwrap_or_default();
    if std::env::var("CI").unwrap_or_default().is_empty() && hooks.trim() != ".githooks" {
        println!("- 참고: pre-push 관문이 꺼져 있다 — 켜기: git config core.hooksPath .githooks");
    }
}

/// 시험 코드 clippy 인자(시험에서는 unwrap · expect · panic · 문서 없음을 허락한다).
const TEST_LINTS: [&str; 11] = [
    "--",
    "-D",
    "warnings",
    "-A",
    "clippy::unwrap_used",
    "-A",
    "clippy::expect_used",
    "-A",
    "clippy::panic",
    "-A",
    "missing_docs",
];

fn pkgs(mods: &[String]) -> Vec<String> {
    mods.iter().flat_map(|m| ["-p".to_string(), package(m)]).collect()
}

/// 1 모양 · 2 clippy · 3 테스트.
fn rust_checks(r: &mut Run<'_>, p: &Plan, picks: &[String]) {
    if !picks.is_empty() {
        let c = r.cargo().arg("fmt").args(pkgs(picks)).arg("--check");
        r.run("1 모양 (cargo fmt)", &c);
    } else if p.get("FMT") == "done" {
        r.ok("1 모양 (cargo fmt) — 캐시");
    } else if r.run("1 모양 (cargo fmt)", &r.cargo().args(["fmt", "--all", "--check"])) {
        r.rec("fmt", p.get("FP_FMT"), &[]);
    }
    let clippy = p.list("CLIPPY_MODS");
    let all = p.get("ALL_TEST_MODS");
    if !clippy.is_empty() {
        // 시험만 바뀐 모듈(대상을 고른 모듈)은 코드가 그대로라 2a를 건너뛰고 2b도 그 대상만 본다.
        let (picked, whole): (Vec<String>, Vec<String>) =
            clippy.iter().cloned().partition(|m| !p.list(&format!("TARGETS_{m}")).is_empty());
        let mut ok = true;
        if !whole.is_empty() {
            let a = r.cargo().arg("clippy").args(pkgs(&whole)).args(["--lib", "--bins", "--", "-D", "warnings"]);
            let b = r.cargo().arg("clippy").args(pkgs(&whole)).arg("--tests").args(TEST_LINTS);
            ok = r.run("2a clippy (실행 코드, 엄격)", &a) && r.run("2b clippy (테스트)", &b);
        }
        for m in &picked {
            if !ok {
                break;
            }
            let t = p.list(&format!("TARGETS_{m}"));
            let c = r
                .cargo()
                .arg("clippy")
                .args(pkgs(std::slice::from_ref(m)))
                .args(t.iter().flat_map(|x| ["--test".to_string(), x.clone()]))
                .args(TEST_LINTS);
            ok = r.run(&format!("2b clippy (바뀐 시험 {}개만): {m}", t.len()), &c);
        }
        if ok {
            for m in &clippy {
                r.rec(&format!("clippy:{m}"), p.get(&format!("FP_{m}")), &[]);
            }
        }
    } else if !all.is_empty() {
        r.ok(&format!("2 clippy — 캐시 ({all})"));
    } else {
        println!("건너뜀: 2 clippy — 까닭(영향 없음: Rust 코드가 안 바뀜)");
    }
    let tests = p.list("TEST_MODS");
    if !tests.is_empty() {
        let mods: Vec<(String, Vec<String>)> =
            tests.iter().map(|m| (m.clone(), p.list(&format!("TARGETS_{m}")))).collect();
        let (ok, passed) = cargo_tests::run_mods(r.repo, &mods);
        r.reset_lap();
        if !ok {
            r.fail = true;
        }
        for m in passed {
            r.rec(&format!("test:{m}"), p.get(&format!("FP_{m}")), &[]);
        }
    } else if !all.is_empty() {
        r.ok(&format!("3 테스트 — 캐시 ({all})"));
    } else {
        println!("건너뜀: 3 테스트 — 까닭(영향 없음: Rust 코드가 안 바뀜)");
    }
}

/// 모듈 → 시험 폴더.
#[must_use]
pub fn test_dir(m: &str) -> String {
    format!("{}/tests", model::module_dir(m))
}

#[cfg(test)]
mod tests {
    use super::inter;

    #[test]
    fn word_lists() {
        assert_eq!(inter("a b c", &["c".into(), "a".into()]), "a c");
    }
}
