//! 릴리스 한 번에(옛 `scripts/release-all.sh`, 2026-11-28 사용자 "릴리즈도 cli로 자동화해"). 이 맥에서 돈다(PD14).
//!
//!   cargo pi release-all <판>            예: cargo pi release-all 0.1.2
//!   cargo pi release-all <판> --dry-run  무엇을 할지만 보인다(쓰기 · 빌드 · push · 올리기 없음)
//!
//! 차례대로, 하나라도 실패하면 멈춘다(태그 · 올리기 전에 멈추면 바깥에 남는 것이 없다):
//!   1. 확인  2. 판 올리기  3. 릴리스 앞 검사 한 번  4. 다섯 대상 빌드  5. 태그 · 올리기  6. 공개 주소로 받아 확인

use std::fmt::Write as _;
use std::path::Path;

use super::{One, one, pre_check, prev_tag, sha256_line, workspace_version};
use crate::core::args::Args;
use crate::core::proc::{Cmd, have, self_exe};
use crate::core::{Repo, git, util};

const HELP: &str = "cargo pi release-all <판>            예: cargo pi release-all 0.1.2
cargo pi release-all <판> --dry-run  무엇을 할지만 보인다(쓰기 · 빌드 · push · 올리기 없음)
하는 일(차례대로, 하나라도 실패하면 멈춘다): 1. 확인 2. 판 올리기 3. 릴리스 앞 검사 4. 다섯 대상 빌드 5. 태그 · 올리기 6. 공개 주소로 받아 확인";
const GH_REPO: &str = "YeongWon2/price-inha";
const TARGETS: [&str; 4] =
    ["x86_64-apple-darwin", "x86_64-pc-windows-gnu", "x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"];
const RUSTUP_BIN: &str = "/opt/homebrew/opt/rustup/bin";

struct Ctx<'a> {
    repo: &'a Repo,
    dry: bool,
    ver: String,
    tag: String,
    prev: Option<String>,
    toolchain: String,
}

type Step = Result<(), (i32, String)>;

fn die(e: impl Into<String>) -> (i32, String) {
    (1, e.into())
}

/// `cargo pi release-all …`.
pub fn run(repo: &Repo, a: Args) -> i32 {
    let (mut ver, mut dry) = (String::new(), false);
    for x in a.raw() {
        match x.as_str() {
            "--dry-run" => dry = true,
            "-h" | "--help" => {
                println!("{HELP}");
                return 0;
            }
            s if s.starts_with('-') => {
                eprintln!("모르는 선택: {s} (--dry-run · --help)");
                return 2;
            }
            _ => ver = x,
        }
    }
    match go(repo, ver, dry) {
        Ok(()) => 0,
        Err((code, e)) => {
            if !e.is_empty() {
                eprintln!("release-all: {e}");
            }
            code
        }
    }
}

fn is_ver(v: &str) -> bool {
    let p: Vec<&str> = v.split('.').collect();
    p.len() == 3 && p.iter().all(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit()))
}

fn ver_key(tag: &str) -> Vec<u64> {
    tag.trim_start_matches('v').split('.').map(|x| x.parse().unwrap_or(0)).collect()
}

/// 보이는 줄이 옛 명령과 같게 `-c` 없이 부르는 git(바깥으로 나가는 명령 · 커밋 · 태그).
fn gitc(root: &Path) -> Cmd {
    Cmd::new("git").cwd(root)
}

fn say(s: &str) {
    println!("\n── {s}");
}

/// 바깥 명령: dry-run이면 줄만 찍고, 아니면 돌려 실패하면 멈춘다.
fn sh(c: &Ctx<'_>, cmd: &Cmd) -> Step {
    if c.dry {
        println!("[dry-run] {}", cmd.display());
        return Ok(());
    }
    match cmd.status() {
        0 => Ok(()),
        code => Err((code, String::new())),
    }
}

fn go(repo: &Repo, ver: String, dry: bool) -> Step {
    if !is_ver(&ver) {
        return Err(die("판은 숫자.숫자.숫자 (예: 0.1.2)"));
    }
    let tag = format!("v{ver}");
    let mut c = Ctx { repo, dry, ver, tag, prev: None, toolchain: String::new() };
    check(&mut c)?;
    bump(&c)?;
    say("3. 릴리스 앞 검사");
    pre_check(repo, dry, c.prev.as_deref()).map_err(|code| (code, String::new()))?;
    build_all(&c)?;
    publish(&c)?;
    fetch_back(&c)
}

