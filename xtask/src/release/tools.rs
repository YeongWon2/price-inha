//! 릴리스 · 야간 · 설치 시험이 함께 쓰는 것: 명령 실행(--dry-run 이면 보이기만), 도구 찾기, 판 읽기, SHA-256, 임시 폴더.

use crate::common::say;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// 명령을 돌리거나(--dry-run 이면) "[dry-run] …" 으로 보이기만 한다. 뿌리에서 돈다.
pub(crate) struct Runner {
    pub dry: bool,
    pub root: PathBuf,
}

impl Runner {
    /// 새 실행기.
    pub fn new(dry: bool) -> Runner {
        Runner {
            dry,
            root: crate::pipeline::root(),
        }
    }

    /// 명령을 돌린다(출력은 그대로 흘려보낸다). 끝 코드.
    pub fn run(&self, cmd: &[&str], env: &[(&str, &str)]) -> i32 {
        if self.dry {
            say(&format!("[dry-run] {}", cmd.join(" ")));
            return 0;
        }
        status_in(&self.root, cmd, env)
    }

    /// 다른 xtask 하위 명령(verify · release)을 같은 실행 파일로 부른다. 보이는 이름은 `cargo xtask <이름>`.
    /// `XTASK_LEGACY_SUB=1` 이면 옛 `bash scripts/<이름>.sh` 를 부른다 — 옮기는 동안만(옛 · 새 대조용).
    pub fn sub(&self, name: &str, args: &[&str], env: &[(&str, &str)]) -> i32 {
        let legacy = legacy();
        let script = format!("scripts/{name}.sh");
        let shown: Vec<&str> = if legacy {
            vec!["bash", &script]
        } else {
            vec!["cargo", "xtask", name]
        };
        let mut display: Vec<String> = Vec::new();
        if !env.is_empty() {
            display.push("env".to_string());
            display.extend(env.iter().map(|(k, v)| format!("{k}={v}")));
        }
        display.extend(shown.iter().map(|s| s.to_string()));
        display.extend(args.iter().map(|s| s.to_string()));
        if self.dry {
            say(&format!("[dry-run] {}", display.join(" ")));
            return 0;
        }
        let exe = std::env::current_exe()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let bash = which("bash")
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "bash".to_string());
        let mut real: Vec<&str> = if legacy {
            vec![&bash, &script]
        } else {
            vec![&exe, name]
        };
        real.extend(args);
        status_in(&self.root, &real, env)
    }

    /// 파일 일(만들기 · 옮기기)을 하거나 보이기만 한다.
    pub fn native(
        &self,
        display: &str,
        f: impl FnOnce() -> std::io::Result<()>,
    ) -> Result<(), i32> {
        if self.dry {
            say(&format!("[dry-run] {display}"));
            return Ok(());
        }
        f().map_err(|e| {
            crate::common::say_err(&format!("{display}: {e}"));
            1
        })
    }

    /// 끝 코드가 0 이 아니면 그 코드로 멈춘다(set -e).
    pub fn check(&self, code: i32) -> Result<(), i32> {
        if code == 0 { Ok(()) } else { Err(code) }
    }
}

/// 옛 스크립트를 부르는가(옮기는 동안만).
pub(crate) fn legacy() -> bool {
    std::env::var("XTASK_LEGACY_SUB").is_ok_and(|v| v == "1")
}

/// 폴더에서 명령을 돌린다(출력은 그대로). 띄우지 못하면 127.
pub(crate) fn status_in(dir: &Path, cmd: &[&str], env: &[(&str, &str)]) -> i32 {
    let Some((prog, args)) = cmd.split_first() else {
        return 0;
    };
    let mut c = Command::new(prog);
    c.args(args).current_dir(dir);
    for (k, v) in env {
        c.env(k, v);
    }
    match c.status() {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            crate::common::say_err(&format!("{prog} 를 띄우지 못했다: {e}"));
            127
        }
    }
}

/// 뿌리에서 명령을 돌려 (끝 코드, 표준 출력). 표준 오류는 버린다. 띄우지 못하면 127.
pub(crate) fn out_of(cmd: &[&str]) -> (i32, String) {
    out_in(&crate::pipeline::root(), cmd, &[])
}

