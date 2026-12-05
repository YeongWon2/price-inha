//! 문서 정리 (tidy, 2026-11-28 사용자 "코드베이스로 알 수 있는 문서들은 다 제거해" · "하네스에도 문서 정리하는 거 만들어서").
//! 지우지 않는 곳: 설계서 · 결정 · 조사 · 대조표 · 토스 요약 · 키 목록 · 규칙 파일 · 파이프라인 설명.

use super::fix::walk_files;
use super::reconcile::{STUB, round_sections};
use super::{COAUTHOR, Ctx, Res, Stop, brief_path, cmd, label, out, read, stop};
use regex::Regex;
use std::collections::HashMap;

const KEEP_DOCS: [&str; 8] = [
    "docs/product/",
    "docs/dev/decisions.md",
    "docs/dev/conformance.md",
    "docs/dev/toss-api-notes.md",
    "docs/dev/keys-needed.md",
    "docs/dev/pipeline.md",
    "docs/dev/modules/",
    "docs/dev/prompts/",
];
/// 차수 사이(검토 통과 뒤 · 아직 연 적 없음)에만 지시서를 줄인다.
const TIDY_OK: [&str; 2] = ["todo", "reviewed"];

/// 커밋 목록 [(짧은 해시, 제목)] 옛것부터.
fn commit_index(cx: &Ctx) -> Vec<(String, String)> {
    let (_, o) = cx.git(&["log", "--reverse", "--format=%h%x09%s"]);
    o.lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(h, s)| (h.to_string(), s.to_string()))
        .collect()
}

/// 지시서의 '## ' 머리 줄 → 그 줄을 처음 더한 커밋(짧은 해시).
fn heading_added(cx: &Ctx, path: &str) -> HashMap<String, String> {
    let (_, o) = cx.git(&["log", "--reverse", "--format=@@C %h", "-U0", "--", path]);
    let mut added = HashMap::new();
    let mut cur: Option<String> = None;
    for line in o.lines() {
        if let Some(h) = line.strip_prefix("@@C ") {
            cur = Some(h.trim().to_string());
        } else if line.starts_with("+## ")
            && let Some(c) = cur.as_ref().filter(|c| !c.is_empty())
        {
            added
                .entry(line[1..].to_string())
                .or_insert_with(|| c.clone());
        }
    }
    added
}

fn summary(body: &[&str]) -> String {
    let lead = Regex::new(r"^([-*]|\d+[.)])\s+").ok();
    for line in body {
        let t = line.trim();
        if t.is_empty() || ["#", "|", "```", ">", "<"].iter().any(|p| t.starts_with(p)) {
            continue;
        }
        let t = lead
            .as_ref()
            .map(|r| r.replace(t, "").into_owned())
            .unwrap_or_else(|| t.to_string());
        let t = t.replace("**", "").replace('`', "");
        if t.chars().count() <= 90 {
            return t;
        }
        return format!("{}…", t.chars().take(89).collect::<String>());
    }
    "(본문 없음)".to_string()
}

/// tidy 가 바꾸면 안 되는 것: 차수 절이 아닌 절 전부와 머리 줄 순서.
fn fixed_parts(text: &str) -> (String, Vec<(String, String)>) {
    let lines: Vec<&str> = text.split('\n').collect();
    let secs = round_sections(text);
    let pre = match secs.first() {
        Some(s) => lines[..s.1].join("\n"),
        None => text.to_string(),
    };
    let parts = secs
        .iter()
        .map(|(h, i, e, r)| {
            (
                h.clone(),
                if *r {
                    String::new()
                } else {
                    lines[*i..*e].join("\n")
                },
            )
        })
        .collect();
    (pre, parts)
}

/// 커밋 범위에서 그 모듈의 red · green 커밋.
fn red_green(m: &str, commits: &[(String, String)], at: usize, nxt: usize) -> (String, String) {
    let (mut red, mut green) = ("—".to_string(), "—".to_string());
    for (hh, subj) in commits.iter().take(nxt).skip(at) {
        if red == "—" && subj.starts_with(&format!("test({m})")) {
            red = hh.clone();
        }
        if green == "—" && subj.starts_with(&format!("feat({m})")) {
            green = hh.clone();
        }
    }
    (red, green)
}

