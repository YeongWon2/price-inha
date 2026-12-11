//! 관문(GR · G1 · G2)과 잠그기: gate · lock (묶음은 batch). 같은 실패를 세어 모델 승급 · 사람에게 넘긴다.

use super::json::J;
use super::reconcile::{check_reconcile, fail_sig, unlisted_deletions};
use super::scope::scope_problems;
use super::tree::tree_fp;
use super::{COAUTHOR, Ctx, Res, Stop, arg, brief_path, cmd, dirs, label, out, stop, sub};

/// 관문 → 그 관문을 돌리는 단계.
pub(crate) fn need(gate: &str) -> Option<&'static str> {
    match gate {
        "GR" => Some("r"),
        "G1" => Some("n1"),
        "G2" => Some("n2"),
        _ => None,
    }
}

fn g1_fp(cx: &Ctx) -> String {
    tree_fp(&cx.root, &["crates", "Cargo.toml", "Cargo.lock"])
}

/// G1(red) 명령과 환경. 동작 잠금이면 다시 연 때의 판을 기준으로 바뀐 · 새 시험만 돌린다.
fn red_cmd(cx: &Ctx, m: &str) -> (Vec<String>, Vec<(String, String)>) {
    let lock = cx.text(m, "mode").as_deref() == Some("lock");
    let mut env = Vec::new();
    if let Some(at) = cx.text(m, "reopen_at").filter(|s| lock && !s.is_empty()) {
        env.push(("PI_RED_BASE".to_string(), at));
    }
    let mut args = vec![m.to_string()];
    if lock {
        args.push("--lock".to_string());
    }
    (sub("red", &args), env)
}

/// G2: 그 차수가 열린 커밋부터의 영향 범위(이 노드의 모듈 + 기대는 크레이트 + 돈 · 안전, 작업 중인 모듈은 뺌).
pub(crate) fn verify_cmd(cx: &Ctx, mods: &[String]) -> Vec<String> {
    let bases: Vec<Option<String>> = mods.iter().map(|m| cx.round_base(m)).collect();
    if bases.iter().any(Option::is_none) {
        return sub("verify", mods);
    }
    // 가장 오래된 기준(HEAD 에서 가장 먼 것). 같으면 앞의 것.
    let mut best: Option<(i64, String)> = None;
    for b in bases.into_iter().flatten() {
        let n = cx
            .git(&["rev-list", "--count", &format!("{b}..HEAD")])
            .1
            .trim()
            .parse::<i64>()
            .unwrap_or(0);
        if best.as_ref().is_none_or(|(bn, _)| n > *bn) {
            best = Some((n, b));
        }
    }
    let base = best.map(|(_, b)| b).unwrap_or_default();
    let mut args = vec![
        "--affected".to_string(),
        "--base".to_string(),
        base,
        "--focus".to_string(),
        mods.join(","),
    ];
    let wip = cx.busy(mods);
    if !wip.is_empty() {
        args.push("--wip".to_string());
        args.push(wip.join(","));
    }
    sub("verify", &args)
}

pub(crate) fn gate_check(cx: &mut Ctx, gate: &str, m: &str) -> Res<(i32, String)> {
    let (mut code, mut o) = if gate == "GR" {
        check_reconcile(cx, m)?
    } else if gate == "G1" {
        let (c, env) = red_cmd(cx, m);
        let (mut code, mut o) = cx.run(&c, &env);
        let miss = match cx.text(m, "base").filter(|s| !s.is_empty()) {
            Some(b) => unlisted_deletions(cx, m, &b)?,
            None => Vec::new(),
        };
        if !miss.is_empty() {
            code = 1;
            o += "\n✗ 대조 표에 없는 시험을 지웠다 — 고치기: 되살리거나, R(대조)이 근거와 함께 '지움'으로 적은 것만 지운다\n";
            o += &miss
                .iter()
                .map(|x| format!("   {x}"))
                .collect::<Vec<_>>()
                .join("\n");
            o += "\n";
        }
        (code, o)
    } else {
        let c = verify_cmd(cx, &[m.to_string()]);
        cx.run(&c, &[])
    };
    let bad = scope_problems(cx)?;
    if !bad.is_empty() {
        code = 1;
        o += &format!(
            "\n✗ 맡지 않은 곳을 고쳤다: {} — 고치기: 그 변경을 되돌린다\n",
            bad.join(", ")
        );
    }
    Ok((code, o))
}

