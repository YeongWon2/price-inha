//! 1. 의존 방향 · 바깥 의존 · 판 중앙 고정 · 새 의존 · 화면(npm) 의존 · 금지 의존.

use std::path::Path;
use std::process::{Command, Stdio};

use regex::Regex;
use serde::Deserialize;
use serde::de::{Deserializer, IgnoredAny, MapAccess, Visitor};
use serde_json::Value;

use super::{Ctx, Fatal, py};

/// `cargo metadata --format-version 1` 을 뿌리에서 돌려 읽는다. 실패하면 `ARCH-MANIFEST` 로 끝낸다.
pub fn metadata(root: &Path) -> Result<Value, Fatal> {
    let out = Command::new("cargo")
        .args(["metadata", "--format-version", "1"])
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Fatal::err(format!("cargo 를 띄우지 못했다: {e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        let lines = py::splitlines(py::strip(&err));
        let tail = &lines[lines.len().saturating_sub(8)..];
        let tail: Vec<String> = tail.iter().map(|l| format!("    {l}")).collect();
        let message = format!(
            "✗ [ARCH-MANIFEST] Cargo.toml\n    왜: cargo 가 워크스페이스를 읽지 못한다\n    고치기: 아래 cargo 오류를 고친다\n{}",
            tail.join("\n")
        );
        return Err(Fatal {
            message,
            stdout: true,
        });
    }
    serde_json::from_slice(&out.stdout)
        .map_err(|e| Fatal::err(format!("cargo metadata 를 읽지 못했다: {e}")))
}

/// 워크스페이스 구성원(이름 → 패키지), 패키지 목록 순서. 같은 이름이면 뒤의 것이 앞 자리를 덮는다.
fn local_packages(meta: &Value) -> Vec<(String, &Value)> {
    let members: Vec<&str> = meta["workspace_members"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut out: Vec<(String, &Value)> = Vec::new();
    for p in meta["packages"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        if !p["id"].as_str().is_some_and(|id| members.contains(&id)) {
            continue;
        }
        let name = p["name"].as_str().unwrap_or("").to_string();
        match out.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = p,
            None => out.push((name, p)),
        }
    }
    out
}

/// 의존 검사 전부(옛 검사기 1절).
pub fn check(cx: &mut Ctx, meta: &Value) -> Result<(), Fatal> {
    let local = local_packages(meta);
    let names: Vec<String> = local.iter().map(|(n, _)| n.clone()).collect();
    for (name, pkg) in &local {
        direction(cx, name, pkg, &names);
    }
    for name in cx.crates.clone() {
        if !names.contains(&name) {
            cx.report(
                "ARCH-CRATE",
                "Cargo.toml",
                &format!("규칙 표의 {name} 크레이트가 없다"),
                "크레이트를 만들거나 표에서 뺀다",
            );
        }
    }
    if py::truthy(cx.rules.get("dep_workspace")) {
        for (_, pkg) in &local {
            pinned(cx, pkg)?;
        }
        new_deps(cx)?;
    }
    if cx.rules.contains_key("web") {
        web(cx)?;
    }
    banned(cx, meta);
    Ok(())
}

fn manifest_rel(cx: &Ctx, pkg: &Value) -> String {
    py::rel_to(&cx.root, pkg["manifest_path"].as_str().unwrap_or(""))
}

fn direction(cx: &mut Ctx, name: &str, pkg: &Value, local: &[String]) {
    let manifest = manifest_rel(cx, pkg);
    let Some(rule) = cx.crate_rule(name).cloned() else {
        cx.report(
            "ARCH-CRATE",
            &manifest,
            "규칙 표에 없는 크레이트다",
            "docs/dev/architecture.toml 의 [crates]에 더할지 사용자에게 묻는다",
        );
        return;
    };
    let internal = py::tlist(&rule, "internal");
    let external = py::tlist(&rule, "external");
    for dep in pkg["dependencies"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        if dep["kind"].as_str() == Some("dev") {
            continue; // 테스트용 의존은 방향 검사에서 뺀다
        }
        let d = dep["name"].as_str().unwrap_or("");
        if local.iter().any(|l| l == d) {
            if !internal.iter().any(|i| i == d) {
                let allowed = if internal.is_empty() {
                    "없음".to_string()
                } else {
                    py::list_repr(&internal)
                };
                cx.report(
                    "ARCH-DEP-DIR",
                    &manifest,
                    &format!("{name} → {d} 는 허용되지 않은 방향이다 ({name}: {})", py::tstr(&rule, "component")),
                    &format!("{d} 를 쓰지 말고 이 모듈 안의 trait으로 받거나, 조립은 price-inha에서 한다. 허용: {allowed}"),
                );
            }
        } else if !external.iter().any(|e| e == "*" || e == d) {
            cx.report(
                "ARCH-DEP-EXT",
                &manifest,
                &format!("{name} 가 허용 목록에 없는 바깥 의존 {d} 를 쓴다"),
                &format!(
                    "허용된 것({})으로 바꾸거나, 꼭 필요하면 멈추고 조정자에게 architecture.toml 에 더해 달라고 알린다",
                    external.join(", ")
                ),
            );
        }
    }
}

/// `Cargo.toml` 의 표 머리(`[dependencies]`, `[dependencies.foo]` …).
const SECTION: &str = r"^\s*\[([^\]]+)\]\s*$";
/// 인라인 표 안의 `version =`.
const VERSION_KEY: &str = r"(^|[{,\s])version\s*=";

/// 의존의 판은 루트 `[workspace.dependencies]` 한 곳에서 정한다. 크레이트에 판을 직접 적으면 잡는다.
fn pinned(cx: &mut Ctx, pkg: &Value) -> Result<(), Fatal> {
    let manifest = manifest_rel(cx, pkg);
    let dw = cx.section("dep_workspace").cloned().unwrap_or_default();
    let pending = py::tlist(&dw, "pending");
    let text = py::read_text(&cx.root.join(&manifest)).map_err(Fatal::err)?;
    let sec_rx = rx(SECTION)?;
    let ver_rx = rx(VERSION_KEY)?;
    let kinds = ["dependencies", "dev-dependencies", "build-dependencies"];
    let (mut dep_sec, mut table_dep) = (false, None::<String>);
    for (idx, raw) in py::splitlines(&text).into_iter().enumerate() {
        let line = py::strip(raw.split('#').next().unwrap_or(""));
        if let Some(c) = sec_rx.captures(line) {
            let parts: Vec<&str> = c[1]
                .split('.')
                .map(|p| py::strip_quotes(py::strip(p)))
                .collect();
            let last = parts.last().copied().unwrap_or("");
            dep_sec = kinds.contains(&last);
            table_dep = (parts.len() >= 2 && kinds.contains(&parts[parts.len() - 2]))
                .then(|| last.to_string());
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let (key, val) = (py::strip(key), py::strip(val));
        let (dep, pin) = if let Some(t) = &table_dep {
            (t.clone(), key == "version")
        } else if dep_sec {
            let dep = py::strip_quotes(key.split('.').next().unwrap_or("")).to_string();
            let quoted =
                (val.starts_with('"') || val.starts_with('\'')) && !key.ends_with(".workspace");
            (
                dep,
                quoted || key.ends_with(".version") || ver_rx.is_match(val),
            )
        } else {
            continue;
        };
        if pin && !pending.contains(&dep) {
            cx.report(
                "ARCH-DEP-WORKSPACE",
                &format!("{manifest}:{}", idx + 1),
                &format!(
                    "{dep} 의 판을 크레이트에 직접 적었다 — {}",
                    py::tstr(&dw, "why")
                ),
                &py::tstr(&dw, "fix").replace("{dep}", &dep),
            );
        }
    }
    Ok(())
}

fn rx(pattern: &str) -> Result<Regex, Fatal> {
    Regex::new(pattern).map_err(|e| Fatal::err(format!("정규식 {pattern}: {e}")))
}

/// 새 바깥 의존(QMIT 결정 8): 루트 `[workspace.dependencies]` 의 바깥 이름은 허용 목록의 합 안이어야 한다.
fn new_deps(cx: &mut Ctx) -> Result<(), Fatal> {
    let dw = cx.section("dep_workspace").cloned().unwrap_or_default();
    let mut allowed: Vec<String> = py::tlist(&dw, "extra");
    for name in &cx.crates {
        if let Some(rule) = cx.crate_rule(name) {
            allowed.extend(py::tlist(rule, "external").into_iter().filter(|e| e != "*"));
        }
    }
    let path = cx.root.join("Cargo.toml");
    let text = py::read_text(&path).map_err(Fatal::err)?;
    let doc: toml::Table =
        toml::from_str(&text).map_err(|e| Fatal::err(format!("{}: {e}", path.display())))?;
    let deps = doc
        .get("workspace")
        .and_then(toml::Value::as_table)
        .and_then(|w| w.get("dependencies"))
        .and_then(toml::Value::as_table)
        .cloned()
        .unwrap_or_default();
    let why = dw
        .get("new_why")
        .and_then(toml::Value::as_str)
        .unwrap_or("새 바깥 의존은 사용자 승인으로만 더한다");
    let fix = dw
        .get("new_fix")
        .and_then(toml::Value::as_str)
        .unwrap_or("멈추고 조정자에게 알린다");
    for dep in py::ordered_keys(
        &deps,
        &py::toml_key_order(&text, &["workspace", "dependencies"]),
    ) {
        if deps
            .get(&dep)
            .and_then(toml::Value::as_table)
            .is_some_and(|t| t.contains_key("path"))
        {
            continue; // 내부 크레이트
        }
        if !allowed.contains(&dep) {
            cx.report(
                "ARCH-DEP-NEW",
                "Cargo.toml",
                &format!(
                    "[workspace.dependencies]의 {dep} 는 허용 목록에 없는 새 바깥 의존이다 — {why}"
                ),
                &fix.replace("{dep}", &dep),
            );
        }
    }
    Ok(())
}

/// JSON 객체의 열쇠를 적힌 순서대로 읽는다(같은 열쇠는 처음 자리 하나).
#[derive(Default)]
struct Keys(Vec<String>);

impl<'de> Deserialize<'de> for Keys {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Keys;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("JSON 객체")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Keys, A::Error> {
                let mut keys: Vec<String> = Vec::new();
                while let Some((k, IgnoredAny)) = map.next_entry::<String, IgnoredAny>()? {
                    if !keys.contains(&k) {
                        keys.push(k);
                    }
                }
                Ok(Keys(keys))
            }
        }
        d.deserialize_map(V)
    }
}

