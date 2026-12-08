//! 영향 범위 · 영향 시험(QMIT 결정 6, 2026-11-28) · 캐시 · 흔들림.

use crate::Fx;

const ZERO: &str = "0000000000000000000000000000000000000000";

fn touch(f: &Fx, m: &str) {
    f.append(&format!("crates/{m}/src/lib.rs"), "const _: () = ();"); // 코드 한 줄(주석만이면 시험을 고르지 않는다, 결정 20)
}

fn dep_then_touch(f: &Fx) {
    f.add_dep("crates/ai", "pi-secrets = { path = \"../secrets\" }");
    f.git(&["commit", "-qam", "ai 가 secrets 에 기댐"]);
    touch(f, "secrets");
}

fn plan(f: &Fx) -> (i32, String) {
    f.pi(&["affected", "plan", "--base", "HEAD"])
}

fn vaff(f: &Fx) -> (i32, String) {
    f.pi(&["verify", "--affected", "--base", "HEAD"])
}

/// 두 번 돌린 출력(둘째만 보되, 첫째가 실패하면 그 코드).
fn twice(f: &Fx, args: &[&str]) -> (i32, String) {
    let first = f.pi(args);
    if first.0 != 0 {
        return first;
    }
    f.pi(args)
}

/// Cargo.lock에서 market만 바깥 의존 fakedep 1.0.0에 닿게 한다 — 글만 고친다(계획만 보는 경우에 쓴다).
fn lock_dep(f: &Fx) {
    let lock = f.read("Cargo.lock");
    let at = lock.find("name = \"pi-market\"").unwrap_or_default();
    let end = lock[at..]
        .find(
            "

",
        )
        .map_or(lock.len(), |e| at + e);
    let block = "

[[package]]
name = \"fakedep\"
version = \"1.0.0\"
source = \"registry+x\"
";
    let lock = format!(
        "{}
dependencies = [
 \"fakedep\",
]{}",
        &lock[..end],
        &lock[end..]
    );
    f.write("Cargo.lock", &format!("{}{block}", lock.trim_end()));
}

fn mods_is(f: &Fx, want: &str) -> (i32, String) {
    let (c, out) = f.pi(&["affected", "mods", "--base", "HEAD"]);
    if c == 0 && out.trim() == want { (0, "맞음".into()) } else { (1, out) }
}

/// 계획 출력의 `이름=값` 줄 값(셸 따옴표를 벗긴다).
fn var(out: &str, name: &str) -> Option<String> {
    let v = out.lines().find_map(|l| l.strip_prefix(&format!("{name}=")))?;
    Some(v.trim_matches('\'').to_string())
}

