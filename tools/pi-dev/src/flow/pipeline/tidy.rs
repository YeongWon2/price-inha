//! 문서 정리(tidy, 2026-11-28 사용자 "코드베이스로 알 수 있는 문서들은 다 제거해" · "하네스에도 문서 정리하는 거 만들어서").
//! 지우지 않는 곳: 설계서 · 결정 · 조사 · 대조표 · 토스 요약 · 키 목록 · 규칙 파일 · 파이프라인 설명 · 작업 문서.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

use super::reconcile::{STUB, sections};
use super::{COAUTHOR, Done, St, b, label, no, s};
use crate::core::{git, util};

const KEEP_DOCS: [&str; 9] = [
    "docs/product/",
    "docs/dev/decisions.md",
    "docs/dev/conformance.md",
    "docs/dev/toss-api-notes.md",
    "docs/dev/keys-needed.md",
    "docs/dev/pipeline.md",
    "docs/dev/modules/",
    "docs/dev/prompts/",
    "docs/tasks/",
];
/// 차수 사이(검토 통과 뒤 · 아직 연 적 없음)에만 지시서를 줄인다.
const TIDY_OK: [&str; 2] = ["todo", "reviewed"];
static LIST_MARK: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^([-*]|\d+[.)])\s+").ok());
static DONE_ITEM: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^\s*- \[[xX]\]").ok());
static OPEN_ITEM: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^\s*- \[ \]").ok());
static BLANKS: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\n{3,}").ok());

fn is(r: &LazyLock<Option<Regex>>, l: &str) -> bool {
    r.as_ref().is_some_and(|x| x.is_match(l))
}

/// (짧은 해시, 제목) 옛것부터, 그리고 해시 → 순번.
fn commit_index(p: &St<'_>) -> (Vec<(String, String)>, BTreeMap<String, usize>) {
    let out = git::run(&p.repo.root, &["log", "--reverse", "--format=%h%x09%s"]).stdout;
    let rows: Vec<(String, String)> =
        out.lines().filter_map(|l| l.split_once('\t')).map(|(h, s)| (h.to_string(), s.to_string())).collect();
    let idx = rows.iter().enumerate().map(|(i, (h, _))| (h.clone(), i)).collect();
    (rows, idx)
}

/// 지시서의 `## ` 머리 줄 → 그 줄을 처음 더한 커밋(짧은 해시).
fn heading_added(p: &St<'_>, path: &str) -> BTreeMap<String, String> {
    let out = git::run(&p.repo.root, &["log", "--reverse", "--format=@@C %h", "-U0", "--", path]).stdout;
    let (mut added, mut cur) = (BTreeMap::new(), String::new());
    for line in out.lines() {
        if let Some(h) = line.strip_prefix("@@C ") {
            cur = h.trim().to_string();
        } else if let Some(x) = line.strip_prefix('+').filter(|x| x.starts_with("## ") && !cur.is_empty()) {
            added.entry(x.to_string()).or_insert_with(|| cur.clone());
        }
    }
    added
}

fn summary(body: &[&str]) -> String {
    for line in body {
        let t = line.trim();
        if t.is_empty() || ["#", "|", "```", ">", "<"].iter().any(|x| t.starts_with(x)) {
            continue;
        }
        let t = LIST_MARK.as_ref().map_or_else(|| t.to_string(), |r| r.replace(t, "").into_owned());
        let t = t.replace("**", "").replace('`', "");
        return if t.chars().count() <= 90 { t } else { format!("{}…", t.chars().take(89).collect::<String>()) };
    }
    "(본문 없음)".into()
}

/// tidy가 바꾸면 안 되는 것: 차수 절이 아닌 절 전부와 머리 줄 순서.
fn fixed_parts(text: &str) -> (String, Vec<(String, String)>) {
    let lines: Vec<&str> = text.split('\n').collect();
    let secs = sections(text);
    let pre = secs.first().map_or_else(|| text.to_string(), |x| lines[..x.1].join("\n"));
    (pre, secs.into_iter().map(|(h, i, e, r)| (h, if r { String::new() } else { lines[i..e].join("\n") })).collect())
}