#[derive(Deserialize)]
struct PackageJson {
    #[serde(default)]
    dependencies: Keys,
    #[serde(default, rename = "devDependencies")]
    dev: Keys,
    #[serde(default, rename = "optionalDependencies")]
    optional: Keys,
    #[serde(default, rename = "peerDependencies")]
    peer: Keys,
}

/// 화면(npm) 의존 이름(QMIT 결정 8): `crates/*/web/package.json` 의 의존 이름은 `[web] allowed` 안이어야 한다.
fn web(cx: &mut Ctx) -> Result<(), Fatal> {
    let allowed = cx
        .section("web")
        .map(|w| py::tlist(w, "allowed"))
        .unwrap_or_default();
    let mut files: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(cx.root.join("crates")) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if e.path().join("web/package.json").exists() {
                files.push(format!("crates/{name}/web/package.json"));
            }
        }
    }
    files.sort_by(|a, b| py::path_cmp(a, b));
    for rel in files {
        let text = py::read_text(&cx.root.join(&rel)).map_err(Fatal::err)?;
        let data: PackageJson =
            serde_json::from_str(&text).map_err(|e| Fatal::err(format!("{rel}: {e}")))?;
        let secs = [
            ("dependencies", data.dependencies),
            ("devDependencies", data.dev),
            ("optionalDependencies", data.optional),
            ("peerDependencies", data.peer),
        ];
        for (sec, keys) in secs {
            for dep in keys.0.iter().filter(|d| !allowed.contains(d)) {
                cx.report(
                    "ARCH-WEB-DEP",
                    &rel,
                    &format!(
                        "{sec} 의 {dep} 는 허용 목록([web] allowed)에 없는 새 화면 의존이다 — 새 바깥 의존은 사용자 승인으로만 더한다(QMIT 결정 8)"
                    ),
                    &format!(
                        "{dep} 를 더하지 말고 멈춰 조정자에게 알린다. 조정자가 사용자 승인을 받아 docs/dev/architecture.toml [web] allowed 에 더한다"
                    ),
                );
            }
        }
    }
    Ok(())
}

/// 어디에도 들어오면 안 되는 의존(전체 의존 나무 기준).
fn banned(cx: &mut Ctx, meta: &Value) {
    let all: Vec<&str> = meta["packages"]
        .as_array()
        .map(|a| a.iter().filter_map(|p| p["name"].as_str()).collect())
        .unwrap_or_default();
    let list = cx
        .rules
        .get("banned_deps")
        .and_then(toml::Value::as_array)
        .cloned()
        .unwrap_or_default();
    for b in list.iter().filter_map(toml::Value::as_table) {
        let name = py::tstr(b, "name");
        if all.contains(&name) {
            cx.report(
                "ARCH-DEP-BAN",
                "Cargo.lock",
                &format!("{name} 가 의존 나무에 있다 — {}", py::tstr(b, "why")),
                py::tstr(b, "fix"),
            );
        }
    }
}
