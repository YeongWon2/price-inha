//! 다시 열기 · 사람에게 넘어간 모듈 되살리기 · 잠긴 시험 바로잡기(reopen · resume · amend).

use super::json::J;
use super::{Ctx, Res, arg, brief_path, cmd, dirs, label, out, read, stop};
use regex::Regex;
use std::collections::BTreeSet;

/// 사람에게 넘어간 모듈을 다시 연다.
pub(crate) fn resume(cx: &mut Ctx, a: &[String]) -> Res {
    let m = arg(a, 0)?;
    cx.module(&m)?;
    if cx.stage(&m) != "escalated" {
        return stop("사람에게 넘어간 모듈이 아니다");
    }
    let back = if cx.root.join(".git/refs/tags/red").join(&m).exists() {
        "locked"
    } else {
        "todo"
    };
    let d = cx.dm(&m);
    d.set("stage", J::s(back));
    d.set("fails", J::int(0));
    d.set("last_fail", J::s(""));
    d.set("rounds", J::int(0));
    cx.log(&m, "사람이 다시 엶".to_string());
    cx.save()?;
    out(&format!("{m}: {}", label(back)?));
    Ok(())
}

/// 조정자가 다시 연다. 잠금 태그를 지우고 R(대조)부터 돌게 한다. 태그가 가리키던 판을 base 로 남긴다.
pub(crate) fn reopen(cx: &mut Ctx, a: &[String]) -> Res {
    let m = arg(a, 0)?;
    cx.module(&m)?;
    let lock = a.iter().skip(1).any(|x| x == "--lock");
    let reason = a
        .iter()
        .skip(1)
        .filter(|x| *x != "--lock")
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    let (c, base) = cx.git(&[
        "rev-parse",
        "-q",
        "--verify",
        &format!("refs/tags/red/{m}^{{commit}}"),
    ]);
    let (_, head) = cx.git(&["rev-parse", "HEAD"]);
    cx.git(&["tag", "-d", &format!("red/{m}")]);
    let d = cx.dm(&m);
    d.set("stage", J::s("todo"));
    d.set("fails", J::int(0));
    d.set("last_fail", J::s(""));
    d.set("escalate_model", J::Bool(false));
    d.set("reconcile", J::Bool(true));
    d.set("mode", J::s(if lock { "lock" } else { "red" }));
    d.set("reopen_at", J::s(head.trim()));
    if c == 0 {
        d.set("base", J::s(base.trim()));
    } else {
        d.remove("base");
    }
    let tail = if lock { ", 동작 잠금" } else { "" };
    cx.log(&m, format!("다시 엶 (R 대조부터{tail}): {reason}"));
    cx.save()?;
    let tail = if lock { " · 동작 잠금" } else { "" };
    out(&format!(
        "{m}: {} (R 대조부터 다시{tail}) — cargo xtask pipeline start R {m}",
        label("todo")?
    ));
    Ok(())
}

/// 지시서의 "## 필수 번호" 절에 있고 시험의 "// 검증:" 주석에 없는 번호(옛 lib.sh 의 missing_ids).
pub(crate) fn missing_ids(cx: &Ctx, m: &str) -> Vec<String> {
    let Ok(rx) = Regex::new(r"\b[A-Z]{1,2}[0-9]+(-[0-9]+)?\b") else {
        return Vec::new();
    };
    let ids = |text: &str, set: &mut BTreeSet<String>| {
        for mm in rx.find_iter(text) {
            set.insert(mm.as_str().to_string());
        }
    };
    let mut required = BTreeSet::new();
    if let Ok(text) = read(&cx.root.join(brief_path(m))) {
        let mut on = false;
        for line in text.lines() {
            if line.starts_with("## 필수 번호") {
                on = true;
                continue;
            }
            if line.starts_with("## ") {
                on = false;
            }
            if on {
                ids(line, &mut required);
            }
        }
    }
    let mut covered = BTreeSet::new();
    let mark = Regex::new(r"^\s*// 검증:").ok();
    for d in dirs(m) {
        for f in walk_files(&cx.root.join(format!("{d}/tests"))) {
            let Ok(text) = read(&f) else { continue };
            for line in text.lines() {
                if mark.as_ref().is_some_and(|r| r.is_match(line)) {
                    ids(line, &mut covered);
                }
            }
        }
    }
    required.difference(&covered).cloned().collect()
}

/// 폴더 아래 모든 파일(차례: 이름순).
pub(crate) fn walk_files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut outv = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return outv;
    };
    let mut ents: Vec<_> = rd.filter_map(Result::ok).map(|e| e.path()).collect();
    ents.sort();
    for p in ents {
        if p.is_dir() {
            outv.extend(walk_files(&p));
        } else if p.is_file() {
            outv.push(p);
        }
    }
    outv
}

/// 그 판의 시험 수(`#[test]` · `#[tokio::test` 줄).
fn count_tests(cx: &Ctx, rev: &str, tdirs: &[String]) -> usize {
    let mut args = vec!["ls-tree", "-r", "--name-only", rev, "--"];
    args.extend(tdirs.iter().map(String::as_str));
    let (_, names) = cx.git(&args);
    names
        .split_whitespace()
        .map(|f| {
            let (_, body) = cx.git(&["show", &format!("{rev}:{f}")]);
            body.lines()
                .filter(|l| {
                    let t = l.trim();
                    t.starts_with("#[test]") || t.starts_with("#[tokio::test")
                })
                .count()
        })
        .sum()
}

/// 잠긴 테스트의 결함(뜻이 바뀌지 않는 것)을 바로잡고 다시 잠근다. 시험 수와 필수 번호가 그대로여야 한다.
pub(crate) fn amend(cx: &mut Ctx, a: &[String]) -> Res {
    let m = arg(a, 0)?;
    cx.module(&m)?;
    if a.len() < 2 {
        return stop("이유를 적는다: cargo xtask pipeline amend <모듈> <이유>");
    }
    let why = a[1..].join(" ");
    let tdirs: Vec<String> = dirs(&m).iter().map(|x| format!("{x}/tests")).collect();
    let before = count_tests(cx, &format!("red/{m}"), &tdirs);
    let mut add = cmd(&["git", "add", "--"]);
    add.extend(tdirs.iter().cloned());
    cx.run(&add, &[]);
    let msg = format!(
        "test({m}): 잠긴 테스트 바로잡기\n\n{why}{}",
        super::COAUTHOR
    );
    let mut commit = cmd(&["git", "commit", "-q", "-m", &msg, "--"]);
    commit.extend(tdirs.iter().cloned());
    let (code, o) = cx.run(&commit, &[]);
    if code != 0 {
        return stop(format!("커밋 실패:\n{o}"));
    }
    let after = count_tests(cx, "HEAD", &tdirs);
    let miss = missing_ids(cx, &m).join("\n");
    if before != after || !miss.is_empty() {
        cx.git(&["reset", "-q", "--soft", "HEAD~1"]);
        return stop(format!(
            "거부: 테스트 수가 바뀌었거나({before} → {after}) 필수 번호가 빠졌다({miss}). 뜻이 바뀌는 고침은 reopen 으로 한다"
        ));
    }
    cx.git(&["tag", "-f", &format!("red/{m}")]);
    cx.log(&m, format!("잠긴 테스트 바로잡음: {why}"));
    cx.save()?;
    out(&format!(
        "바로잡고 다시 잠갔다: red/{m} (테스트 {after}개 그대로)"
    ));
    Ok(())
}
