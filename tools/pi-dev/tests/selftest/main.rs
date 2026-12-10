//! 검사기 자체 시험(PD25 — 옛 `scripts/selftest.py`의 경우 전부). 가짜 저장소를 임시 폴더에 만들고
//! (1) 깨끗하면 통과하는지, (2) 규칙을 하나씩 어기면 그 규칙 이름으로 잡는지를 같은 기대 문구로 본다.
//! 느려서(몇 분) `PI_SELFTEST=1`일 때만 돈다 — `cargo pi selftest`가 켜고, 통과하면 지문을 적는다.
//! 가짜 저장소 하나 · 차례로(사용자 "컴퓨터 부하가 생기지않게"). 명령마다 바깥 저장소를 가리키는 환경 변수를 지운다(PD39).

mod affected;
mod arch;
mod lint;
mod verify;

use std::path::{Path, PathBuf};
use std::process::Command;

/// 실행기를 품은 저장소의 루트(실행기 폴더에서 위로 `.git`이 있는 곳).
#[must_use]
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .find(|d| d.join(".git").exists())
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

#[must_use]
pub fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_pi-dev")
}

/// 저장소가 선언한 규칙 파일(`workflow/project.toml`의 `rules`).
#[must_use]
pub fn rules() -> toml::Table {
    let text = std::fs::read_to_string(root().join(rules_path())).unwrap_or_default();
    toml::from_str(&text).unwrap_or_default()
}

/// 약속 파일에서 읽은 (규칙, 그래프) 파일 자리.
fn declared() -> (String, String) {
    let text = std::fs::read_to_string(root().join("workflow/project.toml")).unwrap_or_default();
    let t: toml::Table = toml::from_str(&text).unwrap_or_default();
    let p = t.get("project").and_then(toml::Value::as_table);
    let get = |k: &str, d: &str| p.and_then(|p| p.get(k)?.as_str()).unwrap_or(d).to_string();
    (get("rules", "workflow/architecture.toml"), get("graph", "workflow/graph.toml"))
}

#[must_use]
pub fn rules_path() -> String {
    declared().0
}

/// 규칙 파일의 크레이트들: (패키지 이름, 폴더).
pub fn crates() -> Vec<(String, String)> {
    let r = rules();
    let Some(t) = r.get("crates").and_then(toml::Value::as_table) else { return Vec::new() };
    t.iter()
        .map(|(n, v)| (n.clone(), v.get("dir").and_then(toml::Value::as_str).unwrap_or_default().to_string()))
        .collect()
}

/// 모듈 이름(폴더 끝).
#[must_use]
pub fn modules() -> Vec<String> {
    crates().into_iter().map(|(_, d)| d.rsplit('/').next().unwrap_or_default().to_string()).collect()
}

/// 바깥 저장소를 가리키거나 판정을 바꾸는 환경 변수(PD39: 새어 들면 거짓 통과 · 진짜 저장소를 건드림).
const LEAKY: [&str; 9] = [
    "PI_ROOT",
    "PI_RED_BASE",
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_PREFIX",
    "CARGO_TARGET_DIR",
];

/// 명령을 돌린다: (종료 코드, stdout + stderr).
#[must_use]
pub fn sh(cwd: &Path, prog: &str, args: &[&str], env: &[(&str, &str)]) -> (i32, String) {
    let mut c = Command::new(prog);
    c.current_dir(cwd).args(args);
    for k in LEAKY {
        c.env_remove(k);
    }
    c.env("PI_SELFTEST", "1").env("CARGO_TERM_COLOR", "never");
    for (k, v) in env {
        c.env(k, v);
    }
    match c.output() {
        Ok(o) => (
            o.status.code().unwrap_or(-1),
            format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)),
        ),
        Err(e) => (-1, format!("{prog}: {e}")),
    }
}

/// 가짜 저장소.
pub struct Fx {
    pub dir: PathBuf,
    /// 임시 폴더(가짜 저장소 · vendor · 시험 파일).
    pub tmp: PathBuf,
    pub results: std::cell::RefCell<Vec<(bool, String)>>,
    /// 경우마다 걸린 초 — 끝에 느린 것부터 보여 준다.
    pub times: std::cell::RefCell<Vec<(f64, String)>>,
}

