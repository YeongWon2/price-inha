//! 로컬 측정 · 감사(옛 `scripts/nightly.sh`, GitHub CI 대신 — 2026-11-24 사용자 "깃허브 ci는 하지말자 로컬에서 다해결하면돼").
//! 판정(끝났다는 기준)은 여전히 `cargo pi verify`뿐이다. 여기 것은 손으로 돌리고, 결과는 보고로만 쓴다.
//! 결과는 target/nightly/에 남는다(.gitignore). 네트워크가 필요한 것은 audit뿐이다.
//! 실제 증권사 · AI 서버를 부르지 않는다. 도구 판은 발행 14일 넘은 것만 고정한다(QMIT 결정 8 · 9).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::time::Instant;

use crate::check::supply;
use crate::core::args::Args;
use crate::core::proc::{Cmd, have};
use crate::core::{Repo, util};
use crate::flow::verify::web::{BROWSER_JS, web_deps};
use crate::model::{self, Graph, package};

const MUTANTS_VERSION: &str = "27.1.0";
const LLVM_COV_VERSION: &str = "0.9.1";
const DENY_VERSION: &str = "0.20.2";
const OUT: &str = "target/nightly";
const HELP: &str = "로컬 측정 · 감사 (GitHub CI 대신, 2026-11-24 사용자 \"깃허브 ci는 하지말자 로컬에서 다해결하면돼\").
판정(끝났다는 기준)은 여전히 cargo pi verify 뿐이다. 여기 것은 손으로 돌리고, 결과는 보고로만 쓴다.
  cargo pi nightly audit                  보안 공지(cargo audit · cargo deny check advisories) + 모든 판 발행일 보고(supply --all)
  cargo pi nightly mutants [-p 패키지...]  변이 시험(기본: pi-rules pi-paper pi-exec pi-gate). 보고만.
  cargo pi nightly coverage               워크스페이스 줄 커버리지를 크레이트별 표로. 보고만.
  cargo pi nightly stress <runs> [cargo test 인자...]   간헐 실패 찾기: 여러 번 돌려 실패 줄만 모은다.
  cargo pi nightly e2e <runs>             브라우저 e2e(결정 23)를 여러 번 돌려 흔들리는지 · 걸린 시간을 본다.
  cargo pi nightly all                    audit · mutants · coverage 를 차례로(오래 걸린다).
정기 전체 검사는 없다(결정 17). 전체가 필요하면 사람이 cargo pi verify --full --no-cache 를 돌린다.
결과는 target/nightly/ 에 남는다(.gitignore). 네트워크가 필요한 것은 audit 뿐이다.";

/// `cargo pi nightly …`.
pub fn run(repo: &Repo, a: Args) -> i32 {
    let mut v = a.raw();
    let cmd = if v.is_empty() { String::new() } else { v.remove(0) };
    let out = repo.path(OUT);
    let _ = std::fs::create_dir_all(&out);
    let ok = match cmd.as_str() {
        "audit" => audit(repo),
        "mutants" => mutants(repo, &v),
        "coverage" => coverage(repo),
        "stress" => stress(repo, &v),
        "e2e" => e2e(repo, &v),
        "all" => {
            let a = audit(repo);
            mutants(repo, &[]);
            coverage(repo);
            a
        }
        _ => {
            println!("{HELP}");
            return 2;
        }
    };
    i32::from(!ok)
}

fn need(tool: &str, fix: &str) -> bool {
    if have(tool) {
        return true;
    }
    println!("✗ {tool} 가 없다 — 고치기: {fix}");
    false
}

fn cargo(repo: &Repo) -> Cmd {
    Cmd::new("cargo").cwd(&repo.root)
}

fn audit(repo: &Repo) -> bool {
    let mut ok = true;
    println!("== 보안 공지 (RustSec)");
    if need("cargo-audit", "cargo install cargo-audit --locked") {
        ok &= cargo(repo).arg("audit").status() == 0;
    } else {
        ok = false;
    }
    if need("cargo-deny", &format!("cargo install cargo-deny --version {DENY_VERSION} --locked")) {
        ok &= cargo(repo).args(["deny", "check", "advisories"]).status() == 0;
    } else {
        ok = false;
    }
    println!("== 모든 판 발행일 (보고만)");
    let _ = supply::run(repo, Args::new(vec!["--all".into()]));
    ok
}

