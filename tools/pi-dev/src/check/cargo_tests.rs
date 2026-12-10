//! Rust 시험을 모듈마다 나눠 돌린다(verify 3번 · red). 옛 `scripts/cargo_tests.py`와 같은 동작 · 글.
//!
//! - 빌드는 한 번: 모든 모듈의 시험을 한 cargo 호출로 짓는다(--no-run). 그다음 모듈마다 `cargo test -p <패키지>`.
//! - `<모듈>:<대상>,…`이면 그 시험 대상만(`--test <이름>` · `lib` · `bins`).
//! - 흔들림: 실패한 시험이 5개 이하이면 그 시험 하나만 혼자 한 번 다시 돌린다. 통과하면 흔들림으로 적고
//!   통과로 치되 캐시에는 적지 않는다. 돈 · 안전 모듈은 다시 돌리지 않는다(보안 검토 3).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use crate::core::args::Args;
use crate::core::proc::{Cmd, Output};
use crate::core::{Repo, util};

const FLAKY_MAX: usize = 5;

static RUNNING: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^Running (unittests )?(\S+)").ok());
static TEST_TARGET: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^tests/([^/]+?)(?:\.rs|/main\.rs)$").ok());
static FAILED: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^test (.+) \.\.\. FAILED$").ok());
static NAMED: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"`(?:-p \S+ )?(--test \S+|--lib|--bins|--bin \S+|--doc)`").ok());
static PASSED: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"test result: ok\. (\d+) passed").ok());

/// 고정 정규식(컴파일은 시험 `regexes_compile`이 확인한다).
fn rx(r: &LazyLock<Option<Regex>>) -> Option<&Regex> {
    r.as_ref()
}

fn target_args(t: &str) -> Vec<String> {
    match t {
        "lib" => vec!["--lib".into()],
        "bins" => vec!["--bins".into()],
        "doc" => vec!["--doc".into()],
        _ => vec!["--test".into(), t.into()],
    }
}

type Fail = (Vec<String>, String);

/// 실패한 시험(대상 인자, 이름). 대상을 모르는 실패(실행 파일이 통째로 죽음 등)가 섞이면 None.
fn failures(out: &str) -> Option<Vec<Fail>> {
    let mut cur: Option<Vec<String>> = None;
    let (mut found, mut bad_bins) = (Vec::<Fail>::new(), 0usize);
    for line in out.lines() {
        let s = line.trim();
        if let Some(c) = rx(&RUNNING).and_then(|r| r.captures(s)) {
            let path = c[2].replace('\\', "/");
            cur = if c.get(1).is_some() {
                Some(vec![if path.ends_with("lib.rs") { "--lib" } else { "--bins" }.to_string()])
            } else {
                rx(&TEST_TARGET).and_then(|r| r.captures(&path)).map(|t| vec!["--test".to_string(), t[1].to_string()])
            };
            continue;
        }
        if s.starts_with("Doc-tests ") {
            cur = Some(vec!["--doc".into()]);
            continue;
        }
        if let Some(f) = rx(&FAILED).and_then(|r| r.captures(s)) {
            match &cur {
                Some(c) if c[0] != "--doc" => found.push((c.clone(), f[1].to_string())),
                _ => return None,
            }
        }
        if s.starts_with("test result: FAILED") {
            bad_bins += 1;
        }
    }
    let named: BTreeSet<Vec<String>> = rx(&NAMED)
        .into_iter()
        .flat_map(|r| r.captures_iter(out))
        .map(|c| {
            let a = &c[1];
            if a.starts_with("--bin") { vec!["--bins".into()] } else { a.split(' ').map(str::to_string).collect() }
        })
        .collect();
    let have: BTreeSet<Vec<String>> = found.iter().map(|(t, _)| t.clone()).collect();
    if found.is_empty() || named.is_empty() || !named.is_subset(&have) || bad_bins < have.len() {
        return None;
    }
    Some(found)
}

fn cargo(repo: &Repo, args: &[String]) -> Output {
    Cmd::new("cargo").cwd(&repo.root).args(args.iter().map(String::as_str)).run_merged()
}

fn tail(out: &str, n: usize) -> String {
    crate::core::proc::tail(out.trim(), n)
}

