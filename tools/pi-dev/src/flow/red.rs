//! push 때 red 증명(2026-12-08 결정 23, QMIT 07 "증명은 게이트가 한다").
//!
//! push하는 범위가 더하거나 고친 시험만 기준 커밋의 작업 트리에 옮겨 돌린다. "구현이 없으면 실패하는 시험인가"를 본다.
//! 증명 방식은 시험 파일마다 그 파일을 고친 커밋 종류로 정한다(2026-12-09 — 동작 잠금 시험은 `test` 커밋으로 따로 낸다):
//! - `feat` · `fix`: 기준 커밋에서 실패해야 한다(`red-not-failing`). 모듈 소스를 그런 커밋으로 바꿨는데 바뀐 시험이 없으면 `red-no-test`(모듈 단위).
//! - `refactor` · `perf`: 기준 커밋에서 통과해야 한다(`lock-not-passing`).
//! - 그 밖(`test` · `docs` · `chore` · `style` …): 보지 않는다.
//!
//! 주석 · 공백만 바뀐 Rust 소스는 증명을 요구하지 않는다(결정 20). 기준 커밋에 없던 모듈은 증명할 수 없어 보지 않는다.
//! 기준 커밋 작업 트리는 하나를 두고 다시 쓴다(빌드 캐시 `target` · `node_modules`는 둔다) — 자리는 git 공용 폴더의
//! `pi-dev/red-tree`에 적고, 동시에 도는 증명은 `pi-dev/red-tree.lock`으로 가른다(잠그지 못하면 새로 만들고 끝나면 지운다).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::core::proc::Cmd;
use crate::core::{Repo, git, util};
use crate::flow::affected::runtime;
use crate::model::Graph;

/// 모듈 하나를 증명하는 방식.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mode {
    /// 기준 커밋에서 통과해야 한다.
    Lock,
    /// 기준 커밋에서 실패해야 한다.
    Red,
}

/// 커밋 제목의 종류(`feat(ai): …` → `feat`).
#[must_use]
pub fn commit_type(subject: &str) -> &str {
    let end = subject.find(['(', ':', '!']).unwrap_or(subject.len());
    subject[..end].trim()
}

/// 커밋 종류 → 증명 방식.
#[must_use]
pub fn mode_of(kind: &str) -> Option<Mode> {
    match kind {
        "feat" | "fix" => Some(Mode::Red),
        "refactor" | "perf" => Some(Mode::Lock),
        _ => None,
    }
}

/// 증명할 시험 하나.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub module: String,
    /// 시험 파일(`crates/<m>/tests/x.rs` · `crates/<m>/tests/d/main.rs` · `crates/<m>/tests/web/x.test.ts`).
    pub file: String,
    pub mode: Mode,
}

/// 증명 계획.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub targets: Vec<Target>,
    /// `red-no-test`: 소스를 바꿨는데 바뀐 시험이 없는 모듈.
    pub no_test: Vec<String>,
    /// 증명하지 않는 까닭(새 모듈 등).
    pub notes: Vec<String>,
    /// 기준 커밋 작업 트리에 옮길 파일(바뀐 시험 · 시험 도움 파일).
    pub copy: Vec<String>,
}

/// 시험 폴더 아래 파일 → 시험 대상 파일. 도움 파일이면 `None`.
fn target_file(m_dir: &str, f: &str, exists: impl Fn(&str) -> bool) -> Option<String> {
    let rest = f.strip_prefix(&format!("{m_dir}/tests/"))?;
    if rest.starts_with("web/") {
        return rest.ends_with(".test.ts").then(|| f.to_string());
    }
    if let Some(e2e) = rest.strip_prefix("e2e/") {
        return (!e2e.contains('/') && e2e.ends_with(".spec.ts")).then(|| f.to_string());
    }
    match rest.split_once('/') {
        None => rest.ends_with(".rs").then(|| f.to_string()),
        Some((d, _)) => {
            let main = format!("{m_dir}/tests/{d}/main.rs");
            exists(&main).then_some(main)
        }
    }
}

