//! 릴리스 워크플로(`.github/workflows/release.yml`)에서 도는 짓기 · 올리기(2026-12-07 작업 release-pipeline).
//! 검사는 내 컴퓨터의 `cargo rel release-all`이 이미 돌렸다 — 여기서는 짓고, 맞을 때만 올린다.
//!
//!   cargo rel release-ci build <대상>   빌더 한 대가 대상 하나: 맥 빌더는 macOS `arm64` · `x86_64`,
//!                                      리눅스 빌더는 윈도(mingw-w64) · Linux `x86_64` · `arm64`(zig, glibc 2.17)
//!   cargo rel release-ci build mac      맥 대상 둘을 차례로(한 빌더에서 다 지을 때)
//!   cargo rel release-ci build other    리눅스 빌더 대상 셋을 차례로
//!   cargo rel release-ci publish        dist/의 다섯 묶음 · SHA-256 확인 → LATEST · 설명 → gh release create
//!
//! 판 태그는 `GITHUB_REF_NAME`(태그 push)이고, 루트 Cargo.toml의 판과 같아야 한다.

use std::fmt::Write as _;
use std::path::Path;

use super::{One, RELEASE_TARGETS, archive_name, one, prev_tag, sha256_line, workspace_version};
use crate::core::args::Args;
use crate::core::proc::Cmd;
use crate::core::{Repo, git, util};

pub(super) const GH_REPO: &str = "YeongWon2/price-inha";

const HELP: &str =
    "cargo rel release-ci build <대상>   대상 하나 짓기(릴리스 워크플로는 대상마다 빌더 한 대)
cargo rel release-ci build mac      맥 빌더: macOS arm64 · x86_64 를 차례로
cargo rel release-ci build other    리눅스 빌더: 윈도 · Linux x86_64 · arm64 를 차례로
cargo rel release-ci publish        다섯 묶음 확인 → gh release create
릴리스 워크플로가 부른다. 사람은 cargo rel release-all <판> 을 쓴다.";

type Step = Result<(), String>;

/// 맥 빌더에서 짓는 대상 · 리눅스 빌더에서 짓는 대상.
const MAC: [&str; 2] = ["aarch64-apple-darwin", "x86_64-apple-darwin"];
const OTHER: [&str; 3] = [
    "x86_64-pc-windows-gnu",
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
];

/// `cargo rel release-ci …`.
pub fn run(repo: &Repo, a: Args) -> i32 {
    let raw = a.raw();
    let r = match raw
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["build", "mac"] => MAC.iter().try_for_each(|t| build_target(repo, t)),
        ["build", "other"] => OTHER.iter().try_for_each(|t| build_target(repo, t)),
        ["build", t] if RELEASE_TARGETS.contains(t) => build_target(repo, t),
        ["publish"] => publish(repo),
        ["-h" | "--help"] => {
            println!("{HELP}");
            return 0;
        }
        _ => {
            eprintln!("{HELP}");
            return 2;
        }
    };
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("release-ci: {e}");
            1
        }
    }
}

/// 이 릴리스의 태그. 태그 push면 그 이름이고, Cargo.toml의 판과 같아야 한다.
fn release_tag(repo: &Repo) -> Result<String, String> {
    let ver = workspace_version(repo)
        .ok_or("Cargo.toml 의 [workspace.package] version 을 찾지 못했다")?;
    let want = format!("v{ver}");
    match std::env::var("GITHUB_REF_NAME")
        .ok()
        .filter(|s| !s.is_empty())
    {
        Some(t) if t != want => Err(format!("태그 {t} 와 Cargo.toml 판 {want} 이 다르다")),
        _ => Ok(want),
    }
}

fn build(repo: &Repo, target: Option<&str>, env: Vec<(String, String)>) -> Step {
    one(
        repo,
        &One {
            verified: true,
            target: target.map(str::to_string),
            env,
            ..One::default()
        },
    )
    .map_err(|(code, e)| {
        if e.is_empty() {
            format!("짓기 실패(종료 코드 {code})")
        } else {
            e
        }
    })
}

fn version_of(bin: &Path, wrap: Option<&str>) -> String {
    let c = match wrap {
        Some(w) => Cmd::new(w).arg("-x86_64").arg(bin.to_string_lossy()),
        None => Cmd::new(&bin.to_string_lossy()),
    };
    c.arg("--version").run().stdout.trim().to_string()
}

