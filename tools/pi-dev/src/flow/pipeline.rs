//! 그래프 실행기(옛 `scripts/pipeline.py`). `docs/dev/graph.toml`을 읽어 순서 · 권한 · 반복 한도를 지키게 한다.
//! 상태는 `.pipeline/state.json`(형식 그대로, PD21). 명령 전체를 `.pipeline/lock`으로 감싸 한 번에 하나만 돈다.

mod gate;
mod reconcile;
mod tidy;

use serde_json::{Map, Value, json};

use crate::core::args::Args;
use crate::core::proc::{Cmd, Output};
use crate::core::{Repo, git, util};
use crate::model::Graph;

const USAGE: &str = "cargo pi pipeline status                 모듈마다 지금 어느 단계인가
cargo pi pipeline next                   지금 시작할 수 있는 노드 (여러 개면 병렬)
cargo pi pipeline prompt <노드> <모듈>   그 노드에 줄 프롬프트 (고정 틀 + 지시서)
cargo pi pipeline start <노드> <모듈> [--lock]   노드 시작 (앞 단계가 안 끝났으면 거부). N1 --lock: 동작 잠금 모드
cargo pi pipeline gate <GR|G1|G2> <모듈>  기계 검사를 돌리고 결과를 기록 (같은 실패 2번이면 모델 승급, 3번이면 사람에게)
cargo pi pipeline lock <모듈>            G1 통과 뒤 테스트를 커밋하고 red/<모듈> 태그로 잠근다
cargo pi pipeline review <모듈> <통과|되돌림> [메모]   AI 검토 판정 기록
cargo pi pipeline scope                  진행 중인 노드가 맡지 않은 곳을 고쳤는지
cargo pi pipeline resume <모듈>          사람에게 넘어간 모듈을 사람이 다시 연다
cargo pi pipeline reopen <모듈> [--lock] <이유>   조정자가 다시 연다. R(대조)부터 돈다. --lock: 동작 잠금 모드
cargo pi pipeline amend <모듈> <이유>    뜻이 안 바뀌는 테스트 결함(이름 · 모양)을 조정자가 바로잡고 다시 잠근다
cargo pi pipeline gate-batch <GR|G1|G2> <모듈…>   여러 모듈의 관문을 한 번에(빌드 · 검사는 한 번, 결과는 모듈마다)
cargo pi pipeline tidy [--all] [--dry-run] [<모듈…>]   끝난 차수의 지시서 절을 한 줄로 줄이고 끝난 문서를 정리한다
cargo pi pipeline flaky                  흔들린 시험(혼자 다시 돌려 통과한 것) 횟수 — 고칠 후보
cargo pi pipeline cache clear            검사 캐시(.pipeline/cache)를 지운다

상태는 .pipeline/state.json 에 둔다.";

/// 실행기가 만드는 커밋 끝에 붙는 줄. 바꿀 때는 이 한 곳만 고친다.
pub const COAUTHOR: &str = "\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>";
/// 단계 순서: 할 일 → (다시 연 모듈만: R 대조 중 → 대조 확인됨) → N1 중 → red 확인됨 → 잠김 → N2 중 → green → N3 중 → 검토 통과
const ORDER: [&str; 10] = ["todo", "r", "r_ok", "n1", "red_ok", "locked", "n2", "green", "n3", "reviewed"];
const BUSY: [&str; 6] = ["r", "r_ok", "n1", "red_ok", "locked", "n2"];

/// 멈춤: (종료 코드, 표준 오류에 쓸 글). 옛 `sys.exit("…")`처럼 코드는 1.
pub type Done = Result<(), (i32, String)>;

pub fn no<T>(msg: impl Into<String>) -> Result<T, (i32, String)> {
    Err((1, msg.into()))
}

