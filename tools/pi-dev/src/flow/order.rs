//! 순서 판정(PD33 · PD34). 수정 전 훅이 부르는 함수 하나 — 파일 몇 개에서 만든 `Ctx`만 보고 git · cargo를 부르지 않는다(PD37).
//! 막을 때는 `[순서] <규칙> — 왜 · 풀려면: <명령>` 한 줄을 낸다. 판단이 필요한 것(요청 종류 · 사람의 동의)은 정하지 않는다.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;

use crate::core::util;
use crate::model::{self, Graph};

/// 그래프 노드가 진행 중인 단계(그 노드의 `writes`만 고칠 수 있다).
const ACTIVE: [&str; 3] = ["r", "n1", "n2"];
/// G1 뒤 — 시험이 잠긴 단계(AGENTS 3).
const TESTS_LOCKED: [&str; 4] = ["locked", "n2", "green", "n3"];

/// 판정할 동작.
#[derive(Debug, Clone)]
pub enum Act {
    /// 파일 고치기(루트 기준 `/` 경로).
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
    /// 모듈 → 그래프 단계(`state.json`).
    pub stages: BTreeMap<String, String>,
    pub tasks: Vec<TaskView>,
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

fn stage<'a>(c: &'a Ctx, m: &str) -> &'a str {
    c.stages.get(m).map_or("todo", String::as_str)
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
            "cargo pi pipeline … · cargo pi task … · cargo pi cache clear",
        ));
    }
    if progress_doc(p) {
        return Some(Block::new(
            "order-progress",
            "progress.md 는 명령으로만 쓴다(PD42)",
            "cargo pi task add · done · note · edit-note · remove-note",
        ));
    }
    let owner = module_of(c, p);
    if let Some((m, tail)) = &owner
        && tail.starts_with("tests/")
        && TESTS_LOCKED.contains(&stage(c, m))
    {
        return Some(Block::new(
            "order-tests-locked",
            format!("{m} 의 시험은 G1 뒤 잠겼다(AGENTS 3) — 시험이 틀렸으면 멈추고 사람에게 알린다"),
            format!("사람이 정하면 cargo pi pipeline reopen {m} \"<까닭>\""),
        ));
    }
    if let Some(b) = scope(c, p) {
        return Some(b);
    }
    let (m, tail) = owner?;
    let graph_active = c.stages.values().any(|s| ACTIVE.contains(&s.as_str()));
    if c.tasks.is_empty() && !graph_active {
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

/// 진행 중인 그래프 노드가 있으면 그 노드들의 `writes`(+ 그래프 밖 · 작업 문서) 밖은 막는다.
fn scope(c: &Ctx, p: &str) -> Option<Block> {
    let mut globs: Vec<String> = Vec::new();
    let mut nodes = Vec::new();
    for m in &c.graph.order {
        let st = stage(c, m);
        if !ACTIVE.contains(&st) {
            continue;
        }
        let node = st.to_uppercase();
        if let Some(n) = c.graph.nodes.get(&node) {
            let dir = model::module_dir(m);
            globs.extend(
                n.writes.iter().map(|w| w.replace("{dir}", &dir).replace("{module}", m).replace("{task}", "*")),
            );
        }
        nodes.push(format!("{node} {m}"));
    }
    if nodes.is_empty() {
        return None;
    }
    globs.extend(c.graph.outside_graph.iter().cloned());
    globs.push("docs/tasks/*/spec.md".into());
    if globs.iter().any(|g| util::fnmatch(g, p)) {
        return None;
    }
    Some(Block::new(
        "order-scope",
        format!("{p} 는 진행 중인 노드({})가 맡은 곳이 아니다", nodes.join(", ")),
        "그 노드의 writes 안에서만 고치거나, 노드를 끝낸 뒤(cargo pi pipeline gate …) 고친다",
    ))
}

static GIT_COMMIT_PUSH: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(^|[\s;&|(])git(\s+-c\s+\S+)*\s+(commit|push)\b").ok());
static RED_TAG: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(^|[\s;&|(])git(\s+-c\s+\S+)*\s+(tag\b[^;&|]*\bred/|update-ref\b[^;&|]*refs/tags/red/)").ok()
});
static TAG_LIST: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\btag\s+(-l|--list)\b").ok());
static REDIRECT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r">>?\s*([^\s&|;<>]+)").ok());