impl Fx {
    pub fn p(&self, rel: &str) -> PathBuf {
        self.dir.join(rel)
    }

    pub fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.p(rel)).unwrap_or_default()
    }

    pub fn write(&self, rel: &str, text: &str) {
        let p = self.p(rel);
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, text);
    }

    pub fn append(&self, rel: &str, text: &str) {
        let old = self.read(rel);
        self.write(rel, &format!("{old}\n{text}\n"));
    }

    pub fn replace(&self, rel: &str, from: &str, to: &str) {
        let old = self.read(rel);
        self.write(rel, &old.replace(from, to));
    }

    pub fn rm(&self, rel: &str) {
        let _ = std::fs::remove_file(self.p(rel));
    }

    pub fn git(&self, args: &[&str]) -> (i32, String) {
        sh(&self.dir, "git", args, &[])
    }

    /// 검사기(이 크레이트의 실행 파일)를 가짜 저장소에서 부른다.
    pub fn pi(&self, args: &[&str]) -> (i32, String) {
        let root = self.dir.to_string_lossy().into_owned();
        sh(&self.dir, bin(), args, &[("PI_ROOT", &root)])
    }

    /// 크레이트 Cargo.toml의 `[dependencies]`에 줄을 더한다.
    pub fn add_dep(&self, crate_dir: &str, line: &str) {
        self.replace(&format!("{crate_dir}/Cargo.toml"), "[dependencies]\n", &format!("[dependencies]\n{line}\n"));
    }

    /// 저장소 밖의 바깥 의존(워크스페이스 구성원이 아님).
    pub fn vendor(&self, name: &str) {
        let d = self.tmp.join("vendor").join(name);
        let _ = std::fs::create_dir_all(d.join("src"));
        let _ = std::fs::write(
            d.join("Cargo.toml"),
            format!("[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n"),
        );
        let _ = std::fs::write(d.join("src/lib.rs"), "");
    }

    pub fn tag(&self, name: &str) {
        self.git(&["tag", "-f", name]);
    }

    /// 실측을 흉내 낸 기록(`tools/test-map/<모듈>/<대상>.json`): 크레이트마다 통합 시험 대상의 자기 시험 파일을
    /// 모든 줄을 지나간 것으로 적는다(`cargo pi measure` 대신 — 가짜 저장소에는 잴 도구가 없다).
    /// 이미 기록이 있는 대상은 그대로 둔다.
    pub fn measure_fake(&self) {
        for e in std::fs::read_dir(self.p("crates")).into_iter().flatten().flatten() {
            let m = e.file_name().to_string_lossy().into_owned();
            for (t, files) in test_targets(&e.path().join("tests")) {
                let out = self.p(&format!("tools/test-map/{m}/{t}.json"));
                if out.exists() {
                    continue;
                }
                let mut parts = Vec::new();
                for f in files {
                    let rel = f.strip_prefix(&self.dir).unwrap_or(&f).to_string_lossy().replace('\\', "/");
                    let n = std::fs::read_to_string(&f).unwrap_or_default().lines().count().max(1);
                    let blob = self.git(&["hash-object", "-w", &rel]).1.trim().to_string();
                    parts.push(format!("\"{rel}\":{{\"blob\":\"{blob}\",\"hit\":[[1,{n}]],\"all\":[[1,{n}]]}}"));
                }
                self.write(
                    &format!("tools/test-map/{m}/{t}.json"),
                    &format!("{{\"at\":\"t\",\"files\":{{{}}}}}", parts.join(",")),
                );
            }
        }
    }
}

/// 시험 폴더의 통합 시험 대상: (이름, 그 대상의 Rust 파일들).
fn test_targets(tdir: &Path) -> Vec<(String, Vec<PathBuf>)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(tdir).into_iter().flatten().flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if p.is_file() && name.ends_with(".rs") {
            out.push((name.trim_end_matches(".rs").to_string(), vec![p]));
        } else if p.join("main.rs").is_file() {
            let mut files = Vec::new();
            let mut stack = vec![p];
            while let Some(d) = stack.pop() {
                for x in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                    let xp = x.path();
                    if xp.is_dir() {
                        stack.push(xp);
                    } else if xp.extension().is_some_and(|e| e == "rs") {
                        files.push(xp);
                    }
                }
            }
            out.push((name, files));
        }
    }
    out
}

