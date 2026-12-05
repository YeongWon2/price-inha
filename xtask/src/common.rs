//! 모듈이 함께 쓰는 것: 출력, 저장소 뿌리, 명령 실행. (옛 scripts/lib.sh 의 몫도 여기 둔다.)

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// 표준 출력에 한 줄(LF). 워크스페이스 린트가 `println!`을 막으므로 이것을 쓴다.
pub fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
}

/// 표준 오류에 한 줄(LF).
pub fn say_err(line: &str) {
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "{line}");
}

/// 저장소 뿌리(이 크레이트 폴더의 부모).
pub fn root() -> PathBuf {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    here.parent().map(PathBuf::from).unwrap_or(here)
}

/// 명령을 뿌리에서 돌려 (끝 코드, 표준 출력 + 표준 오류)를 돌려준다. 띄우지 못하면 끝 코드 127.
pub fn run(program: &str, args: &[&str]) -> (i32, String) {
    let out = Command::new(program)
        .args(args)
        .current_dir(root())
        .stdin(Stdio::null())
        .output();
    match out {
        Ok(o) => {
            let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
            text.push_str(&String::from_utf8_lossy(&o.stderr));
            (o.status.code().unwrap_or(1), text)
        }
        Err(e) => (127, format!("{program} 를 띄우지 못했다: {e}")),
    }
}
