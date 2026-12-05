//! 릴리스 한 번에 (옛 `scripts/release-all.sh`, 2026-11-28 사용자 "릴리즈도 cli로 자동화해"). 이 맥에서 돈다(결정 10 · 27).
//! 하는 일(차례대로, 하나라도 실패하면 멈춘다 — 태그 · 올리기 전에 멈추면 바깥에 남는 것이 없다):
//!   1. 확인 2. 판 올리기 3. 릴리스 앞 검사 한 번 4. 다섯 대상 빌드 5. 태그 · 올리기 6. 공개 주소로 받아 확인.

use super::tools::{
    Runner, TempDir, has_cmd, is_version, out_of, sha256_check_dir, status_in, version_key,
    version_of,
};
use crate::common::{say, say_err};
use std::path::Path;

const HELP: &str = "릴리스 한 번에(2026-11-28 사용자 \"릴리즈도 cli로 자동화해\"). GitHub CI 는 쓰지 않는다(결정 10 · 27) — 이 맥에서 돈다.
  cargo xtask release-all <판>            예: cargo xtask release-all 0.1.2
  cargo xtask release-all <판> --dry-run  무엇을 할지만 보인다(쓰기 · 빌드 · push · 올리기 없음)
하는 일(차례대로, 하나라도 실패하면 멈춘다 — 태그 · 올리기 전에 멈추면 바깥에 남는 것이 없다):
  1. 확인: main · 작업 폴더 깨끗 · origin/main 과 같음 · 새 판 > 직전 정식 태그 · 그 태그가 아직 없음 · 도구(gh 로그인 ·
     rustup 대상 다섯 · mingw-w64 · zig · zip)
  2. 판 올리기: 루트 Cargo.toml [workspace.package] version · Cargo.lock → 커밋 → push(push 전 검사)
  3. 릴리스 앞 검사 한 번: 직전 정식 태그 뒤 영향 범위, 캐시 없이(release 와 같은 규칙)
  4. 다섯 대상 빌드(cargo xtask release --verified): macOS arm64 · x86_64, 윈도 x86_64(mingw-w64), Linux x86_64 · arm64
     (zig — glibc 2.17). 맥 두 대상은 실행해 판을 확인(x86_64 는 Rosetta), 묶음마다 SHA-256 확인
  5. 태그 v<판> → push → gh release create(묶음 · .sha256 · LATEST · install.sh · install.ps1, 설명은 직전 태그 뒤 커밋 제목)
  6. 공개 주소(releases/latest/download)로 LATEST 와 묶음을 받아 SHA-256 확인 → dist/ · 임시 폴더 지우기";

const REPO: &str = "YeongWon2/price-inha";
const TARGETS: [&str; 4] = [
    "x86_64-apple-darwin",
    "x86_64-pc-windows-gnu",
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
];
const RUSTUP_BIN: &str = "/opt/homebrew/opt/rustup/bin";

fn die(msg: &str) -> i32 {
    say_err(&format!("release-all: {msg}"));
    1
}

fn step(t: &str) {
    say(&format!("\n── {t}"));
}

/// 명령 입구(release-all).
pub fn main_all(args: &[String]) -> i32 {
    let mut ver = String::new();
    let mut dry = false;
    for a in args {
        match a.as_str() {
            "--dry-run" => dry = true,
            "-h" | "--help" => {
                say(HELP);
                return 0;
            }
            x if x.starts_with('-') => {
                say_err(&format!("모르는 선택: {x} (--dry-run · --help)"));
                return 2;
            }
            x => ver = x.to_string(),
        }
    }
    match run_all(&ver, dry) {
        Ok(()) => 0,
        Err(c) => c,
    }
}