/// 소스 파일이 동작을 바꿨는가(주석 · 공백만 바뀐 Rust는 아니다).
fn source_changed(repo: &Repo, base: &str, head: &str, f: &str) -> bool {
    if !f.ends_with(".rs") {
        return true;
    }
    let show = |rev: &str| git::run(&repo.root, &["show", &format!("{rev}:{f}")]);
    let (old, new) = (show(base), show(head));
    !(old.ok() && new.ok() && runtime::same_code(&old.stdout, &new.stdout))
}

/// `base..head`에서 증명할 것.
///
/// # Errors
/// 그래프 · 커밋을 읽지 못하면.
pub fn plan(repo: &Repo, base: &str, head: &str) -> Result<Plan, String> {
    let graph = Graph::load(repo)?;
    let mut modes: BTreeMap<String, Mode> = BTreeMap::new();
    let mut file_modes: BTreeMap<String, Mode> = BTreeMap::new();
    let commits = git::out(&repo.root, &["rev-list", "--no-merges", &format!("{base}..{head}")])?;
    for c in commits.lines().filter(|c| !c.is_empty()) {
        let subject = git::out(&repo.root, &["log", "-1", "--format=%s", c]).unwrap_or_default();
        let Some(mode) = mode_of(commit_type(&subject)) else { continue };
        let files = git::out(&repo.root, &["diff-tree", "--no-commit-id", "-r", "--name-only", "--root", c])
            .unwrap_or_default();
        for f in files.lines().filter(|f| !f.is_empty()) {
            let e = file_modes.entry(f.to_string()).or_insert(mode);
            *e = (*e).max(mode);
        }
        for m in &graph.order {
            let dir = graph.dir(m);
            if files.lines().any(|f| f.starts_with(&format!("{dir}/"))) {
                let e = modes.entry(m.clone()).or_insert(mode);
                *e = (*e).max(mode);
            }
        }
    }
    let changed = git::out(&repo.root, &["diff", "--name-only", "--no-renames", base, head])?;
    let at_head = |f: &str| git::run(&repo.root, &["cat-file", "-e", &format!("{head}:{f}")]).ok();
    let mut p = Plan::default();
    for (m, mode) in modes {
        let dir = repo.module_dir(&m);
        if !git::run(&repo.root, &["cat-file", "-e", &format!("{base}:{dir}/Cargo.toml")]).ok() {
            p.notes.push(format!("{m}: 기준 커밋에 없던 모듈이라 증명하지 않는다"));
            continue;
        }
        let mine: Vec<&str> = changed.lines().filter(|f| f.starts_with(&format!("{dir}/"))).collect();
        // 시험 대상마다 그 대상으로 이어지는 바뀐 파일을 고친 커밋 가운데 가장 센 종류로 증명한다.
        let mut tests: BTreeMap<String, Option<Mode>> = BTreeMap::new();
        for f in mine.iter().filter(|f| at_head(f)) {
            if let Some(target) = target_file(&dir, f, at_head) {
                let e = tests.entry(target).or_insert(None);
                *e = (*e).max(file_modes.get(*f).copied());
            }
        }
        p.copy.extend(
            mine.iter().filter(|f| f.starts_with(&format!("{dir}/tests/")) && at_head(f)).map(|f| (*f).to_string()),
        );
        let src = mine.iter().any(|f| {
            (f.starts_with(&format!("{dir}/src/")) || f.starts_with(&format!("{dir}/web/src/")))
                && source_changed(repo, base, head, f)
        });
        if mode == Mode::Red && src && tests.is_empty() {
            p.no_test.push(m.clone());
        }
        for (file, fmode) in tests {
            // 브라우저 시험은 잠글 때(`task test`) 웹 · 서버를 지어 red를 증명했다 — 기준 커밋에서 다시 짓지 않는다.
            if file.contains("/tests/e2e/") {
                p.notes.push(format!("{file}: 브라우저 시험은 잠글 때 red를 증명했다"));
                continue;
            }
            match fmode {
                Some(mode) => p.targets.push(Target { module: m.clone(), file, mode }),
                None => p.notes.push(format!(
                    "{file}: 증명하는 종류(feat · fix · refactor · perf)의 커밋이 고치지 않아 보지 않는다"
                )),
            }
        }
    }
    Ok(p)
}

