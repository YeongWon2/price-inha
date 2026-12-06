//! 관문 기록(GR · G1 · G2)과 잠그기 · 검토 · 다시 열기 · 바로잡기 · 묶음 관문.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::json;

use super::reconcile::{check_reconcile, unlisted_deletions};
use super::{COAUTHOR, Done, St, label, log, n, no, s, tidy};
use crate::core::proc::{Cmd, Output, self_exe};
use crate::core::{git, util};
use crate::flow::affected;
use crate::flow::verify::statics::missing_ids;
use crate::model::package;

fn need(gate: &str) -> Option<&'static str> {
    match gate {
        "GR" => Some("r"),
        "G1" => Some("n1"),
        "G2" => Some("n2"),
        _ => None,
    }
}

fn me(p: &St<'_>) -> Cmd {
    Cmd::new(&self_exe()).cwd(&p.repo.root).env("PI_ROOT", &p.repo.root.to_string_lossy())
}

/// G1(`cargo pi red`) 인자. 동작 잠금이면 다시 연 때의 판을 기준으로 바뀐 · 새 시험만 돌린다.
fn red_args(p: &St<'_>, m: &str) -> Vec<String> {
    let d = p.get(m);
    let mut a = vec!["red".to_string(), m.to_string()];
    if s(&d, "mode") == "lock" {
        a.push("--lock".into());
        let r = s(&d, "reopen_at");
        if !r.is_empty() {
            a.extend(["--base".into(), r]);
        }
    }
    a
}

fn g1_fp(p: &St<'_>) -> String {
    affected::tree_fp(p.repo, &["crates".into(), "Cargo.toml".into(), "Cargo.lock".into()])
}

/// 이 차수가 열린 커밋: 다시 연 때(`reopen_at`) 또는 처음 N1을 시작한 때(`opened_at`).
fn round_base(p: &St<'_>, m: &str) -> Option<String> {
    let d = p.get(m);
    ["reopen_at", "opened_at"].iter().map(|k| s(&d, k)).find(|x| !x.is_empty() && git::is_commit(&p.repo.root, x))
}

/// G2: 그 차수가 열린 커밋부터의 영향 범위(이 노드의 모듈 + 기대는 크레이트 + 돈 · 안전, 작업 중인 모듈은 뺌).
fn verify_args(p: &St<'_>, mods: &[String]) -> Vec<String> {
    let bases: Vec<Option<String>> = mods.iter().map(|m| round_base(p, m)).collect();
    let mut a = vec!["verify".to_string()];
    if bases.iter().any(Option::is_none) {
        a.extend(mods.iter().cloned());
        return a;
    }
    // 가장 오래된 기준(HEAD에서 가장 먼 것)
    let dist = |b: &str| {
        git::out(&p.repo.root, &["rev-list", "--count", &format!("{b}..HEAD")])
            .ok()
            .and_then(|x| x.parse::<u64>().ok())
            .unwrap_or(0)
    };
    let base = bases.into_iter().flatten().max_by_key(|b| dist(b)).unwrap_or_default();
    a.extend(["--affected".into(), "--base".into(), base, "--focus".into(), mods.join(",")]);
    let wip = p.busy(mods);
    if !wip.is_empty() {
        a.extend(["--wip".into(), wip.join(",")]);
    }
    a
}

fn joined(o: &Output) -> String {
    o.stdout.clone()
}

/// 관문 검사: (종료 코드, 출력).
fn check(p: &St<'_>, gate: &str, m: &str) -> (i32, String) {
    let d = p.get(m);
    let (mut code, mut out) = match gate {
        "GR" => check_reconcile(p, m, &d),
        "G1" => {
            let o = me(p).args(red_args(p, m)).run_merged();
            let (mut code, mut out) = (o.code, joined(&o));
            let base = s(&d, "base");
            let miss = if base.is_empty() { Vec::new() } else { unlisted_deletions(p, m, &base) };
            if !miss.is_empty() {
                code = 1;
                out += "\n✗ 대조 표에 없는 시험을 지웠다 — 고치기: 되살리거나, R(대조)이 근거와 함께 '지움'으로 적은 것만 지운다\n";
                out += &miss.iter().map(|x| format!("   {x}")).collect::<Vec<_>>().join("\n");
                out += "\n";
            }
            (code, out)
        }
        _ => {
            let o = me(p).args(verify_args(p, &[m.to_string()])).run_merged();
            (o.code, joined(&o))
        }
    };
    let bad = p.scope_problems();
    if !bad.is_empty() {
        code = 1;
        out.push_str(&["\n✗ 맡지 않은 곳을 고쳤다: ", &bad.join(", "), " — 고치기: 그 변경을 되돌린다\n"].concat());
    }
    (code, out)
}