/// 1. 확인. 직전 정식 태그와 툴체인 판을 돌려준다.
fn check(r: &Runner, tag: &str) -> Result<(String, String), i32> {
    step("1. 확인");
    let branch = out_of(&["git", "rev-parse", "--abbrev-ref", "HEAD"])
        .1
        .trim()
        .to_string();
    let dirty = !out_of(&["git", "status", "--porcelain"])
        .1
        .trim()
        .is_empty();
    if r.dry {
        if branch != "main" {
            say("- 참고: main 이 아니다(실제로는 멈춘다)");
        }
        if dirty {
            say("- 참고: 커밋하지 않은 변경이 있다(실제로는 멈춘다)");
        }
    } else if branch != "main" {
        return Err(die("main 에서 돌린다"));
    } else if dirty {
        return Err(die("작업 폴더가 깨끗해야 한다(커밋하지 않은 변경이 있다)"));
    }
    r.check(r.run(&["git", "fetch", "-q", "origin", "main"], &[]))?;
    if !r.dry
        && out_of(&["git", "rev-parse", "HEAD"]).1 != out_of(&["git", "rev-parse", "origin/main"]).1
    {
        return Err(die("origin/main 과 같아야 한다(먼저 push · pull)"));
    }
    let prev = super::prev_tag(false, "");
    if !prev.is_empty() && (version_key(tag) <= version_key(&prev)) {
        return Err(die(&format!(
            "새 판 {tag} 이 직전 정식 태그 {prev} 보다 커야 한다"
        )));
    }
    if out_of(&[
        "git",
        "rev-parse",
        "-q",
        "--verify",
        &format!("refs/tags/{tag}"),
    ])
    .0 == 0
    {
        return Err(die(&format!("태그 {tag} 가 이미 있다")));
    }
    let toolchain = out_of(&["rustc", "--version"])
        .1
        .split_whitespace()
        .nth(1)
        .unwrap_or("")
        .to_string();
    let need = missing(&toolchain);
    if !need.is_empty() {
        say("없는 것:");
        for n in &need {
            say(&format!("  - {n}"));
        }
        if !r.dry {
            return Err(die("위의 것을 깐 뒤 다시 돌린다"));
        }
    }
    if !r.dry && out_of(&["gh", "auth", "status"]).0 != 0 {
        return Err(die("gh 로그인이 필요하다(gh auth login)"));
    }
    let shown = if prev.is_empty() {
        "없음"
    } else {
        prev.as_str()
    };
    say(&format!(
        "판: {tag} · 직전: {shown} · 대상: macos-arm64 {}",
        TARGETS.join(" ")
    ));
    Ok((prev, toolchain))
}

/// 없는 도구.
fn missing(toolchain: &str) -> Vec<String> {
    let mut need = Vec::new();
    for (tool, how) in [
        ("gh", "gh — brew install gh"),
        ("zip", "zip"),
        (
            "x86_64-w64-mingw32-gcc",
            "mingw-w64 — brew install mingw-w64",
        ),
        ("zig", "zig — brew install zig"),
    ] {
        if !has_cmd(tool) {
            need.push(how.to_string());
        }
    }
    let rustup = Path::new(RUSTUP_BIN).join("rustup");
    if !rustup.is_file() {
        need.push("rustup — brew install rustup".to_string());
    } else {
        let r = rustup.to_string_lossy().into_owned();
        let have = out_of(&[
            &r,
            "target",
            "list",
            "--installed",
            "--toolchain",
            toolchain,
        ])
        .1;
        for t in TARGETS {
            if !have.lines().any(|l| l.trim() == t) {
                need.push(format!(
                    "Rust 대상 {t} — rustup target add --toolchain {toolchain} {t}"
                ));
            }
        }
    }
    need
}

