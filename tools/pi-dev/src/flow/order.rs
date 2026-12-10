//! 순서 판정. 수정 전 훅이 부르는 함수 하나 — 파일 몇 개에서 만든 `Ctx`만 보고 git · cargo를 부르지 않는다.
//! 막을 때는 `[순서] <규칙> — 왜 · 풀려면: <명령>` 한 줄을 낸다. 판단이 필요한 것(요청 종류 · 사람의 동의)은 정하지 않는다.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use crate::model::Graph;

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
    /// 이 작업이 다루는 모듈(남은 일 · 끝낸 일 모두).
    pub modules: BTreeSet<String>,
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
    /// 지금 도는 에이전트 수(`.git/pi-dev/agents.json`).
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

/// 모듈 폴더 아래 경로의 모듈과 나머지 경로(모듈 폴더는 그래프가 감지해 들고 있다, 결정 40).
fn module_of<'a>(g: &Graph, p: &'a str) -> Option<(String, &'a str)> {
    g.split(p)
}

/// 진행 문서가 다루는 모듈(남은 일 · 끝낸 일).
#[must_use]
pub fn task_modules(p: &crate::flow::task::progress::Progress) -> BTreeSet<String> {
    p.groups.iter().map(|(_, m, _)| m.clone()).chain(p.done.iter().map(|d| d.module.clone())).collect()
}

/// 모듈 코드 `p`를 고칠 작업이 있는가 — 수정 전 훅과 push 관문(`order::push`)이 함께 쓴다(결정 22).
/// 모듈 밖 파일이면 `None`.
#[must_use]
pub fn code_owner(g: &Graph, tasks: &[TaskView], p: &str) -> Option<Block> {
    let (m, _) = module_of(g, p)?;
    if tasks.is_empty() {
        return Some(Block::new(
            "order-intake",
            format!("채운 작업이 없는데 {p} 를 고치려 한다 — 코드 변경은 작업 문서로 연다"),
            "cargo pi task new <YYYY-MM-DD-이름> --module <모듈> → 사람 동의 → cargo pi task fill <id>",
        ));
    }
    if tasks.iter().any(|t| t.modules.contains(&m)) {
        return None;
    }
    let ids: Vec<&str> = tasks.iter().map(|t| t.id.as_str()).collect();
    Some(Block::new(
        "order-scope",
        format!("{p} 는 {m} 모듈인데 채운 작업({})이 {m} 을 다루지 않는다", ids.join(", ")),
        format!("명세에 {m} 작업을 더한다: cargo pi task add --module {m} \"<할 일>\""),
    ))
}

/// 실행기 기록 자리를 루트 기준으로 쓴 이름(main 체크아웃). worktree의 기록은 훅이 이 이름으로 바꿔 넘긴다.
pub const STATE_REL: &str = ".git/pi-dev";

fn ledger(p: &str) -> bool {
    [crate::core::OLD_STATE, STATE_REL].iter().any(|d| p == *d || p.strip_prefix(d).is_some_and(|r| r.starts_with('/')))
}

