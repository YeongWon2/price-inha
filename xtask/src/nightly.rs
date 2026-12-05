//! 로컬 측정 · 감사 (옛 `scripts/nightly.sh`; GitHub CI 대신, 2026-11-24 사용자 "깃허브 ci는 하지말자 로컬에서 다해결하면돼").
//! 판정(끝났다는 기준)은 여전히 verify 뿐이다. 여기 것은 손으로 돌리고, 결과는 보고로만 쓴다.
//! 결과는 target/nightly/ 에 남는다. 네트워크가 필요한 것은 audit 뿐이다. 실제 증권사 · AI 서버를 부르지 않는다.
//! 도구 판은 발행 14일 넘은 것만 고정한다(QMIT 결정 8 · 9): cargo-mutants 27.1.0, cargo-llvm-cov 0.9.1.

use crate::common::{say, say_err};
use crate::release::tools::{has_cmd, status_in};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

const USAGE: &str = "로컬 측정 · 감사 (GitHub CI 대신, 2026-11-24 사용자 \"깃허브 ci는 하지말자 로컬에서 다해결하면돼\").
판정(끝났다는 기준)은 여전히 cargo xtask verify 뿐이다. 여기 것은 손으로 돌리고, 결과는 보고로만 쓴다.
  cargo xtask nightly audit                  보안 공지(cargo audit · cargo deny check advisories) + 모든 판 발행일 보고(supply --all)
  cargo xtask nightly mutants [-p 패키지...]  변이 시험(기본: pi-rules pi-paper pi-exec pi-gate). 보고만.
  cargo xtask nightly coverage               워크스페이스 줄 커버리지를 크레이트별 표로. 보고만.
  cargo xtask nightly stress <runs> [cargo test 인자...]   간헐 실패 찾기: 여러 번 돌려 실패 줄만 모은다.
  cargo xtask nightly e2e <runs>             브라우저 e2e(결정 23)를 여러 번 돌려 흔들리는지 · 걸린 시간을 본다.
  cargo xtask nightly all                    audit · mutants · coverage 를 차례로(오래 걸린다).
결과는 target/nightly/ 에 남는다(.gitignore). 네트워크가 필요한 것은 audit 뿐이다.";

const MUTANTS_VERSION: &str = "27.1.0";
const LLVM_COV_VERSION: &str = "0.9.1";
const DENY_VERSION: &str = "0.20.2";
/// 모든 모듈(옛 lib.sh 의 ALL_MODULES 차례).
const ALL_MODULES: [&str; 20] = [
    "store",
    "secrets",
    "ai",
    "market",
    "paper",
    "gate",
    "server",
    "template",
    "rules",
    "approval",
    "exec",
    "data",
    "trigger",
    "agent",
    "journal",
    "knowledge",
    "backup",
    "office",
    "notify",
    "channel",
];

struct Ctx {
    root: PathBuf,
    out: PathBuf,
}

impl Ctx {
    fn run(&self, cmd: &[&str]) -> i32 {
        status_in(&self.root, cmd, &[])
    }

    /// 명령을 돌려 출력(표준 출력 + 오류)을 파일에 쓴다. 끝 코드.
    fn run_to(&self, cmd: &[&str], file: &Path) -> i32 {
        let Some((prog, args)) = cmd.split_first() else {
            return 0;
        };
        match Command::new(prog)
            .args(args)
            .current_dir(&self.root)
            .output()
        {
            Ok(o) => {
                let mut b = o.stdout;
                b.extend(o.stderr);
                let _ = std::fs::write(file, b);
                o.status.code().unwrap_or(1)
            }
            Err(e) => {
                let _ = std::fs::write(file, format!("{prog} 를 띄우지 못했다: {e}\n"));
                127
            }
        }
    }
}

/// 도구가 없으면 고치는 법을 알리고 false.
fn need(tool: &str, how: &str) -> bool {
    if has_cmd(tool) {
        return true;
    }
    say(&format!("✗ {tool} 가 없다 — 고치기: {how}"));
    false
}

