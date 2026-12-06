//! 동작 잠금 G1의 범위 · G1(red 확인) · 그래프 실행기 · 범위 권한.

use serde_json::Value;

use crate::Fx;

pub const TODO_LIB: &str =
    "//! 가짜 모듈.\npub mod error;\n\n/// 더한다.\npub fn add(_a: i64, _b: i64) -> i64 {\n    todo!()\n}\n";

pub fn todo_lib(f: &Fx) {
    f.write("crates/store/src/lib.rs", TODO_LIB);
}

pub fn pl(f: &Fx, args: &[&str]) -> (i32, String) {
    let mut v = vec!["pipeline"];
    v.extend_from_slice(args);
    f.pi(&v)
}

/// `state.json`의 값 하나(`모듈.키`).
pub fn state(f: &Fx, m: &str, key: &str) -> String {
    let v: Value = serde_json::from_str(&f.read(".pipeline/state.json")).unwrap_or_default();
    match v.get(m).and_then(|d| d.get(key)) {
        Some(Value::String(s)) => s.clone(),
        Some(x) => x.to_string(),
        None => String::new(),
    }
}

/// 상태 파일의 모듈 값을 바꾼다(없으면 그래프의 모듈로 만든다).
pub fn set_state(f: &Fx, mods: &[(&str, &[(&str, Value)])]) {
    let mut d: serde_json::Map<String, Value> =
        serde_json::from_str(&f.read(".pipeline/state.json")).unwrap_or_default();
    if d.is_empty() {
        for m in crate::modules() {
            d.insert(m, serde_json::json!({"stage": "todo", "fails": 0, "last_fail": "", "rounds": 0, "log": []}));
        }
    }
    for (m, kv) in mods {
        if let Some(Value::Object(o)) = d.get_mut(*m) {
            for (k, v) in *kv {
                o.insert((*k).to_string(), v.clone());
            }
        }
    }
    f.write(".pipeline/state.json", &Value::Object(d).to_string());
}

/// 작업 폴더가 깨끗하면 뒤 출력을 그대로, 아니면 실패.
pub fn clean_then(f: &Fx, out: String) -> (i32, String) {
    let st = f.git(&["status", "--porcelain"]).1;
    if st.trim().is_empty() { (0, out) } else { (1, format!("작업 폴더가 깨끗하지 않다:\n{st}")) }
}

fn lock_new_test(f: &Fx) {
    f.write("crates/store/tests/t3.rs", "#[test]\nfn more() {\n    assert_eq!(pi_store::add(2, 2), 4);\n}\n");
}

pub fn cases(fx: &Fx) {
    fx.case(
        "동작 잠금 G1: 기준 판 대비 바뀐 · 새 시험 대상만 돈다",
        lock_new_test,
        |f| f.pi(&["red", "store", "--lock", "--base", "HEAD"]),
        &["동작 잠금 범위: 바뀐 · 새 시험 대상만 — t3", "✓ 3 테스트: store (t3)", "G1 통과: store (동작 잠금)"],
        false,
    );
    fx.case(
        "동작 잠금 G1: 기대는 크레이트가 기준 뒤에 바뀌면 모듈 시험 전부",
        |f| {
            lock_new_test(f);
            f.add_dep("crates/ai", "pi-secrets = { path = \"../secrets\" }");
            f.git(&["commit", "-qam", "ai 가 secrets 에 기댐"]);
            f.tag("lockbase");
            f.append("crates/secrets/src/lib.rs", "// 고침");
        },
        |f| f.pi(&["red", "ai", "--lock", "--base", "lockbase"]),
        &["모듈 시험 전부", "G1 통과: ai (동작 잠금)"],
        false,
    );
    red(fx);
    executor(fx);
}

