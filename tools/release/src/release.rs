//! 릴리스 묶음을 로컬에서 만든다(옛 `scripts/release.sh`, 결정 27). GitHub CI는 쓰지 않는다(결정 10).
//! 올리기(gh release create)는 하지 않고 마지막에 올리는 명령을 안내만 한다(올리기는 사용자가 한다).
//!
//!   cargo rel release                                  지금 컴퓨터의 대상으로 짓고 dist/에 묶음과 .sha256을 만든다
//!   cargo rel release --target x86_64-pc-windows-gnu   윈도 `x86_64`로 짓고 .zip(`price-inha.exe`)으로 묶는다
//!   cargo rel release [--target T] --dry-run           무엇을 할지만 보인다(빌드 · 쓰기 없음)
//!   cargo rel release --verified [--target T]          릴리스 앞 검사를 이미 돌렸다(release-all이 한 번 돌리고 넘긴다)
//! 판 올리기 · 다섯 대상 빌드 · 태그 · 올리기 · 받아서 확인을 한 번에: `cargo rel release-all <판>`(맥 전용, PD14).

mod all;
mod ci;

pub use crate::core::util::sha256_line;

use std::path::{Path, PathBuf};

use crate::core::args::Args;
use crate::core::proc::{Cmd, have};
use crate::core::{Repo, git, util};

pub use all::run as run_all;
pub use ci::run as run_ci;

const HELP: &str = "cargo rel release                                  지금 컴퓨터의 대상으로 짓고 dist/ 에 묶음과 .sha256 을 만든다
cargo rel release --target x86_64-pc-windows-gnu   윈도 x86_64 로 짓고 .zip(price-inha.exe)으로 묶는다
cargo rel release [--target <대상>] --dry-run       무엇을 할지만 보인다(빌드 · 쓰기 없음)
cargo rel release --verified [--target <대상>]      릴리스 앞 검사를 이미 돌렸다(cargo rel release-all 이 한 번 돌리고 넘긴다)";

const TARGETS: &str = "x86_64-pc-windows-gnu · x86_64-pc-windows-msvc · aarch64-apple-darwin · x86_64-apple-darwin · x86_64-unknown-linux-gnu · aarch64-unknown-linux-gnu";

/// 묶음 하나를 만드는 데 필요한 것.
#[derive(Debug, Default, Clone)]
pub struct One {
    pub dry: bool,
    pub verified: bool,
    pub target: Option<String>,
    /// 빌드에 더할 환경(release-all의 교차 링커 등).
    pub env: Vec<(String, String)>,
}

/// `cargo rel release …`.
pub fn run(repo: &Repo, mut a: Args) -> i32 {
    if a.flag("-h") || a.flag("--help") {
        println!("{HELP}");
        return 0;
    }
    let dry = a.flag("--dry-run");
    let verified = a.flag("--verified");
    let Ok(target) = a.value("--target") else {
        eprintln!("--target 에는 값이 필요하다");
        return 2;
    };
    if let Some(x) = a.raw().first() {
        eprintln!("모르는 선택: {x} (--target <대상> · --dry-run · --help)");
        return 2;
    }
    match one(
        repo,
        &One {
            dry,
            verified,
            target,
            env: Vec::new(),
        },
    ) {
        Ok(()) => 0,
        Err((code, e)) => {
            if !e.is_empty() {
                eprintln!("release: {e}");
            }
            code
        }
    }
}

/// 루트 Cargo.toml의 `[workspace.package] version`.
pub fn workspace_version(repo: &Repo) -> Option<String> {
    let text = util::read(&repo.path("Cargo.toml")).ok()?;
    let v: toml::Value = toml::from_str(&text).ok()?;
    v.get("workspace")?
        .get("package")?
        .get("version")?
        .as_str()
        .map(str::to_string)
}

/// 릴리스에 오르는 다섯 대상(맥 둘 · 윈도 · 리눅스 둘). 묶음 이름은 [`archive_name`].
pub const RELEASE_TARGETS: [&str; 5] = [
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "x86_64-pc-windows-gnu",
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
];

