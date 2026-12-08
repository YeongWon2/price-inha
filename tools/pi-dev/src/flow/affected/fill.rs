//! 계획 채우기: 모듈마다 지문 · 캐시를 보고 돌릴 것과 건너뛸 것을 정한다.

use std::collections::{BTreeMap, BTreeSet};

use super::fp::{self, Cache, Ids, Tools};
use super::items::{self, Pick};
use super::measured;
use super::web::{self, WebPlan};
use super::{CODE_CHANGED, Ctx, Graph, OUTSIDE_READ, Plan, REV_DEP, TEST_ONLY, WEB_ONLY, graph, targets};

type Reach = BTreeMap<String, Pick>;

/// 단위 시험 대상 — 실측 기록은 통합 시험 대상(`tests/`)만 잰다.
const UNIT: [&str; 3] = ["lib", "bins", "doc"];

/// 실측 기록과 이번에 바뀐 Rust 파일.
struct Sel<'a> {
    ms: Option<measured::Store>,
    changed: Vec<String>,
    fwd: &'a Graph,
    /// 모듈 → 기록이 없거나 낡아 판정하지 못한 대상(그 모듈을 한 번이라도 쟀을 때만).
    stale: BTreeMap<String, Vec<String>>,
}

impl Sel<'_> {
    /// 기댄 크레이트 밖의 변경은 그 시험 바이너리에 들 수 없어 보지 않는다.
    fn untouched(&mut self, m: &str, t: &str) -> bool {
        let Some(s) = self.ms.as_mut() else { return false };
        let deps = graph::closure(&[m], self.fwd);
        let mine: Vec<String> =
            self.changed.iter().filter(|f| f.split('/').nth(1).is_some_and(|c| deps.contains(c))).cloned().collect();
        s.set_deps(deps);
        let out = s.untouched(m, t, &mine);
        if !out && s.stale(m, t) {
            self.stale.entry(m.to_string()).or_default().push(t.to_string());
        }
        out
    }
}
use crate::core::util;
use crate::model;

/// 주석 · 공백만 바뀐 파일을 알린다 — 그 크레이트는 시험을 돌지 않아도 clippy는 본다(결정 20).
fn quiet_notes(p: &mut Plan, quiet: &BTreeMap<String, Vec<String>>) {
    for f in quiet.values().flatten() {
        p.notes
            .push(format!("- 코드 영향 없음(주석 · 공백만 바뀜): {f} — 시험은 결과가 같아 건너뛰고 clippy · 모양만"));
    }
}

/// 시험 없이 clippy만 도는 까닭(주석만 바뀜 · clippy.toml이 바뀜).
fn lint_why(quiet: &BTreeMap<String, Vec<String>>, m: &str) -> &'static str {
    if quiet.contains_key(m) { "주석 · 공백만 바뀜(clippy만)" } else { "clippy.toml 이 바뀜(clippy만)" }
}

