//! 규칙마다 막는 경우 · 막지 않는 경우.

use std::collections::BTreeSet;

use super::{Act, Ctx, TaskView, code_owner, git_sub, judge};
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
        modules: pending.iter().map(|(_, m, _)| (*m).to_string()).collect(),
    }
}

/// 남은 일 없이 모듈만 다루는 작업(할 일을 다 끝낸 작업).
fn task_on(modules: &[&str]) -> TaskView {
    TaskView { modules: modules.iter().map(|m| (*m).to_string()).collect(), ..task(&[]) }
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
    c2.tasks.push(task_on(&["store"]));
    assert_eq!(rule(&c2, &edit("crates/store/src/lib.rs")), None);
}

#[test]
fn scope_blocks_modules_no_task_covers() {
    let mut c = ctx();
    c.tasks.push(task_on(&["ai"]));
    assert_eq!(rule(&c, &edit("crates/store/src/lib.rs")), Some("order-scope"));
    assert_eq!(rule(&c, &edit("crates/ai/src/lib.rs")), None);
    // push 관문도 같은 함수로 본다.
    assert_eq!(code_owner(&c.graph, &c.tasks, "crates/store/src/lib.rs").map(|b| b.rule), Some("order-scope"));
    assert_eq!(code_owner(&c.graph, &[], "crates/ai/src/lib.rs").map(|b| b.rule), Some("order-intake"));
    assert_eq!(code_owner(&c.graph, &[], "tools/pi-dev/src/main.rs"), None);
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
    // 새 기록 자리(결정 40): main 체크아웃의 `.git/pi-dev` · worktree의 `.git/worktrees/<이름>/pi-dev`.
    assert_eq!(rule(&c, &edit(".git/pi-dev/tasks/x.json")), Some("order-ledger"));
    assert_eq!(rule(&c, &bash("rm -rf .git/pi-dev/cache")), Some("order-ledger"));
    assert_eq!(rule(&c, &bash("echo x > /r/main/.git/worktrees/w/pi-dev/tasks/x.json")), Some("order-ledger"));
    assert_eq!(rule(&c, &bash("echo x > tools/pi-dev/x.txt")), None, "실행기 폴더는 기록이 아니다");
    assert_eq!(rule(&c, &bash("cargo pi cache clear")), None);
    assert_eq!(rule(&c, &bash("sed -i '' 's/a/b/' docs/tasks/x/progress.md")), Some("order-progress"));
    assert_eq!(rule(&c, &bash("printf x | tee docs/tasks/x/progress.md")), Some("order-progress"));
    assert_eq!(rule(&c, &bash("grep -n 남은 docs/tasks/x/progress.md")), None);
    assert_eq!(rule(&c, &bash("git -C . rm -r --cached .pipeline")), Some("order-ledger"), "git 앞 옵션");
}

