//! 80차 테스트: 윈도 서비스는 창 없이(작업 2026-12-09-hidden-service 1-1 · 1-2 · 1-4 ~ 1-6).
//!
//! 예약 작업이 서버를 `conhost.exe --headless`로 감싸 띄우고, 멈출 때는 감싼 conhost 아래 남는
//! 서버 프로세스도 끝낸다. 바깥 명령은 가짜 실행기로 받아 적기만 한다(시스템을 바꾸지 않는다).

use std::io;
use std::path::{Path, PathBuf};

use price_inha::{
    CommandLine, CommandOutput, CommandRunner, InstallOptions, Os, Service, ServiceSetup,
};

/// 부른 명령을 모두 성공으로 답하는 가짜 실행기.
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

/// 정의 글에서 `<태그>…</태그>` 사이.
fn between<'a>(text: &'a str, tag: &str) -> &'a str {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = text.find(&open).map(|i| i + open.len()).expect("여는 태그");
    let end = text[start..].find(&close).expect("닫는 태그") + start;
    &text[start..end]
}

fn definition_text(home: &Path, defs: &Path) -> String {
    let service = Service::new(windows_setup(home, defs), &Fake);
    let report = service
        .install(InstallOptions {
            start_now: false,
            dry_run: true,
        })
        .expect("등록 계획이 돼야 한다");
    report.definition.expect("정의가 있어야 한다").contents
}

fn text_of(command: &CommandLine) -> String {
    format!("{} {}", command.program, command.args.join(" "))
}

/// 이 보관 폴더로 도는 서버 프로세스를 끝내는 명령인가.
fn kills_server(command: &CommandLine, home: &Path) -> bool {
    let text = text_of(command);
    text.contains(&home.display().to_string()) && text.contains("price-inha")
}

fn is_schtasks(command: &CommandLine, verb: &str) -> bool {
    command.program == "schtasks" && command.args.iter().any(|a| a == verb)
}

// 1-1
#[test]
fn 윈도_정의는_conhost_headless_로_띄운다() {
    let root = tempfile::tempdir().unwrap();
    let text = definition_text(&root.path().join("pi-home"), &root.path().join("defs"));
    let program = between(&text, "Command").to_ascii_lowercase();
    assert!(
        program.ends_with(r"\system32\conhost.exe"),
        "실행 프로그램이 conhost.exe 여야 한다: {program}"
    );
    assert!(
        between(&text, "Arguments").starts_with("--headless "),
        "인자가 --headless 로 시작해야 한다: {}",
        between(&text, "Arguments")
    );
}

// 1-2
#[test]
fn headless_뒤에_실행_파일과_run_인자가_이어진다() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("pi-home");
    let text = definition_text(&home, &root.path().join("defs"));
    let args = between(&text, "Arguments");
    let rest = args
        .strip_prefix("--headless ")
        .expect("--headless 로 시작");
    let exe_at = rest.find(r"C:\pi\price-inha.exe").expect("실행 파일 경로");
    let run_at = rest.find("run --home").expect("run --home");
    let home_at = rest.find(&home.display().to_string()).expect("보관 폴더");
    assert!(
        exe_at < run_at && run_at < home_at,
        "실행 파일 → run --home → 보관 폴더 순서여야 한다: {args}"
    );
}

// 1-4
#[test]
fn 멈추면_예약_작업을_끝낸_뒤_서버_프로세스도_끝낸다() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("pi-home");
    let service = Service::new(windows_setup(&home, &root.path().join("defs")), &Fake);
    let report = service.stop().expect("멈춤이 돼야 한다");
    let end = report
        .commands
        .iter()
        .position(|c| is_schtasks(c, "/End"))
        .expect("예약 작업 끝내기");
    let kill = report
        .commands
        .iter()
        .position(|c| kills_server(c, &home))
        .expect("서버 프로세스 끝내기");
    assert!(
        end < kill,
        "끝내기 뒤에 프로세스를 끝내야 한다: {:?}",
        report.commands
    );
}

// 1-5
#[test]
fn 다시_띄우면_끝내기_프로세스_끝내기_띄우기_순서다() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("pi-home");
    let service = Service::new(windows_setup(&home, &root.path().join("defs")), &Fake);
    let report = service.restart().expect("다시 띄우기가 돼야 한다");
    let at = |pred: &dyn Fn(&CommandLine) -> bool| {
        report
            .commands
            .iter()
            .position(pred)
            .unwrap_or_else(|| panic!("명령이 있어야 한다: {:?}", report.commands))
    };
    let end = at(&|c| is_schtasks(c, "/End"));
    let kill = at(&|c| kills_server(c, &home));
    let run = at(&|c| is_schtasks(c, "/Run"));
    assert!(end < kill && kill < run, "{:?}", report.commands);
}

// 1-6
#[test]
fn 지우기_전에_서버_프로세스를_끝낸다() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("pi-home");
    let service = Service::new(windows_setup(&home, &root.path().join("defs")), &Fake);
    service
        .install(InstallOptions {
            start_now: false,
            dry_run: false,
        })
        .expect("등록이 돼야 한다");
    let report = service.uninstall(false).expect("지우기가 돼야 한다");
    let kill = report
        .commands
        .iter()
        .position(|c| kills_server(c, &home))
        .expect("서버 프로세스 끝내기");
    let delete = report
        .commands
        .iter()
        .position(|c| is_schtasks(c, "/Delete"))
        .expect("예약 작업 지우기");
    assert!(kill < delete, "{:?}", report.commands);
}
