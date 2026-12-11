//! 3w 화면(Vite): 의존성 · 형 검사 · vitest · 빌드 dist 대조 · 3l 린트 · 3e e2e (결정 23).

use std::path::{Path, PathBuf};

use super::plan::{Plan, words};
use super::report::Report;
use super::shared::module_pkgs;
use super::sys::{capture, cmd, sha256_hex, strs, which};

/// `npm --prefix <w> <인자…>` 명령.
pub fn npm(root: &Path, w: &str, args: &[&str]) -> std::process::Command {
    let mut a = strs(&["--prefix", w]);
    a.extend(strs(args));
    cmd(root, "npm", &a)
}

/// node_modules 를 package-lock 그대로 맞춘다. 지난 npm ci 때와 lock 지문이 같고 node_modules 가 있으면 건너뛴다.
pub fn web_deps(root: &Path, w: &str) -> (bool, String) {
    let dir = root.join(w);
    let Ok(lock) = std::fs::read(dir.join("package-lock.json")) else {
        return (false, format!("{w}/package-lock.json 을 읽지 못했다"));
    };
    let want = sha256_hex(&lock);
    let stamp = dir.join("node_modules/.pi-lock.sha256");
    let have = std::fs::read_to_string(&stamp)
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let installed = dir.join("node_modules/.package-lock.json");
    if installed.is_file() {
        if want == have {
            return (true, String::new());
        }
        // 지문을 적기 전에 깐 것: lock 이 더 새롭지 않으면 그대로 쓰고 지문만 적는다(예전 규칙과 같은 판단)
        if have.is_empty() && !newer(&dir.join("package-lock.json"), &installed) {
            return (
                std::fs::write(&stamp, format!("{want}\n")).is_ok(),
                String::new(),
            );
        }
    }
    let args = strs(&["ci", "--no-audit", "--no-fund", "--loglevel=error"]);
    let (code, out) = capture(cmd(&dir, "npm", &args));
    if code != 0 {
        return (false, out);
    }
    (std::fs::write(&stamp, format!("{want}\n")).is_ok(), out)
}

/// `a` 가 `b` 보다 새로운가(`[ a -nt b ]`).
fn newer(a: &Path, b: &Path) -> bool {
    let m = |p: &Path| std::fs::metadata(p).and_then(|x| x.modified()).ok();
    match (m(a), m(b)) {
        (Some(x), Some(y)) => x > y,
        (Some(_), None) => true,
        _ => false,
    }
}

/// 빌드 결과 폴더의 지문(파일 이름 + 내용). 없으면 `none`.
fn dist_hash(root: &Path, rel: &str) -> String {
    if !root.join(rel).is_dir() {
        return "none".to_string();
    }
    let mut acc = String::new();
    for f in super::shared::walk_files(root, rel, &[]) {
        let body = std::fs::read(root.join(&f)).unwrap_or_default();
        acc.push_str(&format!("{} {}\n", sha256_hex(&body), &f[rel.len()..]));
    }
    sha256_hex(acc.as_bytes())
}

/// 지금 dist 가 소스로 다시 빌드한 것과 같은가.
fn web_dist_fresh(root: &Path, w: &str) -> (bool, String) {
    let dist = format!("{w}/dist");
    let before = dist_hash(root, &dist);
    let (code, out) = capture(cmd(
        &root.join(w),
        "npm",
        &strs(&["run", "--silent", "build"]),
    ));
    if code != 0 {
        return (false, out);
    }
    if before != dist_hash(root, &dist) {
        let msg = format!(
            "빌드하니 dist 가 바뀌었다 — 고치기: npm --prefix {w} run build 결과를 함께 커밋한다"
        );
        return (false, format!("{out}{msg}"));
    }
    (true, out)
}