fn commit(p: &St<'_>, msg: &str, paths: &[&str]) -> Output {
    let mut a = vec!["commit", "-q", "-m", msg, "--"];
    a.extend(paths);
    p.git(&a)
}

fn pass(p: &mut St<'_>, gate: &str, m: &str) -> Done {
    let to = match gate {
        "GR" => "r_ok",
        "G1" => "red_ok",
        _ => "green",
    };
    let d = p.m(m)?;
    d.insert("stage".into(), json!(to));
    d.insert("fails".into(), json!(0));
    d.insert("last_fail".into(), json!(""));
    d.insert("escalate_model".into(), json!(false));
    log(d, format!("{gate} 통과"));
    let dir = format!("crates/{m}");
    match gate {
        "GR" => {
            // 대조 표는 바로 커밋한다. 남겨 두면 N1의 범위 검사가 "맡지 않은 곳"으로 본다.
            d.insert("reconcile".into(), json!(false));
            let brief = format!("docs/dev/modules/{m}.md");
            let _ = p.git(&["add", "--", &brief]);
            let c = commit(p, &format!("docs({m}): 대조 표 (R)\n\nGR 통과.{COAUTHOR}"), &[&brief]);
            println!("{}", if c.ok() { format!("커밋했다: docs({m}) 대조 표") } else { "커밋할 변경 없음".into() });
        }
        "G1" => {
            // red를 확인하면 바로 잠근다. 남겨 두면 그 사이에 테스트가 바뀌거나 다른 모듈의 범위 검사에 걸린다.
            let fp = g1_fp(p);
            p.m(m)?.insert("g1_fp".into(), json!(fp));
            p.save()?;
            return lock(p, m);
        }
        _ => {
            // 통과한 구현은 바로 커밋한다. 남겨 두면 다른 모듈의 범위 검사가 "맡지 않은 곳"으로 본다.
            let _ = p.git(&["add", "--", &dir, "Cargo.lock"]);
            let c =
                commit(p, &format!("feat({m}): 구현 (green)\n\nG2 기계 검사 통과.{COAUTHOR}"), &[&dir, "Cargo.lock"]);
            println!("{}", if c.ok() { format!("커밋했다: feat({m})") } else { "커밋할 변경 없음".into() });
        }
    }
    p.save()
}

/// 실패 서명: ✗ 줄들(` — ` 앞까지)을 정렬해 이은 것의 SHA-256. 옛 서명과 같아야 같은 실패 횟수가 이어진다.
#[must_use]
pub fn signature(out: &str) -> String {
    let mut v: Vec<&str> =
        out.lines().filter(|l| l.starts_with('✗')).map(|l| l.split(" — ").next().unwrap_or(l)).collect();
    v.sort_unstable();
    util::sha256_hex(v.join("\n").as_bytes())
}

fn fail(p: &mut St<'_>, gate: &str, m: &str, out: &str) -> Done {
    let sig = signature(out);
    let (max_same, esc_at) = (i64::from(p.g.max_same_failure), i64::from(p.g.escalate_model_at));
    let d = p.m(m)?;
    let fails = if s(d, "last_fail") == sig { n(d, "fails") + 1 } else { 1 };
    d.insert("fails".into(), json!(fails));
    d.insert("last_fail".into(), json!(sig));
    log(d, format!("{gate} 실패 ({fails}번째 같은 실패)"));
    if fails >= max_same {
        d.insert("stage".into(), json!("escalated"));
        println!("■ {m}: 같은 실패가 {fails}번 되풀이됐다. 멈추고 사람에게 넘긴다.");
    } else if fails >= esc_at {
        d.insert("escalate_model".into(), json!(true));
        log(d, "모델 승급".into());
        println!("▲ 같은 실패 {fails}번 — 이 노드를 한 등급 위 모델로 다시 맡긴다(Haiku→Sonnet→Opus→Fable…) ({m})");
    }
    p.save()
}