/// 2. 판 올리기.
fn bump(r: &Runner, ver: &str, tag: &str) -> Result<(), i32> {
    step(&format!("2. 판 올리기 ({tag})"));
    let cur = version_of(&r.root).unwrap_or_default();
    if cur == ver {
        say(&format!("이미 {ver}"));
        return Ok(());
    }
    if r.dry {
        say(&format!(
            "[dry-run] Cargo.toml version {cur} → {ver} · Cargo.lock · 커밋 · push"
        ));
        return Ok(());
    }
    let path = r.root.join("Cargo.toml");
    let text = std::fs::read_to_string(&path).map_err(|_| die("Cargo.toml 을 읽지 못했다"))?;
    let (mut on, mut done) = (false, false);
    let mut lines = Vec::new();
    for line in text.lines() {
        if line.starts_with("[workspace.package]") {
            on = true;
        } else if line.starts_with('[') {
            on = false;
        }
        let is_version = line
            .strip_prefix("version")
            .is_some_and(|x| x.trim_start().starts_with('='));
        if on && is_version && !done {
            lines.push(format!("version = \"{ver}\""));
            done = true;
        } else {
            lines.push(line.to_string());
        }
    }
    std::fs::write(&path, lines.join("\n") + "\n").map_err(|_| die("Cargo.toml 을 쓰지 못했다"))?;
    r.check(r.run(&["cargo", "update", "-w", "-q"], &[]))?;
    r.check(r.run(&["git", "add", "Cargo.toml", "Cargo.lock"], &[]))?;
    r.check(r.run(
        &["git", "commit", "-q", "-m", &format!("chore: 판 {ver}")],
        &[],
    ))?;
    // 루트 Cargo.toml 이 바뀌면 검사 규칙 지문이 바뀐다 — 자체 시험을 다시 돌려 .pipeline/selftest.ok 를 새로 적는다(pipeline.md 9장).
    let selftest: Vec<&str> = if has_cmd("nice") {
        vec!["nice", "-n", "10", "cargo", "test", "-q", "-p", "xtask"]
    } else {
        vec!["cargo", "test", "-q", "-p", "xtask"]
    };
    if out_of(&selftest).0 != 0 {
        return Err(die("검사기 자체 시험이 통과하지 않는다"));
    }
    crate::verify::selfcheck::record_pass(&r.root);
    r.check(r.run(&["git", "push", "-q", "origin", "main"], &[]))
}

/// zig cc 감싸개: rustc 의 --target 인자와 zig 가 모르는 aarch64 링커 인자를 거른다(glibc 2.17).
fn zig_wrappers(dir: &Path) {
    for arch in ["x86_64", "aarch64"] {
        let body = format!(
            "#!/bin/sh\nargs=\"\"\nfor a in \"$@\"; do case \"$a\" in --target=*|-target|-Wl,--fix-cortex-a53-843419|--fix-cortex-a53-843419) ;; *) args=\"$args \\\"$a\\\"\";; esac; done\neval exec zig cc -target {arch}-linux-gnu.2.17 $args\n"
        );
        let p = dir.join(format!("{arch}-cc"));
        let _ = std::fs::write(&p, body);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
        }
    }
}

/// 4. 다섯 대상 빌드.
fn build_all(r: &Runner, ver: &str, tag: &str, toolchain: &str) -> Result<(), i32> {
    step("4. 다섯 대상 빌드");
    let zig = TempDir::new("price-inha-zigcc");
    zig_wrappers(&zig.path);
    let zd = zig.path.to_string_lossy().replace('\\', "/");
    if !r.dry {
        let _ = std::fs::remove_dir_all(r.root.join("dist"));
    } else {
        say("[dry-run] find dist -delete");
    }
    r.check(r.sub("release", &["--verified"], &[]))?;
    let old_path = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![std::path::PathBuf::from(RUSTUP_BIN)];
    paths.extend(std::env::split_paths(&old_path));
    let path = std::env::join_paths(paths)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    for t in TARGETS {
        let (cx, ax) = (format!("{zd}/x86_64-cc"), format!("{zd}/aarch64-cc"));
        let mut env: Vec<(&str, &str)> = vec![("PATH", &path), ("RUSTUP_TOOLCHAIN", toolchain)];
        match t {
            "x86_64-pc-windows-gnu" => env.push((
                "CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER",
                "x86_64-w64-mingw32-gcc",
            )),
            "x86_64-unknown-linux-gnu" => env.extend([
                ("CC_x86_64_unknown_linux_gnu", cx.as_str()),
                ("AR_x86_64_unknown_linux_gnu", "zig ar"),
                ("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER", cx.as_str()),
            ]),
            "aarch64-unknown-linux-gnu" => env.extend([
                ("CC_aarch64_unknown_linux_gnu", ax.as_str()),
                ("AR_aarch64_unknown_linux_gnu", "zig ar"),
                ("CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER", ax.as_str()),
            ]),
            _ => {}
        }
        r.check(r.sub("release", &["--verified", "--target", t], &env))?;
    }
    if !r.dry {
        check_builds(r, ver, tag)?;
    }
    Ok(())
}