struct Hist {
    commits: Vec<(String, String)>,
    index: BTreeMap<String, usize>,
    added: BTreeMap<String, String>,
    head: String,
}

/// 옛 차수 절(마지막 차수 절 말고)의 본문을 '- 끝남: …' 한 줄로. (새 글, 줄인 절 수).
fn tidy_text(text: &str, m: &str, path: &str, h: &Hist) -> Result<(String, usize), String> {
    let lines: Vec<&str> = text.split('\n').collect();
    let secs = sections(text);
    let rounds: Vec<&(String, usize, usize, bool)> = secs.iter().filter(|x| x.3).collect();
    let Some(last) = rounds.last().filter(|_| rounds.len() >= 2) else { return Ok((text.to_string(), 0)) };
    let mut order: Vec<usize> =
        rounds.iter().filter_map(|(hd, ..)| h.added.get(hd).and_then(|c| h.index.get(c)).copied()).collect();
    order.sort_unstable();
    let (mut out, mut pos, mut n): (Vec<String>, usize, usize) = (Vec::new(), 0, 0);
    for (hd, i, e, round) in &secs {
        if !round || (hd == &last.0 && *i == last.1) {
            continue;
        }
        let body = &lines[i + 1..*e];
        if body.iter().find(|l| !l.trim().is_empty()).is_some_and(|l| l.starts_with(STUB)) {
            continue;
        }
        let (mut red, mut green) = ("—".to_string(), "—".to_string());
        if let Some(&at) = h.added.get(hd).and_then(|c| h.index.get(c)) {
            let nxt = order.iter().copied().filter(|o| *o > at).min().unwrap_or(h.commits.len()).min(h.commits.len());
            for (hh, subj) in &h.commits[at..nxt] {
                if red == "—" && subj.starts_with(&format!("test({m})")) {
                    red.clone_from(hh);
                }
                if green == "—" && subj.starts_with(&format!("feat({m})")) {
                    green.clone_from(hh);
                }
            }
        }
        let stub =
            format!("{STUB} {} — 커밋 {red}(red) · {green}(green) · 전문: `git show {}:{path}`", summary(body), h.head);
        out.extend(lines[pos..=*i].iter().map(|x| (*x).to_string()));
        out.push(stub);
        out.push(String::new());
        pos = *e;
        n += 1;
    }
    out.extend(lines[pos..].iter().map(|x| (*x).to_string()));
    let new = out.join("\n");
    if fixed_parts(&new) != fixed_parts(text) {
        return Err(format!("tidy 가 차수 절 밖을 바꾸려 했다: {path} — 멈춘다"));
    }
    Ok((new, n))
}

/// 모듈 지시서를 줄인다. 바뀐 경로 목록.
pub fn briefs(p: &mut St<'_>, mods: &[String], dry: bool, commit: bool) -> Result<Vec<String>, (i32, String)> {
    let (commits, index) = commit_index(p);
    let head = git::out(&p.repo.root, &["rev-parse", "--short", "HEAD"]).unwrap_or_default();
    let mut changed = Vec::new();
    for m in mods {
        let d = p.m(m)?.clone();
        let path = format!("docs/dev/modules/{m}.md");
        if !p.repo.path(&path).is_file() {
            continue;
        }
        let st = s(&d, "stage");
        if !TIDY_OK.contains(&st.as_str()) || b(&d, "reconcile") {
            let r = if b(&d, "reconcile") { " · 대조 먼저" } else { "" };
            println!("건너뜀: tidy {m} — 까닭(차수 진행 중: {}{r})", label(&st));
            continue;
        }
        let text = util::read(&p.repo.path(&path)).map_err(|e| (1, e))?;
        let h =
            Hist { commits: commits.clone(), index: index.clone(), added: heading_added(p, &path), head: head.clone() };
        let (new, n) = tidy_text(&text, m, &path, &h).map_err(|e| (1, e))?;
        if n == 0 {
            continue;
        }
        println!(
            "tidy {m}: 옛 차수 절 {n}개를 한 줄로 — {} → {}줄",
            text.matches('\n').count(),
            new.matches('\n').count()
        );
        if !dry {
            util::write(&p.repo.path(&path), &new).map_err(|e| (1, e))?;
            changed.push(path.clone());
            if commit {
                let _ = p.git(&["add", "--", &path]);
                let msg =
                    format!("docs({m}): 지시서 정리\n\n옛 차수 절 {n}개를 한 줄로 줄였다(전문은 git 기록).{COAUTHOR}");
                let _ = p.git(&["commit", "-q", "-m", &msg, "--", &path]);
                println!("커밋했다: docs({m}): 지시서 정리");
            }
        }
    }
    Ok(changed)
}

