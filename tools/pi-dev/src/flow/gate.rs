//! 로컬 관문(QMIT 결정 4 · 2026-12-12 결정 44 · 46). pipeline.md 5장.
//!
//! - 커밋 전(`.githooks/pre-commit`): 몇 초 안에 끝나는 것만 — 모양(cargo fmt) · 비밀 글자 · 검사를 끈 곳 · 잠긴 시험.
//! - push 전(`.githooks/pre-push`): 원격 가지로 나눈다(결정 46).
//!   - 보통 가지(feat/* · fix/* …): 가볍게 — 순서 판정 · 영향 범위의 정적 검사(`verify --affected --light`: fmt · tsc ·
//!     린트 · 규칙, clippy · 시험은 돌리지 않음) · lock이 바뀌었으면 공급망 발행일 · 보안 공지.
//!   - 무거운 가지(`workflow/project.toml` `[gate] heavy_branches`, 기본 main): 배포 전과 같은 무거운 검사.
//!     보호 가지가 없어 main · develop · stage 로 가는 push가 e2e를 돌리는 자리다.
//!   - 태그 · 지우는 push는 건너뛴다.
//! - 배포 전(`cargo rel release`가 부른다): 무겁게 — 검사기 자체 시험 · 순서 판정 · 영향 범위 전체 verify(시험 · e2e ·
//!   설치 시험 · cargo-deny) · red 증명(결정 23) · 공급망. 시험 · e2e · red 증명은 여기서만 돈다.
//!
//!   cargo pi gate pre-commit
//!   cargo pi gate pre-push     (git이 표준 입력으로 `<로컬 ref> <로컬 sha> <원격 ref> <원격 sha>` 줄을 준다)
//!   cargo pi gate pre-release [--base R]   (R이 없으면 전체 — 첫 릴리스)

use std::cell::Cell;
use std::io::BufRead;
use std::time::Instant;

use crate::check::supply;
use crate::core::args::Args;
use crate::core::git::is_zero as zero;
use crate::core::proc::{Cmd, have};
use crate::core::{Repo, git};
use crate::flow::verify;

const USAGE: &str = "쓰는 법: cargo pi gate pre-commit                    (git 의 pre-commit 훅이 부른다 — 몇 초)
        cargo pi gate pre-push                      (git 의 pre-push 훅이 부른다 — 가볍게, 시험 없음)
        cargo pi gate pre-release [--base R]        (cargo rel release 가 부른다 — 무겁게, 시험 · e2e · red 증명)
        cargo pi gate red [--base R] [--head H]     (push 없이 red 증명만)";

/// `cargo pi gate …`.
pub fn run(repo: &Repo, mut a: Args) -> i32 {
    match a.next().as_deref() {
        Some("pre-commit") => pre_commit(repo),
        Some("pre-push") => pre_push(repo),
        Some("pre-release") => {
            let Ok(base) = a.value("--base") else {
                eprintln!("{USAGE}");
                return 2;
            };
            pre_release(repo, base.as_deref())
        }
        Some("red") => {
            // push 없이 red 증명만 돌려 본다(결정 23).
            let (Ok(base), Ok(head)) = (a.value("--base"), a.value("--head")) else {
                eprintln!("{USAGE}");
                return 2;
            };
            let base = base.unwrap_or_else(|| "origin/main".into());
            let head = head.unwrap_or_else(|| "HEAD".into());
            i32::from(crate::flow::red::prove(repo, &base, &head))
        }
        _ => {
            eprintln!("{USAGE}");
            2
        }
    }
}

