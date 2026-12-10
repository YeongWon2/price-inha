//! Claude Code · Codex 훅 `pi-dev hook <사건>`. 저장소에 커밋한 `.claude/settings.json`과 `.codex/hooks.json`이
//! 빌드된 바이너리를 직접 부른다. 두 도구의 입력은 거의 같고 파일 고치기만 다르다: Claude Code는
//! `tool_input.file_path`, Codex는 `apply_patch` 패치 글(`tool_input.command`)에 고칠 파일들이 든다.
//! 파일 몇 개(`graph.toml` · 작업 장부 · `agents.json`)만 읽고 git · cargo를 부르지 않는다.
//! 거부만 내고(`permissionDecision: "deny"`) 허용은 내지 않는다. 판정이 안 서면(설정을 못 읽음) 막지 않는다 — 관문이 뒤에서 잡는다.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use serde_json::{Value, json};

use crate::core::{Repo, util};
use crate::flow::order::{self, Act, Ctx, TaskView};
use crate::flow::task::{self, TaskPaths};
use crate::model::Graph;

const USAGE: &str = "쓰는 법: pi-dev hook {session-start|prompt|pre-edit|pre-bash|pre-agent|agent-start|agent-stop} (훅 입력 JSON은 stdin)";
/// 끝 알림을 놓친 에이전트 기록은 이만큼 지나면 버린다(PD50).
const AGENT_TTL: i64 = 2 * 60 * 60;
/// 띄우기 전 기록(`pre-agent`)은 시작 알림이 오기까지만 산다 — 거부 · 실패로 시작하지 않은 것이 막힌 채 남지 않게.
const PENDING_TTL: i64 = 120;

/// 입구. 늘 0으로 끝난다(거부는 출력 JSON으로).
pub fn main(args: &[String]) -> i32 {
    let Some(event) = args.first() else {
        eprintln!("{USAGE}");
        return 2;
    };
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let v: Value = serde_json::from_str(&input).unwrap_or(Value::Null);
    let Some(root) = find_root(&v) else { return 0 };
    let repo = Repo::at(&root);
    match event.as_str() {
        "session-start" => session(&repo, false),
        "prompt" => session(&repo, true),
        "pre-edit" => pre_edit(&repo, &v),
        "pre-bash" => {
            let cmd = v.pointer("/tool_input/command").and_then(Value::as_str).unwrap_or_default();
            if let Some(c) = ctx(&repo, &v, None) {
                deny(&repo, order::judge(&c, &Act::Bash(cmd.to_string())));
            }
        }
        "pre-agent" => pre_agent(&repo, &v),
        "agent-start" | "agent-stop" => agent_event(&repo, &v, event == "agent-start"),
        _ => {
            eprintln!("{USAGE}");
            return 2;
        }
    }
    0
}

/// 저장소 루트: `CLAUDE_PROJECT_DIR` 또는 훅 입력의 `cwd`에서 위로 약속 파일(`workflow/project.toml`)이 있는 곳,
/// 없으면 `.git`이 있는 곳(결정 40).
fn find_root(v: &Value) -> Option<PathBuf> {
    let start = std::env::var("PI_ROOT")
        .ok()
        .or_else(|| std::env::var("CLAUDE_PROJECT_DIR").ok())
        .or_else(|| v.get("cwd").and_then(Value::as_str).map(str::to_string))?;
    let up = || Path::new(&start).ancestors();
    up().find(|d| d.join(crate::core::project::PROJECT_TOML).is_file())
        .or_else(|| up().find(|d| d.join(".git").exists()))
        .map(Path::to_path_buf)
}

fn tasks(repo: &Repo) -> Vec<(TaskView, Option<SystemTime>)> {
    task::active(repo)
        .into_iter()
        .map(|id| {
            let t = TaskPaths::new(repo, &id);
            let locked = task::locked_ids(&t);
            let progress = task::load_progress(&t).unwrap_or_default();
            let pending = progress
                .groups
                .iter()
                .flat_map(|(_, m, items)| items.iter().map(|it| (it.id.clone(), m.clone(), locked.contains(&it.id))))
                .collect();
            let at = std::fs::metadata(&t.progress).and_then(|m| m.modified()).ok();
            (TaskView { id, pending, modules: order::task_modules(&progress) }, at)
        })
        .collect()
}

