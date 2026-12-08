//! 저장소 맨 위 설정 파일이 바뀌면 그 파일을 읽는 검사만 고른다(2026-12-07 결정 11, 2026-12-08 결정 27).
//!
//! - `Cargo.toml` 공통 의존 · `Cargo.lock`: 판이 바뀐 라이브러리를 쓰는 크레이트만.
//! - `Cargo.toml` 공통 설정(의존 말고) · 컴파일러 판(`rust-toolchain*`): 시험 없이 빌드 · 정적 분석(clippy)만.
//! - 도구 설정(`clippy.toml` · `rustfmt.toml` · `.cargo/config*`): 설정 보호 검사(`CONFIG-GUARD`, 늘 돈다)만.
//! - 못 읽으면 넓히지 않고 멈춘다(`Err`).

use super::{Data, Opts, fp, lock, manifest};
use crate::core::{Repo, git, util};

/// 크레이트 시험과 상관없는 맨 위 파일: 줄 끝 설정 · 공급망 검사(10, 정적 검사라 늘 돈다)만 읽는 것.
const NO_CODE_FILES: [&str; 5] = [".gitignore", "LICENSE", ".gitattributes", "deny.toml", ".cargo/audit.toml"];
/// 도구 설정: 바뀌면 설정 보호 검사만(검사 결과를 바꾸는 설정이면 그 설정을 `[[guard]]`가 지킨다).
pub const TOOL_FILES: [&str; 5] =
    ["clippy.toml", "rustfmt.toml", ".rustfmt.toml", ".cargo/config.toml", ".cargo/config"];

/// 컴파일러 판 파일인가.
fn toolchain(f: &str) -> bool {
    f == "rust-toolchain" || f == "rust-toolchain.toml"
}

/// 맨 위 파일 `f`를 `d`에 반영했으면 `Ok(true)`, 이 파일이 아니면 `Ok(false)`, 근거를 못 만들면 `Err(까닭)`(멈춤).
pub(super) fn classify(repo: &Repo, start: &str, o: &Opts, d: &mut Data, f: &str) -> Result<bool, String> {
    if NO_CODE_FILES.contains(&f) {
        return Ok(true);
    }
    if TOOL_FILES.contains(&f) {
        d.tool_cfg.push(f.to_string());
        return Ok(true);
    }
    if toolchain(f) {
        d.build_all.get_or_insert_with(|| "컴파일러 판이 바뀜(빌드 · 정적 분석만)".into());
        return Ok(true);
    }
    if f != "Cargo.toml" && f != "Cargo.lock" {
        return Ok(false);
    }
    if own_versions_only(repo, start, f) {
        return Ok(true); // 판 올리기만(우리 크레이트 판 줄) — 검사 입력이 같다
    }
    // 바뀐 공통 의존 · lock 의존에 닿는 크레이트만.
    let (hit, common) = if f == "Cargo.toml" {
        manifest::touched(repo, start, &d.existing).map_err(|e| format!("{e} — 판이 바뀐 의존을 알 수 없다"))?
    } else {
        (lock::touched(repo, start, &d.existing).map_err(|e| format!("{e} — 판이 바뀐 의존을 알 수 없다"))?, false)
    };
    if common {
        d.build_all.get_or_insert_with(|| "Cargo.toml 의 공통 설정이 바뀜(빌드 · 정적 분석만)".into());
    }
    for c in hit {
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
