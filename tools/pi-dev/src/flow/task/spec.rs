//! `spec.md` 읽기와 판정(PD41, PD47). 쓰는 명령도 이 판정 함수를 먼저 부른다.

use std::sync::LazyLock;

use regex::Regex;

/// 절 이름(순서대로). `대조` · `흐름`은 있을 때만.
pub const REQUIRED: &[&str] = &["요구사항", "작업내용", "필수 번호", "원본 동작 근거", "AI가 정한 것", "기술 참고"];
pub const VERDICTS: &[&str] = &["유지", "고침", "지움", "열어둠"];

static BLANK: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"<[^<>\n]+>").ok());
static IDS: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\b[A-Z]{1,2}[0-9]+(-[0-9]+)?\b").ok());
static ORIGIN: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"docs/research/[a-z-]+\.md|원본에 없음").ok());
static EVIDENCE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"사용자[^|"“]*["“][^"”]+["”]|결정\s*\d+|지시서\s*\d+차|작업\s*\d{4}-\d{2}-\d{2}-[a-z0-9-]+"#).ok()
});

/// 읽은 스펙.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spec {
    pub title: String,
    pub line: String,
    /// (절 이름, 본문 줄들) — 파일 순서.
    pub sections: Vec<(String, Vec<String>)>,
}

/// 작업내용의 모듈 묶음: (모듈, 글머리들).
pub type Work = Vec<(String, Vec<String>)>;

impl Spec {
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut s = Self::default();
        let mut cur: Option<(String, Vec<String>)> = None;
        let mut fence = false;
        for line in text.lines() {
            if line.starts_with("```") {
                fence = !fence;
            }
            if !fence && let Some(t) = line.strip_prefix("# ") {
                s.title = t.trim().to_string();
            } else if !fence && let Some(t) = line.strip_prefix("> ") {
                if s.line.is_empty() && cur.is_none() {
                    s.line = t.trim().to_string();
                }
            } else if !fence && let Some(t) = line.strip_prefix("## ") {
                if let Some(c) = cur.take() {
                    s.sections.push(c);
                }
                cur = Some((t.trim().to_string(), Vec::new()));
            } else if let Some((_, body)) = cur.as_mut() {
                body.push(line.to_string());
            }
        }
        if let Some(c) = cur {
            s.sections.push(c);
        }
        s
    }

    #[must_use]
    pub fn section(&self, name: &str) -> Option<&[String]> {
        self.sections.iter().find(|(n, _)| n == name).map(|(_, b)| b.as_slice())
    }

    /// 절의 글머리(`- `) 줄들.
    #[must_use]
    pub fn bullets(&self, name: &str) -> Vec<String> {
        self.section(name).map(bullets_of).unwrap_or_default()
    }

    /// 작업내용을 `### <모듈>` 묶음으로.
    #[must_use]
    pub fn work(&self) -> Work {
        let mut out: Work = Vec::new();
        for line in self.section("작업내용").unwrap_or(&[]) {
            if let Some(m) = line.strip_prefix("### ") {
                out.push((m.trim().to_string(), Vec::new()));
            } else if let Some(b) = line.strip_prefix("- ")
                && let Some((_, items)) = out.last_mut()
            {
                items.push(b.trim().to_string());
            }
        }
        out
    }

    /// 대조 표의 줄: [경로, 판정, 근거].
    #[must_use]
    pub fn reconcile(&self) -> Vec<Vec<String>> {
        let Some(body) = self.section("대조") else {
            return Vec::new();
        };
        let rows: Vec<Vec<String>> = body
            .iter()
            .filter(|l| l.trim_start().starts_with('|'))
            .map(|l| l.trim().trim_matches('|').split('|').map(|c| c.trim().to_string()).collect::<Vec<_>>())
            .filter(|cells| !cells.iter().filter(|c| !c.is_empty()).all(|c| is_rule(c)))
            .collect();
        rows.into_iter().skip(1).collect()
    }
}

fn is_rule(c: &str) -> bool {
    let t = c.trim_matches(':');
    !t.is_empty() && t.chars().all(|ch| ch == '-')
}

fn bullets_of(body: &[String]) -> Vec<String> {
    body.iter().filter_map(|l| l.strip_prefix("- ")).map(|b| b.trim().to_string()).collect()
}

/// 글에 틀의 빈칸 꺾쇠(`<…>`)가 남았는가.
#[must_use]
pub fn has_blank(s: &str) -> bool {
    BLANK.as_ref().is_some_and(|r| r.is_match(s))
}

/// 글자 수(한글 한 자 = 1).
#[must_use]
pub fn len(s: &str) -> usize {
    s.chars().count()
}

/// 작업내용 · 할 일 문장 하나가 쓸 수 있는가(쓰기 전 판정, PD47).
pub fn check_item(s: &str) -> Result<(), String> {
    if s.trim().is_empty() {
        return Err("빈 문장".into());
    }
    if has_blank(s) {
        return Err(format!("spec-blank: 틀의 빈칸(<…>)이 남았어요 — {s}"));
    }
    if len(s) > 70 {
        return Err(format!("spec-length: 작업내용은 70자까지예요({}자) — {s}", len(s)));
    }
    Ok(())
}

