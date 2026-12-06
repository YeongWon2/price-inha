//! 깨끗한 저장소 · 아키텍처(의존 · 공급망 · 금지 모양 · 구조 · 크기).

use crate::{Fx, rules};

/// 금지 모양마다 "어긴 코드 한 줄"과 넣을 파일. architecture.toml에 모양을 더하면 여기에도 더해야 한다(없으면 실패).
const PATTERN_SAMPLES: [(&str, &str, &str); 14] = [
    ("ARCH-MONEY-FLOAT", "crates/market/src/lib.rs", "/// 값.\npub const PRICE: f64 = 1.0;"),
    ("ARCH-ORDER-API", "crates/market/src/lib.rs", "/// 값.\npub const P: &str = \"/api/v1/orders\";"),
    ("ARCH-SECRET-FILES", "crates/ai/src/lib.rs", "/// 값.\npub const F: &str = \".env\";"),
    ("ARCH-ENV-READ", "crates/gate/src/lib.rs", "/// 값.\npub fn e() -> bool { std::env::var(\"X\").is_ok() }"),
    (
        "ARCH-CLOCK",
        "crates/store/src/lib.rs",
        "/// 값.\npub fn t() -> std::time::SystemTime { std::time::SystemTime::now() }",
    ),
    ("ARCH-PAPER-PURE", "crates/paper/src/lib.rs", "/// 값.\npub fn p() { let _ = std::fs::read(\"x\"); }"),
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
    ("ARCH-RULES-PURE", "crates/template/src/lib.rs", "/// 값.\npub fn p() { let _ = std::fs::read(\"x\"); }"),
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
    ("ARCH-REAL-BROKER", "crates/rules/src/lib.rs", "/// 값.\npub struct R;\nimpl pi_paper::Broker for R {}"),
    ("CONV-BIND-ALL", "crates/gate/src/lib.rs", "/// 값.\npub const B: &str = \"0.0.0.0:8080\";"),
];

fn arch(fx: &Fx) -> (i32, String) {
    fx.pi(&["arch"])
}

fn none(_: &Fx) {}

pub fn cases(fx: &Fx) {
    fx.case("깨끗한 저장소: 아키텍처 검사 통과", none, arch, &[], false);
    fx.case("깨끗한 저장소: 전체 검사(G2) 통과", none, |f| f.pi(&["verify"]), &["G2 통과"], false);
    fx.case("깨끗한 저장소: 모듈 하나만 검사해도 통과", none, |f| f.pi(&["verify", "store"]), &["G2 통과"], false);
    fx.case(
        "모듈 하나만 검사할 때 다른 모듈의 문제는 넘어간다",
        |f| f.rm("crates/ai/src/error.rs"),
        |f| f.pi(&["verify", "store"]),
        &["G2 통과"],
        false,
    );
    fx.case(
        "모듈 하나만 검사할 때 그 모듈의 문제는 잡는다",
        |f| f.rm("crates/store/src/error.rs"),
        |f| f.pi(&["verify", "store"]),
        &["[CONV-ERROR-FILE]"],
        true,
    );
    deps(fx);
    supply(fx);
    patterns(fx);
    structure(fx);
}

fn deps(fx: &Fx) {
    fx.case(
        "의존 방향을 어기면 잡는다 (ai → store)",
        |f| f.add_dep("crates/ai", "pi-store = { path = \"../store\" }"),
        arch,
        &["[ARCH-DEP-DIR]"],
        true,
    );
    let ext = |f: &Fx| {
        f.vendor("leftpad");
        f.add_dep("crates/store", "leftpad = { path = \"../../../vendor/leftpad\" }");
    };
    fx.case("허용 목록에 없는 바깥 의존을 잡는다", ext, arch, &["[ARCH-DEP-EXT]"], true);
    let ban = |f: &Fx| {
        f.vendor("openssl-sys");
        f.add_dep("crates/server", "openssl-sys = { path = \"../../../vendor/openssl-sys\" }");
    };
    fx.case("금지된 의존을 잡는다 (openssl-sys)", ban, arch, &["[ARCH-DEP-BAN]"], true);
    let pinned = |f: &Fx| {
        f.vendor("thiserror");
        f.add_dep("crates/store", "thiserror = { path = \"../../../vendor/thiserror\", version = \"0.0.0\" }");
    };
    fx.case(
        "크레이트에 판을 직접 적으면 잡는다 (workspace.dependencies)",
        pinned,
        arch,
        &["[ARCH-DEP-WORKSPACE] crates/store/Cargo.toml:"],
        true,
    );
    let extra = |f: &Fx| {
        crate::copy_dir(&f.p("crates/store"), &f.p("crates/extra"));
        f.replace("crates/extra/Cargo.toml", "pi-store", "pi-extra");
    };
    fx.case("표에 없는 크레이트를 잡는다", extra, arch, &["[ARCH-CRATE]"], true);
}

