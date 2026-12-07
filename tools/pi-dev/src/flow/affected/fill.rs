//! 계획 채우기: 모듈마다 지문 · 캐시를 보고 돌릴 것과 건너뛸 것을 정한다.

use super::fp::{self, Cache, Ids, RULE_INPUTS, Tools};
use super::web::{self, WebPlan};
use super::{Ctx, Graph, Plan, TEST_ONLY, graph, targets};
use crate::core::util;
use crate::model;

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
        for m in &tests {
            let f = self.rust_fp(&mut ids, &mut tools, &tree, m, &refs);
            p.set(format!("FP_{m}"), f.clone());
            for (unit, label, list) in [("test", "3 테스트", &mut run_tests), ("clippy", "2 clippy", &mut run_clippy)]
            {
                if let Some(at) = cache.passed(&format!("{unit}:{m}"), &f, None) {
                    p.notes.push(format!("캐시: {label} {m} — 같은 입력으로 {at} 통과 (지문 {}, {})", &f[..8], why[m]));
                } else {
                    list.push(m.clone());
                }
            }
            if run_tests.contains(m) {
                self.pick_targets(p, &mut run_tests, m, &why[m]);
            }
        }
        for m in &d.existing {
            if !why.contains_key(m) && !self.o.wip.contains(m) {
                p.notes.push(format!("건너뜀: 3 테스트 {m} — 까닭(영향 없음)"));
            }
        }
        let mut fmt_parts = ids.get(root, &tree, &rule_paths(&["crates"]));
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
        let install_fp = util::digest(&ids.get(root, &tree, &rule_paths(&["install.sh", "install.ps1"])));
        p.set("FP_INSTALL", install_fp.clone());
        let install_at = cache.passed("install", &install_fp, None);
        let install = match (self.why_all, &install_at) {
            (None, _) => "none",
            (Some(_), Some(_)) => "done",
            (Some(_), None) => "run",
        };
        p.set("INSTALL", install);
        if let (Some(at), "done") = (&install_at, install) {
            p.notes.push(format!("캐시: 11 설치 스크립트 시험 — 같은 입력으로 {at} 통과"));
        }
        let webs: Vec<String> =
            d.existing.iter().filter(|m| model::web_dir(self.repo, m).is_some() && !wip.contains(m)).cloned().collect();
        p.set("WEB_MODS", webs.join(" "));
        let mut env = Env { cache: &cache, ids: &mut ids, tools: &mut tools, tree: &tree, refs: &refs };
        for m in &webs {
            self.web_unit(p, m, &mut env);
        }
    }

    /// 돌릴 시험 모듈 `m`의 까닭과 시험 대상(`TARGETS_<m>`)을 적는다. 돌릴 대상이 없으면 목록에서 뺀다.
    fn pick_targets(&self, p: &mut Plan, run_tests: &mut Vec<String>, m: &str, why: &str) {
        match self.test_targets(m, why) {
            Some(t) if t.is_empty() => {
                run_tests.retain(|x| x != m);
                p.notes.push(format!("건너뜀: 3 테스트 {m} — 까닭(바뀐 시험 대상이 없음: 지운 시험 · 읽는 시험 없음)"));
            }
            Some(t) => {
                p.notes.push(format!("  시험 {m}: {why} — 대상 {}개만: {}", t.len(), t.join(" ")));
                p.set(format!("TARGETS_{m}"), t.join(" "));
            }
            None => p.notes.push(format!("  시험 {m}: {why}")),
        }
    }

    /// 시험만 바뀐 크레이트면 바뀐 시험 대상들(모르면 `None` = 전부).
    fn test_targets(&self, m: &str, why: &str) -> Option<Vec<String>> {
        if why != TEST_ONLY || self.data.code.contains(m) || self.why_all.is_some() {
            return None;
        }
        targets::for_tests(&self.repo.root, m, &self.data.files)
    }

    fn web_unit(&self, p: &mut Plan, m: &str, env: &mut Env<'_>) {
        let root = &self.repo.root;
        let wp =
            if self.why_all.is_some() { WebPlan::all() } else { web::plan(root, m, &self.data.files, &mut p.notes) };
        let w = [format!("crates/{m}/web"), format!("crates/{m}/tests/web"), format!("crates/{m}/tests/e2e")];
        let mut parts = env.ids.get(root, env.tree, &rule_paths(&w.iter().map(String::as_str).collect::<Vec<_>>()));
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

/// 경로들 + 규칙 입력.
fn rule_paths(first: &[&str]) -> Vec<String> {
    first.iter().chain(RULE_INPUTS.iter()).map(|s| (*s).to_string()).collect()
}
