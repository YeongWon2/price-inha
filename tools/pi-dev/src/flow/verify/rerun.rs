//! 실패한 브라우저 e2e는 실패한 시험부터 다시 돈다(2026-12-07 결정 21, QMIT 설계 43 "실패 뒤").
//!
//! e2e가 실패하면 그 실행의 임시 폴더(Playwright `outputDir`의 `.last-run.json`이 실패 목록을 갖는다)와
//! 그때의 작업 트리를 `.git/pi-dev/e2e-failed.json`에 남긴다. 다음 실행은 같은 고르기일 때
//! ① 실패한 시험만(`--last-failed`, 같은 임시 폴더) → ② 통과하면 실패 뒤 바뀐 파일이 닿는 spec만 돈다.
//! 근거: 실패한 실행에서 통과한 spec은 그 뒤 입력이 바뀌지 않으면 결과가 같다.
//! 쓰지 않는 때: 기록 · 임시 폴더 · `.last-run.json`이 없거나 실패로 끝나지 않음, 고르기가 다름,
//! Playwright 설정에 `maxFailures`가 있음(실패 수로 멈추면 돌지 않은 시험이 실패 목록에 없다).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::Run;
use crate::core::proc::{Cmd, Output};
use crate::core::{Repo, git, util};
use crate::flow::affected;

const STATE: &str = "e2e-failed.json";
/// 화면 e2e 보고기(`tests/e2e/support/run-dir.mjs`)가 실패한 실행의 임시 폴더를 알리는 줄의 앞부분.
const DIR_LINE: &str = "e2e 임시 폴더(남김";

/// 실패한 e2e 실행 하나.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failed {
    /// 실패한 때의 작업 트리(`fp::work_tree`).
    pub tree: String,
    /// 그 실행의 임시 폴더(`PI_E2E_RUN_DIR`).
    pub dir: String,
    /// 그때의 고르기(`*` 또는 spec 목록).
    pub sel: String,
}

