//! 계획 채우기: 모듈마다 지문 · 캐시를 보고 돌릴 것과 건너뛸 것을 정한다.

use std::collections::{BTreeMap, BTreeSet};

use super::fp::{self, Cache, Ids, Tools};
use super::items::{self, Pick};
use super::measured;
use super::web::{self, WebPlan};
use super::{CODE_CHANGED, Ctx, Graph, Plan, READS, REV_DEP, TEST_ONLY, graph, targets};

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
    /// 바뀌지 않았는데 실측 기록이 없는 대상(`모듈/대상`) — 넓히지 않고 멈춘다.
    missing: Vec<String>,
}

impl Sel<'_> {
    /// 대상 `t`의 실측 기록이 있나(기록 폴더가 없으면 없다).
    fn has_record(&mut self, m: &str, t: &str) -> bool {
        self.ms.as_mut().is_some_and(|s| s.has_record(m, t))
    }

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
use crate::core::{git, util};

/// 주석 · 공백만 바뀐 파일을 알린다 — 그 크레이트는 시험을 돌지 않아도 clippy는 본다(결정 20).
fn quiet_notes(p: &mut Plan, quiet: &BTreeMap<String, Vec<String>>) {
    for f in quiet.values().flatten() {
        p.notes
            .push(format!("- 코드 영향 없음(주석 · 공백만 바뀜): {f} — 시험은 결과가 같아 건너뛰고 clippy · 모양만"));
    }
}

/// 시험 없이 clippy만 도는 까닭(주석만 바뀜 · 컴파일러 판 · Cargo.toml 공통 설정이 바뀜).
fn lint_why<'a>(quiet: &BTreeMap<String, Vec<String>>, build_all: Option<&'a str>, m: &str) -> &'a str {
    if quiet.contains_key(m) {
        "주석 · 공백만 바뀜(clippy만)"
    } else {
        build_all.unwrap_or("빌드 · 정적 분석만")
    }
}

