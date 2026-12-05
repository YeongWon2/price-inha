//! Rust 시험을 모듈마다 나눠 돌린다(verify 3번 · red). docs/dev/pipeline.md 5장. 옛 scripts/cargo_tests.py.
//!
//! ```text
//! cargo xtask cargo-tests [--out <파일>] <모듈>[:<대상>,<대상>…] …
//! ```
//!
//! - 빌드는 한 번: 모든 모듈의 시험을 한 cargo 호출로 짓는다(--no-run). 그다음 모듈마다 `cargo test -p <패키지>`.
//! - <대상>을 주면 그 시험 대상만(`--test <이름>` · `lib` · `bins`).
//! - 흔들림: 실패한 시험이 몇 개(FLAKY_MAX 이하)뿐이면 그 시험 하나만 곧바로 혼자 한 번 다시 돌린다.
//!   통과하면 "흔들림: <이름> — 혼자 다시 돌려 통과"로 적고 통과로 친다(.pipeline/flaky.json 에 횟수를 쌓는다).
//!
//! 종료 코드: 0 모두 통과 · 1 실패가 있음 · 2 쓰는 법. --out 파일에는 (흔들림 없이) 통과한 모듈 이름을 한 줄에 하나씩.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

use regex::Regex;

use crate::affected::RISK;
use crate::affected::ojson::J;
use crate::affected::sys::{Ctx, text};

/// 이보다 많이 떨어지면 흔들림이 아니라 진짜 실패로 보고 다시 돌리지 않는다.
const FLAKY_MAX: usize = 5;

/// 모듈의 패키지 이름.
pub fn pkg(m: &str) -> String {
    if m == "server" {
        "price-inha".to_string()
    } else {
        format!("pi-{m}")
    }
}

/// 명령 입구. 종료 코드를 돌려준다.
pub fn main(args: &[String]) -> i32 {
    run_with(&crate::common::root(), args, &mut |s| crate::common::say(s))
}

/// cargo 를 뿌리에서 돌려 (끝 코드, 표준 출력 + 표준 오류를 한 흐름으로). 어느 대상의 시험인지 차례로 읽는다.
fn run(root: &Path, args: &[String]) -> (i32, String) {
    let (mut reader, writer) = match std::io::pipe() {
        Ok(p) => p,
        Err(e) => return (1, format!("파이프를 만들지 못했다: {e}")),
    };
    let Ok(writer2) = writer.try_clone() else {
        return (1, "파이프를 복제하지 못했다".to_string());
    };
    let mut cmd = Command::new("cargo");
    cmd.args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(writer)
        .stderr(writer2);
    let child = cmd.spawn();
    drop(cmd); // 쓰는 끝을 닫아야 읽기가 끝난다
    let mut child = match child {
        Ok(c) => c,
        Err(e) => return (127, format!("cargo 를 띄우지 못했다: {e}")),
    };
    let mut buf = Vec::new();
    let _ = reader.read_to_end(&mut buf);
    let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(1);
    (code, text(&buf))
}

fn target_args(t: &str) -> Vec<String> {
    match t {
        "lib" => vec!["--lib".into()],
        "bins" => vec!["--bins".into()],
        _ => vec!["--test".into(), t.into()],
    }
}

/// 실패한 시험 하나: (대상 인자, 시험 이름).
pub type Failure = (Vec<String>, String);