/// 1. 확인: main · 깨끗 · origin/main과 같음 · 새 판 > 직전 태그 · 태그 없음 · 도구.
fn check(c: &mut Ctx<'_>) -> Step {
    say("1. 확인");
    let root = &c.repo.root;
    let on_main = git::out(root, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default() == "main";
    let clean = git::out(root, &["status", "--porcelain"]).unwrap_or_default().is_empty();
    if c.dry {
        if !on_main {
            println!("- 참고: main 이 아니다(실제로는 멈춘다)");
        }
        if !clean {
            println!("- 참고: 커밋하지 않은 변경이 있다(실제로는 멈춘다)");
        }
    } else if !on_main {
        return Err(die("main 에서 돌린다"));
    } else if !clean {
        return Err(die("작업 폴더가 깨끗해야 한다(커밋하지 않은 변경이 있다)"));
    }
    sh(c, &gitc(root).args(["fetch", "-q", "origin", "main"]))?;
    if !c.dry && git::rev(root, "HEAD") != git::rev(root, "origin/main") {
        return Err(die("origin/main 과 같아야 한다(먼저 push · pull)"));
    }
    c.prev = prev_tag(c.repo, "", false);
    if let Some(p) = &c.prev
        && (ver_key(p) >= ver_key(&c.tag))
    {
        return Err(die(format!("새 판 {} 이 직전 정식 태그 {p} 보다 커야 한다", c.tag)));
    }
    if git::tag_exists(root, &c.tag) {
        return Err(die(format!("태그 {} 가 이미 있다", c.tag)));
    }
    let rv = Cmd::new("rustc").arg("--version").run().stdout;
    c.toolchain = rv.split_whitespace().nth(1).unwrap_or_default().to_string();
    tools(c)?;
    let prev = c.prev.clone().unwrap_or_else(|| "없음".into());
    println!("판: {} · 직전: {prev} · 대상: macos-arm64 {}", c.tag, TARGETS.join(" "));
    Ok(())
}

fn tools(c: &Ctx<'_>) -> Step {
    let mut need: Vec<String> = Vec::new();
    for (p, why) in [
        ("gh", "gh — brew install gh"),
        ("zip", "zip"),
        ("x86_64-w64-mingw32-gcc", "mingw-w64 — brew install mingw-w64"),
        ("zig", "zig — brew install zig"),
    ] {
        if !have(p) {
            need.push(why.into());
        }
    }
    let rustup = format!("{RUSTUP_BIN}/rustup");
    if Path::new(&rustup).is_file() {
        let o = Cmd::new(&rustup).args(["target", "list", "--installed", "--toolchain", &c.toolchain]).run();
        for t in TARGETS {
            if !o.stdout.lines().any(|l| l == t) {
                need.push(format!("Rust 대상 {t} — rustup target add --toolchain {} {t}", c.toolchain));
            }
        }
    } else {
        need.push("rustup — brew install rustup".into());
    }
    if !need.is_empty() {
        println!("없는 것:");
        for n in &need {
            println!("  - {n}");
        }
        if !c.dry {
            return Err(die("위의 것을 깐 뒤 다시 돌린다"));
        }
    }
    if !c.dry && !Cmd::new("gh").args(["auth", "status"]).run().ok() {
        return Err(die("gh 로그인이 필요하다(gh auth login)"));
    }
    Ok(())
}

/// `[workspace.package]`의 `version = …` 줄만 바꾼다(나머지는 글자 그대로).
fn set_version(text: &str, ver: &str) -> String {
    let (mut p, mut done) = (false, false);
    let mut out = String::new();
    for l in text.lines() {
        if l.starts_with('[') {
            p = l.starts_with("[workspace.package]");
        }
        if p && !done && l.starts_with("version") && l["version".len()..].trim_start().starts_with('=') {
            let _ = writeln!(out, "version = \"{ver}\"");
            done = true;
            continue;
        }
        out.push_str(l);
        out.push('\n');
    }
    out
}

/// 2. 판 올리기: Cargo.toml · Cargo.lock → 커밋 → 자체 시험 → push(push 전 관문).
fn bump(c: &Ctx<'_>) -> Step {
    say(&format!("2. 판 올리기 ({})", c.tag));
    let cur = workspace_version(c.repo).unwrap_or_default();
    if cur == c.ver {
        println!("이미 {}", c.ver);
        return Ok(());
    }
    if c.dry {
        println!("[dry-run] Cargo.toml version {cur} → {} · Cargo.lock · 커밋 · push", c.ver);
        return Ok(());
    }
    let p = c.repo.path("Cargo.toml");
    util::write(&p, &set_version(&util::read(&p).map_err(die)?, &c.ver)).map_err(die)?;
    let root = &c.repo.root;
    sh(c, &Cmd::new("cargo").cwd(root).args(["update", "-w", "-q"]))?;
    sh(c, &gitc(root).args(["add", "Cargo.toml", "Cargo.lock"]))?;
    sh(c, &gitc(root).args(["commit", "-q", "-m", &format!("chore: 판 {}", c.ver)]))?;
    // 루트 Cargo.toml이 바뀌면 검사 규칙 지문이 바뀌어 자체 시험을 다시 돌려야 push 전 관문이 통과한다(pipeline.md 9장).
    if !Cmd::new(&self_exe()).cwd(root).arg("selftest").run().ok() {
        return Err(die("검사기 자체 시험이 통과하지 않는다"));
    }
    sh(c, &gitc(root).args(["push", "-q", "origin", "main"]))
}

/// zig cc 감싸개: rustc의 --target 인자와 zig가 모르는 aarch64 링커 인자를 거른다(glibc 2.17).
fn zig_wrapper(arch: &str) -> String {
    format!(
        "#!/bin/sh\nargs=\"\"\nfor a in \"$@\"; do case \"$a\" in --target=*|-target|-Wl,--fix-cortex-a53-843419|--fix-cortex-a53-843419) ;; *) args=\"$args \\\"$a\\\"\";; esac; done\neval exec zig cc -target {arch}-linux-gnu.2.17 $args\n"
    )
}

fn target_env(t: &str, zig: &Path) -> Vec<(String, String)> {
    let w = |a: &str| zig.join(format!("{a}-cc")).to_string_lossy().into_owned();
    let v: Vec<(&str, String)> = match t {
        "x86_64-pc-windows-gnu" => vec![("CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER", "x86_64-w64-mingw32-gcc".into())],
        "x86_64-unknown-linux-gnu" => vec![
            ("CC_x86_64_unknown_linux_gnu", w("x86_64")),
            ("AR_x86_64_unknown_linux_gnu", "zig ar".into()),
            ("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER", w("x86_64")),
        ],
        "aarch64-unknown-linux-gnu" => vec![
            ("CC_aarch64_unknown_linux_gnu", w("aarch64")),
            ("AR_aarch64_unknown_linux_gnu", "zig ar".into()),
            ("CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER", w("aarch64")),
        ],
        _ => Vec::new(),
    };
    v.into_iter().map(|(k, x)| (k.to_string(), x)).collect()
}

/// 4. 다섯 대상 빌드. 맥 두 대상은 실행해 판을 확인(`x86_64`는 Rosetta), 묶음마다 SHA-256 확인.
fn build_all(c: &Ctx<'_>) -> Step {
    say("4. 다섯 대상 빌드");
    let zig = util::TempDir::new("price-inha-zigcc").map_err(die)?;
    for arch in ["x86_64", "aarch64"] {
        let p = zig.path().join(format!("{arch}-cc"));
        util::write(&p, &zig_wrapper(arch)).map_err(die)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
        }
    }
    if c.dry {
        println!("[dry-run] dist/ 를 비운다");
    } else {
        let _ = std::fs::remove_dir_all(c.repo.path("dist"));
    }
    let release = |o: &One| -> Step {
        if c.dry {
            let env: Vec<String> = o.env.iter().map(|(k, v)| format!("{k}={v}")).collect();
            let t = o.target.as_deref().map(|t| format!(" --target {t}")).unwrap_or_default();
            println!(
                "[dry-run] {}cargo pi release --verified{t}",
                env.iter().fold(String::new(), |mut a, e| {
                    let _ = write!(a, "{e} ");
                    a
                })
            );
            return Ok(());
        }
        one(c.repo, o)
    };
    release(&One { verified: true, ..One::default() })?;
    let path = format!("{RUSTUP_BIN}:{}", std::env::var("PATH").unwrap_or_default());
    for t in TARGETS {
        let mut env = vec![("PATH".to_string(), path.clone()), ("RUSTUP_TOOLCHAIN".to_string(), c.toolchain.clone())];
        env.extend(target_env(t, zig.path()));
        release(&One { verified: true, target: Some(t.into()), env, ..One::default() })?;
    }
    if !c.dry {
        check_built(c)?;
    }
    Ok(())
}