/// 고른 시험: `모듈:대상,대상`(대상을 좁히지 않으면 `모듈:*`)을 빈칸으로 이은 것.
fn picked(out: &str) -> String {
    let mods = var(out, "ALL_TEST_MODS").unwrap_or_default();
    mods.split_whitespace()
        .map(|m| {
            let t = var(out, &format!("TARGETS_{m}")).map_or_else(|| "*".to_string(), |t| t.replace(' ', ","));
            format!("{m}:{t}")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// 고른 시험이 `want`와 정확히 같은가(같으면 첫 줄 "맞음", 출력도 함께).
fn picked_is(f: &Fx, want: &str) -> (i32, String) {
    let (c, out) = plan(f);
    let got = picked(&out);
    if c == 0 && got == want {
        (0, format!("맞음\n{out}"))
    } else {
        (1, format!("고름: [{got}] / 기대: [{want}]\n{out}"))
    }
}

/// 모듈 `m`에 글 `lit`을 지나가는 줄에 담은 시험 대상 `t`를 더하고, 재고(흉내), 커밋한다.
fn reader(f: &Fx, m: &str, t: &str, lit: &str) {
    f.write(&format!("crates/{m}/tests/{t}.rs"), &format!("#[test]\nfn reads() {{\n    let _ = {lit:?};\n}}\n"));
    f.measure_fake();
    f.git(&["add", "-A"]);
    f.git(&["commit", "-qm", &format!("{m} 에 읽는 시험 {t}")]);
}

pub fn cases(fx: &Fx) {
    fx.case(
        "영향 범위: 크레이트 하나를 고치면 그 크레이트와 기대는 크레이트",
        dep_then_touch,
        |f| mods_is(f, "secrets ai"),
        &["맞음"],
        false,
    );
    fx.case(
        "영향 범위: 주석 · 공백만 고치면 시험 없이 그 크레이트 clippy만(결정 20)",
        |f| f.append("crates/store/src/lib.rs", "// 설명만 고침\n\n/* 덩이 주석 */"),
        plan,
        &[
            "코드 영향 없음(주석 · 공백만 바뀜): crates/store/src/lib.rs",
            "건너뜀: 3 테스트 store — 까닭(영향 없음)",
            "clippy store: 주석 · 공백만 바뀜(clippy만)",
        ],
        false,
    );
    fx.case(
        "영향 범위: 검사기 소스를 고치면 크레이트 시험 없이 검사기 시험(0b)만",
        |f| f.append("tools/pi-dev/src/main.rs", "// 고침"),
        plan,
        &["MODE=affected", "ALL_TEST_MODS=''", "PIDEV=run", "검사기 파일이 바뀜: tools/pi-dev/src/main.rs"],
        false,
    );
    fx.case(
        "영향 범위: 설치 스크립트를 고치면 크레이트 시험 없이 설치 스크립트 시험(11)만",
        |f| f.append("install.sh", "# 고침"),
        plan,
        &["MODE=affected", "ALL_TEST_MODS=''", "INSTALL=run", "PIDEV=none"],
        false,
    );
    fx.case(
        "영향 범위: 크레이트 밖 파일(.github)이 바뀌면 그 파일을 읽는 시험 대상만",
        |f| {
            reader(f, "server", "wf", ".github/workflows/release.yml");
            f.write(".github/workflows/release.yml", "name: release\n");
        },
        |f| picked_is(f, "server:wf"),
        &["맞음", "근거 server/wf: 읽는 파일이 바뀜 — .github/workflows/release.yml"],
        false,
    );
    roots(fx);
    roots_more(fx);
    connected(fx);
    connected_more(fx);
    fx.case(
        "영향 범위: 문서만 고치면 시험은 없고 정적 검사만 돈다",
        |f| f.append("docs/domain/decisions.md", "고침"),
        vaff,
        &["바뀐 코드 없음", "✓ 5b 원본 동작 근거: store", "G2 통과"],
        false,
    );
    fx.case(
        "영향 범위: 실측 기록(tools/test-map)만 바뀌면 전체로 넘어가지 않고 시험도 없다",
        |f| f.write("tools/test-map/store/suite.json", "{\"at\":\"t\",\"files\":{}}"),
        plan,
        &["MODE=affected", "ALL_TEST_MODS=''"],
        false,
    );
    tests(fx);
    web(fx);
    web_more(fx);
    cache(fx);
    full_cache(fx);
    flaky(fx);
}

/// 영향 범위: 크레이트 밖 루트 파일(Cargo.lock · Cargo.toml · clippy.toml · 훅 · 공급망 설정)은 읽는 검사만.
fn roots(fx: &Fx) {
    fx.case(
        "영향 범위: Cargo.lock 에서 바깥 의존 판이 바뀌면 그 의존에 닿는 크레이트만",
        |f| {
            lock_dep(f);
            f.git(&["commit", "-qam", "market 이 fakedep 에 기댐"]);
            f.replace(
                "Cargo.lock",
                "name = \"fakedep\"
version = \"1.0.0\"",
                "name = \"fakedep\"
version = \"1.0.1\"",
            );
        },
        |f| {
            let (c, out) = plan(f);
            let (m, mods) = mods_is(f, "market");
            (
                c.max(m),
                format!(
                    "{out}
{mods}"
                ),
            )
        },
        &["맞음", "시험 market: 쓰는 의존이 바뀜(Cargo.toml · Cargo.lock)"],
        false,
    );
    fx.case(
        "영향 범위: 루트 Cargo.toml 의 공통 의존 한 줄이 바뀌면 그 의존을 적은 크레이트만",
        |f| {
            f.add_dep("crates/ai", "pi-secrets.workspace = true");
            f.git(&["commit", "-qam", "ai 가 공통 의존 pi-secrets 를 적음"]);
            f.replace(
                "Cargo.toml",
                "pi-secrets = { path = \"crates/secrets\", version = \"0.1.0\" }",
                "pi-secrets = { path = \"crates/secrets\", version = \"0.1.0\", default-features = false }",
            );
        },
        |f| {
            let (c, out) = plan(f);
            let (m, mods) = mods_is(f, "ai");
            (
                c.max(m),
                format!(
                    "{out}
{mods}"
                ),
            )
        },
        &["맞음", "시험 ai: 쓰는 의존이 바뀜(Cargo.toml · Cargo.lock)"],
        false,
    );
    fx.case(
        "영향 범위: 루트 Cargo.toml 의 공통 설정(lints 등)이 바뀌면 시험 없이 빌드 · 정적 분석만",
        |f| f.replace("Cargo.toml", "dbg_macro = \"deny\"", "dbg_macro = \"forbid\""),
        |f| picked_is(f, ""),
        &[
            "맞음",
            "MODE=affected",
            "  clippy market: Cargo.toml 의 공통 설정이 바뀜(빌드 · 정적 분석만)",
            "CLIPPY_MODS='store",
        ],
        false,
    );
    fx.case(
        "영향 범위: 컴파일러 판(rust-toolchain)만 바뀌면 시험 없이 빌드 · 정적 분석만",
        |f| f.write("rust-toolchain.toml", "[toolchain]\nchannel = \"stable\"\n"),
        |f| picked_is(f, ""),
        &["맞음", "MODE=affected", "  clippy market: 컴파일러 판이 바뀜(빌드 · 정적 분석만)", "CLIPPY_MODS='store"],
        false,
    );
}

/// 크레이트 밖 루트 파일(이어서).
fn roots_more(fx: &Fx) {
    fx.case(
        "영향 범위: 도구 설정(clippy.toml)이 바뀌면 설정 보호 검사만",
        |f| f.append("clippy.toml", "# 고침"),
        |f| picked_is(f, ""),
        &["맞음", "MODE=affected", "CLIPPY_MODS=''", "도구 설정이 바뀜: clippy.toml — 설정 보호 검사만"],
        false,
    );
    fx.case(
        "영향 범위: 훅 설정 · 공급망 설정만 고치면 크레이트 시험 없이 정적 검사만",
        |f| {
            f.write(
                ".claude/settings.json",
                "{}
",
            );
            f.write(
                ".codex/hooks.json",
                "{}
",
            );
            f.write(
                ".cargo/audit.toml",
                "[advisories]
",
            );
            f.append("deny.toml", "# 고침");
            f.append(".gitattributes", "*.md text");
        },
        plan,
        &["MODE=affected", "ALL_TEST_MODS=''"],
        false,
    );
}

/// 기록 하나를 손으로 적는다: 파일마다 지나간 줄 범위(`"[[1,9]]"` · 빈 `"[]"`).
fn rec(f: &Fx, m: &str, t: &str, files: &[(&str, &str)]) {
    let parts: Vec<String> = files
        .iter()
        .map(|(p, hit)| {
            let blob = f.git(&["hash-object", "-w", p]).1.trim().to_string();
            format!("\"{p}\":{{\"blob\":\"{blob}\",\"hit\":{hit},\"all\":[[1,99]]}}")
        })
        .collect();
    f.write(&format!("tools/test-map/{m}/{t}.json"), &format!("{{\"at\":\"t\",\"files\":{{{}}}}}", parts.join(",")));
}

/// 이어진 것만 검사(2026-12-08 결정 27): 변경 예시마다 고른 시험이 정해진 목록과 정확히 같다.
fn connected(fx: &Fx) {
    fx.case(
        "이어진 것만: 문서를 바꾸면 그 문서 경로를 실제로 읽는 시험만",
        |f| {
            reader(f, "server", "doc", "docs/domain/decisions.md");
            f.append("docs/domain/decisions.md", "고침");
        },
        |f| picked_is(f, "server:doc"),
        &["맞음", "근거 server/doc: 읽는 파일이 바뀜 — docs/domain/decisions.md"],
        false,
    );
    fx.case(
        "이어진 것만: 폴더 이름만 같은 시험은 문서를 바꿔도 돌지 않는다",
        |f| {
            reader(f, "server", "doc", "docs");
            f.append("docs/domain/decisions.md", "고침");
        },
        |f| picked_is(f, ""),
        &["맞음", "MODE=affected"],
        false,
    );
    fx.case(
        "이어진 것만: 규격 파일의 값 하나를 바꾸면 그 값을 실제로 읽은 시험만",
        |f| {
            f.write("crates/server/tests/fixtures/spec.json", "{\"alpha\": 1, \"beta\": 2}\n");
            for (t, key) in [("a", "alpha"), ("b", "beta")] {
                f.write(
                    &format!("crates/server/tests/{t}.rs"),
                    &format!("#[test]\nfn reads() {{\n    let _ = (\"tests/fixtures/spec.json\", \"{key}\");\n}}\n"),
                );
            }
            f.measure_fake();
            f.git(&["add", "-A"]);
            f.git(&["commit", "-qm", "규격 파일을 읽는 시험"]);
            f.replace("crates/server/tests/fixtures/spec.json", "\"alpha\": 1", "\"alpha\": 3");
        },
        |f| picked_is(f, "server:a"),
        &["맞음", "근거 server/a: 읽는 규격 값이 바뀜 — crates/server/tests/fixtures/spec.json (열쇠 alpha)"],
        false,
    );
    fx.case(
        "이어진 것만: 새로 더한 시험 파일은 그 파일만",
        |f| f.write("crates/server/tests/n.rs", "#[test]\nfn new_one() {}\n"),
        |f| picked_is(f, "server:n"),
        &["맞음", "근거 server/n: 시험 파일이 바뀜"],
        false,
    );
    fx.case(
        "이어진 것만: 바꾸지 않은 시험에 실측 기록이 없으면 넓히지 않고 기록하라고 멈춘다",
        |f| {
            f.write("crates/secrets/tests/u.rs", "#[test]\nfn u() {\n    assert_eq!(pi_secrets::add(1, 1), 2);\n}\n");
            f.git(&["add", "-A"]);
            f.git(&["commit", "-qm", "재지 않은 시험"]);
            touch(f, "secrets");
        },
        plan,
        &["멈춤", "실측 기록이 없는 시험 대상: secrets/u", "cargo pi measure secrets"],
        true,
    );
    fx.case(
        "이어진 것만: 어느 시험도 읽지 않는 파일이 바뀌면 규칙 검사만",
        |f| f.write("scripts/notes.txt", "메모\n"),
        |f| picked_is(f, ""),
        &["맞음", "MODE=affected", "CLIPPY_MODS=''"],
        false,
    );
    fx.case(
        "이어진 것만: 기준을 못 찾으면 넓히지 않고 멈춘다",
        |f| touch(f, "store"),
        |f| f.pi(&["affected", "plan", "--base", "no-such-ref"]),
        &["멈춤", "기준 no-such-ref 이 커밋이 아니다"],
        true,
    );
}

/// 이어진 것만(이어서): 읽지 않는 파일 · 넓히기 막기 · 설정 보호.
fn connected_more(fx: &Fx) {
    fx.case(
        "이어진 것만: 실행 파일에 넣는 파일이 바뀌면 그 코드를 지나간 시험만",
        |f| {
            f.write("crates/secrets/data/t.txt", "글\n");
            f.append("crates/secrets/src/lib.rs", "/// 글.\npub fn text() -> &'static str {\n    include_str!(\"../data/t.txt\")\n}");
            f.write("crates/secrets/tests/e.rs", "#[test]\nfn text() {\n    assert!(!pi_secrets::text().is_empty());\n}\n");
            f.git(&["add", "-A"]);
            f.git(&["commit", "-qm", "넣는 파일"]);
            rec(f, "secrets", "e", &[("crates/secrets/tests/e.rs", "[[1,4]]"), ("crates/secrets/src/lib.rs", "[[9,12]]")]);
            rec(f, "secrets", "t", &[("crates/secrets/tests/t.rs", "[[1,4]]"), ("crates/secrets/src/lib.rs", "[]")]);
            f.git(&["add", "-A"]);
            f.git(&["commit", "-qm", "잼"]);
            f.write("crates/secrets/data/t.txt", "바뀐 글\n");
        },
        |f| picked_is(f, "secrets:e"),
        &["맞음", "근거 secrets/e: 실행 파일에 넣는 파일이 바뀜 — crates/secrets/data/t.txt (crates/secrets/src/lib.rs 를 지나감)"],
        false,
    );
    fx.case(
        "이어진 것만: 대상을 통째로 넓히는 워크플로는 규칙 검사가 막는다",
        |f| f.write(".github/workflows/ci.yml", "jobs:\n  x:\n    steps:\n      - run: cargo pi verify\n"),
        |f| f.pi(&["arch"]),
        &["[ARCH-NO-WIDEN] .github/workflows/ci.yml:4"],
        true,
    );
    fx.case(
        "이어진 것만: 도구 설정으로 규칙을 느슨하게 하면 설정 보호 검사가 막는다",
        |f| f.replace("Cargo.toml", "unsafe_code = \"forbid\"", "unsafe_code = \"deny\""),
        |f| f.pi(&["arch"]),
        &["[CONFIG-GUARD] Cargo.toml", "unsafe_code"],
        true,
    );
}

/// 영향 시험: 바뀐 · 기대는 · 돈 · 안전 크레이트만 돌고, 건너뛴 것을 밝히고, 정적 검사는 늘 돈다.
fn tests(fx: &Fx) {
    fx.case(
        "영향 시험: 바뀐 크레이트의 시험을 돈다 · 영향 없는 크레이트는 건너뛰고 밝힌다",
        |f| touch(f, "market"),
        vaff,
        &["  시험 market: 코드가 바뀜", "✓ 3 테스트: market", "건너뜀: 3 테스트 ai — 까닭(영향 없음)"],
        false,
    );
    fx.case(
        "영향 시험: 기대는 크레이트(역의존)도 돈다",
        dep_then_touch,
        plan,
        &["  시험 secrets: 코드가 바뀜", "  시험 ai: 기댐(secrets)"],
        false,
    );
    let risk_dep = |f: &Fx| {
        f.add_dep("crates/gate", "pi-ai = { path = \"../ai\" }");
        f.git(&["commit", "-qam", "gate 가 ai 에 기댐"]);
        touch(f, "ai");
    };
    fx.case(
        "영향 시험: 돈 · 안전 크레이트는 기대는 크레이트가 바뀌면 늘 돈다",
        risk_dep,
        plan,
        &["  시험 gate: 돈 · 안전 — ai 에 기댐(늘 돈다)"],
        false,
    );
    let tests_only = |f: &Fx| {
        f.add_dep("crates/ai", "pi-secrets = { path = \"../secrets\" }");
        f.git(&["commit", "-qam", "ai 가 secrets 에 기댐"]);
        f.append("crates/secrets/tests/t.rs", "const _: () = ();");
    };
    fx.case(
        "영향 시험: 시험 파일만 바뀌면 그 크레이트만 (역의존은 건너뜀)",
        tests_only,
        plan,
        &["  시험 secrets: 시험만 바뀜", "건너뜀: 3 테스트 ai — 까닭(영향 없음)"],
        false,
    );
    fx.case(
        "영향 시험: 시험 파일만 바뀌면 그 시험 대상만 짓고 돌린다 (2026-12-07 검사 시간 줄이기)",
        tests_only,
        vaff,
        &["대상 1개만: t", "2b clippy (바뀐 시험 1개만): secrets", "✓ 3 테스트: secrets (t)", "G2 통과 (모두 "],
        false,
    );
    items(fx);
    fx.case(
        "영향 시험: 정적 검사(원본 근거 · 아키텍처)는 영향 없는 모듈에도 늘 돈다",
        |f| {
            touch(f, "market");
            f.rm("crates/ai/src/error.rs");
        },
        vaff,
        &["✓ 5b 원본 동작 근거: ai", "[CONV-ERROR-FILE]"],
        true,
    );
}

/// secrets에 `vault.rs`(`open_vault`)와 그것을 쓰는 시험 `v`를 두고(ai는 secrets에 기댄다), `vault.rs`만 고친다.
fn vault(f: &Fx, ai_uses: bool) {
    f.add_dep("crates/ai", "pi-secrets = { path = \"../secrets\" }");
    f.append("crates/secrets/src/lib.rs", "pub mod vault;");
    f.write("crates/secrets/src/vault.rs", "//! 금고.\n\n/// 연다.\npub fn open_vault() -> i64 {\n    1\n}\n");
    f.write(
        "crates/secrets/tests/v.rs",
        "#[test]\nfn opens() {\n    assert_eq!(pi_secrets::vault::open_vault(), 1);\n}\n",
    );
    if ai_uses {
        f.write(
            "crates/ai/src/key.rs",
            "//! 열쇠.\n\n/// 금고를 연다.\npub fn key() -> i64 {\n    pi_secrets::vault::open_vault()\n}\n",
        );
        f.append("crates/ai/src/lib.rs", "pub mod key;");
    }
    f.measure_fake();
    f.git(&["add", "-A"]);
    f.git(&["commit", "-qm", "secrets 에 금고"]);
    f.append("crates/secrets/src/vault.rs", "/// 닫는다.\npub fn close_vault() {}");
}

/// 항목 이름 도달(2026-12-07 결정 13): 크레이트 코드가 바뀌어도 바뀐 항목에 닿는 시험 대상만.
fn items(fx: &Fx) {
    fx.case(
        "영향 시험: src 파일 하나가 바뀌면 그 항목을 쓰는 시험 대상만 · 쓰지 않는 역의존은 건너뛴다",
        |f| vault(f, false),
        plan,
        &["  시험 secrets: 코드가 바뀜 — 대상 2개만: lib v", "건너뜀: 3 테스트 · 2 clippy ai"],
        false,
    );
    fx.case(
        "영향 시험: 바뀐 항목을 쓰는 역의존은 그 크레이트에서 다시 고른다",
        |f| vault(f, true),
        plan,
        &["  시험 secrets: 코드가 바뀜 — 대상 2개만: lib v", "  시험 ai: 기댐(secrets) — 대상 2개만: lib t"],
        false,
    );
    fx.case(
        "영향 시험: 고른 시험 대상만 짓고 돌려 통과한다",
        |f| vault(f, false),
        vaff,
        &["✓ 3 테스트: secrets (lib · v)", "G2 통과 (모두 "],
        false,
    );
}

fn fake_web(f: &Fx) {
    f.write("crates/server/web/package.json", "{\"name\": \"x\", \"private\": true}\n");
    f.write("crates/server/web/src/office/a.ts", "export const a = 1;\n");
    f.write("crates/server/web/src/keys/k.ts", "export const k = 1;\n");
    f.write("crates/server/tests/e2e/office.spec.ts", "await page.goto(\"/office/\");\n");
    f.write("crates/server/tests/e2e/keys.spec.ts", "await page.goto(\"/keys\");\n");
    f.git(&["add", "-A"]);
    f.git(&["commit", "-qm", "가짜 화면"]);
}

fn web(fx: &Fx) {
    fx.case(
        "영향 시험: 화면이 안 바뀌면 vitest · 화면 빌드 · e2e 를 건너뛰고 밝힌다",
        |f| {
            fake_web(f);
            touch(f, "store");
        },
        plan,
        &[
            "VITEST_server=none",
            "E2E_server=none",
            "건너뜀: 3w 화면 시험 (vitest): server — 까닭(영향 없음",
            "건너뜀: 3e 브라우저 e2e: server — 까닭(영향 없음",
        ],
        false,
    );
    fx.case(
        "영향 시험: 화면 하나가 바뀌면 vitest related 와 그 화면의 e2e spec 만",
        |f| {
            fake_web(f);
            f.append("crates/server/web/src/office/a.ts", "export const b = 2;");
        },
        plan,
        &["VITEST_server=related", "E2E_server=specs", "SPECS_server=office.spec.ts\n"],
        false,
    );
    fx.case(
        "영향 시험: 화면 도구 설정(의존 말고)이 바뀌면 설정 보호 검사만",
        |f| {
            fake_web(f);
            f.replace("crates/server/web/package.json", "\"private\": true", "\"private\": true, \"scripts\": {}");
            f.write("crates/server/web/vite.config.ts", "export default {};\n");
        },
        plan,
        &[
            "VITEST_server=none",
            "E2E_server=none",
            "TSC_server=none",
            "LINT_server=none",
            "BUILD_server=none",
            "도구 설정이 바뀜: crates/server/web/vite.config.ts — 설정 보호 검사만",
        ],
        false,
    );
    fx.case(
        "영향 시험: 화면 시험 도움 파일이 바뀌면 그것을 import하는 시험만",
        |f| {
            fake_web(f);
            f.write("crates/server/tests/web/h.ts", "export const h = 1;\n");
            f.write("crates/server/tests/web/x.test.ts", "import { h } from \"./h\";\nexport const x = h;\n");
            f.write("crates/server/tests/web/y.test.ts", "export const y = 1;\n");
            f.git(&["add", "-A"]);
            f.git(&["commit", "-qm", "도움 파일"]);
            f.append("crates/server/tests/web/h.ts", "export const g = 2;");
        },
        plan,
        &["VITEST_server=tests", "VFILES_server=../tests/web/x.test.ts\n", "E2E_server=none"],
        false,
    );
    fx.case(
        "영향 시험: ESLint · tsc 는 바뀐 파일과 그것을 import하는 파일만",
        |f| {
            fake_web(f);
            f.write("crates/server/web/src/ui/u.ts", "export const u = 1;\n");
            f.write("crates/server/web/src/office/a.ts", "import { u } from \"../ui/u\";\nexport const a = u;\n");
            f.git(&["add", "-A"]);
            f.git(&["commit", "-qm", "사무실이 공통 파일을 씀"]);
            f.append("crates/server/web/src/ui/u.ts", "export const v = 2;");
        },
        plan,
        &["LINTF_server='web/src/office/a.ts web/src/ui/u.ts'", "TSC_server=run", "LINT_server=run"],
        false,
    );
}

/// 화면 범위(이어서).
fn web_more(fx: &Fx) {
    fx.case(
        "영향 시험: 서버 코드가 바뀌면 바뀐 줄의 주소를 여는 화면의 e2e spec 만",
        |f| {
            fake_web(f);
            f.write(
                "crates/server/src/page.rs",
                "//! 쪽.\n\n/// 사무실 주소.\npub const OFFICE: &str = \"/office/\";\n",
            );
        },
        plan,
        &[
            "E2E_server=specs",
            "SPECS_server=office.spec.ts\n",
            "근거 e2e server/office.spec.ts: office 화면을 염 — 서버가 여는 주소가 바뀜",
        ],
        false,
    );
    fx.case(
        "영향 시험: 공통 화면 파일은 import 그래프로 그것을 쓰는 화면의 e2e 만 (결정 16)",
        |f| {
            fake_web(f);
            f.write("crates/server/web/src/ui/u.ts", "export const u = 1;\n");
            f.write("crates/server/web/src/office/a.ts", "import { u } from \"../ui/u\";\nexport const a = u;\n");
            f.git(&["add", "-A"]);
            f.git(&["commit", "-qm", "사무실이 공통 파일을 씀"]);
            f.append("crates/server/web/src/ui/u.ts", "export const v = 2;");
        },
        plan,
        &["VITEST_server=related", "E2E_server=specs", "SPECS_server=office.spec.ts\n"],
        false,
    );
    fx.case(
        "영향 시험: 아무도 쓰지 않는 화면 파일을 지우면 화면 시험 · e2e · Rust 시험이 없다 (결정 16)",
        |f| {
            fake_web(f);
            f.write("crates/server/web/src/ui/dead.ts", "export const d = 1;\n");
            f.git(&["add", "-A"]);
            f.git(&["commit", "-qm", "죽은 파일"]);
            f.rm("crates/server/web/src/ui/dead.ts");
        },
        plan,
        &["VITEST_server=none", "E2E_server=none", "BUILD_server=run", "건너뜀: 3 테스트 server — 까닭(영향 없음)"],
        false,
    );
}

/// 전체 검사의 통과 캐시(결정 14 · 17): 고르기로 일부만 돈 크레이트는 전부 다시 돌고, 전부 통과한 것은 건너뛴다.
fn full_cache(fx: &Fx) {
    fx.case(
        "전체 검사: 고르기가 일부만 돈 크레이트만 전부 다시 돌고, 전부 통과한 것은 캐시로 건너뛴다",
        |f| {
            vault(f, false);
            let _ = vaff(f); // secrets 의 lib · v 만 돌고 그만큼만 캐시에 적힌다
            f.git(&["commit", "-qam", "금고 닫기"]);
        },
        |f| f.pi(&["verify", "--full"]),
        &["✓ 3 테스트: secrets — 통과 2개", "캐시: 3 테스트 market", "G2 통과"],
        false,
    );
}

/// 캐시(2026-11-28): 같은 입력 지문으로 통과한 검사는 다시 돌리지 않고 밝힌다. 실패는 캐시하지 않는다.
fn cache(fx: &Fx) {
    let aff = ["verify", "--affected", "--base", "HEAD"];
    fx.case(
        "캐시: 같은 입력이면 크레이트 시험 · clippy 를 다시 돌리지 않고 밝힌다",
        |f| touch(f, "market"),
        |f| twice(f, &aff),
        &["캐시: 3 테스트 market — 같은 입력으로", "캐시: 2 clippy market", "G2 통과"],
        false,
    );
    let dep = |f: &Fx| {
        f.add_dep("crates/ai", "pi-secrets = { path = \"../secrets\" }");
        let _ = crate::sh(&f.dir, "cargo", &["metadata", "-q", "--format-version", "1"], &[]); // Cargo.lock을 맞춰 함께 커밋
        f.git(&["commit", "-qam", "ai 가 secrets 에 기댐"]);
    };
    let one_file = |f: &Fx| {
        let first = f.pi(&["verify"]);
        if first.0 != 0 {
            return first;
        }
        touch(f, "secrets");
        f.pi(&["verify"])
    };
    let mut want = vec!["✓ 3 테스트: secrets", "✓ 3 테스트: ai", "캐시: 3 테스트 store", "캐시: 2 clippy store"];
    if !cfg!(windows) {
        want.push("캐시: 11 설치 스크립트 시험");
    }
    fx.case("캐시: 파일 하나가 바뀌면 그 크레이트와 역의존만 다시 돈다", dep, one_file, &want, false);
    fx.case(
        "캐시: 실패한 결과는 캐시하지 않는다",
        |f| f.replace("crates/market/src/lib.rs", "a + b", "a - b"),
        |f| {
            let _ = f.pi(&aff);
            f.pi(&aff)
        },
        &["✗ 3 테스트: market"],
        true,
    );
    fx.case(
        "캐시: --no-cache 면 다 돈다",
        |f| touch(f, "market"),
        |f| {
            let first = f.pi(&aff);
            let (c, out) = f.pi(&["verify", "--affected", "--base", "HEAD", "--no-cache"]);
            let hits = out.lines().filter(|l| l.starts_with("캐시:")).count();
            (first.0.max(c), format!("캐시 줄 {hits}개\n{out}"))
        },
        &["캐시 줄 0개", "✓ 3 테스트: market"],
        false,
    );
    fx.case(
        "캐시: 크레이트 검사 명령을 만드는 검사기 파일이 바뀌면 그 캐시가 무효다",
        |_| {},
        |f| {
            let first = f.pi(&["verify"]);
            f.write("tools/pi-dev/src/flow/verify/rust.rs", "// 가짜 검사 명령.\n");
            let (c, out) = f.pi(&["verify"]);
            (first.0.max(c), out)
        },
        &["✓ 3 테스트: store", "✓ 1 모양 (cargo fmt) ("],
        false,
    );
    fx.case(
        "캐시: 검사기의 다른 파일이 바뀌어도 크레이트 캐시는 그대로다",
        |_| {},
        |f| {
            let first = f.pi(&["verify"]);
            f.append("tools/pi-dev/src/main.rs", "// 고침");
            let (c, out) = f.pi(&["verify"]);
            (first.0.max(c), out)
        },
        &["✓ 3 테스트 — 캐시", "✓ 2 clippy — 캐시", "✓ 1 모양 (cargo fmt) — 캐시"],
        false,
    );
    fx.case(
        "캐시: 계획 뒤 작업 트리가 바뀌면 통과를 적지 않는다(보안 검토 2)",
        |_| {},
        |f| {
            let root = f.dir.to_string_lossy().into_owned();
            let (_, out) = crate::sh(
                &f.dir,
                crate::bin(),
                &["affected", "record", "test:market", "abc"],
                &[("PLAN_TREE", ZERO), ("PI_ROOT", &root)],
            );
            let n = f.read(".pipeline/cache/passed.json").matches("abc").count();
            (0, format!("{out}\n적힘={n}"))
        },
        &["캐시에 적지 않음: test:market", "적힘=0"],
        false,
    );
}

fn flaky_test(name: &str, flag: &str) -> String {
    format!(
        "#[test]\nfn {name}() {{\n    let p = std::path::Path::new(\"{flag}\");\n    if !p.exists() {{\n        std::fs::write(p, \"1\").unwrap();\n        panic!(\"처음엔 실패\");\n    }}\n}}"
    )
}

/// 흔들림(2026-11-28): 실패한 시험 하나만 혼자 한 번 다시 돌린다.
fn flaky(fx: &Fx) {
    let flag = fx.tmp.join("flaky-once").to_string_lossy().replace('\\', "/");
    let (f2, f3) = (format!("{flag}2"), format!("{flag}3"));
    let _ = std::fs::remove_file(&flag);
    fx.case(
        "흔들림: 한 번 떨어진 시험은 혼자 다시 돌려 통과하면 통과로 치고 기록한다",
        |f| f.append("crates/market/tests/t.rs", &flaky_test("flaky_once", &flag)),
        |f| {
            let (c, out) = f.pi(&["test", "market"]);
            (c, format!("{out}\n{}", f.read(".pipeline/flaky.json")))
        },
        &["흔들림: flaky_once — 혼자 다시 돌려 통과", "\"count\": 1"],
        false,
    );
    let okf = fx.tmp.join("ok-mods").to_string_lossy().into_owned();
    let _ = std::fs::remove_file(&f2);
    fx.case(
        "흔들림: 흔들림으로 통과한 모듈은 캐시에 적을 통과 목록에 넣지 않는다(보안 검토 3)",
        |f| f.append("crates/market/tests/t.rs", &flaky_test("flaky_twice", &f2)),
        |f| {
            let _ = std::fs::remove_file(&okf);
            let (c, out) = f.pi(&["test", "--out", &okf, "market"]);
            (c, format!("{out}\n목록=[{}]", std::fs::read_to_string(&okf).unwrap_or_default().trim()))
        },
        &["흔들림: flaky_twice", "목록=[]"],
        false,
    );
    fx.case(
        "흔들림: 혼자 다시 돌려도 떨어지면 실패다",
        |f| f.append("crates/market/tests/t.rs", "#[test]\nfn always_bad() {\n    panic!(\"늘 실패\");\n}"),
        |f| f.pi(&["test", "market"]),
        &["✗ 3 테스트: market", "혼자 다시 돌려도 실패: always_bad"],
        true,
    );
    let _ = std::fs::remove_file(&f3);
    fx.case(
        "흔들림: 돈 · 안전 모듈(store)은 혼자 다시 돌려 통과로 치지 않는다(보안 검토 3)",
        |f| f.append("crates/store/tests/t.rs", &flaky_test("flaky_risk", &f3)),
        |f| f.pi(&["test", "store"]),
        &["✗ 3 테스트: store", "돈 · 안전 모듈이라 흔들림 다시 돌리기를 하지 않는다"],
        true,
    );
}
