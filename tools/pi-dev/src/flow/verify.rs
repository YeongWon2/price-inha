//! G2 기계 검사(옛 `scripts/verify.sh`, pipeline.md 5장). 0으로 끝나야 "끝났다"고 말할 수 있다.
//!
//!   cargo pi verify [--full]          전체
//!   cargo pi verify <모듈>…           그 모듈만(다른 모듈이 아직 red일 때)
//!   cargo pi verify --affected [--base R] [--focus a,b] [--wip c,d]   영향 범위만
//!   --no-cache                        통과 캐시를 쓰지 않는다
//!   --light                           가볍게: 모양 · tsc · 린트 · 규칙만(보통 가지 push 전 관문). clippy · 시험 · 화면 빌드 ·
//!                                     e2e · 저장소 검사 · cargo-deny · 자체 시험 도장은 무거운 가지 push · 배포 전 관문이 본다
//!
//! 계획은 `affected::plan`을 구조체로 받는다(옛 `eval`한 셸 대입문 대신, cli.md 2장).

pub mod rerun;
pub mod rust;
pub mod statics;
pub mod web;

use std::cell::Cell;
use std::time::Instant;

use crate::core::Repo;
use crate::core::args::Args;
use crate::core::proc::{Cmd, Output, tail};
use crate::core::util;
use crate::flow::affected::{self, Plan, fp};
use crate::model::Graph;

/// 검사 하나하나의 결과를 찍고 실패를 모은다.
pub struct Run<'a> {
    pub repo: &'a Repo,
    pub fail: bool,
    /// 계획 때의 작업 트리 — 기록할 때 같은지 본다(보안 검토 2).
    pub plan_tree: String,
    /// 앞 줄을 찍은 때 — 줄마다 그 사이에 걸린 시간을 붙인다.
    pub mark: Cell<Instant>,
    /// 가벼운 검사(`--light`, 보통 가지 push 전 관문): clippy · 시험 · 빌드 · e2e처럼 오래 걸리는 단계를 건너뛴다.
    pub light: bool,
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

    /// 가벼운 검사에서 건너뛴 단계를 밝힌다.
    pub fn skip_light(&self, what: &str) {
        println!("건너뜀: {what} — 까닭(가벼운 검사: 무거운 가지 push · 배포 전 관문이 돌린다)");
        self.reset_lap();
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
    let light = a.flag("--light");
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
    // 한 번에 하나(결정 18): 범위 · 캐시를 보기 전에 잠가, 기다린 검사는 앞 검사가 남긴 통과 캐시를 쓴다.
    let (key, label) = match (affected_mode, picks.is_empty()) {
        (true, _) if light => ("affected-light", "가벼운 검사(영향 범위)"),
        (true, _) => ("affected", "G2 검사(영향 범위)"),
        (false, true) => ("full", "G2 검사(전체)"),
        (false, false) => ("modules", "G2 검사(모듈)"),
    };
    let turn = crate::flow::heavy::begin(repo, key, label);
    crate::flow::sweep::before(repo);
    let mut p = match affected::plan(repo, &o) {
        Ok(p) => p,
        // 가벼운 검사는 시험을 돌리지 않아 시험 대상 고르기가 막혀도 상관없다 — 정적 검사를 전부 돈다(캐시는 쓴다).
        Err(e) if light && affected_mode => {
            println!("- 영향 범위를 정하지 못했다({e})");
            println!("  가벼운 검사는 시험을 돌리지 않으니 정적 검사(fmt · tsc · 린트 · 규칙)를 전부 돈다");
            o.full = true;
            affected::plan(repo, &o).map_err(|e| (2, format!("✗ 범위 계산 실패: {e}")))?
        }
        Err(e) => return Err((2, format!("✗ 범위 계산 실패: {e}"))),
    };
    let t0 = Instant::now();
    let mut r = Run { repo, fail: false, plan_tree: fp::work_tree(&repo.root), mark: Cell::new(t0), light };
    header(&mut p, &picks);
    r.reset_lap();
    selftest_check(&mut r);
    pidev_unit(&mut r, &p);
    rust::checks(&mut r, &p, &picks);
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
    if light {
        r.skip_light("10 공급망 (cargo-deny) · 저장소 검사");
    } else {
        statics::deny(&mut r);
        statics::repo_checks(&mut r, &p);
    }
    println!();
    let name = if light { "가벼운 검사" } else { "G2" };
    println!("{name} {} (모두 {})", if r.fail { "실패" } else { "통과" }, util::took(t0.elapsed()));
    turn.finish();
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
            ("PIDEV", "none"),
            ("FMT", "run"),
        ] {
            set(p, k, v);
        }
        // 모듈을 골라 부르면 저장소 검사(`[[check]]`)는 돌지 않는다.
        let checks: Vec<String> = p.vars.iter().map(|(k, _)| k.clone()).filter(|k| k.starts_with("CHECK_")).collect();
        for k in checks {
            set(p, &k, "none");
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
    if r.light {
        r.skip_light("0 검사기 자체 시험 도장");
        return;
    }
    if selftest_stamped(r.repo) {
        r.ok("0 검사기 자체 시험 (지금 규칙으로 통과함)");
    } else {
        r.bad("0 검사기 자체 시험이 없거나 낡았다 — 고치기: cargo pi selftest 를 돌려 통과시킨다");
    }
    let hooks = crate::core::git::out(&r.repo.root, &["config", "core.hooksPath"]).unwrap_or_default();
    if std::env::var("CI").unwrap_or_default().is_empty() && hooks.trim() != ".githooks" {
        println!("- 참고: 커밋 · push 전 관문이 꺼져 있다 — 켜기: git config core.hooksPath .githooks");
    }
}

/// 0b 검사기 시험: 검사기 파일이 바뀌었으면 검사기의 단위 시험(`cargo test`)을 돌린다.
/// 긴 통합 자체 시험은 끈다(`PI_SELFTEST=0`) — 그것은 0번 도장(자체 시험이 쓰는 파일이 바뀌었을 때만)이 본다.
fn pidev_unit(r: &mut Run<'_>, p: &Plan) {
    if std::env::var("PI_SELFTEST").is_ok_and(|v| v == "1") {
        return;
    }
    if r.light && p.get("PIDEV") == "run" {
        r.skip_light("0b 검사기 시험");
        return;
    }
    match p.get("PIDEV") {
        "run" => {
            let c = r
                .cargo()
                .args(["test", "-q", "--manifest-path", &crate::core::kit("Cargo.toml")])
                .env("PI_SELFTEST", "0");
            if r.run_fix("0b 검사기 시험 (검사기 파일이 바뀜)", Some("아래 실패한 검사기 시험을 본다"), &c)
            {
                r.rec("pidev", p.get("FP_PIDEV"), &[]);
            }
        }
        "done" => r.ok("0b 검사기 시험 — 캐시"),
        _ => {}
    }
}

/// 모듈 → 시험 폴더.
#[must_use]
pub fn test_dir(repo: &Repo, m: &str) -> String {
    format!("{}/tests", repo.module_dir(m))
}

#[cfg(test)]
mod tests {
    use super::inter;

    #[test]
    fn word_lists() {
        assert_eq!(inter("a b c", &["c".into(), "a".into()]), "a c");
    }
}
