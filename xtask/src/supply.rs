//! 공급망 발행일 검사(옛 `scripts/supply.py`, QMIT 결정 8, docs/dev/pipeline.md 5장).
//!
//! `Cargo.lock` 의 crates.io 패키지와 `crates/*/web/package-lock.json` 의 npm 패키지마다 발행 시각을 받아,
//! 기준 판(`--since`, 기본 origin/main)에 없던 새 판이 `min_age_days`(architecture.toml `[supply]`, 기본 14일)보다
//! 새것이면 실패한다. 이미 있던 판은 보지 않는다. 예외: `[supply] security_fixes` 에 사람이 적은 판(결정 9).
//!
//! ```text
//! cargo xtask supply                         새 판만 (실패하면 1)
//! cargo xtask supply --since <ref>           기준을 바꾼다
//! cargo xtask supply --head <ref>            작업 트리 대신 그 커밋의 lock 을 본다(pre-push)
//! cargo xtask supply --all                   모든 판을 보고만 한다(밤 실행, 늘 0)
//! cargo xtask supply --offline-fixture f.json  네트워크 없이 가짜 발행일 표로(자체 시험)
//! ```
//!
//! 종료: 0 통과 · 1 너무 새 판이 있음 · 2 사용법/기준 오류 · 3 발행일을 받지 못한 판이 있음(네트워크).
//! 네트워크(`curl`)가 필요하다. verify(G2, 오프라인)에는 넣지 않는다.

pub mod args;
mod fetch;
pub mod lock;
pub mod time;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

use crate::common::{say, say_err};
use lock::{LockError, Pkg};

/// architecture.toml `[supply]` 에서 읽은 것.
struct Rules {
    min_age_days: i64,
    /// (cargo, 이름, 판) → 권고 번호.
    fixes: BTreeMap<Pkg, String>,
}

fn supply_rules(root: &Path) -> Result<Rules, String> {
    let path = root.join("docs/dev/architecture.toml");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let doc: toml::Table = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let sup = doc
        .get("supply")
        .and_then(toml::Value::as_table)
        .cloned()
        .unwrap_or_default();
    let min_age_days = sup
        .get("min_age_days")
        .and_then(toml::Value::as_integer)
        .unwrap_or(14);
    let mut fixes = BTreeMap::new();
    for f in sup
        .get("security_fixes")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
    {
        let field = |k: &str| {
            f.get(k)
                .and_then(toml::Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        fixes.insert(
            ("cargo".to_string(), field("crate"), field("version")),
            field("advisory"),
        );
    }
    Ok(Rules {
        min_age_days,
        fixes,
    })
}

fn now_us() -> i64 {
    let d = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(d.as_micros()).unwrap_or(i64::MAX)
}

/// 가짜 발행일 표와 그 표의 "지금".
fn load_fixture(path: &str) -> Result<(Value, Option<i64>), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let fixture: Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
    let now = match fixture.get("now") {
        None => None,
        Some(v) => Some(
            v.as_str()
                .and_then(time::parse)
                .ok_or_else(|| format!("now 를 읽지 못했다: {v}"))?,
        ),
    };
    Ok((fixture, now))
}

/// 볼 판들(정렬)을 고르고 머리 줄을 찍는다.
fn pick(
    root: &Path,
    a: &args::Args,
    days: i64,
    out: &mut dyn FnMut(&str),
) -> Result<BTreeSet<Pkg>, LockError> {
    let head = lock::packages(root, a.head.as_deref())?;
    if a.all {
        out(&format!(
            "공급망 발행일: 모든 판 {}개 (보고만, 기준 {days}일)",
            head.len()
        ));
        return Ok(head);
    }
    let base = lock::packages(root, Some(&a.since))?;
    let new: BTreeSet<Pkg> = head.difference(&base).cloned().collect();
    out(&format!(
        "공급망 발행일: 기준 {} 에 없던 새 판 {}개 (기준 {days}일)",
        a.since,
        new.len()
    ));
    Ok(new)
}

/// 볼 판들. 기준 판이 없으면 `Err(종료 코드)`.
fn todo(
    root: &Path,
    a: &args::Args,
    days: i64,
    out: &mut dyn FnMut(&str),
) -> Result<Vec<Pkg>, i32> {
    match pick(root, a, days, out) {
        Ok(set) => Ok(set.into_iter().collect()),
        Err(LockError::NoRef(r)) => {
            out(&format!(
                "✗ 기준 판 {r} 를 찾을 수 없다 — 고치기: git fetch origin 하거나 --since <ref> 를 준다"
            ));
            Err(2)
        }
        Err(LockError::Broken(e)) => {
            say_err(&e);
            Err(1)
        }
    }
}

/// 판정 하나에 함께 쓰는 값.
struct Judge<'a> {
    all: bool,
    days: i64,
    now: i64,
    fixes: &'a BTreeMap<Pkg, String>,
}