/// 장부를 채운 뒤 `crates/<m>/tests/` 아래 파일을 고쳤는가.
fn tests_started(repo: &Repo, m: &str, since: Option<SystemTime>) -> bool {
    let Some(since) = since else { return false };
    let mut stack = vec![repo.path(&format!("{}/tests", repo.module_dir(m)))];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if e.metadata().and_then(|x| x.modified()).is_ok_and(|t| t > since) {
                return true;
            }
        }
    }
    false
}

fn ctx(repo: &Repo, v: &Value, module: Option<&str>) -> Option<Ctx> {
    let graph = Graph::load(repo).ok()?;
    let tv = tasks(repo);
    let since = tv.iter().filter_map(|(_, t)| *t).min();
    let mut started = BTreeSet::new();
    if let Some(m) = module.filter(|m| tests_started(repo, m, since)) {
        started.insert(m.to_string());
    }
    let sub = v.get("agent_id").and_then(Value::as_str).is_some_and(|s| !s.is_empty());
    let locked_files =
        task::locked_tests(repo).into_iter().map(|l| (l.file, format!("{} {}", l.task, l.item))).collect();
    Some(Ctx {
        graph,
        tasks: tv.into_iter().map(|(t, _)| t).collect(),
        locked_files,
        tests_started: started,
        sub,
        agents: 0,
    })
}

/// `.` · `..`를 글자로 푼 경로(디스크를 보지 않는다). 루트 위로 올라가는 `..`는 루트에서 멈춘다.
fn lexical(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// 루트 기준 `/` 경로(`.` · `..`를 푼 것). 저장소 밖이면 `None`.
/// 보안 검토: `crates/../.pipeline/x`처럼 `..`로 판정을 비껴가지 못하게 먼저 푼다.
pub(crate) fn rel_path(root: &Path, file: &str) -> Option<String> {
    let f = PathBuf::from(util::slash(file));
    let abs = lexical(&if f.is_relative() { root.join(&f) } else { f });
    let roots = [Some(lexical(root)), root.canonicalize().ok()];
    for r in roots.into_iter().flatten() {
        if let Ok(rest) = abs.strip_prefix(&r) {
            return Some(util::slash(&rest.to_string_lossy()));
        }
    }
    let canon = abs.parent().and_then(|d| d.canonicalize().ok())?.join(abs.file_name()?);
    let rc = root.canonicalize().ok()?;
    canon.strip_prefix(&rc).ok().map(|x| util::slash(&x.to_string_lossy()))
}

/// 실행기 기록 자리 아래 파일이면 장부 경로(`.git/pi-dev/…`). worktree에서는 그 자리가 작업 트리 밖이라
/// 루트 기준 경로로는 잡히지 않는다.
fn state_rel(repo: &Repo, file: &str) -> Option<String> {
    let dir = crate::core::state_dir(&repo.root);
    let rest = rel_path(&dir, file)?;
    Some(if rest.is_empty() { order::STATE_REL.to_string() } else { format!("{}/{rest}", order::STATE_REL) })
}

/// 고치려는 파일들: Claude Code는 경로 칸 하나, Codex `apply_patch`는 패치 글(`tool_input.command`)의 파일 머리들.
fn edited_files(input: &Value) -> Vec<String> {
    if let Some(file) =
        ["file_path", "notebook_path", "path"].iter().find_map(|k| input.get(*k).and_then(Value::as_str))
    {
        return vec![file.to_string()];
    }
    input.get("command").and_then(Value::as_str).map_or_default(patch_files)
}

/// Codex 패치 글(`*** Begin Patch` 형식)에서 더하기 · 고치기 · 지우기 · 옮길 곳의 파일 경로들.
fn patch_files(patch: &str) -> Vec<String> {
    const HEADS: [&str; 4] = ["*** Add File: ", "*** Update File: ", "*** Delete File: ", "*** Move to: "];
    patch
        .lines()
        .filter_map(|line| HEADS.iter().find_map(|h| line.trim_start().strip_prefix(h)))
        .map(|f| f.trim().to_string())
        .filter(|f| !f.is_empty())
        .collect()
}

fn pre_edit(repo: &Repo, v: &Value) {
    let input = v.get("tool_input").cloned().unwrap_or(Value::Null);
    for file in edited_files(&input) {
        let Some(rel) = state_rel(repo, &file).or_else(|| rel_path(&repo.root, &file)) else { continue };
        let module = repo.split_module(&rel).map(|(m, _)| m);
        let Some(c) = ctx(repo, v, module.as_deref()) else { return };
        if let Some(b) = order::judge(&c, &Act::Edit(rel)) {
            deny(repo, Some(b));
            return;
        }
    }
}

/// 거부 JSON을 낸다. 훅 바이너리가 소스보다 낡았으면 한 줄을 덧붙인다(PD36).
fn deny(repo: &Repo, b: Option<order::Block>) {
    let Some(b) = b else { return };
    let mut why = b.line();
    if stale(repo) {
        why.push_str(" (훅 바이너리가 소스보다 낡음 — `cargo pi --help`로 다시 빌드)");
    }
    let out = json!({"hookSpecificOutput": {
        "hookEventName": "PreToolUse",
        "permissionDecision": "deny",
        "permissionDecisionReason": why,
    }});
    println!("{out}");
}

fn stale(repo: &Repo) -> bool {
    let Some(exe) = std::env::current_exe().ok().and_then(|p| p.metadata().ok()).and_then(|m| m.modified().ok()) else {
        return false;
    };
    let mut stack = vec![repo.path(&crate::core::kit("src"))];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if e.metadata().and_then(|x| x.modified()).is_ok_and(|t| t > exe) {
                return true;
            }
        }
    }
    false
}

