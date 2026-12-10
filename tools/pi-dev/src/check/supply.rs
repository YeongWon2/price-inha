//! 공급망 발행일 검사(QMIT 결정 8 · 9, pipeline.md 5장). 옛 `scripts/supply.py`와 같은 판정 · 글.
//!
//! 기준(--since, 기본 origin/main)에 없던 새 판이 `min_age_days`(architecture.toml [supply], 기본 14일)보다
//! 새것이면 실패한다. 네트워크는 운영체제의 `curl`로(PD) 하나씩 차례로 부른다(레지스트리 · 컴퓨터 부하를 낮춘다).
//! 종료: 0 통과 · 1 너무 새 판 · 2 사용법/기준 오류 · 3 발행일을 받지 못함(네트워크).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use crate::core::args::Args;
use crate::core::proc::Cmd;
use crate::core::{Repo, git, util};

const CRATES_IO: [&str; 2] =
    ["registry+https://github.com/rust-lang/crates.io-index", "sparse+https://index.crates.io/"];
const UA: &str = "workflow-kit-supply-check"; // 일반 이름만 둔다(개인 정보 금지)
const PAUSE: Duration = Duration::from_millis(250);

type Pkg = (String, String, String);

/// 그 커밋(없으면 작업 트리)의 파일. 파일이 없으면 `Ok(None)`, 기준 자체가 없으면 `Err(ref)`.
fn read(repo: &Repo, rf: Option<&str>, rel: &str) -> Result<Option<String>, String> {
    let Some(r) = rf else { return Ok(util::read(&repo.path(rel)).ok()) };
    let o = git::run(&repo.root, &["show", &format!("{r}:{rel}")]);
    if o.ok() {
        return Ok(Some(o.stdout));
    }
    if git::is_commit(&repo.root, r) { Ok(None) } else { Err(r.to_string()) }
}

fn npm_locks(repo: &Repo, rf: Option<&str>) -> Vec<String> {
    let mut v: Vec<String> = match rf {
        None => {
            let proj = repo.project();
            proj.modules
                .keys()
                .filter_map(|m| proj.web_dir(&repo.root, m))
                .map(|w| format!("{w}/package-lock.json"))
                .filter(|p| repo.path(p).is_file())
                .collect()
        }
        Some(r) => {
            // 그 커밋의 모듈 폴더 바로 아래 화면 프로젝트(<모듈>/<화면>/package-lock.json)
            let parent = repo.modules_parent();
            let depth = parent.matches('/').count() + 3;
            git::run(&repo.root, &["ls-tree", "-r", "--name-only", r, "--", &parent])
                .stdout
                .lines()
                .filter(|f| f.ends_with("/package-lock.json") && f.matches('/').count() == depth)
                .filter(|f| !f.contains("/node_modules/"))
                .map(str::to_string)
                .collect()
        }
    };
    v.sort();
    v
}

fn cargo_pkgs(text: Option<&str>) -> BTreeSet<Pkg> {
    let Some(t) = text.and_then(|t| toml::from_str::<toml::Table>(t).ok()) else { return BTreeSet::new() };
    let Some(pkgs) = t.get("package").and_then(toml::Value::as_array) else { return BTreeSet::new() };
    pkgs.iter()
        .filter_map(|p| {
            let s = |k: &str| p.get(k).and_then(toml::Value::as_str);
            CRATES_IO.iter().any(|c| s("source").unwrap_or_default().starts_with(c)).then_some(())?;
            Some(("cargo".into(), s("name")?.to_string(), s("version")?.to_string()))
        })
        .collect()
}

fn npm_pkgs(text: Option<&str>) -> BTreeSet<Pkg> {
    let mut out = BTreeSet::new();
    let Some(v) = text.and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok()) else { return out };
    let Some(pk) = v.get("packages").and_then(serde_json::Value::as_object) else { return out };
    for (key, p) in pk {
        let s = |k: &str| p.get(k).and_then(serde_json::Value::as_str);
        let link = p.get("link").and_then(serde_json::Value::as_bool).unwrap_or(false);
        let Some(ver) = s("version") else { continue };
        if key.is_empty() || link {
            continue;
        }
        let resolved = s("resolved").unwrap_or_default();
        if !resolved.is_empty() && !resolved.starts_with("https://registry.npmjs.org/") {
            continue; // 레지스트리 밖(파일 · git)은 발행일이 없다
        }
        let name =
            s("name").map_or_else(|| key.rsplit("node_modules/").next().unwrap_or(key).to_string(), str::to_string);
        out.insert(("npm".into(), name, ver.into()));
    }
    out
}

