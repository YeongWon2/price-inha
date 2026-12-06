//! 가격인하 개발 도구 CLI(`cargo pi`). 설계: `docs/dev/cli.md`.
//!
//! 층: `core` → `model` → `check` → `flow` → 여기(PD8). 아래 층이 위 층을 쓰면 `tests/layers.rs`가 막는다.

mod check;
mod core;
mod flow;
mod model;

use crate::core::Repo;
use crate::core::args::Args;

const HELP: &str = "\
가격인하 개발 도구 — 저장소 루트에서 `cargo pi <명령>` (docs/dev/cli.md)

검사 · 관문
  verify [--full|--affected] [--no-cache] [--base R] [--focus M] [--wip M] [모듈…]   G2 기계 검사
  red <모듈> [--lock] [--base R]                 G1 red 확인
  arch [--only d1,d2]                            아키텍처 · 컨벤션 규칙
  test <모듈>[:대상,…]…                          cargo 시험(흔들림 다시 돌리기)
  affected plan|deps …                           영향 범위
  supply [--since R] [--head R] [--all] [--days N]   공급망 발행일
  gate pre-push                                  push 전 관문(stdin: git이 주는 ref 줄)
  selftest                                       검사기 자체 시험
파이프라인 · 작업
  pipeline <status|next|prompt|start|scope|gate|gate-batch|lock|review|resume|reopen|amend|tidy|flaky|cache …>
  status · next · cache clear                    pipeline 줄임
  task <new|check|fill|test|done|add|note|edit-note|remove-note|move|close> …
  hook <session-start|prompt|pre-edit|pre-bash|pre-agent|agent-start|agent-stop>   Claude Code 훅(stdin JSON)
릴리스 · 측정
  release [--dry-run] [--verified] [--target T]
  release-all <판> [--dry-run]                   (맥 전용)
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
        "red" => flow::red::run(repo, args),
        "arch" => check::arch::run(repo, args),
        "test" => check::cargo_tests::run(repo, args),
        "affected" => flow::affected::run(repo, args),
        "supply" => check::supply::run(repo, args),
        "gate" => flow::gate::run(repo, args),
        "selftest" => flow::selftest::run(repo, args),
        "pipeline" => flow::pipeline::run(repo, args),
        "status" | "next" | "cache" => {
            let mut v = vec![cmd.to_string()];
            v.extend(args.raw());
            flow::pipeline::run(repo, Args::new(v))
        }
        "task" => flow::task::run(repo, args),
        "hook" => flow::hook::run(repo, args),
        "release" => flow::release::run(repo, args),
        "release-all" => flow::release::run_all(repo, args),
        "test-install" => flow::install_test::run(repo, args),
        "nightly" => flow::nightly::run(repo, args),
        other => {
            println!("모르는 명령: {other}\n");
            print!("{HELP}");
            2
        }
    }
}

/// 아직 옮기지 않은 명령.
pub(crate) fn not_yet(name: &str) -> i32 {
    println!("✗ `{name}`은 아직 옮기는 중 — 고치기: 옛 scripts/ 명령을 쓴다(docs/dev/cli.md 3장)");
    2
}
