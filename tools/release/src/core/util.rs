//! 지문 · 임시 폴더 · 파일 읽기 쓰기.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// 바이트의 sha256 전체(16진).
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// 끝나면(실패 포함) 지워지는 임시 폴더.
#[derive(Debug)]
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(prefix: &str) -> Result<Self, String> {
        let base = std::env::temp_dir();
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        for n in 0..1000u32 {
            let p = base.join(format!("{prefix}-{}-{t}-{n}", std::process::id()));
            if std::fs::create_dir(&p).is_ok() {
                return Ok(Self(p));
            }
        }
        Err(format!("임시 폴더를 만들 수 없음: {}", base.display()))
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// "<해시>  <이름>\n" — sha256sum · shasum -a 256 과 같은 꼴.
pub fn sha256_line(path: &Path) -> Result<String, String> {
    let b = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let n = path
        .file_name()
        .map_or_default(|s| s.to_string_lossy().into_owned());
    Ok(format!("{}  {n}\n", sha256_hex(&b)))
}

/// 파일을 글로 읽는다(없으면 오류 글).
pub fn read(p: &Path) -> Result<String, String> {
    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}

/// 파일을 쓴다(폴더를 만들고, 임시 파일에 쓴 뒤 바꿔 넣는다).
pub fn write(p: &Path, s: &str) -> Result<(), String> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let tmp = p.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, s).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, p).map_err(|e| format!("{}: {e}", p.display()))
}