#[must_use]
pub fn label(stage: &str) -> &'static str {
    match stage {
        "todo" => "할 일",
        "r" => "R 대조 중",
        "r_ok" => "대조 확인됨",
        "n1" => "N1 테스트 작성 중",
        "red_ok" => "red 확인됨 (잠그기 전)",
        "locked" => "테스트 잠김",
        "n2" => "N2 구현 중",
        "green" => "green (기계 검사 통과)",
        "n3" => "N3 AI 검토 중",
        "reviewed" => "검토 통과",
        "escalated" => "사람에게 넘김",
        _ => "?",
    }
}

/// 실행기 상태: 저장소 · 그래프 · `state.json`.
pub struct St<'a> {
    pub repo: &'a Repo,
    pub g: Graph,
    pub st: Map<String, Value>,
}

impl St<'_> {
    /// 모듈 상태(없으면 기본값으로 만든다). 그래프에 없는 모듈이면 멈춘다.
    pub fn m(&mut self, m: &str) -> Result<&mut Map<String, Value>, (i32, String)> {
        if !self.g.modules.contains_key(m) {
            return no(format!("모르는 모듈: {m} (있는 것: {})", self.g.order.join(", ")));
        }
        let e = self
            .st
            .entry(m.to_string())
            .or_insert_with(|| json!({"stage": "todo", "fails": 0, "last_fail": "", "rounds": 0, "log": []}));
        if !e.is_object() {
            *e = json!({"stage": "todo", "fails": 0, "last_fail": "", "rounds": 0, "log": []});
        }
        e.as_object_mut().map_or_else(|| no("상태가 깨졌다"), Ok)
    }

    /// 읽기만(없으면 빈 것).
    #[must_use]
    pub fn get(&self, m: &str) -> Map<String, Value> {
        self.st.get(m).and_then(Value::as_object).cloned().unwrap_or_default()
    }

    #[must_use]
    pub fn stage(&self, m: &str) -> String {
        s(&self.get(m), "stage")
    }

    #[must_use]
    pub fn at_least(&self, m: &str, stage: &str) -> bool {
        let cur = self.stage(m);
        match (ORDER.iter().position(|x| *x == cur), ORDER.iter().position(|x| *x == stage)) {
            (Some(a), Some(b)) => a >= b,
            _ => false,
        }
    }

    pub fn save(&self) -> Done {
        let text = serde_json::to_string_pretty(&Value::Object(self.st.clone())).map_err(|e| (1, e.to_string()))?;
        util::write(&self.repo.state("state.json"), &text).map_err(|e| (1, e))
    }

    #[must_use]
    pub fn git(&self, args: &[&str]) -> Output {
        Cmd::new("git").cwd(&self.repo.root).args(args.iter().copied()).run_merged()
    }

    #[must_use]
    pub fn head(&self) -> String {
        git::out(&self.repo.root, &["rev-parse", "HEAD"]).unwrap_or_default()
    }

    /// 다른 노드가 작업 중인 모듈(시험이 아직 red일 수 있다). G2의 영향 범위에서 뺀다.
    #[must_use]
    pub fn busy(&self, exclude: &[String]) -> Vec<String> {
        self.g
            .order
            .iter()
            .filter(|m| !exclude.contains(m))
            .filter(|m| {
                let d = self.get(m);
                let st = s(&d, "stage");
                BUSY.contains(&st.as_str()) || (st == "todo" && b(&d, "reconcile"))
            })
            .cloned()
            .collect()
    }

    /// 그 노드가 고칠 수 있는 곳.
    #[must_use]
    pub fn allowed(&self, node: &str, m: &str) -> Vec<String> {
        let dir = format!("crates/{m}");
        self.g.nodes.get(node).map_or_else(Vec::new, |n| {
            n.writes.iter().map(|w| w.replace("{dir}", &dir).replace("{module}", m)).collect()
        })
    }

    /// 진행 중인 노드가 맡지 않은 곳을 고친 파일.
    #[must_use]
    pub fn scope_problems(&self) -> Vec<String> {
        let mut globs: Vec<String> = Vec::new();
        for m in &self.g.order {
            let st = self.stage(m);
            if ["r", "n1", "n2"].contains(&st.as_str()) {
                globs.extend(self.allowed(&st.to_uppercase(), m));
            }
        }
        globs.extend(self.g.outside_graph.iter().cloned());
        let o = git::run(&self.repo.root, &["status", "--porcelain", "--untracked-files=all"]);
        o.stdout
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let f = l.get(3..).unwrap_or_default();
                f.rsplit(" -> ").next().unwrap_or(f).trim_matches('"').to_string()
            })
            .filter(|f| !globs.iter().any(|g| util::fnmatch(g, f)))
            .collect()
    }

    /// 지금 시작할 수 있는 (노드, 모듈).
    #[must_use]
    pub fn runnable(&self) -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        for m in &self.g.order {
            let d = self.get(m);
            let needs = self.g.modules.get(m).map(|x| x.needs.clone()).unwrap_or_default();
            match s(&d, "stage").as_str() {
                "todo" if needs.iter().all(|n| self.at_least(n, "green")) => {
                    out.push((if b(&d, "reconcile") { "R" } else { "N1" }, m.clone()));
                }
                "r_ok" => out.push(("N1", m.clone())),
                "locked" => out.push(("N2", m.clone())),
                "green" => out.push(("N3", m.clone())),
                _ => {}
            }
        }
        out
    }
}

