//! 규칙마다 막는 경우 · 막지 않는 경우(P8b).

use std::collections::BTreeSet;

use super::{Act, Ctx, TaskView, judge};
use crate::model::Graph;

const GRAPH: &str = r#"
max_same_failure = 3
escalate_model_at = 2
max_review_rounds = 2
max_agents = 1
outside_graph = ["docs/research/**"]

[modules.store]
needs = []
[modules.ai]
needs = []

[nodes.R]
name = "r"
prompt = "p"
writes = ["docs/dev/modules/{module}.md"]
gate = "GR"
[nodes.N1]
name = "n1"
prompt = "p"
writes = ["{dir}/**", "Cargo.lock"]
gate = "G1"
[nodes.N2]
name = "n2"
prompt = "p"
writes = ["{dir}/src/**", "Cargo.lock"]
gate = "G2"
"#;

fn ctx() -> Ctx {
    let graph = Graph::parse(GRAPH).unwrap_or_else(|e| unreachable!("{e}"));
    let stages = graph.order.iter().map(|m| (m.clone(), "reviewed".to_string())).collect();
    Ctx { graph, stages, tasks: Vec::new(), tests_started: BTreeSet::new(), sub: false, agents: 0 }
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
    assert_eq!(rule(&c, &edit("docs/dev/pipeline.md")), None);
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
    assert_eq!(rule(&c, &edit(".pipeline/state.json")), Some("order-ledger"));
    assert_eq!(rule(&c, &bash("rm -rf .pipeline/cache")), Some("order-ledger"));
    assert_eq!(rule(&c, &bash("echo '{}' > .pipeline/state.json")), Some("order-ledger"));
    assert_eq!(rule(&c, &bash("cat .pipeline/state.json 2>&1 | head")), None, "읽기는 된다");
    assert_eq!(rule(&c, &bash("cargo pi cache clear")), None);
    assert_eq!(rule(&c, &bash("git tag -d red/store")), Some("order-ledger"));
    assert_eq!(rule(&c, &bash("git tag -f red/store HEAD")), Some("order-ledger"));
    assert_eq!(rule(&c, &bash("git tag -l 'red/*'")), None);
    assert_eq!(rule(&c, &bash("sed -i '' 's/a/b/' docs/tasks/x/progress.md")), Some("order-progress"));
    assert_eq!(rule(&c, &bash("printf x | tee docs/tasks/x/progress.md")), Some("order-progress"));
    assert_eq!(rule(&c, &bash("grep -n 남은 docs/tasks/x/progress.md")), None);
}

#[test]
fn tests_locked_after_g1() {
    let mut c = ctx();
    c.tasks.push(task(&[]));
    c.stages.insert("store".into(), "n2".into());
    assert_eq!(rule(&c, &edit("crates/store/tests/t.rs")), Some("order-tests-locked"));
    assert_eq!(rule(&c, &edit("crates/store/src/lib.rs")), None);
    c.stages.insert("store".into(), "reviewed".into());
    assert_eq!(rule(&c, &edit("crates/store/tests/t.rs")), None, "끝난 모듈은 새 작업이 시험을 쓴다");
}

#[test]
fn scope_follows_active_node_writes() {
    let mut c = ctx();
    c.stages.insert("store".into(), "n2".into());
    assert_eq!(rule(&c, &edit("crates/store/src/lib.rs")), None);
    assert_eq!(rule(&c, &edit("crates/ai/src/lib.rs")), Some("order-scope"));
    assert_eq!(rule(&c, &edit("docs/research/x.md")), None, "그래프 밖");
    assert_eq!(rule(&c, &edit("docs/tasks/2026-12-06-x/spec.md")), None, "작업 스펙");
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
}

#[test]
fn agents_one_at_a_time() {
    let mut c = ctx();
    assert_eq!(rule(&c, &Act::Agent), None);
    c.agents = 1;
    assert_eq!(rule(&c, &Act::Agent), Some("order-agents"));
}