/// 셸이 쓰는 곳이 실행기 기록인가(옛 `.pipeline` · `.git/pi-dev` · `.git/worktrees/<이름>/pi-dev`).
fn ledger_write(w: &str) -> bool {
    let w = w.replace('\\', "/");
    w.contains(crate::core::OLD_STATE) || (w.contains(".git/") && w.contains("/pi-dev"))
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
            "cargo pi task add · done · note · edit-note · remove-note (채우지 않은 틀은 cargo pi task drop <id>)",
        ));
    }
    if let Some((_, by)) = c.locked_files.iter().find(|(f, _)| f == p) {
        return Some(Block::new(
            "order-tests-locked",
            format!("{p} 는 {by} 이 잠근 시험이다(AGENTS 3)"),
            "시험이 틀렸으면 cargo pi task unlock <시험 파일> --why \"<까닭>\" 로 풀고 고친 뒤 task test 로 다시 잠근다",
        ));
    }
    let (m, tail) = module_of(&c.graph, p)?;
    if let Some(b) = code_owner(&c.graph, &c.tasks, p) {
        return Some(b);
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
                format!("{}/tests/ 에 시험을 쓰고 cargo pi task test {first} <시험 파일>", c.graph.dir(&m)),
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

/// 뒤의 명령을 그대로 돌리는 감싸는 명령(보안 검토: `timeout 60 git push` · `sh -c "git commit"` 같은 우회).
const WRAPPERS: [&str; 15] = [
    "env", "command", "exec", "nohup", "time", "sudo", "builtin", "xargs", "timeout", "nice", "eval", "watch", "sh",
    "bash", "ionice",
];

/// 앞에 붙는 환경 변수 · 감싸는 명령(과 그 옵션 · 숫자 인자)을 건너뛴 낱말들.
fn words(seg: &str) -> Vec<&str> {
    let all: Vec<&str> = seg
        .split_whitespace()
        .map(|w| w.trim_matches(['"', '\'', '(', ')', '{', '}']))
        .filter(|w| !w.is_empty())
        .collect();
    let mut i = 0;
    let mut wrapped = false;
    while let Some(w) = all.get(i) {
        let assign = w.contains('=') && !w.starts_with('-');
        let wrapper = WRAPPERS.contains(&base_name(w));
        // 감싸는 명령 뒤의 옵션(`-c` · `-n` · `-k`)과 시간 · 숫자 인자(`60` · `10s`)도 건너뛴다.
        let wrapper_arg = wrapped && (w.starts_with('-') || w.starts_with(|c: char| c.is_ascii_digit()));
        if !(assign || wrapper || wrapper_arg) {
            break;
        }
        wrapped |= wrapper;
        i += 1;
    }
    all[i..].to_vec()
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
        // PowerShell 도구로 쓰거나 지우는 것도 같이 막는다(명령 이름은 대소문자를 가리지 않는다).
        x if PS_WRITERS.contains(&x.to_ascii_lowercase().as_str()) => true,
        "sed" | "perl" => {
            w.iter().any(|x| x.starts_with("-i") || (x.starts_with('-') && x.contains('i') && first == "perl"))
        }
        "git" => git_sub(seg).is_some_and(|(s, _)| ["rm", "mv", "checkout", "restore", "clean"].contains(&s)),
        _ => false,
    };
    // sed · perl의 바꾸기 식(`s/…/…/` · `-e` 뒤 글)은 쓰는 파일이 아니다 — 식 속 낱말로 막지 않는다(정상 작업이 막히지 않게).
    let script = matches!(first, "sed" | "perl");
    writer
        && w.iter().enumerate().skip(1).any(|(i, x)| {
            let expr = script
                && (looks_like_expr(x)
                    || w.get(i - 1)
                        .is_some_and(|p| *p == "-e" || p.ends_with('e') && p.starts_with('-') && first == "perl"));
            !expr && hit(x)
        })
}

/// sed · perl 바꾸기 식 모양(`s/a/b/` · `s|a|b|` · `y/a/b/`, 따옴표째).
fn looks_like_expr(x: &str) -> bool {
    let x = x.trim_matches(['"', '\'']);
    let mut c = x.chars();
    matches!((c.next(), c.next()), (Some('s' | 'y'), Some(d)) if !d.is_alphanumeric() && d != '.' && d != '-' && d != '_' && d != '\\')
}

/// 파일을 쓰거나 지우는 PowerShell 명령과 별칭(소문자).
const PS_WRITERS: [&str; 26] = [
    "remove-item",
    "del",
    "erase",
    "ri",
    "rd",
    "move-item",
    "move",
    "mi",
    "copy-item",
    "copy",
    "cpi",
    "rename-item",
    "ren",
    "rni",
    "set-content",
    "sc",
    "add-content",
    "ac",
    "clear-content",
    "clc",
    "out-file",
    "new-item",
    "ni",
    "md",
    "mkdir",
    "set-itemproperty",
];

/// 셸 낱말 `w`가 루트 기준 경로 `file`을 가리키는가(`./`를 떼고, 절대 경로는 끝이 맞는지 본다).
fn same_file(w: &str, file: &str) -> bool {
    let w = w.trim_matches(['"', '\'']).replace('\\', "/");
    let w = w.strip_prefix("./").unwrap_or(&w);
    w == file || w.ends_with(&format!("/{file}"))
}

/// 하위 에이전트가 쓰면 안 되는 git: 커밋 · push, 별칭 정의(`-c alias.*`), 모르는 하위 명령.
/// 하위 명령 판정을 비껴가도 조각 글에 `git … commit|push`가 보이면 막는다(예비 검사). 다만 읽기만 하는
/// 하위 명령(`git log --grep commit` 같은 검색어)은 예비 검사에서 뺀다.
fn sub_git_blocked(cmd: &str) -> bool {
    segments(cmd).iter().any(|seg| {
        let parsed = git_sub(seg);
        let read_only = parsed.as_ref().is_some_and(|(s, _)| GIT_READ_ONLY.contains(s));
        if !read_only && WHOLE_GIT.as_ref().is_some_and(|r| r.is_match(seg)) {
            return true;
        }
        let Some((sub, _)) = parsed else { return false };
        let w = words(seg);
        let alias = w.windows(2).any(|p| matches!(p[0], "-c" | "--config-env") && p[1].starts_with("alias."))
            || w.iter().any(|x| x.starts_with("-calias.") || x.starts_with("--config-env=alias."));
        alias || sub == "commit" || sub == "push" || !GIT_KNOWN.contains(&sub)
    })
}

