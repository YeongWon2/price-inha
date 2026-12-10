//! 릴리스 한 번에(옛 `scripts/release-all.sh`, 2026-11-28 사용자 "릴리즈도 cli로 자동화해",
//! 2026-12-07 사용자 "윈도우에서도 릴리즈되게"). 어느 컴퓨터에서든 돈다 — 짓기 · 올리기는 릴리스 워크플로가 한다.
//!
//!   cargo rel release-all <판>            예: cargo rel release-all 0.1.4
//!   cargo rel release-all <판> --dry-run  무엇을 할지만 보인다(쓰기 · push · 태그 없음)
//!
//! 차례대로, 하나라도 실패하면 멈춘다(태그 push 전에 멈추면 바깥에 남는 것이 없다):
//!   1. 확인  2. 판 올리기  3. 릴리스 앞 검사 한 번  4. 태그 push
//!   5. 릴리스 워크플로(`.github/workflows/release.yml`)가 다섯 대상을 짓고 올리길 기다림  6. 공개 주소로 받아 확인

use std::fmt::Write as _;
use std::path::Path;

use super::ci::{GH_REPO, check_sums, expected};
use super::{pre_check, prev_tag, workspace_version};
use crate::core::args::Args;
use crate::core::proc::{Cmd, have};
use crate::core::{Repo, git, util};

const HELP: &str = "cargo rel release-all <판>            예: cargo rel release-all 0.1.4
cargo rel release-all <판> --dry-run  무엇을 할지만 보인다(쓰기 · push · 태그 없음)
하는 일(차례대로, 하나라도 실패하면 멈춘다): 1. 확인 2. 판 올리기 3. 릴리스 앞 검사 4. 태그 push 5. 릴리스 워크플로가 짓고 올리길 기다림 6. 공개 주소로 받아 확인";
const WORKFLOW: &str = "release.yml";

struct Ctx<'a> {
    repo: &'a Repo,
    dry: bool,
    ver: String,
    tag: String,
    prev: Option<String>,
}

type Step = Result<(), (i32, String)>;

fn die(e: impl Into<String>) -> (i32, String) {
    (1, e.into())
}

/// `cargo rel release-all …`.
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
    p.len() == 3
        && p.iter()
            .all(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit()))
}

fn ver_key(tag: &str) -> Vec<u64> {
    tag.trim_start_matches('v')
        .split('.')
        .map(|x| x.parse().unwrap_or(0))
        .collect()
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
        return Err(die("판은 숫자.숫자.숫자 (예: 0.1.4)"));
    }
    let tag = format!("v{ver}");
    let mut c = Ctx {
        repo,
        dry,
        ver,
        tag,
        prev: None,
    };
    check(&mut c)?;
    let bumped = bump(&c)?;
    say("3. 릴리스 앞 검사");
    pre_check(repo, dry, c.prev.as_deref()).map_err(|code| (code, String::new()))?;
    // 판 올리기 커밋은 검사가 통과한 뒤에 push한다. push 전 관문은 방금 검사가 남긴 캐시로 거의 바로 끝난다
    // (전에는 관문의 전체 검사와 릴리스 앞 검사가 같은 것을 두 번 돌렸다).
    if bumped {
        push_main(&c)?;
    }
    push_tag(&c)?;
    wait_workflow(&c)?;
    fetch_back(&c)
}