/// 커밋 전: 몇 초 안에 끝나는 검사만. 시험 · clippy는 돌리지 않는다.
fn pre_commit(repo: &Repo) -> i32 {
    let t0 = Instant::now();
    let mut r = verify::Run { repo, fail: false, plan_tree: String::new(), mark: Cell::new(t0), light: true };
    r.run("1 모양 (cargo fmt)", &r.cargo().args(["fmt", "--all", "--check"]));
    let mods = crate::model::Graph::load(repo).map_or_default(|g| g.order);
    verify::statics::locked(&mut r, &mods);
    verify::statics::secrets(&mut r);
    verify::statics::off(&mut r, &[]);
    println!();
    if r.fail {
        println!("커밋 전 관문 실패 — 위 ✗ 안내대로 고치고 다시 커밋한다(cargo fmt --all 로 모양은 바로 고친다).");
        return 1;
    }
    println!(
        "커밋 전 관문 통과 ({}) — 시험은 배포 전 관문(cargo pi gate pre-release)이 돌린다",
        crate::core::util::took(t0.elapsed())
    );
    0
}

/// push 한 줄을 어떻게 볼지.
#[derive(Debug, PartialEq, Eq)]
pub enum Push {
    /// 지우는 push · 태그 push — 볼 코드가 없다.
    Skip,
    /// 보통 가지: 가볍게(시험 · clippy · e2e 없음).
    Light,
    /// 무거운 가지(`[gate] heavy_branches`): 배포 전 관문과 같은 검사.
    Heavy,
}

/// git이 준 push 한 줄(`<로컬 ref> <로컬 sha> <원격 ref> <원격 sha>`)의 원격 ref로 검사 무게를 정한다.
#[must_use]
pub fn push_kind(remote_ref: &str, lsha: &str, heavy: &[String]) -> Push {
    if zero(lsha) || remote_ref.starts_with("refs/tags/") {
        return Push::Skip;
    }
    let branch = remote_ref.strip_prefix("refs/heads/").unwrap_or(remote_ref);
    if crate::core::project::heavy_branch(heavy, branch) { Push::Heavy } else { Push::Light }
}

/// push 전: 원격 가지로 갈래를 나눈다(2026-12-12 결정 46). 보통 가지는 가볍게 — 순서 판정 · 영향 범위의 정적 검사
/// (fmt · tsc · 린트 · 규칙, clippy 없음) · lock 검사. 무거운 가지(main · develop · stage 등)는 배포 전 관문과 같은 검사.
fn pre_push(repo: &Repo) -> i32 {
    let heavy_list = crate::core::project::of(&repo.root).heavy_branches.clone();
    let mut fail = false;
    let mut heavy_ran = false;
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let f: Vec<&str> = line.split_whitespace().collect();
        let (Some(lsha), rref, rsha) =
            (f.get(1).copied(), f.get(2).copied().unwrap_or(""), f.get(3).copied().unwrap_or(""))
        else {
            continue;
        };
        let base = if !rsha.is_empty() && !zero(rsha) { rsha.to_string() } else { "origin/main".to_string() };
        match push_kind(rref, lsha, &heavy_list) {
            Push::Skip => {}
            Push::Heavy => {
                println!("push 전 관문(무겁게 — 무거운 가지 {rref}): 기준 {base}");
                heavy_ran = true;
                fail |= heavy(repo, Some(&base), lsha);
            }
            Push::Light => {
                println!("push 전 관문(가볍게 — {rref}): 기준 {base}");
                fail |= order_check(repo, &base, lsha);
                let args = Args::new(vec!["--affected".into(), "--light".into(), "--base".into(), base.clone()]);
                if verify::run(repo, args) != 0 {
                    fail = true;
                }
                fail |= lock_checks(repo, &base, lsha);
            }
        }
    }
    if fail {
        println!();
        println!("push 전 관문 실패 — push를 막았다. 위 ✗ 안내대로 고치고 다시 push한다.");
        return 1;
    }
    if heavy_ran {
        println!("push 전 관문 통과(무겁게 — 시험 · e2e · red 증명까지)");
    } else {
        println!(
            "push 전 관문 통과 — clippy · 시험 · e2e는 무거운 가지({})에 push할 때와 배포 전 관문이 돌린다",
            heavy_list.join(" · ")
        );
    }
    0
}

