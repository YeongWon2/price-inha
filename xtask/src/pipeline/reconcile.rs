//! 대조(R) 표 (QMIT 결정 1). 지시서의 그 차수 절 아래 "### 대조" 표: 시험 · 문서 경로 | 판정 | 근거.

use super::fix::walk_files;
use super::{Ctx, Res, brief_path, dirs, read};
use regex::Regex;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const VERDICTS: [&str; 4] = ["유지", "고침", "지움", "열어둠"];
/// "지움"의 근거: 사용자 말(따옴표로 옮김) · 결정 번호 · 지시서 확정 항목(차수) 가운데 하나.
const EVIDENCE: &str = r#"사용자[^|"“]*["“][^"”]+["”]|결정\s*\d+|지시서\s*\d+차"#;
const TEST_FN: &str =
    r"#\[(?:tokio::)?test[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)";
/// 차수 절 머리.
pub(crate) const ROUND_RX: &str = r"^## \d+차";
/// tidy 가 줄인 차수 절의 첫 줄.
pub(crate) const STUB: &str = "- 끝남:";

fn rx(p: &str) -> Option<Regex> {
    Regex::new(p).ok()
}

/// 지시서 글에서 "### 대조" 표들. 줄은 칸 목록(첫 줄 머리는 뺀다).
pub(crate) fn reconcile_tables(text: &str) -> Vec<Vec<Vec<String>>> {
    let lines: Vec<&str> = text.lines().collect();
    let sep = rx(r"^:?-+:?$");
    let mut tables = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if line.trim() != "### 대조" {
            continue;
        }
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut j = i + 1;
        // 머리와 표 사이의 빈 줄 · 설명 글은 건너뛴다(다음 머리 전까지).
        while j < lines.len()
            && !(lines[j].trim_start().starts_with('|') || lines[j].trim_start().starts_with('#'))
        {
            j += 1;
        }
        while j < lines.len() && lines[j].trim_start().starts_with('|') {
            let cells: Vec<String> = lines[j]
                .trim()
                .trim_matches('|')
                .split('|')
                .map(|c| c.trim().to_string())
                .collect();
            let all_sep = cells
                .iter()
                .filter(|c| !c.is_empty())
                .all(|c| sep.as_ref().is_some_and(|r| r.is_match(c)));
            if !all_sep {
                rows.push(cells);
            }
            j += 1;
        }
        tables.push(rows.into_iter().skip(1).collect());
    }
    tables
}

/// 지시서의 절(## 머리)들: (머리 줄, 시작 줄, 끝 줄(다음 머리), 차수 절인가). 코드 블록 안은 머리로 보지 않는다.
pub(crate) fn round_sections(text: &str) -> Vec<(String, usize, usize, bool)> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut heads = Vec::new();
    let mut fence = false;
    for (i, line) in lines.iter().enumerate() {
        if line.starts_with("```") {
            fence = !fence;
        }
        if !fence && line.starts_with("## ") {
            heads.push(i);
        }
    }
    let round = rx(ROUND_RX);
    heads
        .iter()
        .enumerate()
        .map(|(k, &i)| {
            let end = heads.get(k + 1).copied().unwrap_or(lines.len());
            let is_round = round.as_ref().is_some_and(|r| r.is_match(lines[i]));
            (lines[i].to_string(), i, end, is_round)
        })
        .collect()
}

/// tidy 가 한 줄로 줄인 차수 절의 머리들.
pub(crate) fn stub_headings(text: &str) -> BTreeSet<String> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut outv = BTreeSet::new();
    for (h, i, end, is_round) in round_sections(text) {
        let first = lines[i + 1..end].iter().find(|l| !l.trim().is_empty());
        if is_round && first.is_some_and(|l| l.starts_with(STUB)) {
            outv.insert(h);
        }
    }
    outv
}

/// (그 표가 든 ## 절의 머리, 표 줄들).
fn tables_with_heading(text: &str) -> Vec<(String, Vec<Vec<String>>)> {
    let secs = round_sections(text);
    let rows_all = reconcile_tables(text);
    let mut outv = Vec::new();
    let mut k = 0;
    for (i, line) in text.split('\n').enumerate() {
        if line.trim() == "### 대조" {
            let h = secs
                .iter()
                .find(|(_, s0, e0, _)| *s0 < i && i < *e0)
                .map(|s| s.0.clone())
                .unwrap_or_default();
            outv.push((h, rows_all.get(k).cloned().unwrap_or_default()));
            k += 1;
        }
    }
    outv
}

