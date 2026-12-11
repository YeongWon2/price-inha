//! `cargo xtask check-arch` 자체 시험(옛 scripts/selftest.py 의 아키텍처 · 컨벤션 몫).
//!
//! 깨끗한 가짜 저장소를 임시 폴더에 만들어 (1) 깨끗하면 통과하는지, (2) 규칙을 하나씩 어기면 그 규칙 번호로
//! 잡는지를 본다. 가짜 저장소는 실제 저장소의 `Cargo.toml` · `docs/dev/architecture.toml` 을 그대로 쓴다.

use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

/// 금지 모양마다 "어긴 코드 한 줄"과 넣을 파일. architecture.toml 에 모양을 더하면 여기에도 더해야 한다.
const PATTERN_SAMPLES: &[(&str, &str, &str)] = &[
    (
        "ARCH-MONEY-FLOAT",
        "crates/market/src/lib.rs",
        "/// 값.\npub const PRICE: f64 = 1.0;",
    ),
    (
        "ARCH-ORDER-API",
        "crates/market/src/lib.rs",
        "/// 값.\npub const P: &str = \"/api/v1/orders\";",
    ),
    (
        "ARCH-SECRET-FILES",
        "crates/ai/src/lib.rs",
        "/// 값.\npub const F: &str = \".env\";",
    ),
    (
        "ARCH-ENV-READ",
        "crates/gate/src/lib.rs",
        "/// 값.\npub fn e() -> bool { std::env::var(\"X\").is_ok() }",
    ),
    (
        "ARCH-CLOCK",
        "crates/store/src/lib.rs",
        "/// 값.\npub fn t() -> std::time::SystemTime { std::time::SystemTime::now() }",
    ),
    (
        "ARCH-PAPER-PURE",
        "crates/paper/src/lib.rs",
        "/// 값.\npub fn p() { let _ = std::fs::read(\"x\"); }",
    ),
    (
        "ARCH-NET-IN-STORE",
        "crates/store/src/lib.rs",
        "/// 값.\npub fn n() { let _ = std::net::TcpStream::connect(\"127.0.0.1:1\"); }",
    ),
    (
        "CONV-BOX-ERROR",
        "crates/ai/src/lib.rs",
        "/// 값.\npub fn b() -> Result<(), Box<dyn std::error::Error>> { Ok(()) }",
    ),
    (
        "CONV-SECRET-LOG",
        "crates/ai/src/lib.rs",
        "/// 값.\npub fn l(api_key: &str) { tracing::info!(\"{}\", api_key); }",
    ),
    (
        "ARCH-RULES-PURE",
        "crates/template/src/lib.rs",
        "/// 값.\npub fn p() { let _ = std::fs::read(\"x\"); }",
    ),
    (
        "ARCH-CLOCK-2",
        "crates/trigger/src/lib.rs",
        "/// 값.\npub fn t() -> std::time::Instant { std::time::Instant::now() }",
    ),
    (
        "ARCH-NET-IN-CORE",
        "crates/trigger/src/lib.rs",
        "/// 값.\npub fn n() { let _ = std::net::TcpStream::connect(\"127.0.0.1:1\"); }",
    ),
    (
        "ARCH-REAL-BROKER",
        "crates/rules/src/lib.rs",
        "/// 값.\npub struct R;\nimpl pi_paper::Broker for R {}",
    ),
    (
        "CONV-BIND-ALL",
        "crates/gate/src/lib.rs",
        "/// 값.\npub const B: &str = \"0.0.0.0:8080\";",
    ),
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn rules() -> toml::Table {
    toml::from_str(&fs::read_to_string(repo_root().join("docs/dev/architecture.toml")).unwrap())
        .unwrap()
}

/// 가짜 저장소: 임시 폴더 안의 `repo/`(바깥 의존용 `vendor/` 는 그 옆).
struct Fixture {
    _tmp: TempDir,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("repo");
        fs::create_dir_all(root.join("docs/dev")).unwrap();
        fs::copy(repo_root().join("Cargo.toml"), root.join("Cargo.toml")).unwrap();
        fs::copy(
            repo_root().join("docs/dev/architecture.toml"),
            root.join("docs/dev/architecture.toml"),
        )
        .unwrap();
        for (name, rule) in rules()["crates"].as_table().unwrap() {
            let d = root.join(rule["dir"].as_str().unwrap());
            fs::create_dir_all(d.join("src")).unwrap();
            fs::write(
                d.join("Cargo.toml"),
                format!(
                    "[package]\nname = \"{name}\"\nedition.workspace = true\nversion.workspace = true\n\
                     license.workspace = true\npublish.workspace = true\n\n[lints]\nworkspace = true\n\n\
                     [dependencies]\n\n[dev-dependencies]\n"
                ),
            )
            .unwrap();
            if name == "price-inha" {
                fs::write(d.join("src/main.rs"), "//! 가짜 실행 파일.\nfn main() {}\n").unwrap();
                continue;
            }
            fs::write(
                d.join("src/lib.rs"),
                "//! 가짜 모듈.\npub mod error;\n\n/// 더한다.\npub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n",
            )
            .unwrap();
            fs::write(
                d.join("src/error.rs"),
                "//! 오류.\n\n/// 오류 종류.\n#[derive(Debug)]\npub enum Error {\n    /// 예.\n    Example,\n}\n",
            )
            .unwrap();
        }
        Fixture { _tmp: tmp, root }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn append(&self, rel: &str, text: &str) {
        let p = self.path(rel);
        let old = fs::read_to_string(&p).unwrap();
        fs::write(&p, format!("{old}\n{text}\n")).unwrap();
    }

    fn replace(&self, rel: &str, from: &str, to: &str) {
        let p = self.path(rel);
        let old = fs::read_to_string(&p).unwrap();
        assert!(old.contains(from), "{rel} 에 {from:?} 가 없다");
        fs::write(&p, old.replacen(from, to, 1)).unwrap();
    }

    fn add_dep(&self, crate_dir: &str, line: &str) {
        self.replace(
            &format!("{crate_dir}/Cargo.toml"),
            "[dependencies]\n",
            &format!("[dependencies]\n{line}\n"),
        );
    }

    /// 저장소 밖의 바깥 의존(워크스페이스 구성원이 아니다).
    fn vendor(&self, name: &str) {
        let d = self.root.parent().unwrap().join("vendor").join(name);
        fs::create_dir_all(d.join("src")).unwrap();
        fs::write(
            d.join("Cargo.toml"),
            format!("[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n"),
        )
        .unwrap();
        fs::write(d.join("src/lib.rs"), "").unwrap();
    }

    fn check(&self) -> Vec<String> {
        match xtask::arch::check(&self.root) {
            Ok(p) => p,
            Err(f) => panic!("검사가 끝나지 못했다: {}", f.message),
        }
    }
}

/// 문제 가운데 `needle` 을 담은 것이 있는지. 없으면 모든 문제를 보여 주며 실패한다.
fn assert_caught(problems: &[String], needle: &str) {
    assert!(
        problems.iter().any(|p| p.contains(needle)),
        "{needle} 를 잡지 못했다. 찾은 문제:\n{}",
        problems.join("\n")
    );
}

#[test]
fn clean_repo_passes() {
    let fx = Fixture::new();
    let problems = fx.check();
    assert!(
        problems.is_empty(),
        "깨끗한 저장소인데 문제가 있다:\n{}",
        problems.join("\n")
    );
}

#[test]
fn dependency_direction_is_checked() {
    let fx = Fixture::new();
    fx.add_dep("crates/ai", "pi-store = { path = \"../store\" }");
    let problems = fx.check();
    assert_caught(&problems, "[ARCH-DEP-DIR] crates/ai/Cargo.toml");
    assert_caught(&problems, "허용: ['pi-secrets']");
}

#[test]
fn external_dependency_outside_list_is_caught() {
    let fx = Fixture::new();
    fx.vendor("leftpad");
    fx.add_dep(
        "crates/store",
        "leftpad = { path = \"../../../vendor/leftpad\" }",
    );
    assert_caught(&fx.check(), "[ARCH-DEP-EXT] crates/store/Cargo.toml");
}

#[test]
fn banned_dependency_is_caught() {
    let fx = Fixture::new();
    fx.vendor("openssl-sys");
    fx.add_dep(
        "crates/server",
        "openssl-sys = { path = \"../../../vendor/openssl-sys\" }",
    );
    assert_caught(&fx.check(), "[ARCH-DEP-BAN] Cargo.lock");
}

#[test]
fn version_pinned_in_crate_is_caught() {
    let fx = Fixture::new();
    fx.vendor("thiserror");
    fx.add_dep(
        "crates/store",
        "thiserror = { path = \"../../../vendor/thiserror\", version = \"0.0.0\" }",
    );
    assert_caught(
        &fx.check(),
        "[ARCH-DEP-WORKSPACE] crates/store/Cargo.toml:12",
    );
}

#[test]
fn crate_missing_from_rules_is_caught() {
    let fx = Fixture::new();
    fs::create_dir_all(fx.path("crates/extra/src")).unwrap();
    for f in ["Cargo.toml", "src/lib.rs", "src/error.rs"] {
        fs::copy(
            fx.path(&format!("crates/store/{f}")),
            fx.path(&format!("crates/extra/{f}")),
        )
        .unwrap();
    }
    fx.replace("crates/extra/Cargo.toml", "pi-store", "pi-extra");
    assert_caught(&fx.check(), "[ARCH-CRATE] crates/extra/Cargo.toml");
}

#[test]
fn new_workspace_dependency_is_caught() {
    let fx = Fixture::new();
    fx.replace(
        "Cargo.toml",
        "[workspace.dependencies]\n",
        "[workspace.dependencies]\nleftpad = \"1.0.0\"\n",
    );
    assert_caught(&fx.check(), "[ARCH-DEP-NEW] Cargo.toml");
}

#[test]
fn web_dependency_outside_list_is_caught() {
    let fx = Fixture::new();
    fs::create_dir_all(fx.path("crates/server/web")).unwrap();
    fs::write(
        fx.path("crates/server/web/package.json"),
        "{\"name\": \"x\", \"private\": true, \"dependencies\": {\"three\": \"0.0.1\"}, \"devDependencies\": {\"left-pad\": \"1.3.0\"}}\n",
    )
    .unwrap();
    let problems = fx.check();
    assert_caught(&problems, "[ARCH-WEB-DEP] crates/server/web/package.json");
    assert_eq!(problems.len(), 1, "{}", problems.join("\n"));
}

#[test]
fn every_pattern_has_a_sample_and_is_caught() {
    let rules = rules();
    let ids: Vec<&str> = rules["patterns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    for id in &ids {
        assert!(
            PATTERN_SAMPLES.iter().any(|(s, _, _)| s == id),
            "{id}: xtask/tests/arch_check.rs 의 PATTERN_SAMPLES 에 어긴 코드 표본을 더해야 한다"
        );
    }
    for (id, rel, line) in PATTERN_SAMPLES {
        let fx = Fixture::new();
        fx.append(rel, line);
        assert_caught(&fx.check(), &format!("[{id}] {rel}:"));
    }
}

#[test]
fn text_in_comments_is_not_caught() {
    let fx = Fixture::new();
    fx.append("crates/market/src/lib.rs", "// f64 를 쓰지 않는다");
    assert!(fx.check().is_empty());
}

#[test]
fn allowed_place_is_not_caught() {
    let fx = Fixture::new();
    fx.append(
        "crates/secrets/src/lib.rs",
        "/// 값.\npub const F: &str = \".env\";",
    );
    assert!(fx.check().is_empty());
}

#[test]
fn unit_test_module_is_skipped_when_pattern_excepts_tests() {
    let fx = Fixture::new();
    fx.append(
        "crates/gate/src/lib.rs",
        "#[cfg(test)]\nmod tests {\n    const B: &str = \"0.0.0.0:8080\";\n}",
    );
    assert!(fx.check().is_empty());
}

#[test]
fn main_rs_in_library_is_caught() {
    let fx = Fixture::new();
    fs::write(fx.path("crates/store/src/main.rs"), "fn main() {}\n").unwrap();
    assert_caught(&fx.check(), "[ARCH-ONE-BIN] crates/store/src/main.rs");
}

#[test]
fn missing_error_rs_is_caught() {
    let fx = Fixture::new();
    fs::remove_file(fx.path("crates/ai/src/error.rs")).unwrap();
    assert_caught(&fx.check(), "[CONV-ERROR-FILE] crates/ai/src/");
}

#[test]
fn harness_crate_may_have_main_and_no_error_rs() {
    let fx = Fixture::new();
    fs::remove_file(fx.path("xtask/src/error.rs")).unwrap();
    fx.replace("xtask/src/lib.rs", "pub mod error;\n", "");
    fs::write(fx.path("xtask/src/main.rs"), "fn main() {}\n").unwrap();
    assert!(fx.check().is_empty());
}

#[test]
fn too_long_file_is_caught() {
    let fx = Fixture::new();
    let big = rules()["limits"]["max_src_lines"].as_integer().unwrap() + 5;
    let body: Vec<String> = (0..big)
        .map(|i| format!("/// 값.\npub const C{i}: i64 = {i};"))
        .collect();
    fx.append("crates/store/src/lib.rs", &body.join("\n"));
    assert_caught(&fx.check(), "[CONV-FILE-SIZE] crates/store/src/lib.rs");
}

#[test]
fn too_long_function_is_caught() {
    let fx = Fixture::new();
    let n = usize::try_from(rules()["limits"]["max_fn_lines"].as_integer().unwrap()).unwrap() + 5;
    let body = format!(
        "/// 길다.\npub fn long() -> i64 {{\n    let mut x = 0;\n{}    x\n}}",
        "    x += 1;\n".repeat(n)
    );
    fx.append("crates/store/src/lib.rs", &body);
    let problems = fx.check();
    assert_caught(&problems, "[CONV-FN-SIZE] crates/store/src/lib.rs:10");
    assert_caught(&problems, &format!("함수 long 가 {}줄이다", n + 4));
}

#[test]
fn broken_manifest_stops_with_arch_manifest() {
    let fx = Fixture::new();
    fx.append("Cargo.toml", "garbage [[");
    let err = xtask::arch::check(&fx.root).unwrap_err();
    assert!(err.stdout);
    assert!(
        err.message.starts_with(
            "✗ [ARCH-MANIFEST] Cargo.toml\n    왜: cargo 가 워크스페이스를 읽지 못한다"
        )
    );
}

#[test]
fn only_keeps_given_folders_and_workspace_wide_problems() {
    let p =
        |rule: &str, place: &str| format!("✗ [{rule}] {place}\n    왜: 까닭\n    고치기: 고친다");
    let all = vec![
        p("A", "crates/store/src/lib.rs:1"),
        p("B", "crates/storey/src/lib.rs:1"),
        p("C", "Cargo.toml"),
        p("D", "Cargo.lock"),
        p("E", "docs/dev/x.md"),
        p("F", "crates/ai/src/"),
    ];
    let kept = xtask::arch::only(all.clone(), &["crates/store".to_string()]);
    assert_eq!(
        kept,
        vec![
            all[0].clone(),
            all[2].clone(),
            all[3].clone(),
            all[4].clone()
        ]
    );
    assert_eq!(xtask::arch::only(all.clone(), &[]), all);
}

#[test]
fn problems_follow_rule_order() {
    let fx = Fixture::new();
    fs::remove_file(fx.path("crates/ai/src/error.rs")).unwrap();
    fx.replace(
        "crates/ai/src/lib.rs",
        "pub mod error;\n",
        "pub mod error;\n/// 값.\npub const P: f64 = 1.0;\n",
    );
    fx.append(
        "crates/market/src/lib.rs",
        "/// 값.\npub const P: f64 = 1.0;",
    );
    let problems = fx.check();
    let rules: Vec<&str> = problems
        .iter()
        .map(|p| p.split(']').next().unwrap())
        .collect();
    assert_eq!(
        rules,
        vec!["✗ [ARCH-MONEY-FLOAT", "✗ [CONV-ERROR-FILE"],
        "{}",
        problems.join("\n")
    );
}
