//! pi-ai 7차: CLI 공급자. docs/dev/modules/ai.md "7차 작업" 1 · 2번.
//!
//! 실제 `claude`를 부르지 않는다. 테스트가 임시 폴더에 가짜 실행 파일(셸 스크립트)을 만들어
//! 경로로 준다. 사용자 `~/.claude`를 열지 않는다(자식 환경은 `PATH`만 준다).
//! 가짜는 호출마다 받은 인자(한 줄에 하나) · 환경 · 표준 입력 · 시스템 글 파일 내용을
//! 자기 프로세스 번호가 붙은 파일에 적고, 정해 둔 결과 한 줄을 내고 바로 끝난다.
//!
//! 7차 3 · 5번(호출 쪽 `terminate`의 `set_reaped` 순서, TERM 뒤 KILL 명령만 실패할 때 Drop이 다시 보냄)은
//! 공개 API로 그 틈을 일으킬 수 없어 `src` 안 단위 테스트 몫이다. 4 · 6번은 문서 주석이다.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use pi_ai::{
    AiProvider, ClaudeCliConfig, ClaudeCliProvider, CompletionRequest, Message, NoRedaction,
    Redactor, Role,
};
use serde_json::json;
use tempfile::TempDir;

const TEST_MODEL: &str = "siheom-model-g";
/// 글에 섞여 들어가는 시험용 비밀 글자(진짜 키처럼 보이지 않는다).
const TEST_SECRET: &str = "SIHEOM-GARIM-0717";
/// 시험용 가리기가 바꿔 넣는 글자.
const MASK: &str = "[가림]";
const MAX_TOKENS_ENV: &str = "CLAUDE_CODE_MAX_OUTPUT_TOKENS";

/// 셸 글에 넣는 경로(윈도: 빗금으로).
fn sh_path(path: &Path) -> String {
    let text = path.display().to_string();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text
    }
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

struct Fake {
    _root: TempDir,
    log: PathBuf,
    bin: PathBuf,
    work: PathBuf,
}

impl Fake {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = real_path(dir.path());
        let log = root.join("log");
        let work = root.join("work");
        for d in [&log, &work] {
            fs::create_dir(d).unwrap();
        }
        let bin = install_fake(&root, "claude", &script(&log));
        Self {
            _root: dir,
            log,
            bin,
            work,
        }
    }

    /// `kind-<번호>` 파일들의 (번호, 내용). 번호 순.
    fn records(&self, kind: &str) -> Vec<(String, String)> {
        let prefix = format!("{kind}-");
        let mut out: Vec<(String, String)> = fs::read_dir(&self.log)
            .unwrap()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let id = name.strip_prefix(&prefix)?.to_string();
                Some((id, fs::read_to_string(e.path()).unwrap()))
            })
            .collect();
        out.sort();
        out
    }

    /// 한 번 호출만 했을 때 그 호출이 적은 `kind` 내용.
    fn only(&self, kind: &str) -> String {
        let records = self.records(kind);
        assert_eq!(records.len(), 1, "{kind} 기록 수: {records:?}");
        records.into_iter().next().unwrap().1
    }

    /// 번호 하나의 `kind` 내용.
    fn of(&self, kind: &str, id: &str) -> String {
        fs::read_to_string(self.log.join(format!("{kind}-{id}"))).unwrap()
    }
}

fn result_line() -> String {
    json!({
        "type": "result",
        "subtype": "success",
        "is_error": false,
        "result": "가짜 답",
        "stop_reason": "end_turn",
        "num_turns": 1,
        "permission_denials": [],
        "usage": {"input_tokens": 3, "output_tokens": 4},
    })
    .to_string()
}

/// 가짜 실행 파일의 셸 글. 부모 환경이 없어도 돌도록 명령은 절대 경로로 부른다.
fn script(log: &Path) -> String {
    let log = sh_path(log);
    let result = result_line();
    format!(
        r#"#!/bin/sh
L='{log}'
: > "$L/args-$$"
for a in "$@"; do printf '%s\n' "$a" >> "$L/args-$$"; done
sys=''
prev=''
for a in "$@"; do
  if [ "$prev" = "--system-prompt-file" ]; then sys="$a"; fi
  prev="$a"
done
if [ -n "$sys" ]; then /bin/cat "$sys" > "$L/system-$$"; fi
/usr/bin/env > "$L/env-$$"
/bin/cat > "$L/stdin-$$"
printf '%s\n' '{result}'
exit 0
"#
    )
}

fn config(f: &Fake) -> ClaudeCliConfig {
    ClaudeCliConfig {
        command: Some(f.bin.clone()),
        config_dir: None,
        work_dir: f.work.clone(),
        base_env: vec![("PATH".to_string(), "/usr/bin:/bin".to_string())],
        timeout: Duration::from_secs(20),
        max_concurrency: 2,
        max_output_bytes: 1_000_000,
        kill_grace: Duration::from_millis(300),
        version_timeout: Duration::from_millis(1500),
        auth_timeout: Duration::from_millis(1500),
    }
}