fn check_stage(p: &mut St<'_>, gate: &str, m: &str) -> Done {
    let Some(want) = need(gate) else { return no(super::USAGE) };
    let cur = p.m(m)?.get("stage").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    if cur != want {
        return no(format!("아직 안 된다: {gate} {m} 은 '{}' 단계에서 돌린다 (지금: {})", label(want), label(&cur)));
    }
    Ok(())
}

/// `gate <GR|G1|G2> <모듈>`.
pub fn cmd_gate(p: &mut St<'_>, gate: &str, m: &str) -> Done {
    check_stage(p, gate, m)?;
    let (code, out) = check(p, gate, m);
    println!("{out}");
    if code == 0 {
        return pass(p, gate, m);
    }
    fail(p, gate, m, &out)?;
    Err((1, String::new()))
}

static MOD_LINE: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [r"^✗ 3 테스트: (\w+)", r"^✗ [48] [^:—]*: (\w+)", r"^✗ 5b? [^(]*\((\w+)\)", r"^✗ 3[wle] [^:]*: (\w+)"]
        .iter()
        .filter_map(|r| Regex::new(r).ok())
        .collect()
});
static CRATE_NAME: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"crates/(\w+)/").ok());

/// 한 번 돈 verify 출력을 모듈마다 나눈다: {모듈: [그 모듈에 걸린 ✗ 줄과 그 아래 줄]}.
/// 모듈 이름이 적힌 ✗는 그 모듈에, 모듈 밖 검사나 묶음 밖 모듈의 ✗는 아래 줄에 적힌 crates/<모듈>/에
/// (묶음 모듈이 안 적혔으면 묶음 전부에) 매긴다.
#[must_use]
pub fn attribute(out: &str, mods: &[String]) -> BTreeMap<String, Vec<String>> {
    let mut res: BTreeMap<String, Vec<String>> = mods.iter().map(|m| (m.clone(), Vec::new())).collect();
    let mut blocks: Vec<Vec<String>> = Vec::new();
    let mut on = false;
    for line in out.lines() {
        if ["✓ ", "✗ ", "건너뜀:", "캐시:", "G2 "].iter().any(|p| line.starts_with(p)) {
            on = line.starts_with("✗ ");
            if on {
                blocks.push(vec![line.to_string()]);
            }
        } else if on && let Some(b) = blocks.last_mut() {
            b.push(line.to_string());
        }
    }
    for blk in blocks {
        let mut who: Vec<String> = Vec::new();
        for rx in MOD_LINE.iter() {
            if let Some(c) = rx.captures(&blk[0]) {
                if res.contains_key(&c[1]) {
                    who = vec![c[1].to_string()];
                }
                break;
            }
        }
        if who.is_empty() {
            let all = blk.join("\n");
            let named: std::collections::BTreeSet<String> = CRATE_NAME
                .iter()
                .flat_map(|r| r.captures_iter(&all).map(|c| c[1].to_string()).collect::<Vec<_>>())
                .filter(|x| res.contains_key(x))
                .collect();
            who = if named.is_empty() { mods.to_vec() } else { named.into_iter().collect() };
        }
        for m in who {
            if let Some(v) = res.get_mut(&m) {
                v.extend(blk.iter().cloned());
            }
        }
    }
    res
}

