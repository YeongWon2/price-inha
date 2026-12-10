//! 가격인하 제품 도구(`cargo rel`): 릴리스와 설치 스크립트 시험. 방법론(검사 · 관문 · 작업 흐름)은
//! 실행기(`cargo pi`)가 맡고, 이 도구는 그것을 바깥 명령으로만 부른다(결정 40).

mod core;
mod install_test;
mod release;

use crate::core::Repo;
use crate::core::args::Args;

const HELP: &str = "\
가격인하 제품 도구 — 저장소 루트에서 `cargo rel <명령>`

  release [--dry-run] [--verified] [--target T]
  release-all <판> [--dry-run]                   (어느 컴퓨터든 · 짓기 · 올리기는 릴리스 워크플로)
  release-ci <build <대상>|build mac|build other|publish>   (릴리스 워크플로가 부른다)
  test-install                                   설치 스크립트 시험(`cargo pi verify`가 저장소 검사로 부른다)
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
    match cmd.as_str() {
        "release" => release::run(&repo, args),
        "release-all" => release::run_all(&repo, args),
        "release-ci" => release::run_ci(&repo, args),
        "test-install" => install_test::run(&repo, args),
        other => {
            println!("모르는 명령: {other}\n");
            print!("{HELP}");
            2
        }
    }
}
