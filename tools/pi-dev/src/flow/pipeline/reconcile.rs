//! 대조(R) 표(QMIT 결정 1)와 지시서 절. 지시서의 그 차수 절 아래 "### 대조" 표: 시험 · 문서 경로 | 판정 | 근거.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use super::{St, s};
use crate::core::{git, util};

const VERDICTS: [&str; 4] = ["유지", "고침", "지움", "열어둠"];
/// "지움"의 근거: 사용자 말(따옴표로 옮김) · 결정 번호 · 지시서 확정 항목(차수) 가운데 하나.
static EVIDENCE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"사용자[^|"“]*["“][^"”]+["”]|결정\s*\d+|지시서\s*\d+차"#).ok());
static TEST_FN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"#\[(?:tokio::)?test[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)").ok()
});
static ROUND_RX: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^## \d+차").ok());
static DASHES: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^:?-+:?$").ok());
pub const STUB: &str = "- 끝남:";

fn brief(m: &str) -> String {
    format!("docs/dev/modules/{m}.md")
}

/// 지시서 글에서 "### 대조" 표들. 줄은 [경로, 판정, 근거] 칸(첫 줄 머리는 뺀다).
#[must_use]
pub fn tables(text: &str) -> Vec<Vec<Vec<String>>> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if line.trim() != "### 대조" {
            continue;
        }
        let mut j = i + 1;
        // 머리와 표 사이의 빈 줄 · 설명 글은 건너뛴다(다음 머리 전까지).
        while j < lines.len() && !(lines[j].trim_start().starts_with('|') || lines[j].trim_start().starts_with('#')) {
            j += 1;
        }
        let mut rows = Vec::new();
        while j < lines.len() && lines[j].trim_start().starts_with('|') {
            let cells: Vec<String> =
                lines[j].trim().trim_matches('|').split('|').map(|c| c.trim().to_string()).collect();
            let rule = cells.iter().filter(|c| !c.is_empty()).all(|c| DASHES.as_ref().is_some_and(|r| r.is_match(c)));
            if !rule {
                rows.push(cells);
            }
            j += 1;
        }
        out.push(rows.into_iter().skip(1).collect());
    }
    out
}

/// 지시서의 절(`## ` 머리)들: (머리 줄, 시작 줄 번호, 끝 줄 번호(다음 머리), 차수 절인가). 코드 블록 안은 머리로 보지 않는다.
#[must_use]
pub fn sections(text: &str) -> Vec<(String, usize, usize, bool)> {
    let lines: Vec<&str> = text.split('\n').collect();
    let (mut heads, mut fence) = (Vec::new(), false);
    for (i, l) in lines.iter().enumerate() {
        if l.starts_with("```") {
            fence = !fence;
        }
        if !fence && l.starts_with("## ") {
            heads.push(i);
        }
    }
    heads
        .iter()
        .enumerate()
        .map(|(k, &i)| {
            let end = heads.get(k + 1).copied().unwrap_or(lines.len());
            let round = ROUND_RX.as_ref().is_some_and(|r| r.is_match(lines[i]));
            (lines[i].to_string(), i, end, round)
        })
        .collect()
}

/// tidy가 한 줄로 줄인 차수 절의 머리들.
fn stub_headings(text: &str) -> BTreeSet<String> {
    let lines: Vec<&str> = text.split('\n').collect();
    sections(text)
        .into_iter()
        .filter(|(_, i, end, round)| {
            *round && lines[i + 1..*end].iter().find(|l| !l.trim().is_empty()).is_some_and(|l| l.starts_with(STUB))
        })
        .map(|(h, ..)| h)
        .collect()
}

/// (그 표가 든 `##` 절의 머리, 표 줄들).
fn tables_with_heading(text: &str) -> Vec<(String, Vec<Vec<String>>)> {
    let secs = sections(text);
    let mut all = tables(text).into_iter();
    let mut out = Vec::new();
    for (i, line) in text.split('\n').enumerate() {
        if line.trim() == "### 대조" {
            let h = secs.iter().find(|(_, s0, e0, _)| *s0 < i && i < *e0).map(|x| x.0.clone()).unwrap_or_default();
            out.push((h, all.next().unwrap_or_default()));
        }
    }
    out
}

