//! 릴리스(`cargo xtask release` · `release-all`) · 야간 · 설치 시험 입구 — 옛 test-install.sh 17~18 과 같은 것을 가짜 저장소에서.
//! --dry-run 만 돌린다(빌드 · 태그 · push · 올리기 없음).

use std::path::Path;
use std::process::Command;

struct Fx {
    dir: tempfile::TempDir,
}

struct Out {
    code: i32,
    out: String,
    err: String,
}

impl Fx {
    fn new() -> Fx {
        let fx = Fx {
            dir: tempfile::tempdir().unwrap(),
        };
        fx.write("Cargo.toml", "[workspace]\nmembers = []\n\n[workspace.package]\nedition = \"2024\"\nversion = \"0.9.8\"\n\n[x]\nversion = \"1\"\n");
        fx.write("README.md", "# 가격인하\n\n## 설치\n\n깐다.\n\n## 그 밖\n");
        fx.write("install.sh", "#!/bin/sh\n");
        fx.write("install.ps1", "# ps\n");
        fx.git(&["init", "-q", "-b", "main"]);
        fx.git(&["add", "-A"]);
        fx.git(&["commit", "-qm", "feat: 처음"]);
        fx
    }

    fn write(&self, rel: &str, text: &str) {
        std::fs::write(self.dir.path().join(rel), text).unwrap();
    }

    fn git(&self, args: &[&str]) -> String {
        let o = Command::new("git")
            .args(args)
            .current_dir(self.dir.path())
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@e")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@e")
            .output()
            .unwrap();
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    }

    fn x(&self, args: &[&str]) -> Out {
        let o = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(args)
            .current_dir(self.dir.path())
            .env("XTASK_ROOT", self.dir.path())
            .env_remove("XTASK_LEGACY_SUB")
            .output()
            .unwrap();
        Out {
            code: o.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"),
            err: String::from_utf8_lossy(&o.stderr).replace("\r\n", "\n"),
        }
    }

    fn has(&self, rel: &str) -> bool {
        Path::new(&self.dir.path().join(rel)).exists()
    }
}

#[test]
fn release_는_모르는_대상과_선택을_거절한다() {
    let fx = Fx::new();
    let o = fx.x(&["release", "--target", "sparc-unknown-none", "--dry-run"]);
    assert!(
        o.code == 1 && o.err.contains("release: 모르는 대상: sparc-unknown-none"),
        "{}",
        o.err
    );
    let o = fx.x(&["release", "--target"]);
    assert!(o.code == 2 && o.err.contains("--target 에는 값이 필요하다"));
    let o = fx.x(&["release", "--bogus"]);
    assert!(o.code == 2 && o.err.contains("모르는 선택: --bogus"));
}

#[test]
fn release_dry_run_은_zip_계획과_올리기_안내만_보인다() {
    let fx = Fx::new();
    let o = fx.x(&["release", "--target", "x86_64-pc-windows-gnu", "--dry-run"]);
    assert_eq!(o.code, 0, "{}", o.err);
    for want in [
        "판: v0.9.8 · 대상: windows-x86_64 (x86_64-pc-windows-gnu) · 묶음: dist/price-inha-v0.9.8-windows-x86_64.zip",
        "- 릴리스 앞 검사: 직전 릴리스 태그가 없어 전체(캐시 없이)",
        "[dry-run] cargo xtask verify --full --no-cache",
        "[dry-run] cargo build --release --locked -p price-inha --target x86_64-pc-windows-gnu",
        "[dry-run] cp target/x86_64-pc-windows-gnu/release/price-inha.exe <임시>/price-inha-v0.9.8-windows-x86_64/price-inha.exe",
        "[dry-run] zip -qr dist/price-inha-v0.9.8-windows-x86_64.zip",
        "- 참고: 태그 v0.9.8 가 아직 없다",
        "gh release create v0.9.8",
        "install.ps1",
    ] {
        assert!(o.out.contains(want), "{want}\n{}", o.out);
    }
    assert!(!fx.has("dist"));
    fx.git(&["tag", "v0.9.7"]);
    fx.write("a.txt", "x");
    fx.git(&["add", "-A"]);
    fx.git(&["commit", "-qm", "fix: 둘"]);
    let o = fx.x(&["release", "--target=aarch64-apple-darwin", "--dry-run"]);
    assert!(
        o.out
            .contains("[dry-run] cargo xtask verify --affected --base v0.9.7 --no-cache"),
        "{}",
        o.out
    );
    assert!(o.out.contains("[dry-run] tar -czf dist/price-inha-v0.9.8-macos-arm64.tar.gz -C <임시> price-inha-v0.9.8-macos-arm64"));
}