/// 메모 · 결정 한 줄이 쓸 수 있는가.
pub fn check_note(s: &str) -> Result<(), String> {
    if s.trim().is_empty() {
        return Err("빈 메모".into());
    }
    if has_blank(s) {
        return Err(format!("progress-blank: 꺾쇠(<…>)는 틀의 빈칸으로 보여요. 꺾쇠 없이 써요 — {s}"));
    }
    if s.contains('\n') {
        return Err("메모는 한 줄로 써요".into());
    }
    Ok(())
}

/// 스펙 판정. 어긴 것마다 `[규칙] 무엇` 한 줄.
#[must_use]
pub fn check(spec: &Spec, modules: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    check_head(spec, &mut out);
    for name in REQUIRED {
        if spec.section(name).is_none() {
            out.push(format!("[spec-section] '## {name}' 절이 없어요"));
        }
    }
    for b in spec.bullets("요구사항") {
        if !b.ends_with("야 해요.") {
            out.push(format!("[spec-wording] 요구사항은 \"~야 해요.\"로 끝나요 — {b}"));
        }
        if len(&b) > 70 {
            out.push(format!("[spec-length] 요구사항은 70자까지예요({}자) — {b}", len(&b)));
        }
    }
    check_work(spec, modules, &mut out);
    check_refs(spec, &mut out);
    check_reconcile(spec, &mut out);
    for (name, body) in &spec.sections {
        if name != "흐름" && body.iter().any(|l| has_blank(l)) {
            out.push(format!("[spec-blank] '## {name}'에 틀의 빈칸(<…>)이 남았어요"));
        }
    }
    out
}

fn check_head(spec: &Spec, out: &mut Vec<String>) {
    if spec.title.is_empty() || has_blank(&spec.title) {
        out.push("[spec-blank] 제목(# …)을 써요".into());
    } else if len(&spec.title) > 25 {
        out.push(format!("[spec-length] 제목은 25자까지예요({}자)", len(&spec.title)));
    }
    if spec.line.is_empty() || has_blank(&spec.line) {
        out.push("[spec-blank] 한 줄(> …)을 써요".into());
    } else if !spec.line.ends_with("게 돼요.") {
        out.push(format!("[spec-wording] 한 줄은 \"~게 돼요.\"로 끝나요 — {}", spec.line));
    }
}

fn check_work(spec: &Spec, modules: &[String], out: &mut Vec<String>) {
    let work = spec.work();
    if work.iter().all(|(_, items)| items.is_empty()) {
        out.push("[spec-work] 작업내용에 '### <모듈>' 아래 글머리가 하나도 없어요".into());
    }
    for (m, items) in &work {
        if !modules.contains(m) {
            out.push(format!("[spec-module] 작업내용의 '### {m}'는 모르는 모듈이에요(graph.toml)"));
        }
        for i in items {
            if let Err(e) = check_item(i) {
                out.push(format!("[{}", e.replacen(": ", "] ", 1)));
            }
        }
    }
    let tech = spec.bullets("기술 참고");
    if tech.len() > 3 {
        out.push(format!("[spec-tech] 기술 참고는 큰 변경만 글머리 셋까지예요({}개)", tech.len()));
    }
    for t in &tech {
        if len(t) > 100 {
            out.push(format!("[spec-length] 기술 참고는 100자까지예요({}자) — {t}", len(t)));
        }
    }
}

fn check_refs(spec: &Spec, out: &mut Vec<String>) {
    let ids = spec.section("필수 번호").map(|b| b.join("\n")).unwrap_or_default();
    let has_ids = IDS.as_ref().is_some_and(|r| r.is_match(&ids));
    if !has_ids && !ids.contains("없음") {
        out.push("[spec-ids] 필수 번호에 dev.md 번호나 \"없음\"을 써요".into());
    }
    let origin = spec.section("원본 동작 근거").map(|b| b.join("\n")).unwrap_or_default();
    if !ORIGIN.as_ref().is_some_and(|r| r.is_match(&origin)) {
        out.push("[spec-origin] 원본 동작 근거에 docs/research/<문서>.md 나 \"원본에 없음\"을 써요(AGENTS 8번)".into());
    }
}

fn check_reconcile(spec: &Spec, out: &mut Vec<String>) {
    for row in spec.reconcile() {
        let path = row.first().cloned().unwrap_or_default();
        let verdict: String = row.get(1).map(|v| v.split_whitespace().collect()).unwrap_or_default();
        if !VERDICTS.contains(&verdict.as_str()) {
            out.push(format!(
                "[spec-reconcile] 판정이 넷 가운데 하나가 아니에요 — {path}: '{verdict}' (유지 · 고침 · 지움 · 열어 둠)"
            ));
        } else if verdict == "지움" {
            let ev = row.get(2).cloned().unwrap_or_default();
            if !EVIDENCE.as_ref().is_some_and(|r| r.is_match(&ev)) {
                out.push(format!("[spec-reconcile] 근거 없는 지움 — {path}: 근거 칸에 사용자 \"…\" · 결정 <번호> · 작업 <id> 가운데 하나를 써요"));
            }
        }
    }
}

