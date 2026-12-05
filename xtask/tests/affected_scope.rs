//! 영향 범위 · 캐시 시험 (옛 scripts/selftest.py 의 "영향 범위" · "영향 시험" · "캐시" 경우들).
//! 가짜 저장소(tempfile)에 git · cargo metadata 를 진짜로 돌린다.

use std::path::Path;
use std::process::Command;

use tempfile::TempDir;
use xtask::affected::{Report, quote, run_with, tree_fp, work_tree};

const MODS: [&str; 7] = [
    "store", "secrets", "ai", "market", "paper", "gate", "server",
];

struct Repo {
    dir: TempDir,
}

impl Repo {
    fn new() -> Repo {
        let r = Repo {
            dir: tempfile::tempdir().unwrap(),
        };
        r.write(
            "Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n\n[workspace.package]\nedition = \"2024\"\nversion = \"0.0.0\"\n",
        );
        r.write(".gitignore", "/target\n");
        r.write(
            "scripts/lib.sh",
            &format!(
                "#!/usr/bin/env bash\nALL_MODULES=\"{} template\"\n",
                MODS.join(" ")
            ),
        );
        r.write("docs/dev/decisions.md", "# 결정\n");
        for m in MODS {
            let name = if m == "server" {
                "price-inha".to_string()
            } else {
                format!("pi-{m}")
            };
            r.write(
                &format!("crates/{m}/Cargo.toml"),
                &format!("[package]\nname = \"{name}\"\nedition.workspace = true\nversion.workspace = true\n\n[dependencies]\n\n[dev-dependencies]\n"),
            );
            let src = if m == "server" {
                "src/main.rs"
            } else {
                "src/lib.rs"
            };
            r.write(&format!("crates/{m}/{src}"), "//! 가짜.\n");
            r.write(&format!("crates/{m}/tests/t.rs"), "#[test]\nfn adds() {}\n");
        }
        r.git(&["init", "-q", "-b", "main"]);
        r.git(&["config", "user.email", "selftest@example.invalid"]);
        r.git(&["config", "user.name", "selftest"]);
        r.git(&["config", "core.autocrlf", "false"]);
        r.commit("base");
        r
    }

    fn p(&self) -> &Path {
        self.dir.path()
    }

