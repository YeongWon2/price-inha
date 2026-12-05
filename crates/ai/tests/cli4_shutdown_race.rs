//! pi-ai 4차 1번: 호출이 띄우는 중에 `shutdown()`이 와도 자식이 남지 않는다.
//!
//! 자리표를 받은 뒤 명부에 적히기 전(시스템 글 파일 쓰기 · 띄우기 사이)에 끝내기가 오면,
//! 끝내기는 그 호출을 몰라 기다리지 않는다. 그때는 그 호출이 돌아가기 전에 자식을 끝내고
//! 거둬야 한다(또는 끝내기가 그 호출을 세어 기다려야 한다). 어느 쪽이든 **끝내기와 호출이 모두
//! 돌아온 뒤에는 이 프로세스의 자식이 하나도 없다**(살아 있는 것도, 거두지 않은 좀비도).
//!
//! 이 프로세스의 자식 전부를 세므로 이 파일에는 테스트를 하나만 둔다(다른 테스트와 같은 프로세스에서
//! 돌면 그 자식이 섞인다). 실제 `claude`를 부르지 않고 임시 폴더의 가짜 셸 스크립트만 띄운다.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use pi_ai::{AiProvider, ClaudeCliConfig, ClaudeCliProvider, CompletionRequest, Message, Role};

/// 이 프로세스의 자식(번호 · 상태). `ps` 자신과, 공급자가 신호를 보내려고 잠깐 띄우는
/// `/bin/kill`은 뺀다(좀비는 이름 없이 `<defunct>`로 보이므로 빠지지 않는다).
#[cfg(unix)]
fn children() -> Vec<(u32, String)> {
    let me = std::process::id();
    let ps = Command::new("/bin/ps")
        .args(["-ax", "-o", "pid=,ppid=,stat=,comm="])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let ps_pid = ps.id();
    let out = ps.wait_with_output().unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let mut cols = line.split_whitespace();
            let pid: u32 = cols.next()?.parse().ok()?;
            let ppid: u32 = cols.next()?.parse().ok()?;
            let stat = cols.next().unwrap_or("").to_string();
            let comm = cols.collect::<Vec<_>>().join(" ");
            let is_kill = comm == "kill" || comm.ends_with("/kill");
            (ppid == me && pid != ps_pid && !is_kill).then_some((pid, format!("{stat} {comm}")))
        })
        .collect()
}

/// 이 프로세스의 자식(번호 · 이름) — 윈도. 운영체제 프로세스 목록에서 부모 번호가 이 프로세스인 것을
/// PowerShell(`Get-CimInstance Win32_Process`)로 읽는다. 그 PowerShell 자신과, 공급자가 끝내려고 잠깐
/// 띄우는 `taskkill`은 뺀다. 윈도에는 좀비가 없다(끝난 프로세스는 목록에서 빠진다).
#[cfg(windows)]
fn children() -> Vec<(u32, String)> {
    let me = std::process::id();
    let query = format!(
        "Get-CimInstance Win32_Process -Filter 'ParentProcessId={me}' | \
         ForEach-Object {{ \"$($_.ProcessId) $($_.Name)\" }}"
    );
    let ps = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &query])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let ps_pid = ps.id();
    let out = ps.wait_with_output().unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let (pid, name) = line.trim().split_once(' ')?;
            let pid: u32 = pid.parse().ok()?;
            let is_kill = name.eq_ignore_ascii_case("taskkill.exe");
            (pid != ps_pid && !is_kill).then(|| (pid, name.to_string()))
        })
        .collect()
}

// ---------- 운영체제마다 다른 준비 (결정 37) ----------
//
// 유닉스: 가짜는 셸 글을 그대로 담은 실행 파일이다.
// 윈도: 같은 셸 글을 `<이름>.sh`에 두고, Git for Windows의 MSYS `sh.exe`로 그 글을 돌리는 `<이름>.cmd`를
// 가짜로 준다(검사 스크립트가 쓰는 bash와 같은 꾸러미). 셸 글 안의 `/bin/...` · `/usr/bin/...`은 MSYS 안의
// 같은 도구다. 다른 점만 글에서 바꾼다: 번호는 시험이 운영체제 번호로 살아 있는지 보도록 MSYS의
// `/proc/<번호>/winpid`를 셸 안에서 읽어 쓰고(`$$`는 처음에 읽어 둔 `$PI_PID`로), 작업 폴더는 윈도 경로
// (`pwd -W`)로 적는다. 기대는 바꾸지 않는다.

