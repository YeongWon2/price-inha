//! 릴리스 묶음 (옛 `scripts/release.sh` · `scripts/release-all.sh`, 결정 27 · 38). GitHub CI 는 쓰지 않는다(결정 10).
//!
//! `cargo xtask release [--target <대상>] [--dry-run] [--verified]`: 이 컴퓨터(또는 대상)로 짓고 dist/ 에 묶음 · .sha256 · LATEST.
//! `cargo xtask release-all <판> [--dry-run]`: 판 올리기 · 다섯 대상 빌드 · 태그 · 올리기 · 받아서 확인을 한 번에.
//! 올리기(gh release create)는 release-all 만 하고, release 는 올리는 명령을 안내만 한다.

mod all;
pub(crate) mod tools;

pub use all::main_all;

use crate::common::{say, say_err};
use std::path::{Path, PathBuf};
use tools::{Runner, has_cmd, out_of, sha256_line, version_of};

const HELP: &str = "릴리스 묶음을 로컬에서 만든다 — 결정 27. GitHub CI 는 쓰지 않는다(결정 10).
기본은 지금 컴퓨터의 대상 하나. --target 으로 다른 대상(윈도 등)을 교차 빌드한다(필요한 도구가 있을 때만).
올리기(gh release create)는 하지 않고, 마지막에 올리는 명령을 안내만 한다(올리기는 사용자가 한다).
  cargo xtask release                                   지금 컴퓨터의 대상으로 짓고 dist/ 에 묶음과 .sha256 을 만든다
  cargo xtask release --target x86_64-pc-windows-gnu    윈도 x86_64 로 짓고 .zip(price-inha.exe)으로 묶는다
  cargo xtask release [--target <대상>] --dry-run       무엇을 할지만 보인다(빌드 · 쓰기 없음)";

struct Opts {
    dry: bool,
    target: String,
    verified: bool,
}

/// 선택을 읽는다. Err(끝 코드).
fn parse(args: &[String]) -> Result<Opts, i32> {
    let mut o = Opts {
        dry: false,
        target: String::new(),
        verified: false,
    };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--dry-run" => o.dry = true,
            "--verified" => o.verified = true,
            "--target" => {
                let Some(v) = args.get(i + 1) else {
                    say_err("--target 에는 값이 필요하다");
                    return Err(2);
                };
                o.target = v.clone();
                i += 1;
            }
            "-h" | "--help" => {
                say(HELP);
                return Err(0);
            }
            _ if a.starts_with("--target=") => o.target = a["--target=".len()..].to_string(),
            _ => {
                say_err(&format!(
                    "모르는 선택: {a} (--target <대상> · --dry-run · --help)"
                ));
                return Err(2);
            }
        }
        i += 1;
    }
    Ok(o)
}

fn die(msg: &str) -> i32 {
    say_err(&format!("release: {msg}"));
    1
}

/// 이 컴퓨터의 운영체제 · CPU 이름(uname 이 있으면 그것, 없으면 Rust 가 아는 이름).
pub(crate) fn uname(flag: &str) -> String {
    if has_cmd("uname") {
        let (_, o) = out_of(&["uname", flag]);
        let o = o.trim();
        if !o.is_empty() {
            return o.to_string();
        }
    }
    match (flag, std::env::consts::OS, std::env::consts::ARCH) {
        ("-s", "macos", _) => "Darwin".to_string(),
        ("-s", "linux", _) => "Linux".to_string(),
        ("-s", "windows", _) => "Windows_NT".to_string(),
        ("-s", os, _) => os.to_string(),
        (_, _, arch) => arch.to_string(),
    }
}

/// 대상 → (운영체제, CPU). Err(멈춤 글).
fn os_arch(target: &str) -> Result<(String, String), String> {
    if target.is_empty() {
        let s = uname("-s");
        let os = match s.as_str() {
            "Darwin" => "macos",
            "Linux" => "linux",
            _ => {
                return Err(format!(
                    "이 운영체제({s})는 릴리스 대상이 아니다 — 대상: macOS · Linux, 윈도는 --target x86_64-pc-windows-gnu (결정 27)"
                ));
            }
        };
        let m = uname("-m");
        let arch = match m.as_str() {
            "arm64" | "aarch64" => "arm64",
            "x86_64" | "amd64" => "x86_64",
            _ => {
                return Err(format!(
                    "이 CPU({m})는 릴리스 대상이 아니다 — 대상: arm64 · x86_64"
                ));
            }
        };
        return Ok((os.to_string(), arch.to_string()));
    }
    let (os, arch) = match target {
        "x86_64-pc-windows-gnu" | "x86_64-pc-windows-msvc" => ("windows", "x86_64"),
        "aarch64-apple-darwin" => ("macos", "arm64"),
        "x86_64-apple-darwin" => ("macos", "x86_64"),
        "x86_64-unknown-linux-gnu" => ("linux", "x86_64"),
        "aarch64-unknown-linux-gnu" => ("linux", "arm64"),
        _ => {
            return Err(format!(
                "모르는 대상: {target} — 대상: x86_64-pc-windows-gnu · x86_64-pc-windows-msvc · aarch64-apple-darwin · \
                 x86_64-apple-darwin · x86_64-unknown-linux-gnu · aarch64-unknown-linux-gnu"
            ));
        }
    };
    Ok((os.to_string(), arch.to_string()))
}