impl Ctx<'_> {
    pub(super) fn fill(&self, p: &mut Plan) {
        let root = &self.repo.root;
        let d = self.data;
        let refs = graph::file_refs(root, &d.existing);
        let why = self.reasons();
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
        for f in &d.tool_cfg {
            p.notes.push(format!("- 도구 설정이 바뀜: {f} — 설정 보호 검사만(시험 · clippy 는 고르지 않음)"));
        }
        let mut sel = self.selector(&tree);
        let lint_only = |m: &String| {
            (d.build_all.is_some() || d.quiet.contains_key(m)) && !why.contains_key(m) && !self.o.wip.contains(m)
        };
        let clippy_toml = ids.get(root, &tree, &["clippy.toml"]).concat();
        for m in d.order.iter().filter(|m| why.contains_key(*m) || (lint_only(m) && d.existing.contains(m))) {
            let f = self.rust_fp(&mut ids, &mut tools, &tree, m, &refs);
            let fc = util::digest(&[f.as_str(), clippy_toml.as_str()]);
            p.set(format!("FP_{m}"), f.clone());
            p.set(format!("FPC_{m}"), fc.clone());
            let why_m = why.get(m).map_or(lint_why(&d.quiet, d.build_all.as_deref(), m), String::as_str);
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
        self.stop_and_skips(p, &sel.missing, &why);
        let mut fmt_parts = ids.get(root, &tree, &inputs(&[self.repo.modules_parent()], &fp::rust_run()));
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
        self.repo_checks(p, &mut ids, &tree, &cache);
        self.pidev_unit(p, &mut ids, &mut tools, &tree, &cache);
        let webs: Vec<String> =
            d.existing.iter().filter(|m| self.repo.web_dir(m).is_some() && !wip.contains(m)).cloned().collect();
        p.set("WEB_MODS", webs.join(" "));
        let mut env = Env { cache: &cache, ids: &mut ids, tools: &mut tools, tree: &tree, refs: &refs };
        for m in &webs {
            self.web_unit(p, m, &mut env);
        }
    }

    /// 실측 기록이 없는 대상이 닿으면 멈춤(STOP), 고르지 않은 모듈은 건너뜀을 알린다.
    fn stop_and_skips(&self, p: &mut Plan, missing: &[String], why: &BTreeMap<String, String>) {
        if !missing.is_empty() {
            let mods: BTreeSet<&str> = missing.iter().filter_map(|x| x.split('/').next()).collect();
            let shown: Vec<&str> = missing.iter().take(5).map(String::as_str).collect();
            let more = if missing.len() > 5 { format!(" 외 {}개", missing.len() - 5) } else { String::new() };
            p.set(
            "STOP",
            format!(
                "바뀐 항목에 닿는데 실측 기록이 없는 시험 대상: {}{more} — 바뀐 줄을 지나는지 알 수 없다. 고치기: cargo pi measure {}",
                shown.join(" "),
                mods.into_iter().collect::<Vec<_>>().join(" ")
            ),
        );
        }
        for m in &self.data.existing {
            if !why.contains_key(m) && !self.o.wip.contains(m) {
                p.notes.push(format!("건너뜀: 3 테스트 {m} — 까닭(영향 없음)"));
            }
        }
    }

    /// 코드가 바뀐 크레이트 · 기대는 크레이트: 바뀐 항목 이름에 닿는 시험 대상만(결정 13).
    fn reach(&self) -> Reach {
        if self.why_all.is_some() {
            return BTreeMap::new();
        }
        let d = self.data;
        // 항목 이름 도달은 크레이트 Rust 코드만 본다 — Rust가 아닌 파일 · 시험 도움 파일은 실측 기록(scan)이 고른다.
        let files: Vec<String> =
            d.files.iter().filter(|f| f.ends_with(".rs") && !d.loose.contains(f)).cloned().collect();
        let i = items::Input { files: &files, start: &d.start, code: &d.code, whole: &d.deps, fwd: self.fwd };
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
            .filter(|f| self.repo.split_module(f).is_some() && f.ends_with(".rs") && !quiet.contains(f))
            .cloned()
            .collect();
        Sel { ms, changed, fwd: self.fwd, stale: BTreeMap::new(), missing: Vec::new() }
    }

    /// 저장소 검사(`[[check]]`, 결정 40): 전체 범위이거나 그 입력이 바뀌면 돈다(`CHECK_<i>`: run · done · none).
    fn repo_checks(&self, p: &mut Plan, ids: &mut Ids, tree: &str, cache: &Cache) {
        let root = &self.repo.root;
        for (i, c) in self.repo.project().checks.iter().enumerate() {
            let files = git::run(
                root,
                &[
                    &["ls-files", "-co", "--exclude-standard", "--"][..],
                    &c.inputs.iter().map(String::as_str).collect::<Vec<_>>(),
                ]
                .concat(),
            )
            .stdout;
            let ins: Vec<String> = files.lines().map(str::to_string).collect();
            let f = util::digest(&ids.get(root, tree, &ins));
            p.set(format!("FP_CHECK_{i}"), f.clone());
            let at = cache.passed(&format!("check:{}", c.name), &f, None);
            let changed = self.side.checks.get(i).copied().unwrap_or(false);
            let v = match (self.why_all.is_some() || changed, &at) {
                (false, _) => "none",
                (true, Some(_)) => "done",
                (true, None) => "run",
            };
            p.set(format!("CHECK_{i}"), v);
            if let (Some(at), "done") = (&at, v) {
                p.notes.push(format!("캐시: {} — 같은 입력으로 {at} 통과", c.name));
            }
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
        let ins = ["src", "tests", "Cargo.toml", "Cargo.lock"].map(crate::core::kit);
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

    /// 돌릴 시험 모듈 `m`의 까닭과 시험 대상(`TARGETS_<m>`)을 적고, 고른 대상마다 근거를 한 줄씩 적는다.
    /// 돌릴 대상이 없으면 목록에서 뺀다.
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
                "  실측 기록이 낡아 판정 못 한 시험 {m}: {}개 — `cargo pi measure {m}`로 다시 재면 더 뺄 수 있다",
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
                let names: Vec<&str> = t.keys().map(String::as_str).collect();
                p.notes.push(format!("  시험 {m}: {why} — 대상 {}개만: {}", t.len(), names.join(" ")));
                for (n, w) in &t {
                    p.notes.push(format!("    근거 {m}/{n}: {w}"));
                }
                p.set(format!("TARGETS_{m}"), names.join(" "));
            }
            None => {
                p.notes.push(format!("  시험 {m}: {why}"));
                p.notes.push(format!("    근거 {m}/*: {why}"));
            }
        }
    }

    /// 시험 대상 → 근거. `None`이면 그 크레이트 시험 전부(돈 · 안전 · 의존 판이 바뀜 · 이 노드의 모듈 · `--full`).
    fn test_targets(
        &self,
        m: &str,
        why: &str,
        reach: &Reach,
        sel: &mut Sel<'_>,
        dropped: &mut Vec<String>,
    ) -> Option<BTreeMap<String, String>> {
        if self.why_all.is_some() {
            return None;
        }
        let root = &self.repo.root;
        let narrow = why == CODE_CHANGED || why.starts_with(REV_DEP) || why == TEST_ONLY || why == READS;
        if !narrow {
            return None; // 돈 · 안전(늘 돈다) · 판이 바뀐 의존을 씀 · 이 노드의 모듈 — 그 크레이트 시험 전부
        }
        let mut t: BTreeMap<String, String> = BTreeMap::new();
        if self.data.test.contains(m) {
            for n in targets::for_tests(root, m, &self.data.files) {
                t.insert(n, "시험 파일이 바뀜(새로 더했거나 고침)".into());
            }
        }
        // 바뀐 항목에 닿는 대상(이름 도달 → 실측 기록으로 바뀐 줄을 지나는 것만).
        let names: Vec<String> = match reach.get(m) {
            Some(Pick::Whole) => self.all_names(m),
            Some(Pick::Targets(x)) => x.iter().cloned().collect(),
            None => Vec::new(),
        };
        let whole = matches!(reach.get(m), Some(Pick::Whole));
        for n in names {
            if t.contains_key(&n) {
                continue;
            }
            if UNIT.contains(&n.as_str()) {
                t.insert(n, "단위 시험 — 바뀐 항목에 닿음".into());
            } else if !sel.has_record(m, &n) {
                sel.missing.push(format!("{m}/{n}"));
            } else if sel.untouched(m, &n) {
                dropped.push(n);
            } else {
                let how = if whole { "크레이트 전체에 닿는 변경" } else { "바뀐 항목 이름에 닿음" };
                t.insert(n, format!("{how} · 실측 기록으로 바뀐 줄을 지나감"));
            }
        }
        // 바뀐 파일을 실제로 읽거나 넣은 코드를 지나간 대상(실측 기록).
        for (n, w) in self.found.of(m) {
            t.entry(n.clone()).or_insert_with(|| w.clone());
        }
        dropped.retain(|n| !t.contains_key(n)); // 파일을 읽어 다시 고른 대상은 뺀 것이 아니다
        Some(t)
    }

    /// 크레이트 `m`의 시험 대상 전부(단위 · 통합).
    fn all_names(&self, m: &str) -> Vec<String> {
        let root = &self.repo.root;
        let dir = root.join(self.repo.module_dir(m));
        let mut out: Vec<String> = Vec::new();
        if dir.join("src/lib.rs").is_file() {
            out.extend(["lib".to_string(), "doc".to_string()]);
        }
        if dir.join("src/main.rs").is_file() || dir.join("src/bin").is_dir() {
            out.push("bins".into());
        }
        out.extend(targets::all_targets(&dir.join("tests")).into_iter().map(|(t, _)| t));
        out
    }

    fn web_unit(&self, p: &mut Plan, m: &str, env: &mut Env<'_>) {
        let root = &self.repo.root;
        let wp = if self.why_all.is_some() {
            WebPlan::all()
        } else {
            match web::plan(root, &self.data.start, m, &self.data.files, &mut p.notes) {
                Ok(w) => w,
                Err(e) => {
                    p.set("STOP", e);
                    return;
                }
            }
        };
        let md = self.repo.module_dir(m);
        let web = crate::core::wdir(&self.repo.root, m);
        let w = [web, format!("{md}/tests/web"), format!("{md}/tests/e2e")];
        let mut parts = env.ids.get(root, env.tree, &inputs(&w, &fp::web_run()));
        parts.push(env.tools.version(root, &["node", "-v"]));
        let fpw = util::digest(&parts);
        let fpe = util::digest(&[fpw.clone(), self.rust_fp(env.ids, env.tools, env.tree, m, env.refs)]);
        p.set(format!("FPW_{m}"), fpw.clone());
        p.set(format!("FPE_{m}"), fpe.clone());
        p.set(format!("LINTF_{m}"), wp.lint.join(" "));
        for (unit, label) in [("tsc", "3w 화면 형 검사 (tsc)"), ("lint", "3l 화면 린트")] {
            let key = format!("{}_{m}", unit.to_uppercase());
            if wp.lint.is_empty() {
                p.set(key, "none");
                p.notes.push(format!("건너뜀: {label}: {m} — 까닭(영향 없음: 바뀐 화면 · 화면 시험 코드가 없음)"));
                continue;
            }
            let at = env.cache.passed(&format!("{unit}:{m}"), &fpw, Some(&wp.lint));
            p.set(key, if at.is_some() { "done" } else { "run" });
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
fn inputs(first: &[String], run: &[String]) -> Vec<String> {
    first.iter().chain(run).cloned().collect()
}
