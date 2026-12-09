//! 원격 이름과 윈도 자동 실행(작업 2026-12-09-remote-access 1번 server).
//!
//! - 원격 이름(`--remote-name` · `PRICE_INHA_REMOTE_NAME`): https 프록시(Tailscale Serve 등) 뒤에서 들어오는
//!   이름을 관문이 받는다. 서버는 루프백 빈 포트에 시연 모드로 띄운다(실제 증권사 · AI 주소 없음).
//!   프록시는 Host 헤더와 전달 헤더로 흉내 낸다.
//! - 윈도 예약 작업 정의: schtasks가 읽는 UTF-16 파일에, 관리자 권한 없이 만들 수 있게 지금 사용자를 싣는다.
//!   예약 작업은 가짜 명령 실행기로만 부른다(시스템을 바꾸지 않는다).

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

use price_inha::{
    App, CommandLine, CommandOutput, CommandRunner, InstallOptions, Launch, Os, Service,
    ServiceSetup, Settings, TradingWiring, Wiring,
};

/// 한 걸음의 기다림 상한.
const STEP: Duration = Duration::from_secs(15);
/// 시험에 쓰는 원격 이름.
const NAME: &str = "mini.example.ts.net";

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|arg| (*arg).to_string()).collect()
}

/// 보관 폴더 `home`으로 서버를 루프백 빈 포트에 띄운다(시연 모드). `extra`는 더 줄 인자, `env`는 환경.
async fn launch(home: &Path, extra: &[&str], env: &dyn Fn(&str) -> Option<String>) -> App {
    let mut list = args(&[
        "--home",
        home.to_str().unwrap(),
        "--port",
        "0",
        "--interval-ms",
        "20",
        "--demo",
    ]);
    list.extend(args(extra));
    let settings = Settings::parse(&list, env, None).expect("설정을 읽어야 한다");
    let wiring = Wiring {
        cli_locations: Vec::new(),
        ..Wiring::default()
    };
    let launch = Launch {
        trading: TradingWiring::default(),
        team: None,
        secrets: None,
    };
    tokio::time::timeout(STEP, App::launch(settings, wiring, launch))
        .await
        .expect("서버가 시간 안에 떠야 한다")
        .expect("서버가 떠야 한다")
}

async fn close(app: App) {
    tokio::time::timeout(STEP, app.shutdown())
        .await
        .expect("시간 안에 꺼져야 한다")
        .expect("끄기가 성공해야 한다");
}

/// `Host: host`로 화면(`/`)을 청한 답의 상태.
async fn page_status(app: &App, host: &str) -> u16 {
    let request = reqwest::Client::new()
        .get(format!("http://127.0.0.1:{}/", app.local_addr().port()))
        .header("Host", host);
    tokio::time::timeout(STEP, request.send())
        .await
        .expect("응답이 시간 안에 와야 한다")
        .expect("요청이 닿아야 한다")
        .status()
        .as_u16()
}

/// `Host: host` · `Origin: origin`으로 키 없이 세션을 청한 답의 상태. `forwarded`면 전달 헤더를 싣는다.
async fn session_status(app: &App, host: &str, origin: &str, forwarded: bool) -> u16 {
    let mut request = reqwest::Client::new()
        .post(format!(
            "http://127.0.0.1:{}{}",
            app.local_addr().port(),
            pi_gate::SESSION_PATH
        ))
        .header("Host", host)
        .header("Origin", origin);
    if forwarded {
        request = request.header("X-Forwarded-For", "100.64.0.7");
    }
    tokio::time::timeout(STEP, request.send())
        .await
        .expect("응답이 시간 안에 와야 한다")
        .expect("요청이 닿아야 한다")
        .status()
        .as_u16()
}

// 검증: 1-1
#[tokio::test]
async fn 원격_이름을_주면_그_이름의_host를_받는다() {
    let home = tempfile::tempdir().unwrap();
    let app = launch(home.path(), &["--remote-name", NAME], &|_| None).await;
    let status = page_status(&app, NAME).await;
    close(app).await;
    assert_ne!(status, 403, "원격 이름의 Host는 403이 아니어야 한다");
    assert!((200..400).contains(&status), "화면이 열려야 한다: {status}");
}

