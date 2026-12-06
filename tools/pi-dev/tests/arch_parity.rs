//! 짝 시험(PD27): 옛 `scripts/check_arch.py`와 새 `pi-dev arch`가 같은 입력에서 같은 출력 · 종료 코드를 내는가.
//!
//! (a) 지금 저장소, (b) 임시 폴더의 가짜 저장소(규칙마다 일부러 어긴 표본). tomllib가 있는 Python(3.11+)이 없으면 건너뛴다.
//! cargo의 잠금 기다림 문구가 섞이지 않게 경우들을 한 시험 안에서 차례로 돌린다.

use std::path::{Path, PathBuf};
use std::process::Command;

type R<T = ()> = Result<T, String>;

fn repo_root() -> R<PathBuf> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::canonicalize(&p).map_err(|e| format!("{}: {e}", p.display()))
}

/// `scripts/lib.sh`의 `find_python`과 같다: tomllib가 있는 것.
fn python() -> Option<String> {
    [
        "python3.14",
        "python3.13",
        "python3.12",
        "python3.11",
        "python3",
        "python",
    ]
    .into_iter()
    .find_map(|c| {
        let ok = Command::new(c)
            .args(["-c", "import tomllib"])
            .output()
            .is_ok_and(|o| o.status.success());
        ok.then(|| c.to_string())
    })
}

struct Out {
    code: i32,
    stdout: String,
    stderr: String,
}

fn exec(mut c: Command) -> R<Out> {
    c.env("PYTHONUTF8", "1")
        .env("CARGO_NET_OFFLINE", "true")
        .env("CARGO_TERM_COLOR", "never");
    let o = c.output().map_err(|e| format!("{c:?}: {e}"))?;
    Ok(Out {
        code: o.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"),
        stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
    })
}

/// 옛 스크립트. `root`가 없으면 스크립트 자리의 저장소.
fn old(py: &str, repo: &Path, root: Option<&Path>, extra: &[&str]) -> R<Out> {
    let mut c = Command::new(py);
    c.arg(repo.join("scripts/check_arch.py"));
    if let Some(r) = root {
        c.arg("--root").arg(r);
    }
    c.args(extra).current_dir(root.unwrap_or(repo));
    exec(c)
}

/// 새 바이너리. `root`가 없으면 git 루트(지금 폴더 = 저장소).
fn new(repo: &Path, root: Option<&Path>, extra: &[&str], use_flag: bool) -> R<Out> {
    let mut c = Command::new(env!("CARGO_BIN_EXE_pi-dev"));
    c.arg("arch").env_remove("PI_ROOT");
    if let Some(r) = root {
        c.env("PI_ROOT", r).current_dir(r);
        if use_flag {
            c.arg("--root").arg(r);
        }
    } else {
        c.current_dir(repo);
    }
    c.args(extra);
    exec(c)
}

fn cut(s: &str) -> String {
    s.chars().take(4000).collect()
}

/// 두 출력이 같은가. 다르면 처음 다른 줄과 두 출력을 보인다.
fn same(label: &str, a: &Out, b: &Out) -> R {
    if a.code == b.code && a.stdout == b.stdout {
        return Ok(());
    }
    let (al, bl): (Vec<&str>, Vec<&str>) = (
        a.stdout.split('\n').collect(),
        b.stdout.split('\n').collect(),
    );
    let at = al
        .iter()
        .zip(&bl)
        .position(|(x, y)| x != y)
        .unwrap_or(al.len().min(bl.len()));
    Err(format!(
        "[{label}] 다름: 종료 코드 옛 {} / 새 {}, {}번째 줄\n옛: {:?}\n새: {:?}\n--- 옛 출력\n{}\n--- 새 출력\n{}\n--- 새 stderr\n{}",
        a.code,
        b.code,
        at + 1,
        al.get(at),
        bl.get(at),
        cut(&a.stdout),
        cut(&b.stdout),
        cut(&b.stderr)
    ))
}

/// 끝나면 지워지는 임시 폴더.
struct Tmp(PathBuf);