/// 기준 커밋의 작업 트리. 공용 자리를 잠그지 못하면 새로 만들고 끝나면 지운다.
pub struct Tree {
    pub dir: PathBuf,
    root: PathBuf,
    _lock: Option<util::Lock>,
    temporary: bool,
}

/// 다시 쓰는 작업 트리의 빌드 폴더 상한 — 넘으면 증명 뒤에 지운다(다음 증명은 다시 빌드한다).
const TARGET_CAP: u64 = 4 << 30;

impl Drop for Tree {
    fn drop(&mut self) {
        if self.temporary {
            let d = self.dir.to_string_lossy().into_owned();
            let _ = git::run(&self.root, &["worktree", "remove", "--force", &d]);
            return;
        }
        let target = self.dir.join("target");
        let n = util::dir_bytes(&target);
        if n > TARGET_CAP && std::fs::remove_dir_all(&target).is_ok() {
            println!("- red 작업 트리 빌드 폴더가 {}라 지웠다(상한 {})", util::bytes(n), util::bytes(TARGET_CAP));
        }
    }
}

fn fresh_dir() -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    std::env::temp_dir().join(format!("pi-red-{}-{nanos}", std::process::id()))
}

/// 기준 커밋으로 맞춘 작업 트리를 얻는다.
///
/// # Errors
/// 작업 트리를 만들거나 맞추지 못하면.
pub fn tree(repo: &Repo, base: &str) -> Result<Tree, String> {
    let shared = crate::flow::heavy::shared_dir(repo);
    let lock = util::Lock::try_acquire(&shared.join("red-tree.lock")).ok().flatten();
    let record = shared.join("red-tree");
    let reuse = lock.as_ref().and_then(|_| util::read(&record).ok()).map(|t| PathBuf::from(t.trim()));
    if let Some(dir) = reuse.filter(|d| d.join(".git").exists()) {
        let g = |a: &[&str]| git::run(&dir, a);
        if g(&["checkout", "-q", "-f", "--detach", base]).ok()
            && g(&["clean", "-q", "-fdx", "-e", "target", "-e", "node_modules"]).ok()
        {
            return Ok(Tree { dir, root: repo.root.clone(), _lock: lock, temporary: false });
        }
        let _ = git::run(&repo.root, &["worktree", "remove", "--force", &dir.to_string_lossy()]);
    }
    // 임시 폴더 정리로 지워진 작업 트리의 등록을 걷어낸다(폴더가 없는 것만).
    let _ = git::run(&repo.root, &["worktree", "prune"]);
    let dir = fresh_dir();
    let d = dir.to_string_lossy().into_owned();
    let o = git::run(&repo.root, &["worktree", "add", "-q", "--detach", &d, base]);
    if !o.ok() {
        return Err(format!("기준 커밋 작업 트리를 만들지 못했다: {}", o.combined().trim()));
    }
    let temporary = lock.is_none();
    if !temporary {
        let _ = util::write(&record, &d);
    }
    Ok(Tree { dir, root: repo.root.clone(), _lock: lock, temporary })
}