impl Ctx<'_> {
    pub(super) fn fill(&self, p: &mut Plan) {
        let root = &self.repo.root;
        let d = self.data;
        let refs = graph::file_refs(root, &d.existing);
        let why = self.reasons(&refs, &graph::file_ref_paths(root, &d.existing));
        let tests: Vec<String> = d.order.iter().filter(|m| why.contains_key(*m)).cloned().collect();
        let tree = fp::work_tree(root);
        let cache = Cache::load(self.repo, self.o.no_cache);
        let (mut ids, mut tools) = (Ids::default(), Tools::default());
        for (c, reason) in &d.ignored {
            p.notes.push(format!("- 범위 밖: {c} — {reason}"));
        }
        let (mut run_tests, mut run_clippy) = (Vec::new(), Vec::new());
        let reach = self.reach();
        quiet_notes(p, &d.quiet);
        let mut sel = self.selector(&tree);
        let lint_only =
            |m: &String| (d.clippy_all || d.quiet.contains_key(m)) && !why.contains_key(m) && !self.o.wip.contains(m);
        let clippy_toml = ids.get(root, &tree, &["clippy.toml"]).concat();
        for m in d.order.iter().filter(|m| why.contains_key(*m) || (lint_only(m) && d.existing.contains(m))) {
            let f = self.rust_fp(&mut ids, &mut tools, &tree, m, &refs);
            let fc = util::digest(&[f.as_str(), clippy_toml.as_str()]);
            p.set(format!("FP_{m}"), f.clone());
            p.set(format!("FPC_{m}"), fc.clone());
            let why_m = why.get(m).map_or(lint_why(&d.quiet, m), String::as_str);
            let units = [("test", "3 테스트", &mut run_tests, &f), ("clippy", "2 clippy", &mut run_clippy, &fc)];
            for (unit, label, list, f) in units {
                if unit == "test" && lint_only(m) {
                    continue;
                }
                if let Some(at) = cache.passed(&format!("{unit}:{m}"), f, None) {
                    p.notes.push(format!("캐시: {label} {m} — 같은 입력으로 {at} 통과 (지문 {}, {why_m})", &f[..8]));
                } else {
                    list.push(m.clone());
                }
            }
            // 시험이 캐시여도 clippy가 돌면 대상을 고른다 — 고르지 않으면 clippy가 크레이트 전체를 본다.
            if lint_only(m) {
                p.notes.push(format!("  clippy {m}: {why_m}"));
            } else if run_tests.contains(m) || run_clippy.contains(m) {
                self.pick_targets(p, [&mut run_tests, &mut run_clippy], m, why_m, &reach, &mut sel);
            }
        }
        for m in &d.existing {
            if !why.contains_key(m) && !self.o.wip.contains(m) {
                p.notes.push(format!("건너뜀: 3 테스트 {m} — 까닭(영향 없음)"));
            }
        }
        let mut fmt_parts = ids.get(root, &tree, &inputs(&["crates"], &fp::RUST_RUN));
        fmt_parts.push(tools.version(root, &["rustfmt", "-V"]));
        let fmt_fp = util::digest(&fmt_parts);
        let fmt_at = cache.passed("fmt", &fmt_fp, None);
        if let Some(at) = &fmt_at {
            p.notes.push(format!("캐시: 1 모양 (cargo fmt) — 같은 입력으로 {at} 통과"));
        }
        let wip = &self.o.wip;
        p.set("MODE", if self.why_all.is_some() { "full" } else { "affected" });
        p.set("TEST_MODS", run_tests.join(" "));
        p.set("CLIPPY_MODS", run_clippy.join(" "));
        p.set("ALL_TEST_MODS", tests.join(" "));
        p.set("STATIC_MODS", d.existing.iter().filter(|m| !wip.contains(m)).cloned().collect::<Vec<_>>().join(" "));
        p.set("WIP", wip.join(" "));
        p.set("FOCUS", self.o.focus.join(" "));
        p.set("FP_FMT", fmt_fp);
        p.set("FMT", if fmt_at.is_some() { "done" } else { "run" });
        self.install_unit(p, &mut ids, &tree, &cache);
        self.pidev_unit(p, &mut ids, &mut tools, &tree, &cache);
        let webs: Vec<String> =
            d.existing.iter().filter(|m| model::web_dir(self.repo, m).is_some() && !wip.contains(m)).cloned().collect();
        p.set("WEB_MODS", webs.join(" "));
        let mut env = Env { cache: &cache, ids: &mut ids, tools: &mut tools, tree: &tree, refs: &refs };
        for m in &webs {
            self.web_unit(p, m, &mut env);
        }
    }

    /// 코드가 바뀐 크레이트 · 기대는 크레이트: 바뀐 항목 이름에 닿는 시험 대상만(결정 13).
    fn reach(&self) -> Reach {
        if self.why_all.is_some() {
            return BTreeMap::new();
        }
        let d = self.data;
        let i = items::Input { files: &d.files, start: &d.start, code: &d.code, whole: &d.deps, fwd: self.fwd };
        items::pick(&self.repo.root, &d.order, &i)
    }

    /// 실측 기록(결정 24): 이름 도달이 고른 대상 중 바뀐 줄을 지나지 않는 대상을 뺀다.
    fn selector(&self, tree: &str) -> Sel<'_> {
        let d = self.data;
        let ms = if self.why_all.is_some() { None } else { measured::Store::open(self.repo, tree, &d.start) };
        let quiet: BTreeSet<&String> = d.quiet.values().flatten().collect();
        let changed = d
            .files
            .iter()
            .filter(|f| f.starts_with("crates/") && f.ends_with(".rs") && !quiet.contains(f))
            .cloned()
            .collect();
        Sel { ms, changed, fwd: self.fwd, stale: BTreeMap::new() }
    }

    /// 설치 스크립트 시험(11): 전체 범위이거나 그 입력(설치 스크립트 · 그 시험이 쓰는 검사기 파일)이 바뀌면 돈다.
    fn install_unit(&self, p: &mut Plan, ids: &mut Ids, tree: &str, cache: &Cache) {
        let root = &self.repo.root;
        let mut ins = vec!["install.sh".to_string(), "install.ps1".to_string()];
        ins.extend(super::checker::module_files(root, &["flow", "install_test"]));
        let f = util::digest(&ids.get(root, tree, &ins));
        p.set("FP_INSTALL", f.clone());
        let at = cache.passed("install", &f, None);
        let install = match (self.why_all.is_some() || self.side.install, &at) {
            (false, _) => "none",
            (true, Some(_)) => "done",
            (true, None) => "run",
        };
        p.set("INSTALL", install);
        if let (Some(at), "done") = (&at, install) {
            p.notes.push(format!("캐시: 11 설치 스크립트 시험 — 같은 입력으로 {at} 통과"));
        }
    }

    /// 검사기 파일이 바뀌었으면 검사기 시험(`cargo test`)을 돌린다(`PIDEV`: run · done · none).
    /// 크레이트 시험은 다시 돌지 않는다 — 검사기는 그 결과를 바꾸지 않고, 명령을 만드는 파일만 그 지문에 든다.
    fn pidev_unit(&self, p: &mut Plan, ids: &mut Ids, tools: &mut Tools, tree: &str, cache: &Cache) {
        let changed = &self.side.checker;
        if changed.is_empty() {
            p.set("PIDEV", "none");
            return;
        }
        let root = &self.repo.root;
        let ins = ["tools/pi-dev/src", "tools/pi-dev/tests", "tools/pi-dev/Cargo.toml", "tools/pi-dev/Cargo.lock"];
        let mut parts = ids.get(root, tree, &ins);
        parts.push(tools.version(root, &["rustc", "-vV"]));
        let f = util::digest(&parts);
        p.set("FP_PIDEV", f.clone());
        let shown: Vec<&str> = changed.iter().take(5).map(String::as_str).collect();
        let more = if changed.len() > 5 { format!(" 외 {}개", changed.len() - 5) } else { String::new() };
        p.notes
            .push(format!("  검사기 파일이 바뀜: {}{more} — 0b 검사기 시험(크레이트 시험은 그대로)", shown.join(" ")));
        if let Some(at) = cache.passed("pidev", &f, None) {
            p.notes.push(format!("캐시: 0b 검사기 시험 — 같은 입력으로 {at} 통과"));
            p.set("PIDEV", "done");
        } else {
            p.set("PIDEV", "run");
        }
    }

    /// 돌릴 시험 모듈 `m`의 까닭과 시험 대상(`TARGETS_<m>`)을 적는다. 돌릴 대상이 없으면 목록에서 뺀다.
    fn pick_targets(
        &self,
        p: &mut Plan,
        runs: [&mut Vec<String>; 2],
        m: &str,
        why: &str,
        reach: &Reach,
        sel: &mut Sel<'_>,
    ) {
        let mut dropped = Vec::new();
        let picked = self.test_targets(m, why, reach, sel, &mut dropped);
        if !dropped.is_empty() {
            p.notes.push(format!(
                "  실측 기록으로 뺀 시험 {m}: {}개 — 바뀐 줄을 지나지 않음: {}",
                dropped.len(),
                dropped.join(" ")
            ));
        }
        if let Some(old) = sel.stale.remove(m) {
            p.notes.push(format!(
                "  실측 기록이 없거나 낡아 판정 못 한 시험 {m}: {}개 — `cargo pi measure {m}`로 다시 재면 더 뺄 수 있다",
                old.len()
            ));
        }
        match picked {
            Some(t) if t.is_empty() => {
                for r in runs {
                    r.retain(|x| x != m);
                }
                p.notes.push(format!(
                    "건너뜀: 3 테스트 · 2 clippy {m} — 까닭(돌릴 시험 대상이 없음: 바뀐 항목 · 시험 · 읽는 파일에 닿지 않음)"
                ));
            }
            Some(t) => {
                p.notes.push(format!("  시험 {m}: {why} — 대상 {}개만: {}", t.len(), t.join(" ")));
                p.set(format!("TARGETS_{m}"), t.join(" "));
            }
            None => p.notes.push(format!("  시험 {m}: {why}")),
        }
    }

    /// 시험만 바뀐 크레이트면 바뀐 시험 대상들, 거기에 바뀐 바깥 파일을 읽는 대상들(모르면 `None` = 전부).
    fn test_targets(
        &self,
        m: &str,
        why: &str,
        reach: &Reach,
        sel: &mut Sel<'_>,
        dropped: &mut Vec<String>,
    ) -> Option<Vec<String>> {
        if self.why_all.is_some() {
            return None;
        }
        let root = &self.repo.root;
        let narrow = why == CODE_CHANGED || why.starts_with(REV_DEP);
        let mut t: BTreeSet<String> = match why {
            TEST_ONLY => targets::for_tests(root, m, &self.data.files)?.into_iter().collect(),
            OUTSIDE_READ | WEB_ONLY => BTreeSet::new(),
            _ if narrow => BTreeSet::new(),
            _ => return None, // 돈 · 안전 · 공통 의존 · 파일을 읽음 — 전부
        };
        // 바뀐 항목에 닿는 대상(시험만 바뀐 크레이트도 기댄 크레이트가 바뀌었으면 더한다). 전체면 None.
        match reach.get(m) {
            Some(Pick::Whole) => return None,
            Some(Pick::Targets(x)) => {
                for n in x {
                    if t.contains(n) || UNIT.contains(&n.as_str()) || !sel.untouched(m, n) {
                        t.insert(n.clone());
                    } else {
                        dropped.push(n.clone());
                    }
                }
            }
            None => {}
        }
        // 화면 소스가 바뀌었으면 web 경로를 글로 담은 대상(화면 파일을 읽는 시험).
        if self.data.web.contains(m) {
            t.extend(targets::readers_of(root, m, "web"));
        }
        let reads = self.outside.get(m);
        for f in self.data.outside.iter().filter(|f| reads.is_some_and(|r| r.contains(*f))) {
            t.extend(targets::readers_of(root, m, targets::file_name(f)));
        }
        dropped.retain(|n| !t.contains(n)); // 파일을 읽어 다시 고른 대상은 뺀 것이 아니다
        Some(t.into_iter().collect())
    }

    fn web_unit(&self, p: &mut Plan, m: &str, env: &mut Env<'_>) {
        let root = &self.repo.root;
        let wp =
            if self.why_all.is_some() { WebPlan::all() } else { web::plan(root, m, &self.data.files, &mut p.notes) };
        let w = [format!("crates/{m}/web"), format!("crates/{m}/tests/web"), format!("crates/{m}/tests/e2e")];
        let mut parts =
            env.ids.get(root, env.tree, &inputs(&w.iter().map(String::as_str).collect::<Vec<_>>(), &fp::WEB_RUN));
        parts.push(env.tools.version(root, &["node", "-v"]));
        let fpw = util::digest(&parts);
        let fpe = util::digest(&[fpw.clone(), self.rust_fp(env.ids, env.tools, env.tree, m, env.refs)]);
        p.set(format!("FPW_{m}"), fpw.clone());
        p.set(format!("FPE_{m}"), fpe.clone());
        for (unit, label) in [("tsc", "3w 화면 형 검사 (tsc)"), ("lint", "3l 화면 린트 (eslint)")] {
            let at = env.cache.passed(&format!("{unit}:{m}"), &fpw, None);
            p.set(format!("{}_{m}", unit.to_uppercase()), if at.is_some() { "done" } else { "run" });
            if let Some(at) = at {
                p.notes.push(format!("캐시: {label}: {m} — 같은 입력으로 {at} 통과"));
            }
        }
        let star = vec!["*".to_string()];
        let mut v = wp.vitest;
        if v != "none" {
            let items = if v == "all" { &star } else { &wp.vfiles };
            if let Some(at) = env.cache.passed(&format!("vitest:{m}"), &fpw, Some(items)) {
                p.notes.push(format!("캐시: 3w 화면 시험 (vitest): {m} — 같은 입력으로 {at} 통과"));
                v = "done";
            }
        }
        p.set(format!("VITEST_{m}"), v);
        p.set(format!("VFILES_{m}"), wp.vfiles.join(" "));
        let mut b = if wp.build { "run" } else { "none" };
        if b == "run"
            && let Some(at) = env.cache.passed(&format!("build:{m}"), &fpw, None)
        {
            p.notes.push(format!("캐시: 3w 화면 빌드 · dist 대조: {m} — 같은 입력(소스 · 커밋된 dist)으로 {at} 통과"));
            b = "done";
        }
        p.set(format!("BUILD_{m}"), b);
        let mut e = if wp.e2e == "specs" && wp.specs.is_empty() { "none" } else { wp.e2e };
        if e != "none" {
            let items = if e == "all" { &star } else { &wp.specs };
            if let Some(at) = env.cache.passed(&format!("e2e:{m}"), &fpe, Some(items)) {
                p.notes.push(format!("캐시: 3e 브라우저 e2e: {m} — 같은 입력(화면 · 서버)으로 {at} 통과"));
                e = "done";
            }
        }
        p.set(format!("E2E_{m}"), e);
        p.set(format!("SPECS_{m}"), wp.specs.join(" "));
        if v == "none" {
            p.notes
                .push(format!("건너뜀: 3w 화면 시험 (vitest): {m} — 까닭(영향 없음: 화면 · 화면 시험 파일이 안 바뀜)"));
        }
        if b == "none" {
            p.notes.push(format!("건너뜀: 3w 화면 빌드 · dist 대조: {m} — 까닭(영향 없음: web/ 이 안 바뀜)"));
        }
        if e == "none" {
            p.notes
                .push(format!("건너뜀: 3e 브라우저 e2e: {m} — 까닭(영향 없음: 화면 · HTTP 경로 · e2e 시험이 안 바뀜)"));
        }
    }
}

struct Env<'a> {
    cache: &'a Cache,
    ids: &'a mut Ids,
    tools: &'a mut Tools,
    tree: &'a str,
    refs: &'a Graph,
}

/// 경로들 + 그 검사의 명령을 만드는 검사기 파일.
fn inputs(first: &[&str], run: &[&str]) -> Vec<String> {
    first.iter().chain(run.iter()).map(|s| (*s).to_string()).collect()
}
