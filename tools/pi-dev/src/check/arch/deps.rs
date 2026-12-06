//! 1. 의존 방향과 바깥 의존(`cargo metadata`), 판 중앙 고정, 새 바깥 의존, 금지 의존.

use std::path::Path;

use regex::Regex;
use serde_json::Value;

use super::Ctx;
use super::py;
use super::rules::{self, V};
use crate::core::proc::{self, Cmd};

/// 워크스페이스 구성원 패키지 하나.
pub struct Pkg<'a> {
    pub name: String,
    pub manifest: String,
    pub v: &'a Value,
}

/// `cargo metadata`. 바깥 `Err`는 도구 오류, 안쪽 `Err`는 ARCH-MANIFEST 문구(그대로 찍고 1로 끝낸다).
pub fn metadata(root: &Path) -> Result<Result<Value, String>, String> {
    if !proc::have("cargo") {
        return Err("cargo 를 찾을 수 없다 — 고치기: Rust(cargo)를 설치한다".into());
    }
    let o = Cmd::new("cargo")
        .args(["metadata", "--format-version", "1"])
        .cwd(root)
        .run();
    if !o.ok() {
        let lines = py::splitlines(py::strip(&o.stderr));
        let tail = &lines[lines.len().saturating_sub(8)..];
        let body: Vec<String> = tail.iter().map(|l| format!("    {l}")).collect();
        return Ok(Err(format!(
            "✗ [ARCH-MANIFEST] Cargo.toml\n    왜: cargo 가 워크스페이스를 읽지 못한다\n    고치기: 아래 cargo 오류를 고친다\n{}",
            body.join("\n")
        )));
    }
    serde_json::from_str(&o.stdout)
        .map(Ok)
        .map_err(|e| format!("cargo metadata 출력: {e}"))
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// 워크스페이스 구성원(`local`): 이름이 겹치면 자리는 처음, 값은 마지막(파이썬 dict).
pub fn locals<'a>(root: &Path, meta: &'a Value) -> Result<Vec<Pkg<'a>>, String> {
    let members: Vec<&str> = meta["workspace_members"]
        .as_array()
        .map(|a| a.iter().map(s).collect())
        .unwrap_or_default();
    let mut out: Vec<Pkg<'a>> = Vec::new();
    for p in meta["packages"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        if !members.contains(&s(&p["id"])) {
            continue;
        }
        let mp = Path::new(s(&p["manifest_path"]));
        let manifest = py::rel(root, mp)
            .ok_or_else(|| format!("{} 이 {} 밖에 있다", mp.display(), root.display()))?;
        let pkg = Pkg {
            name: s(&p["name"]).to_string(),
            manifest,
            v: p,
        };
        if let Some(old) = out.iter_mut().find(|o| o.name == pkg.name) {
            *old = pkg;
        } else {
            out.push(pkg);
        }
    }
    Ok(out)
}

