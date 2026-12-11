//! verify 명령줄 · 계획 읽기 · pre-push 입력.

use std::io::Write;
use std::process::{Command, Stdio};

use xtask::prepush::push_range;
use xtask::verify::plan::Plan;
use xtask::verify::{Args, parse_args};

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

#[test]
fn args_modules_affected_and_values() {
    let a = parse_args(&s(&[
        "--affected",
        "--base",
        "HEAD~1",
        "--wip",
        "ai,gate",
        "--no-cache",
    ]))
    .unwrap();
    assert_eq!(
        a,
        Args {
            affected: true,
            no_cache: true,
            aff: s(&["--base", "HEAD~1", "--wip", "ai,gate"]),
            picks: vec![],
        }
    );
    assert_eq!(
        parse_args(&s(&["store", "ai"])).unwrap().picks,
        s(&["store", "ai"])
    );
    assert_eq!(parse_args(&s(&["--full"])).unwrap(), Args::default());
}

#[test]
fn args_errors() {
    assert_eq!(
        parse_args(&s(&["--bogus"])).unwrap_err(),
        "모르는 선택: --bogus"
    );
    assert_eq!(
        parse_args(&s(&["nomodule"])).unwrap_err(),
        "모르는 모듈: nomodule"
    );
    assert_eq!(
        parse_args(&s(&["--base"])).unwrap_err(),
        "--base 에는 값이 필요하다"
    );
}

fn xtask(args: &[&str], stdin: &str) -> (i32, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(args)
        .env("PI_SELFTEST", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let o = c.wait_with_output().unwrap();
    let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&o.stderr));
    (o.status.code().unwrap(), text)
}

#[test]
fn bad_usage_exits_2() {
    let (code, out) = xtask(&["verify", "--bogus"], "");
    assert_eq!(code, 2);
    assert!(out.contains("모르는 선택: --bogus"));
    let (code, out) = xtask(&["verify", "nomodule"], "");
    assert_eq!(code, 2);
    assert!(out.contains("모르는 모듈: nomodule"));
}

#[test]
fn red_without_module_fails() {
    let (code, out) = xtask(&["red"], "");
    assert_eq!(code, 1);
    assert!(out.contains("모듈 이름을 준다"));
}

#[test]
fn prepush_with_nothing_to_check_passes() {
    let zeros = "0".repeat(40);
    let line = format!("refs/heads/x {zeros} refs/heads/x {}\n", "a".repeat(40));
    let (code, out) = xtask(&["pre-push", "origin", "url"], &line);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("pre-push 관문: 기준"));
}

#[test]
fn push_range_base() {
    let zeros = "0".repeat(40);
    let l = "1".repeat(40);
    let r = "2".repeat(40);
    let new_branch = format!("refs/heads/x {l} refs/heads/x {zeros}");
    assert_eq!(
        push_range(&new_branch),
        Some(("origin/main".into(), l.clone()))
    );
    let update = format!("refs/heads/x {l} refs/heads/x {r}");
    assert_eq!(push_range(&update), Some((r, l)));
    assert_eq!(
        push_range(&format!("refs/heads/x {zeros} refs/heads/x {zeros}")),
        None
    );
    assert_eq!(push_range(""), None);
}

#[test]
fn plan_reads_shell_quoted_values() {
    let text = "MODE=affected\nTEST_MODS='store ai'\nNOTES='  시험 store: 코드가 바뀜\n캐시: it'\"'\"'s'\nEMPTY=''\nFP_store=abc123\n";
    let p = Plan::parse(text);
    assert_eq!(p.get("MODE"), "affected");
    assert_eq!(p.list("TEST_MODS"), s(&["store", "ai"]));
    assert_eq!(p.get("NOTES"), "  시험 store: 코드가 바뀜\n캐시: it's");
    assert_eq!(p.get("EMPTY"), "");
    assert_eq!(p.get("FP_store"), "abc123");
    assert_eq!(p.get("NONE"), "");
}