/// 실패한 시험들. 대상을 모르는 실패(실행 파일이 통째로 죽음 등)가 있으면 None.
pub fn failures(out: &str) -> Option<Vec<Failure>> {
    let run_rx = Regex::new(r"^Running (unittests )?(\S+)").ok()?;
    let tgt_rx = Regex::new(r"^tests/([^/]+?)(?:\.rs|/main\.rs)$").ok()?;
    let fail_rx = Regex::new(r"^test (.+) \.\.\. FAILED$").ok()?;
    let named_rx = Regex::new(r"`(?:-p \S+ )?(--test \S+|--lib|--bins|--bin \S+|--doc)`").ok()?;
    let mut cur: Option<Vec<String>> = None;
    let mut found: Vec<Failure> = Vec::new();
    let mut bad_bins = 0usize;
    for line in out.lines() {
        let s = line.trim();
        if let Some(c) = run_rx.captures(s) {
            let path = c[2].replace('\\', "/"); // 윈도의 cargo 는 tests\x.rs 로 찍는다
            cur = if c.get(1).is_some() {
                let kind = if path.ends_with("lib.rs") {
                    "--lib"
                } else {
                    "--bins"
                };
                Some(vec![kind.to_string()])
            } else {
                tgt_rx
                    .captures(&path)
                    .map(|t| vec!["--test".to_string(), t[1].to_string()])
            };
            continue;
        }
        if s.starts_with("Doc-tests ") {
            cur = Some(vec!["--doc".to_string()]);
            continue;
        }
        if let Some(f) = fail_rx.captures(s) {
            match &cur {
                Some(c) if c.as_slice() != ["--doc"] => found.push((c.clone(), f[1].to_string())),
                _ => return None,
            }
        }
        if s.starts_with("test result: FAILED") {
            bad_bins += 1;
        }
    }
    // cargo 가 실패했다고 적은 대상(`--test x` · `--lib` …)마다 FAILED 시험이 있어야 한다.
    // 실행 파일이 통째로 죽었거나 컴파일이 깨진 대상이 섞이면 다시 돌리지 않는다(진짜 실패).
    let named: BTreeSet<Vec<String>> = named_rx
        .captures_iter(out)
        .map(|c| {
            let a = &c[1];
            if a.starts_with("--bin") {
                vec!["--bins".to_string()]
            } else {
                a.split_whitespace().map(String::from).collect()
            }
        })
        .collect();
    let have: BTreeSet<Vec<String>> = found.iter().map(|(t, _)| t.clone()).collect();
    if found.is_empty() || named.is_empty() || !named.is_subset(&have) || bad_bins < have.len() {
        return None;
    }
    Some(found)
}

fn note_flaky(root: &Path, m: &str, name: &str) {
    let path = root.join(".pipeline/flaky.json");
    let mut d = match std::fs::read(&path) {
        Ok(b) => J::parse_obj(&String::from_utf8_lossy(&b)),
        Err(_) => J::Obj(Vec::new()),
    };
    let k = format!("{} {name}", pkg(m));
    let mut e = d
        .get(&k)
        .cloned()
        .unwrap_or_else(|| J::Obj(vec![("count".into(), J::Num(0.into()))]));
    let count = match e.get("count") {
        Some(J::Num(n)) => n.as_i64().unwrap_or(0),
        _ => 0,
    };
    e.set("count", J::Num((count + 1).into()));
    e.set("last", J::Str(Ctx::new(root).local_now()));
    d.set(&k, e);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir(dir);
    }
    let _ = std::fs::write(&path, d.dump());
}

