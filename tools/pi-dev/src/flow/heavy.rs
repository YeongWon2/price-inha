//! 무거운 검사(G2 `verify`)는 저장소에서 한 번에 하나만 돈다 · 시작할 때 지난번 걸린 시간을 알린다
//! (2026-12-07 결정 18 · 19, QMIT 설계 43 "한 번에 하나" · 07 "시작 안내").
//!
//! 여러 세션이 함께 돌리면 같은 CPU를 다퉈 모두 느려지고 시간에 민감한 시험이 흔들린다(결정 7).
//! 잠금과 걸린 시간 기록은 git 공용 폴더(`<git-common-dir>/pi-dev/`)에 두어 모든 worktree가 함께 쓴다.
//! 잠금은 프로세스가 끝나면 OS가 푼다(강제 종료돼도 남지 않는다). 잠글 수 없으면 잠그지 않고 돈다.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::core::{Repo, git, util};

/// 지난번이 이보다 오래 걸렸으면 시작할 때 알린다. 짧은 검사는 조용하다.
pub const NOTICE_AFTER_SECS: u64 = 30;
const LOCK: &str = "gate.lock";
const TIMES: &str = "gate-times.json";

/// 잠금 · 기록 자리: git 공용 폴더의 `pi-dev/`(worktree끼리 함께 쓴다). git이 없으면 실행기 기록 자리.
#[must_use]
pub fn shared_dir(repo: &Repo) -> PathBuf {
    let common = git::out(&repo.root, &["rev-parse", "--git-common-dir"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let dir = match common {
        Some(c) => repo.root.join(c).join("pi-dev"),
        None => repo.state(""),
    };
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// 시작 안내 글(필요 없으면 `None`).
#[must_use]
pub fn notice(label: &str, prev_secs: Option<u64>) -> Option<String> {
    let s = prev_secs.filter(|s| *s >= NOTICE_AFTER_SECS)?;
    Some(format!("{label} 시작 — 지난번 이 검사는 약 {} 걸렸다", util::took(Duration::from_secs(s))))
}

fn times(dir: &Path) -> BTreeMap<String, u64> {
    util::read(&dir.join(TIMES)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// 지난번 걸린 시간(초).
#[must_use]
pub fn last_secs(dir: &Path, key: &str) -> Option<u64> {
    times(dir).get(key).copied()
}

/// 걸린 시간을 남긴다(다음 안내에만 쓰고 판정에 쓰지 않는다). 못 쓰면 조용히 넘어간다.
pub fn record(dir: &Path, key: &str, took: Duration) {
    let mut t = times(dir);
    t.insert(key.to_string(), took.as_secs());
    if let Ok(s) = serde_json::to_string_pretty(&t) {
        let _ = util::write(&dir.join(TIMES), &s);
    }
}

/// 잠금을 쥔 동안 살아 있다. `finish`가 걸린 시간을 남긴다.
pub struct Turn {
    _lock: Option<util::Lock>,
    dir: PathBuf,
    key: String,
    t0: Instant,
}

/// 차례를 기다려 잠그고, 지난번이 오래 걸렸으면 한 줄로 알린다.
#[must_use]
pub fn begin(repo: &Repo, key: &str, label: &str) -> Turn {
    let dir = shared_dir(repo);
    let path = dir.join(LOCK);
    let lock = match util::Lock::try_acquire(&path) {
        Ok(Some(l)) => Some(l),
        Ok(None) => {
            println!("다른 검사가 이 저장소에서 돌고 있다 — 끝나기를 기다린다(무거운 검사는 한 번에 하나)");
            util::Lock::acquire(&path).ok()
        }
        Err(_) => None, // 잠글 수 없는 환경이면 잠그지 않고 돈다
    };
    if let Some(m) = notice(label, last_secs(&dir, key)) {
        println!("{m}");
    }
    Turn { _lock: lock, dir, key: key.to_string(), t0: Instant::now() }
}

impl Turn {
    pub fn finish(self) {
        record(&self.dir, &self.key, self.t0.elapsed());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::util::{Lock, TempDir};

    #[test]
    fn notice_only_after_slow_run() {
        assert!(notice("검사(영향 범위)", None).is_none());
        assert!(notice("검사(영향 범위)", Some(NOTICE_AFTER_SECS - 1)).is_none());
        let m = notice("검사(영향 범위)", Some(95)).expect("30초를 넘었으면 알린다");
        assert!(m.contains("검사(영향 범위)") && m.contains("지난번") && m.contains("1분 35초"), "{m}");
    }

    #[test]
    fn times_round_trip_per_key() {
        let d = TempDir::new("pi-heavy").unwrap();
        assert_eq!(last_secs(d.path(), "affected"), None);
        record(d.path(), "affected", Duration::from_secs(42));
        record(d.path(), "full", Duration::from_secs(700));
        assert_eq!(last_secs(d.path(), "affected"), Some(42));
        assert_eq!(last_secs(d.path(), "full"), Some(700));
        record(d.path(), "affected", Duration::from_secs(7));
        assert_eq!(last_secs(d.path(), "affected"), Some(7));
    }

    #[test]
    fn broken_times_file_is_no_record() {
        let d = TempDir::new("pi-heavy").unwrap();
        util::write(&d.path().join(TIMES), "{깨짐").unwrap();
        assert_eq!(last_secs(d.path(), "affected"), None);
        record(d.path(), "affected", Duration::from_secs(3));
        assert_eq!(last_secs(d.path(), "affected"), Some(3));
    }

    #[test]
    fn second_holder_sees_busy_until_released() {
        let d = TempDir::new("pi-heavy").unwrap();
        let p = d.path().join(LOCK);
        let first = Lock::acquire(&p).unwrap();
        assert!(Lock::try_acquire(&p).unwrap().is_none(), "쥔 잠금은 다시 잡히지 않는다");
        drop(first);
        assert!(Lock::try_acquire(&p).unwrap().is_some(), "놓으면 잡힌다");
    }

    #[test]
    fn shared_dir_is_git_common_dir() {
        let d = TempDir::new("pi-heavy").unwrap();
        assert!(git::run(d.path(), &["init", "-q"]).ok());
        let got = shared_dir(&Repo::at(d.path()));
        assert_eq!(got.canonicalize().unwrap(), d.path().join(".git").join("pi-dev").canonicalize().unwrap());
    }
}