impl Fx {
    /// 앞 경우가 커밋하거나 태그를 옮겼어도 처음 상태로.
    pub fn reset(&self) {
        self.git(&["checkout", "-q", "--", "."]);
        self.git(&["clean", "-fdq", "-e", "target"]);
        self.git(&["reset", "-q", "--hard", "base"]);
        let _ = std::fs::remove_dir_all(self.p(".git/pi-dev"));
        let _ = std::fs::remove_dir_all(self.tmp.join("vendor"));
    }

    /// 경우 하나: 처음 상태 → 고치기 → 돌리기 → 종료 코드와 기대 문구 확인.
    pub fn case(
        &self,
        name: &str,
        mutate: impl FnOnce(&Self),
        run: impl FnOnce(&Self) -> (i32, String),
        expect: &[&str],
        should_fail: bool,
    ) {
        // 고치는 동안 경우 몇 개만: PI_SELFTEST_ONLY=<이름 일부>. PI_SELFTEST_SHOW=1이면 출력도 본다.
        if std::env::var("PI_SELFTEST_ONLY").is_ok_and(|o| !name.contains(&o)) {
            return;
        }
        let t0 = std::time::Instant::now();
        self.reset();
        // 처음 전체 검사의 통과 캐시로 시작한다 — 고친 곳(과 그 지문이 바뀐 곳)만 다시 돈다.
        let seed = self.tmp.join("seed-passed.json");
        if seed.exists() {
            let _ = std::fs::create_dir_all(self.p(".git/pi-dev/cache"));
            let _ = std::fs::copy(&seed, self.p(".git/pi-dev/cache/passed.json"));
        }
        mutate(self);
        let (code, out) = run(self);
        let good = (code != 0) == should_fail && expect.iter().all(|e| out.contains(e));
        let secs = t0.elapsed().as_secs_f64();
        println!("{} {name} ({secs:.1}초)", if good { "✓" } else { "✗" });
        self.times.borrow_mut().push((secs, name.to_string()));
        if std::env::var("PI_SELFTEST_SHOW").as_deref() == Ok("1") {
            println!("{out}");
        }
        if !good {
            println!("    기대: {} + {expect:?} / 실제 종료 코드 {code}", if should_fail { "실패" } else { "통과" });
            let lines: Vec<&str> = out.trim().lines().collect();
            for l in &lines[lines.len().saturating_sub(12)..] {
                println!("    {l}");
            }
        }
        self.results.borrow_mut().push((good, name.to_string()));
    }

    /// 사례 여럿을 한 번에(위키 "사례마다 도구를 띄우지 않고 한 번 돌려 파일 이름으로 가른다"):
    /// 서로 다른 자리에 모두 고친 뒤 검사를 한 번 돌리고, 사례마다 자기 기대 문구(자기 파일 · 코드)로 가른다.
    /// 기대 문구는 사례마다 달라야 한다 — 겹치면 다른 사례의 결과로 통과할 수 있어 만들 때 실패시킨다.
    ///
    /// # Panics
    /// 사례의 마지막 기대 문구가 비었거나 겹치면.
    pub fn batch(
        &self,
        group: &str,
        cases: &[(&str, &[&str])],
        mutate: impl FnOnce(&Self),
        run: impl FnOnce(&Self) -> (i32, String),
        should_fail: bool,
    ) {
        let own: Vec<&str> = cases.iter().map(|(_, e)| *e.last().unwrap_or(&"")).collect();
        let mut seen = std::collections::BTreeSet::new();
        assert!(
            own.iter().all(|e| !e.is_empty() && seen.insert(*e)),
            "묶음 {group}: 사례마다 다른 기대 문구가 있어야 한다"
        );
        if std::env::var("PI_SELFTEST_ONLY")
            .is_ok_and(|o| !group.contains(&o) && !cases.iter().any(|(n, _)| n.contains(&o)))
        {
            return;
        }
        let t0 = std::time::Instant::now();
        self.reset();
        let seed = self.tmp.join("seed-passed.json");
        if seed.exists() {
            let _ = std::fs::create_dir_all(self.p(".git/pi-dev/cache"));
            let _ = std::fs::copy(&seed, self.p(".git/pi-dev/cache/passed.json"));
        }
        mutate(self);
        let (code, out) = run(self);
        let secs = t0.elapsed().as_secs_f64();
        self.times.borrow_mut().push((secs, format!("{group} (사례 {}개 한 번에)", cases.len())));
        if std::env::var("PI_SELFTEST_SHOW").as_deref() == Ok("1") {
            println!("{out}");
        }
        let mut bad = false;
        for (name, expect) in cases {
            let good = (code != 0) == should_fail && expect.iter().all(|e| out.contains(e));
            println!("{} {name} (묶음 {group})", if good { "✓" } else { "✗" });
            if !good {
                bad = true;
                println!(
                    "    기대: {} + {expect:?} / 실제 종료 코드 {code}",
                    if should_fail { "실패" } else { "통과" }
                );
            }
            self.results.borrow_mut().push((good, (*name).to_string()));
        }
        println!("  묶음 {group}: {secs:.1}초");
        if bad {
            let lines: Vec<&str> = out.trim().lines().collect();
            for l in &lines[lines.len().saturating_sub(40)..] {
                println!("    {l}");
            }
        }
    }

