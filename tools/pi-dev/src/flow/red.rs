//! G1 red 확인(옛 `scripts/red.sh`, pipeline.md 3장).
//!
//!   cargo pi red <모듈> [--lock] [--base R]
//!
//! 통과 조건: 컴파일된다 · 테스트가 있다 · 테스트가 실패한다 · 필수 번호가 다 있다 · 바깥 주소가 없다.
//! `--lock`(동작 잠금 모드, QMIT 결정 2): "테스트가 실패한다" 대신 "지금 구현에서 모두 통과한다"를 본다
//! (리팩토링 · 옮기기는 바꾸기 전과 뒤 모두 통과로 증명한다). `--base`(또는 `PI_RED_BASE`)는 다시 열기 전 잠금 판:
//! 있으면 바뀐 · 새 시험 대상만 돌린다.

mod scope;

use std::sync::LazyLock;

use regex::Regex;

use crate::core::args::Args;
use crate::core::proc::{Cmd, Output, have, self_exe, tail};
use crate::core::{Repo, util};
use crate::flow::verify::statics::{missing_ids, outside_hits};
use crate::flow::verify::test_dir;
use crate::flow::verify::web::web_deps;
use crate::model::{self, Graph, package};

static RUST_TEST: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^\s*#\[(tokio::)?test").ok());
static WEB_TEST: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^\s*(it|test)(\.each\([^)]*\))?\(").ok());
static VITEST_SUM: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"Tests? .*(failed|passed)").ok());

fn rx(r: &LazyLock<Option<Regex>>) -> Option<&Regex> {
    r.as_ref()
}

/// 한 번 도는 동안의 상태.
struct G1<'a> {
    repo: &'a Repo,
    m: String,
    lock: bool,
    fail: bool,
}

/// `cargo pi red …`.
pub fn run(repo: &Repo, mut a: Args) -> i32 {
    let lock = a.flag("--lock");
    let base = match a.value("--base") {
        Ok(b) => b.or_else(|| std::env::var("PI_RED_BASE").ok().filter(|s| !s.is_empty())),
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let mods = Graph::load(repo).map(|g| model::existing(repo, &g)).unwrap_or_default();
    let m = match a.rest().as_deref() {
        Ok([m]) if mods.contains(m) => m.clone(),
        _ => {
            eprintln!("쓰는 법: cargo pi red <모듈> [--lock] [--base R] — 모듈: {}", mods.join(" "));
            return 2;
        }
    };
    let mut g = G1 { repo, m, lock, fail: false };
    i32::from(!go(&mut g, base.as_deref()))
}

fn cargo(g: &G1<'_>) -> Cmd {
    Cmd::new("cargo").cwd(&g.repo.root)
}

fn say(s: &str) {
    println!("{s}");
}

/// 숫자 모으기: 줄마다 정규식의 첫 묶음을 더한다.
fn sum(text: &str, re: &str) -> u64 {
    let Ok(r) = Regex::new(re) else { return 0 };
    text.lines().filter_map(|l| r.captures(l).and_then(|c| c[1].parse::<u64>().ok())).sum()
}

fn go(g: &mut G1<'_>, base: Option<&str>) -> bool {
    let pkg = package(&g.m);
    let o = cargo(g).args(["test", "-p", &pkg, "--no-run"]).run_merged();
    if !o.ok() {
        say("✗ 컴파일 안 됨 (뼈대가 있어야 red다)");
        say(&tail(o.stdout.trim_end(), 20));
        return false;
    }
    say("✓ 컴파일됨");
    count_tests(g);
    let sc = if g.lock {
        base.map_or_else(scope::Scope::full, |b| scope::Scope::of(g.repo, &g.m, b))
    } else {
        scope::Scope::full()
    };
    let (code, out, passed, failed) = rust_tests(g, &sc);
    let wcode = web(g, &sc);
    verdict(g, (code, &out, passed, failed), wcode);
    style(g);
    let doc = util::read(&g.repo.path(&format!("docs/dev/modules/{}.md", g.m))).unwrap_or_default();
    let miss = missing_ids(g.repo, &g.m, &doc);
    if miss.is_empty() {
        say("✓ 필수 번호 모두 있음");
    } else {
        say(&format!("✗ 필수 번호 빠짐: {}", miss.join(" ")));
        g.fail = true;
    }
    let oh = outside_hits(g.repo, &g.m);
    if oh.is_empty() {
        say("✓ 바깥 주소 없음");
    } else {
        say("✗ 테스트에 바깥 주소");
        say(&oh.join("\n"));
        g.fail = true;
    }
    let sfx = if g.lock { " (동작 잠금)" } else { "" };
    say(&format!("G1 {}: {}{sfx}", if g.fail { "실패" } else { "통과" }, g.m));
    !g.fail
}

/// 시험 개수(Rust `#[test]` · 화면 `it(` · `test(`).
fn count_tests(g: &mut G1<'_>) {
    let (mut n, mut nw) = (0usize, 0usize);
    let dir = g.repo.path(&test_dir(&g.m));
    let mut stack = vec![dir];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let Ok(t) = std::fs::read_to_string(&p) else { continue };
            n += t.lines().filter(|l| rx(&RUST_TEST).is_some_and(|r| r.is_match(l))).count();
            if p.extension().is_some_and(|x| x == "ts") {
                nw += t.lines().filter(|l| rx(&WEB_TEST).is_some_and(|r| r.is_match(l))).count();
            }
        }
    }
    let n = n + nw;
    if n < 1 {
        say("✗ 테스트 없음");
        g.fail = true;
    } else {
        say(&format!("✓ 테스트 {n}개 (화면 {nw}개)"));
    }
}