/// 이 컴퓨터의 실제 경로(윈도: `\\?\` 앞머리를 뗀 긴 경로 — `cmd.exe`는 그 앞머리의 작업 폴더를 받지 못한다).
fn real_path(path: &Path) -> PathBuf {
    let real = fs::canonicalize(path).unwrap();
    if cfg!(windows) {
        let text = real.display().to_string();
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    real
}

/// `dir`에 `name`이라는 가짜 실행 파일을 두고 그 경로를 돌려준다.
#[cfg(unix)]
fn install_fake(dir: &Path, name: &str, script: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join(name);
    fs::write(&bin, script).unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

/// `dir`에 `name`이라는 가짜 실행 파일(`.cmd`)을 두고 그 경로를 돌려준다.
#[cfg(windows)]
fn install_fake(dir: &Path, name: &str, script: &str) -> PathBuf {
    let body = dir.join(format!("{name}.sh"));
    let fifo = dir
        .join(format!("{name}.fifo"))
        .display()
        .to_string()
        .replace('\\', "/");
    fs::write(&body, windows_script(script, &fifo)).unwrap();
    let bin = dir.join(format!("{name}.cmd"));
    let sh = msys_bin().join("sh.exe");
    fs::write(
        &bin,
        format!(
            "@\"{}\" \"{}\" %*\r\n@exit /b %ERRORLEVEL%\r\n",
            sh.display(),
            body.display()
        ),
    )
    .unwrap();
    bin
}

/// 윈도에서 셸 글의 다른 점만 바꾼다.
///
/// MSYS에서 바깥 명령은 fork 뒤 exec로 새 윈도 프로세스가 되는데, 그 부모(fork한 사본)는 곧 사라져 윈도의
/// 프로세스 나무에서 끊긴다(`taskkill /T`가 찾지 못한다 — 실제 CLI의 자식은 나무에 이어진다). 그래서 오래
/// 머무는 `/bin/sleep`만 셸 안에서 기다리는 `pi_sleep`(아무도 쓰지 않는 FIFO를 시한 있게 읽기)으로 바꿔
/// 가짜와 그 자식이 나무에 남게 한다. `exec /bin/sleep N`은 같은 뜻의 `pi_sleep N; exit 0`이 된다.
/// `pi_sleep`은 끝 시각(`EPOCHREALTIME`)까지 되풀이해 읽는다: 읽기가 일찍 돌아와도(바쁠 때 FIFO 열기 실패 등)
/// 정한 시간보다 먼저 끝나지 않는다.
#[cfg(windows)]
fn windows_script(script: &str, fifo: &str) -> String {
    let (shebang, rest) = script.split_once('\n').unwrap_or((script, ""));
    let prelude = format!(
        "read -r PI_PID < /proc/$$/winpid\nPI_FIFO='{fifo}'\n[ -p \"$PI_FIFO\" ] || /bin/mkfifo \"$PI_FIFO\" 2>/dev/null\n\
         pi_sleep() {{\n\
         pi_s=${{1%.*}}; pi_f=0; case $1 in *.*) pi_f=${{1#*.}} ;; esac\n\
         pi_f=${{pi_f}}000000; pi_f=${{pi_f:0:6}}\n\
         pi_end=$((${{EPOCHREALTIME/./}} + pi_s * 1000000 + 10#$pi_f))\n\
         while pi_now=${{EPOCHREALTIME/./}}; [ \"$pi_now\" -lt \"$pi_end\" ]; do\n\
         pi_left=$((pi_end - pi_now)); printf -v pi_us '%06d' $((pi_left % 1000000))\n\
         read -r -t \"$((pi_left / 1000000)).$pi_us\" _ 2>/dev/null <> \"$PI_FIFO\"\n\
         done\n\
         return 0\n\
         }}\n"
    );
    let rest = rest
        .replace("$$", "$PI_PID")
        .replace("echo $! >", "read -r pi_w < /proc/$!/winpid; echo $pi_w >")
        .replace("/bin/pwd -P", "pwd -W");
    let rest = replace_exec_sleep(&rest).replace("/bin/sleep ", "pi_sleep ");
    format!("{shebang}\n{prelude}{rest}")
}

/// `exec /bin/sleep N`(줄 끝까지)을 `pi_sleep N; exit 0`으로.
#[cfg(windows)]
fn replace_exec_sleep(text: &str) -> String {
    text.split('\n')
        .map(|line| match line.split_once("exec /bin/sleep ") {
            Some((head, tail)) => format!("{head}pi_sleep {tail}; exit 0"),
            None => line.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// MSYS 도구 폴더(`sh.exe`와 `msys-2.0.dll`이 함께 있는 곳). `PATH`에서 찾고, 없으면 Git for Windows의 기본 자리.
#[cfg(windows)]
fn msys_bin() -> PathBuf {
    let found = std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path)
            .find(|d| d.join("sh.exe").is_file() && d.join("msys-2.0.dll").is_file())
    });
    let dir = found.unwrap_or_else(|| PathBuf::from(r"C:\Program Files\Git\usr\bin"));
    assert!(
        dir.join("sh.exe").is_file(),
        "윈도 시험에는 Git for Windows의 sh.exe가 있어야 한다"
    );
    dir
}

// ---------- 가짜 CLI ----------

/// 손을 놓고 기다린다(1ms보다 잘게 끝내기 시각을 옮기려고).
fn spin(d: Duration) {
    let started = Instant::now();
    while started.elapsed() < d {
        std::hint::spin_loop();
    }
}

// 검증: A11
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn 띄우는_중에_끝내기가_와도_끝내기와_호출이_돌아온_뒤_자식이_남지_않는다() {
    let dir = tempfile::tempdir().unwrap();
    let root = real_path(dir.path());
    let work = root.join("work");
    fs::create_dir(&work).unwrap();
    // 표준 입력을 다 읽고 곧 끝나는 가짜(결과 줄은 내지 않는다).
    let bin = install_fake(&root, "claude", "#!/bin/sh\n/bin/cat > /dev/null\nexit 0\n");
    // 시스템 글 파일을 쓰는 동안 "자리표는 받았고 아직 명부에 없는" 틈이 넓어진다.
    let system = "가".repeat(1_500_000);
    let mut leftovers = Vec::new();

    for step in 0..60u64 {
        let mut cfg = ClaudeCliConfig::new(
            Some(bin.clone()),
            work.clone(),
            vec![("PATH".to_string(), "/usr/bin:/bin".to_string())],
            Duration::from_secs(10),
        );
        // 유예가 길면, 등록이 거부된 자식을 뒤에서 늦게 치울 때 그 자식이 오래 남아 잘 보인다.
        cfg.kill_grace = Duration::from_secs(2);
        let provider = Arc::new(ClaudeCliProvider::new(cfg));
        let request = CompletionRequest {
            model: "siheom-model-g".to_string(),
            system: Some(system.clone()),
            messages: vec![Message {
                role: Role::User,
                content: "질문".to_string(),
            }],
            max_tokens: 10,
        };

        let running = {
            let provider = provider.clone();
            tokio::spawn(async move { provider.complete(request).await })
        };
        // 끝내기 시각을 0 ~ 약 12ms 사이로 옮겨 가며 띄우는 틈을 노린다.
        spin(Duration::from_micros(step * 200));
        tokio::time::timeout(Duration::from_secs(8), provider.shutdown())
            .await
            .expect("끝내기가 돌아오지 않았다");
        let result = tokio::time::timeout(Duration::from_secs(8), running)
            .await
            .expect("끝낸 호출이 돌아오지 않았다")
            .unwrap();
        assert!(result.is_err(), "끝낸 호출이 성공했다");

        let left = children();
        if !left.is_empty() {
            leftovers.push((step, left));
        }
        // 남은 자식이 다음 차례에 섞이지 않게 치워질 때까지 기다린다(실패는 위에서 이미 적었다).
        let waited = Instant::now();
        while !children().is_empty() && waited.elapsed() < Duration::from_secs(5) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    assert!(
        leftovers.is_empty(),
        "끝내기와 호출이 돌아왔는데 자식이 남았다(차례, [(번호, 상태)]): {leftovers:?}"
    );
}