/// 교차 빌드에 필요한데 없는 것. 깔지 않는다 — 무엇을 깔아야 하는지만 말한다.
fn missing_tools(target: &str, os: &str) -> Vec<String> {
    let mut missing = Vec::new();
    if !target.is_empty() {
        if has_cmd("rustup") {
            let (_, list) = out_of(&["rustup", "target", "list", "--installed"]);
            if !list.lines().any(|l| l.trim() == target) {
                missing.push(format!("Rust 대상 {target} — rustup target add {target}"));
            }
        } else {
            let (_, sysroot) = out_of(&["rustc", "--print", "sysroot"]);
            if !Path::new(sysroot.trim())
                .join("lib/rustlib")
                .join(target)
                .is_dir()
            {
                missing.push(format!(
                    "Rust 대상 {target} — rustup(https://rustup.rs)으로 Rust 를 깐 뒤 rustup target add {target} \
                     (Homebrew 의 rust 로는 대상을 더할 수 없다)"
                ));
            }
        }
        if target == "x86_64-pc-windows-gnu" && !has_cmd("x86_64-w64-mingw32-gcc") {
            missing.push(
                "mingw-w64 링커(x86_64-w64-mingw32-gcc) — macOS: brew install mingw-w64 · Debian/Ubuntu: sudo apt install \
                 gcc-mingw-w64-x86-64"
                    .to_string(),
            );
        }
        let s = uname("-s");
        let win_host = ["MINGW", "MSYS", "CYGWIN", "Windows"]
            .iter()
            .any(|p| s.starts_with(p));
        if target == "x86_64-pc-windows-msvc" && !win_host {
            missing.push(
                "MSVC 링커 — msvc 대상은 윈도 컴퓨터(Visual Studio Build Tools)에서 짓는다. 맥 · 리눅스에서는 --target \
                 x86_64-pc-windows-gnu 를 쓴다"
                    .to_string(),
            );
        }
    }
    if os == "windows" && !has_cmd("zip") {
        missing
            .push("zip — macOS 는 기본으로 있다 · Debian/Ubuntu: sudo apt install zip".to_string());
    }
    missing
}

/// 직전 정식 판 태그(v숫자.숫자.숫자, except 는 뺀다). merged 면 HEAD 에 합쳐진 것만.
pub(crate) fn prev_tag(merged: bool, except: &str) -> String {
    let mut c = vec!["git", "tag", "--list", "v*", "--sort=-v:refname"];
    if merged {
        c.extend(["--merged", "HEAD"]);
    }
    let (_, o) = out_of(&c);
    o.lines()
        .map(str::trim)
        .find(|t| tools::is_version_tag(t) && *t != except)
        .unwrap_or("")
        .to_string()
}

/// 릴리스 앞 검사(직전 릴리스 태그 뒤 영향 범위, 캐시 없이). 끝 코드.
fn pre_check(r: &Runner, verified: bool, tag: &str) -> i32 {
    let prev = prev_tag(true, tag);
    if verified {
        say("- 릴리스 앞 검사: 이미 돌림(--verified — release-all.sh 가 한 번 돌렸다)");
        return 0;
    }
    let head = out_of(&["git", "rev-parse", "HEAD"]).1;
    let same =
        !prev.is_empty() && out_of(&["git", "rev-parse", &format!("{prev}^{{commit}}")]).1 == head;
    let args: Vec<&str> = if same {
        say(&format!(
            "- 릴리스 앞 검사: 직전 태그 {prev} 가 지금 커밋과 같아 전체(캐시 없이)"
        ));
        vec!["--full", "--no-cache"]
    } else if !prev.is_empty() {
        say(&format!(
            "- 릴리스 앞 검사: {prev} 뒤로 바뀐 것의 영향 범위(캐시 없이)"
        ));
        vec!["--affected", "--base", &prev, "--no-cache"]
    } else {
        say("- 릴리스 앞 검사: 직전 릴리스 태그가 없어 전체(캐시 없이)");
        vec!["--full", "--no-cache"]
    };
    r.sub("verify", &args, &[])
}

