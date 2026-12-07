//! 전체 검사(G2)의 나머지 단계: 모양 · clippy · 시험 · 잠근 시험 · 원본 근거 · 비밀 · 바깥 주소 · 검사 끄기 · 설치 스크립트.

use crate::Fx;

fn verify(fx: &Fx) -> (i32, String) {
    fx.pi(&["verify"])
}

fn verify_store(fx: &Fx) -> (i32, String) {
    fx.pi(&["verify", "store"])
}

const LIB: &str = "crates/store/src/lib.rs";
const PROBE: &str = "crates/store/src/probe.ts";

pub fn cases(fx: &Fx) {
    fx.case(
        "모양이 다르면 잡는다 (fmt)",
        |f| f.append(LIB, "/// 값.\npub fn   ugly( )->i64{1}"),
        verify,
        &["✗ 1 모양"],
        true,
    );
    let clippy: [(&str, &str); 4] = [
        ("unwrap 을 잡는다 (clippy)", "/// 값.\npub fn u() -> i64 {\n    \"1\".parse::<i64>().unwrap()\n}"),
        ("todo! 를 잡는다 (clippy)", "/// 값.\npub fn td() -> i64 {\n    todo!()\n}"),
        ("문서 주석 없는 공개 항목을 잡는다", "pub fn nodoc() -> i64 {\n    1\n}"),
        ("println! 을 잡는다", "/// 값.\npub fn pr() {\n    println!(\"x\");\n}"),
    ];
    for (name, code) in clippy {
        fx.case(name, |f| f.append(LIB, code), verify, &["✗ 2a clippy"], true);
    }
    fx.case("깨진 테스트를 잡는다", |f| f.replace(LIB, "a + b", "a - b"), verify, &["✗ 3 테스트"], true);
    let lock = |f: &Fx, hash: &str| {
        f.write("docs/tasks/2026-12-06-x/spec.md", "# 시험\n");
        f.write(
            ".pipeline/tasks/2026-12-06-x.json",
            &format!(
                "{{\"tests\": {{\"1-1\": {{\"file\": \"crates/store/tests/t.rs\", \"module\": \"store\", \
                 \"lock\": false, \"at\": \"2026-12-06T00:00:00Z\", \"hash\": \"{hash}\"}}}}}}\n"
            ),
        );
    };
    fx.case(
        "작업이 잠근 시험이 바뀌면 잡는다",
        |f| lock(f, "0000"),
        verify_store,
        &["✗ 4 잠긴 시험이 바뀜: crates/store/tests/t.rs (2026-12-06-x 1-1)"],
        true,
    );
    fx.case(
        "작업이 잠근 시험이 없어지면 잡는다",
        |f| {
            lock(f, "0000");
            f.rm("crates/store/tests/t.rs");
        },
        verify_store,
        &["✗ 4 잠긴 시험이 없어짐"],
        true,
    );
    let drop_origin = |f: &Fx| {
        let t = f.read("docs/domain/origins.md");
        let a = t.find("### ai\n").unwrap_or(0);
        let b = t[a + 4..].find("\n### ").map_or(t.len(), |x| x + a + 4);
        f.write("docs/domain/origins.md", &format!("{}{}", &t[..a], t.get(b + 1..).unwrap_or_default()));
    };
    fx.case(
        "도메인 문서에 원본 동작 근거가 없으면 잡는다",
        drop_origin,
        verify,
        &["✗ 5b 원본 동작 근거 없음 (ai)"],
        true,
    );
    secrets(fx);
    disabled(fx);
    install(fx);
}

fn secrets(fx: &Fx) {
    let fake_key = format!("sk-{}{}", "ant-", "A".repeat(30));
    fx.case(
        "키처럼 생긴 글자를 잡는다",
        |f| f.write("docs/note.md", &format!("key = {fake_key}\n")),
        verify,
        &["✗ 7 비밀 글자"],
        true,
    );
    let envfile = |f: &Fx| {
        f.write("crates/store/.env", "X=1\n");
        f.git(&["add", "-f", "crates/store/.env"]);
    };
    fx.case("저장소에 들어온 .env 를 잡는다", envfile, verify, &["✗ 7 비밀 글자"], true);
    let host = format!("https://api.{}.com", "anthropic");
    fx.case(
        "테스트의 바깥 주소를 잡는다",
        |f| f.append("crates/ai/tests/t.rs", &format!("const H: &str = \"{host}\";")),
        verify,
        &["✗ 8 테스트에 바깥 주소: ai"],
        true,
    );
}

/// 검사를 끈 곳(결정 23: 화면 · 시험 TS 포함).
fn disabled(fx: &Fx) {
    fx.case(
        "#[allow] 로 검사를 끄면 잡는다",
        |f| f.append(LIB, "#[allow(dead_code)]\nfn hidden() {}"),
        verify,
        &["✗ 9 검사를 끈 곳"],
        true,
    );
    fx.case(
        "#[ignore] 로 테스트를 끄면 잡는다",
        |f| f.append(LIB, "#[cfg(test)]\nmod t {\n    #[test]\n    #[ignore]\n    fn x() {}\n}"),
        verify,
        &["✗ 9 검사를 끈 곳"],
        true,
    );
    let ts: [(&str, &str); 3] = [
        ("eslint-disable 주석으로 린트를 끄면 잡는다", "// eslint-disable-next-line\nexport const x = 1;\n"),
        ("@ts-ignore 로 형 검사를 끄면 잡는다", "// @ts-ignore\nexport const x: number = \"1\";\n"),
        ("시험을 .skip · .only 로 건너뛰면 잡는다", "test.skip(\"x\", () => {});\n"),
    ];
    for (name, text) in ts {
        fx.case(name, |f| f.write(PROBE, text), verify_store, &["✗ 9 검사를 끈 곳"], true);
    }
    fx.case(
        "설명 글 속의 eslint-disable 낱말은 잡지 않는다",
        |f| f.write(PROBE, "// 검사를 끄는 주석(eslint-disable)은 쓰지 않는다.\nexport const x = 1;\n"),
        verify_store,
        &["G2 통과"],
        false,
    );
}

/// 설치 스크립트 시험(결정 27): 전체 범위에서만 돌고, sha256 확인을 빼면 잡는다.
fn install(fx: &Fx) {
    if cfg!(windows) {
        println!("건너뜀: 설치 스크립트 시험 경우 — 까닭(윈도에는 sh 가 없을 수 있다, PD14)");
    } else {
        fx.case(
            "설치 스크립트가 SHA-256 확인을 빼면 잡는다 (전체 검사)",
            |f| f.replace("install.sh", "[ \"$want\" = \"$got\" ] || die", "true || die"),
            verify,
            &["✗ 11 설치 스크립트 시험"],
            true,
        );
    }
    fx.case(
        "설치 스크립트 시험은 모듈 범위에서는 돌지 않는다",
        |f| f.rm("install.sh"),
        verify_store,
        &["G2 통과"],
        false,
    );
}
