//! G1 red 확인(옛 `scripts/red.sh`): `cargo xtask red <모듈> [--lock]`.
//!
//! 통과 조건: 컴파일된다 · 테스트가 있다 · 테스트가 실패한다 · 필수 번호가 다 있다 · 바깥 주소가 없다.
//! `--lock`(동작 잠금 모드, QMIT 결정 2): "테스트가 실패한다" 대신 "지금 구현에서 모두 통과한다"를 본다
//! (리팩토링 · 옮기기는 바꾸기 전과 뒤 모두 통과로 증명한다). 기준 판은 환경 변수 `PI_RED_BASE`.

pub mod scope;

use std::path::Path;

use regex::Regex;

use crate::common::{say, say_err};
use crate::verify::shared::{
    existing_modules, missing_ids, module_pkgs, module_web, outside_hosts, read_text, test_dir,
    walk_files,
};
use crate::verify::sys::{capture, cmd, head, strs, sub, tail, which};
use crate::verify::web::{npm, web_deps};
use scope::{Scope, lock_scope};

/// 시험 수(Rust `#[test]` · `#[tokio::test]` 줄, 화면 `it(` · `test(` 줄).
pub fn count_tests(root: &Path, m: &str) -> (usize, usize) {
    let count = |pat: &str, only_ts: bool| {
        let Ok(rx) = Regex::new(pat) else { return 0 };
        walk_files(root, &test_dir(m), &[])
            .iter()
            .filter(|f| !only_ts || f.ends_with(".ts"))
            .filter_map(|f| read_text(root, f))
            .map(|t| t.lines().filter(|l| rx.is_match(l)).count())
            .sum()
    };
    let rust = count(r"^\s*#\[(tokio::)?test", false);
    let web = count(r"^\s*(it|test)(\.each\([^)]*\))?\(", true);
    (rust, web)
}

/// 시험 출력의 `test result:` 줄에서 (통과, 실패) 수를 더한다.
pub fn result_counts(out: &str) -> (usize, usize) {
    let num = |line: &str, word: &str| -> usize {
        let pat = format!(r".* ([0-9]+) {word}");
        Regex::new(&pat)
            .ok()
            .and_then(|rx| rx.captures(line))
            .and_then(|c| c[1].parse().ok())
            .unwrap_or(0)
    };
    out.lines()
        .filter(|l| l.starts_with("test result:"))
        .fold((0, 0), |(p, f), l| {
            (p + num(l, "passed"), f + num(l, "failed"))
        })
}

/// 출력에서 `^test … <끝>$` 줄(처음 20개)을 들여 적는다.
fn show_tests(out: &str, end: &str) {
    out.lines()
        .filter(|l| l.starts_with("test ") && l.ends_with(end))
        .take(20)
        .for_each(|l| say(&format!("    {l}")));
}

/// 명령 입구. 종료 코드를 돌려준다.
pub fn main(args: &[String]) -> i32 {
    let Some(m) = args.first() else {
        let mods = existing_modules(&crate::common::root()).join(" ");
        say_err(&format!("모듈 이름을 준다: {mods}"));
        return 1;
    };
    let lock = args.get(1).is_some_and(|a| a == "--lock");
    let base = std::env::var("PI_RED_BASE").ok();
    run(&crate::common::root(), m, lock, base.as_deref())
}

/// 모듈 시험 돌리기 결과.
struct Rust {
    code: i32,
    passed: usize,
    failed: usize,
    out: String,
}

/// Rust 시험을 돌린다. 잠금이면 `cargo-tests <모듈>[:<대상>,…]`, 아니면 `cargo test --no-fail-fast`.
fn rust_tests(root: &Path, m: &str, lock: bool, s: &Scope) -> Rust {
    if !lock {
        let mut a = strs(&["test"]);
        a.extend(module_pkgs(m));
        a.push("--no-fail-fast".into());
        let (code, out) = capture(cmd(root, "cargo", &a));
        let (passed, failed) = result_counts(&out);
        return Rust {
            code,
            passed,
            failed,
            out,
        };
    }
    if !s.rust_full && s.rust_targets.is_empty() {
        say(
            "건너뜀: Rust 시험 — 까닭(동작 잠금: 기준 판 대비 바뀐 Rust 시험 대상 없음 · src 그대로. G2 가 모듈 전체를 돈다)",
        );
        return Rust {
            code: 0,
            passed: 0,
            failed: 0,
            out: String::new(),
        };
    }
    let mut sel = m.to_string();
    if !s.rust_full {
        let t = s.rust_targets.join(",");
        say(&format!("  동작 잠금 범위: 바뀐 · 새 시험 대상만 — {t}"));
        sel = format!("{m}:{t}");
    }
    let (code, out) = capture(sub(root, "cargo-tests", &[sel]));
    let mark = Regex::new(r"^(✓|✗|  흔들림)").ok();
    let pass = Regex::new(r".*통과 ([0-9]+)개").ok();
    let mut passed = 0;
    for l in out.lines() {
        if mark.as_ref().is_some_and(|rx| rx.is_match(l)) {
            say(&format!("  {l}"));
        }
        if let Some(c) = pass.as_ref().and_then(|rx| rx.captures(l)) {
            passed += c[1].parse::<usize>().unwrap_or(0);
        }
    }
    Rust {
        code,
        passed,
        failed: 0,
        out,
    }
}

