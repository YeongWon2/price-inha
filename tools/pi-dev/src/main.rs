//! 실행기(방법론 도구) CLI(`cargo pi`). 쓰는 법은 `cargo pi --help`와 AGENTS.md.
//!
//! 층: `core` → `model` → `check` → `flow` → 여기(PD8). 아래 층이 위 층을 쓰면 `tests/layers.rs`가 막는다.

mod check;
mod core;
mod flow;
mod model;

use crate::core::Repo;
use crate::core::args::Args;

const HELP: &str = "\
실행기(방법론 도구) — 저장소 루트에서 `cargo pi <명령>` (흐름: AGENTS.md)

검사 · 관문
  verify [--full|--affected] [--no-cache] [--base R] [--focus M] [--wip M] [모듈…]   G2 기계 검사
  arch [--only d1,d2]                            아키텍처 · 컨벤션 규칙
  test <모듈>[:대상,…]…                          cargo 시험(흔들림 다시 돌리기)
  affected plan|deps …                           영향 범위
  supply [--since R] [--head R] [--all] [--days N]   공급망 발행일
  gate pre-push                                  push 전 관문(stdin: git이 주는 ref 줄)
  gate red [--base R] [--head H]                 push 없이 커밋 종류별 red 증명만
  measure [--all] [--keep] [모듈…]               낡은 · 없는 시험 대상만 지나간 함수를 잰다(영향 범위가 쓴다)
  selftest                                       검사기 자체 시험
작업
  task <new|check|fill|test|done|add|note|edit-note|remove-note|move|close> …
  cache clear · flaky                            검사 캐시 지우기 · 흔들린 시험 목록
  hook <session-start|prompt|pre-edit|pre-bash|pre-agent|agent-start|agent-stop>   Claude Code 훅(stdin JSON)
릴리스 · 측정
  release [--dry-run] [--verified] [--target T]
  release-all <판> [--dry-run]                   (어느 컴퓨터든 · 짓기 · 올리기는 릴리스 워크플로)
  release-ci <build <대상>|build mac|build other|publish>   (릴리스 워크플로가 부른다)
  test-install
  nightly <audit|mutants|coverage|stress|e2e|all>
";

fn main() {
    let mut argv: Vec<String> = std::env::args().skip(1).collect();
    let code = dispatch(&mut argv);
    std::process::exit(code);
}

fn dispatch(argv: &mut Vec<String>) -> i32 {
    let Some(cmd) = (!argv.is_empty()).then(|| argv.remove(0)) else {
        print!("{HELP}");
        return 0;
    };
    if matches!(cmd.as_str(), "-h" | "--help" | "help") {
        print!("{HELP}");
        return 0;
    }
    if cmd == "hook" {
        // 훅은 git을 부르지 않는다(PD37): 루트는 훅 입력 · 환경에서 찾는다.
        return flow::hook::main(argv);
    }
    let repo = match Repo::find() {
        Ok(r) => r,
        Err(e) => {
            println!("✗ {e}");
            return 2;
        }
    };
    let args = Args::new(std::mem::take(argv));
    run(&cmd, &repo, args)
}

fn run(cmd: &str, repo: &Repo, args: Args) -> i32 {
    match cmd {
        "verify" => flow::verify::run(repo, args),
        "arch" => check::arch::run(repo, args),
        "test" => check::cargo_tests::run(repo, args),
        "affected" => flow::affected::run(repo, args),
        "supply" => check::supply::run(repo, args),
        "gate" => flow::gate::run(repo, args),
        "measure" => flow::measure::run(repo, args),
        "selftest" => flow::selftest::run(repo, args),
        "cache" => flow::ledger::cache(repo, args),
        "flaky" => flow::ledger::flaky(repo, args),
        "task" => flow::task::run(repo, args),
        "release" => flow::release::run(repo, args),
        "release-all" => flow::release::run_all(repo, args),
        "release-ci" => flow::release::run_ci(repo, args),
        "test-install" => flow::install_test::run(repo, args),
        "nightly" => flow::nightly::run(repo, args),
        other => {
            println!("모르는 명령: {other}\n");
            print!("{HELP}");
            2
        }
    }
}