/// 옛 차수 절(마지막 차수 절 말고)의 본문을 '- 끝남: …' 한 줄로. (새 글, 줄인 절 수).
fn tidy_text(
    text: &str,
    m: &str,
    path: &str,
    commits: &[(String, String)],
    added: &HashMap<String, String>,
    head: &str,
) -> Res<(String, usize)> {
    let index: HashMap<&str, usize> = commits
        .iter()
        .enumerate()
        .map(|(i, (h, _))| (h.as_str(), i))
        .collect();
    let lines: Vec<&str> = text.split('\n').collect();
    let secs = round_sections(text);
    let rounds: Vec<_> = secs.iter().filter(|s| s.3).collect();
    let Some(last) = rounds.last().filter(|_| rounds.len() >= 2) else {
        return Ok((text.to_string(), 0));
    };
    let mut order: Vec<usize> = rounds
        .iter()
        .filter_map(|(h, ..)| added.get(h).and_then(|c| index.get(c.as_str())).copied())
        .collect();
    order.sort();
    let mut outv: Vec<String> = Vec::new();
    let (mut pos, mut n) = (0, 0);
    for (h, i, e, is_round) in &secs {
        if !is_round || (h, i) == (&last.0, &last.1) {
            continue;
        }
        let body = &lines[i + 1..*e];
        if body
            .iter()
            .find(|l| !l.trim().is_empty())
            .is_some_and(|l| l.starts_with(STUB))
        {
            continue;
        }
        let (mut red, mut green) = ("—".to_string(), "—".to_string());
        if let Some(&at) = added.get(h).and_then(|c| index.get(c.as_str())) {
            let nxt = order
                .iter()
                .copied()
                .filter(|o| *o > at)
                .min()
                .unwrap_or(commits.len())
                .min(commits.len());
            (red, green) = red_green(m, commits, at, nxt);
        }
        let stub = format!(
            "{STUB} {} — 커밋 {red}(red) · {green}(green) · 전문: `git show {head}:{path}`",
            summary(body)
        );
        outv.extend(lines[pos..=*i].iter().map(|s| s.to_string()));
        outv.push(stub);
        outv.push(String::new());
        pos = *e;
        n += 1;
    }
    outv.extend(lines[pos..].iter().map(|s| s.to_string()));
    let new = outv.join("\n");
    if fixed_parts(&new) != fixed_parts(text) {
        return stop(format!(
            "RuntimeError: tidy 가 차수 절 밖을 바꾸려 했다: {path} — 멈춘다"
        ));
    }
    Ok((new, n))
}

fn count_nl(s: &str) -> usize {
    s.matches('\n').count()
}

/// 모듈 지시서를 줄인다. 바뀐 경로 목록.
pub(crate) fn tidy_briefs(
    cx: &mut Ctx,
    mods: &[String],
    dry: bool,
    commit: bool,
) -> Res<Vec<String>> {
    let commits = commit_index(cx);
    let head = cx
        .git(&["rev-parse", "--short", "HEAD"])
        .1
        .trim()
        .to_string();
    let mut changed = Vec::new();
    for m in mods {
        cx.module(m)?;
        let path = brief_path(m);
        if !cx.root.join(&path).is_file() {
            continue;
        }
        let s = cx.stage(m);
        let rec = cx.flag(m, "reconcile");
        if !TIDY_OK.contains(&s.as_str()) || rec {
            let why = if rec { " · 대조 먼저" } else { "" };
            out(&format!(
                "건너뜀: tidy {m} — 까닭(차수 진행 중: {}{why})",
                label(&s)?
            ));
            continue;
        }
        let text = read(&cx.root.join(&path))?;
        let (new, n) = tidy_text(&text, m, &path, &commits, &heading_added(cx, &path), &head)?;
        if n == 0 {
            continue;
        }
        out(&format!(
            "tidy {m}: 옛 차수 절 {n}개를 한 줄로 — {} → {}줄",
            count_nl(&text),
            count_nl(&new)
        ));
        if !dry {
            write(&cx.root.join(&path), &new)?;
            changed.push(path.clone());
            if commit {
                cx.git(&["add", "--", &path]);
                let msg = format!(
                    "docs({m}): 지시서 정리\n\n옛 차수 절 {n}개를 한 줄로 줄였다(전문은 git 기록).{COAUTHOR}"
                );
                cx.git(&["commit", "-q", "-m", &msg, "--", &path]);
                out(&format!("커밋했다: docs({m}): 지시서 정리"));
            }
        }
    }
    Ok(changed)
}