/// README 발췌: 제목과 "## 설치" 절만.
fn readme_excerpt(text: &str) -> String {
    let mut outv = String::new();
    let mut p = false;
    for (i, line) in text.lines().enumerate() {
        if i == 0 {
            outv.push_str(line);
            outv.push_str("\n\n");
        } else if line.starts_with("## 설치") {
            p = true;
            outv.push_str(line);
            outv.push('\n');
        } else if line.starts_with("## ") {
            p = false;
        } else if p {
            outv.push_str(line);
            outv.push('\n');
        }
    }
    outv
}

/// 명령 입구(release).
pub fn main(args: &[String]) -> i32 {
    let o = match parse(args) {
        Ok(o) => o,
        Err(c) => return c,
    };
    match build(&o) {
        Ok(()) => 0,
        Err(c) => c,
    }
}

/// 판 · 대상 · 묶음을 알리고, 없는 도구 · 커밋 안 한 변경 · 태그를 알린다(없는 도구는 --dry-run 이 아니면 멈춤).
fn notices(o: &Opts, os: &str, arch: &str, tag: &str, archive: &str) -> Result<(), i32> {
    let target = o.target.as_str();
    let missing = missing_tools(target, os);
    let tgt = if target.is_empty() {
        String::new()
    } else {
        format!(" ({target})")
    };
    say(&format!(
        "판: {tag} · 대상: {os}-{arch}{tgt} · 묶음: dist/{archive}"
    ));
    if !missing.is_empty() {
        say("교차 빌드에 필요한 것이 없다(이 스크립트는 깔지 않는다):");
        for m in &missing {
            say(&format!("  - 없음: {m}"));
        }
        if !o.dry {
            return Err(die("위의 것을 깐 뒤 다시 돌린다"));
        }
    }
    if !out_of(&["git", "status", "--porcelain"])
        .1
        .trim()
        .is_empty()
    {
        say("- 참고: 작업 폴더에 커밋하지 않은 변경이 있다(묶음에 들어간다)");
    }
    if out_of(&[
        "git",
        "rev-parse",
        "-q",
        "--verify",
        &format!("refs/tags/{tag}"),
    ])
    .0 != 0
    {
        say(&format!(
            "- 참고: 태그 {tag} 가 아직 없다 — 올리기 전에 git tag {tag} 를 만든다"
        ));
    }
    Ok(())
}

fn build(o: &Opts) -> Result<(), i32> {
    let r = Runner::new(o.dry);
    let version = version_of(&r.root)
        .ok_or_else(|| die("Cargo.toml 의 [workspace.package] version 을 찾지 못했다"))?;
    let tag = format!("v{version}");
    let (os, arch) = os_arch(&o.target).map_err(|e| die(&e))?;
    let target = o.target.as_str();
    let name = format!("price-inha-{tag}-{os}-{arch}");
    let exe = if os == "windows" {
        "price-inha.exe"
    } else {
        "price-inha"
    };
    let tdir = std::env::var("CARGO_TARGET_DIR")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "target".to_string());
    let mut build = vec![
        "cargo",
        "build",
        "--release",
        "--locked",
        "-p",
        "price-inha",
    ];
    let bin = if target.is_empty() {
        format!("{tdir}/release/{exe}")
    } else {
        build.extend(["--target", target]);
        format!("{tdir}/{target}/release/{exe}")
    };
    let archive = if os == "windows" {
        format!("{name}.zip")
    } else {
        format!("{name}.tar.gz")
    };
    notices(o, &os, &arch, &tag, &archive)?;
    r.check(pre_check(&r, o.verified, &tag))?;
    r.check(r.run(&build, &[]))?;
    if !o.dry {
        check_binary(&r, &bin, target, &version)?;
    }
    package(
        &r,
        &Pack {
            name: &name,
            exe,
            bin: &bin,
            archive: &archive,
            os: &os,
            tag: &tag,
        },
    )?;
    say(&final_note(o.dry, &archive, &tag));
    Ok(())
}

/// 빌드한 실행 파일을 확인한다(이 컴퓨터 대상이면 판까지).
fn check_binary(r: &Runner, bin: &str, target: &str, version: &str) -> Result<(), i32> {
    let exe_path = r.root.join(bin);
    if target.is_empty() {
        let got = out_of(&[&exe_path.to_string_lossy(), "--version"])
            .1
            .trim()
            .to_string();
        if got != format!("price-inha {version}") {
            return Err(die(&format!("빌드한 실행 파일의 판이 다르다: {got}")));
        }
    } else if !exe_path.is_file() {
        return Err(die(&format!("빌드한 실행 파일이 없다: {bin}")));
    } else {
        say(
            "- 참고: 다른 대상의 실행 파일은 이 컴퓨터에서 돌려 보지 못한다 — 그 컴퓨터에서 price-inha --version 을 확인한다",
        );
    }
    Ok(())
}