/// 스펙에서 dev.md 번호들.
#[must_use]
pub fn ids(spec: &Spec) -> Vec<String> {
    let text = spec.section("필수 번호").map(|b| b.join("\n")).unwrap_or_default();
    let mut v: Vec<String> =
        IDS.as_ref().map(|r| r.find_iter(&text).map(|m| m.as_str().to_string()).collect()).unwrap_or_default();
    v.sort();
    v.dedup();
    v
}

/// 작업내용 `### <모듈>` 아래에 글머리를 더한 새 스펙 글.
#[must_use]
pub fn add_work_item(text: &str, module: &str, item: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = Vec::new();
    let (mut in_work, mut in_mod, mut placed) = (false, false, false);
    for (i, line) in lines.iter().enumerate() {
        let next_is_head = lines.get(i + 1).is_none_or(|n| n.starts_with("## ") || n.starts_with("### "));
        out.push((*line).to_string());
        if line.starts_with("## ") {
            in_work = line.trim() == "## 작업내용";
            in_mod = false;
        } else if in_work && let Some(m) = line.strip_prefix("### ") {
            in_mod = m.trim() == module;
        }
        if !placed && in_mod && next_is_head {
            while out.last().is_some_and(|l| l.trim().is_empty()) {
                out.pop();
            }
            out.push(format!("- {item}"));
            out.push(String::new());
            placed = true;
            in_mod = false;
        }
        if !placed && in_work && next_is_head && lines.get(i + 1).is_some_and(|n| n.starts_with("## ")) {
            while out.last().is_some_and(|l| l.trim().is_empty()) {
                out.pop();
            }
            out.extend([String::new(), format!("### {module}"), String::new(), format!("- {item}"), String::new()]);
            placed = true;
        }
    }
    let mut s = out.join("\n");
    s.push('\n');
    s
}

#[cfg(test)]
mod tests {
    use super::{Spec, add_work_item, check, check_item, check_note, ids};

    const GOOD: &str = "# 빈 주문 막기\n\n> 팀장이 빈 주문을 보내지 않게 돼요.\n\n## 요구사항\n\n- 수량 0 주문은 거절돼야 해요.\n\n## 작업내용\n\n### paper\n\n- 수량이 0이면 주문을 받지 않고 이유를 돌려줘요.\n\n## 필수 번호\n\n- E34\n\n## 원본 동작 근거\n\n- 원본에 없음\n\n## AI가 정한 것\n\n## 기술 참고\n";

    fn mods() -> Vec<String> {
        vec!["paper".into(), "store".into()]
    }

    #[test]
    fn good_spec_passes() {
        let s = Spec::parse(GOOD);
        assert_eq!(check(&s, &mods()), Vec::<String>::new());
        assert_eq!(
            s.work(),
            vec![("paper".to_string(), vec!["수량이 0이면 주문을 받지 않고 이유를 돌려줘요.".to_string()])]
        );
        assert_eq!(ids(&s), vec!["E34".to_string()]);
    }

    #[test]
    fn template_fails_with_blanks() {
        let s = Spec::parse(include_str!("../../../templates/spec.md"));
        let errs = check(&s, &mods());
        assert!(errs.iter().any(|e| e.starts_with("[spec-blank]")), "{errs:?}");
        assert!(errs.iter().any(|e| e.starts_with("[spec-module]")), "{errs:?}");
    }

    #[test]
    fn wording_length_module() {
        let bad = GOOD.replace("돼야 해요.", "거절").replace("### paper", "### nope");
        let errs = check(&Spec::parse(&bad), &mods());
        assert!(errs.iter().any(|e| e.starts_with("[spec-wording]")));
        assert!(errs.iter().any(|e| e.starts_with("[spec-module]")));
        assert!(check_item(&"가".repeat(71)).is_err());
        assert!(check_note("경로 <패키지 기준>").is_err());
        assert!(check_note("평문 메모").is_ok());
    }

    #[test]
    fn reconcile_rules() {
        let t = format!(
            "{GOOD}\n## 대조\n\n| 경로 | 판정 | 근거 |\n|---|---|---|\n| a.rs | 지움 | 그냥 |\n| b.rs | 열어 둠 | |\n| c.rs | 지움 | 결정 12 |\n| d.rs | 몰라 | |\n"
        );
        let errs = check(&Spec::parse(&t), &mods());
        assert_eq!(errs.iter().filter(|e| e.starts_with("[spec-reconcile]")).count(), 2, "{errs:?}");
    }

    #[test]
    fn add_item_into_module_or_new_module() {
        let t = add_work_item(GOOD, "paper", "새 확인이에요.");
        assert_eq!(Spec::parse(&t).work()[0].1.len(), 2);
        let t2 = add_work_item(GOOD, "store", "저장 확인이에요.");
        let w = Spec::parse(&t2).work();
        assert_eq!(w.len(), 2);
        assert_eq!(w[1], ("store".to_string(), vec!["저장 확인이에요.".to_string()]));
        assert_eq!(check(&Spec::parse(&t2), &mods()), Vec::<String>::new());
    }
}
