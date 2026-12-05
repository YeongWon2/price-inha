//! 실행기의 상태 명령: status · next · prompt · start · review · flaky · cache.

use super::json::{self, J};
use super::scope::allowed;
use super::{Ctx, Res, Stop, arg, brief_path, dirs, label, out, read, stop};

/// 지금 시작할 수 있는 (노드, 모듈).
pub(crate) fn runnable(cx: &mut Ctx) -> Res<Vec<(String, String)>> {
    let mut outv = Vec::new();
    for (m, needs) in cx.g.modules.clone() {
        cx.module(&m)?;
        let s = cx.stage(&m);
        if s == "todo" {
            let mut ok = true;
            for n in &needs {
                if !cx.at_least(n, "green")? {
                    ok = false;
                    break;
                }
            }
            if ok {
                let node = if cx.flag(&m, "reconcile") { "R" } else { "N1" };
                outv.push((node.to_string(), m));
            }
        } else if s == "r_ok" {
            outv.push(("N1".to_string(), m));
        } else if s == "locked" {
            outv.push(("N2".to_string(), m));
        } else if s == "green" {
            outv.push(("N3".to_string(), m));
        }
    }
    Ok(outv)
}

/// 모듈마다 지금 어느 단계인가.
pub(crate) fn status(cx: &mut Ctx) -> Res {
    for (m, needs) in cx.g.modules.clone() {
        cx.module(&m)?;
        let s = cx.stage(&m);
        let mut extra = String::new();
        let fails = cx.num(&m, "fails");
        let rounds = cx.num(&m, "rounds");
        if fails != 0 {
            extra += &format!(" · 같은 실패 {fails}번");
        }
        if rounds != 0 {
            extra += &format!(" · 검토 되돌림 {rounds}번");
        }
        if cx.text(&m, "mode").as_deref() == Some("lock") && s != "reviewed" {
            extra += " · 동작 잠금";
        }
        if cx.flag(&m, "escalate_model") {
            extra += " · 모델 승급";
        }
        if cx.flag(&m, "reconcile") && s == "todo" {
            extra += " · 대조 먼저";
        }
        let need = if needs.is_empty() {
            String::new()
        } else {
            format!(" (먼저: {})", needs.join(", "))
        };
        out(&format!("{m:8} {}{extra}{need}", label(&s)?));
    }
    let mut todo: Vec<String> =
        cx.g.names()
            .into_iter()
            .filter(|m| cx.stage(m) == "red_ok")
            .map(|m| format!("pipeline.py lock {m}"))
            .collect();
    todo.extend(runnable(cx)?.into_iter().map(|(n, m)| format!("{n} {m}")));
    let all = if todo.is_empty() {
        "없음".to_string()
    } else {
        todo.join(" / ")
    };
    out(&format!("다음: {all}"));
    Ok(())
}

/// 지금 시작할 수 있는 노드.
pub(crate) fn next(cx: &mut Ctx) -> Res {
    for (n, m) in runnable(cx)? {
        out(&format!("{n} {m}"));
    }
    Ok(())
}

/// 프롬프트 틀이 적는 옛 명령 이름 → 새 이름(이것만 옛 실행기와 출력이 다르다).
fn new_names(text: &str) -> String {
    text.replace("python3.14 scripts/pipeline.py", "cargo xtask pipeline")
        .replace("bash scripts/verify.sh", "cargo xtask verify")
        .replace("scripts/verify.sh", "cargo xtask verify")
        .replace("bash scripts/red.sh", "cargo xtask red")
        .replace("scripts/red.sh", "cargo xtask red")
}

/// 그 노드에 줄 프롬프트.
pub(crate) fn prompt(cx: &mut Ctx, a: &[String]) -> Res {
    let (node, m) = (arg(a, 0)?, arg(a, 1)?);
    cx.module(&m)?;
    let path =
        cx.g.nodes
            .get(&node)
            .map(|n| n.prompt.clone())
            .ok_or(Stop::Usage)?;
    let tpl = read(&cx.root.join(path))?;
    let d = dirs(&m)
        .iter()
        .map(|x| format!("`{x}/`"))
        .collect::<Vec<_>>()
        .join(" · ");
    let body = tpl
        .replace("{module}", &m)
        .replace("{dirs}", &d)
        .replace("{brief}", &brief_path(&m));
    out(&new_names(&body));
    out(&format!("\n저장소: `{}`", cx.root.display()));
    Ok(())
}

/// 노드를 시작해도 되는가(옛 실행기와 같은 차례로 본다).
fn start_ok(cx: &mut Ctx, node: &str, m: &str, s: &str, want: &str, lock: bool) -> Res {
    if s == "escalated" {
        return stop(format!(
            "아직 안 된다: {m} 은 사람에게 넘어갔다. 사람이 pipeline.py resume {m} 을 해야 한다"
        ));
    }
    if node == "R" || node == "N1" {
        let mut late = Vec::new();
        for n in cx.g.needs(m).to_vec() {
            if !cx.at_least(&n, "green")? {
                late.push(n);
            }
        }
        if !late.is_empty() {
            return stop(format!(
                "아직 안 된다: {m} 은 {} 이(가) green 이 된 뒤에 시작한다",
                late.join(", ")
            ));
        }
    }
    let reconcile = cx.flag(m, "reconcile");
    if node == "R" && !reconcile {
        return stop(format!(
            "아직 안 된다: R(대조)은 다시 연(reopen) 모듈만 돈다. {m} 은 N1 부터 한다"
        ));
    }
    if node == "N1" && reconcile {
        return stop(format!(
            "아직 안 된다: {m} 은 다시 열렸다. 먼저 R(대조)을 하고 gate GR 을 통과한다 (pipeline.py start R {m})"
        ));
    }
    if lock && node != "N1" {
        return stop("--lock 은 N1 에만 쓴다 (동작 잠금 모드)");
    }
    if s != want {
        return stop(format!(
            "아직 안 된다: {node} {m} 은 '{}' 단계에서 시작한다 (지금: {})",
            label(want)?,
            label(s)?
        ));
    }
    Ok(())
}