struct Pack<'a> {
    name: &'a str,
    exe: &'a str,
    bin: &'a str,
    archive: &'a str,
    os: &'a str,
    tag: &'a str,
}

/// 임시 폴더에 묶음을 모으고 dist/ 에 묶음 · .sha256 · LATEST 를 쓴다.
fn package(r: &Runner, p: &Pack) -> Result<(), i32> {
    let stage_tmp = if r.dry {
        None
    } else {
        Some(tools::TempDir::new("price-inha-release"))
    };
    let stage: PathBuf = stage_tmp
        .as_ref()
        .map(|t| t.path.clone())
        .unwrap_or_else(|| PathBuf::from("<임시>"));
    let st = stage.to_string_lossy().replace('\\', "/");
    let (name, exe) = (p.name, p.exe);
    let dist = r.root.join("dist");
    r.native(&format!("mkdir -p dist {st}/{name}"), || {
        std::fs::create_dir_all(&dist)?;
        std::fs::create_dir_all(stage.join(name))
    })?;
    r.native(&format!("cp {} {st}/{name}/{exe}", p.bin), || {
        std::fs::copy(r.root.join(p.bin), stage.join(name).join(exe)).map(|_| ())
    })?;
    if r.root.join("LICENSE").is_file() {
        r.native(&format!("cp LICENSE {st}/{name}/LICENSE"), || {
            std::fs::copy(r.root.join("LICENSE"), stage.join(name).join("LICENSE")).map(|_| ())
        })?;
    }
    if r.dry {
        say(&format!(
            "[dry-run] README.md 의 제목과 '## 설치' 절을 {name}/README.md 로 뽑는다"
        ));
    } else {
        let text = std::fs::read_to_string(r.root.join("README.md")).unwrap_or_default();
        std::fs::write(stage.join(name).join("README.md"), readme_excerpt(&text)).map_err(|_| 1)?;
    }
    let archive = p.archive;
    if p.os == "windows" {
        if r.dry {
            say(&format!(
                "[dry-run] zip -qr dist/{archive} {name} ({name}/{exe})"
            ));
        } else {
            let _ = std::fs::remove_file(dist.join(archive));
            let dest = dist.join(archive).to_string_lossy().into_owned();
            r.check(tools::status_in(&stage, &["zip", "-qrX", &dest, name], &[]))?;
        }
    } else if r.dry {
        say(&format!(
            "[dry-run] tar -czf dist/{archive} -C <임시> {name}"
        ));
    } else {
        let env = [("COPYFILE_DISABLE", "1")];
        r.check(r.run(
            &["tar", "-czf", &format!("dist/{archive}"), "-C", &st, name],
            &env,
        ))?;
    }
    if r.dry {
        say(&format!(
            "[dry-run] dist/{archive}.sha256 · dist/LATEST({}) 를 쓴다",
            p.tag
        ));
    } else {
        let line = sha256_line(&dist.join(archive), archive).ok_or(1)?;
        std::fs::write(dist.join(format!("{archive}.sha256")), line).map_err(|_| 1)?;
        std::fs::write(dist.join("LATEST"), format!("{}\n", p.tag)).map_err(|_| 1)?;
    }
    Ok(())
}

fn final_note(dry: bool, archive: &str, tag: &str) -> String {
    let d = if dry {
        "(dry-run — 실제로는 만들지 않음)"
    } else {
        ""
    };
    format!(
        "
만들었다{d}:
  dist/{archive}
  dist/{archive}.sha256
  dist/LATEST

다른 대상(macOS arm64 · x86_64, Linux x86_64 · arm64)은 그 컴퓨터에서, 윈도는 --target x86_64-pc-windows-gnu 로 만들어 dist/ 를 모은다.
올리기는 이 스크립트가 하지 않는다. 사용자가 직접:
  git tag {tag} && git push origin {tag}
  gh release create {tag} dist/price-inha-{tag}-*.tar.gz dist/price-inha-{tag}-*.zip dist/price-inha-{tag}-*.sha256 dist/LATEST install.sh install.ps1 \\
    --title \"{tag}\" --notes \"설치(macOS · Linux): curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/YeongWon2/price-inha/main/install.sh | sh
설치(윈도 PowerShell): irm https://raw.githubusercontent.com/YeongWon2/price-inha/main/install.ps1 | iex\"
  (이미 있는 릴리스에 대상을 더할 때: gh release upload {tag} dist/{archive} dist/{archive}.sha256 --clobber)"
    )
}