fn packages(repo: &Repo, rf: Option<&str>) -> Result<BTreeSet<Pkg>, String> {
    let mut pk = cargo_pkgs(read(repo, rf, "Cargo.lock")?.as_deref());
    for rel in npm_locks(repo, rf) {
        pk.extend(npm_pkgs(read(repo, rf, &rel)?.as_deref()));
    }
    Ok(pk)
}

/// URL 한 조각(옛 `urllib.parse.quote`와 같은 안전 글자 + `extra`).
fn quote(s: &str, extra: &str) -> String {
    s.bytes()
        .map(|b| {
            let c = b as char;
            if c.is_ascii_alphanumeric() || "_.-~".contains(c) || extra.contains(c) {
                c.to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn get_json(url: &str) -> Option<serde_json::Value> {
    let o = Cmd::new("curl")
        .args(["-sSf", "-m", "30", "-H", &format!("User-Agent: {UA}"), "-H", "Accept: application/json", url])
        .run();
    if !o.ok() {
        return None;
    }
    serde_json::from_str(&o.stdout).ok()
}

/// 발행 시각(ISO 글). 받지 못하면 None.
fn fetch((kind, name, ver): &Pkg) -> Option<String> {
    std::thread::sleep(PAUSE);
    if kind == "cargo" {
        let d = get_json(&format!("https://crates.io/api/v1/crates/{}/{}", quote(name, "/"), quote(ver, "/")))?;
        return d.get("version")?.get("created_at")?.as_str().map(str::to_string);
    }
    let d = get_json(&format!("https://registry.npmjs.org/{}", quote(name, "@")))?;
    d.get("time")?.get(ver)?.as_str().map(str::to_string)
}

/// 발행 시각 표. 발행 시각은 바뀌지 않으므로 캐시는 지우지 않는다.
struct Times {
    fixture: Option<serde_json::Value>,
    cache: BTreeMap<String, String>,
}

impl Times {
    fn get(&mut self, pkg: &Pkg) -> Option<String> {
        let (kind, name, ver) = pkg;
        if let Some(f) = &self.fixture {
            return f.get(kind)?.get(format!("{name}@{ver}"))?.as_str().map(str::to_string);
        }
        let key = format!("{kind}:{name}@{ver}");
        if let Some(t) = self.cache.get(&key) {
            return Some(t.clone());
        }
        let t = fetch(pkg)?;
        self.cache.insert(key, t.clone());
        Some(t)
    }
}

struct Rules {
    days: i64,
    fixes: BTreeMap<Pkg, String>,
}

fn rules(repo: &Repo) -> Rules {
    let t: toml::Table =
        util::read(&repo.path(&repo.rules_toml())).ok().and_then(|s| toml::from_str(&s).ok()).unwrap_or_default();
    let sup = t.get("supply").and_then(toml::Value::as_table);
    let days = sup.and_then(|s| s.get("min_age_days")?.as_integer()).unwrap_or(14);
    let mut fixes = BTreeMap::new();
    for f in sup.and_then(|s| s.get("security_fixes")?.as_array().cloned()).unwrap_or_default() {
        let s = |k: &str| f.get(k).and_then(toml::Value::as_str).unwrap_or_default().to_string();
        fixes.insert(("cargo".into(), s("crate"), s("version")), s("advisory"));
    }
    Rules { days, fixes }
}

/// `cargo pi supply [--since R] [--head R] [--all] [--days N] [--offline-fixture f.json]`.
pub fn run(repo: &Repo, mut a: Args) -> i32 {
    match go(repo, &mut a) {
        Ok(code) => code,
        Err(e) => {
            println!("{e}");
            2
        }
    }
}

fn go(repo: &Repo, a: &mut Args) -> Result<i32, String> {
    let all = a.flag("--all");
    let since = a.value("--since")?.unwrap_or_else(|| "origin/main".into());
    let head = a.value("--head")?;
    let days_arg = a.value("--days")?;
    let fixture_path = a.value("--offline-fixture")?;
    std::mem::take(a).rest()?;
    let r = rules(repo);
    let days = match days_arg {
        Some(d) => d.parse().map_err(|_| format!("--days 는 수: {d}"))?,
        None => r.days,
    };
    let mut now = util::now_unix();
    let fixture = match fixture_path {
        Some(p) => {
            let v: serde_json::Value = serde_json::from_str(&util::read(std::path::Path::new(&p))?)
                .map_err(|e| format!("가짜 발행일 표: {e}"))?;
            if let Some(t) = v.get("now").and_then(serde_json::Value::as_str) {
                now = util::unix_from_iso(t).ok_or_else(|| format!("now 시각: {t}"))?;
            }
            Some(v)
        }
        None => None,
    };
    let todo = match plan(repo, head.as_deref(), &since, all, days) {
        Ok(t) => t,
        Err(e) => {
            println!("✗ 기준 판 {e} 를 찾을 수 없다 — 고치기: git fetch origin 하거나 --since <ref> 를 준다");
            return Ok(2);
        }
    };
    let cache_path = repo.state("supply-cache.json");
    let cache = if fixture.is_none() {
        util::read(&cache_path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    } else {
        BTreeMap::new()
    };
    let mut times = Times { fixture, cache };
    let got: Vec<(Pkg, Option<String>)> = todo.into_iter().map(|p| (p.clone(), times.get(&p))).collect();
    if times.fixture.is_none() {
        let text = serde_json::to_string_pretty(&times.cache).map_err(|e| e.to_string())?;
        util::write(&cache_path, &format!("{text}\n"))?;
    }
    Ok(report(&got, now, days, &r.fixes, all))
}

fn plan(repo: &Repo, head: Option<&str>, since: &str, all: bool, days: i64) -> Result<Vec<Pkg>, String> {
    let h = packages(repo, head)?;
    if all {
        println!("공급망 발행일: 모든 판 {}개 (보고만, 기준 {days}일)", h.len());
        return Ok(h.into_iter().collect());
    }
    let b = packages(repo, Some(since))?;
    let todo: Vec<Pkg> = h.difference(&b).cloned().collect();
    println!("공급망 발행일: 기준 {since} 에 없던 새 판 {}개 (기준 {days}일)", todo.len());
    Ok(todo)
}

fn report(got: &[(Pkg, Option<String>)], now: i64, days: i64, fixes: &BTreeMap<Pkg, String>, all: bool) -> i32 {
    let (mut young, mut unknown) = (Vec::new(), Vec::new());
    for (pkg, t) in got {
        let Some(t) = t else {
            unknown.push(pkg);
            continue;
        };
        let Some(at) = util::unix_from_iso(t) else {
            unknown.push(pkg);
            continue;
        };
        let age_s = now - at;
        let age_days = age_s.div_euclid(86_400);
        if age_s < days * 86_400 {
            let when = t.get(..10).unwrap_or(t);
            if let Some(adv) = fixes.get(pkg) {
                println!(
                    "✓ [SUPPLY-SECFIX] {} {} {} — {when} 발행, {age_days}일 지남. {adv} 을 고친 판이라 통과(architecture.toml [supply] security_fixes, 결정 9)",
                    pkg.0, pkg.1, pkg.2
                );
                continue;
            }
            young.push((pkg, when.to_string(), age_days));
        }
    }
    for ((kind, name, ver), when, age) in &young {
        println!("✗ [SUPPLY-YOUNG] {kind} {name} {ver} — {when} 발행, {age}일 지남 (기준 {days}일)");
    }
    for (kind, name, ver) in &unknown {
        println!("? [SUPPLY-UNKNOWN] {kind} {name} {ver} — 발행일을 받지 못했다(네트워크 · 레지스트리)");
    }
    if all {
        println!("\n{days}일 안의 판 {}개, 확인 못한 판 {}개 (보고만)", young.len(), unknown.len());
        return 0;
    }
    if !young.is_empty() {
        println!(
            "\n공급망 실패: {days}일이 안 된 새 판 {}개.\n    왜: 막 나온 판은 탈취된 계정이 올린 것일 수 있다(QMIT 결정 8).\n    고치기: {days}일이 지난 판으로 내려 고정한다(cargo update -p <이름> --precise <판>, npm install <이름>@<판>). 꼭 필요하면 멈추고 사용자 승인을 받는다.",
            young.len()
        );
        return 1;
    }
    if !unknown.is_empty() {
        println!("\n발행일을 확인하지 못한 판이 있다 — 네트워크가 되는 곳에서 다시 돌린다.");
        return 3;
    }
    println!("공급망 발행일 통과");
    0
}

#[cfg(test)]
mod tests {
    use super::{npm_pkgs, quote};

    #[test]
    fn quote_like_urllib() {
        assert_eq!(quote("@types/node", "@"), "@types%2Fnode");
        assert_eq!(quote("serde", "/"), "serde");
        assert_eq!(quote("1.0.0+spec", "/"), "1.0.0%2Bspec");
    }

    #[test]
    fn npm_skips_links_and_non_registry() {
        let lock = r#"{"packages":{"":{"version":"1"},"node_modules/a":{"version":"1.0.0","resolved":"https://registry.npmjs.org/a/-/a-1.0.0.tgz"},"node_modules/b":{"version":"2","link":true},"node_modules/c":{"version":"3","resolved":"file:../c"}}}"#;
        let got: Vec<_> = npm_pkgs(Some(lock)).into_iter().collect();
        assert_eq!(got, [("npm".to_string(), "a".to_string(), "1.0.0".to_string())]);
    }
}
