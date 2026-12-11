//! price-inha 하네스(결정 38). 옛 `scripts/*.py` · `scripts/*.sh`를 옮긴 것이다.
//! 명령마다 모듈 하나이고, 각 모듈의 `main(args) -> i32`가 종료 코드를 돌려준다.

pub mod affected;
pub mod arch;
pub mod cargo_tests;
pub mod common;
pub mod install_test;
pub mod nightly;
pub mod pipeline;
pub mod prepush;
pub mod red;
pub mod release;
pub mod supply;
pub mod verify;