fn check_built(c: &Ctx<'_>) -> Step {
    let tdir = std::env::var("CARGO_TARGET_DIR").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "target".into());
    let want = format!("price-inha {}", c.ver);
    let bin = c.repo.path(&format!("{tdir}/release/price-inha"));
    let got = Cmd::new(&bin.to_string_lossy()).arg("--version").run().stdout.trim().to_string();
    if got != want {
        return Err(die(format!("macOS arm64 판이 다르다: {got}")));
    }
    if Cmd::new("arch").args(["-x86_64", "/usr/bin/true"]).run().ok() {
        let x = c.repo.path(&format!("{tdir}/x86_64-apple-darwin/release/price-inha"));
        let got =
            Cmd::new("arch").arg("-x86_64").arg(x.to_string_lossy()).arg("--version").run().stdout.trim().to_string();
        if got != want {
            return Err(die(format!("macOS x86_64 판이 다르다: {got}")));
        }
    } else {
        println!("- 참고: Rosetta 가 없어 macOS x86_64 실행 확인은 건너뛴다");
    }
    let dist = c.repo.path("dist");
    check_sums(&dist).map_err(|e| die(format!("묶음 SHA-256 이 맞지 않다: {e}")))?;
    let n = archives(&dist, &c.tag).len();
    if n != 5 {
        return Err(die(format!("묶음이 다섯 개가 아니다({n})")));
    }
    Ok(())
}