/// 배포 전: 무겁게. 무거운 가지 push와 같은 검사.
/// `base`가 없으면(첫 릴리스) 전체 verify를 돌리고 순서 판정 · red 증명 · lock 검사는 견줄 기준이 없어 건너뛴다.
fn pre_release(repo: &Repo, base: Option<&str>) -> i32 {
    println!(
        "배포 전 관문(무겁게): {}",
        base.map_or_else(|| "전체 — 직전 릴리스 태그 없음".to_string(), |b| format!("기준 {b}"))
    );
    let fail = heavy(repo, base, "HEAD");
    println!();
    if fail {
        println!("배포 전 관문 실패 — 릴리스를 멈췄다. 위 ✗ 안내대로 고치고 다시 돌린다.");
        println!("흔들리는 시험 때문이면 cargo pi verify --affected --base <직전 태그> 를 다시 돌려 확인한다.");
        return 1;
    }
    println!("배포 전 관문 통과");
    0
}

/// 무거운 검사: 자체 시험 도장(낡았으면 바로 돌린다) → 순서 판정 → 영향 범위 전체 verify(clippy · 시험 · e2e) →
/// red 증명 → lock 검사. 실패면 true.
fn heavy(repo: &Repo, base: Option<&str>, head: &str) -> bool {
    if !verify::selftest_stamped(repo) {
        println!("검사기 자체 시험 도장이 없거나 낡아 지금 돌린다(cargo pi selftest)");
        if crate::flow::selftest::run(repo, Args::new(Vec::new())) != 0 {
            println!("✗ 검사기 자체 시험이 통과하지 않았다.");
            return true;
        }
    }
    let mut fail = false;
    if let Some(b) = base {
        fail |= order_check(repo, b, head);
    }
    if verify::run(repo, Args::new(release_verify_args(base))) != 0 {
        fail = true;
    }
    if let Some(b) = base {
        // red 증명(결정 23)은 기준 커밋을 따로 빌드해 무겁다 — 앞 검사가 통과했을 때만 돈다.
        if !fail {
            fail |= crate::flow::red::prove(repo, b, head);
        }
        fail |= lock_checks(repo, b, head);
    }
    fail
}

/// 배포 전 관문이 부르는 verify 인자: 기준이 있으면 그 뒤로 바뀐 것의 영향 범위 전체(시험 포함), 없으면 전체.
#[must_use]
pub fn release_verify_args(base: Option<&str>) -> Vec<String> {
    match base {
        Some(b) => vec!["--affected".into(), "--base".into(), b.into()],
        None => vec!["--full".into()],
    }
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

#[cfg(test)]
mod tests {
    use super::{Push, push_kind, release_verify_args};

    #[test]
    fn push_weight_follows_remote_branch() {
        let h: Vec<String> = ["main", "develop", "stage"].iter().map(|s| (*s).to_string()).collect();
        let sha = "1c4d117aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        assert_eq!(push_kind("refs/heads/main", sha, &h), Push::Heavy);
        assert_eq!(push_kind("refs/heads/develop", sha, &h), Push::Heavy);
        assert_eq!(push_kind("refs/heads/feat/light", sha, &h), Push::Light);
        assert_eq!(push_kind("refs/tags/v1.0.0", sha, &h), Push::Skip, "태그 push는 볼 코드가 없다");
        assert_eq!(push_kind("refs/heads/main", &"0".repeat(40), &h), Push::Skip, "지우는 push");
    }

    #[test]
    fn release_runs_whole_affected_scope_or_everything() {
        assert_eq!(release_verify_args(Some("v0.1.12")), ["--affected", "--base", "v0.1.12"]);
        assert_eq!(release_verify_args(None), ["--full"], "첫 릴리스는 전부");
        assert!(!release_verify_args(Some("v1")).iter().any(|a| a == "--light"), "배포 전은 시험까지 돈다");
    }
}
