//! G2 기계 검사(옛 `scripts/verify.sh` + `scripts/lib.sh`). 0으로 끝나야 "끝났다"고 말할 수 있다.
//! `docs/dev/pipeline.md` 5장.
//!
//! ```text
//! cargo xtask verify [--full]     전체
//! cargo xtask verify <모듈>...    그 모듈만 (다른 모듈이 아직 red일 때)
//! cargo xtask verify --affected [--base <ref>] [--focus a,b] [--wip c,d]
//!     영향 범위만(`affected --plan`): 바뀐 크레이트 · 기대는 크레이트 · 돈 · 안전 크레이트의 시험, 바뀐 화면의 시험.
//!     빠른 정적 검사는 늘 모든 모듈에 돈다. --focus: 이 노드의 모듈. --wip: 다른 노드가 작업 중인 모듈(빼고 돈다).
//! --no-cache  캐시(.pipeline/cache)를 쓰지 않는다.
//! ```
//! 끝 코드: 0 통과 · 1 실패 · 2 쓰는 법이 틀림 · 범위 계산 실패.

pub mod checks;
pub mod plan;
pub mod report;
pub mod selfcheck;
pub mod shared;
pub mod sys;
pub mod web;

use std::path::Path;

use regex::Regex;

use crate::common::{say, say_err};
use plan::{Plan, words};
use report::Report;
use shared::{is_module, module_dirs_of, pkgs_of};
use sys::{capture, cmd, strs, sub};

/// 캐시에 통과를 적는 함수(단위, 지문, 항목들).
pub type Rec<'a> = &'a dyn Fn(&str, &str, &[String]);

/// 명령줄에서 읽은 것.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// `--affected`.
    pub affected: bool,
    /// `--no-cache`.
    pub no_cache: bool,
    /// `--base` · `--focus` · `--wip` 와 값(순서 그대로).
    pub aff: Vec<String>,
    /// 고른 모듈.
    pub picks: Vec<String>,
}

/// 명령줄을 읽는다. 틀리면 알릴 말.
pub fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut i = 0;
    while i < args.len() {
        let x = args[i].as_str();
        match x {
            "--full" => {}
            "--no-cache" => a.no_cache = true,
            "--affected" => a.affected = true,
            "--base" | "--focus" | "--wip" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(format!("{x} 에는 값이 필요하다"));
                };
                a.aff.push(x.to_string());
                a.aff.push(v.clone());
                i += 1;
            }
            _ if x.starts_with('-') => return Err(format!("모르는 선택: {x}")),
            _ if !is_module(x) => return Err(format!("모르는 모듈: {x}")),
            _ => a.picks.push(x.to_string()),
        }
        i += 1;
    }
    Ok(a)
}

/// 명령 입구. 종료 코드를 돌려준다.
pub fn main(args: &[String]) -> i32 {
    match parse_args(args) {
        Ok(a) => run(&crate::common::root(), &a),
        Err(e) => {
            if e.starts_with("모르는 모듈") {
                say_err(&e);
            } else {
                say(&e);
            }
            2
        }
    }
}

/// 계획(`affected --plan`)을 받는다. 못 받으면 `None`.
fn make_plan(root: &Path, a: &Args) -> Option<Plan> {
    let mut args = strs(&["--plan"]);
    if !a.affected {
        args.push("--full".into());
    }
    if a.no_cache {
        args.push("--no-cache".into());
    }
    if a.affected {
        args.extend(a.aff.iter().cloned());
    }
    let mut c = sub(root, "affected", &args);
    c.stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::inherit());
    let out = c.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    Some(Plan::parse(&text))
}

fn inter(list: &[String], picks: &[String]) -> Vec<String> {
    list.iter().filter(|x| picks.contains(x)).cloned().collect()
}

