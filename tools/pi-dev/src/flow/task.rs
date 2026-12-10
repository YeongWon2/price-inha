//! 작업 문서 명령 `cargo pi task …`(PD40 ~ PD49). 장부(`progress.md`)는 이 명령만 쓴다.

mod cmd;
mod lock;
mod promote;
mod unlock;
pub use cmd::{load_progress, locked_ids, locked_tests};
pub use lock::lock_holds;
pub mod progress;
pub mod spec;

use std::path::PathBuf;

use crate::core::Repo;
use crate::core::args::Args;

const USAGE: &str = "\
cargo pi task new <id> --module <모듈>[,…]      스펙 틀 만들기 — 모듈 코드(crates/)를 고칠 때만 (id: YYYY-MM-DD-영문-이름)
cargo pi task check [<id>]                     스펙 · 장부 판정
cargo pi task fill <id> [--reset]              사람 동의 뒤 스펙 작업내용 → 남은 일
cargo pi task test <번호> <시험 파일> [--lock]  시험이 실패함을 증명하고 잠금(--lock: 지금 통과, 사람만: --relock)
cargo pi task unlock <시험 파일> --why \"<까닭>\"  틀린 잠긴 시험의 잠금 풀기(남은 일만, 까닭은 장부에) → 고쳐 다시 task test
cargo pi task done <번호>                      시험이 통과하면 완료로
cargo pi task add \"<문장>\" --module <모듈> [--after <번호> | --first]
cargo pi task note \"<글>\" [--decision]        확인요청에 남길 것(--decision: 약속과 결정)
cargo pi task edit-note <순번> \"<글>\" [--decision]
cargo pi task remove-note <순번> [--decision]
cargo pi task move <id>                        약속과 결정 · 원본 근거 → docs/domain/
cargo pi task close <id>                       작업 문서를 지우고 도메인 문서와 함께 커밋
cargo pi task drop <id>                        채우지 않은 · 커밋하지 않은 작업 틀 지우기
";

/// 작업 폴더 경로들.
#[derive(Debug, Clone)]
pub struct TaskPaths {
    pub id: String,
    pub dir: PathBuf,
    pub spec: PathBuf,
    pub progress: PathBuf,
    pub state: PathBuf,
}

impl TaskPaths {
    #[must_use]
    pub fn new(repo: &Repo, id: &str) -> Self {
        let dir = repo.path(&format!("docs/tasks/{id}"));
        Self {
            id: id.to_string(),
            spec: dir.join("spec.md"),
            progress: dir.join("progress.md"),
            state: repo.state(&format!("tasks/{id}.json")),
            dir,
        }
    }
}

/// 있는 작업 id들(이름 순).
#[must_use]
pub fn list(repo: &Repo) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(repo.path("docs/tasks")) else {
        return Vec::new();
    };
    let mut v: Vec<String> =
        rd.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

/// 채운(장부가 있는) 작업 — 수정 전 훅의 order-intake가 본다.
#[must_use]
pub fn active(repo: &Repo) -> Vec<String> {
    list(repo).into_iter().filter(|id| TaskPaths::new(repo, id).progress.is_file()).collect()
}

/// `cargo pi task …`.
pub fn run(repo: &Repo, mut args: Args) -> i32 {
    let Some(sub) = args.next() else {
        print!("{USAGE}");
        return 2;
    };
    let r = match sub.as_str() {
        "new" => cmd::new(repo, args),
        "check" => cmd::check(repo, args),
        "fill" => cmd::fill(repo, args),
        "test" => cmd::test(repo, args),
        "done" => cmd::done(repo, args),
        "unlock" => unlock::unlock(repo, args),
        "add" => cmd::add(repo, args),
        "note" | "edit-note" | "remove-note" => cmd::note(repo, &sub, args),
        "move" => promote::move_out(repo, args),
        "close" => promote::close(repo, args),
        "drop" => promote::discard(repo, args),
        _ => {
            print!("모르는 task 명령: {sub}\n{USAGE}");
            return 2;
        }
    };
    match r {
        Ok(msg) => {
            println!("{msg}");
            0
        }
        Err(e) => {
            println!("✗ {e}");
            1
        }
    }
}
