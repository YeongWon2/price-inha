//! 80차 동작 잠금: 정의를 바꿔도 보관 폴더는 지금처럼 정의에서 다시 읽는다
//! (작업 2026-12-09-hidden-service 1-3).

use std::io;
use std::path::{Path, PathBuf};

use price_inha::{
    CommandLine, CommandOutput, CommandRunner, InstallOptions, Os, Service, ServiceSetup,
};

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

// 1-3
#[test]
fn 등록한_정의에서_보관_폴더를_다시_읽는다() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("pi home");
    let service = Service::new(windows_setup(&home, &root.path().join("defs")), &Fake);
    service
        .install(InstallOptions {
            start_now: false,
            dry_run: false,
        })
        .expect("등록이 돼야 한다");
    assert_eq!(service.installed_home().expect("읽어야 한다"), Some(home));
}
