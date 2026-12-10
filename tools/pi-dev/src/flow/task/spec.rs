//! `spec.md` 읽기와 판정(PD41, PD47). 쓰는 명령도 이 판정 함수를 먼저 부른다.

use std::sync::LazyLock;

use regex::Regex;

/// 절 이름(순서대로). `대조` · `흐름`은 있을 때만.
pub const REQUIRED: &[&str] = &["요구사항", "작업내용", "원본 동작 근거", "AI가 정한 것", "기술 참고"];
pub const VERDICTS: &[&str] = &["유지", "고침", "지움", "열어둠"];

static BLANK: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"<[^<>\n]+>").ok());
pub static ORIGIN: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(crate::flow::verify::statics::ORIGIN_RX).ok());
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
        self.section(name).map_or_default(bullets_of)
    }

    /// 작업내용을 `### <모듈>` 묶음으로. 묶음마다 확인 글머리(`~요.`로 끝나고 "N가지" 묶음이 아닌 것)의 길 —
    /// 화면(`#### …`)부터 윗 글머리들을 ` › `로 이은 글. 들여쓰지 않은 글머리만 쓴 옛 명세는 글머리 그대로다.
    #[must_use]
    pub fn work(&self) -> Work {
        let (groups, nodes) = self.outline();
        let mut out: Work = groups.into_iter().map(|g| (g, Vec::new())).collect();
        for n in nodes.iter().filter(|n| n.is_check()) {
            if let Some((_, items)) = out.get_mut(n.group) {
                items.push(n.path.clone());
            }
        }
        out
    }

    /// 작업내용의 모듈 이름들과 글머리 나무(파일 순서).
    #[must_use]
    pub fn outline(&self) -> (Vec<String>, Vec<Node>) {
        let mut groups: Vec<String> = Vec::new();
        let mut nodes: Vec<Node> = Vec::new();
        let mut screen: Option<String> = None;
        // 윗 글머리들: (들여쓰기 칸 수, nodes 번호).
        let mut stack: Vec<(usize, usize)> = Vec::new();
        for line in self.section("작업내용").unwrap_or(&[]) {
            if let Some(m) = line.strip_prefix("### ") {
                groups.push(m.trim().to_string());
                (screen, stack) = (None, Vec::new());
                continue;
            }
            if let Some(s) = line.strip_prefix("#### ") {
                (screen, stack) = (Some(s.trim().to_string()), Vec::new());
                continue;
            }
            let body = line.trim_start_matches([' ', '\t']);
            let (Some(text), Some(group)) = (body.strip_prefix("- "), groups.len().checked_sub(1)) else {
                continue;
            };
            let lead = &line[..line.len() - body.len()];
            let indent = lead.chars().count();
            while stack.last().is_some_and(|(i, _)| *i >= indent) {
                stack.pop();
            }
            let want = stack.last().map_or(0, |(i, _)| i + 2);
            if let Some((_, p)) = stack.last()
                && let Some(parent) = nodes.get_mut(*p)
            {
                parent.children += 1;
            }
            let mut path: Vec<String> = screen.iter().cloned().collect();
            path.extend(stack.iter().filter_map(|(_, i)| nodes.get(*i)).map(|n| n.text.clone()));
            path.push(text.trim().to_string());
            stack.push((indent, nodes.len()));
            nodes.push(Node {
                group,
                text: text.trim().to_string(),
                path: path.join(" › "),
                children: 0,
                indent_ok: !lead.contains('\t') && indent == want,
            });
        }
        (groups, nodes)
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

/// 명세 쓰는 규칙 문서(좋은 예 · 나쁜 예). 판정 글 끝에 붙인다.
pub const RULES_DOC_REL: &str = "templates/spec-rules.md";

static COUNT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(\d+|한|두|세|네|다섯|여섯|일곱|여덟|아홉|열)\s*가지").ok());

/// 작업내용 글머리 하나.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// 모듈 묶음 번호(`outline`의 모듈 이름 차례).
    pub group: usize,
    pub text: String,
    /// 화면(`#### …`)부터 이 글머리까지 ` › `로 이은 글 — 할 일 이름이 된다.
    pub path: String,
    /// 바로 아래 글머리 수.
    pub children: usize,
    /// 윗 글머리보다 두 칸 더(맨 위는 0칸) 탭 없이 들여썼는가.
    pub indent_ok: bool,
}

impl Node {
    /// "N가지"라고 밝힌 가지 수.
    #[must_use]
    pub fn claimed(&self) -> Option<usize> {
        let w = COUNT.as_ref()?.captures(&self.text)?.get(1)?.as_str();
        let words = ["한", "두", "세", "네", "다섯", "여섯", "일곱", "여덟", "아홉", "열"];
        w.parse().ok().or_else(|| words.iter().position(|x| *x == w).map(|i| i + 1))
    }

    /// 가지를 나열하는 묶음 글머리(아래 글머리가 있고 "N가지"를 밝힌 것).
    #[must_use]
    pub fn is_grouping(&self) -> bool {
        self.children > 0 && self.claimed().is_some()
    }

