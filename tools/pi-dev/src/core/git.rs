//! git 부르기. 한글 경로를 그대로 받도록 `core.quotePath=false`로 부른다(PD11).

use std::path::Path;

use super::proc::{Cmd, Output};

/// 저장소 루트에서 git을 부른다.
#[must_use]
pub fn cmd(root: &Path) -> Cmd {
    Cmd::new("git").cwd(root).args(["-c", "core.quotePath=false"])
}

/// 결과를 받는다.
#[must_use]
pub fn run(root: &Path, args: &[&str]) -> Output {
    cmd(root).args(args.iter().copied()).run()
}

/// 성공하면 표준 출력(끝 줄바꿈 뺌), 실패하면 오류 글.
pub fn out(root: &Path, args: &[&str]) -> Result<String, String> {
    let o = run(root, args);
    if o.ok() {
        Ok(o.stdout.trim_end_matches('\n').to_string())
    } else {
        Err(format!("git {}: {}", args.join(" "), o.stderr.trim()))
    }
}

/// 줄 목록. 빈 줄은 뺀다.
pub fn lines(root: &Path, args: &[&str]) -> Result<Vec<String>, String> {
    Ok(out(root, args)?.lines().filter(|l| !l.is_empty()).map(str::to_string).collect())
}

/// 커밋을 가리키는 이름인가.
#[must_use]
pub fn is_commit(root: &Path, rev: &str) -> bool {
    run(root, &["rev-parse", "-q", "--verify", &format!("{rev}^{{commit}}")]).ok()
}

/// 이름을 커밋 해시로. 없으면 `None`.
#[must_use]
pub fn rev(root: &Path, rev: &str) -> Option<String> {
    out(root, &["rev-parse", "-q", "--verify", &format!("{rev}^{{commit}}")]).ok()
}

/// 태그가 있는가(packed refs · worktree에서도 맞게 — PD22).
#[must_use]
pub fn tag_exists(root: &Path, tag: &str) -> bool {
    run(root, &["rev-parse", "-q", "--verify", &format!("refs/tags/{tag}")]).ok()
}

/// 지금 폴더에서 저장소 루트를 찾는다.
pub fn toplevel(from: &Path) -> Result<std::path::PathBuf, String> {
    let o = Cmd::new("git").cwd(from).args(["rev-parse", "--show-toplevel"]).run();
    if o.ok() {
        Ok(std::path::PathBuf::from(o.stdout.trim()))
    } else {
        Err("git 저장소 안에서 부른다 — 고치기: 가격인하 저장소 폴더에서 `cargo pi …`".into())
    }
}

/// 다른 쪽 이름이 0으로만 이뤄졌는가(지우는 push · 새 브랜치).
#[must_use]
pub fn is_zero(sha: &str) -> bool {
    !sha.is_empty() && sha.chars().all(|c| c == '0')
}