/// 대상의 묶음 이름(예: `price-inha-v0.1.4-macos-arm64.tar.gz`). 대상이 없으면 지금 컴퓨터.
pub fn archive_name(tag: &str, target: Option<&str>) -> Result<String, String> {
    let (os, arch) = os_arch(target)?;
    let ext = if os == "windows" { "zip" } else { "tar.gz" };
    Ok(format!("price-inha-{tag}-{os}-{arch}.{ext}"))
}

/// 대상 → (운영체제, CPU). 대상이 없으면 지금 컴퓨터.
fn os_arch(target: Option<&str>) -> Result<(&'static str, &'static str), String> {
    let Some(t) = target else {
        let os = match std::env::consts::OS {
            "macos" => "macos",
            "linux" => "linux",
            o => {
                return Err(format!(
                    "이 운영체제({o})는 릴리스 대상이 아니다 — 대상: macOS · Linux, 윈도는 --target x86_64-pc-windows-gnu (결정 27)"
                ));
            }
        };
        let arch = match std::env::consts::ARCH {
            "aarch64" => "arm64",
            "x86_64" => "x86_64",
            c => {
                return Err(format!(
                    "이 CPU({c})는 릴리스 대상이 아니다 — 대상: arm64 · x86_64"
                ));
            }
        };
        return Ok((os, arch));
    };
    Ok(match t {
        "x86_64-pc-windows-gnu" | "x86_64-pc-windows-msvc" => ("windows", "x86_64"),
        "aarch64-apple-darwin" => ("macos", "arm64"),
        "x86_64-apple-darwin" => ("macos", "x86_64"),
        "x86_64-unknown-linux-gnu" => ("linux", "x86_64"),
        "aarch64-unknown-linux-gnu" => ("linux", "arm64"),
        _ => return Err(format!("모르는 대상: {t} — 대상: {TARGETS}")),
    })
}

/// 교차 빌드에 필요한데 없는 것. 깔지 않는다 — 무엇을 깔아야 하는지만 말한다.
fn missing(target: Option<&str>, os: &str) -> Vec<String> {
    let mut m = Vec::new();
    if let Some(t) = target {
        if have("rustup") {
            let o = Cmd::new("rustup")
                .args(["target", "list", "--installed"])
                .run();
            if !o.stdout.lines().any(|l| l == t) {
                m.push(format!("Rust 대상 {t} — rustup target add {t}"));
            }
        } else {
            let sysroot = Cmd::new("rustc")
                .args(["--print", "sysroot"])
                .run()
                .stdout
                .trim()
                .to_string();
            if !Path::new(&sysroot).join("lib/rustlib").join(t).is_dir() {
                m.push(format!("Rust 대상 {t} — rustup(https://rustup.rs)으로 Rust 를 깐 뒤 rustup target add {t} (Homebrew 의 rust 로는 대상을 더할 수 없다)"));
            }
        }
        if t == "x86_64-pc-windows-gnu" && !have("x86_64-w64-mingw32-gcc") {
            m.push("mingw-w64 링커(x86_64-w64-mingw32-gcc) — macOS: brew install mingw-w64 · Debian/Ubuntu: sudo apt install gcc-mingw-w64-x86-64".into());
        }
        if t == "x86_64-pc-windows-msvc" && !cfg!(windows) {
            m.push("MSVC 링커 — msvc 대상은 윈도 컴퓨터(Visual Studio Build Tools)에서 짓는다. 맥 · 리눅스에서는 --target x86_64-pc-windows-gnu 를 쓴다".into());
        }
    }
    if os == "windows" && !have("zip") {
        m.push("zip — macOS 는 기본으로 있다 · Debian/Ubuntu: sudo apt install zip".into());
    }
    m
}

/// 직전 정식 릴리스 태그(v숫자.숫자.숫자, 지금 판의 태그는 뺀다). `merged`면 HEAD에 이어진 것만.
pub fn prev_tag(repo: &Repo, tag: &str, merged: bool) -> Option<String> {
    let mut args = vec!["tag", "--list", "v*", "--sort=-v:refname"];
    if merged {
        args.extend(["--merged", "HEAD"]);
    }
    let rx = regex::Regex::new(r"^v[0-9]+\.[0-9]+\.[0-9]+$").ok()?;
    git::out(&repo.root, &args)
        .ok()?
        .lines()
        .find(|t| rx.is_match(t) && *t != tag)
        .map(str::to_string)
}