/// GR: 이번 차수의 대조 표가 있고, 판정이 넷 가운데 하나이고, "지움" 줄마다 근거가 적혔는가 (형식 검사).
/// "표가 하나 늘었다"는 다시 연 때(reopen_at)의 지시서와 센다. 그 사이 tidy 가 줄인 옛 차수 절의 표는 옛 수에서 뺀다.
pub(crate) fn check_reconcile(cx: &Ctx, m: &str) -> Res<(i32, String)> {
    let bp = brief_path(m);
    let text = read(&cx.root.join(&bp))?;
    let tables = reconcile_tables(&text);
    let mut before = 0;
    if let Some(at) = cx.text(m, "reopen_at").filter(|s| !s.is_empty()) {
        let (_, old) = cx.git(&["show", &format!("{at}:{bp}")]);
        let stubs = stub_headings(&text);
        before = tables_with_heading(&old)
            .iter()
            .filter(|(h, _)| !stubs.contains(h))
            .count();
    }
    let last = tables.last().filter(|t| !t.is_empty());
    let Some(last) = last.filter(|_| tables.len() > before) else {
        return Ok((
            1,
            format!(
                "✗ 대조 표 없음 — 고치기: {bp} 의 이번 차수 절 아래 '### 대조' 표(시험 · 문서 경로 | 판정 | 근거)를 쓴다. \
                 다시 연(reopen) 때의 지시서보다 표가 하나 늘어야 한다 — reopen 전에 써서 커밋한 표는 이번 차수 표로 \
                 세지 않으니 reopen 뒤에 쓴다\nGR 실패: {m}"
            ),
        ));
    };
    let evidence = rx(EVIDENCE);
    let mut outv = Vec::new();
    let mut bad = false;
    for row in last {
        let cell = |i: usize| row.get(i).cloned().unwrap_or_default();
        let (path, verdict, why) = (cell(0), cell(1), cell(2));
        let v = verdict.replace(' ', "");
        if !VERDICTS.contains(&v.as_str()) {
            outv.push(format!("✗ 판정이 넷 가운데 하나가 아니다 — {path}: '{verdict}' (유지 · 고침 · 지움 · 열어 둠)"));
            bad = true;
        } else if v == "지움" && !evidence.as_ref().is_some_and(|r| r.is_match(&why)) {
            outv.push(format!(
                "✗ 근거 없는 지움 — {path}: 근거 칸에 사용자 \"…\" · 결정 <번호> · 지시서 <N>차 가운데 하나를 적는다"
            ));
            bad = true;
        }
    }
    outv.push(format!(
        "{}: {m} (대조 {}줄)",
        if bad { "GR 실패" } else { "GR 통과" },
        last.len()
    ));
    Ok((i32::from(bad), outv.join("\n")))
}

/// 시험 파일의 시험 함수 이름들.
fn test_fns(path: &str, body: &str) -> BTreeSet<String> {
    if !path.ends_with(".rs") {
        return BTreeSet::new();
    }
    rx(TEST_FN)
        .map(|r| r.captures_iter(body).map(|c| c[1].to_string()).collect())
        .unwrap_or_default()
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// 글 안에 이름이 낱말로(앞뒤가 글자 · 숫자 · _ 가 아니게)있는가.
fn has_word(hay: &str, name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    hay.match_indices(name).any(|(i, _)| {
        let before = hay[..i].chars().next_back();
        let after = hay[i + name.len()..].chars().next();
        !before.is_some_and(is_word) && !after.is_some_and(is_word)
    })
}

/// red 태그 이전 판(base) 대비 지운 시험 파일 · 시험 함수 가운데 대조 표의 "지움"에 없는 것.
pub(crate) fn unlisted_deletions(cx: &Ctx, m: &str, base: &str) -> Res<Vec<String>> {
    let tdirs: Vec<String> = dirs(m).iter().map(|x| format!("{x}/tests")).collect();
    let mut args = vec![
        "-c",
        "core.quotePath=false",
        "ls-tree",
        "-r",
        "-z",
        "--name-only",
        base,
        "--",
    ];
    args.extend(tdirs.iter().map(String::as_str));
    let (_, names) = cx.git(&args);
    let mut old: Vec<(String, BTreeSet<String>)> = Vec::new();
    for f in names.split('\0').filter(|f| !f.is_empty()) {
        let (_, body) = cx.git(&["show", &format!("{base}:{f}")]);
        old.push((f.to_string(), test_fns(f, &body)));
    }
    let mut now: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for x in &tdirs {
        for f in walk_files(&cx.root.join(x)) {
            let rel = f
                .strip_prefix(&cx.root)
                .unwrap_or(&f)
                .to_string_lossy()
                .replace('\\', "/");
            let body = std::fs::read(&f)
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default();
            let fns = test_fns(&rel, &body);
            now.insert(rel, fns);
        }
    }
    let text = read(&cx.root.join(brief_path(m)))?;
    let tables = reconcile_tables(&text);
    let listed: Vec<String> = tables
        .last()
        .map(|t| {
            t.iter()
                .filter(|r| r.len() > 1 && r[1].replace(' ', "") == "지움")
                .map(|r| r[0].clone())
                .collect()
        })
        .unwrap_or_default();
    let left: BTreeSet<String> = now.values().flatten().cloned().collect();
    let kept_fns: BTreeSet<String> = old
        .iter()
        .filter(|(f, _)| now.contains_key(f))
        .flat_map(|(_, fns)| fns.iter().cloned())
        .collect();
    let mut miss: Vec<String> = old
        .iter()
        .filter(|(f, _)| !now.contains_key(f))
        .filter(|(f, _)| !listed.iter().any(|c| c.contains(f.as_str())))
        .map(|(f, _)| f.clone())
        .collect();
    miss.extend(
        kept_fns
            .difference(&left)
            .filter(|f| !listed.iter().any(|c| has_word(c, f)))
            .cloned(),
    );
    Ok(miss)
}

/// 같은 실패인지 가리는 지문: ✗ 줄의 " — " 앞부분을 정렬해 SHA-256.
pub(crate) fn fail_sig(out: &str) -> String {
    let mut keys: Vec<&str> = out
        .lines()
        .filter(|l| l.starts_with('✗'))
        .map(|l| l.split(" — ").next().unwrap_or(""))
        .collect();
    keys.sort();
    hex::encode(Sha256::digest(keys.join("\n").as_bytes()))
}
