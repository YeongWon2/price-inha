//! verify 가 읽는 계획(셸 대입문의 값들). 옛 affected.py 의 `full_plan` · `plan`.

use std::collections::{BTreeMap, BTreeSet};

use super::cache::passed;
use super::graph::{
    Class, Data, Graph, classify, closure, existing_modules, file_refs, forward_graph,
    module_order, reverse_graph,
};
use super::sys::{Ctx, digest};
use super::web::{WebPlan, web_plan};
use super::{RISK, ROOT_INPUTS, rule_inputs};

/// 차례를 지키는 열쇠 = 값 목록(파이썬 dict 처럼 같은 열쇠는 그 자리에서 바뀐다).
#[derive(Default)]
pub struct Out(pub Vec<(String, String)>);

impl Out {
    fn put(&mut self, k: impl Into<String>, v: impl Into<String>) {
        let (k, v) = (k.into(), v.into());
        match self.0.iter_mut().find(|(x, _)| *x == k) {
            Some(slot) => slot.1 = v,
            None => self.0.push((k, v)),
        }
    }

    /// 열쇠의 값.
    pub fn get(&self, k: &str) -> Option<&str> {
        self.0.iter().find(|(x, _)| x == k).map(|(_, v)| v.as_str())
    }
}

/// 한 계획의 재료.
struct Scope<'a> {
    data: Data,
    all: bool,
    focus: &'a [String],
    wip: &'a [String],
    fwd: Graph,
    refs: Graph,
    why: BTreeMap<String, String>,
    tree: String,
}

fn rust_fp(ctx: &mut Ctx, sc: &Scope, m: &str) -> String {
    let mut deps = closure([&m.to_string()], &sc.fwd);
    deps.extend(sc.refs.get(m).into_iter().flatten().cloned());
    let mut paths: Vec<String> = deps.iter().map(|d| format!("crates/{d}")).collect();
    paths.extend(ROOT_INPUTS.iter().map(|s| s.to_string()));
    paths.extend(rule_inputs());
    let mut parts = ctx.path_ids(&sc.tree, &paths);
    parts.push(ctx.tool(&["rustc", "-vV"]));
    parts.push(ctx.tool(&["cargo", "-V"]));
    digest(&parts)
}

fn web_fp(ctx: &mut Ctx, tree: &str, m: &str) -> String {
    let mut paths = vec![
        format!("crates/{m}/web"),
        format!("crates/{m}/tests/web"),
        format!("crates/{m}/tests/e2e"),
    ];
    paths.extend(rule_inputs());
    let mut parts = ctx.path_ids(tree, &paths);
    parts.push(ctx.tool(&["node", "-v"]));
    digest(&parts)
}

/// 모듈마다 시험을 도는 까닭.
fn reasons(sc: &Scope, rev: &Graph) -> BTreeMap<String, String> {
    let data = &sc.data;
    let mut why = BTreeMap::new();
    for c in &data.code {
        let r = if sc.all { "전체" } else { "코드가 바뀜" };
        why.insert(c.clone(), r.to_string());
    }
    for c in &data.test {
        why.entry(c.clone())
            .or_insert_with(|| "시험만 바뀜(그 크레이트만)".to_string());
    }
    let have: BTreeSet<String> = why.keys().cloned().collect();
    for c in closure(&data.code, rev).difference(&have) {
        let src: Vec<&str> = data
            .code
            .iter()
            .filter(|x| closure([*x], rev).contains(c))
            .map(String::as_str)
            .collect();
        why.insert(c.clone(), format!("기댐({})", src.join(", ")));
    }
    let mut ref_users = Graph::new();
    for (user, targets) in &sc.refs {
        for t in targets {
            ref_users.entry(t.clone()).or_default().insert(user.clone());
        }
    }
    for c in data.code.union(&data.test) {
        for u in ref_users.get(c).into_iter().flatten() {
            why.entry(u.clone())
                .or_insert_with(|| format!("{c} 의 파일을 읽음"));
        }
    }
    for r in RISK.iter().map(|r| r.to_string()) {
        if data.existing.contains(&r) && !sc.wip.contains(&r) && !data.code.contains(&r) {
            let reach = closure([&r], &sc.fwd);
            let hit: Vec<String> = reach.intersection(&data.code).cloned().collect();
            if !hit.is_empty() {
                why.insert(
                    r,
                    format!("돈 · 안전 — {} 에 기댐(늘 돈다)", hit.join(", ")),
                );
            }
        }
    }
    for f in sc.focus {
        why.entry(f.clone())
            .or_insert_with(|| "이 노드의 모듈".to_string());
    }
    for w in sc.wip {
        why.remove(w);
    }
    why
}

/// 전체 범위 자료: 모든 모듈 · 화면 전부.
fn full_data(ctx: &Ctx) -> Result<Data, String> {
    let existing = existing_modules(&ctx.root)?;
    Ok(Data {
        files: None,
        code: existing.iter().cloned().collect(),
        test: BTreeSet::new(),
        ignored: BTreeMap::new(),
        order: module_order(&ctx.root)?,
        existing,
    })
}