// 검증: 1-1
#[tokio::test]
async fn 원격_이름은_환경_변수로도_준다() {
    let home = tempfile::tempdir().unwrap();
    let env = |name: &str| (name == "PRICE_INHA_REMOTE_NAME").then(|| NAME.to_string());
    let app = launch(home.path(), &[], &env).await;
    let status = page_status(&app, NAME).await;
    close(app).await;
    assert!((200..400).contains(&status), "화면이 열려야 한다: {status}");
}

// 검증: 1-2
#[tokio::test]
async fn 원격_이름의_https_출처를_같은_출처로_받는다() {
    let home = tempfile::tempdir().unwrap();
    let app = launch(home.path(), &["--remote-name", NAME], &|_| None).await;
    let same = session_status(&app, NAME, &format!("https://{NAME}"), false).await;
    let other = session_status(&app, NAME, "https://other.example.ts.net", false).await;
    close(app).await;
    assert!(
        (200..300).contains(&same),
        "같은 출처의 세션 요청은 받아야 한다: {same}"
    );
    assert_eq!(other, 403, "다른 이름의 출처는 거부해야 한다");
}

// 검증: 1-3
#[tokio::test]
async fn 원격_이름으로_와도_전달_헤더가_있으면_그_컴퓨터가_아니다() {
    let home = tempfile::tempdir().unwrap();
    let app = launch(home.path(), &["--remote-name", NAME], &|_| None).await;
    let status = session_status(&app, NAME, &format!("https://{NAME}"), true).await;
    close(app).await;
    assert_eq!(
        status, 401,
        "프록시를 거친 요청은 키 없이 세션을 받지 못해야 한다"
    );
}

// 검증: 1-5
#[test]
fn 원격_이름에_포트_경로_빈칸이_있으면_읽지_못한다() {
    let home = tempfile::tempdir().unwrap();
    let base = ["--home", home.path().to_str().unwrap()];
    let with = |name: &str| {
        let mut list = args(&base);
        list.extend(args(&["--remote-name", name]));
        Settings::parse(&list, &|_| None, None)
    };
    assert!(with(NAME).is_ok(), "맞는 이름은 읽어야 한다");
    for bad in [
        "mini.example.ts.net:443",
        "mini.example.ts.net/office",
        "mini example",
        "",
        "https://mini.example.ts.net",
    ] {
        assert!(with(bad).is_err(), "{bad:?}는 읽지 못해야 한다");
    }
    let env = |name: &str| (name == "PRICE_INHA_REMOTE_NAME").then(|| "a b".to_string());
    assert!(
        Settings::parse(&args(&base), &env, None).is_err(),
        "환경 변수의 틀린 이름도 읽지 못해야 한다"
    );
}

/// 보관 폴더 · 사용자 홈 · 정의 폴더를 임시 폴더 안에 두고 실행 파일을 부른다.
fn price_inha(list: &[&str], root: &Path, env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_price-inha"));
    command
        .args(list)
        .env_clear()
        .env(price_inha::ENV_HOME, root.join("pi-home"))
        .env("HOME", root.join("user"))
        .env("USERPROFILE", root.join("user"))
        .env("LOCALAPPDATA", root.join("local"))
        .env("XDG_CONFIG_HOME", root.join("config"));
    // 윈도는 SystemRoot 없이 네트워크(Winsock)를 열지 못한다. 비밀이 없는 값이라 그대로 넘긴다.
    if let Some(system_root) = std::env::var_os("SystemRoot") {
        command.env("SystemRoot", system_root);
    }
    for (name, value) in env {
        command.env(name, value);
    }
    command.output().unwrap()
}

/// 아무도 듣지 않는 루프백 포트.
fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

// 검증: 1-6
#[test]
fn 접속_키_안내에_원격_주소가_들어간다() {
    let root = tempfile::tempdir().unwrap();
    let port = free_port().to_string();
    let out = price_inha(
        &["access-key", "--port", &port, "--remote-name", NAME],
        root.path(),
        &[],
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains(&format!("https://{NAME}/")),
        "안내에 원격 주소가 있어야 한다: {stdout}"
    );
}