fn say_run(dry: bool, line: &str) {
    if dry {
        println!("[dry-run] {line}");
    }
}

/// 릴리스 앞 검사(pipeline.md 5장, 2026-12-08 결정 27): 직전 정식 태그 뒤로 바뀐 것과 이어진 것만(push 관문과 같은
/// `affected` 판정), 통과 캐시를 쓴다. 직전 태그가 지금 커밋과 같으면 바뀐 것이 없어 정적 검사만 돈다.
/// 직전 태그가 없는 첫 릴리스는 모든 파일이 새로 생긴 것이라 바뀐 것이 전부다. 실패면 종료 코드.
pub fn pre_check(repo: &Repo, dry: bool, prev: Option<&str>) -> Result<(), i32> {
    // 캐시를 쓴다(2026-12-07 사용자 "릴리즈도 이렇게 오래 걸리면 안 될 것 같은데"): 커밋마다 push 전 관문이 같은
    // 입력 지문으로 이미 통과시킨 검사는 다시 돌리지 않는다. 입력(코드 · 규칙 · 도구 판)이 하나라도 다르면 다시 돈다.
    let args = pre_args(prev);
    match prev {
        Some(p) => println!("- 릴리스 앞 검사: {p} 뒤로 바뀐 것과 이어진 것만(통과 캐시 씀)"),
        None => {
            println!(
                "- 릴리스 앞 검사: 첫 릴리스 — 직전 태그가 없어 모든 파일이 새로 생긴 것이다(전부, 통과 캐시 씀)"
            );
        }
    }
    if dry {
        say_run(true, &format!("cargo pi verify {}", args.join(" ")));
        return Ok(());
    }
    // 검사는 실행기의 일이다 — 바깥 명령으로 부른다(결정 40).
    match Cmd::new("cargo")
        .cwd(&repo.root)
        .args(["pi", "verify"])
        .args(args.iter().map(String::as_str))
        .status()
    {
        0 => Ok(()),
        c => Err(c),
    }
}

/// 릴리스 앞 검사의 `cargo pi verify` 인자: 직전 태그와 견준 영향 범위. 첫 릴리스는 바뀐 것이 전부다.
#[must_use]
pub fn pre_args(prev: Option<&str>) -> Vec<String> {
    match prev {
        Some(p) => vec!["--affected".into(), "--base".into(), p.into()],
        None => vec!["--full".into()],
    }
}

/// 묶음 하나. 오류는 (종료 코드, 글).
pub fn one(repo: &Repo, o: &One) -> Result<(), (i32, String)> {
    let die = |e: String| (1, e);
    let version = workspace_version(repo)
        .ok_or_else(|| die("Cargo.toml 의 [workspace.package] version 을 찾지 못했다".into()))?;
    let tag = format!("v{version}");
    let target = o.target.as_deref();
    let (os, arch) = os_arch(target).map_err(die)?;
    let name = format!("price-inha-{tag}-{os}-{arch}");
    let exe = if os == "windows" {
        "price-inha.exe"
    } else {
        "price-inha"
    };
    let tdir = std::env::var("CARGO_TARGET_DIR")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "target".into());
    let bin = match target {
        Some(t) => format!("{tdir}/{t}/release/{exe}"),
        None => format!("{tdir}/release/{exe}"),
    };
    let mut build = vec!["build", "--release", "--locked", "-p", "price-inha"];
    if let Some(t) = target {
        build.extend(["--target", t]);
    }
    let archive = archive_name(&tag, target).map_err(die)?;
    let need = missing(target, os);
    let suffix = target.map_or_default(|t| format!(" ({t})"));
    println!("판: {tag} · 대상: {os}-{arch}{suffix} · 묶음: dist/{archive}");
    if !need.is_empty() {
        println!("교차 빌드에 필요한 것이 없다(이 명령은 깔지 않는다):");
        for m in &need {
            println!("  - 없음: {m}");
        }
        if !o.dry {
            return Err(die("위의 것을 깐 뒤 다시 돌린다".into()));
        }
    }
    if !git::out(&repo.root, &["status", "--porcelain"])
        .unwrap_or_default()
        .is_empty()
    {
        println!("- 참고: 작업 폴더에 커밋하지 않은 변경이 있다(묶음에 들어간다)");
    }
    if !git::tag_exists(&repo.root, &tag) {
        println!("- 참고: 태그 {tag} 가 아직 없다 — 올리기 전에 git tag {tag} 를 만든다");
    }
    if o.verified {
        println!("- 릴리스 앞 검사: 이미 돌림(--verified — release-all 이 한 번 돌렸다)");
    } else {
        pre_check(repo, o.dry, prev_tag(repo, &tag, true).as_deref())
            .map_err(|c| (c, String::new()))?;
    }
    say_run(o.dry, &format!("cargo {}", build.join(" ")));
    if !o.dry {
        let mut c = Cmd::new("cargo")
            .cwd(&repo.root)
            .args(build.iter().copied());
        for (k, v) in &o.env {
            c = c.env(k, v);
        }
        let code = c.status();
        if code != 0 {
            return Err((code, String::new()));
        }
        check_bin(repo, target, &bin, &version).map_err(die)?;
    }
    pack(
        repo,
        o.dry,
        &Pack {
            name: &name,
            exe,
            bin: &bin,
            os,
            archive: &archive,
            tag: &tag,
        },
    )
    .map_err(die)?;
    done(o.dry, &tag, &archive);
    Ok(())
}