fn write(path: &std::path::Path, text: &str) -> Res {
    std::fs::write(path, text).or_else(|e| stop(format!("{} 를 쓰지 못했다: {e}", path.display())))
}

fn indent(line: &str) -> usize {
    line.chars().count() - line.trim_start().chars().count()
}

/// backlog 의 줄들을 거른다: 끝난 줄(- [x])과 그 밑줄, '진행 기록' 절의 기록 글을 뺀다.
fn backlog_lines(text: &str) -> Vec<String> {
    let done = Regex::new(r"^\s*- \[[xX]\]").ok();
    let open = Regex::new(r"^\s*- \[ \]").ok();
    let is = |r: &Option<Regex>, l: &str| r.as_ref().is_some_and(|x| x.is_match(l));
    let mut outv = Vec::new();
    let (mut skip, mut log_sec, mut keep): (Option<usize>, bool, Option<usize>) =
        (None, false, None);
    for line in text.split('\n') {
        if line.starts_with("## ") {
            log_sec = line.starts_with("## 진행 기록");
            skip = None;
            keep = None;
            outv.push(line.to_string());
            continue;
        }
        let ind = indent(line);
        if let Some(s) = skip {
            if !line.trim().is_empty() && ind > s {
                continue;
            }
            skip = None;
        }
        if is(&done, line) {
            skip = Some(ind);
            continue;
        }
        if log_sec {
            // 진행 기록 절: 기록 글은 지우고(git 이 기록), 그 안의 남은 일(- [ ])과 그 밑줄만 둔다.
            if is(&open, line) {
                keep = Some(ind);
                outv.push(line.to_string());
            } else if keep.is_some_and(|k| !line.trim().is_empty() && ind > k) {
                outv.push(line.to_string());
            } else {
                keep = None;
            }
            continue;
        }
        outv.push(line.to_string());
    }
    outv
}

/// docs/dev/backlog.md: 끝난 줄(- [x])과 '진행 기록' 절을 지우고(git 이 기록), 남은 - [ ] 이 없는 절도 지운다.
pub fn tidy_backlog(root: &std::path::Path, dry: bool) -> Result<Vec<String>, String> {
    let p = root.join("docs/dev/backlog.md");
    if !p.is_file() {
        return Ok(Vec::new());
    }
    let text = read(&p).map_err(|_| "backlog 를 읽지 못했다".to_string())?;
    let text2 = backlog_lines(&text).join("\n");
    // 남은 - [ ] 이 없는 절은 지운다(머리말 앞부분은 둔다)
    let secs = round_sections(&text2);
    let lines2: Vec<&str> = text2.split('\n').collect();
    let open = Regex::new(r"^\s*- \[ \]").map_err(|e| e.to_string())?;
    let mut keep: Vec<&str> = match secs.first() {
        Some(s) => lines2[..s.1].to_vec(),
        None => lines2.clone(),
    };
    for (_, i, e, _) in &secs {
        let part = &lines2[*i..*e];
        if part.iter().any(|l| open.is_match(l)) {
            keep.extend_from_slice(part);
        }
    }
    let joined = keep.join("\n");
    let squeezed = Regex::new(r"\n{3,}")
        .map_err(|e| e.to_string())?
        .replace_all(&joined, "\n\n")
        .into_owned();
    let new = format!("{}\n", squeezed.trim_end_matches('\n'));
    if new == text {
        return Ok(Vec::new());
    }
    out(&format!(
        "tidy backlog: {} → {}줄 (끝난 줄 · 진행 기록 지움)",
        count_nl(&text),
        count_nl(&new)
    ));
    if !dry {
        std::fs::write(&p, &new).map_err(|e| e.to_string())?;
    }
    Ok(vec!["docs/dev/backlog.md".to_string()])
}