impl Tmp {
    fn new(name: &str) -> R<Self> {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let p =
            std::env::temp_dir().join(format!("pi-arch-parity-{name}-{}-{t}", std::process::id()));
        std::fs::create_dir_all(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        Ok(Self(p))
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write(p: &Path, s: &str) -> R {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    std::fs::write(p, s).map_err(|e| format!("{}: {e}", p.display()))
}

fn read(p: &Path) -> R<String> {
    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}

fn append(root: &Path, rel: &str, text: &str) -> R {
    let p = root.join(rel);
    let old = read(&p)?;
    write(&p, &format!("{old}\n{text}\n"))
}

fn add_dep(root: &Path, crate_dir: &str, line: &str) -> R {
    let p = root.join(crate_dir).join("Cargo.toml");
    let s = read(&p)?.replacen("[dependencies]\n", &format!("[dependencies]\n{line}\n"), 1);
    write(&p, &s)
}

/// 저장소 밖의 바깥 의존(워크스페이스 구성원이 아님).
fn vendor(root: &Path, name: &str) -> R {
    let d = root.join("../vendor").join(name);
    write(
        &d.join("Cargo.toml"),
        &format!("[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n"),
    )?;
    write(&d.join("src/lib.rs"), "")
}

/// 옛 `selftest.build_fixture`처럼: 규칙 표의 크레이트를 모두 깨끗하게 만든다(판은 크레이트 안에, 의존은 경로만).
fn fixture(repo: &Path, tmp: &Tmp) -> R<PathBuf> {
    let root = tmp.0.join("repo");
    let arch = read(&repo.join("docs/dev/architecture.toml"))?;
    write(&root.join("docs/dev/architecture.toml"), &arch)?;
    write(
        &root.join("Cargo.toml"),
        "[workspace]\nresolver = \"2\"\nmembers = [\"crates/*\"]\n\n[workspace.dependencies]\n",
    )?;
    let rules: toml::Table = toml::from_str(&arch).map_err(|e| e.to_string())?;
    let crates = rules
        .get("crates")
        .and_then(toml::Value::as_table)
        .ok_or("crates 표가 없다")?;
    for (name, rule) in crates {
        let dir = root.join(
            rule.get("dir")
                .and_then(toml::Value::as_str)
                .ok_or("dir 이 없다")?,
        );
        write(
            &dir.join("Cargo.toml"),
            &format!(
                "[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2021\"\npublish = false\n\n[dependencies]\n\n[dev-dependencies]\n"
            ),
        )?;
        if name == "price-inha" {
            write(
                &dir.join("src/main.rs"),
                "//! 가짜 실행 파일.\nfn main() {}\n",
            )?;
            continue;
        }
        write(
            &dir.join("src/lib.rs"),
            "//! 가짜 모듈.\npub mod error;\n\n/// 더한다.\npub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n",
        )?;
        write(
            &dir.join("src/error.rs"),
            "//! 오류.\n\n/// 오류 종류.\n#[derive(Debug)]\npub enum Error {\n    /// 예.\n    Example,\n}\n",
        )?;
    }
    Ok(root)
}

/// 옛 `selftest.PATTERN_SAMPLES`: 금지 모양마다 어긴 코드 표본.
const SAMPLES: [(&str, &str, &str); 14] = [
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

/// 의존 쪽 어김: 방향(목록 repr · `없음`), 바깥, 판 고정(여러 모양), 금지, 표에 없는 · 빠진 크레이트, 새 바깥 의존, 화면 의존.
fn break_deps(root: &Path) -> R {
    for v in ["leftpad", "thiserror", "zed", "unixy", "openssl-sys"] {
        vendor(root, v)?;
    }
    add_dep(root, "crates/ai", "pi-store = { path = \"../store\" }")?;
    add_dep(
        root,
        "crates/store",
        "pi-secrets = { path = \"../secrets\" }  # 주석 version = \"1\"",
    )?;
    add_dep(
        root,
        "crates/store",
        "leftpad = { path = \"../../../vendor/leftpad\" }",
    )?;
    add_dep(
        root,
        "crates/store",
        "thiserror = { path = \"../../../vendor/thiserror\", version = \"0.0.0\" }",
    )?;
    append(
        root,
        "crates/store/Cargo.toml",
        "[dependencies.zed]\npath = \"../../../vendor/zed\"\nversion = \"0.0.0\"",
    )?;
    append(
        root,
        "crates/store/Cargo.toml",
        "[target.'cfg(unix)'.dependencies]\nunixy = { path = \"../../../vendor/unixy\", version = \"0.0.0\" }",
    )?;
    add_dep(
        root,
        "crates/server",
        "openssl-sys = { path = \"../../../vendor/openssl-sys\" }",
    )?;
    let store = read(&root.join("crates/store/Cargo.toml"))?;
    write(
        &root.join("crates/extra/Cargo.toml"),
        &store.replace("name = \"pi-store\"", "name = \"pi-extra\""),
    )?;
    write(
        &root.join("crates/extra/src/lib.rs"),
        "//! 표에 없는 크레이트.\n",
    )?;
    std::fs::remove_dir_all(root.join("crates/backup")).map_err(|e| e.to_string())?;
    let ws = read(&root.join("Cargo.toml"))?.replace(
        "[workspace.dependencies]\n",
        "[workspace.dependencies]\nzebra = \"1.0.0\"\nserde = \"1\"\nalpha = { version = \"1\" }\npi-store = { path = \"crates/store\" }\n",
    );
    write(&root.join("Cargo.toml"), &ws)?;
    write(
        &root.join("crates/server/web/package.json"),
        "{\"name\": \"x\", \"devDependencies\": {\"zeta-pkg\": \"1\", \"three\": \"1\", \"alpha-pkg\": \"1\"},\n \"dependencies\": {\"left-pad\": \"1\"}, \"peerDependencies\": {\"b\": \"1\", \"a\": \"1\"}}\n",
    )?;
    write(
        &root.join("crates/gate/web/package.json"),
        "{\"dependencies\": {\"vite\": \"1\", \"react\": \"1\"}}\n",
    )
}

/// 코드 쪽 어김: 금지 모양 전부와 그 가장자리(주석 · 예외 폴더 · 단위 테스트 · tests/ · target/ · 경로 정렬 · 줄 끊기), 구조, 크기.
fn break_code(root: &Path) -> R {
    for (_, rel, text) in SAMPLES {
        append(root, rel, text)?;
    }
    append(
        root,
        "crates/market/src/lib.rs",
        "// f64 를 쓰지 않는다\n#[cfg(test)]\nmod tests {\n    const X: f64 = 1.0;\n}",
    )?;
    append(
        root,
        "crates/secrets/src/lib.rs",
        "/// 값.\npub const F: &str = \".env\";",
    )?;
    append(
        root,
        "crates/gate/src/lib.rs",
        "#[cfg(test)]\nmod tests {\n    const B: &str = \"0.0.0.0:1\";\n}",
    )?;
    write(
        &root.join("crates/gate/tests/t.rs"),
        "const B: &str = \"[::]:1\";\n",
    )?;
    write(
        &root.join("crates/ai/tests/t.rs"),
        "const P: &str = \"/api/v1/holdings\";\n",
    )?;
    write(
        &root.join("crates/market/target/debug/x.rs"),
        "const P: &str = \"/api/v1/orders\";\n",
    )?;
    write(
        &root.join("crates/market/src/a-b.rs"),
        "pub const A: f64 = 1.0;\n",
    )?;
    write(
        &root.join("crates/market/src/a/x.rs"),
        "pub const A: f64 = 1.0;\n",
    )?;
    write(
        &root.join("crates/market/src/ff.rs"),
        "//! 줄 끊기\u{c}pub const A: f64 = 1.0;\rpub const B: f32 = 2.0;\r\n// 끝\u{2028}pub const C: f64 = 3.0;\n",
    )?;
    write(&root.join("crates/store/src/main.rs"), "fn main() {}\n")?;
    std::fs::remove_file(root.join("crates/ai/src/error.rs")).map_err(|e| e.to_string())?;
    write(&root.join("crates/channel/src/lib.rs"), "// 주석뿐\n\n")?;
    std::fs::remove_file(root.join("crates/channel/src/error.rs")).map_err(|e| e.to_string())?;
    let consts: Vec<String> = (0..505)
        .map(|i| format!("/// 값.\npub const C{i}: i64 = {i};"))
        .collect();
    append(root, "crates/store/src/lib.rs", &consts.join("\n"))?;
    let body = "    x += 1;\n".repeat(85);
    append(
        root,
        "crates/journal/src/lib.rs",
        &format!(
            "/// 길다.\npub(crate) async unsafe fn long() -> i64 {{\n    let mut x = 0;\n{body}    x\n}}"
        ),
    )?;
    append(
        root,
        "crates/journal/src/lib.rs",
        "/// 선언.\ntrait T {\n    fn a();\n}\nfn 한글() { let s = \"{\"; }",
    )?;
    write(
        &root.join("crates/data/src/open.rs"),
        &format!("pub fn open() -> i64 {{\n{body}"),
    )?;
    let tests_fn = format!("#[cfg(test)]\nmod tests {{\n    fn t() {{\n{body}    }}\n}}");
    append(root, "crates/exec/src/lib.rs", &tests_fn)
}

fn compare(py: &str, repo: &Path, label: &str, root: &Path, extra: &[&str]) -> R<Out> {
    let a = old(py, repo, Some(root), extra)?;
    let b = new(repo, Some(root), extra, true)?;
    same(label, &a, &b)?;
    Ok(b)
}

#[test]
fn old_and_new_agree() -> R {
    let Some(py) = python() else {
        eprintln!("건너뜀: arch 짝 시험 — 까닭(tomllib가 있는 Python 3.11+ 이 없다)");
        return Ok(());
    };
    let repo = repo_root()?;

    // (a) 지금 저장소: 인자 없이(옛 것은 스크립트 자리, 새 것은 git 루트).
    same(
        "지금 저장소",
        &old(&py, &repo, None, &[])?,
        &new(&repo, None, &[], false)?,
    )?;

    // (b) 깨끗한 가짜 저장소: 둘 다 0, 출력 없음.
    let tmp = Tmp::new("clean")?;
    let root = fixture(&repo, &tmp)?;
    let b = compare(&py, &repo, "깨끗한 저장소", &root, &[])?;
    assert!(
        b.code == 0 && b.stdout.is_empty(),
        "깨끗한 저장소인데 어김: {}",
        b.stdout
    );
    same(
        "PI_ROOT 만으로",
        &old(&py, &repo, Some(&root), &[])?,
        &new(&repo, Some(&root), &[], false)?,
    )?;

    // 금지 모양 하나씩.
    for (id, rel, text) in SAMPLES {
        let tmp = Tmp::new("pattern")?;
        let root = fixture(&repo, &tmp)?;
        append(&root, rel, text)?;
        let b = compare(&py, &repo, id, &root, &[])?;
        assert!(
            b.code == 1 && b.stdout.contains(&format!("[{id}]")),
            "{id} 를 잡지 못함: {}",
            b.stdout
        );
    }

    // 모든 규칙을 한꺼번에 어긴 저장소: 그대로, --only 로.
    let tmp = Tmp::new("all")?;
    let root = fixture(&repo, &tmp)?;
    break_deps(&root)?;
    break_code(&root)?;
    let b = compare(&py, &repo, "모두 어김", &root, &[])?;
    for id in [
        "ARCH-CRATE",
        "ARCH-DEP-DIR",
        "ARCH-DEP-EXT",
        "ARCH-DEP-WORKSPACE",
        "ARCH-DEP-NEW",
        "ARCH-WEB-DEP",
        "ARCH-DEP-BAN",
    ] {
        assert!(b.stdout.contains(&format!("[{id}]")), "{id} 가 없다");
    }
    for id in [
        "ARCH-ONE-BIN",
        "CONV-ERROR-FILE",
        "CONV-FILE-SIZE",
        "CONV-FN-SIZE",
    ] {
        assert!(b.stdout.contains(&format!("[{id}]")), "{id} 가 없다");
    }
    compare(
        &py,
        &repo,
        "--only",
        &root,
        &["--only", "crates/store,crates/ai"],
    )?;
    compare(&py, &repo, "--only 빈 값", &root, &["--only", ""])?;

    // cargo 가 워크스페이스를 읽지 못함(ARCH-MANIFEST).
    let tmp = Tmp::new("manifest")?;
    let root = fixture(&repo, &tmp)?;
    write(&root.join("Cargo.toml"), "[workspace\nmembers = [\n")?;
    let b = compare(&py, &repo, "ARCH-MANIFEST", &root, &[])?;
    assert!(
        b.code == 1 && b.stdout.starts_with("✗ [ARCH-MANIFEST]"),
        "ARCH-MANIFEST 가 아님: {}",
        b.stdout
    );
    Ok(())
}