/// 폴더의 `*.sha256`마다 가리키는 파일의 해시가 맞는가.
fn check_sums(dir: &Path) -> Result<(), String> {
    for e in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "sha256") {
            let want = util::read(&p)?;
            let name = want.split_whitespace().nth(1).unwrap_or_default();
            let got = sha256_line(&dir.join(name))?;
            if got.trim() != want.trim() {
                return Err(name.to_string());
            }
        }
    }
    Ok(())
}

/// dist/의 이 판 묶음(.sha256 뺀 것).
fn archives(dist: &Path, tag: &str) -> Vec<String> {
    let pre = format!("price-inha-{tag}-");
    let mut v: Vec<String> = std::fs::read_dir(dist)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(&pre) && !n.ends_with(".sha256"))
        .collect();
    v.sort();
    v
}

fn notes(c: &Ctx<'_>) -> String {
    let range = c.prev.as_ref().map_or_else(|| "HEAD".to_string(), |p| format!("{p}..HEAD"));
    let log = git::out(&c.repo.root, &["log", "--no-merges", "--format=- %s", &range]).unwrap_or_default();
    let skip = regex::Regex::new(r"^- (docs|test|style|chore)(\(|:)").ok();
    let changes: Vec<&str> = log.lines().filter(|l| !skip.as_ref().is_some_and(|r| r.is_match(l))).take(40).collect();
    format!(
        "## 설치\n\n- macOS · Linux: `curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/{GH_REPO}/main/install.sh | sh`\n- 윈도(PowerShell): `irm https://raw.githubusercontent.com/{GH_REPO}/main/install.ps1 | iex` (SmartScreen 창이 뜨면 \"추가 정보 → 실행\")\n- 키 없이 30초 체험: `price-inha demo`\n\n## {} 뒤로 바뀐 것\n\n{}\n\n묶음: macOS arm64 · x86_64, 윈도 x86_64, Linux x86_64 · arm64(glibc 2.17 이상). 묶음마다 `.sha256`이 있고 설치 스크립트가 확인한 뒤에만 깝니다. 모의계좌(`pi-paper`) 전용 — 실제 증권사로 주문을 보내지 않습니다.\n",
        c.prev.as_deref().unwrap_or("처음"),
        changes.join("\n")
    )
}