/// 계획: (열쇠 = 값들, 알림 줄들). 그래프를 못 읽으면 전체로 다시 한다.
pub fn plan(
    ctx: &mut Ctx,
    base: &str,
    focus: &[String],
    wip: &[String],
    full: bool,
) -> Result<(Out, Vec<String>), String> {
    let mut full = full;
    loop {
        let mut notes = Vec::new();
        let mut why_all = full.then(|| "전체 검사".to_string());
        let mut got = None;
        if !full {
            match classify(ctx, base, focus, wip)? {
                Class::All(w) => why_all = Some(w),
                Class::Some(d) => got = Some(d),
            }
        }
        let data = match (got, &why_all) {
            (Some(d), None) => d,
            (_, w) => {
                let w = w.clone().unwrap_or_default();
                notes.push(format!("범위: 전체 — {w}"));
                full_data(ctx)?
            }
        };
        let (rev, fwd) = match (
            reverse_graph(&ctx.root),
            forward_graph(&ctx.root, &data.existing),
        ) {
            (Some(r), Some(f)) => (r, f),
            (_, _) if why_all.is_none() => {
                full = true;
                continue;
            }
            (r, f) => {
                let all: BTreeSet<String> = data.existing.iter().cloned().collect();
                let every = || {
                    data.existing
                        .iter()
                        .map(|m| (m.clone(), all.clone()))
                        .collect()
                };
                (r.unwrap_or_default(), f.unwrap_or_else(every))
            }
        };
        let refs = file_refs(&ctx.root, &data.existing);
        let mut sc = Scope {
            data,
            all: why_all.is_some(),
            focus,
            wip,
            fwd,
            refs,
            why: BTreeMap::new(),
            tree: String::new(),
        };
        sc.why = reasons(&sc, &rev);
        sc.tree = ctx.work_tree();
        let mut out = Out::default();
        rust_units(ctx, &sc, &mut out, &mut notes);
        static_units(ctx, &sc, &mut out, &mut notes);
        web_mods(ctx, &sc, &mut out, &mut notes)?;
        return Ok((out, notes));
    }
}

/// Rust 시험 · clippy 단위와 캐시.
fn rust_units(ctx: &mut Ctx, sc: &Scope, out: &mut Out, notes: &mut Vec<String>) {
    let tests: Vec<String> = sc
        .data
        .order
        .iter()
        .filter(|m| sc.why.contains_key(*m))
        .cloned()
        .collect();
    for (c, reason) in &sc.data.ignored {
        notes.push(format!("- 범위 밖: {c} — {reason}"));
    }
    let (mut run_tests, mut run_clippy) = (Vec::new(), Vec::new());
    for m in &tests {
        let fp = rust_fp(ctx, sc, m);
        out.put(format!("FP_{m}"), fp.clone());
        let why = sc.why.get(m).map_or("", String::as_str);
        for (unit, label) in [("test", "3 테스트"), ("clippy", "2 clippy")] {
            if let Some(at) = passed(ctx, &format!("{unit}:{m}"), &fp, None) {
                let short: String = fp.chars().take(8).collect();
                notes.push(format!(
                    "캐시: {label} {m} — 같은 입력으로 {at} 통과 (지문 {short}, {why})"
                ));
            } else if unit == "test" {
                run_tests.push(m.clone());
            } else {
                run_clippy.push(m.clone());
            }
        }
        if run_tests.contains(m) {
            notes.push(format!("  시험 {m}: {why}"));
        }
    }
    for m in &sc.data.existing {
        if !sc.why.contains_key(m) && !sc.wip.contains(m) {
            notes.push(format!("건너뜀: 3 테스트 {m} — 까닭(영향 없음)"));
        }
    }
    out.put("MODE", if sc.all { "full" } else { "affected" });
    out.put("TEST_MODS", run_tests.join(" "));
    out.put("CLIPPY_MODS", run_clippy.join(" "));
    out.put("ALL_TEST_MODS", tests.join(" "));
}

/// 모양(fmt) · 정적 검사 모듈 · 설치 스크립트 단위.
fn static_units(ctx: &mut Ctx, sc: &Scope, out: &mut Out, notes: &mut Vec<String>) {
    let mut fmt_paths = vec!["crates".to_string()];
    fmt_paths.extend(rule_inputs());
    let mut parts = ctx.path_ids(&sc.tree, &fmt_paths);
    parts.push(ctx.tool(&["rustfmt", "-V"]));
    let fmt_fp = digest(&parts);
    let fmt_at = passed(ctx, "fmt", &fmt_fp, None);
    if let Some(at) = &fmt_at {
        notes.push(format!(
            "캐시: 1 모양 (cargo fmt) — 같은 입력으로 {at} 통과"
        ));
    }
    let statics: Vec<&str> = sc
        .data
        .existing
        .iter()
        .filter(|m| !sc.wip.contains(m))
        .map(String::as_str)
        .collect();
    out.put("STATIC_MODS", statics.join(" "));
    out.put("WIP", sc.wip.join(" "));
    out.put("FOCUS", sc.focus.join(" "));
    out.put("FP_FMT", fmt_fp);
    out.put("FMT", if fmt_at.is_some() { "done" } else { "run" });
    let mut inst = vec!["install.sh".to_string(), "install.ps1".to_string()];
    inst.extend(rule_inputs());
    let install_fp = digest(&ctx.path_ids(&sc.tree, &inst));
    out.put("FP_INSTALL", install_fp.clone());
    let at = if sc.all {
        passed(ctx, "install", &install_fp, None)
    } else {
        None
    };
    let inst_state = match (&at, sc.all) {
        (_, false) => "none",
        (Some(_), true) => "done",
        (None, true) => "run",
    };
    out.put("INSTALL", inst_state);
    if let Some(at) = at {
        notes.push(format!(
            "캐시: 11 설치 스크립트 시험 — 같은 입력으로 {at} 통과"
        ));
    }
}