/// 작업 트리에서 시험 하나를 돌리는 명령.
fn test_cmd(dir: &Path, t: &Target) -> Option<Cmd> {
    let m_dir = crate::core::project::of(dir).module_dir(&t.module);
    let rest = t.file.strip_prefix(&format!("{m_dir}/tests/"))?;
    if let Some(web) = rest.strip_prefix("web/") {
        let w = dir.join(crate::core::wdir(dir, &t.module));
        return Some(Cmd::new("npm").cwd(&w).args(["exec", "--", "vitest", "run"]).arg(format!("../tests/web/{web}")));
    }
    let target = rest.strip_suffix("/main.rs").or_else(|| rest.strip_suffix(".rs"))?;
    let target_dir = dir.join("target").to_string_lossy().into_owned();
    Some(
        Cmd::new("cargo")
            .cwd(dir)
            .args(["test", "-q", "-p", &crate::core::project::of(dir).package(&t.module), "--test", target])
            .env("CARGO_TARGET_DIR", &target_dir),
    )
}

/// 증명 결과 한 줄. 통과면 `Ok`(✓ 줄), 막으면 `Err`(✗ 줄).
fn judge(t: &Target, passed: bool) -> Result<String, String> {
    match (t.mode, passed) {
        (Mode::Red, false) => Ok(format!("red 증명: {} — 구현 없는 기준 커밋에서 실패한다", t.file)),
        (Mode::Red, true) => Err(format!(
            "red-not-failing — {} 가 구현 없는 기준 커밋에서도 통과한다 · 풀려면: 새 동작을 확인하는 시험인지 본다(feat · fix는 구현이 없으면 실패해야 한다)",
            t.file
        )),
        (Mode::Lock, true) => Ok(format!("동작 잠금: {} — 기준 커밋에서도 통과한다", t.file)),
        (Mode::Lock, false) => Err(format!(
            "lock-not-passing — {} 가 기준 커밋에서 실패한다 · 풀려면: refactor · perf는 동작을 바꾸지 않아야 한다(바꿨으면 feat · fix로 커밋한다)",
            t.file
        )),
    }
}

/// push 범위를 증명한다. 막으면 true.
pub fn prove(repo: &Repo, base: &str, head: &str) -> bool {
    let p = match plan(repo, base, head) {
        Ok(p) => p,
        Err(e) => {
            println!("- 경고: red 증명 범위를 정하지 못했다({e})");
            return false;
        }
    };
    for n in &p.notes {
        println!("- red 증명 건너뜀: {n}");
    }
    let mut fail = false;
    for m in &p.no_test {
        println!(
            "✗ red-no-test — {m}: feat · fix 커밋이 소스를 바꿨는데 바뀐 시험이 없다 · 풀려면: 바뀐 동작을 확인하는 시험을 더한다"
        );
        fail = true;
    }
    if p.targets.is_empty() {
        return fail;
    }
    let turn = crate::flow::heavy::begin(repo, "red", "push red 증명(기준 커밋 작업 트리)");
    let t = match tree(repo, base) {
        Ok(t) => t,
        Err(e) => {
            println!("✗ {e}");
            return true;
        }
    };
    for f in &p.copy {
        let text = git::run(&repo.root, &["show", &format!("{head}:{f}")]);
        if !text.ok() || util::write(&t.dir.join(f), &text.stdout).is_err() {
            println!("✗ red 증명: {f} 를 기준 커밋 작업 트리에 옮기지 못했다");
            return true;
        }
    }
    let webs: BTreeSet<&str> =
        p.targets.iter().filter(|x| x.file.contains("/tests/web/")).map(|x| x.module.as_str()).collect();
    for m in webs {
        let Some(wd) = crate::core::project::of(&t.dir).web_dir(&t.dir, m) else { continue };
        let o = crate::flow::verify::web::web_deps(&t.dir.join(wd));
        if !o.ok() {
            println!("✗ red 증명: {m} 화면 의존을 기준 커밋 작업 트리에 깔지 못했다");
            return true;
        }
    }
    for x in &p.targets {
        let Some(cmd) = test_cmd(&t.dir, x) else { continue };
        match judge(x, cmd.run_merged().ok()) {
            Ok(l) => println!("✓ {l}"),
            Err(l) => {
                println!("✗ {l}");
                fail = true;
            }
        }
    }
    drop(t);
    turn.finish();
    fail
}

