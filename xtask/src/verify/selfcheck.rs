//! 0 검사기 자체 시험: `cargo test -p xtask`를 입력 지문(하네스 코드 · 규칙 파일)으로 캐시한다.
//! `.pipeline/selftest.ok`는 `cargo test -p xtask`가 통과한 때의 지문 하나다(verify 0번 · release-all 이 같이 쓴다).
//! 지문이 그 파일과 같으면 다시 돌리지 않는다. 시험이 검사기를 부를 때는 `PI_SELFTEST=1`로 건너뛴다.

use std::path::Path;

use super::report::Report;
use super::sys::{cmd, git, sha256_hex, strs};

/// 지문에 넣는 것: 하네스 크레이트와 규칙 파일.
const INPUTS: [&str; 7] = [
    "xtask",
    "docs/dev/architecture.toml",
    "docs/dev/graph.toml",
    "Cargo.toml",
    "Cargo.lock",
    "clippy.toml",
    "deny.toml",
];

/// 검사 규칙 전체의 지문. 규칙이나 검사기가 바뀌면 자체 시험을 다시 돌려야 한다.
pub fn rules_hash(root: &Path) -> String {
    let mut args = vec!["ls-files", "-co", "--exclude-standard", "--"];
    args.extend(INPUTS);
    let (_, list) = git(root, &args);
    let mut files: Vec<&str> = list.lines().filter(|l| !l.is_empty()).collect();
    files.sort_unstable();
    let mut acc = String::new();
    for f in files {
        let body = std::fs::read(root.join(f)).unwrap_or_default();
        acc.push_str(&format!("{} {f}\n", sha256_hex(&body)));
    }
    sha256_hex(acc.as_bytes())
}

/// `cargo test -p xtask`가 지금 규칙으로 통과했다고 `.pipeline/selftest.ok`에 적는다.
pub fn record_pass(root: &Path) {
    let _ = std::fs::create_dir_all(root.join(".pipeline"));
    let line = format!("{}\n", rules_hash(root));
    let _ = std::fs::write(root.join(".pipeline/selftest.ok"), line);
}

/// 0 검사기 자체 시험 (+ pre-push 관문이 켜져 있는지 참고).
pub fn selftest(r: &mut Report, root: &Path) {
    if std::env::var("PI_SELFTEST").as_deref() == Ok("1") {
        return;
    }
    let now = rules_hash(root);
    let ok_file = root.join(".pipeline/selftest.ok");
    let have = std::fs::read_to_string(&ok_file).unwrap_or_default();
    if have.trim() == now {
        r.ok("0 검사기 자체 시험 (지금 규칙으로 통과함)");
    } else {
        let c = cmd(root, "cargo", &strs(&["test", "-p", "xtask"]));
        if r.run("0 검사기 자체 시험 (cargo test -p xtask)", c) {
            record_pass(root);
        }
    }
    let ci = std::env::var("CI").unwrap_or_default();
    let (_, hooks) = git(root, &["config", "core.hooksPath"]);
    if ci.is_empty() && hooks.trim() != ".githooks" {
        crate::common::say(
            "- 참고: pre-push 관문이 꺼져 있다 — 켜기: git config core.hooksPath .githooks",
        );
    }
}
