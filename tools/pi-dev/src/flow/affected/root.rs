//! 저장소 맨 위 설정 파일이 바뀌면 그 파일을 읽는 검사만 고른다(2026-12-07 결정 11).

use super::{Data, Opts, fp, lock, manifest};
use crate::core::{Repo, git, util};

/// 크레이트 시험과 상관없는 맨 위 파일: 줄 끝 설정 · 공급망 검사(10, 정적 검사라 늘 돈다)만 읽는 것.
const NO_CODE_FILES: [&str; 5] = [".gitignore", "LICENSE", ".gitattributes", "deny.toml", ".cargo/audit.toml"];

/// 맨 위 파일 `f`를 `d`에 반영했으면 `Ok(true)`, 이 파일이 아니면 `Ok(false)`, 전체를 돌아야 하면 `Err(까닭)`.
pub(super) fn classify(repo: &Repo, start: &str, o: &Opts, d: &mut Data, f: &str) -> Result<bool, String> {
    if NO_CODE_FILES.contains(&f) {
        return Ok(true);
    }
    if f == "clippy.toml" {
        d.clippy_all = true; // clippy만 읽는다
        return Ok(true);
    }
    if f != "Cargo.toml" && f != "Cargo.lock" {
        return Ok(false);
    }
    if own_versions_only(repo, start, f) {
        return Ok(true); // 판 올리기만(우리 크레이트 판 줄) — 검사 입력이 같다
    }
    // 바뀐 공통 의존 · lock 의존에 닿는 크레이트만(공통 설정이 바뀌었거나 못 읽으면 전체).
    let hit = if f == "Cargo.toml" { manifest::touched } else { lock::touched };
    for c in hit(repo, start, &d.existing)? {
        if !o.wip.contains(&c) && (o.focus.is_empty() || o.focus.contains(&c)) {
            d.code.insert(c.clone());
            d.deps.insert(c);
        }
    }
    Ok(true)
}

/// `start` 커밋과 작업 트리의 `name`(Cargo.toml · Cargo.lock)이 우리 크레이트 판 줄만 다른가.
fn own_versions_only(repo: &Repo, start: &str, name: &str) -> bool {
    let old = git::run(&repo.root, &["show", &format!("{start}:{name}")]);
    let Ok(now) = util::read(&repo.root.join(name)) else { return false };
    old.ok() && fp::without_own_versions(name, &old.stdout) == fp::without_own_versions(name, &now)
}
