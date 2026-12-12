//! 1 모양 · 2 clippy · 3 테스트의 명령(G2). 이 파일과 `check/cargo_tests.rs`가 크레이트 검사 캐시 지문에 든다
//! (`fp::RUST_RUN`) — 명령이 바뀌면 지난 통과가 맞지 않는다. 검사기의 다른 파일은 지문에 들지 않는다.

use super::Run;
use crate::check::cargo_tests;
use crate::flow::affected::Plan;

/// 시험 코드 clippy 인자(시험에서는 unwrap · expect · panic · 문서 없음을 허락한다).
/// 검사 2b(clippy 테스트)의 lint 인자. `task test`가 잠그기 전에도 같은 것을 쓴다.
pub const TEST_LINTS: [&str; 11] = [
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

fn pkgs(repo: &crate::core::Repo, mods: &[String]) -> Vec<String> {
    mods.iter().flat_map(|m| ["-p".to_string(), repo.package(m)]).collect()
}

/// 1 모양 · 2 clippy · 3 테스트.
pub fn checks(r: &mut Run<'_>, p: &Plan, picks: &[String]) {
    if !picks.is_empty() {
        let c = r.cargo().arg("fmt").args(pkgs(r.repo, picks)).arg("--check");
        r.run("1 모양 (cargo fmt)", &c);
    } else if p.get("FMT") == "done" {
        r.ok("1 모양 (cargo fmt) — 캐시");
    } else if r.run("1 모양 (cargo fmt)", &r.cargo().args(["fmt", "--all", "--check"])) {
        r.rec("fmt", p.get("FP_FMT"), &[]);
    }
    let clippy = p.list("CLIPPY_MODS");
    let all = p.get("ALL_TEST_MODS");
    if r.light && !clippy.is_empty() {
        // 가벼운 검사(보통 가지 push): clippy는 크레이트를 컴파일해 몇 분 걸린다 — 무거운 가지 push · 배포 전이 돌린다.
        r.skip_light(&format!("2 clippy ({})", clippy.join(" ")));
    } else if !clippy.is_empty() {
        // 시험 대상만 고른 모듈(코드가 그대로)은 2a를 건너뛰고 2b도 그 대상만 본다. 코드에 닿은 모듈
        // (대상에 lib · bins)은 clippy를 크레이트 전체로 본다 — 시험만 고른 것으로 돈다.
        let (picked, whole): (Vec<String>, Vec<String>) = clippy.iter().cloned().partition(|m| {
            let t = p.list(&format!("TARGETS_{m}"));
            !t.is_empty() && !t.iter().any(|x| x == "lib" || x == "bins")
        });
        let mut ok = true;
        if !whole.is_empty() {
            let a =
                r.cargo().arg("clippy").args(pkgs(r.repo, &whole)).args(["--lib", "--bins", "--", "-D", "warnings"]);
            let b = r.cargo().arg("clippy").args(pkgs(r.repo, &whole)).arg("--tests").args(TEST_LINTS);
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
                .args(pkgs(r.repo, std::slice::from_ref(m)))
                .args(t.iter().flat_map(|x| ["--test".to_string(), x.clone()]))
                .args(TEST_LINTS);
            ok = r.run(&format!("2b clippy (바뀐 시험 {}개만): {m}", t.len()), &c);
        }
        if ok {
            for m in &clippy {
                r.rec(&format!("clippy:{m}"), p.get(&format!("FPC_{m}")), &[]);
            }
        }
    } else if !all.is_empty() {
        r.ok(&format!("2 clippy — 캐시 ({all})"));
    } else {
        println!("건너뜀: 2 clippy — 까닭(영향 없음: Rust 코드가 안 바뀜)");
    }
    let tests = p.list("TEST_MODS");
    if r.light && !tests.is_empty() {
        r.skip_light(&format!("3 테스트 ({})", tests.join(" ")));
    } else if !tests.is_empty() {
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