/// 화면 시험(vitest)과 잠그기 전 형 검사 · 시험 린트. (실패 여부, 화면 시험이 떨어졌는가)
fn web_tests(root: &Path, m: &str, s: &Scope) -> (bool, bool) {
    let (mut fail, mut wfail) = (false, false);
    let Some(w) = module_web(root, m) else {
        return (false, false);
    };
    if which("npm").is_none() {
        say("✗ 화면 시험: npm 없음 — 고치기: Node.js LTS 를 설치한다");
        return (true, false);
    }
    let (ok, out) = web_deps(root, &w);
    if !ok {
        say("✗ 화면 의존성 (npm ci) 실패");
        say(&tail(&out, 20));
        return (true, false);
    }
    // 브라우저 e2e 는 G1 에서 돌리지 않는다. 잠그기 전에 시험 파일의 문법 · 형과 시험 린트만 본다.
    let (code, out) = capture(npm(root, &w, &["run", "--silent", "typecheck"]));
    if code == 0 {
        say("✓ 화면 형 검사 (tsc: 화면 · vitest 시험 · e2e 시험)");
    } else {
        say("✗ 화면 형 검사 (tsc) — 고치기: 아래 오류를 고친다(뼈대에 쓰는 이름이 있어야 한다)");
        say(&head(&out, 20));
        fail = true;
    }
    let (code, out) = capture(npm(root, &w, &["run", "--silent", "lint:tests"]));
    if code == 0 {
        say("✓ 시험 린트 (eslint: tests/web · tests/e2e)");
    } else {
        say("✗ 시험 린트 — 고치기: 아래 [규칙]을 시험 코드에서 고친다(주석으로 끄지 않는다)");
        say(&tail(&out, 20));
        fail = true;
    }
    let summary = |out: &str| {
        let rx = Regex::new(r"Tests? .*(failed|passed)").ok();
        out.lines()
            .rfind(|l| rx.as_ref().is_some_and(|r| r.is_match(l)))
            .unwrap_or("")
            .to_string()
    };
    if !s.web_full && s.web_tests.is_empty() {
        say(
            "  건너뜀: 화면 시험 (vitest) — 까닭(동작 잠금: 바뀐 화면 시험 없음 · 화면 소스 그대로. G2 가 돈다)",
        );
    } else {
        let (label, c) = if s.web_full {
            ("화면 시험 (vitest)", npm(root, &w, &["test", "--silent"]))
        } else {
            let mut a = vec!["exec", "--", "vitest", "run"];
            a.extend(s.web_tests.iter().map(String::as_str));
            ("화면 시험 (vitest: 바뀐 시험만)", npm(root, &w, &a))
        };
        let (code, out) = capture(c);
        if code == 0 {
            say(&format!("  {label}: 통과"));
        } else {
            wfail = true;
            say(&format!("  {label}: 실패 — {}", summary(&out)));
        }
    }
    (fail, wfail)
}

