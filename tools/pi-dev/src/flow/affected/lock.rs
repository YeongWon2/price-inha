//! `Cargo.lock`을 크레이트마다 나눠 본다: 한 크레이트의 빌드 · 시험에 드는 것은 그 패키지에서 `dependencies`로
//! 닿는 패키지들(일반 · 개발 · 빌드 의존 모두 lock에 적힌다)뿐이다. 의존 하나의 판만 바뀌면 그 의존에 닿는
//! 크레이트만 다시 돈다(2026-12-07 결정 10).

use std::collections::{BTreeMap, BTreeSet};

use crate::core::{Repo, git, util};
use crate::model;

/// lock의 패키지 하나.
struct Pkg {
    name: String,
    version: String,
    /// 이 패키지의 글(우리 크레이트는 판 줄을 뺀 것 — 판 올리기는 바뀜이 아니다).
    text: String,
    /// `dependencies`의 (이름, 판이 적혔으면 판).
    deps: Vec<(String, Option<String>)>,
}

/// 읽은 lock.
pub struct Lock {
    pkgs: Vec<Pkg>,
}

impl Lock {
    /// 못 읽는 줄이 있으면 `None`(부르는 쪽이 전체로 본다).
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut pkgs = Vec::new();
        for block in text.split("[[package]]").skip(1) {
            let (mut name, mut version, mut local, mut deps) = (None, None, true, Vec::new());
            let mut kept = Vec::new();
            let mut in_deps = false;
            for l in block.lines() {
                if in_deps {
                    if l.trim() == "]" {
                        in_deps = false;
                    } else {
                        let d = l.trim().trim_end_matches(',').trim_matches('"');
                        let mut it = d.split_whitespace();
                        deps.push((it.next()?.to_string(), it.next().map(str::to_string)));
                    }
                } else if let Some(v) = value(l, "name") {
                    name = Some(v);
                } else if let Some(v) = value(l, "version") {
                    version = Some(v);
                    continue; // 판 줄은 아래에서 바깥 의존만 되돌려 넣는다
                } else if l.starts_with("source = ") {
                    local = false;
                } else if l.starts_with("dependencies = [") {
                    in_deps = !l.trim_end().ends_with(']');
                }
                kept.push(l);
            }
            let (name, version) = (name?, version?);
            if !local {
                kept.push(&version);
            }
            pkgs.push(Pkg { name, version: version.clone(), text: kept.join("\n"), deps });
        }
        Some(Self { pkgs })
    }

    /// 작업 공간 패키지 `pkg`에서 닿는 패키지들의 글을 한 덩이로(없으면 `None`).
    #[must_use]
    pub fn closure_text(&self, pkg: &str) -> Option<String> {
        let start = self.find(pkg, None)?;
        let mut seen = BTreeSet::from([start]);
        let mut todo = vec![start];
        while let Some(i) = todo.pop() {
            for (n, v) in &self.pkgs[i].deps {
                let j = self.find(n, v.as_deref())?;
                if seen.insert(j) {
                    todo.push(j);
                }
            }
        }
        let mut texts: Vec<&str> = seen.iter().map(|&i| self.pkgs[i].text.as_str()).collect();
        texts.sort_unstable();
        Some(texts.join("\n[[package]]\n"))
    }

    /// 이름(과 판)으로 찾는다. 판 없이 같은 이름이 둘이면 못 찾는다.
    fn find(&self, name: &str, version: Option<&str>) -> Option<usize> {
        let mut hits =
            self.pkgs.iter().enumerate().filter(|(_, p)| p.name == name && version.is_none_or(|v| p.version == v));
        let first = hits.next()?.0;
        hits.next().is_none().then_some(first)
    }
}

/// `key = "값"` 줄의 값.
fn value(line: &str, key: &str) -> Option<String> {
    let rest = line.strip_prefix(key)?.trim_start().strip_prefix('=')?.trim();
    Some(rest.trim_matches('"').to_string())
}

