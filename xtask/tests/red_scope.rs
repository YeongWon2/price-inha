//! G1(red) 판정 — 옛 `scripts/selftest.py`의 red.sh 경우 가운데 cargo 없이 볼 수 있는 것.

mod verify_fixture;

use verify_fixture::module_repo;
use xtask::red::scope::{Scope, lock_scope, scope_with_deps};
use xtask::red::{count_tests, result_counts};

#[test]
fn counts_rust_and_web_tests() {
    let r = module_repo();
    r.write(
        "crates/store/tests/b.rs",
        "#[tokio::test]\nasync fn a() {}\n  #[test]\nfn b() {}\n",
    );
    r.write(
        "crates/store/tests/web/a.test.ts",
        "it(\"a\", () => {});\ntest.each([1])(\"b\", () => {});\n// it( 아님\n",
    );
    r.write("crates/store/tests/web/notes.md", "it(\"x\")\n");
    assert_eq!(count_tests(r.path(), "store"), (3, 2));
}

#[test]
fn result_lines_are_summed() {
    let out = "running 2 tests\ntest a ... ok\ntest result: ok. 2 passed; 0 failed; 0 ignored\n\
               test result: FAILED. 1 passed; 3 failed; 0 ignored\n";
    assert_eq!(result_counts(out), (3, 3));
}

#[test]
fn without_base_everything_runs() {
    let r = module_repo();
    assert_eq!(lock_scope(r.path(), "store", None), Scope::full());
    assert_eq!(
        lock_scope(r.path(), "store", Some("no-such-ref")),
        Scope::full()
    );
}

#[test]
fn new_test_file_runs_only_that_target() {
    let r = module_repo();
    r.write("crates/store/tests/t3.rs", "#[test]\nfn more() {}\n");
    let s = scope_with_deps(r.path(), "store", "HEAD", Some(vec![]));
    assert!(!s.rust_full && !s.web_full);
    assert_eq!(s.rust_targets, vec!["t3".to_string()]);
}

#[test]
fn unchanged_tests_skip_rust() {
    let r = module_repo();
    let s = scope_with_deps(r.path(), "store", "HEAD", Some(vec![]));
    assert!(!s.rust_full && s.rust_targets.is_empty() && !s.web_full && s.web_tests.is_empty());
}

#[test]
fn src_change_runs_everything() {
    let r = module_repo();
    r.append("crates/store/src/lib.rs", "// 고침");
    let s = scope_with_deps(r.path(), "store", "HEAD", Some(vec![]));
    assert!(s.rust_full && s.web_full);
}

#[test]
fn changed_dependency_runs_everything() {
    let r = module_repo();
    r.write("crates/secrets/src/lib.rs", "//! 가짜.\n");
    r.write("crates/store/tests/t3.rs", "#[test]\nfn more() {}\n");
    let s = scope_with_deps(r.path(), "store", "HEAD", Some(vec!["secrets".into()]));
    assert!(s.rust_full && s.web_full);
    let s = scope_with_deps(r.path(), "store", "HEAD", Some(vec![]));
    assert!(!s.rust_full);
    let s = scope_with_deps(r.path(), "store", "HEAD", None);
    assert!(s.rust_full && s.web_full);
}

#[test]
fn helper_module_change_runs_everything() {
    let r = module_repo();
    r.write("crates/store/tests/helper.rs", "pub fn h() {}\n");
    r.write(
        "crates/store/tests/u.rs",
        "mod helper;\n#[test]\nfn u() {}\n",
    );
    r.commit("도움 모듈");
    r.append("crates/store/tests/helper.rs", "// 고침");
    let s = scope_with_deps(r.path(), "store", "HEAD", Some(vec![]));
    assert!(s.rust_full);
}

#[test]
fn test_dir_target_and_web_tests() {
    let r = module_repo();
    r.write("crates/store/tests/flow/main.rs", "#[test]\nfn f() {}\n");
    r.write("crates/store/tests/flow/part.rs", "\n");
    r.write("crates/store/tests/web/a.test.ts", "it(\"a\", () => {});\n");
    r.write("crates/store/tests/e2e/a.spec.ts", "\n");
    let s = scope_with_deps(r.path(), "store", "HEAD", Some(vec![]));
    assert!(!s.rust_full && !s.web_full);
    assert_eq!(s.rust_targets, vec!["flow".to_string()]);
    assert_eq!(s.web_tests, vec!["tests/web/a.test.ts".to_string()]);
    r.write("crates/store/tests/web/setup.ts", "\n");
    let s = scope_with_deps(r.path(), "store", "HEAD", Some(vec![]));
    assert!(s.web_full && !s.rust_full);
}