/// `gate-batch <GR|G1|G2> <모듈…>`: GR은 모듈마다, G1은 시험 빌드를 한 번 하고 모듈마다 red,
/// G2는 verify를 한 번(묶음의 영향 범위) 돌리고 결과를 모듈마다 나눠 기록 · 커밋한다.
pub fn batch(p: &mut St<'_>, v: &[String]) -> Done {
    if v.len() < 2 || need(&v[0]).is_none() {
        return no("쓰는 법: cargo pi pipeline gate-batch <GR|G1|G2> <모듈…>");
    }
    let (gate, mods) = (v[0].as_str(), &v[1..]);
    for m in mods {
        check_stage(p, gate, m)?;
    }
    let mut failed: Vec<String> = Vec::new();
    if gate == "G2" {
        batch_g2(p, mods, &mut failed)?;
    } else {
        if gate == "G1" {
            let pk: Vec<String> = mods.iter().flat_map(|m| ["-p".to_string(), package(m)]).collect();
            let _ = Cmd::new("cargo").cwd(&p.repo.root).args(["test", "--no-run"]).args(pk).run_merged(); // 빌드는 한 번
        }
        for m in mods {
            let (code, out) = check(p, gate, m);
            println!("=== {gate} {m}\n{out}");
            if code == 0 {
                if let Err((_, e)) = pass(p, gate, m) {
                    println!("{e}");
                    failed.push(m.clone());
                }
            } else {
                fail(p, gate, m, &out)?;
                failed.push(m.clone());
            }
        }
    }
    let tail = if failed.is_empty() { String::new() } else { format!(" — 실패: {}", failed.join(", ")) };
    println!("\n묶음 {gate}: 통과 {} / {}{tail}", mods.len() - failed.len(), mods.len());
    if failed.is_empty() { Ok(()) } else { Err((1, String::new())) }
}

fn batch_g2(p: &mut St<'_>, mods: &[String], failed: &mut Vec<String>) -> Done {
    let o = me(p).args(verify_args(p, mods)).run_merged();
    let out = joined(&o);
    println!("{out}");
    let bad = p.scope_problems();
    let mut per = attribute(&out, mods);
    if o.code != 0 && per.values().all(Vec::is_empty) {
        per = mods.iter().map(|m| (m.clone(), vec!["✗ G2 실패(어느 모듈인지 나누지 못함)".to_string()])).collect();
    }
    for m in mods {
        let mut lines = per.get(m).cloned().unwrap_or_default();
        if !bad.is_empty() {
            lines.push(format!("✗ 맡지 않은 곳을 고쳤다: {}", bad.join(", ")));
        }
        if lines.is_empty() {
            println!("✓ G2 {m}");
            pass(p, "G2", m)?;
        } else {
            let x: Vec<&str> = lines.iter().filter(|l| l.starts_with('✗')).map(String::as_str).collect();
            println!("✗ G2 {m}: {}", x.join(" / "));
            fail(p, "G2", m, &lines.join("\n"))?;
            failed.push(m.clone());
        }
    }
    Ok(())
}