/// 노드 시작.
pub(crate) fn start(cx: &mut Ctx, a: &[String]) -> Res {
    let (node, m) = (arg(a, 0)?, arg(a, 1)?);
    let lock = a.iter().skip(2).any(|x| x == "--lock");
    cx.module(&m)?;
    let s = cx.stage(&m);
    let want = match node.as_str() {
        "R" => "todo",
        "N1" if s == "r_ok" => "r_ok",
        "N1" => "todo",
        "N2" => "locked",
        "N3" => "green",
        _ => return Err(Stop::Usage),
    };
    start_ok(cx, &node, &m, &s, want, lock)?;
    let head = if node == "N1" && !cx.flag(&m, "reopen_at") {
        Some(cx.head())
    } else {
        None
    };
    let d = cx.dm(&m);
    d.set("stage", J::Str(node.to_lowercase()));
    d.set("fails", J::int(0));
    d.set("last_fail", J::s(""));
    d.set("escalate_model", J::Bool(false));
    if let Some(h) = head {
        d.set("opened_at", J::Str(h));
    }
    if lock {
        d.set("mode", J::s("lock"));
    }
    cx.log(
        &m,
        format!("{node} 시작{}", if lock { " (동작 잠금)" } else { "" }),
    );
    cx.save()?;
    out(&format!(
        "{node} {m} 시작. 고칠 수 있는 곳: {}",
        allowed(cx, &node, &m)?.join(", ")
    ));
    if node == "N1" && cx.text(&m, "mode").as_deref() == Some("lock") {
        out(
            "동작 잠금 모드: G1 은 시험이 지금 구현에서 모두 통과해야 통과한다 (src 는 고치지 않는다)",
        );
    }
    Ok(())
}

/// AI 검토 판정 기록.
pub(crate) fn review(cx: &mut Ctx, a: &[String]) -> Res {
    let (m, verdict) = (arg(a, 0)?, arg(a, 1)?);
    cx.module(&m)?;
    let s = cx.stage(&m);
    if s != "n3" {
        return stop(format!(
            "아직 안 된다: 판정은 N3 가 도는 중에 기록한다 (지금: {})",
            label(&s)?
        ));
    }
    let note = a.iter().skip(2).cloned().collect::<Vec<_>>().join(" ");
    if verdict == "통과" {
        cx.dm(&m).set("stage", J::s("reviewed"));
    } else if verdict == "되돌림" {
        let rounds = cx.num(&m, "rounds") + 1;
        let next = if rounds > cx.g.max_review_rounds {
            "escalated"
        } else {
            "locked"
        };
        let d = cx.dm(&m);
        d.set("rounds", J::int(rounds));
        d.set("stage", J::s(next));
    } else {
        return stop("판정은 통과 또는 되돌림");
    }
    cx.log(&m, format!("N3 {verdict}: {note}"));
    cx.save()?;
    out(&format!("{m}: {}", label(&cx.stage(&m))?));
    if verdict == "통과" {
        // 검토를 통과하면 그 모듈 지시서의 옛 차수 절을 한 줄로 줄인다(지금 차수는 그대로). 바뀌면 커밋한다.
        super::tidy::tidy_briefs(cx, &[m], false, true)?;
    }
    Ok(())
}

/// 흔들린 시험 횟수.
pub(crate) fn flaky(cx: &Ctx) -> Res {
    let p = cx.root.join(".pipeline/flaky.json");
    let parsed = std::fs::read(&p)
        .ok()
        .and_then(|b| json::parse(&String::from_utf8_lossy(&b)).ok());
    let Some(J::Obj(kv)) = parsed else {
        out("흔들린 시험 기록 없음");
        return Ok(());
    };
    let mut rows: Vec<(String, J)> = kv;
    rows.sort_by_key(|(_, v)| std::cmp::Reverse(v.get("count").and_then(J::as_i64).unwrap_or(0)));
    for (k, v) in rows {
        let count = v.get("count").map(J::show).unwrap_or_default();
        let last = v
            .get("last")
            .map(J::show)
            .unwrap_or_else(|| "?".to_string());
        out(&format!("{count:>3}번  {k}  (마지막 {last})"));
    }
    Ok(())
}

/// 검사 캐시를 지운다.
pub(crate) fn cache(cx: &Ctx, a: &[String]) -> Res {
    if a.first().map(String::as_str) != Some("clear") {
        return stop("쓰는 법: pipeline.py cache clear");
    }
    let _ = std::fs::remove_dir_all(cx.root.join(".pipeline/cache"));
    out("검사 캐시를 지웠다 (.pipeline/cache)");
    Ok(())
}
