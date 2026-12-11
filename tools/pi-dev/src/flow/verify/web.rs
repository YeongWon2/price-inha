//! 3w 화면(Vite): 의존성 · 형 검사 · vitest · 빌드한 dist가 커밋된 것과 같은가 · 3l 린트 · 3e e2e(결정 23).

use std::path::{Path, PathBuf};

use super::Run;
use crate::core::proc::{Cmd, Output, have};
use crate::core::util;
use crate::flow::affected::Plan;

/// Playwright chromium(headless shell)이 받아져 있는가. 받지 않는다(용량 · 네트워크) — 없으면 까닭을 돌려준다.
/// 자리는 Playwright가 정하는 것과 같다: `PLAYWRIGHT_BROWSERS_PATH`(`0`이면 `node_modules` 안) · 없으면 OS 캐시 폴더.
pub(crate) fn browser_ready(w: &Path) -> Result<(), String> {
    browser_check(w, |k| std::env::var(k).ok())
}

fn browser_check(w: &Path, env: impl Fn(&str) -> Option<String>) -> Result<(), String> {
    let env = |k: &str| env(k).filter(|v| !v.is_empty());
    let json = "node_modules/playwright-core/browsers.json";
    let text = std::fs::read_to_string(w.join(json)).map_err(|e| format!("{json} 을 읽지 못함: {e}"))?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{json}: {e}"))?;
    let rev = v["browsers"]
        .as_array()
        .and_then(|a| a.iter().find(|b| b["name"] == "chromium-headless-shell"))
        .and_then(|b| b["revision"].as_str())
        .ok_or_else(|| format!("{json} 에 chromium-headless-shell 이 없다"))?;
    let home = PathBuf::from(env(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default());
    let base = match env("PLAYWRIGHT_BROWSERS_PATH").as_deref() {
        Some("0") => w.join("node_modules/playwright-core/.local-browsers"),
        Some(p) => w.join(p),
        None if cfg!(target_os = "macos") => home.join("Library/Caches/ms-playwright"),
        None if cfg!(windows) => env("LOCALAPPDATA").map_or(home, PathBuf::from).join("ms-playwright"),
        None => env("XDG_CACHE_HOME").map_or_else(|| home.join(".cache"), PathBuf::from).join("ms-playwright"),
    };
    let dir = base.join(format!("chromium_headless_shell-{rev}"));
    if dir.join("INSTALLATION_COMPLETE").is_file() {
        Ok(())
    } else {
        Err(format!("Playwright chromium(headless shell {rev})이 없다: {}", dir.display()))
    }
}

fn done(code: i32, text: String) -> Output {
    Output { code, stdout: text, stderr: String::new() }
}

fn sha_file(p: &Path) -> Option<String> {
    std::fs::read(p).ok().map(|b| util::sha256_hex(&b))
}

/// `node_modules`를 `package-lock` 그대로 맞춘다. lock 지문이 지난 `npm ci` 때와 같고 `node_modules`가 있으면 건너뛴다.
pub(crate) fn web_deps(w: &Path) -> Output {
    let Some(want) = sha_file(&w.join("package-lock.json")) else {
        return done(1, "package-lock.json 이 없다\n".into());
    };
    let stamp = w.join("node_modules/.pi-lock.sha256");
    let got = util::read(&stamp).unwrap_or_default().trim().to_string();
    let nm_lock = w.join("node_modules/.package-lock.json");
    if nm_lock.is_file() {
        if want == got {
            return done(0, String::new());
        }
        // 지문을 적기 전에 깐 것: lock이 더 새롭지 않으면 그대로 쓰고 지문만 적는다
        let mtime = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let newer = matches!((mtime(&w.join("package-lock.json")), mtime(&nm_lock)), (Some(a), Some(b)) if a > b);
        if got.is_empty() && !newer {
            let _ = util::write(&stamp, &format!("{want}\n"));
            return done(0, String::new());
        }
    }
    let o = Cmd::new("npm").cwd(w).args(["ci", "--no-audit", "--no-fund", "--loglevel=error"]).run_merged();
    if o.ok() {
        let _ = util::write(&stamp, &format!("{want}\n"));
    }
    o
}

/// 빌드 결과 폴더의 지문(파일 이름 + 내용).
fn dist_hash(d: &Path) -> String {
    if !d.is_dir() {
        return "none".into();
    }
    let mut files = Vec::new();
    let mut stack = vec![d.to_path_buf()];
    while let Some(x) = stack.pop() {
        for e in std::fs::read_dir(&x).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { stack.push(p) } else { files.push(p) }
        }
    }
    files.sort();
    let parts: Vec<String> =
        files.iter().map(|f| format!("{} {}", sha_file(f).unwrap_or_default(), util::rel(d, f))).collect();
    util::sha256_hex(parts.join("\n").as_bytes())
}

