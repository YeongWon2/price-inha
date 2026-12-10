//! 옛 빌드 지우기: 검사(G2) 앞에서 빌드 폴더(`target/`)의 옛 빌드를 지운다.
//!
//! 빌드 열쇠(rustc 판 · `Cargo.lock` · 루트 `Cargo.toml` · `.cargo/config.toml`)가 지난 기록과 다르면 cargo는
//! 새 이름으로 다시 짓고 앞의 빌드는 다시 쓰이지 않는다 — cargo는 그것을 스스로 지우지 않으니 통째로 지운다.
//! 열쇠가 같으면 지우지 않는다: 같은 빌드를 다시 짓는 것은 검사를 느리게 할 뿐이다(위키 "같은 일을 두 번 하지 않는다").
//! 쌓이는 원인은 설정으로 끊는다 — 증분 캐시 끄기(`.cargo/config.toml`) · 디버그 정보 줄이기(루트 `Cargo.toml`).
//! 지우지 못한 파일(돌고 있는 프로그램이 잡은 것)은 남기고 알린다.

use std::path::{Path, PathBuf};

use crate::core::{Repo, util};

/// 빌드 열쇠를 남기는 자리(`.git/pi-dev/` 안).
const KEY_FILE: &str = "build.key";

/// 빌드 폴더(`CARGO_TARGET_DIR`가 있으면 그것).
#[must_use]
pub fn target_dir(repo: &Repo) -> PathBuf {
    match std::env::var("CARGO_TARGET_DIR").ok().filter(|s| !s.is_empty()) {
        Some(d) => {
            let p = PathBuf::from(d);
            if p.is_absolute() { p } else { repo.root.join(p) }
        }
        None => repo.root.join("target"),
    }
}

/// 지금의 빌드 열쇠: 이것이 바뀌면 cargo는 새 이름으로 다시 짓고, 앞의 빌드는 옛 빌드가 된다.
#[must_use]
pub fn build_key(root: &Path) -> String {
    let rustc = std::process::Command::new("rustc")
        .arg("-vV")
        .current_dir(root)
        .output()
        .map_or_default(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let file = |rel: &str| util::read(&root.join(rel)).unwrap_or_default();
    util::digest(&[
        rustc,
        no_versions(&file("Cargo.lock")),
        no_versions(&file("Cargo.toml")),
        file(".cargo/config.toml"),
    ])
}

/// `version = …` 줄을 뺀 글 — 판 올리기(릴리스마다)로는 전체를 지우지 않는다.
/// 바깥 의존의 판이 바뀌면 `Cargo.lock`의 checksum 줄이 바뀌어 열쇠도 바뀐다.
fn no_versions(s: &str) -> String {
    s.lines().filter(|l| !l.trim_start().starts_with("version =")).collect::<Vec<_>>().join("\n")
}

/// 검사 앞: 열쇠가 바뀌었으면 옛 빌드를 지우고 새 열쇠를 남긴다. 처음(기록 없음)이면 남기기만 한다.
pub fn before(repo: &Repo) {
    let key = build_key(&repo.root);
    if let Some(line) = stale(&repo.state(KEY_FILE), &target_dir(repo), &key) {
        println!("{line}");
    }
}

/// 열쇠 기록 `key_file`이 `key`와 다르면 `target`을 지운다. 알릴 줄을 돌려준다.
fn stale(key_file: &Path, target: &Path, key: &str) -> Option<String> {
    let old = util::read(key_file).ok().map(|s| s.trim().to_string());
    let line = match old {
        Some(o) if o != key && target.exists() => Some(wipe(target)),
        _ => None,
    };
    let _ = util::write(key_file, key);
    line
}

/// `target`을 지우고 한 줄로 알린다. 다 못 지우면 남은 크기를 밝힌다.
fn wipe(target: &Path) -> String {
    let why = "빌드 설정(rustc 판 · Cargo.lock · Cargo.toml · .cargo/config.toml)이 바뀌어";
    let n = util::dir_bytes(target);
    let _ = std::fs::remove_dir_all(target);
    let left = util::dir_bytes(target);
    let name = target.file_name().map_or_else(|| target.display().to_string(), |s| s.to_string_lossy().into_owned());
    if left == 0 {
        format!("- 옛 빌드 지움: {why} {name}/ {}를 지웠다(다음 빌드는 처음부터)", util::bytes(n))
    } else {
        format!(
            "- 옛 빌드 일부만 지움: {why} {name}/ {} 중 {}가 남았다(쓰는 중인 파일) — 다음 열쇠가 바뀔 때 다시 본다",
            util::bytes(n),
            util::bytes(left)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{no_versions, stale};
    use crate::core::util::{TempDir, write};

    #[test]
    fn version_bump_keeps_key() {
        let a = "[[package]]\nname = \"pi-ai\"\nversion = \"0.1.5\"\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.1\"\nchecksum = \"aa\"\n";
        let b = a.replace("0.1.5", "0.1.6");
        assert_eq!(no_versions(a), no_versions(&b));
        let c = a.replace("checksum = \"aa\"", "checksum = \"bb\"");
        assert_ne!(no_versions(a), no_versions(&c));
    }

    #[test]
    fn changed_key_wipes_old_build() {
        let d = TempDir::new("pi-sweep-key").unwrap();
        let key = d.path().join("build.key");
        let target = d.path().join("target");
        write(&target.join("debug/old.exe"), "x").unwrap();
        // 처음: 기록만 남기고 지우지 않는다.
        assert_eq!(stale(&key, &target, "a"), None);
        assert!(target.exists());
        // 같은 열쇠: 그대로(같은 빌드를 다시 짓지 않게).
        assert_eq!(stale(&key, &target, "a"), None);
        assert!(target.exists());
        // 바뀐 열쇠: 지우고 새 열쇠를 남긴다.
        let line = stale(&key, &target, "b").unwrap();
        assert!(line.starts_with("- 옛 빌드 지움"), "{line}");
        assert!(!target.exists());
        assert_eq!(std::fs::read_to_string(&key).unwrap(), "b");
    }
}
