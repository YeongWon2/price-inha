//! `cargo xtask supply` 자체 시험(옛 scripts/selftest.py 의 공급망 몫). 바깥 네트워크는 부르지 않는다 —
//! 늘 `--offline-fixture`(가짜 발행일 표)로 돌린다.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use tempfile::TempDir;

const LOCK_HEAD: &str = "# 가짜 잠금 파일\nversion = 4\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\n\
                         source = \"registry+https://github.com/rust-lang/crates.io-index\"\n";

const NPM_LOCK: &str = r#"{
  "name": "web",
  "lockfileVersion": 3,
  "packages": {
    "": {"name": "web", "version": "0.0.0"},
    "node_modules/three": {"version": "0.1.0", "resolved": "https://registry.npmjs.org/three/-/three-0.1.0.tgz"},
    "node_modules/@scope/kit": {"version": "2.0.0", "resolved": "https://registry.npmjs.org/@scope/kit/-/kit-2.0.0.tgz"},
    "node_modules/local": {"version": "1.0.0", "resolved": "file:../local"},
    "node_modules/linked": {"version": "1.0.0", "link": true}
  }
}
"#;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

struct Fixture {
    _tmp: TempDir,
    root: PathBuf,
    times: PathBuf,
}

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

impl Fixture {
    /// `Cargo.lock` · 규칙 파일이 있는 저장소를 만들고 `base` 태그를 단다.
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("repo");
        fs::create_dir_all(root.join("docs/dev")).unwrap();
        fs::copy(
            repo_root().join("docs/dev/architecture.toml"),
            root.join("docs/dev/architecture.toml"),
        )
        .unwrap();
        fs::write(root.join("Cargo.lock"), LOCK_HEAD).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.email", "selftest@example.invalid"]);
        git(&root, &["config", "user.name", "selftest"]);
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "base"]);
        git(&root, &["tag", "base"]);
        let times = tmp.path().join("supply-fixture.json");
        fs::write(
            &times,
            "{\"now\": \"2026-11-24T00:00:00Z\", \"cargo\": {\"leftpad@9.9.9\": \"2026-11-20T00:00:00Z\",\
             \"leftpad@9.9.8\": \"2026-10-01T00:00:00Z\", \"serde@1.0.0\": \"2026-11-23T00:00:00Z\"},\
             \"npm\": {\"three@0.1.0\": \"2026-11-23T12:00:00.000Z\", \"@scope/kit@2.0.0\": \"2026-01-01T00:00:00.000Z\"}}\n",
        )
        .unwrap();
        Fixture {
            _tmp: tmp,
            root,
            times,
        }
    }

    fn new_lock(&self, ver: &str) {
        let p = self.root.join("Cargo.lock");
        let old = fs::read_to_string(&p).unwrap();
        fs::write(
            &p,
            format!(
                "{old}\n[[package]]\nname = \"leftpad\"\nversion = \"{ver}\"\n\
                 source = \"registry+https://github.com/rust-lang/crates.io-index\"\n"
            ),
        )
        .unwrap();
    }

    fn run(&self, extra: &[&str]) -> (i32, String) {
        let mut args: Vec<String> =
            vec!["--since".into(), "base".into(), "--offline-fixture".into()];
        args.push(self.times.to_string_lossy().into_owned());
        args.extend(extra.iter().map(|s| s.to_string()));
        let mut lines = Vec::new();
        let code = xtask::supply::run(&self.root, &args, &mut |l| lines.push(l.to_string()));
        (code, lines.join("\n"))
    }
}