#[cfg(test)]
mod tests {
    use super::{Mode, Target, commit_type, judge, mode_of, plan, target_file};
    use crate::core::project::DEFAULT_GRAPH as GRAPH_TOML;
    use crate::core::util::{self, TempDir};
    use crate::core::{Repo, git};

    #[test]
    fn commit_types_pick_the_proof() {
        assert_eq!(commit_type("feat(ai): 새 동작"), "feat");
        assert_eq!(commit_type("fix!: 깨지는 고침"), "fix");
        assert_eq!(commit_type("refactor: 나눔"), "refactor");
        assert_eq!(mode_of("feat"), Some(Mode::Red));
        assert_eq!(mode_of("perf"), Some(Mode::Lock));
        assert_eq!(mode_of("test"), None);
        assert_eq!(mode_of("docs"), None);
    }

    #[test]
    fn test_files_map_to_targets() {
        let yes = |_: &str| true;
        let no = |_: &str| false;
        assert_eq!(target_file("crates/ai", "crates/ai/tests/x.rs", yes).as_deref(), Some("crates/ai/tests/x.rs"));
        assert_eq!(
            target_file("crates/ai", "crates/ai/tests/d/a.rs", yes).as_deref(),
            Some("crates/ai/tests/d/main.rs")
        );
        assert_eq!(target_file("crates/ai", "crates/ai/tests/common/a.rs", no), None, "도움 파일");
        assert_eq!(
            target_file("crates/ai", "crates/ai/tests/web/a.test.ts", no).as_deref(),
            Some("crates/ai/tests/web/a.test.ts")
        );
        assert_eq!(target_file("crates/ai", "crates/ai/src/lib.rs", yes), None);
        assert_eq!(
            target_file("crates/ai", "crates/ai/tests/e2e/a.spec.ts", no).as_deref(),
            Some("crates/ai/tests/e2e/a.spec.ts")
        );
        assert_eq!(target_file("crates/ai", "crates/ai/tests/e2e/support/a.ts", no), None, "브라우저 시험 도움 파일");
    }

    #[test]
    fn verdicts() {
        let t = |mode| Target { module: "ai".into(), file: "crates/ai/tests/x.rs".into(), mode };
        assert!(judge(&t(Mode::Red), false).is_ok());
        assert!(judge(&t(Mode::Red), true).is_err_and(|e| e.starts_with("red-not-failing")));
        assert!(judge(&t(Mode::Lock), true).is_ok());
        assert!(judge(&t(Mode::Lock), false).is_err_and(|e| e.starts_with("lock-not-passing")));
    }