/// 모듈 폴더들과 Cargo.lock 을 더하고 커밋한다. 커밋 끝 코드와 출력.
fn commit_dirs(cx: &Ctx, m: &str, msg: &str) -> (i32, String) {
    let mut paths = dirs(m);
    paths.push("Cargo.lock".to_string());
    let mut add = cmd(&["git", "add", "--"]);
    add.extend(paths.iter().cloned());
    cx.run(&add, &[]);
    let mut c = cmd(&["git", "commit", "-q", "-m", msg, "--"]);
    c.extend(paths);
    cx.run(&c, &[])
}

pub(crate) fn gate_pass(cx: &mut Ctx, gate: &str, m: &str) -> Res {
    let next = match gate {
        "GR" => "r_ok",
        "G1" => "red_ok",
        _ => "green",
    };
    let d = cx.dm(m);
    d.set("stage", J::s(next));
    d.set("fails", J::int(0));
    d.set("last_fail", J::s(""));
    d.set("escalate_model", J::Bool(false));
    cx.log(m, format!("{gate} 통과"));
    if gate == "GR" {
        // 대조 표는 바로 커밋한다. 남겨 두면 N1 의 범위 검사가 "맡지 않은 곳"으로 본다.
        cx.dm(m).set("reconcile", J::Bool(false));
        let bp = brief_path(m);
        cx.git(&["add", "--", &bp]);
        let msg = format!("docs({m}): 대조 표 (R)\n\nGR 통과.{COAUTHOR}");
        let (c, _) = cx.git(&["commit", "-q", "-m", &msg, "--", &bp]);
        out(&if c == 0 {
            format!("커밋했다: docs({m}) 대조 표")
        } else {
            "커밋할 변경 없음".to_string()
        });
    }
    if gate == "G1" {
        // red 를 확인하면 바로 잠근다. 남겨 두면 그 사이에 테스트가 바뀌거나 다른 모듈의 범위 검사에 걸린다.
        let fp = g1_fp(cx);
        cx.dm(m).set("g1_fp", J::Str(fp));
        cx.save()?;
        return lock(cx, &[m.to_string()]);
    }
    if gate == "G2" {
        // 통과한 구현은 바로 커밋한다. 남겨 두면 다른 모듈의 범위 검사가 "맡지 않은 곳"으로 본다.
        let msg = format!("feat({m}): 구현 (green)\n\nG2 기계 검사 통과.{COAUTHOR}");
        let (c, _) = commit_dirs(cx, m, &msg);
        out(&if c == 0 {
            format!("커밋했다: feat({m})")
        } else {
            "커밋할 변경 없음".to_string()
        });
    }
    cx.save()
}

pub(crate) fn gate_fail(cx: &mut Ctx, gate: &str, m: &str, o: &str) -> Res {
    let sig = fail_sig(o);
    let fails = if cx.text(m, "last_fail").as_deref() == Some(sig.as_str()) {
        cx.num(m, "fails") + 1
    } else {
        1
    };
    let d = cx.dm(m);
    d.set("fails", J::int(fails));
    d.set("last_fail", J::Str(sig));
    cx.log(m, format!("{gate} 실패 ({fails}번째 같은 실패)"));
    if fails >= cx.g.max_same_failure {
        cx.dm(m).set("stage", J::s("escalated"));
        out(&format!(
            "■ {m}: 같은 실패가 {fails}번 되풀이됐다. 멈추고 사람에게 넘긴다."
        ));
    } else if fails >= cx.g.escalate_model_at {
        cx.dm(m).set("escalate_model", J::Bool(true));
        cx.log(m, "모델 승급".to_string());
        out(&format!(
            "▲ 같은 실패 {fails}번 — 이 노드를 한 등급 위 모델로 다시 맡긴다(Haiku→Sonnet→Opus→Fable…) ({m})"
        ));
    }
    cx.save()
}