/// 받은 시각으로 판정해 찍고 종료 코드를 돌려준다.
fn judge(j: &Judge, found: Vec<(Pkg, Option<String>)>, out: &mut dyn FnMut(&str)) -> i32 {
    let days = j.days;
    let (mut young, mut unknown) = (Vec::new(), Vec::new());
    for (pkg, t) in found {
        let Some(t) = t else {
            unknown.push(pkg);
            continue;
        };
        let Some(at) = time::parse(&t) else {
            say_err(&format!(
                "발행 시각을 읽지 못했다: {} {} {} — {t}",
                pkg.0, pkg.1, pkg.2
            ));
            return 1;
        };
        let age = j.now - at;
        if age >= days.saturating_mul(time::DAY_US) {
            continue;
        }
        let (when, age_days): (String, i64) =
            (t.chars().take(10).collect(), age.div_euclid(time::DAY_US));
        if let Some(adv) = j.fixes.get(&pkg) {
            out(&format!(
                "✓ [SUPPLY-SECFIX] {} {} {} — {when} 발행, {age_days}일 지남. {adv} 을 고친 판이라 통과(architecture.toml [supply] security_fixes, 결정 9)",
                pkg.0, pkg.1, pkg.2
            ));
            continue;
        }
        young.push((pkg, when, age_days));
    }
    for ((kind, name, ver), when, age) in &young {
        out(&format!(
            "✗ [SUPPLY-YOUNG] {kind} {name} {ver} — {when} 발행, {age}일 지남 (기준 {days}일)"
        ));
    }
    for (kind, name, ver) in &unknown {
        out(&format!(
            "? [SUPPLY-UNKNOWN] {kind} {name} {ver} — 발행일을 받지 못했다(네트워크 · 레지스트리)"
        ));
    }
    if j.all {
        out(&format!(
            "\n{days}일 안의 판 {}개, 확인 못한 판 {}개 (보고만)",
            young.len(),
            unknown.len()
        ));
        return 0;
    }
    if !young.is_empty() {
        out(&format!(
            "\n공급망 실패: {days}일이 안 된 새 판 {}개.\n    왜: 막 나온 판은 탈취된 계정이 올린 것일 수 있다(QMIT 결정 8).\n    고치기: {days}일이 지난 판으로 내려 고정한다(cargo update -p <이름> --precise <판>, npm install <이름>@<판>). 꼭 필요하면 멈추고 사용자 승인을 받는다.",
            young.len()
        ));
        return 1;
    }
    if !unknown.is_empty() {
        out("\n발행일을 확인하지 못한 판이 있다 — 네트워크가 되는 곳에서 다시 돌린다.");
        return 3;
    }
    out("공급망 발행일 통과");
    0
}

/// `root` 저장소에서 검사한다. 찍을 줄은 `out` 으로 내보내고 종료 코드를 돌려준다.
pub fn run(root: &Path, argv: &[String], out: &mut dyn FnMut(&str)) -> i32 {
    let a = match args::parse(argv) {
        Ok(a) => a,
        Err(args::ArgError::Help) => {
            out(&args::help());
            return 0;
        }
        Err(args::ArgError::Usage(m)) => {
            say_err(&format!("{}\ncargo xtask supply: error: {m}", args::USAGE));
            return 2;
        }
    };
    let rules = match supply_rules(root) {
        Ok(r) => r,
        Err(e) => {
            say_err(&e);
            return 1;
        }
    };
    let days = a.days.unwrap_or(rules.min_age_days);
    let (fixture, now) = match a.offline_fixture.as_deref().map(load_fixture).transpose() {
        Ok(Some((f, n))) => (Some(f), n.unwrap_or_else(now_us)),
        Ok(None) => (None, now_us()),
        Err(e) => {
            say_err(&e);
            return 1;
        }
    };
    let order = match todo(root, &a, days, out) {
        Ok(o) => o,
        Err(code) => return code,
    };
    let times = fetch::Times::new(root, fixture);
    let got = times.get_all(&order);
    if let Err(e) = times.save() {
        say_err(&e);
        return 1;
    }
    let j = Judge {
        all: a.all,
        days,
        now,
        fixes: &rules.fixes,
    };
    judge(&j, order.into_iter().zip(got).collect(), out)
}

/// 명령 입구. 종료 코드를 돌려준다.
pub fn main(args: &[String]) -> i32 {
    run(&crate::common::root(), args, &mut |line| say(line))
}
