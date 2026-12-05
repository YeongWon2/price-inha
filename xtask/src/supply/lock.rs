//! 잠금 파일(`Cargo.lock` · `crates/*/web/package-lock.json`)에서 레지스트리 패키지(종류, 이름, 판)를 읽는다.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;

/// (종류 `cargo`/`npm`, 이름, 판). 순서는 파이썬 튜플 정렬과 같다.
pub type Pkg = (String, String, String);

const CRATES_IO: [&str; 2] = [
    "registry+https://github.com/rust-lang/crates.io-index",
    "sparse+https://index.crates.io/",
];
const NPM_REGISTRY: &str = "https://registry.npmjs.org/";

/// 읽지 못한 까닭.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockError {
    /// 기준 판(커밋) 자체가 없다.
    NoRef(String),
    /// 파일을 읽거나 풀지 못했다.
    Broken(String),
}

fn git(root: &Path, args: &[&str]) -> Option<(bool, Vec<u8>)> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    Some((out.status.success(), out.stdout))
}

/// 그 커밋의 파일 내용. 파일이 없으면 `None`, 기준 자체가 없으면 `NoRef`.
fn git_show(root: &Path, r: &str, rel: &str) -> Result<Option<String>, LockError> {
    if let Some((true, out)) = git(root, &["show", &format!("{r}:{rel}")]) {
        return Ok(Some(String::from_utf8_lossy(&out).replace("\r\n", "\n")));
    }
    match git(
        root,
        &["rev-parse", "-q", "--verify", &format!("{r}^{{commit}}")],
    ) {
        Some((true, _)) => Ok(None),
        _ => Err(LockError::NoRef(r.to_string())),
    }
}

fn read(root: &Path, r: Option<&str>, rel: &str) -> Result<Option<String>, LockError> {
    match r {
        Some(r) => git_show(root, r, rel),
        None => {
            let p = root.join(rel);
            if !p.exists() {
                return Ok(None);
            }
            let bytes = std::fs::read(&p).map_err(|e| LockError::Broken(format!("{rel}: {e}")))?;
            let text =
                String::from_utf8(bytes).map_err(|e| LockError::Broken(format!("{rel}: {e}")))?;
            Ok(Some(text.replace("\r\n", "\n")))
        }
    }
}

/// 볼 `package-lock.json` 들(뿌리에서 본 상대 경로, 정렬).
fn npm_locks(root: &Path, r: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = match r {
        None => std::fs::read_dir(root.join("crates"))
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.path().join("web/package-lock.json").exists())
                    .map(|e| {
                        format!(
                            "crates/{}/web/package-lock.json",
                            e.file_name().to_string_lossy()
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
        Some(r) => {
            let text = git(root, &["ls-tree", "-r", "--name-only", r, "--", "crates"])
                .map(|(_, o)| String::from_utf8_lossy(&o).into_owned())
                .unwrap_or_default();
            text.lines()
                .filter(|f| f.ends_with("/web/package-lock.json") && f.matches('/').count() == 3)
                .map(str::to_string)
                .collect()
        }
    };
    out.sort();
    out
}

fn cargo_pkgs(text: &str) -> Result<BTreeSet<Pkg>, LockError> {
    let doc: toml::Table =
        toml::from_str(text).map_err(|e| LockError::Broken(format!("Cargo.lock: {e}")))?;
    let list = doc
        .get("package")
        .and_then(toml::Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = BTreeSet::new();
    for p in list.iter().filter_map(toml::Value::as_table) {
        let source = p.get("source").and_then(toml::Value::as_str).unwrap_or("");
        if !CRATES_IO.iter().any(|c| source.starts_with(c)) {
            continue;
        }
        let field = |k: &str| {
            p.get(k)
                .and_then(toml::Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        out.insert(("cargo".to_string(), field("name"), field("version")));
    }
    Ok(out)
}

/// 파이썬의 참 거짓(`bool(x)`)으로 본 JSON 값.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn json_text(v: &Value) -> String {
    v.as_str().map_or_else(|| v.to_string(), str::to_string)
}

fn npm_pkgs(rel: &str, text: &str) -> Result<BTreeSet<Pkg>, LockError> {
    let doc: Value =
        serde_json::from_str(text).map_err(|e| LockError::Broken(format!("{rel}: {e}")))?;
    let mut out = BTreeSet::new();
    let Some(packages) = doc.get("packages").and_then(Value::as_object) else {
        return Ok(out);
    };
    for (key, p) in packages {
        let link = p.get("link").is_some_and(truthy);
        let Some(version) = p.get("version") else {
            continue;
        };
        if key.is_empty() || link {
            continue;
        }
        let resolved = p.get("resolved").and_then(Value::as_str).unwrap_or("");
        if !resolved.is_empty() && !resolved.starts_with(NPM_REGISTRY) {
            continue; // 레지스트리 밖(파일 · git)은 발행일이 없다
        }
        let name = match p
            .get("name")
            .and_then(Value::as_str)
            .filter(|n| !n.is_empty())
        {
            Some(n) => n.to_string(),
            None => key
                .rsplit("node_modules/")
                .next()
                .unwrap_or(key)
                .to_string(),
        };
        out.insert(("npm".to_string(), name, json_text(version)));
    }
    Ok(out)
}

/// 그 판(`None` 이면 작업 트리)의 레지스트리 패키지 전부.
pub fn packages(root: &Path, r: Option<&str>) -> Result<BTreeSet<Pkg>, LockError> {
    let locks = npm_locks(root, r);
    let mut pk = match read(root, r, "Cargo.lock")? {
        Some(t) if !t.is_empty() => cargo_pkgs(&t)?,
        _ => BTreeSet::new(),
    };
    for rel in locks {
        if let Some(t) = read(root, r, &rel)?.filter(|t| !t.is_empty()) {
            pk.extend(npm_pkgs(&rel, &t)?);
        }
    }
    Ok(pk)
}
