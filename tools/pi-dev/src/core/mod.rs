//! 맨 아래 층: 프로세스 · git · 지문 · 시각 · 잠금 · 인자. 위 층(`model` · `check` · `flow`)을 쓰지 않는다(PD8).

pub mod args;
pub mod git;
pub mod proc;
pub mod project;
pub mod util;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use project::Project;

/// 도메인 문서 폴더(코드에 없는 지식). 작업 문서 자리와 함께 방법론의 기본값이다(결정 40).
pub const DOMAIN: &str = "docs/domain";

/// 저장소 루트와 자주 쓰는 경로. 저장소 지식(규칙 자리 · 모듈 · 이름)은 [`Project`]에서 처음 쓸 때 읽는다.
#[derive(Debug, Clone)]
pub struct Repo {
    pub root: PathBuf,
}

impl Repo {
    /// 지금 폴더가 아니라 git 루트를 찾는다(PD2).
    pub fn find() -> Result<Self, String> {
        if let Ok(r) = std::env::var("PI_ROOT") {
            return Ok(Self::at(Path::new(&r)));
        }
        let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
        Ok(Self::at(&git::toplevel(&cwd)?))
    }

    #[must_use]
    pub fn at(root: &Path) -> Self {
        Self { root: root.to_path_buf() }
    }

    #[must_use]
    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    /// 실행기 기록(장부 · 캐시 · 도장) 아래 경로. 자리는 [`state_dir`].
    #[must_use]
    pub fn state(&self, rel: &str) -> PathBuf {
        state_dir(&self.root).join(rel)
    }

    /// 저장소 선언 + 감지 결과(루트마다 한 번 읽는다).
    #[must_use]
    pub fn project(&self) -> Arc<Project> {
        project::of(&self.root)
    }

    /// 아키텍처 · 컨벤션 규칙 파일(저장소 루트 기준).
    #[must_use]
    pub fn rules_toml(&self) -> String {
        self.project().rules.clone()
    }

    /// 모듈 순서 · 한도 파일(저장소 루트 기준).
    #[must_use]
    pub fn graph_toml(&self) -> String {
        self.project().graph.clone()
    }

    /// 모듈 → 폴더(감지).
    #[must_use]
    pub fn module_dir(&self, m: &str) -> String {
        self.project().module_dir(m)
    }

    /// 모듈들이 모인 부모 폴더(감지).
    #[must_use]
    pub fn modules_parent(&self) -> String {
        self.project().parent().unwrap_or_default().to_string()
    }

    /// 모듈 → cargo 패키지 이름(감지).
    #[must_use]
    pub fn package(&self, m: &str) -> String {
        self.project().package(m)
    }

    /// 저장소 경로 → (모듈, 모듈 안 경로).
    #[must_use]
    pub fn split_module(&self, path: &str) -> Option<(String, String)> {
        self.project().split(path)
    }

    /// 모듈의 화면 프로젝트(감지).
    #[must_use]
    pub fn web_dir(&self, m: &str) -> Option<String> {
        self.project().web_dir(&self.root, m)
    }
}

/// 실행기 자신의 폴더(실행기를 품은 git 저장소 루트 기준, 예: `tools/pi-dev`). 빌드한 자리에서 계산한다 —
/// 실행기 안에 저장소 쪽 경로를 박지 않는다(결정 40).
#[must_use]
pub fn kit_dir() -> &'static str {
    static DIR: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let me = Path::new(env!("CARGO_MANIFEST_DIR"));
        me.ancestors()
            .find(|d| d.join(".git").exists())
            .and_then(|top| me.strip_prefix(top).ok())
            .map_or_else(String::new, |r| util::slash(&r.to_string_lossy()))
    })
}

/// 실행기 폴더 안 경로(저장소 루트 기준).
#[must_use]
pub fn kit(rel: &str) -> String {
    match kit_dir() {
        "" => rel.to_string(),
        d if rel.is_empty() => d.to_string(),
        d => format!("{d}/{rel}"),
    }
}

/// 루트 `root` 저장소에서 모듈 `m`의 폴더(감지, 결정 40). `Repo`가 없는 곳에서 쓴다.
#[must_use]
pub fn mdir(root: &Path, m: &str) -> String {
    project::of(root).module_dir(m)
}

/// 루트 `root` 저장소에서 모듈들이 모인 부모 폴더(감지).
#[must_use]
pub fn mparent(root: &Path) -> String {
    project::of(root).parent().unwrap_or_default().to_string()
}

/// 루트 `root` 저장소에서 모듈 `m`의 화면 폴더(감지, 못 찾으면 `<모듈>/web`).
#[must_use]
pub fn wdir(root: &Path, m: &str) -> String {
    let p = project::of(root);
    p.web_dir(root, m).unwrap_or_else(|| format!("{}/{}", p.module_dir(m), project::DEFAULT_WEB))
}

/// 옛 기록 자리(작업 트리 안, 결정 40 앞).
pub const OLD_STATE: &str = ".pipeline";

/// 실행기 기록 자리: 이 체크아웃의 git 폴더 안 `pi-dev/`(작업 트리 밖이라 저장소가 무시 줄을 둘 필요가 없다).
/// 체크아웃마다 따로다 — worktree는 `.git/worktrees/<이름>/pi-dev`. git이 없으면 옛 자리 `.pipeline/`.
/// 옛 자리에 기록이 남아 있으면 처음 부를 때 옮긴다(새 자리에 같은 이름이 있으면 그것은 두고 옛 것을 남긴다).
#[must_use]
pub fn state_dir(root: &Path) -> PathBuf {
    let old = root.join(OLD_STATE);
    let Some(git) = git_dir(root) else { return old };
    let new = git.join("pi-dev");
    if old.is_dir() {
        let _ = std::fs::create_dir_all(&new);
        for e in std::fs::read_dir(&old).into_iter().flatten().flatten() {
            let to = new.join(e.file_name());
            if !to.exists() {
                let _ = std::fs::rename(e.path(), to);
            }
        }
        let _ = std::fs::remove_dir(&old); // 비었을 때만 지워진다
    }
    new
}

/// 이 체크아웃의 git 폴더: `.git`이 폴더면 그것, 파일(`gitdir: …`, worktree)이면 그 안의 경로.
fn git_dir(root: &Path) -> Option<PathBuf> {
    let dot = root.join(".git");
    if dot.is_dir() {
        return Some(dot);
    }
    let text = std::fs::read_to_string(&dot).ok()?;
    let p = PathBuf::from(text.lines().find_map(|l| l.strip_prefix("gitdir:"))?.trim());
    Some(if p.is_relative() { root.join(p) } else { p })
}
