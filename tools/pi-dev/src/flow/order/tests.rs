//! 규칙마다 막는 경우 · 막지 않는 경우.

use std::collections::BTreeSet;

use super::{Act, Ctx, TaskView, git_sub, judge};
use crate::model::Graph;

const GRAPH: &str = r"
max_agents = 1

[modules.store]
needs = []
[modules.ai]
needs = []
";

fn ctx() -> Ctx {
    let graph = Graph::parse(GRAPH).unwrap_or_else(|e| unreachable!("{e}"));
    Ctx {
        graph,
        tasks: Vec::new(),
        locked_files: BTreeSet::new(),
        tests_started: BTreeSet::new(),
        sub: false,
        agents: 0,
    }
}

fn task(pending: &[(&str, &str, bool)]) -> TaskView {
    TaskView {
        id: "2026-12-06-x".into(),
        pending: pending.iter().map(|(i, m, l)| ((*i).to_string(), (*m).to_string(), *l)).collect(),
    }
}

fn rule(c: &Ctx, a: &Act) -> Option<&'static str> {
    judge(c, a).map(|b| b.rule)
}

fn edit(p: &str) -> Act {
    Act::Edit(p.into())
}

fn bash(s: &str) -> Act {
    Act::Bash(s.into())
}

#[test]
fn intake_blocks_crates_without_task_but_not_docs_or_tools() {
    let c = ctx();
    assert_eq!(rule(&c, &edit("crates/store/src/lib.rs")), Some("order-intake"));
    assert_eq!(rule(&c, &edit("docs/domain/decisions.md")), None);
    assert_eq!(rule(&c, &edit("tools/pi-dev/src/main.rs")), None);
    assert_eq!(rule(&c, &edit("AGENTS.md")), None);
    let mut c2 = ctx();
    c2.tasks.push(task(&[]));
    assert_eq!(rule(&c2, &edit("crates/store/src/lib.rs")), None);
}

#[test]
fn test_first_until_tests_started_or_locked() {
    let mut c = ctx();
    c.tasks.push(task(&[("1-1", "store", false), ("1-2", "ai", true)]));
    let b = judge(&c, &edit("crates/store/src/lib.rs"));
    assert_eq!(b.as_ref().map(|b| b.rule), Some("order-test-first"));
    assert!(b.is_some_and(|b| b.line().contains("cargo pi task test 1-1")));
    assert_eq!(rule(&c, &edit("crates/store/tests/a.rs")), None, "시험은 먼저 쓸 수 있다");
    assert_eq!(rule(&c, &edit("crates/ai/src/lib.rs")), None, "잠근 할 일뿐인 모듈");
    c.tests_started.insert("store".into());
    assert_eq!(rule(&c, &edit("crates/store/src/lib.rs")), None, "시험을 쓴 뒤 뼈대는 된다");
}

#[test]
fn progress_and_ledger_only_by_command() {
    let c = ctx();
    assert_eq!(rule(&c, &edit("docs/tasks/2026-12-06-x/progress.md")), Some("order-progress"));
    assert_eq!(rule(&c, &edit("docs/tasks/2026-12-06-x/spec.md")), None);
    assert_eq!(rule(&c, &edit(".pipeline/tasks/x.json")), Some("order-ledger"));
    assert_eq!(rule(&c, &bash("rm -rf .pipeline/cache")), Some("order-ledger"));
    assert_eq!(rule(&c, &bash("echo '{}' > .pipeline/tasks/x.json")), Some("order-ledger"));
    assert_eq!(rule(&c, &bash("cat .pipeline/agents.json 2>&1 | head")), None, "읽기는 된다");
    assert_eq!(rule(&c, &bash("cargo pi cache clear")), None);
    assert_eq!(rule(&c, &bash("sed -i '' 's/a/b/' docs/tasks/x/progress.md")), Some("order-progress"));
    assert_eq!(rule(&c, &bash("printf x | tee docs/tasks/x/progress.md")), Some("order-progress"));
    assert_eq!(rule(&c, &bash("grep -n 남은 docs/tasks/x/progress.md")), None);
    assert_eq!(rule(&c, &bash("git -C . rm -r --cached .pipeline")), Some("order-ledger"), "git 앞 옵션");
}

#[test]
fn locked_test_files_cannot_change() {
    let mut c = ctx();
    c.tasks.push(task(&[]));
    c.locked_files.insert(("crates/store/tests/t.rs".into(), "2026-12-06-x 1-1".into()));
    let b = judge(&c, &edit("crates/store/tests/t.rs"));
    assert_eq!(b.as_ref().map(|b| b.rule), Some("order-tests-locked"));
    assert!(b.is_some_and(|b| b.line().contains("2026-12-06-x 1-1")));
    assert_eq!(rule(&c, &edit("crates/store/tests/new.rs")), None, "새 시험은 쓸 수 있다");
    assert_eq!(rule(&c, &edit("crates/store/src/lib.rs")), None);
}

#[test]
fn bypass_no_verify_and_sub_agent_commit() {
    let mut c = ctx();
    assert_eq!(rule(&c, &bash("git push --no-verify")), Some("order-bypass"));
    assert_eq!(rule(&c, &bash("git commit -m x")), None, "조정자는 커밋한다");
    c.sub = true;
    assert_eq!(rule(&c, &bash("git commit -qm x")), Some("order-bypass"));
    assert_eq!(rule(&c, &bash("cd a && git -c core.quotePath=false push")), Some("order-bypass"));
    assert_eq!(rule(&c, &bash("git log -1")), None);
    assert_eq!(rule(&c, &bash("git log --grep commit")), None, "하위 명령이 아닌 낱말");
}

/// 보안 검토: git 앞 전역 옵션으로 하위 명령 판정을 비껴가지 못한다.
#[test]
fn git_global_options_do_not_hide_the_subcommand() {
    let mut c = ctx();
    c.sub = true;
    for cmd in [
        "git -C . commit -m x",
        "git -C /tmp/r push origin main",
        "git --git-dir=.git --work-tree=. commit -m x",
        "git --git-dir .git commit -m x",
        "git --no-pager -c a=b -C . push",
        "GIT_DIR=.git git commit -m x",
        "env A=1 /usr/bin/git -C . commit",
        "(git -C . push)",
    ] {
        assert_eq!(rule(&c, &bash(cmd)), Some("order-bypass"), "{cmd}");
    }
    assert_eq!(git_sub("git -C dir status").map(|x| x.0), Some("status"));
    assert_eq!(git_sub("git --version"), None);
    assert_eq!(git_sub("legit commit"), None);
}

#[test]
fn agents_one_at_a_time() {
    let mut c = ctx();
    assert_eq!(rule(&c, &Act::Agent), None);
    c.agents = 1;
    assert_eq!(rule(&c, &Act::Agent), Some("order-agents"));
}