#[test]
fn locked_test_files_cannot_change() {
    let mut c = ctx();
    c.tasks.push(task_on(&["store"]));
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

/// 보안 검토: 셸로 잠긴 시험 파일을 쓰면 고치기와 같이 막고, 읽기는 막지 않는다.
#[test]
fn bash_writes_to_locked_tests_are_blocked() {
    let mut c = ctx();
    c.tasks.push(task(&[]));
    c.locked_files.insert(("crates/ai/tests/t.rs".into(), "2026-12-06-x 1-1".into()));
    for cmd in [
        "sed -i 's/a/b/' crates/ai/tests/t.rs",
        "echo x > crates/ai/tests/t.rs",
        "cat new.rs >> ./crates/ai/tests/t.rs",
        "mv tmp.rs crates/ai/tests/t.rs",
        "cp /r/repo/x.rs /r/repo/crates/ai/tests/t.rs",
        "timeout 10 tee crates/ai/tests/t.rs",
    ] {
        assert_eq!(rule(&c, &bash(cmd)), Some("order-tests-locked"), "{cmd}");
    }
    assert_eq!(rule(&c, &bash("cat crates/ai/tests/t.rs")), None);
    assert_eq!(rule(&c, &bash("grep -n x crates/ai/tests/t.rs")), None);
    assert_eq!(rule(&c, &bash("sed -i 's/a/b/' crates/ai/tests/other.rs")), None);
}

/// PowerShell 도구로 작업 문서 · 기록 · 잠긴 시험을 지우거나 써도 막고, `cargo pi task drop`은 둔다.
#[test]
fn powershell_writes_are_blocked_too() {
    let mut c = ctx();
    c.tasks.push(task(&[]));
    c.locked_files.insert(("crates/ai/tests/t.rs".into(), "2026-12-06-x 1-1".into()));
    for (cmd, want) in [
        ("Remove-Item -Recurse -Force docs\\tasks", "order-progress"),
        ("remove-item docs\\tasks\\2026-12-09-x\\spec.md", "order-progress"),
        ("del docs/tasks/2026-12-09-x", "order-progress"),
        ("Set-Content crates\\ai\\tests\\t.rs 'x'", "order-tests-locked"),
        ("Move-Item tmp.rs crates/ai/tests/t.rs", "order-tests-locked"),
        ("Remove-Item -Recurse .pipeline\\cache", "order-ledger"),
    ] {
        assert_eq!(rule(&c, &bash(cmd)), Some(want), "{cmd}");
    }
    assert_eq!(rule(&c, &bash("Get-Content docs\\tasks\\x\\spec.md")), None);
    // 바꾸기 식 속 낱말은 쓰는 파일이 아니다 — 다른 문서를 고치는 정상 작업을 막지 않는다.
    assert_eq!(rule(&c, &bash("perl -pi -e 's/docs\\tasks/docs\\\\tasks/g' docs/domain/decisions.md")), None);
    assert_eq!(rule(&c, &bash("sed -i 's|docs/tasks|x|' AGENTS.md")), None);
    // 고치는 파일이 작업 문서면 그대로 막는다.
    assert_eq!(rule(&c, &bash("sed -i 's/a/b/' docs/tasks/x/progress.md")), Some("order-progress"));
    assert_eq!(rule(&c, &bash("perl -pi -e 's/a/b/' docs\\tasks\\x\\progress.md")), Some("order-progress"));
    assert_eq!(rule(&c, &bash("cargo pi task drop 2026-12-09-x")), None);
}

/// 전체 검사는 사람만 부른다(결정 27): 에이전트의 인자 없는 verify · --full · --no-cache는 막고, 범위 검사는 둔다.
#[test]
fn agent_cannot_widen_verify() {
    let c = ctx();
    for cmd in [
        "cargo pi verify",
        "cargo pi verify --full",
        "cargo pi verify --affected --no-cache",
        "cargo pi verify > out.txt 2>&1",
        "cargo pi selftest; cargo pi verify --full > v.txt",
    ] {
        assert_eq!(rule(&c, &bash(cmd)), Some("order-wide-verify"), "{cmd}");
    }
    for cmd in [
        "cargo pi verify --affected",
        "cargo pi verify --affected --base origin/main > v.txt 2>&1",
        "cargo pi verify ai server",
        "cargo pi selftest",
        "cargo pi task check",
    ] {
        assert_eq!(rule(&c, &bash(cmd)), None, "{cmd}");
    }
}

/// 보안 검토: 다시 잠그는 `--relock`은 사람만 쓴다.
#[test]
fn relock_is_for_humans() {
    let c = ctx();
    assert_eq!(rule(&c, &bash("cargo pi task test 1-1 crates/ai/tests/t.rs --relock")), Some("order-relock"));
    assert_eq!(rule(&c, &bash("cargo pi task test 1-1 crates/ai/tests/t.rs --lock")), None);
}

/// 보안 검토: 하위 에이전트는 감싸는 명령 · 별칭 · 모르는 하위 명령으로도 커밋 · push 하지 못한다.
#[test]
fn sub_agent_git_bypasses_are_blocked() {
    let mut c = ctx();
    c.sub = true;
    for cmd in [
        "git commit -m x",
        "timeout 60 git push",
        "nice -n 5 git commit -am x",
        "xargs git push < list",
        "sh -c \"git commit -m x\"",
        "bash -c 'git -C . push'",
        "eval git push",
        "watch -n 1 git push",
        "git -c alias.ci=commit ci -m x",
        "git -calias.p=push p",
        "git ci -m x",
        "echo ok; FOO=1 git --no-pager push origin",
    ] {
        assert_eq!(rule(&c, &bash(cmd)), Some("order-bypass"), "{cmd}");
    }
    for cmd in ["git status", "git diff --stat", "git log --oneline -5", "cargo test -p pi-ai", "ls .github"] {
        assert_eq!(rule(&c, &bash(cmd)), None, "{cmd}");
    }
    c.sub = false;
    assert_eq!(rule(&c, &bash("timeout 60 git push")), None, "조정자는 막지 않는다");
}
