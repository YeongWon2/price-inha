//! 그래프 실행기 (옛 `scripts/pipeline.py`, 결정 38). docs/dev/graph.toml 을 읽어 순서 · 권한 · 반복 한도를 지키게 한다.
//!
//! 상태는 `.pipeline/state.json` 에 옛 실행기와 같은 모양으로 둔다(옛 · 새 실행기가 같은 파일을 읽고 써도 된다).
//! 저장소 뿌리는 환경 변수 `XTASK_ROOT` 가 있으면 그것, 없으면 이 크레이트의 부모다(시험은 가짜 저장소를 준다).

mod batch;
mod fix;
mod flow;
mod gate;
mod graph;
pub mod json;
mod reconcile;
mod scope;
mod tidy;
mod tree;

use crate::common::{say, say_err};
use graph::Graph;
use json::J;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub use tidy::tidy_backlog;
pub use tree::tree_fp;

/// 쓰는 법(옛 실행기의 설명 글 그대로).
const DOC: &str = "그래프 실행기. docs/dev/graph.toml 을 읽어 순서 · 권한 · 반복 한도를 지키게 한다.

    pipeline.py status                 모듈마다 지금 어느 단계인가
    pipeline.py next                   지금 시작할 수 있는 노드 (여러 개면 병렬)
    pipeline.py prompt <노드> <모듈>   그 노드에 줄 프롬프트 (고정 틀 + 지시서)
    pipeline.py start <노드> <모듈> [--lock]   노드 시작 (앞 단계가 안 끝났으면 거부). N1 --lock: 동작 잠금 모드
    pipeline.py gate <GR|G1|G2> <모듈>  기계 검사를 돌리고 결과를 기록 (같은 실패 2번이면 모델 승급, 3번이면 사람에게)
    pipeline.py lock <모듈>            G1 통과 뒤 테스트를 커밋하고 red/<모듈> 태그로 잠근다
    pipeline.py review <모듈> <통과|되돌림> [메모]   AI 검토 판정 기록
    pipeline.py scope                  진행 중인 노드가 맡지 않은 곳을 고쳤는지
    pipeline.py resume <모듈>          사람에게 넘어간 모듈을 사람이 다시 연다
    pipeline.py reopen <모듈> [--lock] <이유>   조정자가 다시 연다. R(대조)부터 돈다. --lock: 동작 잠금 모드
    pipeline.py amend <모듈> <이유>    뜻이 안 바뀌는 테스트 결함(이름 · 모양)을 조정자가 바로잡고 다시 잠근다
    pipeline.py gate-batch <GR|G1|G2> <모듈…>   여러 모듈의 관문을 한 번에(빌드 · 검사는 한 번, 결과는 모듈마다)
    pipeline.py tidy [--all] [--dry-run] [<모듈…>]   끝난 차수의 지시서 절을 한 줄로 줄이고 끝난 문서를 정리한다
    pipeline.py flaky                  흔들린 시험(혼자 다시 돌려 통과한 것) 횟수 — 고칠 후보
    pipeline.py cache clear            검사 캐시(.pipeline/cache)를 지운다

상태는 .pipeline/state.json 에 둔다.
";

/// 실행기가 만드는 커밋 끝에 붙는 줄. 바꿀 때는 이 한 곳만 고친다.
const COAUTHOR: &str = "\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>";

/// 단계 순서: 할 일 → (다시 연 모듈만: R 대조 중 → 대조 확인됨) → N1 중 → red 확인됨 → 잠김 → N2 중 → green → N3 중 → 검토 통과
const ORDER: [&str; 10] = [
    "todo", "r", "r_ok", "n1", "red_ok", "locked", "n2", "green", "n3", "reviewed",
];

/// 다른 노드가 작업 중인 단계.
const BUSY: [&str; 6] = ["r", "r_ok", "n1", "red_ok", "locked", "n2"];

/// 멈춤: 글을 표준 오류에 내고 1로 끝난다(파이썬 `sys.exit(글)`). Usage 는 쓰는 법을 낸다.
pub(crate) enum Stop {
    Msg(String),
    Usage,
    /// 글 없이 그 코드로 끝난다(파이썬 `sys.exit(1)`).
    Code(i32),
}