/// 변이 시험. 보고만(늘 참).
fn mutants(repo: &Repo, pkgs: &[String]) -> bool {
    if !need("cargo-mutants", &format!("cargo install cargo-mutants --version {MUTANTS_VERSION} --locked")) {
        return false;
    }
    let pkgs: Vec<String> = if pkgs.is_empty() {
        ["pi-rules", "pi-paper", "pi-exec", "pi-gate"]
            .iter()
            .flat_map(|p| ["-p".to_string(), (*p).to_string()])
            .collect()
    } else {
        pkgs.to_vec()
    };
    println!("== 변이 시험 (보고만): {}", pkgs.join(" "));
    let out = format!("{OUT}/mutants");
    let _ = cargo(repo)
        .args(["mutants", "--no-shuffle", "--timeout", "180", "--build-timeout", "600", "--output", &out])
        .args(pkgs)
        .status();
    let o = repo.path(&format!("{out}/mutants.out"));
    if let Ok(t) = util::read(&o.join("outcomes.json"))
        && let Ok(d) = serde_json::from_str::<serde_json::Value>(&t)
    {
        let g = |k: &str| d.get(k).map_or_else(|| "None".into(), ToString::to_string);
        println!(
            "전체 {} · 잡음 {} · 놓침 {} · 시간 초과 {} · 빌드 불가 {}",
            g("total_mutants"),
            g("caught"),
            g("missed"),
            g("timeout"),
            g("unviable")
        );
    }
    match util::read(&o.join("missed.txt")) {
        Ok(m) if !m.is_empty() => {
            println!("-- 놓친 변이 ({})", util::rel(&repo.root, &o.join("missed.txt")));
            print!("{m}");
        }
        _ => println!("놓친 변이 없음 (또는 측정 못 함)"),
    }
    true
}

/// 크레이트별 줄 커버리지 표(llvm-cov JSON 요약에서).
fn coverage_table(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let d = v.get("data")?.get(0)?;
    let rx = regex::Regex::new(r"/crates/([^/]+)/").ok()?;
    let mut per: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for f in d.get("files")?.as_array()? {
        let name = f.get("filename")?.as_str()?;
        let k = rx.captures(name).map_or_else(|| "(그 밖)".to_string(), |c| c[1].to_string());
        let l = f.get("summary")?.get("lines")?;
        let e = per.entry(k).or_default();
        e.0 += l.get("covered")?.as_u64()?;
        e.1 += l.get("count")?.as_u64()?;
    }
    let mut s = format!("{:<12} {:>8} {:>8} {:>7}\n", "크레이트", "덮은 줄", "전체 줄", "비율");
    for (k, (c, n)) in &per {
        #[expect(clippy::cast_precision_loss, reason = "줄 수는 작다")]
        let pct = if *n > 0 { 100.0 * *c as f64 / *n as f64 } else { 0.0 };
        let _ = writeln!(s, "{k:<12} {c:>8} {n:>8} {pct:>6.1}%");
    }
    let t = d.get("totals")?.get("lines")?;
    let pct = t.get("percent")?.as_f64()?;
    let (c, n) = (t.get("covered")?.as_u64()?, t.get("count")?.as_u64()?);
    let _ = write!(s, "{:<12} {c:>8} {n:>8} {pct:>6.1}%", "전체");
    Some(s)
}

/// 줄 커버리지. 보고만(늘 참, 도구가 없으면 거짓).
fn coverage(repo: &Repo) -> bool {
    if !need(
        "cargo-llvm-cov",
        &format!(
            "cargo install cargo-llvm-cov --version {LLVM_COV_VERSION} --locked && rustup component add llvm-tools-preview"
        ),
    ) {
        return false;
    }
    println!("== 줄 커버리지 (보고만)");
    let path = format!("{OUT}/coverage.json");
    if cargo(repo).args(["llvm-cov", "--workspace", "--json", "--summary-only", "--output-path", &path]).status() != 0 {
        return true;
    }
    if let Some(t) = util::read(&repo.path(&path)).ok().and_then(|j| coverage_table(&j)) {
        println!("{t}");
    }
    true
}

fn runs(v: &[String], example: &str) -> Option<u32> {
    let n = v.first().and_then(|s| s.parse().ok());
    if n.is_none() {
        println!("몇 번 돌릴지 준다: {example}");
    }
    n
}