/// 브라우저 e2e 가 쓸 Playwright chromium(headless shell)이 받아져 있는가. 받지 않는다 — 없으면 까닭.
pub fn web_e2e_browser(root: &Path, w: &str) -> Result<(), String> {
    let dir = root.join(w);
    let list = std::fs::read_to_string(dir.join("node_modules/playwright-core/browsers.json"))
        .map_err(|e| format!("playwright-core/browsers.json 을 읽지 못했다: {e}"))?;
    let v: serde_json::Value = serde_json::from_str(&list).map_err(|e| e.to_string())?;
    let rev = v["browsers"]
        .as_array()
        .and_then(|bs| bs.iter().find(|b| b["name"] == "chromium-headless-shell"))
        .and_then(|b| b["revision"].as_str())
        .ok_or("browsers.json 에 chromium-headless-shell 이 없다")?;
    let env = std::env::var("PLAYWRIGHT_BROWSERS_PATH").unwrap_or_default();
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default();
    let base = if !env.is_empty() && env != "0" {
        PathBuf::from(&env)
    } else if env == "0" {
        dir.join("node_modules/playwright-core/.local-browsers")
    } else if cfg!(target_os = "macos") {
        home.join("Library/Caches/ms-playwright")
    } else if cfg!(windows) {
        std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or(home)
            .join("ms-playwright")
    } else {
        std::env::var("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| home.join(".cache"))
            .join("ms-playwright")
    };
    let d = base.join(format!("chromium_headless_shell-{rev}"));
    if d.join("INSTALLATION_COMPLETE").exists() {
        Ok(())
    } else {
        Err(format!(
            "Playwright chromium(headless shell {rev})이 없다: {}",
            d.display()
        ))
    }
}

/// 시연 서버를 띄워 화면을 기계가 누른다. 실행 파일은 cargo 증분 빌드가 먼저 맞춘다.
fn web_e2e(root: &Path, m: &str, w: &str, sel: &[String]) -> (bool, String) {
    let mut a = strs(&["build", "-q"]);
    a.extend(module_pkgs(m));
    a.push("--bins".to_string());
    let (code, out) = capture(cmd(root, "cargo", &a));
    if code != 0 {
        return (false, out);
    }
    let mut args = strs(&["--prefix", w, "run", "--silent", "e2e", "--"]);
    args.extend_from_slice(sel);
    let (code, out2) = capture(cmd(root, "npm", &args));
    (code == 0, format!("{out}{out2}"))
}

/// 3w · 3l · 3e: 계획의 화면 모듈마다.
pub fn web_steps(r: &mut Report, root: &Path, plan: &Plan, rec: &dyn Fn(&str, &str, &[String])) {
    for m in plan.list("WEB_MODS") {
        let w = format!("crates/{m}/web");
        let g = |k: &str| plan.get(&format!("{k}_{m}"));
        let all = format!(
            "{}{}{}{}{}",
            g("TSC"),
            g("LINT"),
            g("VITEST"),
            g("BUILD"),
            g("E2E")
        );
        if !["run", "all", "related", "tests", "specs"]
            .iter()
            .any(|k| all.contains(k))
        {
            continue;
        }
        if which("npm").is_none() {
            r.bad(&format!(
                "3w 화면: npm 없음 ({m}) — 고치기: Node.js LTS 를 설치한다"
            ));
            continue;
        }
        let deps = format!("3w 화면 의존성 (npm ci — package-lock 지문이 같으면 건너뜀): {m}");
        if !r.run_with(&deps, None, || web_deps(root, &w)) {
            continue;
        }
        let fpw = g("FPW");
        if g("TSC") == "run" {
            let c = npm(root, &w, &["run", "--silent", "typecheck"]);
            if r.run(&format!("3w 화면 형 검사 (tsc): {m}"), c) {
                rec(&format!("tsc:{m}"), &fpw, &[]);
            }
        } else {
            r.ok(&format!("3w 화면 형 검사 (tsc): {m} — 캐시"));
        }
        vitest(r, root, &m, &w, plan, rec);
        match g("BUILD").as_str() {
            "run" => {
                let name = format!("3w 화면 빌드 · dist 대조: {m}");
                if r.run_with(&name, None, || web_dist_fresh(root, &w)) {
                    rec(&format!("build:{m}"), &fpw, &[]);
                }
            }
            "done" => r.ok(&format!("3w 화면 빌드 · dist 대조: {m} — 캐시")),
            _ => {}
        }
        if g("LINT") == "run" {
            let fix = "아래 [규칙]이 가리킨 코드를 고친다(eslint-disable 같은 주석으로 끄지 않는다). 잠긴 시험이 걸리거나 규칙이 틀렸으면 멈추고 알린다";
            let c = npm(root, &w, &["run", "--silent", "lint"]);
            if r.run_fix(&format!("3l 화면 린트 (eslint): {m}"), fix, c) {
                rec(&format!("lint:{m}"), &fpw, &[]);
            }
        } else {
            r.ok(&format!("3l 화면 린트 (eslint): {m} — 캐시"));
        }
        e2e(r, root, &m, &w, plan, rec);
    }
}

fn vitest(
    r: &mut Report,
    root: &Path,
    m: &str,
    w: &str,
    plan: &Plan,
    rec: &dyn Fn(&str, &str, &[String]),
) {
    let fpw = plan.get(&format!("FPW_{m}"));
    match plan.get(&format!("VITEST_{m}")).as_str() {
        "all" => {
            let c = npm(root, w, &["test", "--silent"]);
            if r.run(&format!("3w 화면 시험 (vitest 전체): {m}"), c) {
                rec(&format!("vitest:{m}"), &fpw, &strs(&["*"]));
            }
        }
        "related" | "tests" => {
            let vfiles = plan.list(&format!("VFILES_{m}"));
            let (tests, srcs): (Vec<String>, Vec<String>) = vfiles
                .iter()
                .cloned()
                .partition(|f| f.starts_with("../tests/web/"));
            let tests: Vec<String> = tests.iter().map(|f| f["../".len()..].to_string()).collect();
            let mut vok = true;
            if !srcs.is_empty() {
                let mut a = vec![
                    "exec",
                    "--",
                    "vitest",
                    "related",
                    "--run",
                    "--passWithNoTests",
                ];
                a.extend(srcs.iter().map(String::as_str));
                let name =
                    format!("3w 화면 시험 (vitest related: import 그래프로 이어진 시험): {m}");
                vok &= r.run(&name, npm(root, w, &a));
            }
            if !tests.is_empty() {
                let mut a = vec!["exec", "--", "vitest", "run"];
                a.extend(tests.iter().map(String::as_str));
                let name = format!(
                    "3w 화면 시험 (vitest: 바뀐 시험 · 파일을 읽는 시험 {}개): {m}",
                    tests.len()
                );
                vok &= r.run(&name, npm(root, w, &a));
            }
            if vok {
                rec(&format!("vitest:{m}"), &fpw, &vfiles);
            }
        }
        "done" => r.ok(&format!("3w 화면 시험 (vitest): {m} — 캐시")),
        _ => {}
    }
}

fn e2e(
    r: &mut Report,
    root: &Path,
    m: &str,
    w: &str,
    plan: &Plan,
    rec: &dyn Fn(&str, &str, &[String]),
) {
    let kind = plan.get(&format!("E2E_{m}"));
    let specs = words(&plan.get(&format!("SPECS_{m}")));
    if kind == "done" {
        r.ok(&format!("3e 브라우저 e2e: {m} — 캐시"));
        return;
    }
    if kind != "all" && kind != "specs" {
        return;
    }
    let sel: Vec<String> = if kind == "specs" {
        specs.iter().map(|s| format!("e2e/{s}")).collect()
    } else {
        Vec::new()
    };
    let label = if kind == "specs" {
        format!("3e 브라우저 e2e (playwright: spec {}개): {m}", specs.len())
    } else {
        format!("3e 브라우저 e2e (playwright): {m}")
    };
    if let Err(why) = web_e2e_browser(root, w) {
        r.bad(&format!(
            "{label} — 브라우저 없음. {why} — 고치기: (cd {w} && npx playwright install chromium)"
        ));
        return;
    }
    let tmp = std::env::temp_dir();
    let fix = format!(
        "아래 실패한 시험을 본다(trace · 스크린샷: {t}/price-inha-e2e, 시연 서버 로그: {t}/price-inha-e2e-server.log). 잠긴 시험은 고치지 않고 화면 · 서버 코드를 고친다. 시험이 틀렸으면 멈추고 알린다",
        t = tmp.display().to_string().trim_end_matches(['/', '\\'])
    );
    if r.run_with(&label, Some(&fix), || web_e2e(root, m, w, &sel)) {
        let items = if kind == "all" { strs(&["*"]) } else { specs };
        rec(&format!("e2e:{m}"), &plan.get(&format!("FPE_{m}")), &items);
    }
}
