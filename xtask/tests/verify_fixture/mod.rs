//! verify · red 시험이 함께 쓰는 가짜 저장소.

use std::path::{Path, PathBuf};
use std::process::Command;

/// 임시 폴더의 git 저장소.
pub struct Repo {
    _dir: tempfile::TempDir,
    pub root: PathBuf,
}

impl Repo {
    /// 빈 저장소를 만든다.
    pub fn new() -> Repo {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let r = Repo { _dir: dir, root };
        r.git(&["init", "-q", "-b", "main"]);
        r.git(&["config", "user.email", "selftest@example.invalid"]);
        r.git(&["config", "user.name", "selftest"]);
        r.git(&["config", "core.autocrlf", "false"]);
        r
    }

    /// 파일을 쓴다(폴더도 만든다).
    pub fn write(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// 파일 끝에 줄을 더한다.
    pub fn append(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        let old = std::fs::read_to_string(&p).unwrap_or_default();
        std::fs::write(p, format!("{old}\n{text}\n")).unwrap();
    }

    /// git 을 돌린다(실패하면 시험 실패).
    pub fn git(&self, args: &[&str]) -> String {
        let o = Command::new("git")
            .args(args)
            .current_dir(&self.root)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8_lossy(&o.stdout).into_owned()
    }

    /// 모두 커밋한다.
    pub fn commit(&self, msg: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", msg]);
    }

    /// 뿌리.
    pub fn path(&self) -> &Path {
        &self.root
    }
}

/// 모듈 하나(store)의 지시서 · 시험이 있는 깨끗한 저장소. red/store 태그가 붙어 있다.
pub fn module_repo() -> Repo {
    let r = Repo::new();
    r.write(
        "docs/dev/modules/store.md",
        "# store\n\n## 필수 번호\nS1, S2-1\n\n## 원본 동작 근거\n- docs/research/hermes-store.md 3절\n\n## 다른 절\nX9\n",
    );
    r.write(
        "crates/store/Cargo.toml",
        "[package]\nname = \"pi-store\"\n",
    );
    r.write(
        "crates/store/src/lib.rs",
        "//! 가짜.\npub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n",
    );
    r.write(
        "crates/store/tests/t.rs",
        "// 검증: S1, S2-1\n#[test]\nfn adds() {\n    assert_eq!(pi_store::add(1, 2), 3);\n}\n",
    );
    r.commit("base");
    r.git(&["tag", "base"]);
    r.git(&["tag", "red/store"]);
    r
}