/// 지금 dist가 소스로 다시 빌드한 것과 같은가.
fn dist_fresh(w: &Path, wrel: &str) -> Output {
    let before = dist_hash(&w.join("dist"));
    let o = Cmd::new("npm").cwd(w).args(["run", "--silent", "build"]).run_merged();
    if !o.ok() {
        return o;
    }
    if dist_hash(&w.join("dist")) == before {
        return done(0, o.stdout);
    }
    done(
        1,
        format!("{}빌드하니 dist 가 바뀌었다 — 고치기: npm --prefix {wrel} run build 결과를 함께 커밋한다\n", o.stdout),
    )
}

fn tmpdir() -> String {
    std::env::var("TMPDIR").ok().filter(|t| !t.is_empty()).unwrap_or_else(|| "/tmp".into())
}

/// 린트 · tsc가 볼 파일, 전체인가("*" — 사람이 `--full`로 부름), 알림 글.
fn lint_scope(v: &str) -> (Vec<String>, bool, String) {
    let files: Vec<String> = v.split_whitespace().map(str::to_string).collect();
    let whole = files.iter().any(|f| f == "*");
    let scope = if whole {
        "전체".to_string()
    } else {
        format!("바뀐 파일과 그것을 import하는 파일 {}개", files.len())
    };
    (files, whole, scope)
}

/// 화면 모듈 하나.
pub fn module(r: &mut Run<'_>, p: &Plan, m: &str) {
    let wrel = crate::core::wdir(&r.repo.root, m);
    let w = r.repo.path(&wrel);
    let get = |k: &str| p.get(&format!("{k}_{m}")).to_string();
    let (fpw, fpe) = (get("FPW"), get("FPE"));
    let (tsc, lint, vit, bld, e2e) = (get("TSC"), get("LINT"), get("VITEST"), get("BUILD"), get("E2E"));
    let all = format!("{tsc}{lint}{vit}{bld}{e2e}");
    if !["run", "all", "related", "tests", "specs"].iter().any(|x| all.contains(x)) {
        return;
    }
    if !have("npm") {
        r.bad(&format!("3w 화면: npm 없음 ({m}) — 고치기: Node.js LTS 를 설치한다"));
        return;
    }
    if !r.show(&format!("3w 화면 의존성 (npm ci — package-lock 지문이 같으면 건너뜀): {m}"), None, &web_deps(&w))
    {
        return;
    }
    let npm = || Cmd::new("npm").cwd(&r.repo.root).args(["--prefix", wrel.as_str()]);
    let (lintf, whole, scope) = lint_scope(&get("LINTF"));
    match tsc.as_str() {
        "run" => {
            let o = npm().args(["run", "--silent", "typecheck"]).run_merged();
            let (o, outside) = if whole { (o, 0) } else { only_errors_in(o, &lintf) };
            let label = format!("3w 화면 형 검사 (tsc — {scope}의 오류): {m}");
            if outside > 0 {
                println!("  참고: 고른 파일 밖의 형 오류 {outside}줄은 이 변경과 이어지지 않아 막지 않는다");
            }
            if r.show(&label, None, &o) {
                r.rec(&format!("tsc:{m}"), &fpw, &lintf);
            }
        }
        "done" => r.ok(&format!("3w 화면 형 검사 (tsc): {m} — 캐시")),
        _ => {}
    }
    // 고른 시험은 화면 폴더 안에서 부른다 — 밖에서 부르면 vitest가 설정(jsdom · include)을 읽지 못한다.
    let light = r.light;
    if light {
        r.skip_light(&format!("3w 화면 시험 (vitest) · 화면 빌드 · dist 대조 · 3e 브라우저 e2e: {m}"));
    } else {
        vitest(r, m, &vit, &get("VFILES"), &fpw, (&npm(), &Cmd::new("npm").cwd(&w)));
    }
    match bld.as_str() {
        _ if light => {}
        "run" => {
            if r.show(&format!("3w 화면 빌드 · dist 대조: {m}"), None, &dist_fresh(&w, &wrel)) {
                r.rec(&format!("build:{m}"), &fpw, &[]);
            }
        }
        "done" => r.ok(&format!("3w 화면 빌드 · dist 대조: {m} — 캐시")),
        _ => {}
    }
    match lint.as_str() {
        "run" => {
            let fix = "아래 [규칙]이 가리킨 코드를 고친다(eslint-disable · oxlint-disable 같은 주석으로 끄지 않는다). 잠긴 시험이 걸리거나 규칙이 틀렸으면 멈추고 알린다";
            // 린트 도구는 저장소가 정한다(결정 41): 화면 폴더의 `lint` 스크립트가 파일 없이는 전부, 뒤에 붙인
            // 파일(크레이트 기준 경로)이 있으면 그 파일만 본다. 실행기는 도구 이름 · 설정 자리를 모른다.
            let c = npm().args(["run", "--silent", "lint"]);
            let c = if whole { c } else { c.arg("--").args(lintf.clone()) };
            let label = format!("3l 화면 린트 ({scope}): {m}");
            if r.run_fix(&label, Some(fix), &c) {
                r.rec(&format!("lint:{m}"), &fpw, &lintf);
            }
        }
        "done" => r.ok(&format!("3l 화면 린트: {m} — 캐시")),
        _ => {}
    }
    if !light {
        e2e_step(r, m, &e2e, &get("SPECS"), &fpe, (&w, &wrel));
    }
}

