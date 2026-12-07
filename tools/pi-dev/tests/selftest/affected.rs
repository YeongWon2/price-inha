//! 영향 범위 · 영향 시험(QMIT 결정 6, 2026-11-28) · 캐시 · 흔들림.

use crate::Fx;

const ZERO: &str = "0000000000000000000000000000000000000000";

fn touch(f: &Fx, m: &str) {
    f.append(&format!("crates/{m}/src/lib.rs"), "// 고침");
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

pub fn cases(fx: &Fx) {
    fx.case(
        "영향 범위: 크레이트 하나를 고치면 그 크레이트와 기대는 크레이트",
        dep_then_touch,
        |f| mods_is(f, "secrets ai"),
        &["맞음"],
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
            f.write("crates/server/tests/wf.rs", "#[test]\nfn reads() {\n    let _ = \"release.yml\";\n}\n");
            f.git(&["add", "crates/server/tests/wf.rs"]);
            f.git(&["commit", "-qm", "워크플로를 읽는 시험"]);
            f.write(".github/workflows/release.yml", "name: release\n");
        },
        plan,
        &["MODE=affected", "ALL_TEST_MODS=server", "TARGETS_server=wf", "읽는 바깥 파일이 바뀜"],
        false,
    );
    roots(fx);
    fx.case(
        "영향 범위: 문서만 고치면 시험은 없고 정적 검사만 돈다",
        |f| f.append("docs/domain/decisions.md", "고침"),
        vaff,
        &["바뀐 코드 없음", "✓ 5b 원본 동작 근거: store", "G2 통과"],
        false,
    );
    tests(fx);
    web(fx);
    cache(fx);
    safety(fx);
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
        "영향 범위: 루트 Cargo.toml 의 공통 설정(lints 등)이 바뀌면 전체",
        |f| f.replace("Cargo.toml", "unsafe_code = \"forbid\"", "unsafe_code = \"deny\""),
        plan,
        &["범위: 전체 — Cargo.toml 의 공통 설정(의존 말고)이 바뀜"],
        false,
    );
    fx.case(
        "영향 범위: clippy.toml 이 바뀌면 시험 없이 clippy 만 모든 크레이트에서",
        |f| f.append("clippy.toml", "# 고침"),
        plan,
        &["MODE=affected", "ALL_TEST_MODS=''", "  clippy market: clippy.toml 이 바뀜(clippy만)", "CLIPPY_MODS='store"],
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
        f.append("crates/secrets/tests/t.rs", "// 고침");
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
        "영향 시험: 화면 설정 파일이 바뀌면 vitest · e2e 전체",
        |f| {
            fake_web(f);
            f.append("crates/server/web/package.json", "");
            f.write("crates/server/web/vite.config.ts", "export default {};\n");
        },
        plan,
        &["VITEST_server=all", "E2E_server=all"],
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
        &[
            "VITEST_server=none",
            "E2E_server=none",
            "BUILD_server=run",
            "건너뜀: 3 테스트 · 2 clippy server — 까닭(돌릴 시험 대상이 없음",
        ],
        false,
    );
}

/// 안전망(결정 12 · 14): 깨끗한 작업 트리에서 전체 검사를 돌리고 그 커밋을 적는다. 기본은 통과 캐시로 건너뛴 것만.
fn safety(fx: &Fx) {
    fx.case(
        "안전망: 깨끗한 작업 트리에서 --no-cache 면 전부 돌리고 커밋을 적는다",
        |_| {},
        |f| {
            let (c, out) = f.pi(&["nightly", "full", "--no-cache"]);
            let head = f.git(&["rev-parse", "HEAD"]).1;
            let written = f.read(".pipeline/full.ok").starts_with(head.trim());
            (
                c,
                format!(
                    "{out}
기록={written}"
                ),
            )
        },
        &["✓ 안전망 통과", "기록=true", "✓ 3 테스트: store"],
        false,
    );
    fx.case(
        "안전망: 기본은 고르기가 일부만 돈 크레이트만 전부 다시 돌고, 전부 통과한 것은 캐시로 건너뛴다",
        |f| {
            vault(f, false);
            let _ = vaff(f); // secrets 의 lib · v 만 돌고 그만큼만 캐시에 적힌다
            f.git(&["commit", "-qam", "금고 닫기"]);
        },
        |f| f.pi(&["nightly", "full"]),
        &[
            "통과 캐시로 고르기가 건너뛴 것만",
            "✓ 3 테스트: secrets — 통과 2개",
            "캐시: 3 테스트 market",
            "✓ 안전망 통과",
        ],
        false,
    );
    fx.case(
        "안전망: 작업 트리가 깨끗하지 않으면 돌리지 않는다",
        |f| touch(f, "store"),
        |f| f.pi(&["nightly", "full"]),
        &["✗ 안전망: 작업 트리가 깨끗하지 않다"],
        true,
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