    fn commit(repo: &Repo, files: &[(&str, &str)], msg: &str) -> String {
        for (f, text) in files {
            util::write(&repo.path(f), text).unwrap();
        }
        let g = |a: &[&str]| git::run(&repo.root, a);
        assert!(g(&["add", "-A"]).ok());
        assert!(g(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", msg]).ok());
        g(&["rev-parse", "HEAD"]).stdout.trim().to_string()
    }

    #[test]
    fn plan_by_commit_type() {
        let d = TempDir::new("pi-red").unwrap();
        let repo = Repo::at(d.path());
        assert!(git::run(&repo.root, &["init", "-q"]).ok());
        let graph =
            "max_agents = 1\n\n[modules.store]\nneeds = []\n[modules.ai]\nneeds = []\n[modules.paper]\nneeds = []\n";
        let base = commit(
            &repo,
            &[
                (GRAPH_TOML, graph),
                ("crates/store/Cargo.toml", "[package]"),
                ("crates/store/src/lib.rs", "pub fn a() -> u8 { 1 }\n"),
                ("crates/ai/Cargo.toml", "[package]"),
                ("crates/ai/src/lib.rs", "pub fn b() {}\n"),
            ],
            "chore: 처음",
        );
        commit(
            &repo,
            &[
                ("crates/store/src/lib.rs", "pub fn a() -> u8 { 2 }\n"),
                ("crates/store/tests/t.rs", "#[test] fn t() {}"),
            ],
            "feat(store): 새 동작",
        );
        commit(&repo, &[("crates/ai/src/lib.rs", "pub fn b() { let _ = 1; }\n")], "fix(ai): 시험 없이");
        commit(
            &repo,
            &[("crates/paper/Cargo.toml", "[package]"), ("crates/paper/src/lib.rs", "")],
            "feat(paper): 새 모듈",
        );
        let p = plan(&repo, &base, "HEAD").unwrap();
        assert_eq!(
            p.targets,
            [Target { module: "store".into(), file: "crates/store/tests/t.rs".into(), mode: Mode::Red }]
        );
        assert_eq!(p.no_test, ["ai"]);
        assert_eq!(p.copy, ["crates/store/tests/t.rs"]);
        assert!(p.notes.iter().any(|n| n.starts_with("paper")), "{:?}", p.notes);
    }

    #[test]
    fn comment_only_source_needs_no_test() {
        let d = TempDir::new("pi-red").unwrap();
        let repo = Repo::at(d.path());
        assert!(git::run(&repo.root, &["init", "-q"]).ok());
        let graph = "max_agents = 1\n\n[modules.ai]\nneeds = []\n";
        let base = commit(
            &repo,
            &[(GRAPH_TOML, graph), ("crates/ai/Cargo.toml", "[package]"), ("crates/ai/src/lib.rs", "pub fn b() {}\n")],
            "chore: 처음",
        );
        commit(&repo, &[("crates/ai/src/lib.rs", "// 설명\npub fn b() {}\n")], "fix(ai): 주석만");
        let p = plan(&repo, &base, "HEAD").unwrap();
        assert!(p.no_test.is_empty() && p.targets.is_empty(), "{p:?}");
    }

    /// 동작 잠금 시험을 `test` 커밋으로 따로 내면, 같은 push의 `feat` 커밋과 섞여도 red 증명을 요구하지 않는다.
    #[test]
    fn proof_follows_the_commit_that_touched_the_test() {
        let d = TempDir::new("pi-red").unwrap();
        let repo = Repo::at(d.path());
        assert!(git::run(&repo.root, &["init", "-q"]).ok());
        let graph = "max_agents = 1

[modules.ai]
needs = []
";
        let base = commit(
            &repo,
            &[
                (GRAPH_TOML, graph),
                ("crates/ai/Cargo.toml", "[package]"),
                (
                    "crates/ai/src/lib.rs",
                    "pub fn b() {}
",
                ),
            ],
            "chore: 처음",
        );
        commit(
            &repo,
            &[
                (
                    "crates/ai/src/lib.rs",
                    "pub fn b() { let _ = 1; }
",
                ),
                ("crates/ai/tests/new.rs", "#[test] fn n() {}"),
            ],
            "feat(ai): 새 동작",
        );
        commit(&repo, &[("crates/ai/tests/keep.rs", "#[test] fn k() {}")], "test(ai): 지금 동작 잠금");
        let p = plan(&repo, &base, "HEAD").unwrap();
        assert_eq!(p.targets, [Target { module: "ai".into(), file: "crates/ai/tests/new.rs".into(), mode: Mode::Red }]);
        assert!(p.no_test.is_empty(), "{p:?}");
        assert!(p.notes.iter().any(|n| n.starts_with("crates/ai/tests/keep.rs")), "{:?}", p.notes);
        // 같은 시험을 feat 커밋이 다시 고치면 다시 red 를 요구한다.
        commit(&repo, &[("crates/ai/tests/keep.rs", "#[test] fn k2() {}")], "fix(ai): 고침");
        let p = plan(&repo, &base, "HEAD").unwrap();
        assert!(p.targets.iter().any(|t| t.file.ends_with("keep.rs") && t.mode == Mode::Red), "{p:?}");
    }
}
