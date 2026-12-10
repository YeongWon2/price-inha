//! 3w 화면(Vite): 의존성 · 형 검사 · vitest · 빌드한 dist가 커밋된 것과 같은가 · 3l 린트 · 3e e2e(결정 23).

use std::path::Path;

use super::Run;
use crate::core::proc::{Cmd, Output, have};
use crate::core::util;
use crate::flow::affected::Plan;

/// Playwright chromium(headless shell)이 받아져 있는가. 받지 않는다(용량 · 네트워크) — 없으면 실패.
pub(crate) const BROWSER_JS: &str = r#"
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

/// `ESLint` · tsc가 볼 파일, 전체인가("*" — 사람이 `--full`로 부름), 알림 글.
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
    vitest(r, m, &vit, &get("VFILES"), &fpw, (&npm(), &Cmd::new("npm").cwd(&w)));
    match bld.as_str() {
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
            let fix = "아래 [규칙]이 가리킨 코드를 고친다(eslint-disable 같은 주석으로 끄지 않는다). 잠긴 시험이 걸리거나 규칙이 틀렸으면 멈추고 알린다";
            // 바뀐 파일과 그것을 import하는 파일만(package.json 의 lint 스크립트와 같은 설정 · 경고 0).
            let crate_dir = r.repo.path(&r.repo.module_dir(m));
            let c = if whole {
                npm().args(["run", "--silent", "lint"])
            } else {
                Cmd::new("node")
                    .cwd(&crate_dir)
                    .args([
                        "web/node_modules/eslint/bin/eslint.js",
                        "-c",
                        "web/eslint.config.js",
                        "--max-warnings",
                        "0",
                    ])
                    .args(lintf.clone())
            };
            let label = format!("3l 화면 린트 (eslint — {scope}): {m}");
            if r.run_fix(&label, Some(fix), &c) {
                r.rec(&format!("lint:{m}"), &fpw, &lintf);
            }
        }
        "done" => r.ok(&format!("3l 화면 린트 (eslint): {m} — 캐시")),
        _ => {}
    }
    e2e_step(r, m, &e2e, &get("SPECS"), &fpe, (&w, &wrel));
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
            let b = Cmd::new("node").cwd(w).args(["-e", BROWSER_JS]).run_merged();
            if !b.ok() {
                r.bad(&format!(
                    "{label} — 브라우저 없음. {} — 고치기: (cd {wrel} && npx playwright install chromium)",
                    b.stdout.trim_end()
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
    use super::{BROWSER_JS, only_errors_in, web_deps};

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
    use crate::core::proc::Cmd;

    /// 브라우저 e2e: chromium이 없으면 실패로 본다(옛 selftest). 화면 의존이 필요해 `PI_SELFTEST=1`일 때만.
    #[test]
    fn missing_chromium_fails() {
        if std::env::var("PI_SELFTEST").as_deref() != Ok("1") {
            return;
        }
        // 실행기를 품은 저장소에서 감지한 첫 화면 프로젝트(저장소 쪽 이름을 박지 않는다, 결정 40).
        let me = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = me.ancestors().find(|d| d.join(".git").exists()).expect("git 저장소 안");
        let p = crate::core::project::of(root);
        let Some(w) = p.modules.keys().find_map(|m| p.web_dir(root, m)) else { return };
        let w = root.join(w);
        assert!(web_deps(&w).ok(), "화면 의존을 깔지 못함");
        let empty = std::env::temp_dir().join(format!("pi-no-browsers-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&empty);
        let o = Cmd::new("node")
            .cwd(&w)
            .args(["-e", BROWSER_JS])
            .env("PLAYWRIGHT_BROWSERS_PATH", &empty.to_string_lossy())
            .run_merged();
        let _ = std::fs::remove_dir_all(&empty);
        assert!(!o.ok() && o.stdout.contains("Playwright chromium"), "{}", o.stdout);
    }
}