#[test]
fn release_all_dry_run_은_여섯_단계만_보이고_아무것도_바꾸지_않는다() {
    let fx = Fx::new();
    fx.git(&["tag", "v0.9.7"]);
    let head = fx.git(&["rev-parse", "HEAD"]);
    let cargo = std::fs::read_to_string(fx.dir.path().join("Cargo.toml")).unwrap();
    let o = fx.x(&["release-all", "0.9.9", "--dry-run"]);
    assert_eq!(o.code, 0, "{}", o.err);
    for want in [
        "\n── 1. 확인\n",
        "[dry-run] git fetch -q origin main",
        "판: v0.9.9 · 직전: v0.9.7 · 대상: macos-arm64 x86_64-apple-darwin x86_64-pc-windows-gnu x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu",
        "[dry-run] Cargo.toml version 0.9.8 → 0.9.9 · Cargo.lock · 커밋 · push",
        "[dry-run] cargo xtask verify --affected --base v0.9.7 --no-cache",
        "── 4. 다섯 대상 빌드",
        "[dry-run] cargo xtask release --verified\n",
        "RUSTUP_TOOLCHAIN=",
        "cargo xtask release --verified --target aarch64-unknown-linux-gnu",
        "    ## v0.9.7 뒤로 바뀐 것",
        "[dry-run] git tag v0.9.9",
        "[dry-run] gh release create v0.9.9 -R YeongWon2/price-inha dist/price-inha-v0.9.9-* dist/LATEST install.sh install.ps1",
        "── 6. 공개 주소로 받아 확인",
    ] {
        assert!(o.out.contains(want), "{want}\n{}", o.out);
    }
    assert_eq!(fx.git(&["rev-parse", "HEAD"]), head);
    assert!(fx.git(&["tag", "--list", "v0.9.9"]).is_empty());
    assert_eq!(
        std::fs::read_to_string(fx.dir.path().join("Cargo.toml")).unwrap(),
        cargo
    );
}

#[test]
fn release_all_은_틀린_판과_작은_판을_거절한다() {
    let fx = Fx::new();
    let o = fx.x(&["release-all", "1.2", "--dry-run"]);
    assert!(
        o.code == 1
            && o.err
                .contains("release-all: 판은 숫자.숫자.숫자 (예: 0.1.2)")
    );
    let o = fx.x(&["release-all", "--x"]);
    assert!(o.code == 2 && o.err.contains("모르는 선택: --x"));
    fx.git(&["tag", "v0.9.7"]);
    let o = fx.x(&["release-all", "0.9.7", "--dry-run"]);
    assert!(
        o.code == 1
            && o.err
                .contains("새 판 v0.9.7 이 직전 정식 태그 v0.9.7 보다 커야 한다"),
        "{}",
        o.err
    );
}

#[test]
fn 야간과_설치_시험의_입구() {
    let fx = Fx::new();
    let o = fx.x(&["nightly"]);
    assert!(o.code == 2 && o.out.contains("cargo xtask nightly audit"));
    let o = fx.x(&["nightly", "stress"]);
    assert!(o.code == 1 && o.err.contains("몇 번 돌릴지 준다"));
    std::fs::remove_file(fx.dir.path().join("install.sh")).unwrap();
    let o = fx.x(&["test-install"]);
    assert!(o.code == 1 && o.out.contains("✗ install.sh 가 없다"));
}