pub(crate) type Res<T = ()> = Result<T, Stop>;

/// 멈춤 글을 만든다.
pub(crate) fn stop<T>(msg: impl Into<String>) -> Res<T> {
    Err(Stop::Msg(msg.into()))
}

/// 단계 이름 → 사람이 읽는 이름. 모르는 단계는 쓰는 법을 낸다(옛 실행기의 KeyError).
pub(crate) fn label(stage: &str) -> Res<&'static str> {
    Ok(match stage {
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
        _ => return Err(Stop::Usage),
    })
}

/// 실행기가 한 번 도는 동안의 것: 뿌리 · 그래프 · 상태.
pub(crate) struct Ctx {
    pub root: PathBuf,
    pub g: Graph,
    pub st: J,
}

/// 저장소 뿌리.
pub(crate) fn root() -> PathBuf {
    match std::env::var_os("XTASK_ROOT") {
        Some(r) if !r.is_empty() => PathBuf::from(r),
        _ => crate::common::root(),
    }
}

/// 하위 프로세스 출력의 줄 끝을 LF 로(옛 실행기의 text=True 와 같다).
pub(crate) fn lf(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

/// 파일 글을 읽는다(줄 끝은 LF 로).
pub(crate) fn read(path: &Path) -> Res<String> {
    match std::fs::read(path) {
        Ok(b) => Ok(lf(&String::from_utf8_lossy(&b))),
        Err(e) => stop(format!("{} 를 읽지 못했다: {e}", path.display())),
    }
}

/// 명령을 뿌리에서 돌려 (끝 코드, 표준 출력 + 표준 오류). 띄우지 못하면 127.
pub(crate) fn run_in(root: &Path, cmd: &[String], env: &[(String, String)]) -> (i32, String) {
    let Some((prog, args)) = cmd.split_first() else {
        return (127, String::new());
    };
    let mut c = Command::new(prog);
    c.args(args).current_dir(root).stdin(Stdio::null());
    for (k, v) in env {
        c.env(k, v);
    }
    match c.output() {
        Ok(o) => {
            let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
            text.push_str(&String::from_utf8_lossy(&o.stderr));
            (o.status.code().unwrap_or(1), lf(&text))
        }
        Err(e) => (127, format!("{prog} 를 띄우지 못했다: {e}")),
    }
}

/// 글 조각들을 명령으로.
pub(crate) fn cmd(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

/// 다른 하위 명령(red · verify)을 부르는 명령 줄. 같은 xtask 실행 파일을 하위 프로세스로 부른다.
/// `XTASK_LEGACY_SUB=1` 이면 옛 `bash scripts/<이름>.sh` 를 부른다 — 옮기는 동안만(옛 · 새 대조용).
pub(crate) fn sub(name: &str, args: &[String]) -> Vec<String> {
    let mut out = if std::env::var("XTASK_LEGACY_SUB").is_ok_and(|v| v == "1") {
        let bash = crate::release::tools::which("bash").map(|p| p.to_string_lossy().into_owned());
        vec![
            bash.unwrap_or_else(|| "bash".to_string()),
            format!("scripts/{name}.sh"),
        ]
    } else {
        let exe = std::env::current_exe().map(|p| p.to_string_lossy().into_owned());
        vec![
            exe.unwrap_or_else(|_| "xtask".to_string()),
            name.to_string(),
        ]
    };
    out.extend(args.iter().cloned());
    out
}

impl Ctx {
    /// 뿌리에서 명령을 돌린다.
    pub fn run(&self, cmd: &[String], env: &[(String, String)]) -> (i32, String) {
        run_in(&self.root, cmd, env)
    }

    /// git 을 돌린다.
    pub fn git(&self, args: &[&str]) -> (i32, String) {
        let mut c = vec!["git".to_string()];
        c.extend(args.iter().map(|s| s.to_string()));
        self.run(&c, &[])
    }

    /// 상태를 쓴다(옛 실행기와 같은 모양).
    pub fn save(&self) -> Res {
        let dir = self.root.join(".pipeline");
        let _ = std::fs::create_dir_all(&dir);
        match std::fs::write(dir.join("state.json"), json::dump(&self.st, Some(2))) {
            Ok(()) => Ok(()),
            Err(e) => stop(format!("상태를 쓰지 못했다: {e}")),
        }
    }

    /// 모듈 상태를 마련한다(없으면 처음 값). 그래프에 없는 모듈이면 멈춘다.
    pub fn module(&mut self, m: &str) -> Res {
        if !self.g.has(m) {
            return stop(format!(
                "모르는 모듈: {m} (있는 것: {})",
                self.g.names().join(", ")
            ));
        }
        if self.st.get(m).is_none() {
            let mut d = J::obj();
            d.set("stage", J::s("todo"));
            d.set("fails", J::int(0));
            d.set("last_fail", J::s(""));
            d.set("rounds", J::int(0));
            d.set("log", J::Arr(Vec::new()));
            self.st.set(m, d);
        }
        Ok(())
    }

    /// 모듈 상태(읽기). 없으면 null.
    pub fn d(&self, m: &str) -> &J {
        self.st.get(m).unwrap_or(&J::Null)
    }

    /// 모듈 상태(쓰기). 먼저 `module` 로 마련해 둔다.
    pub fn dm(&mut self, m: &str) -> &mut J {
        if !matches!(self.st, J::Obj(_)) {
            self.st = J::obj();
        }
        if self.st.get(m).is_none() {
            self.st.set(m, J::obj());
        }
        match self.st {
            J::Obj(ref mut kv) => {
                let pos = kv.iter().position(|(k, _)| k == m).unwrap_or(0);
                &mut kv[pos].1
            }
            ref mut other => other,
        }
    }

    /// 모듈 단계.
    pub fn stage(&self, m: &str) -> String {
        self.d(m)
            .get("stage")
            .and_then(J::as_str)
            .unwrap_or("")
            .to_string()
    }

    /// 모듈 상태의 키가 참인가.
    pub fn flag(&self, m: &str, key: &str) -> bool {
        self.d(m).get(key).is_some_and(J::truthy)
    }

    /// 모듈 상태의 글 값.
    pub fn text(&self, m: &str, key: &str) -> Option<String> {
        self.d(m).get(key).and_then(J::as_str).map(str::to_string)
    }

    /// 모듈 상태의 정수 값(없으면 0).
    pub fn num(&self, m: &str, key: &str) -> i64 {
        self.d(m).get(key).and_then(J::as_i64).unwrap_or(0)
    }

    /// 모듈 기록에 한 줄 더한다.
    pub fn log(&mut self, m: &str, line: String) {
        let d = self.dm(m);
        if let Some(J::Arr(v)) = d.get_mut("log") {
            v.push(J::Str(line));
        } else {
            d.set("log", J::Arr(vec![J::Str(line)]));
        }
    }

    /// 모듈 단계가 stage 이상인가.
    pub fn at_least(&mut self, m: &str, stage: &str) -> Res<bool> {
        self.module(m)?;
        let s = self.stage(m);
        let pos = |x: &str| ORDER.iter().position(|o| *o == x);
        Ok(match (pos(&s), pos(stage)) {
            (Some(a), Some(b)) => a >= b,
            _ => false,
        })
    }

    /// 상태에 있는 모듈 이름들(상태 파일 차례).
    pub fn state_modules(&self) -> Vec<String> {
        match &self.st {
            J::Obj(kv) => kv.iter().map(|(k, _)| k.clone()).collect(),
            _ => Vec::new(),
        }
    }

    /// 다른 노드가 작업 중인 모듈(시험이 아직 red 일 수 있다). G2 의 영향 범위에서 뺀다(그 모듈의 G2 가 본다).
    pub fn busy(&self, exclude: &[String]) -> Vec<String> {
        self.state_modules()
            .into_iter()
            .filter(|m| !exclude.contains(m) && self.g.has(m))
            .filter(|m| {
                let s = self.stage(m);
                BUSY.contains(&s.as_str()) || (s == "todo" && self.flag(m, "reconcile"))
            })
            .collect()
    }

    /// 이 차수가 열린 커밋: 다시 연 때(reopen_at) 또는 처음 N1 을 시작한 때(opened_at).
    pub fn round_base(&self, m: &str) -> Option<String> {
        for k in ["reopen_at", "opened_at"] {
            if let Some(b) = self.text(m, k).filter(|b| !b.is_empty())
                && self
                    .git(&["rev-parse", "-q", "--verify", &format!("{b}^{{commit}}")])
                    .0
                    == 0
            {
                return Some(b);
            }
        }
        None
    }

    /// 지금 HEAD.
    pub fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"]).1.trim().to_string()
    }
}

/// 모듈 → 폴더들. 기본은 crates/<모듈>.
pub(crate) fn dirs(m: &str) -> Vec<String> {
    vec![format!("crates/{m}")]
}

/// 모듈 지시서 경로.
pub(crate) fn brief_path(m: &str) -> String {
    format!("docs/dev/modules/{m}.md")
}

/// 명령 입구. 종료 코드를 돌려준다.
pub fn main(args: &[String]) -> i32 {
    const CMDS: [&str; 15] = [
        "status",
        "next",
        "prompt",
        "start",
        "scope",
        "gate",
        "gate-batch",
        "lock",
        "review",
        "resume",
        "reopen",
        "amend",
        "tidy",
        "flaky",
        "cache",
    ];
    let Some((name, rest)) = args
        .split_first()
        .filter(|(n, _)| CMDS.contains(&n.as_str()))
    else {
        say_err(DOC);
        return 1;
    };
    let root = root();
    // 병렬 에이전트가 동시에 불러도 상태가 어긋나지 않게 한 번에 하나만 돈다(파일 잠금, 풀릴 때까지 기다린다).
    let _ = std::fs::create_dir_all(root.join(".pipeline"));
    let guard = std::fs::File::create(root.join(".pipeline/lock"));
    if let Ok(f) = &guard
        && let Err(e) = f.lock()
    {
        say_err(&format!("잠금 파일을 잠그지 못했다: {e}"));
        return 1;
    }
    match run_cmd(root, name, rest) {
        Ok(()) => 0,
        Err(Stop::Msg(m)) => {
            say_err(&m);
            1
        }
        Err(Stop::Usage) => {
            say_err(DOC);
            1
        }
        Err(Stop::Code(c)) => c,
    }
}

fn load_state(root: &Path) -> Res<J> {
    let p = root.join(".pipeline/state.json");
    if !p.exists() {
        return Ok(J::obj());
    }
    match json::parse(&read(&p)?) {
        Ok(v @ J::Obj(_)) => Ok(v),
        Ok(_) => stop("상태 파일이 객체가 아니다: .pipeline/state.json"),
        Err(e) => stop(format!("상태 파일을 읽지 못했다: {e}")),
    }
}

fn run_cmd(root: PathBuf, name: &str, a: &[String]) -> Res {
    let g = Graph::load(&root).map_err(Stop::Msg)?;
    let st = load_state(&root)?;
    let mut cx = Ctx { root, g, st };
    for m in cx.g.names() {
        cx.module(&m)?;
    }
    match name {
        "status" => flow::status(&mut cx),
        "next" => flow::next(&mut cx),
        "prompt" => flow::prompt(&mut cx, a),
        "start" => flow::start(&mut cx, a),
        "scope" => scope::scope(&mut cx),
        "gate" => gate::gate(&mut cx, a),
        "gate-batch" => batch::gate_batch(&mut cx, a),
        "lock" => gate::lock(&mut cx, a),
        "review" => flow::review(&mut cx, a),
        "resume" => fix::resume(&mut cx, a),
        "reopen" => fix::reopen(&mut cx, a),
        "amend" => fix::amend(&mut cx, a),
        "tidy" => tidy::cmd_tidy(&mut cx, a),
        "flaky" => flow::flaky(&cx),
        "cache" => flow::cache(&cx, a),
        _ => Err(Stop::Usage),
    }
}

/// 인자 하나(없으면 쓰는 법 — 옛 실행기의 IndexError).
pub(crate) fn arg(a: &[String], i: usize) -> Res<String> {
    a.get(i).cloned().ok_or(Stop::Usage)
}

/// 한 줄 내기(같은 모듈 안 짧은 이름).
pub(crate) fn out(line: &str) {
    say(line);
}