/// ARCH-CRATE · ARCH-DEP-DIR · ARCH-DEP-EXT.
pub fn direction(ctx: &mut Ctx, local: &[Pkg<'_>]) -> Result<(), String> {
    let crates = ctx.rules.need("crates")?.clone();
    for p in local {
        let Some(rule) = crates.get(&p.name) else {
            ctx.report(
                "ARCH-CRATE",
                &p.manifest,
                "규칙 표에 없는 크레이트다",
                "docs/dev/architecture.toml 의 [crates]에 더할지 사용자에게 묻는다",
            );
            continue;
        };
        for dep in p.v["dependencies"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            if dep.get("kind").and_then(Value::as_str) == Some("dev") {
                continue; // 테스트용 의존은 방향 검사에서 뺀다
            }
            one_dep(ctx, local, &p.name, &p.manifest, rule, s(&dep["name"]))?;
        }
    }
    for (name, _) in crates.entries() {
        if !local.iter().any(|p| &p.name == name) {
            ctx.report(
                "ARCH-CRATE",
                "Cargo.toml",
                &format!("규칙 표의 {name} 크레이트가 없다"),
                "크레이트를 만들거나 표에서 뺀다",
            );
        }
    }
    Ok(())
}

fn one_dep(
    ctx: &mut Ctx,
    local: &[Pkg<'_>],
    name: &str,
    manifest: &str,
    rule: &V,
    d: &str,
) -> Result<(), String> {
    if local.iter().any(|p| p.name == d) {
        let internal = rule.need("internal")?;
        if !internal.contains(d) {
            let allowed = if internal.truthy() {
                internal.py_str()
            } else {
                "없음".into()
            };
            ctx.report(
                "ARCH-DEP-DIR",
                manifest,
                &format!("{name} → {d} 는 허용되지 않은 방향이다 ({name}: {})", rule.need("component")?.py_str()),
                &format!("{d} 를 쓰지 말고 이 모듈 안의 trait으로 받거나, 조립은 price-inha에서 한다. 허용: {allowed}"),
            );
        }
        return Ok(());
    }
    let ext = rule.need("external")?;
    if !ext.contains("*") && !ext.contains(d) {
        let list: Vec<String> = ext.items().iter().map(V::py_str).collect();
        ctx.report(
            "ARCH-DEP-EXT",
            manifest,
            &format!("{name} 가 허용 목록에 없는 바깥 의존 {d} 를 쓴다"),
            &format!(
                "허용된 것({})으로 바꾸거나, 꼭 필요하면 멈추고 조정자에게 architecture.toml 에 더해 달라고 알린다",
                list.join(", ")
            ),
        );
    }
    Ok(())
}

const KINDS: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

/// 크레이트 Cargo.toml 한 줄의 판 고정 여부. `(의존 이름, 판을 적었나)`.
struct Section {
    dep_sec: bool,
    table_dep: Option<String>,
}

fn quote_strip(x: &str) -> &str {
    x.trim_matches(|c| c == '"' || c == '\'')
}

fn pinned_line(sec: &Section, line: &str, ver_rx: &Regex) -> Option<(String, bool)> {
    let (k, v) = line.split_once('=')?;
    let (key, val) = (py::strip(k), py::strip(v));
    if let Some(t) = &sec.table_dep {
        return Some((t.clone(), key == "version"));
    }
    if !sec.dep_sec {
        return None;
    }
    let dep = quote_strip(key.split('.').next().unwrap_or("")).to_string();
    let pinned = ((val.starts_with('"') || val.starts_with('\'')) && !key.ends_with(".workspace"))
        || key.ends_with(".version")
        || ver_rx.is_match(val);
    Some((dep, pinned))
}

fn manifest_pins(ctx: &mut Ctx, dw: &V, manifest: &str, re: &(Regex, Regex)) -> Result<(), String> {
    let text = py::read(&ctx.root.join(manifest))?;
    let mut sec = Section {
        dep_sec: false,
        table_dep: None,
    };
    for (i, raw) in py::splitlines(&text).iter().enumerate() {
        let line = py::strip(raw.split('#').next().unwrap_or(""));
        if let Some(m) = re.0.captures(line) {
            let parts: Vec<&str> = m[1].split('.').map(|p| quote_strip(py::strip(p))).collect();
            let last = parts.last().copied().unwrap_or("");
            sec.dep_sec = KINDS.contains(&last);
            sec.table_dep = (parts.len() >= 2 && KINDS.contains(&parts[parts.len() - 2]))
                .then(|| last.to_string());
            continue;
        }
        if line.is_empty() || !line.contains('=') {
            continue;
        }
        let Some((dep, pinned)) = pinned_line(&sec, line, &re.1) else {
            continue;
        };
        if pinned && !dw.get("pending").is_some_and(|p| p.contains(&dep)) {
            ctx.report(
                "ARCH-DEP-WORKSPACE",
                &format!("{manifest}:{}", i + 1),
                &format!(
                    "{dep} 의 판을 크레이트에 직접 적었다 — {}",
                    dw.need("why")?.py_str()
                ),
                &dw.need("fix")?.py_str().replace("{dep}", &dep),
            );
        }
    }
    Ok(())
}

/// ARCH-DEP-WORKSPACE · ARCH-DEP-NEW.
pub fn workspace(ctx: &mut Ctx, local: &[Pkg<'_>]) -> Result<(), String> {
    let Some(dw) = ctx
        .rules
        .get("dep_workspace")
        .filter(|d| d.truthy())
        .cloned()
    else {
        return Ok(());
    };
    let sec_rx =
        Regex::new(r"^[\s\x1c-\x1f]*\[([^\]]+)\][\s\x1c-\x1f]*$").map_err(|e| e.to_string())?;
    let ver_rx =
        Regex::new(r"(^|[{,\s\x1c-\x1f])version[\s\x1c-\x1f]*=").map_err(|e| e.to_string())?;
    let re = (sec_rx, ver_rx);
    for p in local {
        manifest_pins(ctx, &dw, &p.manifest, &re)?;
    }
    // 새 바깥 의존(QMIT 결정 8): 루트 [workspace.dependencies]의 바깥 이름은 허용 목록의 합 안이어야 한다.
    let mut allowed: Vec<String> = Vec::new();
    for (_, r) in ctx.rules.need("crates")?.entries() {
        allowed.extend(
            r.need("external")?
                .items()
                .iter()
                .map(V::py_str)
                .filter(|e| e != "*"),
        );
    }
    allowed.extend(
        dw.get("extra")
            .map(|e| e.items().iter().map(V::py_str).collect::<Vec<_>>())
            .unwrap_or_default(),
    );
    let root_toml = rules::parse(&py::read(&ctx.root.join("Cargo.toml"))?)
        .map_err(|e| format!("Cargo.toml: {e}"))?;
    let deps = root_toml
        .get("workspace")
        .and_then(|w| w.get("dependencies"))
        .cloned()
        .unwrap_or(V::Tab(Vec::new()));
    let new_why = dw.get("new_why").map_or_else(
        || "새 바깥 의존은 사용자 승인으로만 더한다".into(),
        V::py_str,
    );
    let new_fix = dw
        .get("new_fix")
        .map_or_else(|| "멈추고 조정자에게 알린다".into(), V::py_str);
    for (dep, spec) in deps.entries() {
        if matches!(spec, V::Tab(_)) && spec.get("path").is_some() {
            continue; // 내부 크레이트
        }
        if !allowed.contains(dep) {
            ctx.report(
                "ARCH-DEP-NEW",
                "Cargo.toml",
                &format!("[workspace.dependencies]의 {dep} 는 허용 목록에 없는 새 바깥 의존이다 — {new_why}"),
                &new_fix.replace("{dep}", dep),
            );
        }
    }
    Ok(())
}

/// ARCH-DEP-BAN: 전체 의존 나무에 금지 의존이 있는가.
pub fn banned(ctx: &mut Ctx, meta: &Value) -> Result<(), String> {
    let all: Vec<&str> = meta["packages"]
        .as_array()
        .map(|a| a.iter().map(|p| s(&p["name"])).collect())
        .unwrap_or_default();
    let list = ctx
        .rules
        .get("banned_deps")
        .map(|b| b.items().to_vec())
        .unwrap_or_default();
    for b in &list {
        let name = b.need("name")?.py_str();
        if all.contains(&name.as_str()) {
            ctx.report(
                "ARCH-DEP-BAN",
                "Cargo.lock",
                &format!("{name} 가 의존 나무에 있다 — {}", b.need("why")?.py_str()),
                &b.need("fix")?.py_str(),
            );
        }
    }
    Ok(())
}