fn note_flaky(repo: &Repo, m: &str, name: &str) {
    let path = repo.state("flaky.json");
    let mut d: BTreeMap<String, Value> =
        util::read(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let k = format!("{} {name}", repo.package(m));
    let count = d.get(&k).and_then(|e| e.get("count")).and_then(Value::as_u64).unwrap_or(0) + 1;
    d.insert(k, json!({ "count": count, "last": util::now_iso() }));
    if let Ok(t) = serde_json::to_string_pretty(&d) {
        let _ = util::write(&path, &t);
    }
}

/// 한 모듈의 시험: (통과?, 글, 흔들린 시험들).
fn one(repo: &Repo, m: &str, targets: &[String]) -> (bool, String, Vec<String>) {
    // `--doc`은 다른 대상과 한 명령에 못 넣는다 — 나머지를 돌린 뒤 따로 한 번.
    let rest: Vec<String> = targets.iter().filter(|t| *t != "doc").cloned().collect();
    if rest.len() < targets.len() && !rest.is_empty() {
        let (ok, msg, flaky) = one(repo, m, &rest);
        if !ok {
            return (ok, msg, flaky);
        }
        let (ok2, msg2, flaky2) = one(repo, m, &["doc".to_string()]);
        return (ok2, format!("{msg} · 문서 시험 {msg2}"), flaky.into_iter().chain(flaky2).collect());
    }
    let mut args: Vec<String> = vec!["test".into(), "-p".into(), repo.package(m)];
    args.extend(targets.iter().flat_map(|t| target_args(t)));
    args.push("--no-fail-fast".into());
    let o = cargo(repo, &args);
    if o.ok() {
        let n: u64 = rx(&PASSED)
            .into_iter()
            .flat_map(|r| r.captures_iter(&o.stdout))
            .filter_map(|c| c[1].parse::<u64>().ok())
            .sum();
        return (true, format!("통과 {n}개"), Vec::new());
    }
    let fails = failures(&o.stdout);
    let mut t = super::failed::report(&o.stdout, 60);
    let risk = crate::model::Graph::load(repo).is_ok_and(|g| g.is_risk(m));
    let Some(fails) = fails.filter(|f| f.len() <= FLAKY_MAX && !risk) else {
        // failures가 Some이면 늘 하나 이상이다
        if risk && failures(&o.stdout).is_some() {
            t.push_str("\n(돈 · 안전 모듈이라 흔들림 다시 돌리기를 하지 않는다)");
        }
        return (false, t, Vec::new());
    };
    let mut flaky = Vec::new();
    for (targ, name) in fails {
        let mut a: Vec<String> = vec!["test".into(), "-p".into(), repo.package(m)];
        a.extend(targ);
        a.extend(["--".into(), "--exact".into(), name.clone()]);
        let o2 = cargo(repo, &a);
        let ran = rx(&PASSED)
            .into_iter()
            .flat_map(|r| r.captures_iter(&o2.stdout))
            .any(|c| c[1].parse::<u64>().is_ok_and(|n| n > 0));
        if !o2.ok() || !ran {
            return (false, format!("{t}\n(혼자 다시 돌려도 실패: {name})"), Vec::new());
        }
        flaky.push(name);
    }
    (true, "통과(흔들림 다시 돌림)".into(), flaky)
}

/// 모듈들의 시험을 돌리고 글을 찍는다. 돌려주는 것: (모두 통과?, 캐시에 적을 모듈들).
pub fn run_mods(repo: &Repo, mods: &[(String, Vec<String>)]) -> (bool, Vec<String>) {
    // 빌드: 대상을 고르지 않은 모듈은 한 번에, 대상을 고른 모듈은 그 대상만(`--test`는 모든 -p에 걸리므로 따로).
    let mut builds: Vec<Vec<String>> = Vec::new();
    let whole: Vec<&String> = mods.iter().filter(|(_, t)| t.is_empty()).map(|(m, _)| m).collect();
    if !whole.is_empty() {
        let mut b: Vec<String> = vec!["test".into(), "--no-run".into()];
        for m in whole {
            b.extend(["-p".into(), repo.package(m)]);
        }
        builds.push(b);
    }
    for (m, targets) in mods.iter().filter(|(_, t)| !t.is_empty()) {
        // 문서 시험(`doc`)은 미리 짓지 않는다 — 돌릴 때 짓는다.
        let pre: Vec<&String> = targets.iter().filter(|t| *t != "doc").collect();
        if pre.is_empty() {
            continue;
        }
        let mut b: Vec<String> = vec!["test".into(), "--no-run".into(), "-p".into(), repo.package(m)];
        b.extend(pre.iter().flat_map(|t| target_args(t)));
        builds.push(b);
    }
    let t0 = std::time::Instant::now();
    for b in &builds {
        let o = cargo(repo, b);
        if !o.ok() {
            println!("✗ 3 테스트: 컴파일 안 됨 — 고치기: 아래 오류를 고친다");
            println!("{}", tail(&o.stdout, 40));
            return (false, Vec::new());
        }
    }
    println!("  3 테스트 빌드 ({})", util::took(t0.elapsed()));
    let (mut all_ok, mut ok_mods) = (true, Vec::new());
    for (m, targets) in mods {
        let t0 = std::time::Instant::now();
        let (good, msg, flaky) = one(repo, m, targets);
        let msg = format!("{msg} ({})", util::took(t0.elapsed()));
        let scope = if targets.is_empty() { String::new() } else { format!(" ({})", targets.join(" · ")) };
        if good {
            println!("✓ 3 테스트: {m}{scope} — {msg}");
            for name in &flaky {
                println!("  흔들림: {name} — 혼자 다시 돌려 통과 (.git/pi-dev/flaky.json 에 쌓음)");
                note_flaky(repo, m, name);
            }
            if flaky.is_empty() {
                ok_mods.push(m.clone());
            }
        } else {
            all_ok = false;
            println!("✗ 3 테스트: {m}{scope} — 고치기: 아래 실패한 시험을 본다. 잠긴 시험은 고치지 않고 src 를 고친다");
            println!("{msg}");
        }
    }
    (all_ok, ok_mods)
}

/// `<모듈>[:<대상>,…]` 낱말들 → (모듈, 대상들).
#[must_use]
pub fn parse_mods(words: &[String]) -> Vec<(String, Vec<String>)> {
    words
        .iter()
        .map(|a| {
            let (m, t) = a.split_once(':').unwrap_or((a, ""));
            (m.to_string(), t.split(',').filter(|x| !x.is_empty()).map(str::to_string).collect())
        })
        .collect()
}

/// `cargo pi test [--out <파일>] <모듈>[:<대상>,…] …`.
pub fn run(repo: &Repo, mut a: Args) -> i32 {
    let out = match a.value("--out") {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let words = match a.rest() {
        Ok(w) if !w.is_empty() => w,
        _ => {
            eprintln!("쓰는 법: cargo pi test [--out <파일>] <모듈>[:<대상>,…] …");
            return 2;
        }
    };
    let (ok, mods) = run_mods(repo, &parse_mods(&words));
    if let Some(f) = out {
        let body: String = mods.iter().flat_map(|m| [m.as_str(), "\n"]).collect();
        let _ = util::write(std::path::Path::new(&f), &body);
    }
    i32::from(!ok)
}

#[cfg(test)]
mod tests {
    use super::{FAILED, NAMED, PASSED, RUNNING, TEST_TARGET, failures, parse_mods};

    #[test]
    fn regexes_compile() {
        for r in [&RUNNING, &TEST_TARGET, &FAILED, &NAMED, &PASSED] {
            assert!(r.is_some());
        }
    }

    #[test]
    fn failures_by_target() {
        let out = "     Running tests/a.rs (target/x)\n\nrunning 2 tests\ntest t1 ... ok\ntest t2 ... FAILED\n\ntest result: FAILED. 1 passed; 1 failed\nerror: test failed, to rerun pass `-p pi-x --test a`\n";
        assert_eq!(failures(out), Some(vec![(vec!["--test".to_string(), "a".to_string()], "t2".to_string())]));
        let crashed = "     Running tests/a.rs (target/x)\nerror: test failed, to rerun pass `-p pi-x --test b`\n";
        assert_eq!(failures(crashed), None);
    }

    #[test]
    fn mods_with_targets() {
        let got = parse_mods(&["store:lib,a".into(), "ai".into()]);
        assert_eq!(got[0], ("store".to_string(), vec!["lib".to_string(), "a".to_string()]));
        assert_eq!(got[1].1, [] as [std::string::String; 0]);
    }
}