fn run_audit(cx: &Ctx) -> i32 {
    let mut fail = 0;
    say("== 보안 공지 (RustSec)");
    if !need("cargo-audit", "cargo install cargo-audit --locked")
        || cx.run(&["cargo", "audit"]) != 0
    {
        fail = 1;
    }
    let deny = format!("cargo install cargo-deny --version {DENY_VERSION} --locked");
    if !need("cargo-deny", &deny) || cx.run(&["cargo", "deny", "check", "advisories"]) != 0 {
        fail = 1;
    }
    say("== 모든 판 발행일 (보고만)");
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    cx.run(&[&exe, "supply", "--all"]);
    fail
}

fn show(v: Option<&serde_json::Value>) -> String {
    match v {
        None | Some(serde_json::Value::Null) => "None".to_string(),
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(x) => x.to_string(),
    }
}

fn read_json(p: &Path) -> Option<serde_json::Value> {
    serde_json::from_slice(&std::fs::read(p).ok()?).ok()
}

fn run_mutants(cx: &Ctx, args: &[String]) -> i32 {
    if !need(
        "cargo-mutants",
        &format!("cargo install cargo-mutants --version {MUTANTS_VERSION} --locked"),
    ) {
        return 1;
    }
    let mut pkgs: Vec<String> = args.to_vec();
    if pkgs.is_empty() {
        for p in ["pi-rules", "pi-paper", "pi-exec", "pi-gate"] {
            pkgs.push("-p".to_string());
            pkgs.push(p.to_string());
        }
    }
    say(&format!("== 변이 시험 (보고만): {}", pkgs.join(" ")));
    let dir = cx.out.join("mutants").to_string_lossy().into_owned();
    let mut c = vec![
        "cargo",
        "mutants",
        "--no-shuffle",
        "--timeout",
        "180",
        "--build-timeout",
        "600",
        "--output",
        &dir,
    ];
    c.extend(pkgs.iter().map(String::as_str));
    cx.run(&c);
    let o = cx.out.join("mutants/mutants.out");
    if let Some(d) = read_json(&o.join("outcomes.json")) {
        say(&format!(
            "전체 {} · 잡음 {} · 놓침 {} · 시간 초과 {} · 빌드 불가 {}",
            show(d.get("total_mutants")),
            show(d.get("caught")),
            show(d.get("missed")),
            show(d.get("timeout")),
            show(d.get("unviable"))
        ));
    }
    let missed = std::fs::read_to_string(o.join("missed.txt")).unwrap_or_default();
    if missed.is_empty() {
        say("놓친 변이 없음 (또는 측정 못 함)");
    } else {
        say(&format!(
            "-- 놓친 변이 ({})",
            o.join("missed.txt").to_string_lossy()
        ));
        say(missed.trim_end_matches('\n'));
    }
    0 // 보고만
}

fn num(v: &serde_json::Value, path: &[&str]) -> f64 {
    let mut cur = v;
    for k in path {
        match cur.get(k) {
            Some(x) => cur = x,
            None => return 0.0,
        }
    }
    cur.as_f64().unwrap_or(0.0)
}