fn all(repo: &Repo) -> BTreeMap<String, Failed> {
    util::read(&repo.state(STATE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// 모듈의 실패 기록.
#[must_use]
pub fn load(repo: &Repo, m: &str) -> Option<Failed> {
    all(repo).remove(m)
}

/// 실패 기록을 남기거나(`Some`) 지운다(`None`).
pub fn save(repo: &Repo, m: &str, f: Option<Failed>) {
    let mut a = all(repo);
    let had = a.contains_key(m);
    match f {
        Some(f) => {
            a.insert(m.to_string(), f);
        }
        None if !had => return,
        None => {
            a.remove(m);
        }
    }
    if let Ok(t) = serde_json::to_string_pretty(&a) {
        let _ = util::write(&repo.state(STATE), &t);
    }
}

/// e2e 출력에서 남긴 임시 폴더.
#[must_use]
pub fn failed_dir(out: &str) -> Option<String> {
    out.lines()
        .filter(|l| l.trim_start().starts_with(DIR_LINE))
        .filter_map(|l| l.rsplit_once("): ").map(|(_, d)| d.trim().to_string()))
        .rfind(|d| !d.is_empty())
}

/// 그 폴더의 마지막 실행이 실패로 끝났고 실패한 시험 목록이 있는가.
#[must_use]
pub fn last_run_failed(dir: &Path) -> bool {
    let Ok(t) = util::read(&dir.join("results").join(".last-run.json")) else { return false };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) else { return false };
    v["status"] == "failed" && v["failedTests"].as_array().is_some_and(|a| !a.is_empty())
}

/// 이 기록으로 실패한 시험부터 다시 돌 수 있는가.
#[must_use]
pub fn usable(f: &Failed, sel: &str, web: &Path) -> bool {
    let config = util::read(&web.join("playwright.config.mjs")).unwrap_or_default();
    f.sel == sel && !f.tree.is_empty() && last_run_failed(Path::new(&f.dir)) && !config.contains("maxFailures")
}

/// 실패 때 작업 트리와 지금 작업 트리 사이에 바뀐 파일. 못 견주면 `None`.
#[must_use]
pub fn changed_since(root: &Path, then: &str, now: &str) -> Option<Vec<String>> {
    if then.is_empty() || now.is_empty() {
        return None;
    }
    let o = git::run(root, &["diff", "--name-only", "--no-renames", then, now]);
    o.ok().then(|| o.stdout.lines().filter(|l| !l.is_empty()).map(String::from).collect())
}

/// 브라우저 e2e를 돌린다(`sel`은 넘길 spec, 비면 전체 · `key`는 기록에 쓰는 고르기).
/// 쓸 수 있는 실패 기록이 있으면 실패한 시험부터 돌고, 끝나면 기록을 고친다.
pub fn e2e(r: &Run<'_>, m: &str, (w, wrel): (&Path, &str), sel: &[String], key: &str) -> Output {
    let npm = |args: &[String]| {
        Cmd::new("npm").cwd(&r.repo.root).args(["--prefix", wrel, "run", "--silent", "e2e", "--"]).args(args.to_vec())
    };
    let (o, keep) = match load(r.repo, m).filter(|f| usable(f, key, w)) {
        Some(f) => after_failure(r, m, &f, sel, &npm),
        None => (npm(sel).run_merged(), false),
    };
    if !keep {
        let dir = if o.ok() { None } else { failed_dir(&o.combined()) };
        save(r.repo, m, dir.map(|dir| Failed { tree: r.plan_tree.clone(), dir, sel: key.to_string() }));
    }
    o
}

/// ① 실패한 시험만 → ② 실패 뒤 바뀐 파일이 닿는 spec. 돌려준 `bool`은 ①이 실패해 기록을 그대로 둘지.
fn after_failure(r: &Run<'_>, m: &str, f: &Failed, sel: &[String], npm: &dyn Fn(&[String]) -> Cmd) -> (Output, bool) {
    println!("- 3e {m}: 지난 실패 기록이 있다 — 실패한 시험부터 다시 돈다(--last-failed, 결정 21)");
    let first =
        npm(&["--last-failed".into(), "--pass-with-no-tests".into()]).env("PI_E2E_RUN_DIR", &f.dir).run_merged();
    if !first.ok() {
        return (first, true);
    }
    let rest = match changed_since(&r.repo.root, &f.tree, &r.plan_tree) {
        Some(files) => rest_after(&r.repo.root, m, &files, sel),
        None => Some(sel.to_vec()),
    };
    let Some(args) = rest else {
        println!("- 3e {m}: 실패한 시험이 통과했고, 실패 뒤 바뀐 파일이 다른 spec에 닿지 않는다");
        return (first, false);
    };
    let what = if args.is_empty() { "고른 시험 전부".to_string() } else { format!("spec {}개", args.len()) };
    println!("- 3e {m}: 실패한 시험이 통과했다 — 실패 뒤 바뀐 파일이 닿는 {what}를 돈다");
    let o = npm(&args).run_merged();
    let text = format!("{}{}", first.combined(), o.combined());
    (Output { code: o.code, stdout: text, stderr: String::new() }, false)
}

/// 실패 뒤 바뀐 파일로 다시 돌 spec(`None`은 돌 것 없음, 빈 목록은 전체).
/// 화면 · 화면 시험 · e2e 폴더 밖이 바뀌었으면(문서 빼고) 고른 시험 전부를 돈다(빠뜨리지 않는 쪽).
fn rest_after(root: &Path, m: &str, files: &[String], sel: &[String]) -> Option<Vec<String>> {
    let dirs = [
        format!("{}/", crate::core::wdir(root, m)),
        format!("{}/tests/web/", crate::core::mdir(root, m)),
        format!("{}/tests/e2e/", crate::core::mdir(root, m)),
    ];
    let doc = |f: &str| f.starts_with("docs/") || (!f.contains('/') && f.ends_with(".md"));
    if files.iter().any(|f| !doc(f) && !dirs.iter().any(|d| f.starts_with(d.as_str()))) {
        return Some(sel.to_vec());
    }
    // 바뀐 파일은 실패 때의 작업 트리 뒤 것 — 이어진 근거를 못 만들면 앞서 고른 spec을 그대로 다시 돈다.
    let Ok(wp) = affected::web::plan(root, "HEAD", m, files, &mut Vec::new()) else { return Some(sel.to_vec()) };
    match wp.e2e {
        "all" => Some(sel.to_vec()),
        "specs" => {
            let picked: Vec<String> =
                wp.specs.iter().map(|s| format!("e2e/{s}")).filter(|s| sel.is_empty() || sel.contains(s)).collect();
            (!picked.is_empty()).then_some(picked)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::util::TempDir;

    fn failed_run(d: &Path, status: &str, failed: &[&str]) {
        let list: Vec<String> = failed.iter().map(|t| format!("\"{t}\"")).collect();
        let json = format!("{{\"status\":\"{status}\",\"failedTests\":[{}]}}", list.join(","));
        util::write(&d.join("results").join(".last-run.json"), &json).unwrap();
    }

    #[test]
    fn finds_kept_run_dir_in_output() {
        let out = "  ✘  2 [chromium] › office.spec.ts:9:3 › 자리\n\ne2e 임시 폴더(남김 — trace · 스크린샷: results/, 시연 서버 로그: server.log): C:\\Temp\\price-inha-e2e-ab12\n\n";
        assert_eq!(failed_dir(out).as_deref(), Some("C:\\Temp\\price-inha-e2e-ab12"));
        assert_eq!(failed_dir("  ✓ 1 [chromium] › a.spec.ts\n"), None);
    }

    #[test]
    fn last_run_must_be_failed_with_list() {
        let d = TempDir::new("pi-rerun").unwrap();
        assert!(!last_run_failed(d.path()), "기록 없음");
        failed_run(d.path(), "failed", &["abc-123"]);
        assert!(last_run_failed(d.path()));
        failed_run(d.path(), "passed", &[]);
        assert!(!last_run_failed(d.path()));
        failed_run(d.path(), "interrupted", &["abc-123"]);
        assert!(!last_run_failed(d.path()), "중단은 돌지 않은 시험이 목록에 없다");
    }

    #[test]
    fn record_round_trip_per_module() {
        let d = TempDir::new("pi-rerun").unwrap();
        let repo = Repo::at(d.path());
        let f = Failed { tree: "t1".into(), dir: "d1".into(), sel: "*".into() };
        assert_eq!(load(&repo, "server"), None);
        save(&repo, "server", Some(f.clone()));
        save(&repo, "office", Some(Failed { sel: "a.spec.ts".into(), ..f.clone() }));
        assert_eq!(load(&repo, "server"), Some(f));
        save(&repo, "server", None);
        assert_eq!(load(&repo, "server"), None);
        assert!(load(&repo, "office").is_some(), "다른 모듈 기록은 그대로");
    }

    #[test]
    fn usable_only_for_same_selection_and_failed_run() {
        let d = TempDir::new("pi-rerun").unwrap();
        let (run, web) = (d.path().join("run"), d.path().join("web"));
        util::write(&web.join("playwright.config.mjs"), "export default { retries: 0 };").unwrap();
        failed_run(&run, "failed", &["abc-123"]);
        let f = Failed { tree: "t".into(), dir: run.to_string_lossy().into_owned(), sel: "a.spec.ts b.spec.ts".into() };
        assert!(usable(&f, "a.spec.ts b.spec.ts", &web));
        assert!(!usable(&f, "*", &web), "고르기가 다르면 쓰지 않는다");
        util::write(&web.join("playwright.config.mjs"), "export default { maxFailures: 1 };").unwrap();
        assert!(!usable(&f, "a.spec.ts b.spec.ts", &web), "maxFailures 가 있으면 쓰지 않는다");
    }

    #[test]
    fn rest_follows_changed_files() {
        let d = TempDir::new("pi-rerun").unwrap();
        let sel: Vec<String> = vec!["e2e/a.spec.ts".into(), "e2e/b.spec.ts".into()];
        let f = |v: &[&str]| v.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        for s in ["a", "c"] {
            util::write(&d.path().join(format!("crates/server/tests/e2e/{s}.spec.ts")), "").unwrap(); // 지운 spec은 돌지 않는다
        }
        assert_eq!(rest_after(d.path(), "server", &f(&["docs/domain/decisions.md", "AGENTS.md"]), &sel), None);
        assert_eq!(rest_after(d.path(), "server", &[], &sel), None, "바뀐 것 없음");
        assert_eq!(rest_after(d.path(), "server", &f(&["crates/server/src/lib.rs"]), &sel), Some(sel.clone()));
        let spec = f(&["crates/server/tests/e2e/a.spec.ts"]);
        assert_eq!(rest_after(d.path(), "server", &spec, &sel), Some(f(&["e2e/a.spec.ts"])));
        let other = f(&["crates/server/tests/e2e/c.spec.ts"]);
        assert_eq!(rest_after(d.path(), "server", &other, &sel), None, "고르지 않은 spec은 돌지 않는다");
        assert_eq!(rest_after(d.path(), "server", &other, &[]), Some(f(&["e2e/c.spec.ts"])), "전체였으면 돈다");
    }

    #[test]
    fn changed_files_between_trees() {
        let d = TempDir::new("pi-rerun").unwrap();
        let g = |a: &[&str]| git::run(d.path(), a);
        assert!(g(&["init", "-q"]).ok());
        util::write(&d.path().join("a.txt"), "1").unwrap();
        util::write(&d.path().join("b.txt"), "1").unwrap();
        let tree = || {
            assert!(g(&["add", "-A"]).ok());
            g(&["write-tree"]).stdout.trim().to_string()
        };
        let then = tree();
        util::write(&d.path().join("b.txt"), "2").unwrap();
        util::write(&d.path().join("c.txt"), "새").unwrap();
        let now = tree();
        assert_eq!(changed_since(d.path(), &then, &now), Some(vec!["b.txt".to_string(), "c.txt".to_string()]));
        assert_eq!(changed_since(d.path(), "", &now), None, "기록이 비면 못 견준다");
    }
}