/// `.git/pi-dev/agents.json`: 도는 에이전트와 띄우기 직전 기록(유닉스 초).
#[derive(Default)]
struct Agents {
    running: BTreeMap<String, i64>,
    pending: BTreeMap<String, i64>,
}

impl Agents {
    fn load(repo: &Repo) -> Self {
        let v: Value =
            util::read(&repo.state("agents.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let map = |k: &str| -> BTreeMap<String, i64> {
            v.get(k)
                .and_then(Value::as_object)
                .map_or_default(|o| o.iter().filter_map(|(id, t)| Some((id.clone(), t.as_i64()?))).collect())
        };
        let now = util::now_unix();
        let mut a = Self { running: map("running"), pending: map("pending") };
        a.running.retain(|_, t| now - *t < AGENT_TTL);
        a.pending.retain(|_, t| now - *t < PENDING_TTL);
        a
    }

    fn save(&self, repo: &Repo) {
        let out = json!({"running": self.running, "pending": self.pending});
        let _ = util::write(&repo.state("agents.json"), &format!("{out}\n"));
    }

    fn count(&self) -> usize {
        self.running.len() + self.pending.len()
    }
}

fn agents_lock(repo: &Repo) -> Option<util::Lock> {
    util::Lock::acquire(&repo.state("agents.lock")).ok()
}

/// 새 에이전트: 도는 수가 한도면 막고, 아니면 띄우기 직전 기록을 남긴다(같은 메시지의 두 번째 호출도 센다).
fn pre_agent(repo: &Repo, v: &Value) {
    let Some(mut c) = ctx(repo, v, None) else { return };
    let _g = agents_lock(repo);
    let mut a = Agents::load(repo);
    c.agents = a.count();
    if let Some(b) = order::judge(&c, &Act::Agent) {
        deny(repo, Some(b));
        return;
    }
    let key =
        v.get("tool_use_id").and_then(Value::as_str).map_or_else(|| format!("p{}", util::now_unix()), str::to_string);
    a.pending.insert(key, util::now_unix());
    a.save(repo);
}

/// `SubagentStart` · `SubagentStop`: 에이전트 수를 맞춘다.
fn agent_event(repo: &Repo, v: &Value, start: bool) {
    let id = v.get("agent_id").and_then(Value::as_str).unwrap_or("?").to_string();
    let _g = agents_lock(repo);
    let mut a = Agents::load(repo);
    if start {
        if let Some(k) = a.pending.iter().min_by_key(|(_, t)| **t).map(|(k, _)| k.clone()) {
            a.pending.remove(&k);
        }
        a.running.insert(id, util::now_unix());
    } else {
        a.running.remove(&id);
    }
    a.save(repo);
}

/// SessionStart(3줄) · UserPromptSubmit(상태 한 줄 + 요청 종류 기준).
fn session(repo: &Repo, prompt: bool) {
    let tv: Vec<TaskView> = tasks(repo).into_iter().map(|(t, _)| t).collect();
    let work = if tv.is_empty() {
        "채운 작업 없음".to_string()
    } else {
        format!(
            "작업 {}",
            tv.iter().map(|t| format!("{}(남은 일 {})", t.id, t.pending.len())).collect::<Vec<_>>().join(", ")
        )
    };
    let next = tv.iter().flat_map(|t| &t.pending).find(|(_, _, l)| !l).map_or_else(
        || {
            if tv.is_empty() {
                "모듈 코드 변경은 `cargo pi task new <YYYY-MM-DD-이름> --module <모듈>`로 연다(사람 동의 뒤 `task fill`) — 모듈 밖(실행기 · 루트 설정)은 작업 문서 없이, 잘못 연 틀은 `cargo pi task drop <id>`".to_string()
            } else {
                "남은 일의 시험이 모두 잠겼다 — 구현 뒤 `cargo pi task done <번호>`, 다 끝나면 `cargo pi verify --affected`"
                    .to_string()
            }
        },
        |(id, m, _)| format!("{id} ({m}) 시험 먼저 — `cargo pi task test {id} <시험 파일>`"),
    );
    println!("{} 실행기: {work}", repo.project().name);
    if prompt {
        println!("요청 종류: 조사 · 질문이면 작업을 열지 않고 근거를 붙여 답한다. 다음: {next}");
    } else {
        println!("다음: {next}");
        let a = Agents::load(repo);
        let max = Graph::load(repo).map_or(1, |g| g.max_agents);
        println!("에이전트: {}개 도는 중(한도 {max}, 차례로 — 작은 일은 직접 한다)", a.count());
    }
}

#[cfg(test)]
mod tests {
    use super::{edited_files, rel_path};
    use serde_json::json;
    use std::path::Path;