fn indent(l: &str) -> usize {
    l.chars().count() - l.trim_start().chars().count()
}

/// backlog 글 정리: 끝난 줄(- [x])과 '진행 기록' 절의 기록 글을 지우고, 남은 - [ ]이 없는 절도 지운다.
#[must_use]
pub fn backlog_text(text: &str) -> String {
    let (mut out, mut skip, mut log_sec, mut keep): (Vec<&str>, Option<usize>, bool, Option<usize>) =
        (Vec::new(), None, false, None);
    for line in text.split('\n') {
        if line.starts_with("## ") {
            log_sec = line.starts_with("## 진행 기록");
            skip = None;
            keep = None;
            out.push(line);
            continue;
        }
        let ind = indent(line);
        if let Some(si) = skip {
            if !line.trim().is_empty() && ind > si {
                continue;
            }
            skip = None;
        }
        if is(&DONE_ITEM, line) {
            skip = Some(ind);
            continue;
        }
        if log_sec {
            // 진행 기록 절: 기록 글은 지우고(git이 기록), 그 안의 남은 일(- [ ])과 그 밑줄만 둔다.
            if is(&OPEN_ITEM, line) {
                keep = Some(ind);
                out.push(line);
            } else if keep.is_some_and(|k| !line.trim().is_empty() && ind > k) {
                out.push(line);
            } else {
                keep = None;
            }
            continue;
        }
        out.push(line);
    }
    let text2 = out.join("\n");
    let lines2: Vec<&str> = text2.split('\n').collect();
    let secs = sections(&text2);
    let mut kept: Vec<&str> = secs.first().map_or_else(|| lines2.clone(), |x| lines2[..x.1].to_vec());
    for (_, i, e, _) in &secs {
        let part = &lines2[*i..*e];
        if part.iter().any(|l| is(&OPEN_ITEM, l)) {
            kept.extend_from_slice(part);
        }
    }
    let joined = kept.join("\n");
    let squeezed = BLANKS.as_ref().map_or_else(|| joined.clone(), |r| r.replace_all(&joined, "\n\n").into_owned());
    format!("{}\n", squeezed.trim_end_matches('\n'))
}

fn backlog(p: &St<'_>, dry: bool) -> Vec<String> {
    let path = p.repo.path("docs/dev/backlog.md");
    let Ok(text) = util::read(&path) else { return Vec::new() };
    let new = backlog_text(&text);
    if new == text {
        return Vec::new();
    }
    println!(
        "tidy backlog: {} → {}줄 (끝난 줄 · 진행 기록 지움)",
        text.matches('\n').count(),
        new.matches('\n').count()
    );
    if !dry {
        let _ = util::write(&path, &new);
    }
    vec!["docs/dev/backlog.md".into()]
}

fn files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let x = e.path();
            if x.is_dir() { stack.push(x) } else { out.push(x) }
        }
    }
    out.sort();
    out
}