/// GR: 이번 차수의 대조 표가 있고, 판정이 넷 가운데 하나이고, "지움" 줄마다 근거가 적혔는가(형식 검사).
/// "표가 하나 늘었다"는 다시 연 때(`reopen_at`)의 지시서와 센다. tidy가 줄인 옛 차수 절의 표는 옛 표 수에서 뺀다.
pub fn check_reconcile(p: &St<'_>, m: &str, d: &Map<String, Value>) -> (i32, String) {
    let path = brief(m);
    let text = util::read(&p.repo.path(&path)).unwrap_or_default();
    let tabs = tables(&text);
    let mut before = 0;
    let at = s(d, "reopen_at");
    if !at.is_empty() {
        let old = git::run(&p.repo.root, &["show", &format!("{at}:{path}")]).stdout;
        let stubs = stub_headings(&text);
        before = tables_with_heading(&old).iter().filter(|(h, _)| !stubs.contains(h)).count();
    }
    let Some(last) = tabs.last().filter(|t| tabs.len() > before && !t.is_empty()) else {
        return (
            1,
            format!(
                "✗ 대조 표 없음 — 고치기: {path} 의 이번 차수 절 아래 '### 대조' 표(시험 · 문서 경로 | 판정 | 근거)를 쓴다. 다시 연(reopen) 때의 지시서보다 표가 하나 늘어야 한다 — reopen 전에 써서 커밋한 표는 이번 차수 표로 세지 않으니 reopen 뒤에 쓴다\nGR 실패: {m}"
            ),
        );
    };
    let (mut out, mut bad) = (Vec::new(), false);
    for row in last {
        let cell = |i: usize| row.get(i).cloned().unwrap_or_default();
        let (path, verdict, why) = (cell(0), cell(1), cell(2));
        let v = verdict.replace(' ', "");
        if !VERDICTS.contains(&v.as_str()) {
            out.push(format!("✗ 판정이 넷 가운데 하나가 아니다 — {path}: '{verdict}' (유지 · 고침 · 지움 · 열어 둠)"));
            bad = true;
        } else if v == "지움" && !EVIDENCE.as_ref().is_some_and(|r| r.is_match(&why)) {
            out.push(format!(
                "✗ 근거 없는 지움 — {path}: 근거 칸에 사용자 \"…\" · 결정 <번호> · 지시서 <N>차 가운데 하나를 적는다"
            ));
            bad = true;
        }
    }
    out.push(format!("{}: {m} (대조 {}줄)", if bad { "GR 실패" } else { "GR 통과" }, last.len()));
    (i32::from(bad), out.join("\n"))
}

/// {시험 파일: 시험 함수 이름들}.
fn inventory(files: BTreeMap<String, String>) -> BTreeMap<String, BTreeSet<String>> {
    files
        .into_iter()
        .map(|(f, body)| {
            let fns = if f.ends_with(".rs") {
                TEST_FN
                    .iter()
                    .flat_map(|r| r.captures_iter(&body).map(|c| c[1].to_string()).collect::<Vec<_>>())
                    .collect()
            } else {
                BTreeSet::new()
            };
            (f, fns)
        })
        .collect()
}

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `(?<!\w)name(?!\w)`.
fn has_word(hay: &str, name: &str) -> bool {
    hay.match_indices(name).any(|(i, _)| {
        let before = hay[..i].chars().next_back().is_some_and(word);
        let after = hay[i + name.len()..].chars().next().is_some_and(word);
        !before && !after
    })
}

/// red 태그 이전 판(base) 대비 지운 시험 파일 · 시험 함수 가운데 대조 표의 "지움"에 없는 것.
pub fn unlisted_deletions(p: &St<'_>, m: &str, base: &str) -> Vec<String> {
    let tdir = format!("crates/{m}/tests");
    let names = git::run(&p.repo.root, &["ls-tree", "-r", "-z", "--name-only", base, "--", &tdir]).stdout;
    let old = inventory(
        names
            .split('\0')
            .filter(|f| !f.is_empty())
            .map(|f| (f.to_string(), git::run(&p.repo.root, &["show", &format!("{base}:{f}")]).stdout))
            .collect(),
    );
    let mut now_files = BTreeMap::new();
    let mut stack = vec![p.repo.path(&tdir)];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let x = e.path();
            if x.is_dir() {
                stack.push(x);
            } else {
                let body = std::fs::read(&x).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
                now_files.insert(util::rel(&p.repo.root, &x), body);
            }
        }
    }
    let now = inventory(now_files);
    let text = util::read(&p.repo.path(&brief(m))).unwrap_or_default();
    let tabs = tables(&text);
    let listed: Vec<String> = tabs
        .last()
        .map(|t| t.iter().filter(|r| r.len() > 1 && r[1].replace(' ', "") == "지움").map(|r| r[0].clone()).collect())
        .unwrap_or_default();
    let left: BTreeSet<&String> = now.values().flatten().collect();
    let gone_fns: BTreeSet<&String> = old
        .iter()
        .filter(|(f, _)| now.contains_key(*f))
        .flat_map(|(_, fns)| fns)
        .filter(|x| !left.contains(x))
        .collect();
    let mut miss: Vec<String> = old
        .keys()
        .filter(|f| !now.contains_key(*f))
        .filter(|f| !listed.iter().any(|c| c.contains(f.as_str())))
        .cloned()
        .collect();
    miss.extend(gone_fns.into_iter().filter(|x| !listed.iter().any(|c| has_word(c, x))).cloned());
    miss
}

#[cfg(test)]
mod tests {
    use super::{has_word, sections, tables};

    #[test]
    fn reads_table_after_note() {
        let t =
            "## 3차\n### 대조\n\n설명 줄\n| 경로 | 판정 | 근거 |\n|---|:-:|---|\n| a.rs | 지움 | 결정 3 |\n\n## 4차\n";
        let x = tables(t);
        assert_eq!(x.len(), 1);
        assert_eq!(x[0], vec![vec!["a.rs".to_string(), "지움".into(), "결정 3".into()]]);
        let s = sections(t);
        assert_eq!(s.len(), 2);
        assert!(s[0].3 && s[1].3);
    }

    #[test]
    fn word_boundary() {
        assert!(has_word("tests/a.rs::keeps_it", "keeps_it"));
        assert!(!has_word("keeps_it_long", "keeps_it"));
    }
}