/// Rust 시험: (종료 코드, 출력, 통과 수, 실패 수).
fn rust_tests(g: &G1<'_>, sc: &scope::Scope) -> (i32, String, u64, u64) {
    if !g.lock {
        let o = cargo(g).args(["test", "-p", &package(&g.m), "--no-fail-fast"]).run_merged();
        let results: String =
            o.stdout.lines().filter(|l| l.starts_with("test result:")).flat_map(|l| [l, "\n"]).collect();
        return (o.code, o.stdout.clone(), sum(&results, r" (\d+) passed"), sum(&results, r" (\d+) failed"));
    }
    if !sc.rfull && sc.rtargets.is_empty() {
        say(
            "건너뜀: Rust 시험 — 까닭(동작 잠금: 기준 판 대비 바뀐 Rust 시험 대상 없음 · src 그대로. G2 가 모듈 전체를 돈다)",
        );
        return (0, String::new(), 0, 0);
    }
    let sel = if sc.rfull {
        g.m.clone()
    } else {
        let t = sc.rtargets.iter().cloned().collect::<Vec<_>>().join(",");
        say(&format!("  동작 잠금 범위: 바뀐 · 새 시험 대상만 — {t}"));
        format!("{}:{t}", g.m)
    };
    let o = Cmd::new(&self_exe())
        .cwd(&g.repo.root)
        .env("PI_ROOT", &g.repo.root.to_string_lossy())
        .args(["test", &sel])
        .run_merged();
    for l in o.stdout.lines().filter(|l| l.starts_with('✓') || l.starts_with('✗') || l.starts_with("  흔들림")) {
        say(&format!("  {l}"));
    }
    (o.code, o.stdout.clone(), sum(&o.stdout, r"통과 ([0-9]+)개"), 0)
}

fn last_sum(o: &Output) -> String {
    o.stdout.lines().rfind(|l| rx(&VITEST_SUM).is_some_and(|r| r.is_match(l))).unwrap_or_default().to_string()
}

/// 화면 시험(vitest)도 red에 든다. 브라우저 e2e는 G1에서 돌리지 않는다(G2가 돈다). 돌려주는 것: 화면 시험 실패면 1.
fn web(g: &mut G1<'_>, sc: &scope::Scope) -> i32 {
    let Some(wrel) = model::web_dir(g.repo, &g.m) else { return 0 };
    if !have("npm") {
        say("✗ 화면 시험: npm 없음 — 고치기: Node.js LTS 를 설치한다");
        g.fail = true;
        return 0;
    }
    let w = g.repo.path(&wrel);
    let d = web_deps(&w);
    if !d.ok() {
        say("✗ 화면 의존성 (npm ci) 실패");
        say(&tail(d.stdout.trim_end(), 20));
        g.fail = true;
        return 0;
    }
    let npm = || Cmd::new("npm").cwd(&g.repo.root).args(["--prefix", wrel.as_str()]);
    let t = npm().args(["run", "--silent", "typecheck"]).run_merged();
    if t.ok() {
        say("✓ 화면 형 검사 (tsc: 화면 · vitest 시험 · e2e 시험)");
    } else {
        say("✗ 화면 형 검사 (tsc) — 고치기: 아래 오류를 고친다(뼈대에 쓰는 이름이 있어야 한다)");
        say(&t.stdout.lines().take(20).collect::<Vec<_>>().join("\n"));
        g.fail = true;
    }
    let l = npm().args(["run", "--silent", "lint:tests"]).run_merged();
    if l.ok() {
        say("✓ 시험 린트 (eslint: tests/web · tests/e2e)");
    } else {
        say("✗ 시험 린트 — 고치기: 아래 [규칙]을 시험 코드에서 고친다(주석으로 끄지 않는다)");
        say(&tail(l.stdout.trim_end(), 20));
        g.fail = true;
    }
    if !sc.vall && sc.vtests.is_empty() {
        say("  건너뜀: 화면 시험 (vitest) — 까닭(동작 잠금: 바뀐 화면 시험 없음 · 화면 소스 그대로. G2 가 돈다)");
        return 0;
    }
    let (label, o) = if sc.vall {
        ("화면 시험 (vitest)", npm().args(["test", "--silent"]).run_merged())
    } else {
        (
            "화면 시험 (vitest: 바뀐 시험만)",
            npm().args(["exec", "--", "vitest", "run"]).args(sc.vtests.iter().cloned()).run_merged(),
        )
    };
    if o.ok() {
        say(&format!("  {label}: 통과"));
        0
    } else {
        say(&format!("  {label}: 실패 — {}", last_sum(&o)));
        1
    }
}