fn supply(fx: &Fx) {
    fx.case(
        "허용 목록에 없는 새 바깥 의존을 workspace.dependencies 에 더하면 잡는다",
        |f| f.replace("Cargo.toml", "[workspace.dependencies]\n", "[workspace.dependencies]\nleftpad = \"1.0.0\"\n"),
        arch,
        &["[ARCH-DEP-NEW] Cargo.toml"],
        true,
    );
    let web_dep = |f: &Fx| {
        f.write(
            "crates/server/web/package.json",
            "{\"name\": \"x\", \"private\": true, \"dependencies\": {\"three\": \"0.0.1\"}, \"devDependencies\": {\"left-pad\": \"1.3.0\"}}\n",
        );
    };
    fx.case(
        "허용 목록 밖의 화면(npm) 의존 이름을 잡는다",
        web_dep,
        arch,
        &["[ARCH-WEB-DEP] crates/server/web/package.json"],
        true,
    );
    let times = fx.tmp.join("supply-fixture.json");
    let _ = std::fs::write(
        &times,
        "{\"now\": \"2026-11-24T00:00:00Z\", \"cargo\": {\"leftpad@9.9.9\": \"2026-11-20T00:00:00Z\", \"leftpad@9.9.8\": \"2026-10-01T00:00:00Z\"}}\n",
    );
    let times = times.to_string_lossy().into_owned();
    let run = |f: &Fx| f.pi(&["supply", "--since", "base", "--offline-fixture", &times]);
    let new_lock = |f: &Fx, ver: &str| {
        f.append(
            "Cargo.lock",
            &format!("[[package]]\nname = \"leftpad\"\nversion = \"{ver}\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\""),
        );
    };
    fx.case(
        "발행일: 기준에 없던 새 판이 14일 안이면 잡는다",
        |f| new_lock(f, "9.9.9"),
        run,
        &["[SUPPLY-YOUNG] cargo leftpad 9.9.9"],
        true,
    );
    fx.case("발행일: 14일이 지난 새 판은 통과", |f| new_lock(f, "9.9.8"), run, &["공급망 발행일 통과"], false);
    let secfix = |f: &Fx| {
        new_lock(f, "9.9.9");
        f.replace(
            "tools/pi-dev/architecture.toml",
            "security_fixes = [\n",
            "security_fixes = [\n  { crate = \"leftpad\", version = \"9.9.9\", advisory = \"RUSTSEC-0000-0000\", reason = \"시험\" },\n",
        );
    };
    fx.case(
        "발행일: 14일 안이어도 security_fixes 에 적힌 보안 수정 판은 통과 (결정 9)",
        secfix,
        run,
        &["[SUPPLY-SECFIX] cargo leftpad 9.9.9", "공급망 발행일 통과"],
        false,
    );
}

/// 규칙 파일의 모든 금지 모양에 어긴 표본이 있어야 한다(PD25).
fn patterns(fx: &Fx) {
    let r = rules();
    let ids: Vec<String> = r
        .get("patterns")
        .and_then(toml::Value::as_array)
        .map(|a| a.iter().filter_map(|p| p.get("id")?.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    for pid in ids {
        let Some((_, rel, line)) = PATTERN_SAMPLES.iter().find(|(id, ..)| *id == pid) else {
            fx.record(
                false,
                &format!("{pid}: 자체 시험 표본 없음 — tests/selftest/arch.rs 의 PATTERN_SAMPLES 에 더한다"),
            );
            continue;
        };
        let want = format!("[{pid}]");
        fx.case(&format!("금지 모양을 잡는다: {pid}"), |f| f.append(rel, line), arch, &[&want], true);
    }
    fx.case(
        "주석 안의 글자는 잡지 않는다",
        |f| f.append("crates/market/src/lib.rs", "// f64 를 쓰지 않는다"),
        arch,
        &[],
        false,
    );
    fx.case(
        "허용된 곳은 잡지 않는다 (secrets 의 키 파일 이름)",
        |f| f.append("crates/secrets/src/lib.rs", "/// 값.\npub const F: &str = \".env\";"),
        arch,
        &[],
        false,
    );
}

fn limit(key: &str) -> usize {
    rules()
        .get("limits")
        .and_then(|l| l.get(key))
        .and_then(toml::Value::as_integer)
        .and_then(|x| usize::try_from(x).ok())
        .unwrap_or(500)
}

fn structure(fx: &Fx) {
    fx.case(
        "라이브러리에 main.rs 가 있으면 잡는다",
        |f| f.write("crates/store/src/main.rs", "fn main() {}\n"),
        arch,
        &["[ARCH-ONE-BIN]"],
        true,
    );
    fx.case("error.rs 가 없으면 잡는다", |f| f.rm("crates/ai/src/error.rs"), arch, &["[CONV-ERROR-FILE]"], true);
    let big = limit("max_src_lines") + 5;
    let long_file: String =
        (0..big).map(|i| format!("/// 값.\npub const C{i}: i64 = {i};")).collect::<Vec<_>>().join("\n");
    fx.case(
        "너무 긴 파일을 잡는다",
        |f| f.append("crates/store/src/lib.rs", &long_file),
        arch,
        &["[CONV-FILE-SIZE]"],
        true,
    );
    let n = limit("max_fn_lines") + 5;
    let long_fn =
        format!("/// 길다.\npub fn long() -> i64 {{\n    let mut x = 0;\n{}    x\n}}", "    x += 1;\n".repeat(n));
    fx.case(
        "너무 긴 함수를 잡는다",
        |f| f.append("crates/store/src/lib.rs", &long_fn),
        arch,
        &["[CONV-FN-SIZE]"],
        true,
    );
}