/// 두 lock 사이에 닿는 패키지 묶음이 달라진 모듈들. 어느 쪽이든 못 읽으면 `None`(전체로 본다).
#[must_use]
pub fn changed_modules(old: &str, new: &str, modules: &[(String, String)]) -> Option<BTreeSet<String>> {
    let (old, new) = (Lock::parse(old)?, Lock::parse(new)?);
    let mut out = BTreeSet::new();
    for (m, pkg) in modules {
        // 한쪽에만 있는 크레이트(새로 생기거나 지운 것)는 그 Cargo.toml 변경이 따로 잡는다.
        if old.closure_text(pkg) != new.closure_text(pkg) {
            out.insert(m.clone());
        }
    }
    Some(out)
}

/// `start` 커밋과 작업 트리의 `Cargo.lock` 사이에 닿는 패키지 묶음이 달라진 크레이트들(못 읽으면 `Err` = 전체).
pub fn touched(repo: &Repo, start: &str, existing: &[String]) -> Result<BTreeSet<String>, String> {
    let old = git::run(&repo.root, &["show", &format!("{start}:Cargo.lock")]);
    let now = util::read(&repo.root.join("Cargo.lock")).unwrap_or_default();
    let mods: Vec<(String, String)> = existing.iter().map(|m| (m.clone(), model::package(m))).collect();
    let changed = old.ok().then(|| changed_modules(&old.stdout, &now, &mods)).flatten();
    changed.ok_or_else(|| "Cargo.lock 을 읽지 못함".into())
}

/// 모듈 → 그 lock 묶음 글 캐시(지문에 쓴다).
#[derive(Default)]
pub struct Closures {
    by_lock: BTreeMap<String, Option<Lock>>,
}

impl Closures {
    /// lock 객체 `id`(글 `text`를 늦게 읽는다)에서 `pkg`의 묶음 글. 못 읽으면 lock 전체 글.
    pub fn get(&mut self, id: &str, text: impl FnOnce() -> String, pkg: &str) -> String {
        let mut whole = None;
        let lock = self.by_lock.entry(id.to_string()).or_insert_with(|| {
            let t = text();
            let l = Lock::parse(&t);
            whole = Some(t);
            l
        });
        match lock.as_ref().and_then(|l| l.closure_text(pkg)) {
            Some(c) => c,
            None => whole.unwrap_or_else(|| format!("lock 전체 {id}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lock(serde: &str, ours: &str) -> String {
        format!(
            "version = 4\n\n[[package]]\nname = \"pi-a\"\nversion = \"{ours}\"\ndependencies = [\n \"serde\",\n]\n\n\
             [[package]]\nname = \"pi-b\"\nversion = \"{ours}\"\n\n\
             [[package]]\nname = \"serde\"\nversion = \"{serde}\"\nsource = \"registry+x\"\nchecksum = \"c{serde}\"\n"
        )
    }

    fn mods() -> Vec<(String, String)> {
        vec![("a".into(), "pi-a".into()), ("b".into(), "pi-b".into())]
    }

    #[test]
    fn only_crates_reaching_the_bumped_package_change() {
        let got = changed_modules(&lock("1.0.0", "0.1.0"), &lock("1.0.1", "0.1.0"), &mods());
        assert_eq!(got, Some(BTreeSet::from(["a".to_string()])));
    }

    #[test]
    fn own_version_bump_changes_nothing() {
        let got = changed_modules(&lock("1.0.0", "0.1.0"), &lock("1.0.0", "0.1.1"), &mods());
        assert_eq!(got, Some(BTreeSet::new()));
    }

    #[test]
    fn versioned_dependency_names_pick_the_right_package() {
        let text = "[[package]]\nname = \"pi-a\"\nversion = \"0.1.0\"\ndependencies = [\n \"rand 0.9.0\",\n]\n\n\
                    [[package]]\nname = \"rand\"\nversion = \"0.8.5\"\nsource = \"r\"\n\n\
                    [[package]]\nname = \"rand\"\nversion = \"0.9.0\"\nsource = \"r\"\n";
        let c = Lock::parse(text).and_then(|l| l.closure_text("pi-a")).unwrap_or_default();
        assert!(c.contains("0.9.0") && !c.contains("0.8.5"), "{c}");
    }

    #[test]
    fn unreadable_lock_means_everything() {
        let bad = "[[package]]\nname = \"pi-a\"\n"; // 판 줄이 없다
        assert_eq!(changed_modules(bad, &lock("1.0.0", "0.1.0"), &mods()), None);
    }
}