fn tail(out: &str, n: usize) -> String {
    let lines: Vec<&str> = out.trim().lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

fn sum_passed(out: &str) -> u64 {
    Regex::new(r"test result: ok\. (\d+) passed").map_or(0, |rx| {
        rx.captures_iter(out)
            .filter_map(|c| c[1].parse::<u64>().ok())
            .sum()
    })
}

/// 한 모듈의 시험. (통과?, 알림, 흔들린 시험들)
fn one(root: &Path, m: &str, targets: &[String]) -> (bool, String, Vec<String>) {
    let mut cmd: Vec<String> = vec!["test".into(), "-p".into(), pkg(m)];
    cmd.extend(targets.iter().flat_map(|t| target_args(t)));
    cmd.push("--no-fail-fast".into());
    let (code, out) = run(root, &cmd);
    if code == 0 {
        return (true, format!("통과 {}개", sum_passed(&out)), Vec::new());
    }
    let mut msg = tail(&out, 60);
    let risk = RISK.contains(&m);
    // (보안 검토 3) 돈 · 안전 모듈은 혼자 다시 돌려 통과로 치지 않는다 — 병렬에서만 터지는 동시성 결함일 수 있다.
    let fails = match failures(&out) {
        Some(f) if f.len() <= FLAKY_MAX && !risk => f,
        other => {
            if risk && other.is_some() {
                msg.push_str("\n(돈 · 안전 모듈이라 흔들림 다시 돌리기를 하지 않는다)");
            }
            return (false, msg, Vec::new());
        }
    };
    let ok_rx = Regex::new(r"test result: ok\. ([1-9]\d*) passed").ok();
    let mut flaky = Vec::new();
    for (args, name) in fails {
        let mut again: Vec<String> = vec!["test".into(), "-p".into(), pkg(m)];
        again.extend(args);
        again.extend(["--".to_string(), "--exact".to_string(), name.clone()]);
        let (c2, o2) = run(root, &again);
        let ran = ok_rx.as_ref().is_some_and(|rx| rx.is_match(&o2));
        if c2 != 0 || !ran {
            msg.push_str(&format!("\n(혼자 다시 돌려도 실패: {name})"));
            return (false, msg, Vec::new());
        }
        flaky.push(name);
    }
    (true, "통과(흔들림 다시 돌림)".to_string(), flaky)
}

fn parse_mods(args: &[String]) -> Vec<(String, Vec<String>)> {
    args.iter()
        .map(|a| {
            let (m, t) = a.split_once(':').unwrap_or((a.as_str(), ""));
            let ts = t.split(',').filter(|x| !x.is_empty()).map(String::from);
            (m.to_string(), ts.collect())
        })
        .collect()
}

/// 뿌리 `root` 에서 돌린다. 표준 출력 줄은 `emit` 으로 낸다(쓰는 법은 표준 오류).
pub fn run_with(root: &Path, args: &[String], emit: &mut dyn FnMut(&str)) -> i32 {
    let mut args = args;
    let mut out_file = None;
    if args.first().map(String::as_str) == Some("--out") {
        let Some(f) = args.get(1) else {
            crate::common::say_err("--out 에는 파일이 필요하다");
            return 1;
        };
        out_file = Some(std::path::PathBuf::from(f));
        args = &args[2..];
    }
    let mods = parse_mods(args);
    if mods.is_empty() {
        crate::common::say_err(
            "쓰는 법: cargo xtask cargo-tests [--out <파일>] <모듈>[:<대상>,…] …",
        );
        return 2;
    }
    let mut build: Vec<String> = vec!["test".into(), "--no-run".into()];
    for (m, _) in &mods {
        build.extend(["-p".to_string(), pkg(m)]);
    }
    let (code, out) = run(root, &build);
    if code != 0 {
        emit("✗ 3 테스트: 컴파일 안 됨 — 고치기: 아래 오류를 고친다");
        emit(&tail(&out, 40));
        return 1;
    }
    let (mut ok_mods, mut fail) = (Vec::new(), 0);
    for (m, targets) in &mods {
        let (good, msg, flaky) = one(root, m, targets);
        let scope = if targets.is_empty() {
            String::new()
        } else {
            format!(" ({})", targets.join(" · "))
        };
        if good {
            emit(&format!("✓ 3 테스트: {m}{scope} — {msg}"));
            for name in &flaky {
                emit(&format!(
                    "  흔들림: {name} — 혼자 다시 돌려 통과 (.pipeline/flaky.json 에 쌓음)"
                ));
                note_flaky(root, m, name);
            }
            // (보안 검토 3) 흔들림으로 통과한 결과는 캐시에 적지 않는다(다음에도 다시 돈다).
            if flaky.is_empty() {
                ok_mods.push(m.clone());
            }
        } else {
            fail = 1;
            emit(&format!(
                "✗ 3 테스트: {m}{scope} — 고치기: 아래 실패한 시험을 본다. 잠긴 시험은 고치지 않고 src 를 고친다"
            ));
            emit(&msg);
        }
    }
    if let Some(f) = out_file {
        let body: String = ok_mods.iter().map(|m| format!("{m}\n")).collect();
        let _ = std::fs::write(f, body);
    }
    fail
}