/// 1. 확인: main · 깨끗 · origin/main과 같음 · 새 판 > 직전 태그 · 태그 없음 · gh 로그인.
fn check(c: &mut Ctx<'_>) -> Step {
    say("1. 확인");
    let root = &c.repo.root;
    let on_main =
        git::out(root, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default() == "main";
    let clean = git::out(root, &["status", "--porcelain"])
        .unwrap_or_default()
        .is_empty();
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
        return Err(die(format!(
            "새 판 {} 이 직전 정식 태그 {p} 보다 커야 한다",
            c.tag
        )));
    }
    if git::tag_exists(root, &c.tag) {
        return Err(die(format!("태그 {} 가 이미 있다", c.tag)));
    }
    if !have("gh") {
        if !c.dry {
            return Err(die("gh 가 없다 — https://cli.github.com 에서 깐다"));
        }
        println!("- 참고: gh 가 없다(실제로는 멈춘다)");
    }
    if !c.dry && !Cmd::new("gh").args(["auth", "status"]).run().ok() {
        return Err(die("gh 로그인이 필요하다(gh auth login)"));
    }
    let prev = c.prev.clone().unwrap_or_else(|| "없음".into());
    println!(
        "판: {} · 직전: {prev} · 짓기 · 올리기: 릴리스 워크플로(다섯 대상)",
        c.tag
    );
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
        if p && !done
            && l.starts_with("version")
            && l["version".len()..].trim_start().starts_with('=')
        {
            let _ = writeln!(out, "version = \"{ver}\"");
            done = true;
            continue;
        }
        out.push_str(l);
        out.push('\n');
    }
    out
}

/// 2. 판 올리기: Cargo.toml · Cargo.lock → 커밋 → 자체 시험. push는 릴리스 앞 검사 뒤([`push_main`]).
///
/// 판을 올렸으면(커밋을 만들었으면) `true`.
fn bump(c: &Ctx<'_>) -> Result<bool, (i32, String)> {
    say(&format!("2. 판 올리기 ({})", c.tag));
    let cur = workspace_version(c.repo).unwrap_or_default();
    if cur == c.ver {
        println!("이미 {}", c.ver);
        return Ok(false);
    }
    if c.dry {
        println!(
            "[dry-run] Cargo.toml version {cur} → {} · Cargo.lock · 커밋 (push는 릴리스 앞 검사 뒤)",
            c.ver
        );
        return Ok(true);
    }
    let p = c.repo.path("Cargo.toml");
    util::write(&p, &set_version(&util::read(&p).map_err(die)?, &c.ver)).map_err(die)?;
    let root = &c.repo.root;
    sh(c, &Cmd::new("cargo").cwd(root).args(["update", "-w", "-q"]))?;
    sh(c, &gitc(root).args(["add", "Cargo.toml", "Cargo.lock"]))?;
    sh(
        c,
        &gitc(root).args(["commit", "-q", "-m", &format!("chore: 판 {}", c.ver)]),
    )?;
    // 루트 Cargo.toml이 바뀌면 검사 규칙 지문이 바뀌어 자체 시험을 다시 돌려야 push 전 관문이 통과한다(pipeline.md 9장).
    // 판 줄은 규칙 지문에 들지 않으므로 보통 도장이 그대로다 — 낡았을 때만 다시 돈다.
    if Cmd::new("cargo")
        .cwd(root)
        .args(["pi", "selftest", "--if-stale"])
        .status()
        != 0
    {
        return Err(die("검사기 자체 시험이 통과하지 않는다"));
    }
    Ok(true)
}

/// 판 올리기 커밋을 push한다(push 전 관문).
fn push_main(c: &Ctx<'_>) -> Step {
    say("3b. 판 올리기 push");
    sh(
        c,
        &gitc(c.repo.root.as_path()).args(["push", "-q", "origin", "main"]),
    )
}

/// 4. 태그 v<판> → push. 여기서부터 릴리스 워크플로가 돈다.
fn push_tag(c: &Ctx<'_>) -> Step {
    say("4. 태그 push");
    let root = &c.repo.root;
    sh(c, &gitc(root).args(["tag", &c.tag]))?;
    sh(c, &gitc(root).args(["push", "-q", "origin", &c.tag]))
}

/// 실패했을 때 다시 하는 길.
fn retry_hint(tag: &str) -> String {
    format!(
        "릴리스는 만들지 않았다(반쪽 릴리스 없음). 고친 뒤 다시 하려면 태그를 지우고 같은 판으로 돌린다:\n  git push origin :refs/tags/{tag}\n  git tag -d {tag}"
    )
}