/// 화면 모듈들.
fn web_mods(
    ctx: &mut Ctx,
    sc: &Scope,
    out: &mut Out,
    notes: &mut Vec<String>,
) -> Result<(), String> {
    let webs: Vec<String> = sc
        .data
        .existing
        .iter()
        .filter(|m| {
            ctx.root
                .join(format!("crates/{m}/web/package.json"))
                .is_file()
                && !sc.wip.contains(m)
        })
        .cloned()
        .collect();
    out.put("WEB_MODS", webs.join(" "));
    for m in &webs {
        let wp = match &sc.data.files {
            Some(files) if !sc.all => web_plan(&ctx.root, m, files, notes)?,
            _ => WebPlan {
                vitest: "all".into(),
                vfiles: Vec::new(),
                build: true,
                e2e: "all".into(),
                specs: Vec::new(),
            },
        };
        web_units(ctx, sc, m, &wp, out, notes);
    }
    Ok(())
}

/// 화면 모듈 하나의 검사 단위(tsc · lint · vitest · build · e2e)와 캐시.
fn web_units(
    ctx: &mut Ctx,
    sc: &Scope,
    m: &str,
    wp: &WebPlan,
    out: &mut Out,
    notes: &mut Vec<String>,
) {
    let fpw = web_fp(ctx, &sc.tree, m);
    let fpe = digest(&[fpw.clone(), rust_fp(ctx, sc, m)]);
    out.put(format!("FPW_{m}"), fpw.clone());
    out.put(format!("FPE_{m}"), fpe.clone());
    for (unit, label) in [
        ("tsc", "3w 화면 형 검사 (tsc)"),
        ("lint", "3l 화면 린트 (eslint)"),
    ] {
        let at = passed(ctx, &format!("{unit}:{m}"), &fpw, None);
        let state = if at.is_some() { "done" } else { "run" };
        out.put(format!("{}_{m}", unit.to_uppercase()), state);
        if let Some(at) = at {
            notes.push(format!("캐시: {label}: {m} — 같은 입력으로 {at} 통과"));
        }
    }
    let star = vec!["*".to_string()];
    let mut v = wp.vitest.as_str();
    let items = if v == "all" { &star } else { &wp.vfiles };
    if v != "none"
        && let Some(at) = passed(ctx, &format!("vitest:{m}"), &fpw, Some(items))
    {
        notes.push(format!(
            "캐시: 3w 화면 시험 (vitest): {m} — 같은 입력으로 {at} 통과"
        ));
        v = "done";
    }
    out.put(format!("VITEST_{m}"), v);
    out.put(format!("VFILES_{m}"), wp.vfiles.join(" "));
    let mut b = if wp.build { "run" } else { "none" };
    if b == "run"
        && let Some(at) = passed(ctx, &format!("build:{m}"), &fpw, None)
    {
        notes.push(format!(
            "캐시: 3w 화면 빌드 · dist 대조: {m} — 같은 입력(소스 · 커밋된 dist)으로 {at} 통과"
        ));
        b = "done";
    }
    out.put(format!("BUILD_{m}"), b);
    let mut e = wp.e2e.as_str();
    if e == "specs" && wp.specs.is_empty() {
        e = "none";
    }
    let items = if e == "all" { &star } else { &wp.specs };
    if e != "none"
        && let Some(at) = passed(ctx, &format!("e2e:{m}"), &fpe, Some(items))
    {
        notes.push(format!(
            "캐시: 3e 브라우저 e2e: {m} — 같은 입력(화면 · 서버)으로 {at} 통과"
        ));
        e = "done";
    }
    out.put(format!("E2E_{m}"), e);
    out.put(format!("SPECS_{m}"), wp.specs.join(" "));
    if v == "none" {
        notes.push(format!(
            "건너뜀: 3w 화면 시험 (vitest): {m} — 까닭(영향 없음: 화면 · 화면 시험 파일이 안 바뀜)"
        ));
    }
    if b == "none" {
        notes.push(format!(
            "건너뜀: 3w 화면 빌드 · dist 대조: {m} — 까닭(영향 없음: web/ 이 안 바뀜)"
        ));
    }
    if e == "none" {
        notes.push(format!(
            "건너뜀: 3e 브라우저 e2e: {m} — 까닭(영향 없음: 화면 · HTTP 경로 · e2e 시험이 안 바뀜)"
        ));
    }
}