fn verdict(g: &mut G1<'_>, (code, out, passed, failed): (i32, &str, u64, u64), wcode: i32) {
    let all_pass = code == 0 && wcode == 0;
    let lines = |suffix: &str| {
        out.lines()
            .filter(|l| l.starts_with("test ") && l.ends_with(suffix))
            .take(20)
            .map(|l| format!("    {l}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    if g.lock {
        if all_pass {
            say(&format!("✓ 동작 잠금: 지금 구현에서 모두 통과 (통과 {passed}개, Rust)"));
        } else {
            say(
                "✗ 동작 잠금인데 지금 구현에서 실패하는 시험이 있다 — 고치기: 시험이 지금 동작을 그대로 적게 한다 (src 는 고치지 않는다)",
            );
            say(&lines(" ... FAILED"));
            g.fail = true;
        }
        return;
    }
    if all_pass {
        say("✗ 테스트가 이미 통과함 (red가 아니다)");
        g.fail = true;
    } else {
        say(&format!("✓ red: 실패 {failed}개 · 통과 {passed}개 (Rust)"));
    }
    if passed > 0 {
        say("  참고: 구현 전인데 통과하는 테스트 — 아무것도 확인하지 않는 테스트인지 본다");
        say(&lines(" ... ok"));
    }
}

/// 테스트 코드도 G2의 모양 · clippy 검사를 미리 통과해야 한다(잠근 뒤에는 고칠 수 없다).
/// 뼈대(todo!) 때문에 unused는 끄되, 시험 도움 파일의 안 쓰는 항목(`dead_code`)은 G2 2b처럼 잡는다.
fn style(g: &mut G1<'_>) {
    let pkg = package(&g.m);
    if cargo(g).args(["fmt", "-p", &pkg, "--check"]).run_merged().ok() {
        say("✓ 모양 (cargo fmt)");
    } else {
        say(&format!("✗ 모양이 다름 — 고치기: cargo fmt -p {pkg}"));
        g.fail = true;
    }
    let o = cargo(g)
        .args([
            "clippy",
            "-p",
            &pkg,
            "--tests",
            "--",
            "-D",
            "warnings",
            "-A",
            "clippy::unwrap_used",
            "-A",
            "clippy::expect_used",
        ])
        .args(["-A", "clippy::panic", "-A", "missing_docs", "-A", "clippy::todo", "-A", "unused", "-D", "dead_code"])
        .args(["-A", "clippy::diverging_sub_expression"])
        .run_merged();
    if o.ok() {
        say("✓ 테스트 clippy");
        return;
    }
    say("✗ 테스트 clippy — 고치기: 아래 경고를 고친다 (예: 테스트 이름에 라틴 대문자를 쓰지 않는다)");
    let mut errs: Vec<&str> = o.stdout.lines().filter(|l| l.starts_with("error") || l.starts_with("warning")).collect();
    errs.sort_unstable();
    errs.dedup();
    say(&errs.into_iter().take(20).collect::<Vec<_>>().join("\n"));
    g.fail = true;
}

#[cfg(test)]
mod tests {
    use super::sum;

    #[test]
    fn sums() {
        let t = "test result: ok. 3 passed; 0 failed\ntest result: FAILED. 1 passed; 2 failed\n";
        assert_eq!(sum(t, r" (\d+) passed"), 4);
        assert_eq!(sum(t, r" (\d+) failed"), 2);
    }
}