/// 잠그기 전에 시험 코드도 G2 의 모양 · clippy 를 통과해야 한다(잠근 뒤에는 고칠 수 없다).
fn lint_tests(root: &Path, m: &str) -> bool {
    let mut fail = false;
    let mut a = strs(&["fmt"]);
    a.extend(module_pkgs(m));
    a.push("--check".into());
    if capture(cmd(root, "cargo", &a)).0 == 0 {
        say("✓ 모양 (cargo fmt)");
    } else {
        say(&format!(
            "✗ 모양이 다름 — 고치기: cargo fmt {}",
            module_pkgs(m).join(" ")
        ));
        fail = true;
    }
    // 뼈대(todo!) 때문에 unused 는 끄되, 시험 도움 파일의 안 쓰는 항목(dead_code)은 G2 2b 처럼 잡는다.
    let mut a = strs(&["clippy"]);
    a.extend(module_pkgs(m));
    a.extend(strs(&[
        "--tests",
        "--",
        "-D",
        "warnings",
        "-A",
        "clippy::unwrap_used",
    ]));
    a.extend(strs(&[
        "-A",
        "clippy::expect_used",
        "-A",
        "clippy::panic",
        "-A",
        "missing_docs",
    ]));
    a.extend(strs(&[
        "-A",
        "clippy::todo",
        "-A",
        "unused",
        "-D",
        "dead_code",
    ]));
    a.extend(strs(&["-A", "clippy::diverging_sub_expression"]));
    let (code, out) = capture(cmd(root, "cargo", &a));
    if code == 0 {
        say("✓ 테스트 clippy");
    } else {
        say(
            "✗ 테스트 clippy — 고치기: 아래 경고를 고친다 (예: 테스트 이름에 라틴 대문자를 쓰지 않는다)",
        );
        let mut lines: Vec<&str> = out
            .lines()
            .filter(|l| l.starts_with("error") || l.starts_with("warning"))
            .collect();
        lines.sort_unstable();
        lines.dedup();
        lines.iter().take(20).for_each(|l| say(l));
        fail = true;
    }
    fail
}

/// G1 전체. 끝 코드(0 통과 · 1 실패).
pub fn run(root: &Path, m: &str, lock: bool, base: Option<&str>) -> i32 {
    let mut a = strs(&["test"]);
    a.extend(module_pkgs(m));
    a.push("--no-run".into());
    let (code, out) = capture(cmd(root, "cargo", &a));
    if code != 0 {
        say("✗ 컴파일 안 됨 (뼈대가 있어야 red다)");
        say(&tail(&out, 20));
        return 1;
    }
    say("✓ 컴파일됨");
    let mut fail = false;
    let (n, nw) = count_tests(root, m);
    if n + nw < 1 {
        say("✗ 테스트 없음");
        fail = true;
    } else {
        say(&format!("✓ 테스트 {}개 (화면 {nw}개)", n + nw));
    }
    let s = if lock {
        lock_scope(root, m, base)
    } else {
        Scope::full()
    };
    let rust = rust_tests(root, m, lock, &s);
    let (wf, wfail) = web_tests(root, m, &s);
    fail |= wf;
    fail |= verdict(&rust, wfail, lock);
    fail |= lint_tests(root, m);
    let miss = missing_ids(root, m);
    if miss.is_empty() {
        say("✓ 필수 번호 모두 있음");
    } else {
        say(&format!("✗ 필수 번호 빠짐: {}", miss.join(" ")));
        fail = true;
    }
    let oh = outside_hosts(root, m);
    if oh.is_empty() {
        say("✓ 바깥 주소 없음");
    } else {
        say("✗ 테스트에 바깥 주소");
        oh.iter().for_each(|l| say(l));
        fail = true;
    }
    let sfx = if lock { " (동작 잠금)" } else { "" };
    say(&format!(
        "G1 {}: {m}{sfx}",
        if fail { "실패" } else { "통과" }
    ));
    i32::from(fail)
}

/// red(또는 동작 잠금) 판정. 실패면 `true`.
fn verdict(rust: &Rust, wfail: bool, lock: bool) -> bool {
    let all_pass = rust.code == 0 && !wfail;
    let mut fail = false;
    if lock {
        if all_pass {
            say(&format!(
                "✓ 동작 잠금: 지금 구현에서 모두 통과 (통과 {}개, Rust)",
                rust.passed
            ));
        } else {
            say(
                "✗ 동작 잠금인데 지금 구현에서 실패하는 시험이 있다 — 고치기: 시험이 지금 동작을 그대로 적게 한다 (src 는 고치지 않는다)",
            );
            show_tests(&rust.out, " ... FAILED");
            fail = true;
        }
    } else if all_pass {
        say("✗ 테스트가 이미 통과함 (red가 아니다)");
        fail = true;
    } else {
        say(&format!(
            "✓ red: 실패 {}개 · 통과 {}개 (Rust)",
            rust.failed, rust.passed
        ));
    }
    if !lock && rust.passed > 0 {
        say("  참고: 구현 전인데 통과하는 테스트 — 아무것도 확인하지 않는 테스트인지 본다");
        show_tests(&rust.out, " ... ok");
    }
    fail
}