/// 5. 이 태그의 릴리스 워크플로를 찾아 끝날 때까지 보여 준다. 실패면 멈춘다.
fn wait_workflow(c: &Ctx<'_>) -> Step {
    say("5. 릴리스 워크플로(짓기 · 올리기)");
    // 같은 판을 다시 낼 때 지운 태그의 옛 실행도 headBranch가 같다 — 태그가 가리키는 커밋의 실행만 본다(결정 38).
    let sha = if c.dry {
        "<태그 커밋>".to_string()
    } else {
        let o = Cmd::new("git")
            .cwd(&c.repo.root)
            .args(["rev-parse", &format!("{}^{{commit}}", c.tag)])
            .run();
        o.stdout.trim().to_string()
    };
    let list = Cmd::new("gh").cwd(&c.repo.root).args([
        "run",
        "list",
        "-R",
        GH_REPO,
        "--workflow",
        WORKFLOW,
        "--event",
        "push",
        "--limit",
        "20",
        "--json",
        "databaseId,headBranch,headSha",
        "--jq",
        &format!(
            ".[] | select(.headBranch == \"{}\" and .headSha == \"{sha}\") | .databaseId",
            c.tag
        ),
    ]);
    if c.dry {
        println!(
            "[dry-run] {} → gh run watch <번호> --exit-status",
            list.display()
        );
        return Ok(());
    }
    let mut id = String::new();
    for _ in 0..60 {
        id = list
            .run()
            .stdout
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .to_string();
        if !id.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
    if id.is_empty() {
        return Err(die(format!(
            "5분 안에 {} 의 릴리스 워크플로가 보이지 않는다 — https://github.com/{GH_REPO}/actions 를 본다",
            c.tag
        )));
    }
    println!("https://github.com/{GH_REPO}/actions/runs/{id}");
    let watch = Cmd::new("gh").cwd(&c.repo.root).args([
        "run",
        "watch",
        &id,
        "-R",
        GH_REPO,
        "--exit-status",
    ]);
    match watch.status() {
        0 => Ok(()),
        code => Err((
            code,
            format!("릴리스 워크플로가 실패했다. {}", retry_hint(&c.tag)),
        )),
    }
}

/// 6. 공개 주소(releases/latest/download)로 LATEST와 묶음 다섯을 받아 SHA-256 확인.
fn fetch_back(c: &Ctx<'_>) -> Step {
    say("6. 공개 주소로 받아 확인");
    if c.dry {
        println!("[dry-run] LATEST 와 묶음 다섯을 받아 SHA-256 확인");
        return Ok(());
    }
    let dl = util::TempDir::new("price-inha-dl").map_err(die)?;
    let base = format!("https://github.com/{GH_REPO}/releases/latest/download");
    let latest = Cmd::new("curl")
        .args(["-fsSL", &format!("{base}/LATEST")])
        .run()
        .stdout
        .trim()
        .to_string();
    if latest != c.tag {
        return Err(die(format!(
            "공개 LATEST 가 {latest} 다({} 이어야 한다)",
            c.tag
        )));
    }
    let names = expected(&c.tag);
    for name in &names {
        for f in [name.clone(), format!("{name}.sha256")] {
            let out = dl.path().join(&f);
            let o = Cmd::new("curl")
                .args(["-fsSL", "-o"])
                .arg(out.to_string_lossy())
                .arg(format!("{base}/{f}"))
                .run();
            if !o.ok() {
                return Err(die(format!("받지 못했다: {f}")));
            }
        }
    }
    check_sums(dl.path()).map_err(|e| die(format!("받은 묶음의 SHA-256 이 맞지 않다: {e}")))?;
    let mut list = String::new();
    for n in &names {
        let _ = write!(list, "\n  {n}");
    }
    println!("받아 확인했다:{list}");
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
