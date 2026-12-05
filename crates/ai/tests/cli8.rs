//! pi-ai 8차: CLI 공급자의 크기 상한과 가리기. docs/dev/modules/ai.md "8차 작업" 2 · 3번.
//!
//! 실제 `claude`를 부르지 않는다. 임시 폴더의 가짜 실행 파일(표준 입력을 버리고 결과 한 줄을 내는
//! 셸 스크립트)만 쓴다. 상한(`CLI_MAX_STDIN_BYTES`)은 가린 뒤의 길이에 걸리고(7차 1),
//! 가리기 전 길이가 상한의 4배를 넘으면 가리기를 부르지 않고 바로 거절한다(8차 3).
//! 8차 1번(남은 손주를 기다리다 취소될 때)은 공개 API로 그 틈을 일으킬 수 없어 `src` 안 단위 테스트 몫이다.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use pi_ai::{
    AiError, AiProvider, CLI_MAX_STDIN_BYTES, ClaudeCliConfig, ClaudeCliProvider,
    CompletionRequest, Message, Redactor, Role,
};
use serde_json::json;
use tempfile::TempDir;

/// 글에 섞여 들어가는 시험용 비밀 글자(17바이트).
const TEST_SECRET: &str = "SIHEOM-GARIM-0717";
/// 시험용 가리기가 바꿔 넣는 글자(8바이트).
const MASK: &str = "[가림]";
/// 가리기 전 상한: 상한의 4배(8차 3).
const PRECHECK_BYTES: usize = 4 * CLI_MAX_STDIN_BYTES;

/// 시험용 가리기: 비밀 글자를 줄이고(`shrink`) 또는 `a`를 두 배로 늘리며(`!shrink`), 불린 횟수를 센다.
struct Counting {
    shrink: bool,
    calls: AtomicUsize,
}