/// 기계 검사를 돌리고 결과를 기록한다.
pub(crate) fn gate(cx: &mut Ctx, a: &[String]) -> Res {
    let (g, m) = (arg(a, 0)?, arg(a, 1)?);
    cx.module(&m)?;
    let want = need(&g).ok_or(Stop::Usage)?;
    let s = cx.stage(&m);
    if s != want {
        return stop(format!(
            "아직 안 된다: {g} {m} 은 '{}' 단계에서 돌린다 (지금: {})",
            label(want)?,
            label(&s)?
        ));
    }
    let (code, o) = gate_check(cx, &g, &m)?;
    out(&o);
    if code == 0 {
        return gate_pass(cx, &g, &m);
    }
    gate_fail(cx, &g, &m, &o)?;
    Err(Stop::Code(1))
}

/// G1 통과 뒤 테스트를 커밋하고 red/<모듈> 태그로 잠근다.
pub(crate) fn lock(cx: &mut Ctx, a: &[String]) -> Res {
    let m = arg(a, 0)?;
    cx.module(&m)?;
    let s = cx.stage(&m);
    if s != "red_ok" {
        return stop(format!(
            "아직 안 된다: 잠그기는 G1 을 통과한 뒤에 한다 (지금: {})",
            label(&s)?
        ));
    }
    // G1 뒤에 고친 것이 있을 수 있으니 잠그기 직전에 확인한다. G1 이 같은 트리(지문)를 이미 확인했으면 다시 돌리지 않는다.
    let fp = cx.text(&m, "g1_fp").filter(|s| !s.is_empty());
    if let Some(fp) = fp.filter(|f| *f == g1_fp(cx)) {
        let short: String = fp.chars().take(8).collect();
        out(&format!(
            "G1 이 같은 트리(지문 {short})를 방금 확인했다 — cargo xtask red 를 다시 돌리지 않는다"
        ));
    } else {
        let (c, env) = red_cmd(cx, &m);
        let (code, o) = cx.run(&c, &env);
        if code != 0 {
            cx.dm(&m).set("stage", J::s("n1"));
            cx.save()?;
            return stop(format!(
                "{o}\n잠그지 않았다: G1 을 다시 통과해야 한다 (N1 로 되돌림)"
            ));
        }
    }
    let mut paths = dirs(&m);
    paths.push("Cargo.lock".to_string());
    let mut add = cmd(&["git", "add", "--"]);
    add.extend(paths.iter().cloned());
    cx.run(&add, &[]);
    let mut diff = cmd(&["git", "diff", "--cached", "--quiet", "--"]);
    diff.extend(paths.iter().cloned());
    if cx.run(&diff, &[]).0 != 0 {
        let msg = format!(
            "test({m}): 테스트와 뼈대 (red)\n\nG1 통과. 이 뒤로 tests/ 는 잠긴다.{COAUTHOR}"
        );
        let (code, o) = commit_dirs(cx, &m, &msg);
        if code != 0 {
            return stop(format!("커밋 실패:\n{o}"));
        }
    } else {
        // 바뀐 시험이 이미 커밋돼 있다(동작 잠금 등): 빈 커밋 없이 태그만 옮긴다. 태그가 가리킬 시험이 지금 시험과 같아야 한다.
        let tdirs: Vec<String> = dirs(&m).iter().map(|x| format!("{x}/tests")).collect();
        let mut d1 = cmd(&["git", "diff", "--quiet", "HEAD", "--"]);
        d1.extend(tdirs.iter().cloned());
        let mut d2 = cmd(&["git", "ls-files", "-o", "--exclude-standard", "--"]);
        d2.extend(tdirs.iter().cloned());
        let same = cx.run(&d1, &[]).0 == 0 && cx.run(&d2, &[]).1.trim().is_empty();
        if !same {
            return stop("잠그지 않았다: 커밋할 것이 없는데 작업 트리의 시험이 HEAD 와 다르다");
        }
        out(
            "커밋할 변경 없음 — 시험이 이미 커밋돼 있어 빈 커밋 없이 태그만 옮긴다 (시험 내용 = HEAD)",
        );
    }
    cx.git(&["tag", "-f", &format!("red/{m}")]);
    let d = cx.dm(&m);
    d.set("stage", J::s("locked"));
    d.remove("base");
    d.remove("g1_fp");
    cx.log(&m, "테스트 잠금".to_string());
    cx.save()?;
    out(&format!("잠갔다: red/{m}"));
    Ok(())
}