    /// 확인 하나 = 시험 하나인 글머리: 결과(`~요.`)로 끝나고 묶음 글머리가 아니다.
    #[must_use]
    pub fn is_check(&self) -> bool {
        self.text.ends_with("요.") && !self.is_grouping()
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
    let rules_doc = crate::core::kit(RULES_DOC_REL);
    let work = spec.work();
    if work.iter().all(|(_, items)| items.is_empty()) {
        out.push("[spec-work] 작업내용에 '### <모듈>' 아래 글머리가 하나도 없어요".into());
    }
    for (m, _) in &work {
        if !modules.contains(m) {
            out.push(format!("[spec-module] 작업내용의 '### {m}'는 모르는 모듈이에요(모듈 그래프 파일)"));
        }
    }
    for n in &spec.outline().1 {
        if let Err(e) = check_item(&n.text) {
            out.push(format!("[{}", e.replacen(": ", "] ", 1)));
            continue;
        }
        if !n.indent_ok {
            out.push(format!(
                "[spec-indent] 글머리는 윗 글머리보다 두 칸씩 들여써요(탭 없이) — {} · 보기: {rules_doc}",
                n.text
            ));
        }
        if n.children == 0 && !n.text.ends_with("요.") {
            out.push(format!(
                "[spec-leaf] 맨 끝 글머리는 결과를 \"~요.\"로 써요(상황만 있고 결과가 없어요) — {} · 보기: {rules_doc}",
                n.text
            ));
        }
        if let Some(k) = n.claimed()
            && (n.children > 0 || n.text.trim_end_matches('.').ends_with("가지예요"))
            && k != n.children
        {
            out.push(format!(
                "[spec-count] \"{k}가지\"라 했는데 바로 아래 글머리는 {}개예요 — {} · 보기: {rules_doc}",
                n.children, n.text
            ));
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
    let origin = spec.section("원본 동작 근거").map_or_default(|b| b.join("\n"));
    if !ORIGIN.as_ref().is_some_and(|r| r.is_match(&origin)) {
        out.push("[spec-origin] 원본 동작 근거에 \"원본: Hermes · OpenClaw · DeskRPG\" 가운데 따른 것이나 \"원본에 없음\"을 써요(AGENTS 8번)".into());
    }
}

fn check_reconcile(spec: &Spec, out: &mut Vec<String>) {
    for row in spec.reconcile() {
        let path = row.first().cloned().unwrap_or_default();
        let verdict: String = row.get(1).map_or_default(|v| v.split_whitespace().collect());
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
    use super::{Spec, add_work_item, check, check_item, check_note};

    const GOOD: &str = "# 빈 주문 막기\n\n> 팀장이 빈 주문을 보내지 않게 돼요.\n\n## 요구사항\n\n- 수량 0 주문은 거절돼야 해요.\n\n## 작업내용\n\n### paper\n\n- 수량이 0이면 주문을 받지 않고 이유를 돌려줘요.\n\n## 원본 동작 근거\n\n- 원본에 없음\n\n## AI가 정한 것\n\n## 기술 참고\n";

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

    /// 규칙 문서의 좋은 예는 통과하고, 나쁜 예는 밝힌 규칙으로 걸린다 — 문서와 검사기가 어긋나지 않게.
    #[test]
    fn rules_doc_examples_hold() {
        let doc = include_str!("../../../templates/spec-rules.md");
        let mods: Vec<String> = vec!["server".into(), "paper".into()];
        let (mut good, mut bad) = (0, 0);
        let mut lines = doc.lines();
        while let Some(l) = lines.next() {
            let Some(info) = l.strip_prefix("```spec-") else { continue };
            let block: Vec<&str> = lines.by_ref().take_while(|x| !x.starts_with("```")).collect();
            let spec = GOOD.replace("### paper\n\n- 수량이 0이면 주문을 받지 않고 이유를 돌려줘요.", &block.join("\n"));
            let errs = check(&Spec::parse(&spec), &mods);
            if info == "good" {
                assert!(errs.is_empty(), "좋은 예가 걸린다: {errs:?}\n{spec}");
                good += 1;
            } else if let Some(rule) = info.strip_prefix("bad ") {
                assert!(
                    errs.iter().any(|e| e.starts_with(&format!("[{rule}]"))),
                    "나쁜 예({rule})를 못 잡는다: {errs:?}"
                );
                bad += 1;
            }
        }
        assert!(good >= 2 && bad >= 4, "규칙 문서의 예를 못 읽었다 ({good} · {bad})");
    }

    /// 들여쓴 명세의 할 일: `~요.` 글머리마다 하나, 이름은 화면부터 이어진 길, "N가지" 묶음은 빠진다.
    #[test]
    fn nested_work_items_are_paths() {
        let doc = include_str!("../../../templates/spec-rules.md");
        let block: Vec<&str> =
            doc.lines().skip_while(|l| *l != "```spec-good").skip(1).take_while(|l| !l.starts_with("```")).collect();
        let spec = GOOD.replace("### paper\n\n- 수량이 0이면 주문을 받지 않고 이유를 돌려줘요.", &block.join("\n"));
        let w = Spec::parse(&spec).work();
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].0, "server");
        assert_eq!(w[0].1.len(), 9, "{:?}", w[0].1);
        assert_eq!(w[0].1[0], "홈 (/) › 로그인하지 않았으면 › A 단추를 누르면 로그인 창이 열려요.");
        assert_eq!(
            w[0].1[7],
            "홈 (/) › 명단 상태는 네 가지예요. › 불러오지 못하면 다시 시도 단추가 보여요. › 3번 넘게 실패하면 고객센터 안내가 보여요."
        );
        assert!(!w[0].1.iter().any(|i| i.ends_with("네 가지예요.")));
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
