//! push 관문의 순서 판정(2026-12-08 결정 22, QMIT 40 "순서"): 수정 전 훅과 같은 판정(`code_owner`)을
//! push되는 커밋마다 그 커밋의 작업 문서로 본다. 훅을 건너뛰었거나 AI 없이 고친 변경이 여기서 걸린다.
//!
//! - `order-intake` · `order-scope`: 커밋이 고친 모듈 소스를 다루는 작업 문서(`docs/tasks/<id>/progress.md`)가
//!   그 커밋(또는 바로 앞 커밋)에 없다.
//! - `progress-check`: 끝낸 할 일의 검사 파일이 push 끝 커밋에 없다.
//!
//! 소스만 본다: 문서(`*.md`) · 의존 목록(`Cargo.toml` · `package.json` · `package-lock.json`) · 빌드 결과(`dist/`)만
//! 바뀐 커밋은 작업 문서 없이 지나간다(QMIT "올릴 때 소스만 보는 이유").

use std::collections::BTreeSet;

use crate::core::{Repo, git};
use crate::flow::order::{TaskView, code_owner, task_modules};
use crate::flow::task::progress::Progress;
use crate::model::Graph;

/// 순서 판정이 보는 소스 파일인가.
#[must_use]
pub fn is_source(f: &str) -> bool {
    let name = f.rsplit('/').next().unwrap_or(f);
    !(f.ends_with(".md") || f.contains("/dist/") || ["Cargo.toml", "package.json", "package-lock.json"].contains(&name))
}

/// 그 커밋에 있는 작업 문서들.
fn tasks_at(repo: &Repo, rev: &str) -> Vec<(TaskView, Progress)> {
    let Ok(list) = git::out(&repo.root, &["ls-tree", "-r", "--name-only", rev, "--", "docs/tasks"]) else {
        return Vec::new();
    };
    list.lines()
        .filter(|f| f.ends_with("/progress.md"))
        .filter_map(|f| {
            let id = f.strip_prefix("docs/tasks/")?.split('/').next()?.to_string();
            // 장부는 끝 줄바꿈까지 명령이 쓴 모양이어야 읽힌다 — 자르지 않은 출력을 쓴다.
            let shown = git::run(&repo.root, &["show", &format!("{rev}:{f}")]);
            let p = Progress::parse(&shown.stdout).ok().filter(|_| shown.ok())?;
            Some((TaskView { id, pending: Vec::new(), modules: task_modules(&p) }, p))
        })
        .collect()
}