/// 하네스가 읽는 글(옛 scripts/ 의 파일들 + 이제 하네스인 xtask/src). 여기에 이름이 나오는 문서는 지우지 않는다.
fn harness_text(cx: &Ctx) -> String {
    let mut parts = Vec::new();
    if let Ok(rd) = std::fs::read_dir(cx.root.join("scripts")) {
        for e in rd
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_file())
        {
            parts
                .push(String::from_utf8_lossy(&std::fs::read(&e).unwrap_or_default()).into_owned());
        }
    }
    for f in walk_files(&cx.root.join("xtask/src")) {
        parts.push(String::from_utf8_lossy(&std::fs::read(&f).unwrap_or_default()).into_owned());
    }
    parts.join("\n")
}

/// 이름만 남은 · 빈 문서(머리 줄 말고 글이 없는 .md)를 지운다. 지키는 곳과 하네스가 읽는 것은 둔다.
fn tidy_empty_docs(cx: &Ctx, dry: bool) -> Vec<String> {
    let scripts_text = harness_text(cx);
    let mut files: Vec<(Vec<String>, String, std::path::PathBuf)> =
        walk_files(&cx.root.join("docs"))
            .into_iter()
            .filter(|f| f.extension().is_some_and(|x| x == "md"))
            .map(|f| {
                let rel = f
                    .strip_prefix(&cx.root)
                    .unwrap_or(&f)
                    .to_string_lossy()
                    .replace('\\', "/");
                (rel.split('/').map(str::to_string).collect(), rel, f)
            })
            .collect();
    files.sort();
    let mut gone = Vec::new();
    for (_, rel, f) in files {
        if KEEP_DOCS.iter().any(|k| rel.starts_with(k)) {
            continue;
        }
        let text = String::from_utf8_lossy(&std::fs::read(&f).unwrap_or_default()).into_owned();
        let body = text
            .lines()
            .any(|l| !l.trim().is_empty() && !l.starts_with('#'));
        if body || scripts_text.contains(&rel) {
            continue;
        }
        out(&format!("tidy 빈 문서 지움: {rel}"));
        if !dry {
            let _ = std::fs::remove_file(&f);
        }
        gone.push(rel);
    }
    gone
}

/// tidy [--all] [--dry-run] [<모듈…>]: 끝난 차수의 지시서 절을 한 줄로 줄인다(검토 통과 뒤 · 차수 사이만).
/// --all: 모든 모듈 지시서 + backlog(끝난 줄 · 진행 기록) + 빈 문서. 바뀐 것은 한 커밋으로(--dry-run 이면 보이기만).
pub(crate) fn cmd_tidy(cx: &mut Ctx, a: &[String]) -> Res {
    let dry = a.iter().any(|x| x == "--dry-run");
    let all = a.iter().any(|x| x == "--all");
    let mut mods: Vec<String> = a.iter().filter(|x| !x.starts_with("--")).cloned().collect();
    if all {
        mods = cx.g.names();
    }
    if mods.is_empty() {
        return stop("쓰는 법: pipeline.py tidy [--all] [--dry-run] [<모듈…>]");
    }
    let mut changed = tidy_briefs(cx, &mods, dry, false)?;
    if all {
        changed.extend(tidy_backlog(&cx.root, dry).map_err(Stop::Msg)?);
        changed.extend(tidy_empty_docs(cx, dry));
    }
    if dry || changed.is_empty() {
        out(if changed.is_empty() {
            "바뀐 문서 없음"
        } else {
            "(--dry-run: 쓰지 않았다)"
        });
        return Ok(());
    }
    let mut add = cmd(&["git", "add", "-A", "--"]);
    add.extend(changed.iter().cloned());
    cx.run(&add, &[]);
    let msg = format!(
        "docs: 문서 정리 (pipeline.py tidy)\n\n끝난 차수 절을 한 줄로 줄이고 끝난 기록을 지웠다(전문은 git 기록).{COAUTHOR}"
    );
    let mut c = cmd(&["git", "commit", "-q", "-m", &msg, "--"]);
    c.extend(changed);
    let (code, o) = cx.run(&c, &[]);
    out(&if code == 0 {
        "커밋했다: docs: 문서 정리".to_string()
    } else {
        format!("커밋 실패:\n{o}")
    });
    Ok(())
}