    fn write(&self, rel: &str, text: &str) {
        let p = self.p().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn append(&self, rel: &str, text: &str) {
        let old = std::fs::read_to_string(self.p().join(rel)).unwrap();
        self.write(rel, &format!("{old}\n{text}\n"));
    }

    fn git(&self, args: &[&str]) -> String {
        let o = Command::new("git")
            .args(args)
            .current_dir(self.p())
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8_lossy(&o.stdout).into_owned()
    }

    fn commit(&self, msg: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-qm", msg]);
    }

    fn add_dep(&self, m: &str, line: &str) {
        let rel = format!("crates/{m}/Cargo.toml");
        let t = std::fs::read_to_string(self.p().join(&rel)).unwrap();
        self.write(
            &rel,
            &t.replace("[dependencies]\n", &format!("[dependencies]\n{line}\n")),
        );
    }

    fn run(&self, args: &[&str]) -> Report {
        let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        run_with(self.p(), &a, "")
    }

    fn plan(&self) -> String {
        let r = self.run(&["--plan", "--base", "HEAD"]);
        assert_eq!(r.code, 0, "{}", r.err);
        r.out
    }

    fn val(&self, plan: &str, key: &str) -> String {
        let line = plan
            .lines()
            .find(|l| l.starts_with(&format!("{key}=")))
            .unwrap();
        line[key.len() + 1..].trim_matches('\'').to_string()
    }
}

fn has_all(out: &str, want: &[&str]) {
    for w in want {
        assert!(out.contains(w), "{w:?} 가 없다:\n{out}");
    }
}

#[test]
fn one_crate_and_its_users() {
    let r = Repo::new();
    r.add_dep("ai", "pi-secrets = { path = \"../secrets\" }");
    r.commit("ai 가 secrets 에 기댐");
    r.append("crates/secrets/src/lib.rs", "// 고침");
    assert_eq!(r.run(&["--base", "HEAD"]).out, "secrets ai\n");
    has_all(
        &r.plan(),
        &["  시험 secrets: 코드가 바뀜", "  시험 ai: 기댐(secrets)"],
    );
}

#[test]
fn scripts_change_means_all() {
    let r = Repo::new();
    r.append("scripts/lib.sh", "# 고침");
    assert_eq!(r.run(&["--base", "HEAD"]).out, "ALL\n");
    let plan = r.plan();
    has_all(
        &plan,
        &[
            "MODE=full",
            "범위: 전체 — 그래프가 못 따라가는 파일이 바뀜: scripts/lib.sh",
        ],
    );
}

#[test]
fn docs_only_runs_no_tests() {
    let r = Repo::new();
    r.append("docs/dev/decisions.md", "고침");
    assert_eq!(r.run(&["--base", "HEAD"]).out, "\n");
    let plan = r.plan();
    has_all(
        &plan,
        &["MODE=affected\n", "TEST_MODS=''\n", "INSTALL=none\n"],
    );
}

#[test]
fn unknown_place_or_bad_base_means_all() {
    let r = Repo::new();
    r.write("odd/x.txt", "x");
    assert_eq!(r.run(&["--base", "HEAD"]).out, "ALL\n");
    let r = Repo::new();
    has_all(
        &r.run(&["--plan", "--base", "nosuchref"]).out,
        &["기준 nosuchref 이 커밋이 아니다"],
    );
}

#[test]
fn changed_crate_runs_and_others_are_skipped_out_loud() {
    let r = Repo::new();
    r.append("crates/market/src/lib.rs", "// 고침");
    let plan = r.plan();
    has_all(
        &plan,
        &[
            "  시험 market: 코드가 바뀜",
            "건너뜀: 3 테스트 ai — 까닭(영향 없음)",
            "TEST_MODS=market\n",
        ],
    );
}

#[test]
fn risk_crate_runs_when_its_dependency_changes() {
    let r = Repo::new();
    r.add_dep("gate", "pi-ai = { path = \"../ai\" }");
    r.commit("gate 가 ai 에 기댐");
    r.append("crates/ai/src/lib.rs", "// 고침");
    has_all(&r.plan(), &["  시험 gate: 돈 · 안전 — ai 에 기댐(늘 돈다)"]);
}

#[test]
fn test_only_change_runs_that_crate_only() {
    let r = Repo::new();
    r.add_dep("ai", "pi-secrets = { path = \"../secrets\" }");
    r.commit("ai 가 secrets 에 기댐");
    r.append("crates/secrets/tests/t.rs", "// 고침");
    has_all(
        &r.plan(),
        &[
            "  시험 secrets: 시험만 바뀜(그 크레이트만)",
            "건너뜀: 3 테스트 ai — 까닭(영향 없음)",
        ],
    );
}

#[test]
fn focus_and_wip_narrow_the_scope() {
    let r = Repo::new();
    r.append("crates/market/src/lib.rs", "// 고침");
    r.append("crates/ai/src/lib.rs", "// 고침");
    let out = r
        .run(&[
            "--plan", "--base", "HEAD", "--focus", "market", "--wip", "ai",
        ])
        .out;
    has_all(
        &out,
        &[
            "- 범위 밖: ai — 다른 노드가 작업 중",
            "FOCUS=market\n",
            "WIP=ai\n",
            "ALL_TEST_MODS=market\n",
        ],
    );
    assert!(!r.val(&out, "STATIC_MODS").contains("ai"));
}

#[test]
fn file_reference_pulls_in_the_reader() {
    let r = Repo::new();
    r.append(
        "crates/gate/tests/t.rs",
        "// ../store/tests/fixtures 를 연다",
    );
    r.commit("gate 가 store 파일을 읽음");
    r.append("crates/store/src/lib.rs", "// 고침");
    has_all(&r.plan(), &["  시험 gate: store 의 파일을 읽음"]);
    assert_eq!(r.run(&["--deps", "gate"]).out, "store\n");
}

#[test]
fn deps_lists_forward_closure() {
    let r = Repo::new();
    r.add_dep("gate", "pi-ai = { path = \"../ai\" }");
    r.add_dep("ai", "pi-secrets = { path = \"../secrets\" }");
    assert_eq!(r.run(&["--deps", "gate"]).out, "ai secrets\n");
    assert_eq!(r.run(&["--deps", "store"]).out, "\n");
}

#[test]
fn usage_errors_exit_two() {
    let r = Repo::new();
    assert_eq!(r.run(&["--plan", "--bogus"]).code, 2);
    assert_eq!(r.run(&["--plan", "--base"]).code, 2);
    assert_eq!(r.run(&["--record", "x"]).code, 2);
}

fn fake_web(r: &Repo) {
    r.write(
        "crates/server/web/package.json",
        "{\"name\": \"x\", \"private\": true}\n",
    );
    r.write("crates/server/web/src/office/a.ts", "export const a = 1;\n");
    r.write("crates/server/web/src/keys/k.ts", "export const k = 1;\n");
    r.write(
        "crates/server/tests/e2e/office.spec.ts",
        "await page.goto(\"/office/\");\n",
    );
    r.write(
        "crates/server/tests/e2e/keys.spec.ts",
        "await page.goto(\"/keys\");\n",
    );
    r.commit("가짜 화면");
}

#[test]
fn web_untouched_skips_vitest_build_e2e() {
    let r = Repo::new();
    fake_web(&r);
    r.append("crates/store/src/lib.rs", "// 고침");
    has_all(
        &r.plan(),
        &[
            "VITEST_server=none",
            "E2E_server=none",
            "건너뜀: 3w 화면 시험 (vitest): server — 까닭(영향 없음",
            "건너뜀: 3e 브라우저 e2e: server — 까닭(영향 없음",
        ],
    );
}

#[test]
fn one_page_change_runs_related_and_its_spec() {
    let r = Repo::new();
    fake_web(&r);
    r.append("crates/server/web/src/office/a.ts", "export const b = 2;");
    has_all(
        &r.plan(),
        &[
            "VITEST_server=related",
            "E2E_server=specs",
            "SPECS_server=office.spec.ts\n",
        ],
    );
}

#[test]
fn common_web_file_runs_everything() {
    let r = Repo::new();
    fake_web(&r);
    r.write("crates/server/web/src/paths.ts", "export const p = 1;\n");
    has_all(&r.plan(), &["VITEST_server=all", "E2E_server=all"]);
}

#[test]
fn import_graph_reaches_pages() {
    let r = Repo::new();
    fake_web(&r);
    r.write(
        "crates/server/web/src/office/b.ts",
        "import { k } from \"../keys/k.js\";\n",
    );
    r.commit("office 가 keys 를 씀");
    r.append("crates/server/web/src/keys/k.ts", "export const z = 3;");
    let plan = r.plan();
    has_all(
        &plan,
        &[
            "E2E_server=specs",
            "SPECS_server='keys.spec.ts office.spec.ts'\n",
        ],
    );
}

fn record(r: &Repo, unit: &str, fp: &str) {
    assert_eq!(r.run(&["--record", unit, fp]).code, 0);
}

#[test]
fn cache_skips_passed_units_and_says_so() {
    let r = Repo::new();
    r.append("crates/market/src/lib.rs", "// 고침");
    let fp = r.val(&r.plan(), "FP_market");
    record(&r, "test:market", &fp);
    record(&r, "clippy:market", &fp);
    let plan = r.plan();
    has_all(
        &plan,
        &[
            "캐시: 3 테스트 market — 같은 입력으로",
            "캐시: 2 clippy market",
            "TEST_MODS=''\n",
            "ALL_TEST_MODS=market\n",
        ],
    );
    let nc = r.run(&["--plan", "--no-cache", "--base", "HEAD"]).out;
    assert!(!nc.contains("캐시:"), "{nc}");
    assert!(nc.contains("TEST_MODS=market\n"));
}

#[test]
fn cache_is_invalid_when_rules_or_files_change() {
    let r = Repo::new();
    r.append("crates/market/src/lib.rs", "// 고침");
    let fp = r.val(&r.plan(), "FP_market");
    record(&r, "test:market", &fp);
    r.append("crates/market/src/lib.rs", "// 또 고침");
    assert_ne!(r.val(&r.plan(), "FP_market"), fp);
    let before = r.val(
        &r.run(&["--plan", "--full", "--base", "HEAD"]).out,
        "FP_store",
    );
    r.append("scripts/lib.sh", "# 고침");
    let after = r.val(
        &r.run(&["--plan", "--full", "--base", "HEAD"]).out,
        "FP_store",
    );
    assert_ne!(before, after);
}

#[test]
fn record_refuses_when_tree_moved() {
    let r = Repo::new();
    let a: Vec<String> = ["--record", "test:market", "abc"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let rep = run_with(r.p(), &a, "0000000000000000000000000000000000000000");
    assert_eq!(rep.code, 0);
    assert!(rep.err.contains("캐시에 적지 않음: test:market"));
    assert!(!r.p().join(".pipeline/cache/passed.json").exists());
    let same = work_tree(r.p());
    assert_eq!(run_with(r.p(), &a, &same).code, 0);
    let text = std::fs::read_to_string(r.p().join(".pipeline/cache/passed.json")).unwrap();
    assert!(text.contains("\"abc\""));
}

#[test]
fn passed_json_has_the_old_shape() {
    let r = Repo::new();
    record(&r, "fmt", "f1");
    assert_eq!(
        r.run(&["--record", "vitest:server", "w1", "a.ts", "b.ts"])
            .code,
        0
    );
    let text = std::fs::read_to_string(r.p().join(".pipeline/cache/passed.json")).unwrap();
    let at = text
        .split("\"at\": \"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap()
        .to_string();
    assert_eq!(at.len(), 19, "{at}");
    let want = "{\n \"fmt\": [\n  {\n   \"fp\": \"f1\",\n   \"items\": [\n    \"*\"\n   ],\n   \"at\": \"AT\"\n  }\n ],\n \"vitest:server\": [";
    assert!(text.replace(&at, "AT").starts_with(want), "{text}");
    assert!(!text.contains('\r'));
}

#[test]
fn record_keeps_forty_and_dedups() {
    let r = Repo::new();
    for i in 0..45 {
        record(&r, "test:market", &format!("fp{i}"));
    }
    record(&r, "test:market", "fp44");
    let text = std::fs::read_to_string(r.p().join(".pipeline/cache/passed.json")).unwrap();
    assert_eq!(text.matches("\"fp\":").count(), 40);
    assert!(!text.contains("\"fp4\""));
    assert_eq!(text.matches("\"fp44\"").count(), 1);
}

#[test]
fn reads_cache_written_by_python() {
    let r = Repo::new();
    r.append("crates/market/src/lib.rs", "// 고침");
    let fp = r.val(&r.plan(), "FP_market");
    // 옛 파이썬이 윈도에서 쓴 모양(CRLF)
    let old = format!(
        "{{\r\n \"test:market\": [\r\n  {{\r\n   \"fp\": \"{fp}\",\r\n   \"items\": [\r\n    \"*\"\r\n   ],\r\n   \"at\": \"2026-11-30T10:00:00\"\r\n  }}\r\n ]\r\n}}"
    );
    r.write(".pipeline/cache/passed.json", &old);
    has_all(
        &r.plan(),
        &["캐시: 3 테스트 market — 같은 입력으로 2026-11-30T10:00:00 통과"],
    );
}

#[test]
fn tree_fp_follows_uncommitted_changes_without_touching_index() {
    let r = Repo::new();
    let paths = vec!["crates".to_string()];
    let a = tree_fp(r.p(), &paths);
    assert_eq!(a.len(), 20);
    assert_eq!(a, tree_fp(r.p(), &paths));
    r.write("crates/store/new.rs", "// 새 파일");
    assert_ne!(a, tree_fp(r.p(), &paths));
    assert_eq!(
        r.git(&["status", "--porcelain"]),
        "?? crates/store/new.rs\n"
    );
    assert_eq!(
        r.run(&["--tree-fp", "crates"]).out,
        format!("{}\n", tree_fp(r.p(), &paths))
    );
}

#[test]
fn quote_matches_shlex() {
    assert_eq!(quote(""), "''");
    assert_eq!(quote("a b"), "'a b'");
    assert_eq!(quote("market"), "market");
    assert_eq!(quote("a,b/c:d=e@f%g+h.i-j_k"), "a,b/c:d=e@f%g+h.i-j_k");
    assert_eq!(quote("it's"), "'it'\"'\"'s'");
    assert_eq!(quote("한글"), "'한글'");
}