    pub fn record(&self, good: bool, name: &str) {
        println!("{} {name}", if good { "✓" } else { "✗" });
        self.results.borrow_mut().push((good, name.to_string()));
    }
}

pub fn copy_dir(from: &Path, to: &Path) {
    let _ = std::fs::create_dir_all(to);
    for e in std::fs::read_dir(from).into_iter().flatten().flatten() {
        let p = e.path();
        let t = to.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &t);
        } else {
            let _ = std::fs::copy(&p, &t);
        }
    }
}

/// 가짜 저장소의 저장소 검사(결정 40): 실행기는 이름 · 명령 · 입력만 안다.
pub const FX_CHECK: &str = "[[check]]\nname = \"11 표시 파일 검사\"\nrun = [\"git\", \"grep\", \"-q\", \"^ok$\", \"--\", \"checks/ok.txt\"]\ninputs = [\"checks\"]\nfix = \"checks/ok.txt 를 ok 로\"\n";

/// 처음 가짜 저장소: 규칙 파일의 크레이트마다 `add` 하나와 시험 하나, 검사기 소스 자리 하나.
fn build(fx: &Fx) {
    let r = root();
    for f in ["Cargo.toml", "clippy.toml", ".gitignore", ".gitattributes", "deny.toml"] {
        let _ = std::fs::copy(r.join(f), fx.p(f));
    }
    let (rules, graph) = declared();
    for f in [rules.as_str(), graph.as_str()] {
        fx.write(f, &std::fs::read_to_string(r.join(f)).unwrap_or_default());
    }
    // 저장소 검사(`[[check]]`)는 저장소의 일이라 가져오지 않고, 가짜 저장소의 것 하나를 둔다: 표시 파일이 `ok`인가.
    let project = std::fs::read_to_string(r.join("workflow/project.toml")).unwrap_or_default();
    let head = project.split("[[check]]").next().unwrap_or_default();
    fx.write("workflow/project.toml", &format!("{head}{FX_CHECK}"));
    fx.write("checks/ok.txt", "ok\n");
    copy_dir(&r.join("docs/domain"), &fx.p("docs/domain"));
    // 검사기 자리: 바뀌어도 크레이트 시험 범위 · 캐시는 그대로이고 0b 검사기 시험이 돈다(2026-12-07 결정).
    fx.write("tools/pi-dev/src/main.rs", "// 가짜 검사기.\n");
    for (name, dir) in crates() {
        fx.write(
            &format!("{dir}/Cargo.toml"),
            &format!(
                "[package]\nname = \"{name}\"\nedition.workspace = true\nversion.workspace = true\n\
                 license.workspace = true\npublish.workspace = true\n\n[lints]\nworkspace = true\n\n\
                 [dependencies]\n\n[dev-dependencies]\n"
            ),
        );
        if name == "price-inha" {
            fx.write(&format!("{dir}/src/main.rs"), "//! 가짜 실행 파일.\nfn main() {}\n");
            continue;
        }
        fx.write(
            &format!("{dir}/src/lib.rs"),
            "//! 가짜 모듈.\npub mod error;\n\n/// 더한다.\npub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n",
        );
        fx.write(
            &format!("{dir}/src/error.rs"),
            "//! 오류.\n\n/// 오류 종류.\n#[derive(Debug)]\npub enum Error {\n    /// 예.\n    Example,\n}\n",
        );
    }
    for m in modules() {
        let call = if m == "server" { "1 + 2".to_string() } else { format!("pi_{m}::add(1, 2)") };
        fx.write(
            &format!("crates/{m}/tests/t.rs"),
            &format!("#[test]\nfn adds() {{\n    assert_eq!({call}, 3);\n}}\n"),
        );
    }
    fx.git(&["init", "-q", "-b", "main"]);
    fx.git(&["config", "user.email", "selftest@example.invalid"]);
    fx.git(&["config", "user.name", "selftest"]);
    fx.git(&["config", "commit.gpgsign", "false"]);
    let _ = sh(&fx.dir, "cargo", &["generate-lockfile"], &[]);
    let _ = sh(&fx.dir, "cargo", &["fmt", "--all"], &[]);
    fx.measure_fake();
    fx.git(&["add", "-A"]);
    fx.git(&["commit", "-q", "-m", "base"]);
    fx.git(&["tag", "base"]);
}