/// 맥 두 대상을 실행해 판을 보고, 묶음 SHA-256 과 개수를 확인한다.
fn check_builds(r: &Runner, ver: &str, tag: &str) -> Result<(), i32> {
    let tdir = std::env::var("CARGO_TARGET_DIR")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "target".to_string());
    let want = format!("price-inha {ver}");
    let arm = r
        .root
        .join(&tdir)
        .join("release/price-inha")
        .to_string_lossy()
        .into_owned();
    let got = out_of(&[&arm, "--version"]).1.trim().to_string();
    if got != want {
        return Err(die(&format!("macOS arm64 판이 다르다: {got}")));
    }
    if out_of(&["arch", "-x86_64", "/usr/bin/true"]).0 == 0 {
        let x86 = r
            .root
            .join(&tdir)
            .join("x86_64-apple-darwin/release/price-inha")
            .to_string_lossy()
            .into_owned();
        let got = out_of(&["arch", "-x86_64", &x86, "--version"])
            .1
            .trim()
            .to_string();
        if got != want {
            return Err(die(&format!("macOS x86_64 판이 다르다: {got}")));
        }
    } else {
        say("- 참고: Rosetta 가 없어 macOS x86_64 실행 확인은 건너뛴다");
    }
    if !sha256_check_dir(&r.root.join("dist")) {
        return Err(die("묶음 SHA-256 이 맞지 않다"));
    }
    let n = archives(r, tag).len();
    if n != 5 {
        return Err(die(&format!("묶음이 다섯 개가 아니다({n})")));
    }
    Ok(())
}

/// dist/ 의 이 판 묶음들(.sha256 빼고, 이름순).
fn archives(r: &Runner, tag: &str) -> Vec<String> {
    let prefix = format!("price-inha-{tag}-");
    let mut v: Vec<String> = std::fs::read_dir(r.root.join("dist"))
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with(&prefix) && !n.ends_with(".sha256"))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// 릴리스 설명 글.
fn notes(prev: &str) -> String {
    let range = if prev.is_empty() {
        "HEAD".to_string()
    } else {
        format!("{prev}..HEAD")
    };
    let log = out_of(&["git", "log", "--no-merges", "--format=- %s", &range]).1;
    let skip = ["docs", "test", "style", "chore"];
    let picked: Vec<&str> = log
        .lines()
        .filter(|l| {
            let body = l.strip_prefix("- ").unwrap_or("");
            !skip.iter().any(|k| {
                body.strip_prefix(k)
                    .is_some_and(|x| x.starts_with('(') || x.starts_with(':'))
            })
        })
        .take(40)
        .collect();
    let since = if prev.is_empty() { "처음" } else { prev };
    let mut s = format!(
        "## 설치\n\n- macOS · Linux: `curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/{REPO}/main/install.sh | sh`\n\
         - 윈도(PowerShell): `irm https://raw.githubusercontent.com/{REPO}/main/install.ps1 | iex` (SmartScreen 창이 뜨면 \"추가 정보 → 실행\")\n\
         - 키 없이 30초 체험: `price-inha demo`\n\n## {since} 뒤로 바뀐 것\n\n"
    );
    for l in picked {
        s.push_str(l);
        s.push('\n');
    }
    s.push_str("\n묶음: macOS arm64 · x86_64, 윈도 x86_64, Linux x86_64 · arm64(glibc 2.17 이상). 묶음마다 `.sha256`이 있고 설치 스크립트가 확인한 뒤에만 깝니다. 모의계좌(`pi-paper`) 전용 — 실제 증권사로 주문을 보내지 않습니다.\n");
    s
}

