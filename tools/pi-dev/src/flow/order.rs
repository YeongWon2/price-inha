//! 순서 판정. 수정 전 훅이 부르는 함수 하나 — 파일 몇 개에서 만든 `Ctx`만 보고 git · cargo를 부르지 않는다.
//! 막을 때는 `[순서] <규칙> — 왜 · 풀려면: <명령>` 한 줄을 낸다. 판단이 필요한 것(요청 종류 · 사람의 동의)은 정하지 않는다.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use crate::model::{self, Graph};

/// 판정할 동작.
#[derive(Debug, Clone)]
pub enum Act {
    /// 파일 고치기(루트 기준 `/` 경로, `.` · `..`를 푼 것).
    Edit(String),
    /// 셸 명령.
    Bash(String),
    /// 새 에이전트(`Agent` · `Workflow` · `Task` 도구).
    Agent,
}

/// 채운 작업 하나.
#[derive(Debug, Clone, Default)]
pub struct TaskView {
    pub id: String,
    /// 남은 할 일: (번호, 모듈, 시험을 잠갔나).
    pub pending: Vec<(String, String, bool)>,
}

/// 판정에 쓰는 상태.
#[derive(Debug, Clone)]
pub struct Ctx {
    pub graph: Graph,
    pub tasks: Vec<TaskView>,
    /// 작업이 잠근 시험 파일(루트 기준 `/` 경로) → 잠근 작업 · 할 일.
    pub locked_files: BTreeSet<(String, String)>,
    /// 장부를 채운 뒤 시험 파일을 쓰기 시작한 모듈(뼈대 `todo!()`를 둘 수 있다).
    pub tests_started: BTreeSet<String>,
    /// 하위 에이전트 안의 호출인가(훅 입력의 `agent_id`).
    pub sub: bool,
    /// 지금 도는 에이전트 수(`.pipeline/agents.json`).
    pub agents: usize,
}

/// 막는 까닭.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub rule: &'static str,
    pub why: String,
    pub fix: String,
}

impl Block {
    fn new(rule: &'static str, why: impl Into<String>, fix: impl Into<String>) -> Self {
        Self { rule, why: why.into(), fix: fix.into() }
    }

    /// 거부 문구 한 줄.
    #[must_use]
    pub fn line(&self) -> String {
        format!("[순서] {} — {} · 풀려면: {}", self.rule, self.why, self.fix)
    }
}

/// 판정. 막을 것이 없으면 `None`.
#[must_use]
pub fn judge(c: &Ctx, act: &Act) -> Option<Block> {
    match act {
        Act::Edit(p) => edit(c, p),
        Act::Bash(cmd) => bash(c, cmd),
        Act::Agent => agent(c),
    }
}

/// `crates/<모듈>/…`의 모듈과 나머지 경로.
fn module_of<'a>(c: &Ctx, p: &'a str) -> Option<(String, &'a str)> {
    let rest = p.strip_prefix("crates/")?;
    let (dir, tail) = rest.split_once('/')?;
    let m = c.graph.order.iter().find(|m| model::module_dir(m) == format!("crates/{dir}"))?;
    Some((m.clone(), tail))
}

fn ledger(p: &str) -> bool {
    p == ".pipeline" || p.starts_with(".pipeline/")
}

fn progress_doc(p: &str) -> bool {
    p.strip_prefix("docs/tasks/").and_then(|r| r.split_once('/')).is_some_and(|(_, f)| f == "progress.md")
}

fn edit(c: &Ctx, p: &str) -> Option<Block> {
    if ledger(p) {
        return Some(Block::new(
            "order-ledger",
            format!("{p} 는 실행기의 기록이라 명령 밖에서 쓰지 않는다"),
            "cargo pi task … · cargo pi cache clear",
        ));
    }
    if progress_doc(p) {
        return Some(Block::new(
            "order-progress",
            "progress.md 는 명령으로만 쓴다",
            "cargo pi task add · done · note · edit-note · remove-note",
        ));
    }
    if let Some((_, by)) = c.locked_files.iter().find(|(f, _)| f == p) {
        return Some(Block::new(
            "order-tests-locked",
            format!("{p} 는 {by} 이 잠근 시험이다(AGENTS 3) — 시험이 틀렸으면 멈추고 사람에게 알린다"),
            "사람이 정하면 그 작업을 닫거나(cargo pi task close) 새 작업으로 시험을 바꾼다",
        ));
    }
    let (m, tail) = module_of(c, p)?;
    if c.tasks.is_empty() {
        return Some(Block::new(
            "order-intake",
            format!("채운 작업이 없는데 {p} 를 고치려 한다 — 코드 변경은 작업 문서로 연다"),
            "cargo pi task new <YYYY-MM-DD-이름> → 사람 동의 → cargo pi task fill <id>",
        ));
    }
    if tail.starts_with("src/") && !c.tests_started.contains(&m) {
        let open: Vec<&str> = c
            .tasks
            .iter()
            .flat_map(|t| &t.pending)
            .filter(|(_, pm, locked)| *pm == m && !locked)
            .map(|x| x.0.as_str())
            .collect();
        if let Some(first) = open.first() {
            return Some(Block::new(
                "order-test-first",
                format!("{m} 의 할 일 {} 의 시험이 아직 잠기지 않았다 — 시험 먼저", open.join(", ")),
                format!("crates/{m}/tests/ 에 시험을 쓰고 cargo pi task test {first} <시험 파일>"),
            ));
        }
    }
    None
}

