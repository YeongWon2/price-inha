//! 실행기 시험용 가짜 저장소(옛 selftest.py 의 fixture 와 같은 몫). 실제 저장소 · 상태는 건드리지 않는다.

use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Fx {
    pub dir: tempfile::TempDir,
}

pub struct Out {
    pub code: i32,
    pub out: String,
    pub err: String,
}

impl Out {
    pub fn all(&self) -> String {
        format!("{}{}", self.out, self.err)
    }
}

pub fn git_env(c: &mut Command) {
    c.env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@e")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@e")
        .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00+0000")
        .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00+0000");
}

impl Fx {
    /// 그래프 · 프롬프트 · 모듈 둘(store · ai)이 있는 가짜 저장소.
    pub fn new() -> Fx {
        let dir = tempfile::tempdir().unwrap();
        let fx = Fx { dir };
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        fx.write(
            "docs/dev/graph.toml",
            &std::fs::read_to_string(src.join("docs/dev/graph.toml")).unwrap(),
        );
        for p in ["r-reconcile", "n1-test", "n2-impl", "n3-review"] {
            let rel = format!("docs/dev/prompts/{p}.md");
            fx.write(&rel, &std::fs::read_to_string(src.join(&rel)).unwrap());
        }
        fx.write(".gitignore", ".pipeline/\n");
        fx.write(".gitattributes", "* text=auto eol=lf\n");
        fx.write("Cargo.lock", "# lock\n");
        for m in ["store", "ai"] {
            fx.write(
                &format!("crates/{m}/Cargo.toml"),
                &format!("[package]\nname = \"pi-{m}\"\n"),
            );
            fx.write(
                &format!("crates/{m}/src/lib.rs"),
                "pub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n",
            );
            fx.write(
                &format!("crates/{m}/tests/t.rs"),
                "// 검증: S1\n#[test]\nfn adds() {}\n#[test]\nfn adds_two() {}\n",
            );
            fx.write(
                &format!("docs/dev/modules/{m}.md"),
                &format!("# {m}\n\n## 필수 번호\n\n- S1\n\n## 원본 동작 근거\n\n- 없음\n"),
            );
        }
        fx.git(&["init", "-q", "-b", "main"]);
        fx.git(&["config", "core.autocrlf", "false"]);
        fx.git(&["add", "-A"]);
        fx.git(&["commit", "-qm", "처음"]);
        fx
    }

    pub fn root(&self) -> PathBuf {
        self.dir.path().to_path_buf()
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    pub fn write(&self, rel: &str, text: &str) {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    pub fn append(&self, rel: &str, text: &str) {
        let old = std::fs::read_to_string(self.path(rel)).unwrap_or_default();
        self.write(rel, &format!("{old}\n{text}\n"));
    }

    pub fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.path(rel)).unwrap_or_default()
    }

    pub fn git(&self, args: &[&str]) -> String {
        let mut c = Command::new("git");
        c.args(args).current_dir(self.dir.path());
        git_env(&mut c);
        let o = c.output().unwrap();
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    }

    /// `xtask <명령…>` 을 이 저장소를 뿌리로 돌린다.
    pub fn xtask(&self, args: &[&str]) -> Out {
        let mut c = Command::new(env!("CARGO_BIN_EXE_xtask"));
        c.args(args)
            .current_dir(self.dir.path())
            .env("XTASK_ROOT", self.dir.path())
            .env_remove("XTASK_LEGACY_SUB");
        git_env(&mut c);
        let o = c.output().unwrap();
        Out {
            code: o.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"),
            err: String::from_utf8_lossy(&o.stderr).replace("\r\n", "\n"),
        }
    }

    pub fn pl(&self, args: &[&str]) -> Out {
        let mut a = vec!["pipeline"];
        a.extend(args);
        self.xtask(&a)
    }

    pub fn state(&self) -> serde_json::Value {
        serde_json::from_str(&self.read(".pipeline/state.json")).unwrap()
    }

    /// 상태 파일의 모듈 값을 바꾼다(옛 selftest 의 set_state).
    pub fn set_state(&self, m: &str, kv: &[(&str, serde_json::Value)]) {
        let mut d = if self.path(".pipeline/state.json").exists() {
            self.state()
        } else {
            let g: toml::Table = toml::from_str(&self.read("docs/dev/graph.toml")).unwrap();
            let mut d = serde_json::json!({});
            for m in g["modules"].as_table().unwrap().keys() {
                d[m] = serde_json::json!({"stage": "todo", "fails": 0, "last_fail": "", "rounds": 0, "log": []});
            }
            d
        };
        for (k, v) in kv {
            d[m][*k] = v.clone();
        }
        self.write(".pipeline/state.json", &serde_json::to_string(&d).unwrap());
    }

    pub fn stage(&self, m: &str) -> String {
        self.state()[m]["stage"].as_str().unwrap_or("").to_string()
    }

    /// 다시 열고 R 을 시작한다.
    pub fn reopened(&self, lock: bool) {
        let mut a = vec!["reopen", "store"];
        if lock {
            a.push("--lock");
        }
        a.push("자체 시험");
        self.pl(&a);
        self.pl(&["start", "R", "store"]);
    }

    /// 지시서에 대조 표를 더한다.
    pub fn table(&self, rows: &[(&str, &str, &str)]) {
        let body: Vec<String> = rows
            .iter()
            .map(|(p, v, w)| format!("| {p} | {v} | {w} |"))
            .collect();
        self.append(
            "docs/dev/modules/store.md",
            &format!(
                "### 대조\n\n| 시험 · 문서 경로 | 판정 | 근거 |\n|---|---|---|\n{}",
                body.join("\n")
            ),
        );
    }
}