/// 폴더에서 명령을 돌려 (끝 코드, 표준 출력).
pub(crate) fn out_in(dir: &Path, cmd: &[&str], env: &[(&str, &str)]) -> (i32, String) {
    let Some((prog, args)) = cmd.split_first() else {
        return (0, String::new());
    };
    let mut c = Command::new(prog);
    c.args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    for (k, v) in env {
        c.env(k, v);
    }
    match c.output() {
        Ok(o) => (
            o.status.code().unwrap_or(1),
            String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"),
        ),
        Err(_) => (127, String::new()),
    }
}

/// PATH 에 그 도구가 있는가(`command -v`). 윈도는 PATHEXT 의 끝말도 본다.
pub(crate) fn has_cmd(name: &str) -> bool {
    which(name).is_some()
}

/// PATH 에서 그 도구의 경로. 윈도의 System32\bash.exe(WSL 입구)는 Git Bash 가 아니므로 건너뛴다.
pub(crate) fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let exts: Vec<String> = if cfg!(windows) {
        let pe = std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".to_string());
        std::iter::once(String::new())
            .chain(pe.split(';').map(|e| e.to_lowercase()))
            .collect()
    } else {
        vec![String::new()]
    };
    for d in std::env::split_paths(&path) {
        let sys = d
            .to_string_lossy()
            .to_lowercase()
            .replace('/', "\\")
            .ends_with("\\system32");
        if cfg!(windows) && sys && (name == "bash" || name == "sh") {
            continue;
        }
        for e in &exts {
            let p = d.join(format!("{name}{e}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// 루트 Cargo.toml 의 [workspace.package] version.
pub(crate) fn version_of(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join("Cargo.toml")).ok()?;
    let mut on = false;
    for line in text.lines() {
        if line.starts_with("[workspace.package]") {
            on = true;
            continue;
        }
        if line.starts_with('[') {
            on = false;
        }
        let is_version = line
            .strip_prefix("version")
            .is_some_and(|r| r.trim_start().starts_with('='));
        if on && is_version {
            return line
                .split('"')
                .nth(1)
                .map(str::to_string)
                .filter(|v| !v.is_empty());
        }
    }
    None
}

/// v숫자.숫자.숫자 인가.
pub(crate) fn is_version_tag(t: &str) -> bool {
    let Some(rest) = t.strip_prefix('v') else {
        return false;
    };
    is_version(rest)
}

/// 숫자.숫자.숫자 인가.
pub(crate) fn is_version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// 판 비교용 (큰 · 중간 · 작은) 수.
pub(crate) fn version_key(t: &str) -> Vec<u64> {
    t.trim_start_matches('v')
        .split('.')
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

/// "<해시>  <이름>\n" (sha256sum 과 같은 모양).
pub(crate) fn sha256_line(path: &Path, name: &str) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(format!("{}  {name}\n", hex::encode(Sha256::digest(&bytes))))
}

/// 폴더 안의 *.sha256 을 모두 확인한다(`shasum -a 256 -c`). 맞지 않거나 없으면 false.
pub(crate) fn sha256_check_dir(dir: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut any = false;
    for f in rd.filter_map(Result::ok).map(|e| e.path()) {
        if f.extension().is_none_or(|x| x != "sha256") {
            continue;
        }
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let Some((hash, name)) = line.split_once("  ") else {
                return false;
            };
            let name = name.trim_start_matches('*');
            let got = sha256_line(&dir.join(name), name);
            if got.as_deref().map(|g| g.split("  ").next() == Some(hash)) != Some(true) {
                say(&format!("{name}: FAILED"));
                return false;
            }
            say(&format!("{name}: OK"));
            any = true;
        }
    }
    any
}

/// 끝나면 지워지는 임시 폴더.
pub(crate) struct TempDir {
    pub path: PathBuf,
}

impl TempDir {
    /// 임시 폴더를 만든다.
    pub fn new(prefix: &str) -> TempDir {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!("{prefix}.{}{nanos}", std::process::id()));
        let _ = std::fs::create_dir_all(&path);
        TempDir { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}