/// `lock <모듈>`: G1 통과 뒤 테스트를 커밋하고 red/<모듈> 태그로 잠근다.
pub fn lock(p: &mut St<'_>, m: &str) -> Done {
    let d = p.m(m)?.clone();
    if s(&d, "stage") != "red_ok" {
        return no(format!("아직 안 된다: 잠그기는 G1 을 통과한 뒤에 한다 (지금: {})", label(&s(&d, "stage"))));
    }
    // G1 뒤에 고친 것이 있을 수 있으니 잠그기 직전에 확인한다. G1이 같은 트리(지문)를 이미 확인했으면 다시 돌리지 않는다.
    let fp = s(&d, "g1_fp");
    if !fp.is_empty() && fp == g1_fp(p) {
        println!(
            "G1 이 같은 트리(지문 {})를 방금 확인했다 — cargo pi red 를 다시 돌리지 않는다",
            fp.get(..8).unwrap_or(&fp)
        );
    } else {
        let o = me(p).args(red_args(p, m)).run_merged();
        if !o.ok() {
            p.m(m)?.insert("stage".into(), json!("n1"));
            p.save()?;
            return no(format!("{}\n잠그지 않았다: G1 을 다시 통과해야 한다 (N1 로 되돌림)", joined(&o)));
        }
    }
    let dir = format!("crates/{m}");
    let tdir = format!("{dir}/tests");
    let _ = p.git(&["add", "--", &dir, "Cargo.lock"]);
    let staged = !p.git(&["diff", "--cached", "--quiet", "--", &dir, "Cargo.lock"]).ok();
    if staged {
        let msg = format!("test({m}): 테스트와 뼈대 (red)\n\nG1 통과. 이 뒤로 tests/ 는 잠긴다.{COAUTHOR}");
        let c = commit(p, &msg, &[&dir, "Cargo.lock"]);
        if !c.ok() {
            return no(format!("커밋 실패:\n{}", joined(&c)));
        }
    } else {
        // 바뀐 시험이 이미 커밋돼 있다(동작 잠금 등): 빈 커밋 없이 태그만 옮긴다. 태그가 가리킬 시험이 지금 시험과 같아야 한다.
        let same = p.git(&["diff", "--quiet", "HEAD", "--", &tdir]).ok()
            && p.git(&["ls-files", "-o", "--exclude-standard", "--", &tdir]).stdout.trim().is_empty();
        if !same {
            return no("잠그지 않았다: 커밋할 것이 없는데 작업 트리의 시험이 HEAD 와 다르다");
        }
        println!("커밋할 변경 없음 — 시험이 이미 커밋돼 있어 빈 커밋 없이 태그만 옮긴다 (시험 내용 = HEAD)");
    }
    let _ = p.git(&["tag", "-f", &format!("red/{m}")]);
    let d = p.m(m)?;
    d.insert("stage".into(), json!("locked"));
    d.remove("base");
    d.remove("g1_fp");
    log(d, "테스트 잠금".into());
    p.save()?;
    println!("잠갔다: red/{m}");
    Ok(())
}

/// `review <모듈> <통과|되돌림> [메모]`.
pub fn review(p: &mut St<'_>, m: &str, verdict: &str, note: &str) -> Done {
    let max_rounds = i64::from(p.g.max_review_rounds);
    let d = p.m(m)?;
    if s(d, "stage") != "n3" {
        return no(format!("아직 안 된다: 판정은 N3 가 도는 중에 기록한다 (지금: {})", label(&s(d, "stage"))));
    }
    match verdict {
        "통과" => {
            d.insert("stage".into(), json!("reviewed"));
        }
        "되돌림" => {
            let r = n(d, "rounds") + 1;
            d.insert("rounds".into(), json!(r));
            d.insert("stage".into(), json!(if r > max_rounds { "escalated" } else { "locked" }));
        }
        _ => return no("판정은 통과 또는 되돌림"),
    }
    log(d, format!("N3 {verdict}: {note}"));
    let st = s(d, "stage");
    p.save()?;
    println!("{m}: {}", label(&st));
    if verdict == "통과" {
        // 검토를 통과하면 그 모듈 지시서의 옛 차수 절을 한 줄로 줄인다(지금 차수는 그대로). 바뀌면 커밋한다.
        tidy::briefs(p, &[m.to_string()], false, true)?;
    }
    Ok(())
}

/// `reopen <모듈> [--lock] <이유>`: 잠금 태그를 지우고 R(대조)부터 돌게 한다. 잠금 태그가 가리키던 판을 base로 남긴다.
pub fn reopen(p: &mut St<'_>, m: &str, rest: &[String]) -> Done {
    p.m(m)?;
    let lock = rest.iter().any(|x| x == "--lock");
    let reason = rest.iter().filter(|x| *x != "--lock").cloned().collect::<Vec<_>>().join(" ");
    let base = git::out(&p.repo.root, &["rev-parse", "-q", "--verify", &format!("refs/tags/red/{m}^{{commit}}")]).ok();
    let head = p.head();
    let _ = p.git(&["tag", "-d", &format!("red/{m}")]);
    let d = p.m(m)?;
    for (k, v) in [
        ("stage", json!("todo")),
        ("fails", json!(0)),
        ("last_fail", json!("")),
        ("escalate_model", json!(false)),
        ("reconcile", json!(true)),
        ("mode", json!(if lock { "lock" } else { "red" })),
        ("reopen_at", json!(head)),
    ] {
        d.insert(k.into(), v);
    }
    match base {
        Some(b) => {
            d.insert("base".into(), json!(b));
        }
        None => {
            d.remove("base");
        }
    }
    log(d, format!("다시 엶 (R 대조부터{}): {reason}", if lock { ", 동작 잠금" } else { "" }));
    p.save()?;
    let l = if lock { " · 동작 잠금" } else { "" };
    println!("{m}: {} (R 대조부터 다시{l}) — cargo pi pipeline start R {m}", label("todo"));
    Ok(())
}