/// 검사 전체. 끝 코드(0 · 1 · 2).
pub fn run(root: &Path, a: &Args) -> i32 {
    let Some(mut p) = make_plan(root, a) else {
        say(if a.affected {
            "✗ 영향 범위 계산 실패"
        } else {
            "✗ 범위 계산 실패"
        });
        return 2;
    };
    // (보안 검토 2) 계획 때의 작업 트리 — 캐시에 적을 때 같은지 본다(affected --record).
    let plan_tree = sys::work_tree(root);
    header(&mut p, &a.picks);
    let rec = |unit: &str, fp: &str, items: &[String]| {
        let mut args = strs(&["--record", unit, fp]);
        args.extend_from_slice(items);
        let mut c = sub(root, "affected", &args);
        c.env("PLAN_TREE", &plan_tree);
        let _ = capture(c);
    };
    let mut r = Report::default();
    selfcheck::selftest(&mut r, root);
    rust_steps(&mut r, root, &p, &a.picks, &rec);
    web::web_steps(&mut r, root, &p, &rec);
    static_steps(&mut r, root, &p, &a.picks);
    install_step(&mut r, root, &p, &rec);
    say("");
    say(if r.failed { "G2 실패" } else { "G2 통과" });
    i32::from(r.failed)
}

/// 범위 머리말. 모듈을 골랐으면 계획을 그 모듈로 좁힌다.
fn header(p: &mut Plan, picks: &[String]) {
    let notes = p.get("NOTES");
    let lines: Vec<&str> = notes.split('\n').collect();
    if !picks.is_empty() {
        for k in ["TEST_MODS", "CLIPPY_MODS", "WEB_MODS"] {
            let v = inter(&p.list(k), picks).join(" ");
            p.set(k, &v);
        }
        p.set("ALL_TEST_MODS", &picks.join(" "));
        p.set("STATIC_MODS", &picks.join(" "));
        p.set("INSTALL", "none");
        p.set("FMT", "run");
        say(&format!("범위: {}", picks.join(" ")));
        let pat = format!(r"^캐시: .* ({})( |:|$)", picks.join("|"));
        if let Ok(rx) = Regex::new(&pat) {
            lines.iter().filter(|l| rx.is_match(l)).for_each(|l| say(l));
        }
    } else if p.get("MODE") == "affected" {
        let webrun: String = p
            .list("WEB_MODS")
            .iter()
            .map(|m| {
                let g = |k: &str| p.get(&format!("{k}_{m}"));
                format!("{} {} {} ", g("VITEST"), g("BUILD"), g("E2E"))
            })
            .collect();
        let any_web = ["run", "all", "related", "tests", "specs", "done"]
            .iter()
            .any(|k| webrun.contains(k));
        let all = p.get("ALL_TEST_MODS");
        if all.is_empty() && !any_web {
            say("범위: 바뀐 코드 없음 (영향 범위) — 시험은 돌 것이 없고, 정적 검사만 돈다");
        } else if all.is_empty() {
            say("영향 범위: (Rust 시험 없음)");
        } else {
            say(&format!("영향 범위: {all}"));
        }
        say(&notes);
    } else {
        say("범위: 전체");
        lines
            .iter()
            .filter(|l| !l.starts_with("  "))
            .for_each(|l| say(l));
    }
}

/// `cargo clippy` 두 번(실행 코드 엄격 · 시험)의 인자.
fn clippy_args(mods: &[String]) -> (Vec<String>, Vec<String>) {
    let pk = pkgs_of(mods);
    let mut a1 = strs(&["clippy"]);
    a1.extend(pk.iter().cloned());
    a1.extend(strs(&["--lib", "--bins", "--", "-D", "warnings"]));
    let mut a2 = strs(&["clippy"]);
    a2.extend(pk);
    a2.extend(strs(&[
        "--tests",
        "--",
        "-D",
        "warnings",
        "-A",
        "clippy::unwrap_used",
    ]));
    a2.extend(strs(&[
        "-A",
        "clippy::expect_used",
        "-A",
        "clippy::panic",
        "-A",
        "missing_docs",
    ]));
    (a1, a2)
}