fn target_dir() -> String {
    std::env::var("CARGO_TARGET_DIR")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "target".into())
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
        "x86_64-pc-windows-gnu" => vec![(
            "CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER",
            "x86_64-w64-mingw32-gcc".into(),
        )],
        "x86_64-unknown-linux-gnu" => vec![
            ("CC_x86_64_unknown_linux_gnu", w("x86_64")),
            ("AR_x86_64_unknown_linux_gnu", "zig ar".into()),
            ("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER", w("x86_64")),
        ],
        "aarch64-unknown-linux-gnu" => vec![
            ("CC_aarch64_unknown_linux_gnu", w("aarch64")),
            ("AR_aarch64_unknown_linux_gnu", "zig ar".into()),
            (
                "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER",
                w("aarch64"),
            ),
        ],
        _ => Vec::new(),
    };
    v.into_iter().map(|(k, x)| (k.to_string(), x)).collect()
}

/// zig cc 감싸개 두 개(`x86_64-cc` · `aarch64-cc`)를 둔 임시 폴더.
fn zig_dir() -> Result<util::TempDir, String> {
    let zig = util::TempDir::new("price-inha-zigcc")?;
    for arch in ["x86_64", "aarch64"] {
        let p = zig.path().join(format!("{arch}-cc"));
        util::write(&p, &zig_wrapper(arch))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
        }
    }
    Ok(zig)
}

fn same_version(got: &str, want: &str, what: &str) -> Step {
    if got == want {
        Ok(())
    } else {
        Err(format!("{what} 판이 다르다: {got}"))
    }
}

/// 대상 하나를 짓고 묶는다. 이 컴퓨터에서 돌 수 있는 묶음은 돌려 판을 확인한다.
/// - macOS `arm64`: 맥 빌더(`arm64`)의 기본 대상으로 짓는다.
/// - macOS `x86_64`: Rosetta가 있을 때만 돌려 본다.
/// - 윈도 · Linux: mingw-w64 · zig cc(glibc 2.17)로 교차 빌드, Linux `x86_64` 빌더면 Linux `x86_64`를 돌려 본다.
fn build_target(repo: &Repo, t: &str) -> Step {
    let tag = release_tag(repo)?;
    let want = format!("price-inha {}", tag.trim_start_matches('v'));
    let tdir = target_dir();
    match t {
        "aarch64-apple-darwin" => {
            build(repo, None, Vec::new())?;
            same_version(
                &version_of(&repo.path(&format!("{tdir}/release/price-inha")), None),
                &want,
                "macOS arm64",
            )
        }
        "x86_64-apple-darwin" => {
            build(repo, Some(t), Vec::new())?;
            if Cmd::new("arch")
                .args(["-x86_64", "/usr/bin/true"])
                .run()
                .ok()
            {
                let bin = repo.path(&format!("{tdir}/x86_64-apple-darwin/release/price-inha"));
                return same_version(&version_of(&bin, Some("arch")), &want, "macOS x86_64");
            }
            println!("- 참고: Rosetta 가 없어 macOS x86_64 실행 확인은 건너뛴다");
            Ok(())
        }
        _ => {
            let zig = zig_dir()?;
            build(repo, Some(t), target_env(t, zig.path()))?;
            if t == "x86_64-unknown-linux-gnu"
                && cfg!(all(target_os = "linux", target_arch = "x86_64"))
            {
                let bin = repo.path(&format!(
                    "{tdir}/x86_64-unknown-linux-gnu/release/price-inha"
                ));
                return same_version(&version_of(&bin, None), &want, "Linux x86_64");
            }
            Ok(())
        }
    }
}

