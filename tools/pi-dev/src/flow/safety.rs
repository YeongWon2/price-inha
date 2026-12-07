//! 안전망: 전체 검사(2026-12-07 결정 12 · 14). push 전 관문 · 릴리스 앞 검사는 바뀐 파일이 닿는 검사만 고른다.
//! 고르기가 놓친 깨짐은 가끔 돌리는 이 전체 검사가 잡는다. GitHub CI는 쓰지 않으므로(결정 10) 내 컴퓨터에서 손으로
//! 돌리고(`cargo pi nightly full`), 관문 · 릴리스는 막지 않고 오래됐을 때 한 줄로 알린다.
//!
//! 기본은 통과 캐시를 쓴다: 캐시는 검사 단위의 입력 지문과 그때 돈 시험 대상을 적으므로, 고르기로 일부만 돈
//! 크레이트는 전부가 다시 돌고 같은 입력으로 전부 통과한 것은 건너뛴다 — 고르기가 놓친 것만 돈다.
//! 캐시 자체를 믿지 않을 때만 `--no-cache`(전부 다시, 무겁다).

use crate::core::args::Args;
use crate::core::{Repo, git, util};
use crate::flow::verify;

/// 마지막 전체 검사 뒤 이만큼 커밋이 쌓이면 알린다.
pub const STALE_AFTER: usize = 20;
const STATE: &str = "full.ok";

/// `cargo pi nightly full [--no-cache]`: 깨끗한 작업 트리에서 전체를 돌리고, 통과하면 그 커밋을 적는다.
/// 통과한 검사는 통과 캐시에도 적히므로 다음 관문은 같은 입력을 다시 돌지 않는다.
pub fn full(repo: &Repo, no_cache: bool) -> bool {
    let dirty = git::run(&repo.root, &["status", "--porcelain"]).stdout;
    if !dirty.trim().is_empty() {
        println!(
            "✗ 안전망: 작업 트리가 깨끗하지 않다 — 고치기: 커밋하거나 치운 뒤 다시 돌린다(어느 커밋을 본 것인지 적어야 한다)"
        );
        return false;
    }
    let head = git::rev(&repo.root, "HEAD").unwrap_or_default();
    let how = if no_cache { "캐시 없이 전부" } else { "통과 캐시로 고르기가 건너뛴 것만" };
    println!("안전망: 전체 검사({how}) — {}", short(&head));
    let mut args = vec!["--full".to_string()];
    args.extend(no_cache.then(|| "--no-cache".to_string()));
    let ok = verify::run(repo, Args::new(args)) == 0;
    if !ok {
        println!(
            "✗ 안전망 실패 — 고치기: 위 ✗ 을 고친다. 관문이 통과시킨 커밋이면 영향 범위 고르기가 놓친 것이니, 놓친 파일 → 검사 연결을 검사기에 더한다"
        );
        return false;
    }
    if let Err(e) = util::write(&repo.state(STATE), &format!("{head} {}\n", util::now_unix())) {
        println!("✗ 안전망 기록을 쓰지 못했다: {e}");
        return false;
    }
    println!("✓ 안전망 통과 — {} 기록(.pipeline/{STATE})", short(&head));
    true
}

/// 마지막 전체 검사 뒤 쌓인 커밋 수. 기록이 없거나 지금 줄기에 없으면 `None`.
fn behind(repo: &Repo) -> Option<usize> {
    let text = util::read(&repo.state(STATE)).ok()?;
    let sha = text.split_whitespace().next()?;
    if !git::run(&repo.root, &["merge-base", "--is-ancestor", sha, "HEAD"]).ok() {
        return None;
    }
    git::out(&repo.root, &["rev-list", "--count", &format!("{sha}..HEAD")]).ok()?.trim().parse().ok()
}

/// 알림 글(필요 없으면 `None`).
#[must_use]
pub fn message(behind: Option<usize>) -> Option<String> {
    let fix = "쉴 때 cargo pi nightly full 을 돌린다(고르기가 건너뛴 검사만 돈다 — 놓친 깨짐을 잡는다)";
    match behind {
        None => Some(format!("안전망: 전체 검사를 지금 줄기에서 돌린 기록이 없다 — {fix}")),
        Some(n) if n >= STALE_AFTER => Some(format!("안전망: 마지막 전체 검사 뒤 {n}커밋 — {fix}")),
        Some(_) => None,
    }
}

/// 관문 · 릴리스 끝에 한 줄로 알린다(막지 않는다).
pub fn notice(repo: &Repo) {
    if let Some(m) = message(behind(repo)) {
        println!("{m}");
    }
}

fn short(sha: &str) -> &str {
    sha.get(..8).unwrap_or(sha)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_only_when_missing_or_stale() {
        assert!(message(None).is_some_and(|m| m.contains("기록이 없다")));
        assert!(message(Some(STALE_AFTER - 1)).is_none());
        assert!(message(Some(STALE_AFTER)).is_some_and(|m| m.contains("20커밋")));
    }
}