/// 읽기만 하는 git 하위 명령(인자에 `commit` · `push` 낱말이 있어도 된다).
const GIT_READ_ONLY: [&str; 8] = ["log", "show", "grep", "diff", "status", "blame", "shortlog", "rev-list"];

/// 조각에서 `git` 낱말 뒤 어딘가의 `commit` · `push` 낱말.
static WHOLE_GIT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?:^|[^A-Za-z0-9_.-])git(?:\.exe)?\b[^\n]*?\b(?:commit|push)\b").ok());

/// 하위 에이전트가 쓸 수 있는 git 하위 명령.
const GIT_KNOWN: [&str; 42] = [
    "status",
    "diff",
    "log",
    "show",
    "add",
    "rm",
    "mv",
    "restore",
    "checkout",
    "switch",
    "branch",
    "fetch",
    "pull",
    "merge",
    "rebase",
    "stash",
    "tag",
    "rev-parse",
    "ls-files",
    "grep",
    "blame",
    "config",
    "remote",
    "worktree",
    "reset",
    "cherry-pick",
    "revert",
    "describe",
    "shortlog",
    "cat-file",
    "diff-tree",
    "rev-list",
    "apply",
    "format-patch",
    "clean",
    "reflog",
    "show-ref",
    "for-each-ref",
    "check-ignore",
    "merge-base",
    "ls-tree",
    "init",
];

/// 넓히는 검사: `verify`에 `--full` · `--no-cache`가 있거나, `--affected`도 모듈 이름도 없다(인자 없는 verify = 전체).
fn wide_verify(seg: &str) -> bool {
    let w = words(seg);
    let Some(at) = w.iter().position(|x| *x == "verify") else { return false };
    let rest = &w[at + 1..];
    if rest.iter().any(|x| *x == "--full" || *x == "--no-cache") {
        return true;
    }
    let affected = rest.contains(&"--affected");
    // 모듈 이름 모양(소문자 · `-` · `_`)만 고른 것으로 본다 — `> out.txt` · `2>&1` 같은 셸 낱말은 아니다.
    let picks = rest.iter().any(|x| {
        !x.is_empty() && x.chars().all(|c| c.is_ascii_lowercase() || c == '-' || c == '_') && !x.starts_with('-')
    });
    !affected && !picks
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
    if c.sub && sub_git_blocked(cmd) {
        return Some(Block::new(
            "order-bypass",
            "하위 에이전트는 커밋 · push 하지 않는다 — 조정자만 한다(git 별칭 · 모르는 하위 명령도 막는다)",
            "일을 마치고 조정자에게 돌려준다",
        ));
    }
    for seg in segments(cmd) {
        if is_pi(seg) {
            // 보안 검토: 잠근 지문을 다시 쓰는 `--relock`은 사람만 쓴다.
            if seg.split_whitespace().any(|w| w == "--relock") {
                return Some(Block::new(
                    "order-relock",
                    "잠근 시험을 다시 잠그는 --relock 은 사람만 쓴다(AGENTS 3)",
                    "시험이 틀렸으면 cargo pi task unlock <시험 파일> --why \"<까닭>\" 로 풀고 고쳐 task test 로 다시 잠근다",
                ));
            }
            if wide_verify(seg) {
                return Some(Block::new(
                    "order-wide-verify",
                    "전체 검사(인자 없는 verify · --full · --no-cache)는 사람만 부른다(결정 27) — 에이전트는 바뀐 곳이 닿는 범위만 돈다",
                    "cargo pi verify --affected (모듈 하나만이면 cargo pi verify <모듈>)",
                ));
            }
            continue;
        }
        // 보안 검토: 셸로 잠긴 시험 파일을 쓰는 것(`sed -i` · `>` · `mv` …)도 고치기와 같이 막는다.
        if let Some((f, _)) = c.locked_files.iter().find(|(f, _)| writes_to(seg, &|w| same_file(w, f))) {
            return edit(c, f);
        }
        if writes_to(seg, &ledger_write) {
            return edit(c, &format!("{STATE_REL}/"));
        }
        // PowerShell 경로(`docs\tasks`)도 같은 경로로 본다.
        if writes_to(seg, &|w| {
            let w = w.replace('\\', "/");
            w.ends_with("progress.md") || w.contains("docs/tasks")
        }) {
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

pub mod push;
