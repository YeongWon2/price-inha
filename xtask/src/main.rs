//! `cargo xtask <명령> [인자…]` — 하네스 입구(결정 38).

use std::process::ExitCode;

const USAGE: &str = "쓰는 법: cargo xtask <명령> [인자…]
  pipeline …        실행기
  verify …          G2 기계 검사
  red <모듈> [--lock] G1 red 확인
  affected …        영향 범위 · 캐시
  cargo-tests …     모듈마다 나눠 시험
  check-arch        아키텍처 · 컨벤션
  supply …          공급망 발행일
  release …         릴리스 묶음
  release-all …     릴리스 한 번에
  nightly …         야간 검사
  test-install      설치 스크립트 시험
  pre-push …        git pre-push 관문";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((cmd, rest)) = args.split_first() else {
        xtask::common::say_err(USAGE);
        return ExitCode::from(2);
    };
    let code = match cmd.as_str() {
        "pipeline" => xtask::pipeline::main(rest),
        "verify" => xtask::verify::main(rest),
        "red" => xtask::red::main(rest),
        "affected" => xtask::affected::main(rest),
        "cargo-tests" => xtask::cargo_tests::main(rest),
        "check-arch" => xtask::arch::main(rest),
        "supply" => xtask::supply::main(rest),
        "release" => xtask::release::main(rest),
        "release-all" => xtask::release::main_all(rest),
        "nightly" => xtask::nightly::main(rest),
        "test-install" => xtask::install_test::main(rest),
        "pre-push" => xtask::prepush::main(rest),
        _ => {
            xtask::common::say_err(USAGE);
            2
        }
    };
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}
