//! 맨 아래 층: 프로세스 · git · 지문 · 시각 · 잠금 · 인자. 위 층(`model` · `check` · `flow`)을 쓰지 않는다(PD8).

pub mod args;
pub mod git;
pub mod proc;
pub mod util;

use std::path::{Path, PathBuf};

/// 아키텍처 · 컨벤션 규칙 파일(기계가 읽는다).
pub const ARCH_TOML: &str = "tools/pi-dev/architecture.toml";
/// 모듈 순서 · 에이전트 한도 파일.
pub const GRAPH_TOML: &str = "tools/pi-dev/graph.toml";
/// 도메인 문서 폴더(코드에 없는 지식).
pub const DOMAIN: &str = "docs/domain";

/// 저장소 루트와 자주 쓰는 경로.
#[derive(Debug, Clone)]
pub struct Repo {
    pub root: PathBuf,
}

impl Repo {
    /// 지금 폴더가 아니라 git 루트를 찾는다(PD2).
    pub fn find() -> Result<Self, String> {
        if let Ok(r) = std::env::var("PI_ROOT") {
            return Ok(Self { root: PathBuf::from(r) });
        }
        let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
        Ok(Self { root: git::toplevel(&cwd)? })
    }

    #[must_use]
    pub fn at(root: &Path) -> Self {
        Self { root: root.to_path_buf() }
    }

    #[must_use]
    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    /// `.pipeline/` 아래 경로.
    #[must_use]
    pub fn state(&self, rel: &str) -> PathBuf {
        self.root.join(".pipeline").join(rel)
    }
}