// 검증: 1-7
#[test]
fn 자동_실행_정의에_원격_이름이_실린다() {
    let root = tempfile::tempdir().unwrap();
    let out = price_inha(
        &["service", "install", "--dry-run", "--remote-name", NAME],
        root.path(),
        &[],
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("--remote-name") && stdout.contains(NAME),
        "정의 인자에 원격 이름이 있어야 한다: {stdout}"
    );
}

/// 부른 명령을 모두 성공으로 답하는 가짜 실행기(시스템을 바꾸지 않는다).
struct Fake;

impl CommandRunner for Fake {
    fn run(&self, _command: &CommandLine) -> io::Result<CommandOutput> {
        Ok(CommandOutput {
            success: true,
            stdout: String::new(),
            stderr: String::new(),
        })
    }
}

fn windows_setup(home: &Path, definitions: &Path) -> ServiceSetup {
    ServiceSetup {
        os: Os::Windows,
        exe: PathBuf::from(r"C:\pi\price-inha.exe"),
        home: home.to_path_buf(),
        definition_dir: definitions.to_path_buf(),
        uid: 0,
        path_env: String::new(),
        run_args: Vec::new(),
    }
}

/// UTF-16LE(BOM 포함) 바이트를 글로.
fn utf16(bytes: &[u8]) -> String {
    assert!(
        bytes.starts_with(&[0xFF, 0xFE]),
        "UTF-16LE BOM으로 시작해야 한다"
    );
    let (pairs, left) = bytes[2..].as_chunks::<2>();
    assert!(left.is_empty(), "UTF-16 바이트 수는 짝수여야 한다");
    let units: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    String::from_utf16(&units).expect("UTF-16이어야 한다")
}

// 검증: 1-8
#[test]
fn 윈도_정의는_utf16_파일이다() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("pi-home");
    let service = Service::new(windows_setup(&home, &root.path().join("defs")), &Fake);
    service
        .install(InstallOptions {
            start_now: false,
            dry_run: false,
        })
        .expect("설치가 돼야 한다");
    let path = service.definition().path;
    let text = utf16(&std::fs::read(&path).unwrap());
    assert!(
        text.starts_with(r#"<?xml version="1.0" encoding="UTF-16"?>"#),
        "선언이 UTF-16이어야 한다: {}",
        &text[..text.len().min(60)]
    );
}

// 검증: 1-11
#[test]
fn 쓴_utf16_정의에서_보관_폴더를_다시_읽는다() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("pi-home");
    let service = Service::new(windows_setup(&home, &root.path().join("defs")), &Fake);
    service
        .install(InstallOptions {
            start_now: false,
            dry_run: false,
        })
        .expect("설치가 돼야 한다");
    assert_eq!(service.installed_home().expect("읽어야 한다"), Some(home));
}

/// 윈도에서 `service install --dry-run`이 보여 준 정의(사용자 환경을 준다).
#[cfg(windows)]
fn dry_run_with_user(domain: &str, user: &str) -> String {
    let root = tempfile::tempdir().unwrap();
    let out = price_inha(
        &["service", "install", "--dry-run"],
        root.path(),
        &[("USERDOMAIN", domain), ("USERNAME", user)],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `text`에 `needle`이 몇 번 있나.
#[cfg(windows)]
fn count(text: &str, needle: &str) -> usize {
    text.matches(needle).count()
}

// 검증: 1-9
#[cfg(windows)]
#[test]
fn 윈도_정의에_지금_사용자가_들어간다() {
    let text = dry_run_with_user("MINI", "pat");
    assert_eq!(
        count(&text, r"<UserId>MINI\pat</UserId>"),
        2,
        "로그온 트리거와 실행 주체 둘 다에 사용자가 있어야 한다: {text}"
    );
}

// 검증: 1-10
#[cfg(windows)]
#[test]
fn 사용자_이름의_xml_글자는_이스케이프한다() {
    let text = dry_run_with_user("MINI", "p&<q>");
    assert_eq!(
        count(&text, r"<UserId>MINI\p&amp;&lt;q&gt;</UserId>"),
        2,
        "사용자 이름을 이스케이프해 넣어야 한다: {text}"
    );
}