/// `base..head`의 순서를 본다. 막는 까닭 줄(`[순서] …`)을 돌려준다 — 비면 통과.
///
/// # Errors
/// 그래프 · 커밋 목록을 읽지 못하면.
pub fn check(repo: &Repo, base: &str, head: &str) -> Result<Vec<String>, String> {
    let graph = Graph::load(repo)?;
    let commits = git::out(&repo.root, &["rev-list", "--reverse", "--no-merges", &format!("{base}..{head}")])?;
    let mut lines = Vec::new();
    for c in commits.lines().filter(|c| !c.is_empty()) {
        let files =
            git::out(&repo.root, &["diff-tree", "--no-commit-id", "-r", "--name-only", "--no-renames", "--root", c])
                .unwrap_or_default();
        let sources: Vec<&str> = files.lines().filter(|f| is_source(f)).collect();
        if sources.is_empty() {
            continue;
        }
        let mut tasks: Vec<TaskView> = tasks_at(repo, c).into_iter().map(|(t, _)| t).collect();
        tasks.extend(tasks_at(repo, &format!("{c}^")).into_iter().map(|(t, _)| t));
        let subject = git::out(&repo.root, &["log", "-1", "--format=%s", c]).unwrap_or_default();
        let short = c.get(..7).unwrap_or(c);
        let mut seen = BTreeSet::new();
        for f in sources {
            if let Some(b) = code_owner(&graph, &tasks, f)
                && seen.insert(b.rule)
            {
                lines.push(format!("[순서] {} — {short} {}: {} · 풀려면: {}", b.rule, subject.trim(), b.why, b.fix));
            }
        }
    }
    for (t, p) in tasks_at(repo, head) {
        for d in p.done.iter().filter(|d| !d.test.is_empty()) {
            if !git::run(&repo.root, &["cat-file", "-e", &format!("{head}:{}", d.test)]).ok() {
                lines.push(format!(
                    "[순서] progress-check — {} {} 의 검사 {} 가 push하는 커밋에 없다 · 풀려면: 시험 파일을 함께 커밋한다",
                    t.id, d.id, d.test
                ));
            }
        }
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::{check, is_source};
    use crate::core::project::DEFAULT_GRAPH as GRAPH_TOML;
    use crate::core::util::{self, TempDir};
    use crate::core::{Repo, git};
    use crate::flow::task::progress::{Done, from_work};

    const GRAPH: &str = "max_agents = 1\n\n[modules.store]\nneeds = []\n[modules.ai]\nneeds = []\n";

    fn commit(repo: &Repo, files: &[(&str, &str)], msg: &str) -> String {
        for (f, text) in files {
            util::write(&repo.path(f), text).unwrap();
        }
        let g = |a: &[&str]| git::run(&repo.root, a);
        assert!(g(&["add", "-A"]).ok());
        assert!(g(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", msg]).ok());
        g(&["rev-parse", "HEAD"]).stdout.trim().to_string()
    }

    fn rules(lines: &[String]) -> Vec<String> {
        lines.iter().map(|l| l.split_whitespace().nth(1).unwrap_or_default().to_string()).collect()
    }

    #[test]
    fn sources_only() {
        assert!(is_source("crates/store/src/lib.rs"));
        assert!(is_source("crates/server/web/src/main.ts"));
        assert!(!is_source("crates/store/Cargo.toml"));
        assert!(!is_source("crates/store/README.md"));
        assert!(!is_source("crates/server/web/dist/assets/a.js"));
    }

    #[test]
    fn push_uses_the_hook_judgment_per_commit() {
        let d = TempDir::new("pi-order-push").unwrap();
        let repo = Repo::at(d.path());
        assert!(git::run(&repo.root, &["init", "-q"]).ok());
        let base = commit(&repo, &[(GRAPH_TOML, GRAPH), ("README.md", "x")], "chore: 처음");
        commit(&repo, &[("crates/store/src/lib.rs", "fn a() {}")], "feat(store): 작업 없이");
        let lines = check(&repo, &base, "HEAD").unwrap();
        assert_eq!(rules(&lines), ["order-intake"], "{lines:?}");

        let mid = commit(&repo, &[("crates/store/Cargo.toml", "[package]")], "build(store): 의존만");
        assert_eq!(check(&repo, &format!("{mid}^"), &mid).unwrap(), Vec::<String>::new(), "소스가 아니면 보지 않는다");

        let work = from_work("저장", &[("store".into(), vec!["저장해요.".into()])]).render();
        let with_task = commit(
            &repo,
            &[("docs/tasks/2026-12-08-x/progress.md", &work), ("crates/store/src/lib.rs", "fn b() {}")],
            "feat(store): 작업과 함께",
        );
        assert_eq!(check(&repo, &mid, &with_task).unwrap(), Vec::<String>::new());
        commit(&repo, &[("crates/ai/src/lib.rs", "fn c() {}")], "feat(ai): 다른 모듈");
        assert_eq!(rules(&check(&repo, &with_task, "HEAD").unwrap()), ["order-scope"]);
    }

    #[test]
    fn done_item_needs_its_test_file() {
        let d = TempDir::new("pi-order-push").unwrap();
        let repo = Repo::at(d.path());
        assert!(git::run(&repo.root, &["init", "-q"]).ok());
        let base = commit(&repo, &[(GRAPH_TOML, GRAPH)], "chore: 처음");
        let mut p = from_work("저장", &[]);
        p.done.push(Done {
            id: "1-1".into(),
            text: "저장해요.".into(),
            module: "store".into(),
            test: "crates/store/tests/t.rs".into(),
        });
        commit(&repo, &[("docs/tasks/2026-12-08-x/progress.md", &p.render())], "docs(tasks): 진행");
        assert_eq!(rules(&check(&repo, &base, "HEAD").unwrap()), ["progress-check"]);
        commit(&repo, &[("crates/store/tests/t.rs", "#[test] fn t() {}")], "test(store): 시험");
        assert_eq!(check(&repo, &base, "HEAD").unwrap(), Vec::<String>::new());
    }
}
