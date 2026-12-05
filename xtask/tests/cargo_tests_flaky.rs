//! 모듈마다 나눠 시험 · 흔들림 다시 돌리기 시험 (옛 scripts/selftest.py 의 "흔들림" 경우들).

use std::path::Path;

use tempfile::TempDir;
use xtask::cargo_tests::{failures, run_with};

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

#[test]
fn failures_reads_targets_and_windows_paths() {
    let out = "\
     Running unittests src\\lib.rs (target\\debug\\deps\\pi_market-1.exe)
running 1 test
test inner ... ok
test result: ok. 1 passed; 0 failed
     Running tests\\t.rs (target\\debug\\deps\\t-2.exe)
running 2 tests
test flaky_once ... FAILED
test adds ... ok
test result: FAILED. 1 passed; 1 failed
error: test failed, to rerun pass `-p pi-market --test t`
";
    let got = failures(out).unwrap();
    assert_eq!(got, vec![(s(&["--test", "t"]), "flaky_once".to_string())]);
}

#[test]
fn failures_lib_and_main_rs_targets() {
    let out = "\
     Running unittests src/lib.rs (target/debug/deps/x)
test a::b ... FAILED
test result: FAILED. 0 passed; 1 failed
     Running tests/big/main.rs (target/debug/deps/big)
test c ... FAILED
test result: FAILED. 0 passed; 1 failed
error: 2 targets failed:
    `-p pi-x --lib`
    `-p pi-x --test big`
";
    let got = failures(out).unwrap();
    assert_eq!(got[0], (s(&["--lib"]), "a::b".to_string()));
    assert_eq!(got[1], (s(&["--test", "big"]), "c".to_string()));
}

#[test]
fn failures_unknown_or_crashed_targets_are_real_failures() {
    // 대상이 통째로 죽음: cargo 는 실패라 적었지만 FAILED 시험이 없다
    let crashed = "\
     Running tests/t.rs (x)
test a ... FAILED
test result: FAILED. 0 passed; 1 failed
     Running tests/u.rs (y)
error: test failed, to rerun pass `-p pi-x --test t`
error: test failed, to rerun pass `-p pi-x --test u`
";
    assert!(failures(crashed).is_none());
    let doc = "   Doc-tests pi_x\ntest src/lib.rs - f (line 3) ... FAILED\n";
    assert!(failures(doc).is_none());
    assert!(failures("test a ... FAILED\n").is_none());
    assert!(failures("").is_none());
}

struct Ws {
    dir: TempDir,
}

impl Ws {
    fn new() -> Ws {
        let w = Ws {
            dir: tempfile::tempdir().unwrap(),
        };
        w.write(
            "Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n",
        );
        for m in ["market", "store"] {
            w.write(
                &format!("crates/{m}/Cargo.toml"),
                &format!("[package]\nname = \"pi-{m}\"\nedition = \"2024\"\nversion = \"0.0.0\"\n"),
            );
            w.write(
                &format!("crates/{m}/src/lib.rs"),
                "pub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n",
            );
            w.write(
                &format!("crates/{m}/tests/t.rs"),
                &format!("#[test]\nfn adds() {{\n    assert_eq!(pi_{m}::add(1, 2), 3);\n}}\n"),
            );
        }
        w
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

    fn flaky(&self, m: &str, name: &str) {
        let flag = self.p().join(format!("flag-{name}"));
        let flag = flag.to_string_lossy().replace('\\', "/");
        self.append(
            &format!("crates/{m}/tests/t.rs"),
            &format!(
                "#[test]\nfn {name}() {{\n    let p = std::path::Path::new(\"{flag}\");\n    if !p.exists() {{\n        std::fs::write(p, \"1\").unwrap();\n        panic!(\"처음엔 실패\");\n    }}\n}}"
            ),
        );
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        let mut out = String::new();
        let code = run_with(self.p(), &s(args), &mut |l| {
            out.push_str(l);
            out.push('\n');
        });
        (code, out)
    }
}

fn has_all(out: &str, want: &[&str]) {
    for w in want {
        assert!(out.contains(w), "{w:?} 가 없다:\n{out}");
    }
}

/// 한 가짜 워크스페이스에서 차례로(빌드를 나눠 쓴다).
#[test]
fn flaky_rerun_cases() {
    let w = Ws::new();
    // 통과: 개수를 센다
    let (code, out) = w.run(&["market"]);
    assert_eq!(code, 0, "{out}");
    has_all(&out, &["✓ 3 테스트: market — 통과 1개"]);

    // 한 번 떨어진 시험은 혼자 다시 돌려 통과하면 통과로 치고 기록한다. 흔들림으로 통과한 모듈은 --out 에 넣지 않는다.
    w.flaky("market", "flaky_once");
    let okf = w.p().join("ok-mods");
    let okf_s = okf.to_string_lossy().to_string();
    let (code, out) = w.run(&["--out", &okf_s, "market"]);
    assert_eq!(code, 0, "{out}");
    has_all(
        &out,
        &[
            "✓ 3 테스트: market — 통과(흔들림 다시 돌림)",
            "흔들림: flaky_once — 혼자 다시 돌려 통과",
        ],
    );
    assert_eq!(std::fs::read_to_string(&okf).unwrap(), "");
    let fl = std::fs::read_to_string(w.p().join(".pipeline/flaky.json")).unwrap();
    has_all(
        &fl,
        &["\"pi-market flaky_once\": {\n  \"count\": 1,\n  \"last\": \""],
    );

    // 다시 흔들리면 횟수가 쌓인다
    std::fs::remove_file(w.p().join("flag-flaky_once")).unwrap();
    let (code, _) = w.run(&["market:t"]);
    assert_eq!(code, 0);
    let fl = std::fs::read_to_string(w.p().join(".pipeline/flaky.json")).unwrap();
    has_all(&fl, &["\"count\": 2"]);

    // 흔들림 없이 통과하면 --out 에 적는다
    let (code, out) = w.run(&["--out", &okf_s, "market:t,lib"]);
    assert_eq!(code, 0, "{out}");
    has_all(&out, &["✓ 3 테스트: market (t · lib) — 통과"]);
    assert_eq!(std::fs::read_to_string(&okf).unwrap(), "market\n");

    // 혼자 다시 돌려도 떨어지면 실패다
    w.append(
        "crates/market/tests/t.rs",
        "#[test]\nfn always_bad() {\n    panic!(\"늘 실패\");\n}",
    );
    let (code, out) = w.run(&["market"]);
    assert_eq!(code, 1);
    has_all(
        &out,
        &["✗ 3 테스트: market", "혼자 다시 돌려도 실패: always_bad"],
    );

    // 돈 · 안전 모듈(store)은 혼자 다시 돌려 통과로 치지 않는다
    w.flaky("store", "flaky_risk");
    let (code, out) = w.run(&["store"]);
    assert_eq!(code, 1);
    has_all(
        &out,
        &[
            "✗ 3 테스트: store",
            "돈 · 안전 모듈이라 흔들림 다시 돌리기를 하지 않는다",
        ],
    );

    // 컴파일이 안 되면 1
    w.append("crates/store/src/lib.rs", "fn broken( {");
    let (code, out) = w.run(&["store"]);
    assert_eq!(code, 1);
    has_all(&out, &["✗ 3 테스트: 컴파일 안 됨"]);
}

#[test]
fn usage_without_modules() {
    let w = Ws::new();
    assert_eq!(w.run(&[]).0, 2);
    assert_eq!(w.run(&["--out", "x"]).0, 2);
}
