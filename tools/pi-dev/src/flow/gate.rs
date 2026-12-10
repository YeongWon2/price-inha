//! 로컬 pre-push 관문(QMIT 결정 4, 옛 `.githooks/pre-push`). pipeline.md 5장.
//! push되는 커밋마다 순서 판정(결정 22), push되는 범위의 영향 범위 verify, 커밋 종류별 red 증명(결정 23), lock이 바뀌었으면 공급망 발행일 · 보안 공지. 실패하면 push를 막는다.
//!
//!   cargo pi gate pre-push     (git이 표준 입력으로 `<로컬 ref> <로컬 sha> <원격 ref> <원격 sha>` 줄을 준다)

use std::io::BufRead;

use crate::check::supply;
use crate::core::args::Args;
use crate::core::git::is_zero as zero;
use crate::core::proc::{Cmd, have};
use crate::core::{Repo, git};
use crate::flow::verify;

/// `cargo pi gate pre-push`.
pub fn run(repo: &Repo, mut a: Args) -> i32 {
    match a.next().as_deref() {
        Some("pre-push") => {}
        Some("red") => {
            // push 없이 red 증명만 돌려 본다(결정 23).
            let (Ok(base), Ok(head)) = (a.value("--base"), a.value("--head")) else {
                eprintln!("쓰는 법: cargo pi gate red [--base R] [--head H]");
                return 2;
            };
            let base = base.unwrap_or_else(|| "origin/main".into());
            let head = head.unwrap_or_else(|| "HEAD".into());
            return i32::from(crate::flow::red::prove(repo, &base, &head));
        }
        _ => {
            eprintln!("쓰는 법: cargo pi gate pre-push   (git 의 pre-push 훅이 부른다)");
            eprintln!("        cargo pi gate red [--base R] [--head H]   (push 없이 red 증명만)");
            return 2;
        }
    }
    // 도장이 없으면 G2가 어차피 실패한다 — 시험을 몇 분 돌리기 전에 바로 멈춘다.
    if !verify::selftest_stamped(repo) {
        println!("✗ 0 검사기 자체 시험이 없거나 낡았다 — 고치기: cargo pi selftest 를 돌려 통과시킨다");
        println!("pre-push 관문 실패 — 시험을 돌리기 전에 멈췄다(push를 막았다).");
        return 1;
    }
    let mut fail = false;
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let f: Vec<&str> = line.split_whitespace().collect();
        let (Some(lsha), rsha) = (f.get(1).copied(), f.get(3).copied().unwrap_or("")) else { continue };
        if zero(lsha) {
            continue; // 지우는 push는 검사할 것이 없다
        }
        let base = if !rsha.is_empty() && !zero(rsha) { rsha.to_string() } else { "origin/main".to_string() };
        println!("pre-push 관문: 기준 {base}");
        fail |= order_check(repo, &base, lsha);
        let args = Args::new(vec!["--affected".into(), "--base".into(), base.clone()]);
        if verify::run(repo, args) != 0 {
            fail = true;
        }
        // red 증명(결정 23)은 기준 커밋을 따로 빌드해 무겁다 — 앞 검사가 통과했을 때만 돈다.
        if !fail {
            fail |= crate::flow::red::prove(repo, &base, lsha);
        }
        fail |= lock_checks(repo, &base, lsha);
    }
    if fail {
        println!();
        println!("pre-push 관문 실패 — push를 막았다. 위 ✗ 안내대로 고치고 다시 push한다.");
        println!("흔들리는 시험 때문이면 cargo pi verify --affected --base origin/main 을 다시 돌려 확인한다.");
        return 1;
    }
    0
}

/// push하는 커밋마다 수정 전 훅과 같은 순서 판정(결정 22). 막으면 true.
fn order_check(repo: &Repo, base: &str, lsha: &str) -> bool {
    match crate::flow::order::push::check(repo, base, lsha) {
        Ok(lines) if lines.is_empty() => {
            println!("✓ 순서 (push하는 커밋마다 수정 전 훅과 같은 판정)");
            false
        }
        Ok(lines) => {
            for l in &lines {
                println!("✗ {l}");
            }
            true
        }
        Err(e) => {
            println!("- 경고: 순서 판정을 하지 못했다({e})");
            false
        }
    }
}

/// lock 파일이 바뀐 push에서만: 공급망 발행일(결정 8)과 보안 공지(RustSec). 네트워크가 없으면 경고만. 실패면 true.
fn lock_checks(repo: &Repo, base: &str, lsha: &str) -> bool {
    let npm = format!("{}/*/package-lock.json", repo.modules_parent());
    let changed = git::run(&repo.root, &["diff", "--name-only", base, lsha, "--", "Cargo.lock", &npm]);
    if changed.stdout.trim().is_empty() {
        return false;
    }
    let show = |rev: &str, f: &str| git::run(&repo.root, &["show", &format!("{rev}:{f}")]).stdout;
    let own_only = changed.stdout.lines().all(|f| {
        f == "Cargo.lock"
            && crate::flow::affected::fp::without_own_versions(f, &show(base, f))
                == crate::flow::affected::fp::without_own_versions(f, &show(lsha, f))
    });
    if own_only {
        println!("건너뜀: 공급망 발행일 · 보안 공지 — 까닭(Cargo.lock 에서 우리 크레이트 판만 바뀜)");
        return false;
    }
    let mut fail = false;
    let sargs = Args::new(vec!["--since".into(), base.into(), "--head".into(), lsha.into()]);
    match supply::run(repo, sargs) {
        0 => {}
        3 => println!(
            "- 경고: 발행일을 확인하지 못했다(네트워크). 네트워크가 되면 cargo pi supply --since {base} 를 돌린다"
        ),
        _ => fail = true,
    }
    if !have("cargo-deny") {
        println!("- 경고: cargo-deny 가 없어 보안 공지 검사를 건너뛴다");
        return fail;
    }
    let o = Cmd::new("cargo").cwd(&repo.root).args(["deny", "check", "advisories"]).run_merged();
    if o.ok() {
        println!("✓ 보안 공지 (cargo deny check advisories)");
        return fail;
    }
    let low = o.stdout.to_lowercase();
    if ["fetch", "network", "resolve host", "timed out"].iter().any(|w| low.contains(w)) {
        println!("- 경고: 보안 공지를 받지 못했다(네트워크). 네트워크가 되면 cargo pi nightly audit 를 돌린다");
        return fail;
    }
    for l in o.stdout.lines().filter(|l| l.starts_with("error") || l.starts_with("warning")).take(20) {
        println!("{l}");
    }
    println!(
        "✗ 보안 공지 — 고치기: 판을 올리거나 결정 문서에 수용 사유를 적고 deny.toml · .cargo/audit.toml 에 같은 사유로 더한다"
    );
    true
}