fn real_repo_state() -> (String, String) {
    let r = root();
    (sh(&r, "git", &["rev-parse", "HEAD"], &[]).1, sh(&r, "git", &["status", "--porcelain"], &[]).1)
}

#[test]
fn selftest() {
    if std::env::var("PI_SELFTEST").as_deref() != Ok("1") {
        println!("건너뜀: 검사기 자체 시험 — 까닭(몇 분 걸림, `cargo pi selftest`가 PI_SELFTEST=1로 돌린다)");
        return;
    }
    let tmp = std::env::temp_dir().join(format!("pi-selftest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let fx = Fx {
        dir: tmp.join("repo"),
        tmp: tmp.clone(),
        results: std::cell::RefCell::default(),
        times: std::cell::RefCell::default(),
    };
    let _ = std::fs::create_dir_all(&fx.dir);
    let before = real_repo_state();
    build(&fx);
    // 가짜 저장소 안의 git이 가짜 저장소를 가리키는지(새어 든 GIT_DIR 등이 없는지) 먼저 본다.
    let top = fx.git(&["rev-parse", "--show-toplevel"]).1;
    let same = Path::new(top.trim()).canonicalize().ok() == fx.dir.canonicalize().ok();
    assert!(same, "가짜 저장소의 git 루트가 다르다: {top}");

    // 캐시 없이 처음 전체 검사: 통과하면 그 통과 캐시를 뒤 경우들의 시작점으로 둔다(경우마다 22개 크레이트를 다시 돌지 않게).
    let t0 = std::time::Instant::now();
    let (code, out) = fx.pi(&["verify"]);
    let good = code == 0 && out.contains("G2 통과");
    let _ = std::fs::copy(fx.p(".git/pi-dev/cache/passed.json"), tmp.join("seed-passed.json"));
    fx.times.borrow_mut().push((t0.elapsed().as_secs_f64(), "처음 전체 검사(캐시 없이)".into()));
    fx.record(good, "깨끗한 저장소: 캐시 없이 처음 전체 검사(G2) 통과");
    if !good {
        println!("{out}");
    }

    arch::cases(&fx);
    verify::cases(&fx);
    lint::cases(&fx);
    affected::cases(&fx);

    let _ = std::fs::remove_dir_all(&tmp);
    assert_eq!(real_repo_state(), before, "자체 시험이 진짜 저장소를 바꿨다");
    let res = fx.results.borrow();
    let bad: Vec<&str> = res.iter().filter(|(ok, _)| !ok).map(|(_, n)| n.as_str()).collect();
    let mut times = fx.times.borrow().clone();
    times.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("\n느린 경우 (전체 {:.0}초):", times.iter().map(|t| t.0).sum::<f64>());
    for (secs, name) in times.iter().take(5) {
        println!("  {secs:.1}초  {name}");
    }
    println!("\n자체 시험 {}개 중 {}개 통과", res.len(), res.len() - bad.len());
    assert!(bad.is_empty(), "실패: {}", bad.join(" / "));
}