fn run_coverage(cx: &Ctx) -> i32 {
    let how = format!(
        "cargo install cargo-llvm-cov --version {LLVM_COV_VERSION} --locked && rustup component add llvm-tools-preview"
    );
    if !need("cargo-llvm-cov", &how) {
        return 1;
    }
    say("== 줄 커버리지 (보고만)");
    let path = cx.out.join("coverage.json");
    let p = path.to_string_lossy().into_owned();
    if cx.run(&[
        "cargo",
        "llvm-cov",
        "--workspace",
        "--json",
        "--summary-only",
        "--output-path",
        &p,
    ]) != 0
    {
        return 0;
    }
    let Some(d) = read_json(&path).and_then(|j| j.get("data").and_then(|x| x.get(0)).cloned())
    else {
        return 0;
    };
    let rx = regex::Regex::new(r"/crates/([^/]+)/").ok();
    let mut per: std::collections::BTreeMap<String, (f64, f64)> = std::collections::BTreeMap::new();
    for f in d
        .get("files")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default()
    {
        let name = f.get("filename").and_then(|x| x.as_str()).unwrap_or("");
        let k = rx
            .as_ref()
            .and_then(|r| r.captures(name))
            .map(|c| c[1].to_string())
            .unwrap_or("(그 밖)".to_string());
        let e = per.entry(k).or_insert((0.0, 0.0));
        e.0 += num(&f, &["summary", "lines", "covered"]);
        e.1 += num(&f, &["summary", "lines", "count"]);
    }
    say(&format!(
        "{:<12} {:>8} {:>8} {:>7}",
        "크레이트", "덮은 줄", "전체 줄", "비율"
    ));
    for (k, (c, n)) in &per {
        let pct = if *n != 0.0 { 100.0 * c / n } else { 0.0 };
        say(&format!("{k:<12} {c:>8} {n:>8} {pct:>6.1}%"));
    }
    let t = |k: &str| num(&d, &["totals", "lines", k]);
    say(&format!(
        "{:<12} {:>8} {:>8} {:>6.1}%",
        "전체",
        t("covered"),
        t("count"),
        t("percent")
    ));
    0
}

/// node_modules 를 package-lock 그대로 맞춘다. 지문이 지난 npm ci 때와 같고 node_modules 가 있으면 건너뛴다.
fn web_deps(cx: &Ctx, w: &str) -> bool {
    let wd = cx.root.join(w);
    let lock = wd.join("package-lock.json");
    let want = std::fs::read(&lock)
        .map(|b| hex::encode(Sha256::digest(&b)))
        .unwrap_or_default();
    let stamp = wd.join("node_modules/.pi-lock.sha256");
    let have = std::fs::read_to_string(&stamp)
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let installed = wd.join("node_modules/.package-lock.json");
    if installed.is_file() {
        if want == have {
            return true;
        }
        let mtime = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        if have.is_empty() && mtime(&lock) <= mtime(&installed) {
            let _ = std::fs::write(&stamp, format!("{want}\n"));
            return true;
        }
    }
    let ok = status_in(
        &wd,
        &["npm", "ci", "--no-audit", "--no-fund", "--loglevel=error"],
        &[],
    ) == 0;
    if ok {
        let _ = std::fs::write(&stamp, format!("{want}\n"));
    }
    ok
}

/// 브라우저 e2e 가 쓸 Playwright chromium(headless shell)이 받아져 있는가. 받지 않는다.
fn web_e2e_browser(cx: &Ctx, w: &str) -> bool {
    const JS: &str = r#"
const fs = require("fs"), os = require("os"), path = require("path");
const list = JSON.parse(fs.readFileSync("node_modules/playwright-core/browsers.json", "utf8")).browsers;
const shell = list.find((b) => b.name === "chromium-headless-shell");
const env = process.env.PLAYWRIGHT_BROWSERS_PATH;
const home = os.homedir();
const base = env && env !== "0" ? env
  : env === "0" ? path.join("node_modules", "playwright-core", ".local-browsers")
  : process.platform === "darwin" ? path.join(home, "Library", "Caches", "ms-playwright")
  : process.platform === "win32" ? path.join(process.env.LOCALAPPDATA || home, "ms-playwright")
  : path.join(process.env.XDG_CACHE_HOME || path.join(home, ".cache"), "ms-playwright");
const dir = path.join(base, `chromium_headless_shell-${shell.revision}`);
if (!fs.existsSync(path.join(dir, "INSTALLATION_COMPLETE"))) {
  console.log(`Playwright chromium(headless shell ${shell.revision})이 없다: ${dir}`);
  process.exit(1);
}"#;
    status_in(&cx.root.join(w), &["node", "-e", JS], &[]) == 0
}

/// 몇 번 돌릴지(없으면 알리고 None).
fn runs_arg(a: Option<&String>, how: &str) -> Option<u64> {
    match a.and_then(|x| x.parse().ok()) {
        Some(n) => Some(n),
        None => {
            say_err(&format!("몇 번 돌릴지 준다: {how}"));
            None
        }
    }
}