/// 이름만 남은 · 빈 문서(머리 줄 말고 글이 없는 .md)를 지운다. 지키는 곳과 검사기가 읽는 것은 둔다.
fn empty_docs(p: &St<'_>, dry: bool) -> Vec<String> {
    // 검사기 소스 · 틀(그리고 옮기는 동안 남은 scripts/)이 이름을 부르는 문서는 지우지 않는다.
    let mut refs = String::new();
    for d in ["scripts", "tools/pi-dev/src", "tools/pi-dev/templates"] {
        for f in files(&p.repo.path(d)) {
            refs.push_str(&std::fs::read(&f).map(|x| String::from_utf8_lossy(&x).into_owned()).unwrap_or_default());
            refs.push('\n');
        }
    }
    let mut gone = Vec::new();
    for f in files(&p.repo.path("docs")).into_iter().filter(|f| f.extension().is_some_and(|x| x == "md")) {
        let rel = util::rel(&p.repo.root, &f);
        if KEEP_DOCS.iter().any(|k| rel.starts_with(k)) {
            continue;
        }
        let text = std::fs::read(&f).map(|x| String::from_utf8_lossy(&x).into_owned()).unwrap_or_default();
        if text.lines().any(|l| !l.trim().is_empty() && !l.starts_with('#')) || refs.contains(&rel) {
            continue;
        }
        println!("tidy 빈 문서 지움: {rel}");
        if !dry {
            let _ = std::fs::remove_file(&f);
        }
        gone.push(rel);
    }
    gone
}

/// `tidy [--all] [--dry-run] [<모듈…>]`: 끝난 차수의 지시서 절을 한 줄로 줄인다(검토 통과 뒤 · 차수 사이만).
/// `--all`: 모든 모듈 지시서 + backlog + 빈 문서. 바뀐 것은 한 커밋으로(`--dry-run`이면 보이기만).
pub fn cmd(p: &mut St<'_>, a: &[String]) -> Done {
    let dry = a.iter().any(|x| x == "--dry-run");
    let all = a.iter().any(|x| x == "--all");
    let mut mods: Vec<String> = a.iter().filter(|x| !x.starts_with("--")).cloned().collect();
    if all {
        mods.clone_from(&p.g.order);
    }
    if mods.is_empty() {
        return no("쓰는 법: cargo pi pipeline tidy [--all] [--dry-run] [<모듈…>]");
    }
    let mut changed = briefs(p, &mods, dry, false)?;
    if all {
        changed.extend(backlog(p, dry));
        changed.extend(empty_docs(p, dry));
    }
    if dry || changed.is_empty() {
        println!("{}", if changed.is_empty() { "바뀐 문서 없음" } else { "(--dry-run: 쓰지 않았다)" });
        return Ok(());
    }
    let mut add = vec!["add", "-A", "--"];
    add.extend(changed.iter().map(String::as_str));
    let _ = p.git(&add);
    let msg = format!(
        "docs: 문서 정리 (cargo pi pipeline tidy)\n\n끝난 차수 절을 한 줄로 줄이고 끝난 기록을 지웠다(전문은 git 기록).{COAUTHOR}"
    );
    let mut c = vec!["commit", "-q", "-m", &msg, "--"];
    c.extend(changed.iter().map(String::as_str));
    let o = p.git(&c);
    println!("{}", if o.ok() { "커밋했다: docs: 문서 정리".to_string() } else { format!("커밋 실패:\n{}", o.stdout) });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{backlog_text, summary};

    #[test]
    fn backlog_keeps_open_items() {
        let t = "# 할 일\n\n## A\n- [x] 끝\n  - 밑줄\n- [ ] 남음\n\n## B\n- [x] 끝\n\n## 진행 기록\n기록 글\n- [ ] 안의 남은 일\n  - 그 밑\n";
        assert_eq!(backlog_text(t), "# 할 일\n\n## A\n- [ ] 남음\n\n## 진행 기록\n- [ ] 안의 남은 일\n  - 그 밑\n");
    }

    #[test]
    fn summary_first_line() {
        assert_eq!(summary(&["", "- **굵게** `코드` 말"]), "굵게 코드 말");
        assert_eq!(summary(&["| 표 |"]), "(본문 없음)");
    }
}