/// 시험용 가리기: 비밀 글자를 [`MASK`]로 바꾸고, 불린 횟수를 센다.
#[derive(Default)]
struct MaskSecrets {
    calls: AtomicUsize,
}

impl Redactor for MaskSecrets {
    fn redact(&self, text: &str) -> String {
        self.calls.fetch_add(1, Ordering::SeqCst);
        text.replace(TEST_SECRET, MASK)
    }
}

fn masked(f: &Fake, redactor: Arc<MaskSecrets>) -> ClaudeCliProvider {
    ClaudeCliProvider::new(config(f)).with_redactor(redactor)
}

fn msg(role: Role, content: &str) -> Message {
    Message {
        role,
        content: content.to_string(),
    }
}

fn request(system: Option<String>, messages: Vec<Message>, max_tokens: u32) -> CompletionRequest {
    CompletionRequest {
        model: TEST_MODEL.to_string(),
        system,
        messages,
        max_tokens,
    }
}

fn lines(text: &str) -> Vec<&str> {
    text.lines().collect()
}

/// 인자 목록에서 `name` 바로 뒤의 값.
fn arg_after<'a>(args: &'a str, name: &str) -> Option<&'a str> {
    let all = lines(args);
    all.iter()
        .position(|a| *a == name)
        .and_then(|i| all.get(i + 1).copied())
}

/// 환경 기록에서 `name`의 값.
fn env_value<'a>(env: &'a str, name: &str) -> Option<&'a str> {
    env.lines()
        .find_map(|l| l.strip_prefix(name).and_then(|rest| rest.strip_prefix('=')))
}

