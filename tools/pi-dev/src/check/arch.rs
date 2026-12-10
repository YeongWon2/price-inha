//! 아키텍처 · 컨벤션 기계 검사(옛 `scripts/check_arch.py`). 규칙 파일 자리는 저장소 약속(`workflow/project.toml`)이 정한다.
//!
//! 어긴 곳마다 `✗ [규칙 번호] 파일:줄` · `왜:` · `고치기:`를 찍는다(PD16, 바이트 단위로 옛 출력과 같다).
//! 종료 코드: 0 통과, 1 어김, 2 도구 오류.

mod code;
mod deps;
mod guard;
mod py;
mod rules;
mod web;

use std::path::PathBuf;

use crate::core::Repo;
use crate::core::args::Args;

/// 검사 하나가 쓰는 것: 루트, 규칙, 모은 문제.
pub struct Ctx {
    pub root: PathBuf,
    pub rules: rules::V,
    pub problems: Vec<String>,
}

impl Ctx {
    /// 저장소가 선언한 규칙 파일(루트 기준).
    #[must_use]
    pub fn rules_file(&self) -> String {
        crate::core::project::of(&self.root).rules.clone()
    }
}

impl Ctx {
    /// 어긴 곳 하나를 모은다.
    pub fn report(&mut self, rule: &str, at: &str, why: &str, fix: &str) {
        self.problems.push(format!("✗ [{rule}] {at}\n    왜: {why}\n    고치기: {fix}"));
    }
}

/// `cargo pi arch [--only d1,d2] [--root P]`. 종료 코드를 돌려준다.
pub fn run(repo: &Repo, mut args: Args) -> i32 {
    match check(repo, &mut args) {
        Ok(code) => code,
        Err(e) => {
            println!("✗ [TOOL] {e}");
            2
        }
    }
}

fn check(repo: &Repo, args: &mut Args) -> Result<i32, String> {
    let only = args.value("--only")?;
    let root = args.value("--root")?.map_or_else(|| repo.root.clone(), PathBuf::from);
    std::mem::take(args).rest()?;
    let root = py::resolve(&root)?;
    let arch = crate::core::project::of(&root).rules.clone();
    let text = py::read(&root.join(&arch))?;
    let rules = rules::parse(&text).map_err(|e| format!("{arch}: {e}"))?;
    let mut ctx = Ctx { root, rules, problems: Vec::new() };

    // 1. 의존 방향과 바깥 의존
    let meta = match deps::metadata(&ctx.root)? {
        Ok(m) => m,
        Err(manifest) => {
            println!("{manifest}");
            return Ok(1);
        }
    };
    let local = deps::locals(&ctx.root, &meta)?;
    deps::direction(&mut ctx, &local)?;
    deps::workspace(&mut ctx, &local)?;
    web::check(&mut ctx)?;
    deps::banned(&mut ctx, &meta)?;
    // 2. 금지 모양 · 3. 구조 · 4. 크기
    code::patterns(&mut ctx)?;
    code::structure(&mut ctx)?;
    code::limits(&mut ctx)?;
    // 5. 설정 보호 · 넓히기 막기
    guard::config(&mut ctx)?;
    guard::no_widen(&mut ctx);

    let problems = filter_only(ctx.problems, only.as_deref());
    for p in &problems {
        println!("{p}");
    }
    if !problems.is_empty() {
        println!("\n어긴 곳 {}개. 규칙: {arch}", problems.len());
    }
    Ok(i32::from(!problems.is_empty()))
}

/// `--only 폴더,폴더`: 그 폴더의 문제만 남긴다. 전체에 걸친 문제(`Cargo.*` · `docs/`)는 늘 남긴다.
fn filter_only(problems: Vec<String>, only: Option<&str>) -> Vec<String> {
    let dirs: Vec<&str> = only.map_or_default(|o| o.split(',').filter(|d| !d.is_empty()).collect());
    if dirs.is_empty() {
        return problems;
    }
    let mine = |p: &String| {
        let rest = p.split_once("] ").map_or("", |(_, r)| r);
        let at = rest.split('\n').next().unwrap_or("");
        at.starts_with("Cargo.") || at.starts_with("docs/") || dirs.iter().any(|d| at.starts_with(&format!("{d}/")))
    };
    problems.into_iter().filter(mine).collect()
}

#[cfg(test)]
mod tests {
    use super::filter_only;

    #[test]
    fn only_keeps_own_and_global() {
        let p = vec![
            "✗ [A] crates/store/src/lib.rs:1\n    왜: x\n    고치기: y".to_string(),
            "✗ [B] crates/ai/src/\n    왜: x\n    고치기: y".to_string(),
            "✗ [C] Cargo.toml\n    왜: x\n    고치기: y".to_string(),
        ];
        assert_eq!(filter_only(p.clone(), Some("crates/store,")).len(), 2);
        assert_eq!(filter_only(p.clone(), Some("")).len(), 3);
        assert_eq!(filter_only(p, None).len(), 3);
    }
}