#[test]
fn young_new_version_is_caught() {
    let fx = Fixture::new();
    fx.new_lock("9.9.9");
    let (code, out) = fx.run(&[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("공급망 발행일: 기준 base 에 없던 새 판 1개 (기준 14일)"),
        "{out}"
    );
    assert!(
        out.contains(
            "✗ [SUPPLY-YOUNG] cargo leftpad 9.9.9 — 2026-11-20 발행, 4일 지남 (기준 14일)"
        ),
        "{out}"
    );
    assert!(
        out.contains("공급망 실패: 14일이 안 된 새 판 1개."),
        "{out}"
    );
}

#[test]
fn old_new_version_passes() {
    let fx = Fixture::new();
    fx.new_lock("9.9.8");
    let (code, out) = fx.run(&[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.ends_with("공급망 발행일 통과"), "{out}");
}

#[test]
fn security_fix_passes_even_if_young() {
    let fx = Fixture::new();
    fx.new_lock("9.9.9");
    let p = fx.root.join("docs/dev/architecture.toml");
    let text = fs::read_to_string(&p).unwrap().replace(
        "security_fixes = [\n",
        "security_fixes = [\n  { crate = \"leftpad\", version = \"9.9.9\", advisory = \"RUSTSEC-0000-0000\", reason = \"시험\" },\n",
    );
    fs::write(&p, text).unwrap();
    let (code, out) = fx.run(&[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("✓ [SUPPLY-SECFIX] cargo leftpad 9.9.9 — 2026-11-20 발행, 4일 지남. RUSTSEC-0000-0000 을 고친 판"), "{out}");
    assert!(out.contains("공급망 발행일 통과"), "{out}");
}

#[test]
fn days_flag_overrides_rule() {
    let fx = Fixture::new();
    fx.new_lock("9.9.9");
    let (code, out) = fx.run(&["--days", "3"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("(기준 3일)"), "{out}");
}

#[test]
fn unknown_time_exits_3() {
    let fx = Fixture::new();
    fx.new_lock("1.0.0");
    let (code, out) = fx.run(&[]);
    assert_eq!(code, 3, "{out}");
    assert!(
        out.contains("? [SUPPLY-UNKNOWN] cargo leftpad 1.0.0 — 발행일을 받지 못했다"),
        "{out}"
    );
}

#[test]
fn missing_base_ref_exits_2() {
    let fx = Fixture::new();
    let (code, out) = fx.run(&["--since", "no-such-ref"]);
    assert_eq!(code, 2, "{out}");
    assert_eq!(
        out,
        "✗ 기준 판 no-such-ref 를 찾을 수 없다 — 고치기: git fetch origin 하거나 --since <ref> 를 준다"
    );
}

#[test]
fn all_reports_every_version_and_exits_0() {
    let fx = Fixture::new();
    fx.new_lock("9.9.9");
    let (code, out) = fx.run(&["--all"]);
    assert_eq!(code, 0, "{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "공급망 발행일: 모든 판 2개 (보고만, 기준 14일)");
    assert!(
        out.contains("✗ [SUPPLY-YOUNG] cargo leftpad 9.9.9"),
        "{out}"
    );
    assert!(
        out.contains("✗ [SUPPLY-YOUNG] cargo serde 1.0.0 — 2026-11-23 발행, 1일 지남"),
        "{out}"
    );
    assert!(
        out.ends_with("\n14일 안의 판 2개, 확인 못한 판 0개 (보고만)"),
        "{out}"
    );
}

#[test]
fn npm_lock_registry_packages_are_checked() {
    let fx = Fixture::new();
    fs::create_dir_all(fx.root.join("crates/server/web")).unwrap();
    fs::write(
        fx.root.join("crates/server/web/package-lock.json"),
        NPM_LOCK,
    )
    .unwrap();
    let (code, out) = fx.run(&[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("새 판 2개"), "{out}");
    assert!(
        out.contains("✗ [SUPPLY-YOUNG] npm three 0.1.0 — 2026-11-23 발행, 0일 지남"),
        "{out}"
    );
    assert!(!out.contains("@scope/kit"), "{out}");
    assert!(!out.contains("local") && !out.contains("linked"), "{out}");
}

#[test]
fn head_ref_reads_committed_lock() {
    let fx = Fixture::new();
    fx.new_lock("9.9.9");
    let (code, out) = fx.run(&["--head", "base"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("새 판 0개"), "{out}");
}

#[test]
fn bad_arguments_exit_2() {
    let fx = Fixture::new();
    assert_eq!(fx.run(&["--days", "x"]).0, 2);
    assert_eq!(fx.run(&["--bogus"]).0, 2);
    assert_eq!(fx.run(&["--since"]).0, 2);
}
