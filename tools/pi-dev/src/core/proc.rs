//! 바깥 프로그램 부르기. 셸을 거치지 않고 인자 배열로 넘긴다(PD10).

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// 한 번 실행한 결과. `out`은 표준 출력과 표준 오류를 이은 것이다(옛 스크립트의 `2>&1`).
#[derive(Debug, Clone, Default)]
pub struct Output {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    #[must_use]
    pub fn ok(&self) -> bool {
        self.code == 0
    }

    /// 표준 출력 뒤에 표준 오류를 이은 글.
    #[must_use]
    pub fn combined(&self) -> String {
        let mut s = self.stdout.clone();
        s.push_str(&self.stderr);
        s
    }
}

/// 부를 프로그램 하나.
#[derive(Debug, Clone)]
pub struct Cmd {
    program: String,
    args: Vec<String>,
    cwd: Option<PathBuf>,
    env: BTreeMap<String, String>,
    env_remove: Vec<String>,
    clear: bool,
    stdin: Option<String>,
}

impl Cmd {
    #[must_use]
    pub fn new(program: &str) -> Self {
        Self {
            program: program_name(program),
            args: Vec::new(),
            cwd: None,
            env: BTreeMap::new(),
            env_remove: Vec::new(),
            clear: false,
            stdin: None,
        }
    }

    #[must_use]
    pub fn arg(mut self, a: impl Into<String>) -> Self {
        self.args.push(a.into());
        self
    }

    #[must_use]
    pub fn args<I, S>(mut self, it: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.args.extend(it.into_iter().map(Into::into));
        self
    }

    #[must_use]
    pub fn cwd(mut self, dir: &Path) -> Self {
        self.cwd = Some(dir.to_path_buf());
        self
    }

    #[must_use]
    pub fn env(mut self, k: &str, v: &str) -> Self {
        self.env.insert(k.to_string(), v.to_string());
        self
    }

    #[must_use]
    pub fn env_remove(mut self, k: &str) -> Self {
        self.env_remove.push(k.to_string());
        self
    }

    /// 물려받은 환경을 모두 비운다(`env -i`). 필요한 것은 `env`로 다시 넣는다.
    #[must_use]
    pub fn clear_env(mut self) -> Self {
        self.clear = true;
        self
    }

    #[must_use]
    pub fn stdin(mut self, s: &str) -> Self {
        self.stdin = Some(s.to_string());
        self
    }

    /// 사람이 읽는 명령 줄(출력 · 오류 문구용).
    #[must_use]
    pub fn display(&self) -> String {
        let mut s = self.program.clone();
        for a in &self.args {
            s.push(' ');
            s.push_str(a);
        }
        s
    }

    fn build(&self) -> Command {
        let mut c = Command::new(&self.program);
        c.args(&self.args);
        if let Some(d) = &self.cwd {
            c.current_dir(d);
        }
        if self.clear {
            c.env_clear();
        }
        for k in &self.env_remove {
            c.env_remove(k);
        }
        for (k, v) in &self.env {
            c.env(k, v);
        }
        c
    }

    /// 출력을 모아 돌려준다. 프로그램을 찾지 못하면 종료 코드 127.
    #[must_use]
    pub fn run(&self) -> Output {
        let mut c = self.build();
        c.stdout(Stdio::piped()).stderr(Stdio::piped());
        c.stdin(if self.stdin.is_some() { Stdio::piped() } else { Stdio::null() });
        let Ok(mut child) = c.spawn() else {
            return Output {
                code: 127, stdout: String::new(), stderr: format!("{}: 실행할 수 없음\n", self.program)
            };
        };
        if let (Some(input), Some(mut w)) = (&self.stdin, child.stdin.take()) {
            let _ = w.write_all(input.as_bytes());
        }
        match child.wait_with_output() {
            Ok(o) => Output {
                code: o.status.code().unwrap_or(1),
                stdout: lf(&String::from_utf8_lossy(&o.stdout)),
                stderr: lf(&String::from_utf8_lossy(&o.stderr)),
            },
            Err(e) => Output { code: 1, stdout: String::new(), stderr: format!("{e}\n") },
        }
    }

    /// stdout과 stderr를 나온 차례대로 한 흐름으로 모은다(cargo의 "Running <대상>"과 시험 결과를 차례로 읽을 때).
    /// 결과는 `stdout`에, `stderr`는 비어 있다.
    #[must_use]
    pub fn run_merged(&self) -> Output {
        let fail = |e: String| Output { code: 127, stdout: String::new(), stderr: e };
        let Ok((mut r, w)) = std::io::pipe() else { return fail("pipe 실패\n".into()) };
        let Ok(w2) = w.try_clone() else { return fail("pipe 실패\n".into()) };
        let mut c = self.build();
        c.stdout(w).stderr(w2).stdin(Stdio::null());
        let Ok(mut child) = c.spawn() else { return fail(format!("{}: 실행할 수 없음\n", self.program)) };
        drop(c); // 쓰는 끝을 닫아야 읽기가 끝난다
        let mut buf = Vec::new();
        let _ = std::io::Read::read_to_end(&mut r, &mut buf);
        let code = child.wait().map_or(1, |s| s.code().unwrap_or(1));
        Output { code, stdout: lf(&String::from_utf8_lossy(&buf)), stderr: String::new() }
    }

    /// 출력을 이 프로세스의 화면으로 그대로 흘린다. 종료 코드만 돌려준다.
    #[must_use]
    pub fn status(&self) -> i32 {
        let mut c = self.build();
        c.stdin(Stdio::inherit());
        c.status().map_or(127, |s| s.code().unwrap_or(1))
    }
}

/// 윈도에서 `npm` · `npx`는 `.cmd`다(PD10).
fn program_name(p: &str) -> String {
    if cfg!(windows) && matches!(p, "npm" | "npx") { format!("{p}.cmd") } else { p.to_string() }
}

/// CRLF를 LF로(PD13).
#[must_use]
pub fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

/// 지금 돌고 있는 `pi-dev` 실행 파일(하위 명령을 따로 부를 때).
#[must_use]
pub fn self_exe() -> String {
    std::env::current_exe().map_or_else(|_| "pi-dev".into(), |p| p.to_string_lossy().into_owned())
}

/// 프로그램이 PATH에 있는가.
#[must_use]
pub fn have(program: &str) -> bool {
    let name = program_name(program);
    let Some(path) = std::env::var_os("PATH") else { return false };
    let exts: Vec<String> = if cfg!(windows) {
        vec![String::new(), ".exe".into(), ".cmd".into(), ".bat".into()]
    } else {
        vec![String::new()]
    };
    std::env::split_paths(&path).any(|d| exts.iter().any(|e| d.join(format!("{name}{e}")).is_file()))
}

/// 출력의 마지막 `n`줄.
#[must_use]
pub fn tail(s: &str, n: usize) -> String {
    let lines: Vec<&str> = s.lines().collect();
    let start = lines.len().saturating_sub(n);
    lines[start..].join("\n")
}