fn check_bin(repo: &Repo, target: Option<&str>, bin: &str, version: &str) -> Result<(), String> {
    let p = repo.path(bin);
    if target.is_none() {
        let got = Cmd::new(&p.to_string_lossy())
            .arg("--version")
            .run()
            .stdout
            .trim()
            .to_string();
        if got != format!("price-inha {version}") {
            return Err(format!("빌드한 실행 파일의 판이 다르다: {got}"));
        }
    } else {
        if !p.is_file() {
            return Err(format!("빌드한 실행 파일이 없다: {bin}"));
        }
        println!(
            "- 참고: 다른 대상의 실행 파일은 이 컴퓨터에서 돌려 보지 못한다 — 그 컴퓨터에서 price-inha --version 을 확인한다"
        );
    }
    Ok(())
}

struct Pack<'a> {
    name: &'a str,
    exe: &'a str,
    bin: &'a str,
    os: &'a str,
    archive: &'a str,
    tag: &'a str,
}

/// README 발췌: 제목과 "설치" 절만(전체 설명은 저장소에 있다).
fn readme_excerpt(text: &str) -> String {
    let mut out = String::new();
    let mut p = false;
    for (i, l) in text.lines().enumerate() {
        if i == 0 {
            out.push_str(l);
            out.push_str("\n\n");
            continue;
        }
        if l.starts_with("## 설치") {
            p = true;
        } else if l.starts_with("## ") {
            p = false;
        }
        if p {
            out.push_str(l);
            out.push('\n');
        }
    }
    out
}