/// 작업 폴더에 남은 파일 이름들.
fn leftovers(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

// ---------- 1. 나가는 글 가리기 자리: 표준 입력 · 시스템 글 파일 ----------

// 검증: E38 V47
#[tokio::test]
async fn 가리기를_끼우면_표준_입력의_비밀이_가려진다() {
    let f = Fake::new();
    let redactor = Arc::new(MaskSecrets::default());
    let provider = masked(&f, redactor.clone());

    let response = provider
        .complete(request(
            None,
            vec![msg(Role::User, &format!("이 값을 봐: {TEST_SECRET}"))],
            100,
        ))
        .await
        .unwrap();
    assert_eq!(response.text, "가짜 답");

    let stdin = f.only("stdin");
    assert!(
        !stdin.contains(TEST_SECRET),
        "표준 입력에 비밀 글자: {stdin}"
    );
    assert_eq!(stdin.trim_end(), format!("이 값을 봐: {MASK}"));
    assert!(
        redactor.calls.load(Ordering::SeqCst) >= 1,
        "가리기를 부르지 않았다"
    );
}

// 검증: E38 V47
#[tokio::test]
async fn 여러_줄_대화를_합친_표준_입력도_모두_가려진다() {
    let f = Fake::new();
    let provider = masked(&f, Arc::new(MaskSecrets::default()));

    provider
        .complete(request(
            None,
            vec![
                msg(Role::User, &format!("첫 질문 {TEST_SECRET}")),
                msg(Role::Assistant, &format!("담당 답 {TEST_SECRET}")),
                msg(Role::User, &format!("다음 질문 {TEST_SECRET}")),
            ],
            100,
        ))
        .await
        .unwrap();

    let stdin = f.only("stdin");
    assert!(
        !stdin.contains(TEST_SECRET),
        "표준 입력에 비밀 글자: {stdin}"
    );
    assert!(stdin.contains(&format!("첫 질문 {MASK}")), "{stdin}");
    assert!(stdin.contains(&format!("담당 답 {MASK}")), "{stdin}");
    assert!(stdin.contains(&format!("다음 질문 {MASK}")), "{stdin}");
}

// 검증: E38 V47
#[tokio::test]
async fn 시스템_글_파일의_비밀도_가려지고_파일은_남지_않는다() {
    let f = Fake::new();
    let provider = masked(&f, Arc::new(MaskSecrets::default()));

    provider
        .complete(request(
            Some(format!("너는 위험 담당이다. 참고 {TEST_SECRET}")),
            vec![msg(Role::User, "질문")],
            100,
        ))
        .await
        .unwrap();

    let system = f.only("system");
    assert!(
        !system.contains(TEST_SECRET),
        "시스템 글 파일에 비밀 글자: {system}"
    );
    assert_eq!(
        system.trim_end(),
        format!("너는 위험 담당이다. 참고 {MASK}")
    );
    assert!(
        leftovers(&f.work).is_empty(),
        "작업 폴더에 남은 파일: {:?}",
        leftovers(&f.work)
    );
}

// 검증: E38 V47 D24
#[tokio::test]
async fn 가리기는_인자의_모델과_환경의_최대_토큰을_바꾸지_않는다() {
    let f = Fake::new();
    let provider = masked(&f, Arc::new(MaskSecrets::default()));

    provider
        .complete(request(
            Some(format!("시스템 {TEST_SECRET}")),
            vec![msg(Role::User, &format!("질문 {TEST_SECRET}"))],
            321,
        ))
        .await
        .unwrap();

    let args = f.only("args");
    assert!(!args.contains(TEST_SECRET), "인자에 비밀 글자: {args}");
    assert_eq!(arg_after(&args, "--model"), Some(TEST_MODEL));
    let env = f.only("env");
    assert!(!env.contains(TEST_SECRET), "환경에 비밀 글자");
    assert_eq!(env_value(&env, MAX_TOKENS_ENV), Some("321"));
    assert_eq!(env_value(&env, "PATH"), Some("/usr/bin:/bin"));
}

// 검증: E38 V47
#[tokio::test]
async fn 아무것도_가리지_않는_자리를_끼우면_표준_입력과_시스템_글이_그대로_간다() {
    let f = Fake::new();
    let provider = ClaudeCliProvider::new(config(&f)).with_redactor(Arc::new(NoRedaction));

    provider
        .complete(request(
            Some("시스템 글 그대로".to_string()),
            vec![msg(Role::User, "대화 글 그대로")],
            100,
        ))
        .await
        .unwrap();

    assert_eq!(f.only("stdin").trim_end(), "대화 글 그대로");
    assert_eq!(f.only("system").trim_end(), "시스템 글 그대로");
}

// ---------- 2. 요청별 모델 · 최대 토큰 ----------

// 검증: D24
#[tokio::test]
async fn 한_공급자에서_요청마다_다른_모델과_최대_토큰이_인자와_환경에_실린다() {
    let f = Fake::new();
    let provider = ClaudeCliProvider::new(config(&f));
    let ask = |model: &str, max_tokens: u32| CompletionRequest {
        model: model.to_string(),
        system: None,
        messages: vec![msg(Role::User, model)],
        max_tokens,
    };

    let (a, b) = tokio::join!(
        provider.complete(ask("siheom-model-analyst", 111)),
        provider.complete(ask("siheom-model-trader", 2222)),
    );
    a.unwrap();
    b.unwrap();

    let records = f.records("args");
    assert_eq!(records.len(), 2, "호출 기록: {records:?}");
    let mut seen: Vec<(String, String, String)> = records
        .iter()
        .map(|(id, args)| {
            let model = arg_after(args, "--model").unwrap().to_string();
            let env = f.of("env", id);
            let tokens = env_value(&env, MAX_TOKENS_ENV).unwrap().to_string();
            let stdin = f.of("stdin", id).trim_end().to_string();
            (model, tokens, stdin)
        })
        .collect();
    seen.sort();
    assert_eq!(
        seen,
        vec![
            (
                "siheom-model-analyst".to_string(),
                "111".to_string(),
                "siheom-model-analyst".to_string()
            ),
            (
                "siheom-model-trader".to_string(),
                "2222".to_string(),
                "siheom-model-trader".to_string()
            ),
        ]
    );
}

// 검증: D24 E38
#[tokio::test]
async fn 가리기를_끼워도_요청마다_모델과_최대_토큰이_따로_실린다() {
    let f = Fake::new();
    let provider = masked(&f, Arc::new(MaskSecrets::default()));
    let ask = |model: &str, max_tokens: u32| CompletionRequest {
        model: model.to_string(),
        system: None,
        messages: vec![msg(Role::User, &format!("{model} {TEST_SECRET}"))],
        max_tokens,
    };

    provider
        .complete(ask("siheom-model-analyst", 111))
        .await
        .unwrap();
    provider
        .complete(ask("siheom-model-risk", 4096))
        .await
        .unwrap();

    let records = f.records("args");
    assert_eq!(records.len(), 2, "호출 기록: {records:?}");
    let mut seen: Vec<(String, String, String)> = records
        .iter()
        .map(|(id, args)| {
            let model = arg_after(args, "--model").unwrap().to_string();
            let env = f.of("env", id);
            let tokens = env_value(&env, MAX_TOKENS_ENV).unwrap().to_string();
            let stdin = f.of("stdin", id).trim_end().to_string();
            (model, tokens, stdin)
        })
        .collect();
    seen.sort();
    assert_eq!(
        seen,
        vec![
            (
                "siheom-model-analyst".to_string(),
                "111".to_string(),
                format!("siheom-model-analyst {MASK}")
            ),
            (
                "siheom-model-risk".to_string(),
                "4096".to_string(),
                format!("siheom-model-risk {MASK}")
            ),
        ]
    );
}