/// 5. 태그 · 올리기.
fn publish(r: &Runner, tag: &str, prev: &str) -> Result<(), i32> {
    step("5. 태그 · 올리기");
    let nt = TempDir::new("price-inha-notes");
    let notes_path = nt.path.join("notes.md");
    let body = notes(prev);
    let _ = std::fs::write(&notes_path, &body);
    if r.dry {
        say("[dry-run] 릴리스 설명:");
        for l in body.lines() {
            say(&format!("    {l}"));
        }
    }
    r.check(r.run(&["git", "tag", tag], &[]))?;
    r.check(r.run(&["git", "push", "-q", "origin", tag], &[]))?;
    let mut files: Vec<String> = archives(r, tag)
        .into_iter()
        .map(|n| format!("dist/{n}"))
        .collect();
    let mut shas: Vec<String> = std::fs::read_dir(r.root.join("dist"))
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with(&format!("price-inha-{tag}-")) && n.ends_with(".sha256"))
                .map(|n| format!("dist/{n}"))
                .collect()
        })
        .unwrap_or_default();
    files.append(&mut shas);
    files.sort();
    if files.is_empty() {
        files.push(format!("dist/price-inha-{tag}-*"));
    }
    let np = notes_path.to_string_lossy().replace('\\', "/");
    let mut c: Vec<&str> = vec!["gh", "release", "create", tag, "-R", REPO];
    c.extend(files.iter().map(String::as_str));
    c.extend([
        "dist/LATEST",
        "install.sh",
        "install.ps1",
        "--title",
        tag,
        "--notes-file",
        &np,
    ]);
    r.check(r.run(&c, &[]))
}

/// 6. 공개 주소로 받아 확인 · 정리.
fn verify_public(r: &Runner, tag: &str) -> Result<(), i32> {
    step("6. 공개 주소로 받아 확인");
    if r.dry {
        say("[dry-run] LATEST 와 묶음 다섯을 받아 SHA-256 확인 → dist/ 지우기");
        return Ok(());
    }
    let dl = TempDir::new("price-inha-dl");
    let base = format!("https://github.com/{REPO}/releases/latest/download");
    let latest = out_of(&["curl", "-fsSL", &format!("{base}/LATEST")])
        .1
        .trim()
        .to_string();
    if latest != tag {
        return Err(die(&format!(
            "공개 LATEST 가 {latest} 다({tag} 이어야 한다)"
        )));
    }
    for name in archives(r, tag) {
        for f in [name.clone(), format!("{name}.sha256")] {
            let dest = dl.path.join(&f).to_string_lossy().into_owned();
            r.check(status_in(
                &r.root,
                &["curl", "-fsSL", "-o", &dest, &format!("{base}/{f}")],
                &[],
            ))?;
        }
    }
    if !sha256_check_dir(&dl.path) {
        return Err(die("받은 묶음의 SHA-256 이 맞지 않다"));
    }
    let _ = std::fs::remove_dir_all(r.root.join("dist"));
    say(&format!("끝: https://github.com/{REPO}/releases/tag/{tag}"));
    Ok(())
}

fn run_all(ver: &str, dry: bool) -> Result<(), i32> {
    if !is_version(ver) {
        return Err(die("판은 숫자.숫자.숫자 (예: 0.1.2)"));
    }
    let tag = format!("v{ver}");
    let r = Runner::new(dry);
    let (prev, toolchain) = check(&r, &tag)?;
    bump(&r, ver, &tag)?;
    step("3. 릴리스 앞 검사");
    if prev.is_empty() {
        r.check(r.sub("verify", &["--full", "--no-cache"], &[]))?;
    } else {
        r.check(r.sub(
            "verify",
            &["--affected", "--base", &prev, "--no-cache"],
            &[],
        ))?;
    }
    build_all(&r, ver, &tag, &toolchain)?;
    publish(&r, &tag, &prev)?;
    verify_public(&r, &tag)
}