fn pack(repo: &Repo, dry: bool, k: &Pack<'_>) -> Result<(), String> {
    let (name, exe) = (k.name, k.exe);
    let lic = repo.path("LICENSE").is_file();
    if dry {
        say_run(true, &format!("mkdir -p dist <임시>/{name}"));
        say_run(true, &format!("cp {} <임시>/{name}/{exe}", k.bin));
        if lic {
            say_run(true, &format!("cp LICENSE <임시>/{name}/LICENSE"));
        }
        say_run(
            true,
            &format!("README.md 의 제목과 '## 설치' 절을 {name}/README.md 로 뽑는다"),
        );
        if k.os == "windows" {
            say_run(
                true,
                &format!("zip -qr dist/{} {name} ({name}/{exe})", k.archive),
            );
        } else {
            say_run(
                true,
                &format!("tar -czf dist/{} -C <임시> {name}", k.archive),
            );
        }
        say_run(
            true,
            &format!("dist/{}.sha256 · dist/LATEST({}) 를 쓴다", k.archive, k.tag),
        );
        return Ok(());
    }
    let stage = util::TempDir::new("price-inha-release")?;
    let sd = stage.path().join(name);
    let dist = repo.path("dist");
    for d in [&dist, &sd] {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    copy(&repo.path(k.bin), &sd.join(exe))?;
    if lic {
        copy(&repo.path("LICENSE"), &sd.join("LICENSE"))?;
    }
    util::write(
        &sd.join("README.md"),
        &readme_excerpt(&util::read(&repo.path("README.md"))?),
    )?;
    let out = dist.join(k.archive);
    let _ = std::fs::remove_file(&out);
    let o = if k.os == "windows" {
        Cmd::new("zip")
            .cwd(stage.path())
            .args(["-qrX", &out.to_string_lossy(), name])
            .run()
    } else {
        Cmd::new("tar")
            .env("COPYFILE_DISABLE", "1")
            .args(["-czf", &out.to_string_lossy(), "-C"])
            .arg(stage.path().to_string_lossy())
            .arg(name)
            .run()
    };
    if !o.ok() {
        return Err(format!("묶지 못했다: {}", o.combined().trim()));
    }
    util::write(
        &dist.join(format!("{}.sha256", k.archive)),
        &sha256_line(&out)?,
    )?;
    util::write(&dist.join("LATEST"), &format!("{}\n", k.tag))
}

fn copy(from: &Path, to: &PathBuf) -> Result<(), String> {
    std::fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| format!("{} → {}: {e}", from.display(), to.display()))
}

fn done(dry: bool, tag: &str, archive: &str) {
    let d = if dry {
        "(dry-run — 실제로는 만들지 않음)"
    } else {
        ""
    };
    println!(
        "
만들었다{d}:
  dist/{archive}
  dist/{archive}.sha256
  dist/LATEST

다른 대상(macOS arm64 · x86_64, Linux x86_64 · arm64)은 그 컴퓨터에서, 윈도는 --target x86_64-pc-windows-gnu 로 만들어 dist/ 를 모은다.
올리기는 이 명령이 하지 않는다. 사용자가 직접:
  git tag {tag} && git push origin {tag}
  gh release create {tag} dist/price-inha-{tag}-*.tar.gz dist/price-inha-{tag}-*.zip dist/price-inha-{tag}-*.sha256 dist/LATEST install.sh install.ps1 \\
    --title \"{tag}\" --notes \"설치(macOS · Linux): curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/YeongWon2/price-inha/main/install.sh | sh
설치(윈도 PowerShell): irm https://raw.githubusercontent.com/YeongWon2/price-inha/main/install.ps1 | iex\"
  (이미 있는 릴리스에 대상을 더할 때: gh release upload {tag} dist/{archive} dist/{archive}.sha256 --clobber)"
    );
}

#[cfg(test)]
mod tests {
    use super::{RELEASE_TARGETS, archive_name, os_arch, pre_args, readme_excerpt};

    #[test]
    fn release_check_compares_with_previous_tag() {
        assert_eq!(pre_args(Some("v0.1.5")), ["--affected", "--base", "v0.1.5"]);
        assert_eq!(
            pre_args(None),
            ["--full"],
            "첫 릴리스는 모든 파일이 새로 생겼다"
        );
    }

    #[test]
    fn targets() {
        assert_eq!(
            os_arch(Some("x86_64-pc-windows-gnu")),
            Ok(("windows", "x86_64"))
        );
        let names: Vec<String> = RELEASE_TARGETS
            .iter()
            .map(|t| archive_name("v1.2.3", Some(t)).unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "price-inha-v1.2.3-macos-arm64.tar.gz",
                "price-inha-v1.2.3-macos-x86_64.tar.gz",
                "price-inha-v1.2.3-windows-x86_64.zip",
                "price-inha-v1.2.3-linux-x86_64.tar.gz",
                "price-inha-v1.2.3-linux-arm64.tar.gz",
            ]
        );
        assert!(os_arch(Some("sparc-unknown-none")).is_err_and(|e| e.contains("모르는 대상")));
    }

    #[test]
    fn readme() {
        let r = readme_excerpt("# 제목\n소개\n## 설치\n깔기\n## 사용법\n쓰기\n");
        assert_eq!(r, "# 제목\n\n## 설치\n깔기\n");
    }
}