fn red(fx: &Fx) {
    let red = |f: &Fx| f.pi(&["red", "store"]);
    fx.case("G1: 테스트가 이미 통과하면 red 가 아니라고 한다", |_| {}, red, &["이미 통과함"], true);
    fx.case("G1: 뼈대만 있고 테스트가 실패하면 통과", todo_lib, red, &["G1 통과"], false);
    fx.case(
        "G1: 필수 번호가 빠지면 잡는다",
        |f| {
            todo_lib(f);
            f.write("crates/store/tests/t.rs", "#[test]\nfn adds() {\n    assert_eq!(pi_store::add(1, 2), 3);\n}\n");
        },
        red,
        &["필수 번호 빠짐"],
        true,
    );
    fx.case(
        "G1: 테스트 이름이 clippy 에 걸리면 잡는다 (잠그기 전에)",
        |f| {
            todo_lib(f);
            f.append(
                "crates/store/tests/t.rs",
                "#[test]\nfn uses_IP_name() {\n    assert_eq!(pi_store::add(1, 2), 3);\n}",
            );
        },
        red,
        &["✗ 테스트 clippy"],
        true,
    );
    fx.case(
        "G1: 컴파일이 안 되면 잡는다",
        |f| f.append("crates/store/tests/t.rs", "fn broken( {"),
        red,
        &["컴파일 안 됨"],
        true,
    );
}

fn executor(fx: &Fx) {
    fx.case(
        "그래프: 처음에는 gate 를 시작할 수 없다 (앞 모듈이 안 끝남)",
        |_| {},
        |f| pl(f, &["start", "N1", "gate"]),
        &["아직"],
        true,
    );
    fx.case(
        "그래프: red 확인 없이 구현을 시작할 수 없다",
        |_| {},
        |f| pl(f, &["start", "N2", "store"]),
        &["아직"],
        true,
    );
    fx.case(
        "그래프: 처음에 시작할 수 있는 것은 N1 네 개",
        |_| {},
        |f| pl(f, &["next"]),
        &["N1 store", "N1 secrets", "N1 ai", "N1 market"],
        false,
    );
    let three_fails = |f: &Fx| {
        for _ in 0..3 {
            pl(f, &["start", "N1", "store"]);
            pl(f, &["gate", "G1", "store"]);
        }
    };
    fx.case("반복: 같은 실패 3번이면 사람에게 넘긴다", three_fails, |f| pl(f, &["status"]), &["사람에게"], false);
    fx.case(
        "그래프: G1 을 통과하면 바로 잠기고 작업 폴더가 깨끗하다",
        |f| {
            todo_lib(f);
            f.git(&["tag", "-d", "red/store"]);
            pl(f, &["start", "N1", "store"]);
            pl(f, &["gate", "G1", "store"]);
        },
        |f| {
            let tags = f.git(&["tag", "-l", "red/store"]).1;
            clean_then(f, format!("{tags}{}", state(f, "store", "stage")))
        },
        &["red/store", "locked"],
        false,
    );
    fx.case(
        "그래프: G2 를 통과한 구현은 바로 커밋되어 작업 폴더가 깨끗하다",
        |f| {
            pl(f, &["start", "N1", "store"]);
            set_state(f, &[("store", &[("stage", "n2".into())])]);
            f.append("crates/store/src/lib.rs", "/// 뺀다.\npub fn sub(a: i64, b: i64) -> i64 {\n    a - b\n}");
            pl(f, &["gate", "G2", "store"]);
        },
        |f| {
            let s = f.git(&["log", "-1", "--format=%s"]).1;
            clean_then(f, s)
        },
        &["feat(store)"],
        false,
    );
    fx.case(
        "권한: 그래프 밖의 조사 문서는 노드의 범위 검사에 걸리지 않는다",
        |f| {
            pl(f, &["start", "N1", "store"]);
            f.write("docs/research/x.md", "조사\n");
        },
        |f| pl(f, &["scope"]),
        &["모두 맡은 범위 안"],
        false,
    );
    fx.case(
        "권한: 맡지 않은 곳을 고치면 잡는다",
        |f| {
            pl(f, &["start", "N1", "store"]);
            f.append("crates/ai/src/lib.rs", "// 남의 모듈");
        },
        |f| pl(f, &["scope"]),
        &["맡지 않은 곳"],
        true,
    );
}