/// tsc 출력에서 고른 파일(크레이트 기준 `web/src/…` · `tests/…`)의 오류만 남긴다: (남긴 결과, 뺀 오류 줄 수).
/// tsc 는 화면 폴더(`web/`)에서 돌아 경로가 그 폴더 기준(`src/x.ts(1,2): error …` · `../tests/…`)이다.
fn only_errors_in(o: crate::core::proc::Output, files: &[String]) -> (crate::core::proc::Output, usize) {
    if o.ok() {
        return (o, 0);
    }
    let all = format!("{}{}", o.stdout, o.stderr);
    let crate_rel = |p: &str| -> String {
        let p = p.replace('\\', "/");
        match p.strip_prefix("../") {
            Some(r) => r.to_string(),
            None => format!("web/{p}"),
        }
    };
    let (mut keep, mut out) = (Vec::new(), 0usize);
    let mut current_kept = true;
    for l in all.lines() {
        if let Some((path, _)) = l.split_once('(').filter(|_| l.contains("): error TS")) {
            current_kept = files.iter().any(|f| *f == crate_rel(path.trim()));
            if !current_kept {
                out += 1;
            }
        }
        if current_kept {
            keep.push(l);
        }
    }
    let errors = keep.iter().filter(|l| l.contains("): error TS")).count();
    let has_paths = all.lines().any(|l| l.contains("): error TS"));
    if has_paths && errors == 0 {
        return (crate::core::proc::Output { code: 0, stdout: String::new(), stderr: String::new() }, out);
    }
    (crate::core::proc::Output { code: o.code, stdout: keep.join("\n"), stderr: String::new() }, out)
}

fn vitest(r: &mut Run<'_>, m: &str, vit: &str, vfiles: &str, fpw: &str, (npm, in_web): (&Cmd, &Cmd)) {
    match vit {
        "all" => {
            if r.run(&format!("3w 화면 시험 (vitest 전체): {m}"), &npm.clone().args(["test", "--silent"])) {
                r.rec(&format!("vitest:{m}"), fpw, &["*".into()]);
            }
        }
        "related" | "tests" => {
            let (mut srcs, mut tests) = (Vec::new(), Vec::new());
            for f in vfiles.split_whitespace() {
                if f.starts_with("../tests/web/") { tests.push(f.to_string()) } else { srcs.push(f.to_string()) }
            }
            let mut ok = true;
            if !srcs.is_empty() {
                let c =
                    in_web.clone().args(["exec", "--", "vitest", "related", "--run", "--passWithNoTests"]).args(srcs);
                ok &= r.run(&format!("3w 화면 시험 (vitest related: import 그래프로 이어진 시험): {m}"), &c);
            }
            if !tests.is_empty() {
                let label = format!("3w 화면 시험 (vitest: 바뀐 시험 · 파일을 읽는 시험 {}개): {m}", tests.len());
                ok &= r.run(&label, &in_web.clone().args(["exec", "--", "vitest", "run"]).args(tests));
            }
            if ok {
                let items: Vec<String> = vfiles.split_whitespace().map(str::to_string).collect();
                r.rec(&format!("vitest:{m}"), fpw, &items);
            }
        }
        "done" => r.ok(&format!("3w 화면 시험 (vitest): {m} — 캐시")),
        _ => {}
    }
}