/// 1 모양 · 2 clippy · 3 테스트.
fn rust_steps(r: &mut Report, root: &Path, p: &Plan, picks: &[String], rec: Rec) {
    let cargo = |args: Vec<String>| cmd(root, "cargo", &args);
    if !picks.is_empty() {
        let mut a = strs(&["fmt"]);
        a.extend(pkgs_of(picks));
        a.push("--check".into());
        r.run("1 모양 (cargo fmt)", cargo(a));
    } else if p.get("FMT") == "done" {
        r.ok("1 모양 (cargo fmt) — 캐시");
    } else if r.run(
        "1 모양 (cargo fmt)",
        cargo(strs(&["fmt", "--all", "--check"])),
    ) {
        rec("fmt", &p.get("FP_FMT"), &[]);
    }
    let clippy_mods = p.list("CLIPPY_MODS");
    let all_mods = p.get("ALL_TEST_MODS");
    if !clippy_mods.is_empty() {
        let (a1, a2) = clippy_args(&clippy_mods);
        if r.run("2a clippy (실행 코드, 엄격)", cargo(a1)) && r.run("2b clippy (테스트)", cargo(a2))
        {
            for m in &clippy_mods {
                rec(&format!("clippy:{m}"), &p.get(&format!("FP_{m}")), &[]);
            }
        }
    } else if !all_mods.is_empty() {
        r.ok(&format!("2 clippy — 캐시 ({all_mods})"));
    } else {
        say("건너뜀: 2 clippy — 까닭(영향 없음: Rust 코드가 안 바뀜)");
    }
    let test_mods = p.list("TEST_MODS");
    if !test_mods.is_empty() {
        let okf = sys::temp_path("ok-mods");
        let mut a = vec!["--out".to_string(), okf.display().to_string()];
        a.extend(test_mods);
        if sys::stream(sub(root, "cargo-tests", &a)) != 0 {
            r.failed = true;
        }
        let passed = std::fs::read_to_string(&okf).unwrap_or_default();
        for m in words(&passed) {
            rec(&format!("test:{m}"), &p.get(&format!("FP_{m}")), &[]);
        }
        let _ = std::fs::remove_file(&okf);
    } else if !all_mods.is_empty() {
        r.ok(&format!("3 테스트 — 캐시 ({all_mods})"));
    } else {
        say("건너뜀: 3 테스트 — 까닭(영향 없음: Rust 코드가 안 바뀜)");
    }
}

/// 4 ~ 10 정적 검사.
fn static_steps(r: &mut Report, root: &Path, p: &Plan, picks: &[String]) {
    let mods = p.list("STATIC_MODS");
    let focus = p.list("FOCUS");
    let picked = !picks.is_empty();
    checks::locked_tests(r, root, &mods, |m| picked || focus.iter().any(|f| f == m));
    checks::ids_and_origin(r, root, &mods);
    checks::arch(r, root, picks);
    checks::secrets(r, root);
    checks::outside(r, root, &mods);
    let srcdirs = if picked {
        module_dirs_of(picks)
    } else {
        strs(&["crates"])
    };
    checks::off(r, root, &srcdirs);
    checks::supply_chain(r, root);
}

/// 11 설치 스크립트 시험 (결정 27): 전체 범위에서만.
fn install_step(r: &mut Report, root: &Path, p: &Plan, rec: Rec) {
    match p.get("INSTALL").as_str() {
        "run" => {
            let fix = "아래 ✗ 줄의 동작을 install.sh 에서 고친다(sha256 확인 · https 만 · sudo 없음 · 셸 설정 안 고침). 시험이 틀렸으면 멈추고 알린다";
            let c = sub(root, "test-install", &[]);
            if r.run_fix("11 설치 스크립트 시험 (cargo xtask test-install)", fix, c) {
                rec("install", &p.get("FP_INSTALL"), &[]);
            }
        }
        "done" => r.ok("11 설치 스크립트 시험 — 캐시"),
        _ => {}
    }
}