/// 상태 칸 읽기.
#[must_use]
pub fn s(d: &Map<String, Value>, k: &str) -> String {
    d.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}

#[must_use]
pub fn n(d: &Map<String, Value>, k: &str) -> i64 {
    d.get(k).and_then(Value::as_i64).unwrap_or(0)
}

#[must_use]
pub fn b(d: &Map<String, Value>, k: &str) -> bool {
    d.get(k).and_then(Value::as_bool).unwrap_or(false)
}

pub fn log(d: &mut Map<String, Value>, line: String) {
    match d.get_mut("log").and_then(Value::as_array_mut) {
        Some(a) => a.push(Value::String(line)),
        None => {
            d.insert("log".into(), json!([line]));
        }
    }
}

/// `cargo pi pipeline …`.
pub fn run(repo: &Repo, a: Args) -> i32 {
    let mut v = a.raw();
    if v.is_empty() {
        eprintln!("{USAGE}");
        return 1;
    }
    let cmd = v.remove(0);
    let known = [
        "status",
        "next",
        "prompt",
        "start",
        "gate",
        "lock",
        "review",
        "scope",
        "resume",
        "reopen",
        "amend",
        "gate-batch",
        "tidy",
        "flaky",
        "cache",
    ];
    if !known.contains(&cmd.as_str()) {
        eprintln!("{USAGE}");
        return 1;
    }
    // 병렬로 불러도 상태가 어긋나지 않게 한 번에 하나만 돈다. 잠근 뒤에 상태를 읽는다.
    let _lock = match util::Lock::acquire(&repo.state("lock")) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let g = match Graph::load(repo) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let st = util::read(&repo.state("state.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let mut p = St { repo, g, st };
    for m in p.g.order.clone() {
        let _ = p.m(&m);
    }
    match dispatch(&mut p, &cmd, &v) {
        Ok(()) => 0,
        Err((code, msg)) => {
            if !msg.is_empty() {
                eprintln!("{msg}");
            }
            code
        }
    }
}

fn arg(v: &[String], i: usize) -> Result<&str, (i32, String)> {
    v.get(i).map(String::as_str).map_or_else(|| no(USAGE), Ok)
}

fn dispatch(p: &mut St<'_>, cmd: &str, v: &[String]) -> Done {
    match cmd {
        "status" => {
            status(p);
            Ok(())
        }
        "next" => {
            for (node, m) in p.runnable() {
                println!("{node} {m}");
            }
            Ok(())
        }
        "prompt" => prompt(p, arg(v, 0)?, arg(v, 1)?),
        "start" => start(p, arg(v, 0)?, arg(v, 1)?, v[2..].iter().any(|x| x == "--lock")),
        "gate" => gate::cmd_gate(p, arg(v, 0)?, arg(v, 1)?),
        "gate-batch" => gate::batch(p, v),
        "lock" => gate::lock(p, arg(v, 0)?),
        "review" => gate::review(p, arg(v, 0)?, arg(v, 1)?, &v[2..].join(" ")),
        "scope" => scope(p),
        "resume" => resume(p, arg(v, 0)?),
        "reopen" => gate::reopen(p, arg(v, 0)?, &v[1..]),
        "amend" => gate::amend(p, arg(v, 0)?, &v[1..]),
        "tidy" => tidy::cmd(p, v),
        "flaky" => {
            flaky(p);
            Ok(())
        }
        _ => cache(p, v),
    }
}

fn status(p: &mut St<'_>) {
    for m in &p.g.order {
        let d = p.get(m);
        let st = s(&d, "stage");
        let mut extra = String::new();
        if n(&d, "fails") != 0 {
            extra.push_str(&[" · 같은 실패 ", &n(&d, "fails").to_string(), "번"].concat());
        }
        if n(&d, "rounds") != 0 {
            extra.push_str(&[" · 검토 되돌림 ", &n(&d, "rounds").to_string(), "번"].concat());
        }
        if s(&d, "mode") == "lock" && st != "reviewed" {
            extra += " · 동작 잠금";
        }
        if b(&d, "escalate_model") {
            extra += " · 모델 승급";
        }
        if b(&d, "reconcile") && st == "todo" {
            extra += " · 대조 먼저";
        }
        let needs = p.g.modules.get(m).map(|x| x.needs.clone()).unwrap_or_default();
        let needs = if needs.is_empty() { String::new() } else { format!(" (먼저: {})", needs.join(", ")) };
        println!("{m:8} {}{extra}{needs}", label(&st));
    }
    let mut todo: Vec<String> =
        p.g.order.iter().filter(|m| p.stage(m) == "red_ok").map(|m| format!("cargo pi pipeline lock {m}")).collect();
    todo.extend(p.runnable().into_iter().map(|(node, m)| format!("{node} {m}")));
    println!("다음: {}", if todo.is_empty() { "없음".to_string() } else { todo.join(" / ") });
}

fn prompt(p: &mut St<'_>, node: &str, m: &str) -> Done {
    p.m(m)?;
    let Some(nd) = p.g.nodes.get(node) else { return no(USAGE) };
    let tpl = util::read(&p.repo.path(&nd.prompt)).map_err(|e| (1, e))?;
    let dirs = format!("`crates/{m}/`");
    println!(
        "{}",
        tpl.replace("{module}", m).replace("{dirs}", &dirs).replace("{brief}", &format!("docs/dev/modules/{m}.md"))
    );
    println!("\n저장소: `{}`", p.repo.root.display());
    Ok(())
}

fn start(p: &mut St<'_>, node: &str, m: &str, lock: bool) -> Done {
    let d = p.m(m)?.clone();
    let cur = s(&d, "stage");
    let want = match node {
        "N1" if cur == "r_ok" => "r_ok",
        "R" | "N1" => "todo",
        "N2" => "locked",
        "N3" => "green",
        _ => return no(USAGE),
    };
    if cur == "escalated" {
        return no(format!("아직 안 된다: {m} 은 사람에게 넘어갔다. 사람이 cargo pi pipeline resume {m} 을 해야 한다"));
    }
    if node == "R" || node == "N1" {
        let needs = p.g.modules.get(m).map(|x| x.needs.clone()).unwrap_or_default();
        let late: Vec<String> = needs.into_iter().filter(|x| !p.at_least(x, "green")).collect();
        if !late.is_empty() {
            return no(format!("아직 안 된다: {m} 은 {} 이(가) green 이 된 뒤에 시작한다", late.join(", ")));
        }
    }
    if node == "R" && !b(&d, "reconcile") {
        return no(format!("아직 안 된다: R(대조)은 다시 연(reopen) 모듈만 돈다. {m} 은 N1 부터 한다"));
    }
    if node == "N1" && b(&d, "reconcile") {
        return no(format!(
            "아직 안 된다: {m} 은 다시 열렸다. 먼저 R(대조)을 하고 gate GR 을 통과한다 (cargo pi pipeline start R {m})"
        ));
    }
    if lock && node != "N1" {
        return no("--lock 은 N1 에만 쓴다 (동작 잠금 모드)");
    }
    if cur != want {
        return no(format!("아직 안 된다: {node} {m} 은 '{}' 단계에서 시작한다 (지금: {})", label(want), label(&cur)));
    }
    let head = p.head();
    let d = p.m(m)?;
    d.insert("stage".into(), json!(node.to_lowercase()));
    d.insert("fails".into(), json!(0));
    d.insert("last_fail".into(), json!(""));
    d.insert("escalate_model".into(), json!(false));
    if node == "N1" && s(d, "reopen_at").is_empty() {
        d.insert("opened_at".into(), json!(head));
    }
    if lock {
        d.insert("mode".into(), json!("lock"));
    }
    log(d, format!("{node} 시작{}", if lock { " (동작 잠금)" } else { "" }));
    let lock_mode = s(d, "mode") == "lock";
    p.save()?;
    println!("{node} {m} 시작. 고칠 수 있는 곳: {}", p.allowed(node, m).join(", "));
    if node == "N1" && lock_mode {
        println!("동작 잠금 모드: G1 은 시험이 지금 구현에서 모두 통과해야 통과한다 (src 는 고치지 않는다)");
    }
    Ok(())
}

fn scope(p: &St<'_>) -> Done {
    let bad = p.scope_problems();
    if bad.is_empty() {
        println!("✓ 고친 곳이 모두 맡은 범위 안이다");
        return Ok(());
    }
    println!("✗ 맡지 않은 곳을 고쳤다 — 고치기: 그 변경을 되돌린다 (진행 중인 노드는 자기 모듈 폴더만 고친다)");
    for f in bad {
        println!("   {f}");
    }
    Err((1, String::new()))
}

fn resume(p: &mut St<'_>, m: &str) -> Done {
    if p.m(m)?.get("stage").and_then(Value::as_str) != Some("escalated") {
        return no("사람에게 넘어간 모듈이 아니다");
    }
    // packed refs · worktree에서도 맞게 태그를 git으로 본다(PD22).
    let back = if git::tag_exists(&p.repo.root, &format!("red/{m}")) { "locked" } else { "todo" };
    let d = p.m(m)?;
    for (k, v) in [("stage", json!(back)), ("fails", json!(0)), ("last_fail", json!("")), ("rounds", json!(0))] {
        d.insert(k.into(), v);
    }
    log(d, "사람이 다시 엶".into());
    p.save()?;
    println!("{m}: {}", label(back));
    Ok(())
}

fn flaky(p: &St<'_>) {
    let Some(d) = util::read(&p.repo.state("flaky.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
    else {
        println!("흔들린 시험 기록 없음");
        return;
    };
    let mut rows: Vec<(i64, String, String)> = d
        .iter()
        .map(|(k, v)| {
            let c = v.get("count").and_then(Value::as_i64).unwrap_or(0);
            let last = v
                .get("last")
                .map_or_else(|| "?".to_string(), |x| x.as_str().map_or_else(|| x.to_string(), str::to_string));
            (c, k.clone(), last)
        })
        .collect();
    rows.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (c, k, last) in rows {
        println!("{c:3}번  {k}  (마지막 {last})");
    }
}

fn cache(p: &St<'_>, v: &[String]) -> Done {
    if v.first().map(String::as_str) != Some("clear") {
        return no("쓰는 법: cargo pi pipeline cache clear");
    }
    let _ = std::fs::remove_dir_all(p.repo.state("cache"));
    println!("검사 캐시를 지웠다 (.pipeline/cache)");
    Ok(())
}
