//! 발행 시각 받기: crates.io · npm 레지스트리(`curl`), 캐시(`.pipeline/supply-cache.json`), 가짜 표(자체 시험).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::Value;

use super::lock::Pkg;

/// 일반 이름만 둔다(개인 정보 금지).
const UA: &str = "price-inha-supply-check";
/// 동시 요청 4개 이하.
const WORKERS: usize = 4;
/// 요청마다 쉬는 시간 — 레지스트리에 부담을 주지 않는다.
const PAUSE: Duration = Duration::from_millis(250);

/// 발행 시각 표. 발행 시각은 바뀌지 않으므로 캐시는 지우지 않는다.
pub struct Times {
    fixture: Option<Value>,
    cache_path: PathBuf,
    cache: Mutex<BTreeMap<String, String>>,
}

/// 파이썬 `urllib.parse.quote(s, safe)`.
pub fn quote(s: &str, safe: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        let c = b as char;
        if b.is_ascii_alphanumeric() || "_.-~".contains(c) || (b.is_ascii() && safe.contains(c)) {
            out.push(c);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// 파이썬 `json.dumps(…, ensure_ascii=True)` 의 글자 꼴.
pub fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{u:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 파이썬 `json.dumps(d, sort_keys=True, indent=0) + "\n"` 와 같은 글.
pub fn dump_cache(map: &BTreeMap<String, String>) -> String {
    if map.is_empty() {
        return "{}\n".to_string();
    }
    let items: Vec<String> = map
        .iter()
        .map(|(k, v)| format!("{}: {}", json_str(k), json_str(v)))
        .collect();
    format!("{{\n{}\n}}\n", items.join(",\n"))
}

/// 레지스트리에서 JSON 하나를 받는다(`curl`). 받지 못하면 `None`.
fn get_json(url: &str) -> Option<Value> {
    let out = Command::new("curl")
        .args([
            "-q",
            "-sS",
            "-L",
            "--fail",
            "--connect-timeout",
            "30",
            "--speed-limit",
            "1",
            "--speed-time",
            "30",
        ])
        .args([
            "-H",
            &format!("User-Agent: {UA}"),
            "-H",
            "Accept: application/json",
            url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    serde_json::from_slice(&out.stdout).ok()
}

/// 발행 시각(ISO 글자). 받지 못하면 `None`.
fn fetch(kind: &str, name: &str, ver: &str) -> Option<String> {
    std::thread::sleep(PAUSE);
    let at = if kind == "cargo" {
        let d = get_json(&format!(
            "https://crates.io/api/v1/crates/{}/{}",
            quote(name, "/"),
            quote(ver, "/")
        ))?;
        d.get("version")?.get("created_at")?.clone()
    } else {
        let d = get_json(&format!("https://registry.npmjs.org/{}", quote(name, "@")))?;
        d.get("time")?.get(ver)?.clone()
    };
    at.as_str().map(str::to_string)
}

impl Times {
    /// 가짜 표가 있으면 그것만 본다. 없으면 `root/.pipeline/supply-cache.json` 캐시를 읽는다.
    pub fn new(root: &Path, fixture: Option<Value>) -> Self {
        let cache_path = root.join(".pipeline/supply-cache.json");
        let mut cache = BTreeMap::new();
        if fixture.is_none() {
            let parsed = std::fs::read(&cache_path)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
            if let Some(Value::Object(o)) = parsed {
                for (k, v) in o {
                    if let Value::String(s) = v {
                        cache.insert(k, s);
                    }
                }
            }
        }
        Times {
            fixture,
            cache_path,
            cache: Mutex::new(cache),
        }
    }

    /// 패키지 하나의 발행 시각.
    pub fn get(&self, pkg: &Pkg) -> Option<String> {
        let (kind, name, ver) = pkg;
        if let Some(f) = &self.fixture {
            return f
                .get(kind)?
                .get(format!("{name}@{ver}"))?
                .as_str()
                .map(str::to_string);
        }
        let key = format!("{kind}:{name}@{ver}");
        if let Some(t) = self.cache.lock().ok()?.get(&key) {
            return Some(t.clone());
        }
        let t = fetch(kind, name, ver)?;
        if let Ok(mut c) = self.cache.lock() {
            c.insert(key, t.clone());
        }
        Some(t)
    }

    /// 여럿을 동시에(4개 이하) 받는다. 결과는 받은 순서가 아니라 `order` 순서다.
    pub fn get_all(&self, order: &[Pkg]) -> Vec<Option<String>> {
        let next = AtomicUsize::new(0);
        let slots: Vec<Mutex<Option<String>>> = order.iter().map(|_| Mutex::new(None)).collect();
        std::thread::scope(|s| {
            for _ in 0..WORKERS.min(order.len()) {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::SeqCst);
                        let Some(pkg) = order.get(i) else { break };
                        let got = self.get(pkg);
                        if let Ok(mut slot) = slots[i].lock() {
                            *slot = got;
                        }
                    }
                });
            }
        });
        slots
            .into_iter()
            .map(|m| m.into_inner().ok().flatten())
            .collect()
    }

    /// 캐시를 적는다(가짜 표일 때는 적지 않는다).
    pub fn save(&self) -> Result<(), String> {
        if self.fixture.is_some() {
            return Ok(());
        }
        let map = self.cache.lock().map_err(|e| e.to_string())?.clone();
        if let Some(dir) = self.cache_path.parent()
            && !dir.is_dir()
        {
            std::fs::create_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::write(&self.cache_path, dump_cache(&map))
            .map_err(|e| format!("{}: {e}", self.cache_path.display()))
    }
}