fn rx(r: &LazyLock<Option<Regex>>) -> Option<&Regex> {
    r.as_ref()
}

/// 셸 명령을 `;` · `&&` · `||` · `|` · 줄바꿈으로 나눈 조각들.
fn segments(cmd: &str) -> Vec<&str> {
    cmd.split(['\n', ';', '|', '&']).map(str::trim).filter(|s| !s.is_empty()).collect()
}

/// 이 조각이 `hit` 경로를 쓰거나 지우는가(읽기는 막지 않는다).
fn writes_to(seg: &str, hit: &dyn Fn(&str) -> bool) -> bool {
    if rx(&REDIRECT).is_some_and(|r| r.captures_iter(seg).any(|c| hit(c[1].trim_matches(['"', '\''])))) {
        return true;
    }
    let words: Vec<&str> = seg.split_whitespace().skip_while(|w| w.contains('=') && !w.starts_with('-')).collect();
    let Some(first) = words.first() else { return false };
    let first = first.rsplit('/').next().unwrap_or(first);
    let writer = match first {
        "rm" | "mv" | "cp" | "tee" | "truncate" | "dd" | "touch" | "install" | "rmdir" => true,
        "sed" | "perl" => {
            words.iter().any(|w| w.starts_with("-i") || (w.starts_with('-') && w.contains('i') && first == "perl"))
        }
        "git" => words.iter().any(|w| ["rm", "mv", "checkout", "restore", "clean"].contains(w)),
        _ => false,
    };
    writer && words.iter().skip(1).any(|w| hit(w.trim_matches(['"', '\''])))
}

/// `cargo pi …` · `pi-dev …` — 실행기 명령은 기록을 써도 된다.
fn is_pi(seg: &str) -> bool {
    let w: Vec<&str> = seg.split_whitespace().collect();
    matches!(w.as_slice(), ["cargo", "pi", ..])
        || w.first().is_some_and(|x| x.ends_with("pi-dev") || x.ends_with("pi-dev.exe"))
}

fn bash(c: &Ctx, cmd: &str) -> Option<Block> {
    if cmd.contains("--no-verify") {
        return Some(Block::new(
            "order-bypass",
            "--no-verify 로 관문을 건너뛰지 않는다",
            "그 옵션을 빼고 다시 — 관문이 막으면 그 까닭을 고친다",
        ));
    }
    if c.sub && rx(&GIT_COMMIT_PUSH).is_some_and(|r| r.is_match(cmd)) {
        return Some(Block::new(
            "order-bypass",
            "하위 에이전트는 커밋 · push 하지 않는다 — 실행기 · 조정자만 한다(pipeline.md 3장)",
            "일을 마치고 조정자에게 돌려준다(관문이 통과하면 실행기가 커밋한다)",
        ));
    }
    if rx(&RED_TAG).is_some_and(|r| r.is_match(cmd)) && !rx(&TAG_LIST).is_some_and(|r| r.is_match(cmd)) {
        return Some(Block::new(
            "order-ledger",
            "red/* 태그는 실행기가 옮긴다",
            "cargo pi pipeline lock <모듈> · reopen <모듈> \"<까닭>\"",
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
            format!("에이전트가 이미 {}개 돈다(한도 max_agents = {max}, 차례로 — PD50)", c.agents),
            "도는 에이전트가 끝나기를 기다리거나, 몇 번의 도구 호출로 되는 일은 직접 한다",
        )
    })
}

#[cfg(test)]
mod tests;