/// 폴더의 `*.sha256`마다 가리키는 파일의 해시가 맞는가. 틀리면 그 이름.
pub(super) fn check_sums(dir: &Path) -> Result<(), String> {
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

/// 이 판에 있어야 할 묶음 다섯의 이름.
pub(super) fn expected(tag: &str) -> Vec<String> {
    RELEASE_TARGETS
        .iter()
        .filter_map(|t| archive_name(tag, Some(t)).ok())
        .collect()
}

/// 다섯 묶음이 모두 있고, 다른 판 묶음은 없고, SHA-256이 맞는가.
pub(super) fn check_dist(dist: &Path, tag: &str) -> Step {
    for name in expected(tag) {
        for f in [name.clone(), format!("{name}.sha256")] {
            if !dist.join(&f).is_file() {
                return Err(format!("묶음이 없다: {f}"));
            }
        }
    }
    check_sums(dist).map_err(|e| format!("묶음 SHA-256 이 맞지 않다: {e}"))
}

/// 릴리스 설명: 설치 줄 · 직전 태그 뒤로 바뀐 것(docs · test · style · chore 뺌).
pub(super) fn notes(repo: &Repo, prev: Option<&str>) -> String {
    let range = prev.map_or_else(|| "HEAD".to_string(), |p| format!("{p}..HEAD"));
    let log =
        git::out(&repo.root, &["log", "--no-merges", "--format=- %s", &range]).unwrap_or_default();
    let skip = regex::Regex::new(r"^- (docs|test|style|chore)(\(|:)").ok();
    let changes: Vec<&str> = log
        .lines()
        .filter(|l| !skip.as_ref().is_some_and(|r| r.is_match(l)))
        .take(40)
        .collect();
    let mut out = String::new();
    let _ = write!(
        out,
        "## 설치\n\n- macOS · Linux: `curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/{GH_REPO}/main/install.sh | sh`\n- 윈도(PowerShell): `irm https://raw.githubusercontent.com/{GH_REPO}/main/install.ps1 | iex` (SmartScreen 창이 뜨면 \"추가 정보 → 실행\")\n- 키 없이 30초 체험: `price-inha demo`\n\n## {} 뒤로 바뀐 것\n\n{}\n\n묶음: macOS arm64 · x86_64, 윈도 x86_64, Linux x86_64 · arm64(glibc 2.17 이상). 묶음마다 `.sha256`이 있고 설치 스크립트가 확인한 뒤에만 깝니다. 모의계좌(`pi-paper`) 전용 — 실제 증권사로 주문을 보내지 않습니다.\n",
        prev.unwrap_or("처음"),
        changes.join("\n")
    );
    out
}

/// 다섯 묶음 확인 → `dist/LATEST` · 설명 → `gh release create`(태그는 이미 있다).
fn publish(repo: &Repo) -> Step {
    let tag = release_tag(repo)?;
    let dist = repo.path("dist");
    check_dist(&dist, &tag)?;
    util::write(&dist.join("LATEST"), &format!("{tag}\n"))?;
    let tmp = util::TempDir::new("price-inha-notes")?;
    let nf = tmp.path().join("notes.md");
    util::write(&nf, &notes(repo, prev_tag(repo, &tag, true).as_deref()))?;
    let mut files: Vec<String> = Vec::new();
    for name in expected(&tag) {
        files.push(format!("dist/{name}"));
        files.push(format!("dist/{name}.sha256"));
    }
    let code = Cmd::new("gh")
        .cwd(&repo.root)
        .args(["release", "create", &tag, "--verify-tag", "-R", GH_REPO])
        .args(files)
        .args([
            "dist/LATEST",
            "install.sh",
            "install.ps1",
            "--title",
            &tag,
            "--notes-file",
        ])
        .arg(nf.to_string_lossy())
        .status();
    if code != 0 {
        return Err(format!("gh release create 실패(종료 코드 {code})"));
    }
    println!("올렸다: https://github.com/{GH_REPO}/releases/tag/{tag}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{check_dist, expected};
    use crate::core::util;

    #[test]
    fn five_archives_or_nothing() {
        assert_eq!(expected("v1.0.0").len(), 5);
        let d = util::TempDir::new("pi-release-ci").unwrap();
        let names = expected("v1.0.0");
        for (i, n) in names.iter().enumerate() {
            let p = d.path().join(n);
            std::fs::write(&p, n).unwrap();
            if i < 4 {
                std::fs::write(
                    d.path().join(format!("{n}.sha256")),
                    super::sha256_line(&p).unwrap(),
                )
                .unwrap();
            }
        }
        assert!(check_dist(d.path(), "v1.0.0").is_err_and(|e| e.contains("묶음이 없다")));
        let last = d.path().join(&names[4]);
        std::fs::write(
            d.path().join(format!("{}.sha256", names[4])),
            super::sha256_line(&last).unwrap(),
        )
        .unwrap();
        assert!(check_dist(d.path(), "v1.0.0").is_ok());
        std::fs::write(&last, "바뀜").unwrap();
        assert!(check_dist(d.path(), "v1.0.0").is_err_and(|e| e.contains("SHA-256")));
    }
}