/// 출력 파일에서 그 무늬의 줄을 12줄까지.
fn grep_head(file: &Path, pats: &[&str]) {
    let text = String::from_utf8_lossy(&std::fs::read(file).unwrap_or_default()).into_owned();
    for l in text
        .lines()
        .filter(|l| pats.iter().any(|p| l.contains(p)))
        .take(12)
    {
        say(l);
    }
}

fn run_e2e(cx: &Ctx, args: &[String]) -> i32 {
    let Some(runs) = runs_arg(args.first(), "cargo xtask nightly e2e 3") else {
        return 1;
    };
    let mut fails = 0;
    let file = cx.out.join("e2e.txt");
    for m in ALL_MODULES
        .iter()
        .filter(|m| cx.root.join(format!("crates/{m}/Cargo.toml")).is_file())
    {
        let w = format!("crates/{m}/web");
        if !cx.root.join(&w).join("package.json").is_file() {
            continue;
        }
        if !web_deps(cx, &w) {
            return 1;
        }
        if !web_e2e_browser(cx, &w) {
            say(&format!(
                "✗ 고치기: (cd {w} && npx playwright install chromium)"
            ));
            return 1;
        }
        let pkg = if *m == "server" {
            "price-inha".to_string()
        } else {
            format!("pi-{m}")
        };
        for i in 1..=runs {
            let t0 = std::time::Instant::now();
            let ok = cx.run_to(&["cargo", "build", "-q", "-p", &pkg, "--bins"], &file) == 0
                && cx.run_to(
                    &["npm", "--prefix", &w, "run", "--silent", "e2e", "--"],
                    &file,
                ) == 0;
            let secs = t0.elapsed().as_secs();
            if ok {
                say(&format!("== {m} {i}번째 통과 ({secs}초)"));
            } else {
                fails += 1;
                say(&format!("== {m} {i}번째 실패 ({secs}초)"));
                grep_head(&file, &["✘", "Error:"]);
            }
        }
    }
    say(&format!("실패: {fails} / {runs} (모듈마다)"));
    i32::from(fails != 0)
}

fn run_stress(cx: &Ctx, args: &[String]) -> i32 {
    let Some(runs) = runs_arg(args.first(), "cargo xtask nightly stress 20 -p pi-ai") else {
        return 1;
    };
    let mut sel: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    if sel.is_empty() {
        sel.push("--workspace");
    }
    let mut build = vec!["cargo", "test"];
    build.extend(&sel);
    build.extend(["--no-run", "-q"]);
    if cx.run(&build) != 0 {
        return 1;
    }
    let file = cx.out.join("stress.txt");
    let mut test = vec!["cargo", "test"];
    test.extend(&sel);
    test.push("-q");
    let mut fails = 0;
    for i in 1..=runs {
        if cx.run_to(&test, &file) != 0 {
            fails += 1;
            say(&format!("== {i}번째 실패"));
            grep_head(&file, &["FAILED", "panicked", "left:", "right:"]);
        }
    }
    say(&format!("실패: {fails} / {runs}"));
    i32::from(fails != 0)
}

/// 명령 입구. 종료 코드를 돌려준다.
pub fn main(args: &[String]) -> i32 {
    let root = crate::pipeline::root();
    let out = root.join("target/nightly");
    let _ = std::fs::create_dir_all(&out);
    let cx = Ctx { root, out };
    let (cmd, rest) = match args.split_first() {
        Some((c, r)) => (c.as_str(), r),
        None => ("", args),
    };
    match cmd {
        "audit" => run_audit(&cx),
        "mutants" => run_mutants(&cx, rest),
        "coverage" => run_coverage(&cx),
        "stress" => run_stress(&cx, rest),
        "e2e" => run_e2e(&cx, rest),
        "all" => {
            let a = run_audit(&cx);
            run_mutants(&cx, &[]);
            run_coverage(&cx);
            a
        }
        _ => {
            say(USAGE);
            2
        }
    }
}
