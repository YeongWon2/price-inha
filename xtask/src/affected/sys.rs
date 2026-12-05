//! 바깥 프로그램(git · 도구 판)과 지문. 옛 affected.py 의 `git` · `work_tree` · `path_ids` · `tool` · `digest`.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};

/// 한 번 계산하는 동안의 상태: 저장소 뿌리, 경로 id · 도구 판 캐시, 캐시를 보지 않는지.
pub struct Ctx {
    /// 저장소 뿌리.
    pub root: PathBuf,
    /// 참이면 통과 기록(캐시)을 보지 않는다(`--no-cache`).
    pub no_cache: bool,
    ids: HashMap<(String, String), String>,
    dirs: HashSet<(String, String)>,
    tools: HashMap<Vec<String>, String>,
}

/// 파이썬의 글 모드처럼 줄 끝을 LF 로 맞춘 글(UTF-8, 깨진 것은 바꿈 글자).
pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

/// 글들을 줄바꿈으로 이어 SHA-256 을 낸 16진의 앞 20자.
pub fn digest(parts: &[String]) -> String {
    let hex = hex::encode(Sha256::digest(parts.join("\n").as_bytes()));
    hex.chars().take(20).collect()
}

impl Ctx {
    /// 뿌리에서 새로 시작한다.
    pub fn new(root: &Path) -> Ctx {
        Ctx {
            root: root.to_path_buf(),
            no_cache: false,
            ids: HashMap::new(),
            dirs: HashSet::new(),
            tools: HashMap::new(),
        }
    }

    /// git 을 뿌리에서 돌려 (끝 코드, 표준 출력). 띄우지 못하면 (127, "").
    pub fn git(&self, args: &[&str]) -> (i32, String) {
        self.git_env(args, &[])
    }

    /// 환경 변수를 더해 git 을 돌린다.
    pub fn git_env(&self, args: &[&str], env: &[(&str, OsString)]) -> (i32, String) {
        let mut cmd = Command::new("git");
        cmd.args(args).current_dir(&self.root).stdin(Stdio::null());
        for (k, v) in env {
            cmd.env(k, v);
        }
        match cmd.output() {
            Ok(o) => (o.status.code().unwrap_or(1), text(&o.stdout)),
            Err(_) => (127, String::new()),
        }
    }

    /// `ref` 가 커밋인지.
    pub fn ok_commit(&self, r: &str) -> bool {
        self.git(&["rev-parse", "-q", "--verify", &format!("{r}^{{commit}}")])
            .0
            == 0
    }

    /// 작업 트리(커밋 안 된 것 · 새 파일 포함, .gitignore 밖)를 git 트리로 적는다. 진짜 색인은 건드리지 않는다.
    pub fn work_tree(&self) -> String {
        let (_, idx) = self.git(&["rev-parse", "--git-path", "index"]);
        let real = PathBuf::from(idx.trim());
        let real = if real.is_absolute() {
            real
        } else {
            self.root.join(real)
        };
        let Some(dir) = temp_dir() else {
            return String::new();
        };
        let tmp = dir.join("index");
        let exists = real.exists();
        if exists && std::fs::copy(&real, &tmp).is_err() {
            let _ = std::fs::remove_dir_all(&dir);
            return String::new();
        }
        let env = [("GIT_INDEX_FILE", tmp.clone().into_os_string())];
        if !exists {
            self.git_env(&["read-tree", "HEAD"], &env);
        }
        self.git_env(&["add", "-A", "--", "."], &env);
        let (code, tree) = self.git_env(&["write-tree"], &env);
        let _ = std::fs::remove_dir_all(&dir);
        if code == 0 {
            tree.trim().to_string()
        } else {
            String::new()
        }
    }

    fn prefetch(&mut self, tree: &str, parent: &str) {
        let spec = format!("{parent}/");
        let mut args = vec!["ls-tree", "-z", tree];
        if !parent.is_empty() {
            args.push(&spec);
        }
        let (_, out) = self.git(&args);
        for ent in out.split('\0') {
            if let Some((meta, name)) = ent.split_once('\t')
                && let Some(id) = meta.split_whitespace().nth(2)
            {
                self.ids
                    .insert((tree.to_string(), name.to_string()), id.to_string());
            }
        }
        self.dirs.insert((tree.to_string(), parent.to_string()));
    }