/// 5. 태그 v<판> → push → gh release create.
fn publish(c: &Ctx<'_>) -> Step {
    say("5. 태그 · 올리기");
    let text = notes(c);
    let tmp = util::TempDir::new("price-inha-notes").map_err(die)?;
    let nf = tmp.path().join("notes.md");
    util::write(&nf, &text).map_err(die)?;
    if c.dry {
        println!("[dry-run] 릴리스 설명:");
        for l in text.lines() {
            println!("    {l}");
        }
    }
    let root = &c.repo.root;
    sh(c, &gitc(root).args(["tag", &c.tag]))?;
    sh(c, &gitc(root).args(["push", "-q", "origin", &c.tag]))?;
    let mut files: Vec<String> =
        archives(&c.repo.path("dist"), &c.tag).into_iter().map(|n| format!("dist/{n}")).collect();
    files.extend(files.clone().into_iter().map(|f| format!("{f}.sha256")));
    if files.is_empty() {
        files.push(format!("dist/price-inha-{}-*", c.tag));
    }
    let gh = Cmd::new("gh")
        .cwd(root)
        .args(["release", "create", &c.tag, "-R", GH_REPO])
        .args(files)
        .args(["dist/LATEST", "install.sh", "install.ps1", "--title", &c.tag, "--notes-file"])
        .arg(nf.to_string_lossy());
    sh(c, &gh)
}

/// 6. 공개 주소(releases/latest/download)로 LATEST와 묶음을 받아 SHA-256 확인 → dist/ 지우기.
fn fetch_back(c: &Ctx<'_>) -> Step {
    say("6. 공개 주소로 받아 확인");
    if c.dry {
        println!("[dry-run] LATEST 와 묶음 다섯을 받아 SHA-256 확인 → dist/ 지우기");
        return Ok(());
    }
    let dl = util::TempDir::new("price-inha-dl").map_err(die)?;
    let base = format!("https://github.com/{GH_REPO}/releases/latest/download");
    let latest = Cmd::new("curl").args(["-fsSL", &format!("{base}/LATEST")]).run().stdout.trim().to_string();
    if latest != c.tag {
        return Err(die(format!("공개 LATEST 가 {latest} 다({} 이어야 한다)", c.tag)));
    }
    for name in archives(&c.repo.path("dist"), &c.tag) {
        for f in [name.clone(), format!("{name}.sha256")] {
            let out = dl.path().join(&f);
            let o = Cmd::new("curl").args(["-fsSL", "-o"]).arg(out.to_string_lossy()).arg(format!("{base}/{f}")).run();
            if !o.ok() {
                return Err(die(format!("받지 못했다: {f}")));
            }
        }
    }
    check_sums(dl.path()).map_err(|e| die(format!("받은 묶음의 SHA-256 이 맞지 않다: {e}")))?;
    let _ = std::fs::remove_dir_all(c.repo.path("dist"));
    println!("끝: https://github.com/{GH_REPO}/releases/tag/{}", c.tag);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{is_ver, set_version, ver_key};

    #[test]
    fn versions() {
        assert!(is_ver("0.1.2"));
        assert!(!is_ver("1.2"));
        assert!(!is_ver("1.2.x"));
        assert!(ver_key("v0.10.0") > ver_key("v0.9.9"));
    }

    #[test]
    fn bump_only_workspace_package() {
        let t = "[package]\nversion = \"9\"\n[workspace.package]\nedition = \"2024\"\nversion = \"0.1.3\"\n[x]\nversion = \"1\"\n";
        let want = "[package]\nversion = \"9\"\n[workspace.package]\nedition = \"2024\"\nversion = \"0.2.0\"\n[x]\nversion = \"1\"\n";
        assert_eq!(set_version(t, "0.2.0"), want);
    }
}
