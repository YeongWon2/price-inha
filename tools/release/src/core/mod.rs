//! 바깥 명령 · 인자 · git · 파일 도움. 실행기(`tools/pi-dev`)의 것을 쓰지 않는다 — 저장소 도구와 실행기는
//! 서로 몰라도 따로 움직인다(결정 40).

pub mod args;
pub mod git;
pub mod proc;
pub mod util;

use std::path::PathBuf;

/// 저장소(가격인하) 루트.
#[derive(Debug, Clone)]
pub struct Repo {
    pub root: PathBuf,
}

impl Repo {
    /// `PI_ROOT`가 있으면 그곳, 없으면 지금 폴더의 git 최상위.
    pub fn find() -> Result<Self, String> {
        if let Ok(r) = std::env::var("PI_ROOT") {
            return Ok(Self {
                root: PathBuf::from(r),
            });
        }
        let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
        Ok(Self {
            root: git::toplevel(&cwd)?,
        })
    }

    /// 루트 기준 경로.
    #[must_use]
    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }
}