static REDIRECT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r">>?\s*([^\s&|;<>]+)").ok());

/// 셸 명령을 `;` · `&&` · `||` · `|` · 줄바꿈으로 나눈 조각들.
fn segments(cmd: &str) -> Vec<&str> {
    cmd.split(['\n', ';', '|', '&']).map(str::trim).filter(|s| !s.is_empty()).collect()
}

/// 앞에 붙는 환경 변수 · 감싸는 명령을 건너뛴 낱말들.
fn words(seg: &str) -> Vec<&str> {
    seg.split_whitespace()
        .map(|w| w.trim_matches(['"', '\'', '(', ')', '{', '}']))
        .filter(|w| !w.is_empty())
        .skip_while(|w| {
            (w.contains('=') && !w.starts_with('-'))
                || matches!(*w, "env" | "command" | "exec" | "nohup" | "time" | "sudo" | "builtin")
        })
        .collect()
}

fn base_name(w: &str) -> &str {
    let b = w.rsplit(['/', '\\']).next().unwrap_or(w);
    b.strip_suffix(".exe").unwrap_or(b)
}

/// 값을 다음 낱말로 받는 git 전역 옵션.
const GIT_VALUE_OPTS: [&str; 7] =
    ["-C", "-c", "--git-dir", "--work-tree", "--namespace", "--super-prefix", "--config-env"];

/// 조각이 git이면 하위 명령과 그 뒤 낱말들. 앞의 전역 옵션(`-C 경로` · `-c 키=값` · `--git-dir=…` · `--no-pager` …)은 건너뛴다.
fn git_sub(seg: &str) -> Option<(&str, Vec<&str>)> {
    let w = words(seg);
    if base_name(w.first()?) != "git" {
        return None;
    }
    let mut i = 1;
    while let Some(x) = w.get(i) {
        if GIT_VALUE_OPTS.contains(x) {
            i += 2;
        } else if x.starts_with('-') {
            i += 1;
        } else {
            return Some((x, w[i + 1..].to_vec()));
        }
    }
    None
}

/// 이 조각이 `hit` 경로를 쓰거나 지우는가(읽기는 막지 않는다).
fn writes_to(seg: &str, hit: &dyn Fn(&str) -> bool) -> bool {
    if REDIRECT.as_ref().is_some_and(|r| r.captures_iter(seg).any(|c| hit(c[1].trim_matches(['"', '\''])))) {
        return true;
    }
    let w = words(seg);
    let Some(first) = w.first() else { return false };
    let first = base_name(first);
    let writer = match first {
        "rm" | "mv" | "cp" | "tee" | "truncate" | "dd" | "touch" | "install" | "rmdir" => true,
        "sed" | "perl" => {
            w.iter().any(|x| x.starts_with("-i") || (x.starts_with('-') && x.contains('i') && first == "perl"))
        }
        "git" => git_sub(seg).is_some_and(|(s, _)| ["rm", "mv", "checkout", "restore", "clean"].contains(&s)),
        _ => false,
    };
    writer && w.iter().skip(1).any(|x| hit(x))
}

/// `cargo pi …` · `pi-dev …` — 실행기 명령은 기록을 써도 된다.
fn is_pi(seg: &str) -> bool {
    let w = words(seg);
    matches!(w.as_slice(), ["cargo", "pi", ..]) || w.first().is_some_and(|x| base_name(x) == "pi-dev")
}

fn bash(c: &Ctx, cmd: &str) -> Option<Block> {
    if cmd.contains("--no-verify") {
        return Some(Block::new(
            "order-bypass",
            "--no-verify 로 관문을 건너뛰지 않는다",
            "그 옵션을 빼고 다시 — 관문이 막으면 그 까닭을 고친다",
        ));
    }
    if c.sub && segments(cmd).iter().any(|s| git_sub(s).is_some_and(|(x, _)| x == "commit" || x == "push")) {
        return Some(Block::new(
            "order-bypass",
            "하위 에이전트는 커밋 · push 하지 않는다 — 조정자만 한다",
            "일을 마치고 조정자에게 돌려준다",
        ));
    }
    for seg in segments(cmd) {
        if is_pi(seg) {
            continue;
        }
        if writes_to(seg, &|w| w.contains(".pipeline")) {
            return edit(c, ".pipeline/");
        }
        if writes_to(seg, &|w| w.ends_with("progress.md") || w.contains("docs/tasks")) {
            return edit(c, "docs/tasks/x/progress.md");
        }
    }
    None
}

fn agent(c: &Ctx) -> Option<Block> {
    let max = usize::try_from(c.graph.max_agents.max(1)).unwrap_or(1);
    (c.agents >= max).then(|| {
        Block::new(
            "order-agents",
            format!("에이전트가 이미 {}개 돈다(한도 max_agents = {max}, 차례로)", c.agents),
            "도는 에이전트가 끝나기를 기다리거나, 몇 번의 도구 호출로 되는 일은 직접 한다",
        )
    })
}

#[cfg(test)]
mod tests;