fn count_tests(p: &St<'_>, rev: &str, tdir: &str) -> usize {
    let names = p.git(&["ls-tree", "-r", "--name-only", rev, "--", tdir]).stdout;
    names
        .split_whitespace()
        .map(|f| {
            git::run(&p.repo.root, &["show", &format!("{rev}:{f}")])
                .stdout
                .lines()
                .filter(|l| {
                    let t = l.trim();
                    t.starts_with("#[test]") || t.starts_with("#[tokio::test")
                })
                .count()
        })
        .sum()
}

/// `amend <모듈> <이유>`: 잠긴 테스트의 결함(뜻이 바뀌지 않는 것)을 바로잡고 다시 잠근다.
/// 기계가 보는 것: 테스트 수와 필수 번호가 그대로인가.
pub fn amend(p: &mut St<'_>, m: &str, rest: &[String]) -> Done {
    p.m(m)?;
    if rest.is_empty() {
        return no("이유를 적는다: cargo pi pipeline amend <모듈> <이유>");
    }
    let why = rest.join(" ");
    let tdir = format!("crates/{m}/tests");
    let before = count_tests(p, &format!("red/{m}"), &tdir);
    let _ = p.git(&["add", "--", &tdir]);
    let c = commit(p, &format!("test({m}): 잠긴 테스트 바로잡기\n\n{why}{COAUTHOR}"), &[&tdir]);
    if !c.ok() {
        return no(format!("커밋 실패:\n{}", joined(&c)));
    }
    let after = count_tests(p, "HEAD", &tdir);
    let doc = util::read(&p.repo.path(&format!("docs/dev/modules/{m}.md"))).unwrap_or_default();
    let miss = missing_ids(p.repo, m, &doc);
    if before != after || !miss.is_empty() {
        let _ = p.git(&["reset", "-q", "--soft", "HEAD~1"]);
        return no(format!(
            "거부: 테스트 수가 바뀌었거나({before} → {after}) 필수 번호가 빠졌다({}). 뜻이 바뀌는 고침은 reopen 으로 한다",
            miss.join("\n")
        ));
    }
    let _ = p.git(&["tag", "-f", &format!("red/{m}")]);
    let d = p.m(m)?;
    log(d, format!("잠긴 테스트 바로잡음: {why}"));
    p.save()?;
    println!("바로잡고 다시 잠갔다: red/{m} (테스트 {after}개 그대로)");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{attribute, signature};

    #[test]
    fn same_signature_as_python() {
        // python3 -c 'import hashlib;print(hashlib.sha256("\n".join(sorted(["✗ b","✗ a"])).encode()).hexdigest())'
        let out = "✓ 좋음\n✗ b — 고치기: x\n그 밖\n✗ a\n";
        assert_eq!(signature(out), crate::core::util::sha256_hex("✗ a\n✗ b".as_bytes()));
    }

    #[test]
    fn attribute_by_name_and_path() {
        let mods = vec!["store".to_string(), "ai".to_string()];
        let out =
            "✗ 3 테스트: store — 고치기\n  실패\n✓ 1 모양\n✗ 2a clippy (실행 코드, 엄격)\n --> crates/ai/src/x.rs:1\n";
        let r = attribute(out, &mods);
        assert_eq!(r["store"], vec!["✗ 3 테스트: store — 고치기", "  실패"]);
        assert_eq!(r["ai"], vec!["✗ 2a clippy (실행 코드, 엄격)", " --> crates/ai/src/x.rs:1"]);
    }
}