impl Counting {
    fn new(shrink: bool) -> Arc<Self> {
        Arc::new(Self {
            shrink,
            calls: AtomicUsize::new(0),
        })
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Redactor for Counting {
    fn redact(&self, text: &str) -> String {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.shrink {
            text.replace(TEST_SECRET, MASK)
        } else {
            text.replace('a', "aa")
        }
    }
}

struct Fake {
    _root: TempDir,
    bin: PathBuf,
    work: PathBuf,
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

impl Fake {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = real_path(dir.path());
        let work = root.join("work");
        fs::create_dir(&work).unwrap();
        let result = json!({
            "type": "result",
            "subtype": "success",
            "is_error": false,
            "result": "가짜 답",
            "stop_reason": "end_turn",
            "num_turns": 1,
            "permission_denials": [],
            "usage": {"input_tokens": 3, "output_tokens": 4},
        });
        let bin = install_fake(
            &root,
            "claude",
            &format!("#!/bin/sh\n/bin/cat > /dev/null\nprintf '%s\\n' '{result}'\nexit 0\n"),
        );
        Self {
            _root: dir,
            bin,
            work,
        }
    }

    fn provider(&self, redactor: Arc<Counting>) -> ClaudeCliProvider {
        let config = ClaudeCliConfig {
            command: Some(self.bin.clone()),
            config_dir: None,
            work_dir: self.work.clone(),
            base_env: vec![("PATH".to_string(), "/usr/bin:/bin".to_string())],
            timeout: Duration::from_secs(30),
            max_concurrency: 2,
            max_output_bytes: 1_000_000,
            kill_grace: Duration::from_millis(300),
            version_timeout: Duration::from_millis(1500),
            auth_timeout: Duration::from_millis(1500),
        };
        ClaudeCliProvider::new(config).with_redactor(redactor)
    }
}

fn request(system: Option<String>, content: String) -> CompletionRequest {
    CompletionRequest {
        model: "siheom-model-g".to_string(),
        system,
        messages: vec![Message {
            role: Role::User,
            content,
        }],
        max_tokens: 100,
    }
}

fn is_invalid_request(result: &Result<pi_ai::CompletionResponse, AiError>) -> bool {
    matches!(result, Err(AiError::InvalidRequest { .. }))
}

// ---------- 2. 상한은 가린 뒤의 길이에 걸린다(경계) ----------

// 검증: E38 V47
#[tokio::test]
async fn 가린_뒤_길이가_상한과_같으면_통과한다() {
    let f = Fake::new();
    let redactor = Counting::new(true);
    let provider = f.provider(redactor.clone());
    // 비밀 1000개(17000바이트 -> 8000바이트)와 채움 글자: 가린 뒤 길이가 정확히 상한이다.
    let content = format!(
        "{}{}",
        TEST_SECRET.repeat(1000),
        "b".repeat(CLI_MAX_STDIN_BYTES - 8000)
    );
    assert!(
        content.len() > CLI_MAX_STDIN_BYTES,
        "시험 준비: 가리기 전엔 상한을 넘어야 한다"
    );

    let response = provider.complete(request(None, content)).await.unwrap();
    assert_eq!(response.text, "가짜 답");
    assert!(redactor.calls() >= 1, "가리기를 부르지 않았다");
}

// 검증: E38 V47
#[tokio::test]
async fn 가린_뒤_길이가_상한보다_한_바이트_크면_잘못된_요청이다() {
    let f = Fake::new();
    let provider = f.provider(Counting::new(true));
    let content = format!(
        "{}{}",
        TEST_SECRET.repeat(1000),
        "b".repeat(CLI_MAX_STDIN_BYTES - 8000 + 1)
    );

    let result = provider.complete(request(None, content)).await;
    assert!(is_invalid_request(&result), "{result:?}");
}

// 검증: E38 V47
#[tokio::test]
async fn 가리기_전에는_상한을_넘어도_가린_뒤_상한_안이면_통과한다() {
    let f = Fake::new();
    let redactor = Counting::new(true);
    let provider = f.provider(redactor.clone());
    // 15MB가 7MB 남짓으로 줄어든다(상한의 4배보다 훨씬 작으므로 가리기 전에 거절하지 않는다).
    let content = TEST_SECRET.repeat(882_353);
    assert!(content.len() > CLI_MAX_STDIN_BYTES);

    let response = provider.complete(request(None, content)).await.unwrap();
    assert_eq!(response.text, "가짜 답");
    assert_eq!(redactor.calls(), 1, "대화 글 하나만 가려야 한다");
}

// 검증: E38 V47
#[tokio::test]
async fn 가리기_전에는_상한_안이어도_가린_뒤_상한을_넘으면_잘못된_요청이다() {
    let f = Fake::new();
    let redactor = Counting::new(false);
    let provider = f.provider(redactor.clone());
    // 6MB가 12MB로 늘어난다.
    let content = "a".repeat(6_000_000);

    let result = provider.complete(request(None, content)).await;
    assert!(is_invalid_request(&result), "{result:?}");
    assert!(redactor.calls() >= 1, "가리기를 부르지 않았다");
}

// ---------- 3. 아주 큰 입력은 가리기 전에 거절한다 ----------

// 검증: E38 V47
#[tokio::test]
async fn 가리기_전_길이가_상한의_네_배를_넘으면_가리지_않고_거절한다() {
    let f = Fake::new();
    let redactor = Counting::new(true);
    let provider = f.provider(redactor.clone());
    let content = "b".repeat(PRECHECK_BYTES + 1);

    let result = provider.complete(request(None, content)).await;
    assert!(is_invalid_request(&result), "{result:?}");
    assert_eq!(redactor.calls(), 0, "거절하기 전에 가리기를 불렀다");
}

// 검증: E38 V47
#[tokio::test]
async fn 시스템_글과_대화_글을_합친_길이도_가리기_전_상한에_든다() {
    let f = Fake::new();
    let redactor = Counting::new(true);
    let provider = f.provider(redactor.clone());
    let system = "b".repeat(PRECHECK_BYTES / 2 + 1);
    let content = "c".repeat(PRECHECK_BYTES / 2);

    let result = provider.complete(request(Some(system), content)).await;
    assert!(is_invalid_request(&result), "{result:?}");
    assert_eq!(redactor.calls(), 0, "거절하기 전에 가리기를 불렀다");
}

// 검증: E38 V47
#[tokio::test]
async fn 가리기_전_길이가_상한의_네_배와_같으면_가린_뒤_길이로_판단한다() {
    let f = Fake::new();
    let redactor = Counting::new(true);
    let provider = f.provider(redactor.clone());
    // 정확히 상한의 4배의 비밀 글자들: 가리기 전엔 거절하지 않고, 가린 뒤(약 18.8MB)에 상한을 넘어 거절한다.
    let unit = TEST_SECRET.len();
    let content = TEST_SECRET.repeat(PRECHECK_BYTES / unit);
    let pad = "b".repeat(PRECHECK_BYTES - content.len());
    let content = format!("{content}{pad}");
    assert_eq!(content.len(), PRECHECK_BYTES);

    let result = provider.complete(request(None, content)).await;
    assert!(is_invalid_request(&result), "{result:?}");
    assert!(
        redactor.calls() >= 1,
        "가리기 전 길이가 4배와 같은데 가리기 없이 거절했다"
    );
}
