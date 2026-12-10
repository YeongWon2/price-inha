//! 검사기 자체 시험(옛 `scripts/selftest.py`). 검사기(`tools/pi-dev`)의 시험을 돌리고,
//! 통과하면 지금 규칙의 지문을 `.git/pi-dev/selftest.ok`에 남긴다. verify 0번이 이 도장을 본다.

use crate::core::Repo;
use crate::core::args::Args;
use crate::core::proc::Cmd;
use crate::core::util;

/// 규칙 지문에 넣는 것: 규칙 파일, 자체 시험(`tools/pi-dev/tests/selftest`), 자체 시험이 판정에 쓰는 검사기 파일
/// (`checker::selftest_files` — 자체 시험이 부르는 명령에서 참조로 닿는 파일). 이것이 바뀌면 자체 시험을 다시 돌린다.
/// 검사기의 다른 파일(훅 · 작업 흐름 · 릴리스 등)이 바뀌면 G2가 검사기 시험(0b, `cargo test`)으로 본다.
fn rule_files(repo: &Repo) -> Vec<String> {
    let kit = crate::core::kit;
    vec![
        kit("Cargo.toml"),
        kit("Cargo.lock"),
        repo.rules_toml(),
        repo.graph_toml(),
        crate::core::project::PROJECT_TOML.into(),
        "Cargo.toml".into(),
        "clippy.toml".into(),
        "deny.toml".into(),
    ]
}

/// 검사 규칙의 지문(경로 + 내용, 경로 순).
#[must_use]
pub fn rules_hash(repo: &Repo) -> String {
    let mut files = rule_files(repo);
    files.extend(crate::flow::affected::checker::selftest_files(&repo.root));
    let mut stack = vec![repo.path(&crate::flow::affected::checker::selftest())];
    while let Some(x) = stack.pop() {
        for e in std::fs::read_dir(&x).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                files.push(util::rel(&repo.root, &p));
            }
        }
    }
    files.sort();
    let parts: Vec<String> = files
        .iter()
        .map(|f| {
            let b = std::fs::read(repo.path(f)).unwrap_or_default();
            // 루트 Cargo.toml은 판 줄을 뺀다 — 판 올리기만으로 자체 시험을 다시 돌리지 않는다.
            let h = if f == "Cargo.toml" {
                let t = String::from_utf8_lossy(&b);
                util::sha256_hex(crate::flow::affected::fp::without_own_versions(f, &t).as_bytes())
            } else {
                util::sha256_hex(&b)
            };
            format!("{f} {h}")
        })
        .collect();
    util::sha256_hex(parts.join("\n").as_bytes())
}

/// `cargo pi selftest [--if-stale]` — `--if-stale`: 지금 규칙의 도장이 있으면 돌지 않는다(저장소 도구가 부른다).
pub fn run(repo: &Repo, mut a: Args) -> i32 {
    let if_stale = a.flag("--if-stale");
    if let Err(e) = a.rest() {
        eprintln!("{e}");
        return 2;
    }
    if if_stale && crate::flow::verify::selftest_stamped(repo) {
        println!("✓ 검사기 자체 시험 — 지금 규칙의 도장이 있다");
        return 0;
    }
    let manifest = crate::core::kit("Cargo.toml");
    println!("검사기 자체 시험: cargo test ({})", crate::core::kit_dir());
    let code = Cmd::new("cargo")
        .cwd(&repo.root)
        // dev 판: 돌고 있는 release 실행 파일을 덮지 않는다(윈도). --nocapture: 경우마다 걸린 시간을 바로 보인다.
        .args(["test", "-q", "--manifest-path", &manifest, "--", "--nocapture"])
        .env("PI_SELFTEST", "1")
        .status();
    if code != 0 {
        println!(
            "✗ 검사기 자체 시험 실패 — 고치기: 위 실패한 시험을 본다. 검사기를 고쳤다면 시험이 옛 동작을 잠근 것인지 먼저 본다"
        );
        return 1;
    }
    let h = rules_hash(repo);
    if let Err(e) = util::write(&repo.state("selftest.ok"), &format!("{h}\n")) {
        println!("✗ 도장을 쓰지 못함: {e}");
        return 2;
    }
    println!("✓ 검사기 자체 시험 통과 — 지금 규칙으로 도장(.git/pi-dev/selftest.ok)");
    0
}
