//! ✓ · ✗ 줄과 실패 표시(옛 verify.sh 의 `ok` · `bad` · `run` · `run_fix`).

use std::process::Command;

use crate::common::say;

use super::sys::{capture, tail};

/// 검사 한 번의 상태: 하나라도 ✗ 이면 실패.
#[derive(Debug, Default)]
pub struct Report {
    /// ✗ 가 하나라도 있었는가.
    pub failed: bool,
}

impl Report {
    /// `✓ <이름>`.
    pub fn ok(&self, name: &str) {
        say(&format!("✓ {name}"));
    }

    /// `✗ <이름>` 그리고 실패로 적는다.
    pub fn bad(&mut self, name: &str) {
        say(&format!("✗ {name}"));
        self.failed = true;
    }

    /// 명령을 돌려 통과면 ✓, 실패면 ✗ 와 출력 끝 60줄. 통과했는가를 돌려준다.
    pub fn run(&mut self, name: &str, c: Command) -> bool {
        self.run_with(name, None, || {
            let (code, out) = capture(c);
            (code == 0, out)
        })
    }

    /// 실패하면 고치는 법을 함께 말한다.
    pub fn run_fix(&mut self, name: &str, fix: &str, c: Command) -> bool {
        self.run_with(name, Some(fix), || {
            let (code, out) = capture(c);
            (code == 0, out)
        })
    }

    /// 판정 함수(통과?, 출력)를 돌려 ✓ · ✗ 를 적는다.
    pub fn run_with(
        &mut self,
        name: &str,
        fix: Option<&str>,
        f: impl FnOnce() -> (bool, String),
    ) -> bool {
        let (good, out) = f();
        if good {
            self.ok(name);
            return true;
        }
        match fix {
            Some(fx) => self.bad(&format!("{name} — 고치기: {fx}")),
            None => self.bad(name),
        }
        say(&tail(&out, 60));
        false
    }
}
