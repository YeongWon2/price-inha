//! 화면 린트 규칙(결정 23 · 41): 진짜 린트(`npm run lint` — 도구 · 설정은 저장소가 정한다)를 지금 화면 소스 복사본에
//! 돌린다(`node_modules`는 빌려 쓴다). 인라인 끄기 주석은 린트가 아니라 검사 9번(verify.rs)이 잡는다.

use std::path::Path;

use crate::{Fx, copy_dir, root, sh};

fn npm() -> &'static str {
    if cfg!(windows) { "npm.cmd" } else { "npm" }
}

/// 폴더 링크. 윈도는 개발자 모드 없이 symlink를 만들 수 없어 디렉터리 정션으로 대신한다.
fn link_dir(link: &Path, target: &Path) -> bool {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
    #[cfg(not(unix))]
    {
        // mklink는 `/`가 섞인 경로(`…\crates/server/web`)의 `/server`를 스위치로 읽는다.
        let win = |p: &Path| p.to_string_lossy().replace('/', "\\");
        let (l, t) = (win(link), win(target));
        sh(Path::new("."), "cmd", &["/C", "mklink", "/J", &l, &t], &[]).0 == 0
    }
}

pub fn cases(fx: &Fx) {
    let web = root().join("crates/server/web");
    if !web.join("node_modules/.package-lock.json").exists() {
        let (code, out) = sh(&web, npm(), &["ci", "--no-audit", "--no-fund"], &[]);
        if code != 0 {
            fx.record(false, &format!("화면 린트: 의존을 깔지 못함 — {}", out.lines().last().unwrap_or_default()));
            return;
        }
    }
    let base = fx.tmp.join("lintfx");
    let w = base.join("web");
    let _ = std::fs::create_dir_all(&w);
    // 화면 폴더 바로 아래 파일(package.json · tsconfig · 린트 설정 · 실행 스크립트)을 모두 옮긴다.
    for e in std::fs::read_dir(&web).into_iter().flatten().flatten() {
        if e.path().is_file() {
            let _ = std::fs::copy(e.path(), w.join(e.file_name()));
        }
    }
    copy_dir(&web.join("src"), &w.join("src"));
    if !link_dir(&w.join("node_modules"), &web.join("node_modules")) {
        fx.record(false, "화면 린트: node_modules 링크를 만들지 못함");
        return;
    }
    for (d, f) in [("tests/web", "ok.test.ts"), ("tests/e2e", "ok.spec.ts")] {
        let _ = std::fs::create_dir_all(base.join(d));
        let _ = std::fs::write(base.join(d).join(f), "export {};\n");
    }
    let lcase = |name: &str, files: &[(&str, &str)], expect: &str, should_fail: bool| {
        for (rel, text) in files {
            let _ = std::fs::write(base.join(rel), text);
        }
        let (code, out) = sh(&w, npm(), &["run", "--silent", "lint"], &[]);
        for (rel, _) in files {
            let _ = std::fs::remove_file(base.join(rel));
        }
        let good = (code != 0) == should_fail && out.contains(expect);
        fx.record(good, name);
        if !good {
            println!(
                "    기대: {} + {expect:?} / 실제 종료 코드 {code}\n    {}",
                if should_fail { "실패" } else { "통과" },
                out.trim()
            );
        }
    };
    let src = "web/src/zz-probe.ts";
    lcase("화면 린트: 지금 소스는 통과", &[], "", false);
    lcase(
        "화면 린트: innerHTML 을 잡는다",
        &[(src, "export function f(e: HTMLElement): void {\n  e.innerHTML = \"x\";\n}\n")],
        "no-restricted-properties",
        true,
    );
    lcase(
        "화면 린트: localStorage 를 잡는다",
        &[(src, "export function f(): void {\n  localStorage.clear();\n}\n")],
        "no-restricted-globals",
        true,
    );
    lcase(
        "화면 린트: 기다리지 않은 Promise 를 잡는다",
        &[(src, "export function f(): void {\n  fetch(\"/x\");\n}\n")],
        "no-floating-promises",
        true,
    );
    lcase("화면 린트: any 를 잡는다", &[(src, "export const v: any = 1;\n")], "no-explicit-any", true);
    lcase(
        "화면 린트: == 를 잡는다",
        &[(src, "export function f(a: unknown): boolean {\n  return a == 1;\n}\n")],
        "eqeqeq",
        true,
    );
    lcase(
        "화면 린트: e2e 시험의 기다리지 않은 Promise 를 잡는다",
        &[("tests/e2e/bad.spec.ts", "export function f(p: Promise<number>): void {\n  p.then(() => 1);\n}\n")],
        "no-floating-promises",
        true,
    );
}