    /// Claude Code의 경로 칸과 Codex `apply_patch`의 패치 글에서 고치려는 파일을 모두 찾는다.
    #[test]
    fn edited_files_from_claude_and_codex() {
        assert_eq!(edited_files(&json!({"file_path": "crates/a/src/lib.rs"})), ["crates/a/src/lib.rs"]);
        let patch = "*** Begin Patch\n*** Update File: crates/a/src/lib.rs\n@@\n-x\n+y\n\
                     *** Add File: crates/a/tests/t.rs\n+fn t() {}\n*** Delete File: docs/old.md\n\
                     *** Update File: crates/b/src/x.rs\n*** Move to: crates/b/src/y.rs\n*** End Patch\n";
        assert_eq!(
            edited_files(&json!({"command": patch})),
            ["crates/a/src/lib.rs", "crates/a/tests/t.rs", "docs/old.md", "crates/b/src/x.rs", "crates/b/src/y.rs"]
        );
        assert_eq!(edited_files(&json!({"command": "ls"})), [] as [std::string::String; 0]);
    }

    #[test]
    fn rel_path_inside_and_outside() {
        let root = Path::new("/r/repo");
        assert_eq!(rel_path(root, "/r/repo/crates/store/src/lib.rs").as_deref(), Some("crates/store/src/lib.rs"));
        assert_eq!(rel_path(root, "crates/a.rs").as_deref(), Some("crates/a.rs"));
        assert_eq!(rel_path(root, "./crates/a.rs").as_deref(), Some("crates/a.rs"));
        assert_eq!(rel_path(root, "/other/x.rs"), None);
    }

    /// 보안 검토: `..`로 기록 · 잠근 시험 판정을 비껴가지 못한다.
    #[test]
    fn rel_path_resolves_dot_dot_before_judging() {
        let root = Path::new("/r/repo");
        assert_eq!(rel_path(root, "crates/../.pipeline/tasks/x.json").as_deref(), Some(".pipeline/tasks/x.json"));
        assert_eq!(rel_path(root, "/r/repo/crates/x/../../.pipeline/a").as_deref(), Some(".pipeline/a"));
        assert_eq!(rel_path(root, "crates/store/src/../tests/t.rs").as_deref(), Some("crates/store/tests/t.rs"));
        assert_eq!(
            rel_path(root, "/r/repo/../repo/docs/tasks/a/progress.md").as_deref(),
            Some("docs/tasks/a/progress.md")
        );
        assert_eq!(rel_path(root, "../outside.rs"), None, "루트 밖");
        assert_eq!(rel_path(root, "/r/repo-other/x.rs"), None, "이름만 비슷한 옆 폴더");
    }
}
