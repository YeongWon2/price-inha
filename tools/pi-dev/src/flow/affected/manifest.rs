//! 루트 `Cargo.toml`을 절마다 나눠 본다: `[workspace.dependencies]`의 한 항목은 그 의존을 적은 크레이트만 읽고,
//! 나머지 절(`[workspace]` · `[workspace.package]` · `[workspace.lints]` · `[profile]` 등)은 모든 크레이트가 읽는다.
//! 공통 의존 한 줄만 바뀌면 그 의존을 쓰는 크레이트만 다시 돈다(2026-12-07 결정 11).

use std::collections::{BTreeMap, BTreeSet};

use toml::{Table, Value};

use crate::core::{Repo, git, util};

/// 루트 Cargo.toml을 (공통 설정 글, 공통 의존 이름 → 항목 글)로. 우리 판 줄은 뺀다(판 올리기는 바뀜이 아니다).
#[must_use]
pub fn split_root(text: &str) -> Option<(String, BTreeMap<String, String>)> {
    let mut t: Table = text.parse().ok()?;
    let ws = t.get_mut("workspace")?.as_table_mut()?;
    if let Some(p) = ws.get_mut("package").and_then(Value::as_table_mut) {
        p.remove("version");
    }
    let deps = match ws.remove("dependencies") {
        Some(Value::Table(d)) => d.into_iter().map(|(k, v)| (k, format!("{v:?}"))).collect(),
        Some(_) => return None,
        None => BTreeMap::new(),
    };
    Some((format!("{t:?}"), deps))
}

/// 크레이트 Cargo.toml이 적은 의존 이름들(`[dependencies]` · `[dev-dependencies]` · `[build-dependencies]`,
/// `[target.*.…]` 아래 것도). 이름을 바꿔 받은 것(`package = "…"`)은 원래 이름도 넣는다.
#[must_use]
pub fn dep_names(text: &str) -> Option<BTreeSet<String>> {
    let t: Table = text.parse().ok()?;
    let mut out = BTreeSet::new();
    collect(&t, &mut out);
    if let Some(Value::Table(targets)) = t.get("target") {
        for v in targets.values().filter_map(Value::as_table) {
            collect(v, &mut out);
        }
    }
    Some(out)
}

fn collect(t: &Table, out: &mut BTreeSet<String>) {
    for key in ["dependencies", "dev-dependencies", "build-dependencies"] {
        for (name, v) in t.get(key).and_then(Value::as_table).into_iter().flatten() {
            out.insert(name.clone());
            if let Some(p) = v.get("package").and_then(Value::as_str) {
                out.insert(p.to_string());
            }
        }
    }
}

/// 두 루트 Cargo.toml 사이에 바뀐 공통 의존 이름들과 공통 설정(의존 말고)이 바뀌었는지. 못 읽으면 `Err`(멈춤).
pub fn changed_deps(old: &str, new: &str) -> Result<(BTreeSet<String>, bool), String> {
    let (Some((old_rest, old_deps)), Some((new_rest, new_deps))) = (split_root(old), split_root(new)) else {
        return Err("Cargo.toml 을 읽지 못함".into());
    };
    let names: BTreeSet<&String> = old_deps.keys().chain(new_deps.keys()).collect();
    let deps = names.into_iter().filter(|n| old_deps.get(*n) != new_deps.get(*n)).cloned().collect();
    Ok((deps, old_rest != new_rest))
}

/// `start` 커밋과 작업 트리의 루트 Cargo.toml 사이에 쓰는 공통 의존이 바뀐 크레이트들과 공통 설정이 바뀌었는지
/// (`Err`면 근거를 못 만듦 = 멈춤).
pub fn touched(repo: &Repo, start: &str, existing: &[String]) -> Result<(BTreeSet<String>, bool), String> {
    let old = git::run(&repo.root, &["show", &format!("{start}:Cargo.toml")]);
    if !old.ok() {
        return Err("기준의 Cargo.toml 을 읽지 못함".into());
    }
    let now = util::read(&repo.root.join("Cargo.toml")).unwrap_or_default();
    let (changed, common) = changed_deps(&old.stdout, &now)?;
    let mut out = BTreeSet::new();
    for m in existing {
        let text = util::read(&repo.root.join(format!("{}/Cargo.toml", repo.module_dir(m)))).unwrap_or_default();
        let names = dep_names(&text).ok_or_else(|| format!("{}/Cargo.toml 을 읽지 못함", repo.module_dir(m)))?;
        if names.iter().any(|n| changed.contains(n)) {
            out.insert(m.clone());
        }
    }
    Ok((out, common))
}

/// 크레이트 지문에 넣을 루트 Cargo.toml 부분: 공통 설정 + `crates`(그 크레이트와 기대는 크레이트들의 Cargo.toml 글)가
/// 적은 공통 의존 항목만. 못 읽으면 `None`(부르는 쪽이 통째로 넣는다).
#[must_use]
pub fn fp_part(root: &str, crates: &[String]) -> Option<String> {
    let (rest, deps) = split_root(root)?;
    let mut used = BTreeSet::new();
    for c in crates {
        used.extend(dep_names(c)?);
    }
    let picked: Vec<String> = deps.iter().filter(|(k, _)| used.contains(*k)).map(|(k, v)| format!("{k}={v}")).collect();
    Some(format!("{rest}\n{}", picked.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(age: &str, lint: &str, version: &str) -> String {
        format!(
            "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.package]\nversion = \"{version}\"\nedition = \"2024\"\n\n\
             [workspace.lints.clippy]\nunwrap_used = \"{lint}\"\n\n[workspace.dependencies]\nage = \"{age}\"\nserde = \"1\"\n"
        )
    }

    const BACKUP: &str = "[package]\nname = \"pi-backup\"\n\n[dependencies]\nage.workspace = true\n";
    const STORE: &str = "[package]\nname = \"pi-store\"\n\n[dev-dependencies]\nserde = { workspace = true }\n";

    #[test]
    fn one_shared_dependency_names_only_that_dependency() {
        let got = changed_deps(&root("0.12", "deny", "0.1.0"), &root("0.13", "deny", "0.1.0"));
        assert_eq!(got, Ok((BTreeSet::from(["age".to_string()]), false)));
    }

    #[test]
    fn other_sections_mean_everything_but_own_version_is_nothing() {
        assert_eq!(
            changed_deps(&root("0.12", "deny", "0.1.0"), &root("0.12", "warn", "0.1.0")),
            Ok((BTreeSet::new(), true))
        );
        assert_eq!(
            changed_deps(&root("0.12", "deny", "0.1.0"), &root("0.12", "deny", "0.1.1")),
            Ok((BTreeSet::new(), false))
        );
    }

    #[test]
    fn fingerprint_part_holds_only_entries_the_crates_use() {
        let store = |r: &str| fp_part(r, &[STORE.to_string()]);
        let backup = |r: &str| fp_part(r, &[BACKUP.to_string()]);
        let (a, b) = (root("0.12", "deny", "0.1.0"), root("0.13", "deny", "0.1.0"));
        assert_eq!(store(&a), store(&b));
        assert_ne!(backup(&a), backup(&b));
        assert!(store(&a).is_some());
    }

    #[test]
    fn target_and_renamed_dependencies_count() {
        let text = "[target.'cfg(windows)'.dependencies]\nwin = { workspace = true }\n\n\
                    [dependencies]\nmyage = { package = \"age\", workspace = true }\n";
        let names = dep_names(text).unwrap_or_default();
        assert!(names.contains("win") && names.contains("age"), "{names:?}");
    }
}