    /// 트리 안 경로마다 `경로=객체 id`(없으면 '-'). 같은 폴더의 것은 ls-tree 한 번으로 읽는다.
    pub fn path_ids(&mut self, tree: &str, paths: &[String]) -> Vec<String> {
        let mut out = Vec::new();
        for p in paths {
            let parent = p.rsplit_once('/').map_or("", |(a, _)| a);
            if !self.dirs.contains(&(tree.to_string(), parent.to_string())) {
                self.prefetch(tree, parent);
            }
            let id = self
                .ids
                .get(&(tree.to_string(), p.clone()))
                .map_or("-", String::as_str);
            out.push(format!("{p}={id}"));
        }
        out
    }

    /// 도구 판(지문에 넣는다). 띄우지 못하면 '-'.
    pub fn tool(&mut self, cmd: &[&str]) -> String {
        let key: Vec<String> = cmd.iter().map(|s| s.to_string()).collect();
        if let Some(v) = self.tools.get(&key) {
            return v.clone();
        }
        let Some((prog, rest)) = cmd.split_first() else {
            return "-".to_string();
        };
        let got = Command::new(prog)
            .args(rest)
            .current_dir(&self.root)
            .stdin(Stdio::null())
            .output();
        let v = match got {
            Ok(o) => text(&o.stdout).trim().to_string(),
            Err(_) => "-".to_string(),
        };
        self.tools.insert(key, v.clone());
        v
    }

    /// 작업 트리에서 그 경로들(과 규칙 파일)의 지문.
    pub fn tree_fp(&mut self, paths: &[String]) -> String {
        let tree = self.work_tree();
        let mut parts = self.path_ids(&tree, paths);
        parts.extend(self.path_ids(&tree, &super::rule_inputs()));
        digest(&parts)
    }

    /// 지금 이 컴퓨터 시각 `YYYY-MM-DDTHH:MM:SS`(옛 `time.strftime`, 지역 시각).
    /// 표준 라이브러리에 지역 시간대가 없어 git 이 아는 시각 · 시간대를 빌린다. 못 읽으면 UTC.
    pub fn local_now(&self) -> String {
        let mut cmd = Command::new("git");
        cmd.args([
            "-c",
            "user.name=x",
            "-c",
            "user.email=x@x",
            "var",
            "GIT_COMMITTER_IDENT",
        ])
        .current_dir(&self.root)
        .env_remove("GIT_COMMITTER_DATE")
        .stdin(Stdio::null());
        let ident = cmd.output().map(|o| text(&o.stdout)).unwrap_or_default();
        let mut it = ident.split_whitespace().rev();
        let tz = it.next().unwrap_or("");
        let secs = it.next().and_then(|s| s.parse::<i64>().ok());
        let (secs, off) = match (secs, parse_tz(tz)) {
            (Some(s), Some(o)) => (s, o),
            _ => (unix_now(), 0),
        };
        civil(secs + off)
    }
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

fn parse_tz(tz: &str) -> Option<i64> {
    let (sign, rest) = match tz.as_bytes().first()? {
        b'+' => (1, &tz[1..]),
        b'-' => (-1, &tz[1..]),
        _ => return None,
    };
    if rest.len() != 4 {
        return None;
    }
    let h: i64 = rest[..2].parse().ok()?;
    let m: i64 = rest[2..].parse().ok()?;
    Some(sign * (h * 3600 + m * 60))
}

/// 1970 기준 초 → `YYYY-MM-DDTHH:MM:SS`.
fn civil(t: i64) -> String {
    let days = t.div_euclid(86_400);
    let sod = t.rem_euclid(86_400);
    // Howard Hinnant 의 날짜 셈.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}",
        sod / 3600,
        sod % 3600 / 60,
        sod % 60
    )
}

static SEQ: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> Option<PathBuf> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("xtask-affected-{}-{nanos}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

#[cfg(test)]
mod tests {
    use super::{civil, digest, parse_tz};

    #[test]
    fn civil_dates() {
        assert_eq!(civil(0), "1970-01-01T00:00:00");
        assert_eq!(civil(951_782_400), "2000-02-29T00:00:00");
        assert_eq!(civil(1_764_979_199), "2025-12-05T23:59:59");
    }

    #[test]
    fn tz_offsets() {
        assert_eq!(parse_tz("+0900"), Some(32_400));
        assert_eq!(parse_tz("-0130"), Some(-5_400));
        assert_eq!(parse_tz("x"), None);
    }

    #[test]
    fn digest_is_sha256_prefix() {
        // sha256("a\nb") = 앞 20자
        assert_eq!(digest(&["a".into(), "b".into()]).len(), 20);
        assert_eq!(digest(&[]), "e3b0c44298fc1c149afb");
    }
}
