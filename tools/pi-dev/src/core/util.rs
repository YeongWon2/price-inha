//! 지문 · 시각 · 임시 폴더 · 파일 잠금 · 경로. 표준 라이브러리만 쓴다(PD5).

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

/// 여러 조각을 줄로 이은 sha256의 앞 20자(옛 `affected.digest`와 같은 모양).
#[must_use]
pub fn digest<S: AsRef<str>>(parts: &[S]) -> String {
    let joined: Vec<&str> = parts.iter().map(AsRef::as_ref).collect();
    let h = Sha256::digest(joined.join("\n").as_bytes());
    hex::encode(h)[..20].to_string()
}

/// 바이트의 sha256 전체(16진).
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// 폴더 아래 파일 크기의 합(바이트). 읽지 못한 곳은 0으로 센다. 링크는 따라가지 않는다.
#[must_use]
pub fn dir_bytes(dir: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    rd.flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_bytes(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
            _ => 0,
        })
        .sum()
}

/// 바이트를 사람이 읽는 글로(`1.2GB` · `340MB`).
#[must_use]
pub fn bytes(n: u64) -> String {
    const MB: u64 = 1 << 20;
    if n >= 1 << 30 {
        let tenths = n * 10 / (1 << 30);
        format!("{}.{}GB", tenths / 10, tenths % 10)
    } else {
        format!("{}MB", n / MB)
    }
}

/// 걸린 시간을 사람이 읽는 글로(`0.4초` · `12초` · `3분 05초`).
#[must_use]
pub fn took(d: std::time::Duration) -> String {
    let ms = d.as_millis();
    if ms < 10_000 {
        format!("{}.{}초", ms / 1000, ms % 1000 / 100)
    } else if ms < 60_000 {
        format!("{}초", ms / 1000)
    } else {
        format!("{}분 {:02}초", ms / 60_000, ms % 60_000 / 1000)
    }
}

/// 지금 시각(UTC) `YYYY-MM-DDTHH:MM:SS`.
#[must_use]
pub fn now_iso() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    iso_from_unix(i64::try_from(secs).unwrap_or(0))
}

/// 지금 유닉스 초.
#[must_use]
pub fn now_unix() -> i64 {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    i64::try_from(secs).unwrap_or(0)
}

/// 유닉스 초 → `YYYY-MM-DDTHH:MM:SS`(UTC).
#[must_use]
pub fn iso_from_unix(t: i64) -> String {
    let days = t.div_euclid(86_400);
    let rem = t.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// ISO 8601 시각(`2026-11-21T10:00:00Z`, `+09:00`, 소수 초 허용) → 유닉스 초.
#[must_use]
pub fn unix_from_iso(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let num = |a: usize, z: usize| s.get(a..z)?.parse::<i64>().ok();
    let (y, mo, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (h, mi, se) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    let mut rest = &s[19..];
    if let Some(r) = rest.strip_prefix('.') {
        rest = r.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    let offset = match rest {
        "" | "Z" | "z" => 0,
        r if r.len() >= 6 => {
            let sign = if r.starts_with('-') { -1 } else { 1 };
            let oh: i64 = r.get(1..3)?.parse().ok()?;
            let om: i64 = r.get(4..6)?.parse().ok()?;
            sign * (oh * 3600 + om * 60)
        }
        _ => return None,
    };
    Some(days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + se - offset)
}

// Howard Hinnant의 날짜 셈.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// 끝나면(실패 포함) 지워지는 임시 폴더(PD12).
#[derive(Debug)]
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(prefix: &str) -> Result<Self, String> {
        let base = std::env::temp_dir();
        for n in 0..1000u32 {
            let p = base.join(format!("{prefix}-{}-{}-{n}", std::process::id(), now_unix()));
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

/// 배타 잠금. 놓을 때 풀린다(PD21).
#[derive(Debug)]
pub struct Lock(File);

impl Lock {
    pub fn acquire(path: &Path) -> Result<Self, String> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        let f = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        f.lock().map_err(|e| format!("잠금 {}: {e}", path.display()))?;
        Ok(Self(f))
    }

    /// 기다리지 않고 잡아 본다. 다른 쪽이 쥐고 있으면 `Ok(None)`.
    pub fn try_acquire(path: &Path) -> Result<Option<Self>, String> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        let f = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        match f.try_lock() {
            Ok(()) => Ok(Some(Self(f))),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(e)) => Err(format!("잠금 {}: {e}", path.display())),
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// 경로를 `/`로(PD11).
#[must_use]
pub fn slash(p: &str) -> String {
    p.replace('\\', "/")
}

/// 루트 기준 상대 경로(`/`).
#[must_use]
pub fn rel(root: &Path, p: &Path) -> String {
    slash(&p.strip_prefix(root).unwrap_or(p).to_string_lossy())
}

/// "<해시>  <이름>\n" — sha256sum · shasum -a 256 과 같은 꼴.
pub fn sha256_line(path: &std::path::Path) -> Result<String, String> {
    let b = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let n = path.file_name().map_or_default(|s| s.to_string_lossy().into_owned());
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

#[cfg(test)]
mod tests {
    use super::{TempDir, bytes, digest, dir_bytes, iso_from_unix, took, unix_from_iso, write};

    #[test]
    fn folder_bytes_add_up_files() {
        let d = TempDir::new("pi-bytes").unwrap();
        write(&d.path().join("a.txt"), "12345").unwrap();
        write(&d.path().join("x").join("b.txt"), "123").unwrap();
        assert_eq!(dir_bytes(d.path()), 8);
        assert_eq!(dir_bytes(&d.path().join("없음")), 0);
        assert_eq!(bytes(340 << 20), "340MB");
        assert_eq!(bytes(3 << 29), "1.5GB");
    }
    use std::time::Duration;

    #[test]
    fn took_reads_well() {
        assert_eq!(took(Duration::from_millis(420)), "0.4초");
        assert_eq!(took(Duration::from_millis(9_950)), "9.9초");
        assert_eq!(took(Duration::from_secs(42)), "42초");
        assert_eq!(took(Duration::from_secs(185)), "3분 05초");
    }

    #[test]
    fn digest_is_20_hex() {
        assert_eq!(digest(&["a", "b"]).len(), 20);
        assert_eq!(digest(&["a", "b"]), digest(&["a".to_string(), "b".to_string()]));
    }

    #[test]
    fn iso_round_trip() {
        let t = unix_from_iso("2026-11-21T10:20:30Z");
        assert_eq!(t.map(iso_from_unix).as_deref(), Some("2026-11-21T10:20:30"));
        assert_eq!(unix_from_iso("2026-11-21T19:20:30+09:00"), t);
        assert_eq!(unix_from_iso("2026-11-21T10:20:30.123456Z"), t);
        assert_eq!(unix_from_iso("2000-02-29T00:00:00Z"), Some(951_782_400));
    }
}
