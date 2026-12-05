//! G2 정적 검사(4 ~ 9)의 판정 — 옛 `scripts/selftest.py`의 verify.sh 경우를 옮긴 것.

mod verify_fixture;

use verify_fixture::module_repo;
use xtask::verify::checks::{Lock, checks_off, error_blocks, lock_state, secrets_found};
use xtask::verify::shared::{missing_ids, origin_ok, outside_hosts};

#[test]
fn clean_module_has_all_ids_and_origin() {
    let r = module_repo();
    assert!(missing_ids(r.path(), "store").is_empty());
    assert!(origin_ok(r.path(), "store"));
    assert!(outside_hosts(r.path(), "store").is_empty());
}

#[test]
fn missing_required_id_is_caught() {
    let r = module_repo();
    r.write(
        "crates/store/tests/t.rs",
        "// 검증: S1\n#[test]\nfn adds() {}\n",
    );
    assert_eq!(missing_ids(r.path(), "store"), vec!["S2-1".to_string()]);
}

#[test]
fn ids_outside_the_section_are_not_required() {
    let r = module_repo();
    // "## 다른 절"의 X9 는 필수가 아니다.
    assert!(!missing_ids(r.path(), "store").contains(&"X9".to_string()));
}

#[test]
fn missing_origin_section_is_caught() {
    let r = module_repo();
    r.write("docs/dev/modules/store.md", "# store\n\n## 필수 번호\nS1\n");
    assert!(!origin_ok(r.path(), "store"));
    r.write(
        "docs/dev/modules/store.md",
        "## 원본 동작 근거\n원본에 없음(우리 고유)\n",
    );
    assert!(origin_ok(r.path(), "store"));
}

#[test]
fn outside_host_in_tests_is_caught() {
    let r = module_repo();
    let host = format!("https://api.{}.com", "anthropic");
    r.append(
        "crates/store/tests/t.rs",
        &format!("const H: &str = \"{host}\";"),
    );
    let hits = outside_hosts(r.path(), "store");
    assert_eq!(hits.len(), 1);
    assert!(hits[0].starts_with("crates/store/tests/t.rs:"));
}

#[test]
fn locked_tests_same_changed_new_and_no_tag() {
    let r = module_repo();
    assert_eq!(lock_state(r.path(), "store"), Lock::Same);
    r.append("crates/store/tests/t.rs", "// 고침");
    assert!(matches!(lock_state(r.path(), "store"), Lock::Changed(_)));
    r.git(&["checkout", "-q", "--", "."]);
    r.write("crates/store/tests/new.rs", "#[test]\nfn n() {}\n");
    assert!(matches!(lock_state(r.path(), "store"), Lock::NewFiles(_)));
    r.git(&["tag", "-d", "red/store"]);
    assert_eq!(lock_state(r.path(), "store"), Lock::NoTag);
}

#[test]
fn secret_like_text_and_env_files_are_caught() {
    let r = module_repo();
    let (hits, names) = secrets_found(r.path());
    assert!(hits.is_empty() && names.is_empty());
    let fake_key = format!("{}{}{}", "sk-", "ant-", "A".repeat(30));
    r.write("docs/note.md", &format!("key = {fake_key}\n"));
    let (hits, _) = secrets_found(r.path());
    assert_eq!(hits.len(), 1);
    assert!(hits[0].starts_with("docs/note.md:1:"));
    std::fs::remove_file(r.path().join("docs/note.md")).unwrap();
    r.write("crates/store/.env", "X=1\n");
    r.write("crates/store/.env.example", "X=\n");
    r.git(&["add", "-f", "crates/store/.env"]);
    let (_, names) = secrets_found(r.path());
    assert_eq!(names, vec!["crates/store/.env".to_string()]);
}

#[test]
fn ignored_files_are_not_scanned_for_secrets() {
    let r = module_repo();
    r.write(".gitignore", "secret.txt\n");
    let fake_key = format!("{}{}{}", "gh", "p_", "B".repeat(31));
    r.write("secret.txt", &fake_key);
    assert!(secrets_found(r.path()).0.is_empty());
}

fn off_in(probe: &str, text: &str) -> Vec<String> {
    let r = module_repo();
    r.write(probe, text);
    checks_off(r.path(), &["crates".to_string()])
}

#[test]
fn allow_and_ignore_attributes_are_caught() {
    let allow = format!("#[{}(dead_code)]\nfn hidden() {{}}\n", "allow");
    assert_eq!(off_in("crates/store/src/x.rs", &allow).len(), 1);
    let ignore = format!("#[test]\n#[{}]\nfn x() {{}}\n", "ignore");
    assert_eq!(off_in("crates/store/src/x.rs", &ignore).len(), 1);
    let inner = format!("#![{}(unused)]\n", "allow");
    assert_eq!(off_in("crates/store/src/x.rs", &inner).len(), 1);
}

#[test]
fn web_check_disabling_is_caught() {
    let p = "crates/store/src/probe.ts";
    let dis = format!("// {}-next-line\nexport const x = 1;\n", "eslint-disable");
    assert_eq!(off_in(p, &dis).len(), 1);
    let ts = format!("// @ts-{}\nexport const x: number = \"1\";\n", "ignore");
    assert_eq!(off_in(p, &ts).len(), 1);
    let skip = format!("test.{}(\"x\", () => {{}});\n", "skip");
    assert_eq!(off_in(p, &skip).len(), 1);
    let only = format!("describe.{}(\"x\", () => {{}});\n", "only");
    assert_eq!(off_in(p, &only).len(), 1);
}

#[test]
fn description_words_and_node_modules_are_not_caught() {
    let p = "crates/store/src/probe.ts";
    let words = format!(
        "// 검사를 끄는 주석({})은 쓰지 않는다.\nexport const x = 1;\n",
        "eslint-disable"
    );
    assert!(off_in(p, &words).is_empty());
    let dis = format!("// {}\n", "eslint-disable");
    assert!(off_in("crates/store/web/node_modules/a.js", &dis).is_empty());
    assert!(off_in("crates/store/web/dist/a.js", &dis).is_empty());
}

#[test]
fn module_scope_only_scans_that_module() {
    let r = module_repo();
    let allow = format!("#[{}(dead_code)]\nfn hidden() {{}}\n", "allow");
    r.write("crates/ai/src/x.rs", &allow);
    assert!(checks_off(r.path(), &["crates/store".to_string()]).is_empty());
    assert_eq!(checks_off(r.path(), &["crates".to_string()]).len(), 1);
}

#[test]
fn error_blocks_work_like_grep_after_context() {
    let text = "a\nerror: one\nb\nc\nd\nerror[x]: two\ne\n";
    assert_eq!(
        error_blocks(text, 1),
        vec!["error: one", "b", "--", "error[x]: two", "e"]
    );
    assert_eq!(error_blocks("x\ny\n", 6), Vec::<String>::new());
}