/// 맞는 줄만 앞에서 n개.
fn grep(text: &str, rx: &str, n: usize) -> String {
    let Ok(r) = regex::Regex::new(rx) else { return String::new() };
    text.lines().filter(|l| r.is_match(l)).take(n).collect::<Vec<_>>().join("\n")
}

fn stress(repo: &Repo, v: &[String]) -> bool {
    let Some(n) = runs(v, "cargo pi nightly stress 20 -p pi-ai") else { return false };
    let sel: Vec<String> = if v.len() > 1 { v[1..].to_vec() } else { vec!["--workspace".into()] };
    if cargo(repo).arg("test").args(sel.clone()).args(["--no-run", "-q"]).status() != 0 {
        return false;
    }
    let mut fails = 0;
    for i in 1..=n {
        let o = cargo(repo).arg("test").args(sel.clone()).arg("-q").run_merged();
        let _ = util::write(&repo.path(&format!("{OUT}/stress.txt")), &o.stdout);
        if !o.ok() {
            fails += 1;
            println!("== {i}번째 실패");
            println!("{}", grep(&o.stdout, "FAILED|panicked|left:|right:", 12));
        }
    }
    println!("실패: {fails} / {n}");
    fails == 0
}

fn e2e(repo: &Repo, v: &[String]) -> bool {
    let Some(n) = runs(v, "cargo pi nightly e2e 3") else { return false };
    let Ok(g) = Graph::load(repo) else { return false };
    let mut fails = 0;
    for m in model::existing(repo, &g) {
        let Some(wrel) = model::web_dir(repo, &m) else { continue };
        let w = repo.path(&wrel);
        if !web_deps(&w).ok() {
            return false;
        }
        if !Cmd::new("node").cwd(&w).args(["-e", BROWSER_JS]).run().ok() {
            println!("✗ 고치기: (cd {wrel} && npx playwright install chromium)");
            return false;
        }
        for i in 1..=n {
            let t0 = Instant::now();
            let o = e2e_once(repo, &m, &w);
            let _ = util::write(&repo.path(&format!("{OUT}/e2e.txt")), &o.stdout);
            let s = t0.elapsed().as_secs();
            if o.ok() {
                println!("== {m} {i}번째 통과 ({s}초)");
            } else {
                fails += 1;
                println!("== {m} {i}번째 실패 ({s}초)");
                println!("{}", grep(&o.stdout, "✘|Error:", 12));
            }
        }
    }
    println!("실패: {fails} / {n} (모듈마다)");
    fails == 0
}

fn e2e_once(repo: &Repo, m: &str, w: &Path) -> crate::core::proc::Output {
    let b = cargo(repo).args(["build", "-q", "-p", &package(m), "--bins"]).run_merged();
    if !b.ok() {
        return b;
    }
    Cmd::new("npm")
        .cwd(&repo.root)
        .arg("--prefix")
        .arg(w.to_string_lossy())
        .args(["run", "--silent", "e2e", "--"])
        .run_merged()
}

#[cfg(test)]
mod tests {
    use super::{HELP, coverage_table, run};
    use crate::core::Repo;
    use crate::core::args::Args;
    use crate::core::util::TempDir;

    /// 정기 · 안전망 전체 검사는 없다(결정 17, QMIT 07): 전체는 사람이 `verify --full --no-cache`로만.
    #[test]
    fn no_safety_net_full_run() {
        assert!(!HELP.contains("nightly full") && !HELP.contains("안전망"), "{HELP}");
        let d = TempDir::new("pi-nightly").unwrap();
        assert_eq!(run(&Repo::at(d.path()), Args::new(vec!["full".into()])), 2, "full 은 모르는 명령");
    }

    #[test]
    fn table() {
        let j = r#"{"data":[{"files":[
            {"filename":"/r/crates/store/src/a.rs","summary":{"lines":{"covered":3,"count":4}}},
            {"filename":"/r/tools/x.rs","summary":{"lines":{"covered":0,"count":0}}}],
            "totals":{"lines":{"covered":3,"count":4,"percent":75.0}}}]}"#;
        let t = coverage_table(j).unwrap_or_default();
        assert!(t.contains("store               3        4   75.0%"), "{t}");
        assert!(t.contains("(그 밖)               0        0    0.0%"), "{t}");
        assert!(t.contains("전체                  3        4   75.0%"), "{t}");
        assert!(t.ends_with("75.0%"));
    }
}
