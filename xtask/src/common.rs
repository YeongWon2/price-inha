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

/// 저장소 뿌리. 환경 변수 `XTASK_ROOT`가 있으면 그것(시험 · 하위 프로세스), 없으면 지금 폴더가 든 git 저장소의 맨 위(옛 스크립트가 자기 위치에서 뿌리를 찾던 것과 같은 몫 —
/// 다른 worktree · 시험용 가짜 저장소에서 같은 실행 파일을 돌려도 그 저장소를 본다). git 밖이면 이 크레이트의 부모.
pub fn root() -> PathBuf {
    if let Some(r) = std::env::var_os("XTASK_ROOT").filter(|v| !v.is_empty()) {
        return PathBuf::from(r);
    }
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let fallback = here.parent().map(PathBuf::from).unwrap_or(here);
    let top = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    match top {
        Ok(o) if o.status.success() => {
            let text = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if text.is_empty() {
                fallback
            } else {
                PathBuf::from(text)
            }
        }
        _ => fallback,
    }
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
