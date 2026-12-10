//! 화면(npm) 의존 이름(QMIT 결정 8): `crates/*/web/package.json`의 의존 이름이 `[web] allowed` 안인가.
//! `serde_json`은 `preserve_order` 없이 쓰므로 열쇠를 적힌 순서로 직접 모은다(옛 `json.loads`와 같은 순서).

use std::fmt;

use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};

use super::Ctx;
use super::py;

const SECTIONS: [&str; 4] = ["dependencies", "devDependencies", "optionalDependencies", "peerDependencies"];

/// 객체의 열쇠(적힌 순서, 겹치면 처음 자리). 배열이면 글 원소.
struct Keys(Vec<String>);

struct KeysVisitor;

impl<'de> Visitor<'de> for KeysVisitor {
    type Value = Keys;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("객체")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<Keys, A::Error> {
        let mut v: Vec<String> = Vec::new();
        while let Some(k) = m.next_key::<String>()? {
            m.next_value::<IgnoredAny>()?;
            if !v.contains(&k) {
                v.push(k);
            }
        }
        Ok(Keys(v))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Keys, A::Error> {
        let mut v = Vec::new();
        while let Some(x) = a.next_element::<String>()? {
            v.push(x);
        }
        Ok(Keys(v))
    }
}

impl<'de> Deserialize<'de> for Keys {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(KeysVisitor)
    }
}

/// package.json에서 의존 절들(같은 절이 겹치면 마지막 값).
struct Package(Vec<(String, Keys)>);

struct PackageVisitor;

impl<'de> Visitor<'de> for PackageVisitor {
    type Value = Package;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("package.json 객체")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<Package, A::Error> {
        let mut out: Vec<(String, Keys)> = Vec::new();
        while let Some(k) = m.next_key::<String>()? {
            if SECTIONS.contains(&k.as_str()) {
                let keys = m.next_value::<Keys>()?;
                out.retain(|(s, _)| s != &k);
                out.push((k, keys));
            } else {
                m.next_value::<IgnoredAny>()?;
            }
        }
        Ok(Package(out))
    }
}

impl<'de> Deserialize<'de> for Package {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_map(PackageVisitor)
    }
}

/// 모듈마다 감지한 화면 프로젝트의 `package.json`(경로 순, 결정 40).
fn package_files(ctx: &Ctx) -> Vec<(String, std::path::PathBuf)> {
    let proj = crate::core::project::of(&ctx.root);
    let mut out = Vec::new();
    for m in proj.modules.keys() {
        let Some(w) = proj.web_dir(&ctx.root, m) else { continue };
        let p = ctx.root.join(w).join("package.json");
        if p.exists()
            && let Some(r) = py::rel(&ctx.root, &p)
        {
            out.push((r, p));
        }
    }
    py::sort_paths(&mut out);
    out
}

/// ARCH-WEB-DEP.
pub fn check(ctx: &mut Ctx) -> Result<(), String> {
    let Some(web) = ctx.rules.get("web").cloned() else {
        return Ok(());
    };
    for (rel, path) in package_files(ctx) {
        let text = py::read(&path)?;
        let pkg: Package = serde_json::from_str(&text).map_err(|e| format!("{rel}: {e}"))?;
        for sec in SECTIONS {
            let Some((_, keys)) = pkg.0.iter().find(|(s, _)| s == sec) else {
                continue;
            };
            for dep in &keys.0 {
                if !web.need("allowed")?.contains(dep) {
                    ctx.report(
                        "ARCH-WEB-DEP",
                        &rel,
                        &format!(
                            "{sec} 의 {dep} 는 허용 목록([web] allowed)에 없는 새 화면 의존이다 — 새 바깥 의존은 사용자 승인으로만 더한다(QMIT 결정 8)"
                        ),
                        &format!(
                            "{dep} 를 더하지 말고 멈춰 조정자에게 알린다. 조정자가 사용자 승인을 받아 {} [web] allowed 에 더한다",
                            ctx.rules_file()
                        ),
                    );
                }
            }
        }
    }
    Ok(())
}