fn e2e_step(r: &mut Run<'_>, m: &str, e2e: &str, specs: &str, fpe: &str, (w, wrel): (&Path, &str)) {
    match e2e {
        "all" | "specs" => {
            let specs: Vec<&str> = specs.split_whitespace().collect();
            let sel: Vec<String> =
                if e2e == "specs" { specs.iter().map(|s| format!("e2e/{s}")).collect() } else { Vec::new() };
            let n = if e2e == "specs" { format!(": spec {}개", specs.len()) } else { String::new() };
            let label = format!("3e 브라우저 e2e (playwright{n}): {m}");
            if let Err(why) = browser_ready(w) {
                r.bad(&format!(
                    "{label} — 브라우저 없음. {why} — 고치기: (cd {wrel} && npx playwright install chromium)"
                ));
                return;
            }
            let t = tmpdir();
            let fix = format!(
                "아래 실패한 시험을 본다(trace · 스크린샷: {t}/price-inha-e2e, 시연 서버 로그: {t}/price-inha-e2e-server.log). 잠긴 시험은 고치지 않고 화면 · 서버 코드를 고친다. 시험이 틀렸으면 멈추고 알린다. 다음 검사는 실패한 시험부터 다시 돈다(결정 21)"
            );
            let build = r.cargo().args(["build", "-q", "-p", &r.repo.package(m), "--bins"]).run_merged();
            let key = if e2e == "all" { "*".to_string() } else { specs.join(" ") };
            let o = if build.ok() { super::rerun::e2e(r, m, (w, wrel), &sel, &key) } else { build };
            if r.show(&label, Some(&fix), &o) {
                let items: Vec<String> =
                    if e2e == "all" { vec!["*".into()] } else { specs.iter().map(|s| (*s).to_string()).collect() };
                r.rec(&format!("e2e:{m}"), fpe, &items);
            }
        }
        "done" => r.ok(&format!("3e 브라우저 e2e: {m} — 캐시")),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::{browser_check, only_errors_in};

    #[test]
    fn tsc_errors_only_in_picked_files() {
        let o = crate::core::proc::Output {
            code: 2,
            stdout: "src/a.ts(1,2): error TS1: x\n  more\n../tests/web/b.test.ts(3,4): error TS2: y\nsrc/c.ts(1,1): error TS3: z"
                .into(),
            stderr: String::new(),
        };
        let (k, out) = only_errors_in(o.clone(), &["web/src/a.ts".into()]);
        assert!(
            !k.ok() && k.stdout.contains("TS1") && k.stdout.contains("more") && !k.stdout.contains("TS2"),
            "{}",
            k.stdout
        );
        assert_eq!(out, 2);
        let (k, out) = only_errors_in(o, &["web/src/zz.ts".into()]);
        assert!(k.ok());
        assert_eq!(out, 3);
    }

    /// 브라우저 e2e: chromium이 없으면 실패로 보고, 있으면 통과(옛 node 줄과 같은 판정).
    #[test]
    fn browser_ready_reads_playwright_layout() {
        let w = std::env::temp_dir().join(format!("pi-browsers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&w);
        let pw = w.join("node_modules/playwright-core");
        std::fs::create_dir_all(&pw).unwrap();
        std::fs::write(
            pw.join("browsers.json"),
            r#"{"browsers":[{"name":"chromium","revision":"1"},{"name":"chromium-headless-shell","revision":"77"}]}"#,
        )
        .unwrap();
        let store = w.join("store");
        let at = |v: &str| {
            let v = v.to_string();
            move |k: &str| (k == "PLAYWRIGHT_BROWSERS_PATH").then(|| v.clone())
        };
        let s = store.to_string_lossy().to_string();
        let e = browser_check(&w, at(&s)).unwrap_err();
        assert!(e.contains("Playwright chromium(headless shell 77)이 없다"), "{e}");
        let done = store.join("chromium_headless_shell-77");
        std::fs::create_dir_all(&done).unwrap();
        std::fs::write(done.join("INSTALLATION_COMPLETE"), "").unwrap();
        assert_eq!(browser_check(&w, at(&s)), Ok(()));
        // `0`이면 node_modules 안의 자리를 본다.
        assert!(browser_check(&w, at("0")).unwrap_err().contains(".local-browsers"));
        // 빈 값은 없는 것과 같다(옛 `env && …`).
        let home = |k: &str| match k {
            "PLAYWRIGHT_BROWSERS_PATH" => Some(String::new()),
            _ => Some(s.clone()),
        };
        assert!(browser_check(&w, home).unwrap_err().contains("ms-playwright"));
        std::fs::remove_dir_all(&w).unwrap();
    }
}
