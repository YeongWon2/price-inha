//! (옮기는 중) docs/dev/cli.md 2장 대응표.

use crate::core::Repo;
use crate::core::args::Args;

/// `cargo pi` 하위 명령 입구. 종료 코드를 돌려준다.
pub fn run(_repo: &Repo, _args: Args) -> i32 {
    crate::not_yet("release")
}

/// `release-all` 입구(맥 전용, PD14).
pub fn run_all(_repo: &Repo, _args: Args) -> i32 {
    crate::not_yet("release-all")
}
