//! 명령 띄우기 · 찾기 · 하위 명령 부르기 · 작업 트리 지문. bash 없이 `std::process`로 부른다.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sha2::{Digest, Sha256};

/// `PATH`에서 실행 파일을 찾는다. 윈도는 `PATHEXT`의 확장자를 붙여 본다(`npm` → `npm.cmd`).
pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string())
            .split(';')
            .filter(|e| !e.is_empty())
            .map(str::to_string)
            .collect()
    } else {
        vec![String::new()]
    };
    for dir in std::env::split_paths(&path) {
        for ext in &exts {
            let p = dir.join(format!("{name}{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// 프로그램 이름으로 명령을 만든다(찾으면 찾은 경로, 못 찾으면 이름 그대로). 작업 폴더는 `dir`.
pub fn cmd(dir: &Path, program: &str, args: &[String]) -> Command {
    let prog = which(program).unwrap_or_else(|| PathBuf::from(program));
    let mut c = Command::new(prog);
    c.args(args).current_dir(dir);
    c
}

/// 글자 목록을 `String` 목록으로.
pub fn strs(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| (*s).to_string()).collect()
}

/// 돌려서 (끝 코드, 표준 출력 + 표준 오류)를 받는다. 줄 끝은 LF 로 맞춘다. 띄우지 못하면 127.
pub fn capture(mut c: Command) -> (i32, String) {
    c.stdin(Stdio::null());
    match c.output() {
        Ok(o) => {
            let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
            text.push_str(&String::from_utf8_lossy(&o.stderr));
            (o.status.code().unwrap_or(1), text.replace("\r\n", "\n"))
        }
        Err(e) => (127, format!("{:?} 를 띄우지 못했다: {e}", c.get_program())),
    }
}

/// 출력을 그대로 흘리며 돌린다. 끝 코드를 돌려준다(띄우지 못하면 127).
pub fn stream(mut c: Command) -> i32 {
    c.stdin(Stdio::null());
    match c.status() {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            crate::common::say(&format!("{:?} 를 띄우지 못했다: {e}", c.get_program()));
            127
        }
    }
}

/// 같은 xtask 실행 파일의 하위 명령(`affected` · `cargo-tests` · `check-arch` · `supply` · `test-install`).
///
/// 옮기는 동안만: 환경 변수 `XTASK_LEGACY_SUB=1`이면 옛 스크립트(`scripts/<x>.py` · `scripts/test-install.sh`)를
/// 부른다 — 다른 하위 명령이 아직 뼈대일 때 옛 하네스와 판정을 대조하려고 둔 길이다.
pub fn sub(root: &Path, name: &str, args: &[String]) -> Command {
    if std::env::var("XTASK_LEGACY_SUB").as_deref() == Ok("1") {
        if name == "test-install" {
            let mut a = strs(&["scripts/test-install.sh"]);
            a.extend_from_slice(args);
            return cmd(root, "bash", &a);
        }
        let mut a = vec![format!("scripts/{}.py", name.replace('-', "_"))];
        if name == "check-arch" {
            a = strs(&["scripts/check_arch.py"]);
        }
        a.extend_from_slice(args);
        let mut c = cmd(root, "python3.14", &a);
        c.env("PYTHONUTF8", "1").env("PYTHONIOENCODING", "utf-8");
        return c;
    }
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("xtask"));
    let mut c = Command::new(exe);
    c.arg(name).args(args).current_dir(root);
    c
}

/// git 을 뿌리에서 돌린다.
pub fn git(root: &Path, args: &[&str]) -> (i32, String) {
    capture(cmd(root, "git", &strs(args)))
}

/// 글자의 마지막 `n`줄.
pub fn tail(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.trim_end_matches('\n').lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// 글자의 처음 `n`줄.
pub fn head(text: &str, n: usize) -> String {
    text.lines().take(n).collect::<Vec<_>>().join("\n")
}

/// 바이트의 SHA-256 (16진).
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// 작업 트리(커밋 안 된 것 · 새 파일 포함, .gitignore 밖)를 git 트리로 적는다. 진짜 색인은 건드리지 않는다.
/// 못 구하면 빈 글자.
pub fn work_tree(root: &Path) -> String {
    let (_, idx) = git(root, &["rev-parse", "--git-path", "index"]);
    let real = PathBuf::from(idx.trim());
    let real = if real.is_absolute() {
        real
    } else {
        root.join(real)
    };
    let tmp = std::env::temp_dir().join(format!("pi-xtask-index-{}", std::process::id()));
    let have = real.is_file() && std::fs::copy(&real, &tmp).is_ok();
    let with_index = |args: &[&str]| {
        let mut c = cmd(root, "git", &strs(args));
        c.env("GIT_INDEX_FILE", &tmp);
        capture(c)
    };
    if !have {
        with_index(&["read-tree", "HEAD"]);
    }
    with_index(&["add", "-A", "--", "."]);
    let (code, tree) = with_index(&["write-tree"]);
    let _ = std::fs::remove_file(&tmp);
    if code == 0 {
        tree.trim().to_string()
    } else {
        String::new()
    }
}

/// 이번 실행만 쓰는 임시 파일 경로(만들지는 않는다).
pub fn temp_path(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("pi-xtask-{tag}-{}-{nanos}", std::process::id()))
}
