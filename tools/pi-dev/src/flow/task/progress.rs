//! `progress.md` 장부(PD42). 명령만 쓴다: 읽고 → 바꾸고 → 같은 모양으로 다시 쓴다.
//! 파일이 이 모양과 다르면 `parse`가 거절하고 `task check`가 잡는다(사람 · AI가 손으로 고친 것).

use std::fmt::Write as _;

/// 남은 할 일.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub text: String,
}

/// 끝낸 할 일.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    pub id: String,
    pub text: String,
    pub module: String,
    pub test: String,
}

/// 장부 전체.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Progress {
    pub title: String,
    /// (묶음 번호, 모듈, 할 일들) — 위에서부터 한다.
    pub groups: Vec<(u32, String, Vec<Item>)>,
    pub done: Vec<Done>,
    pub review: Vec<String>,
    pub decisions: Vec<String>,
}

const REMAIN_NOTE: &str = "위에서부터 해요. 먼저 할 일이 생기면 위에 끼우고, 있던 일은 아래로 밀려요.";

impl Progress {
    #[must_use]
    pub fn total(&self) -> usize {
        self.remaining_count() + self.done.len()
    }

    #[must_use]
    pub fn remaining_count(&self) -> usize {
        self.groups.iter().map(|(_, _, v)| v.len()).sum()
    }

    /// 남은 할 일을 번호로 찾는다: (묶음 자리, 할 일 자리).
    #[must_use]
    pub fn find(&self, id: &str) -> Option<(usize, usize)> {
        self.groups
            .iter()
            .enumerate()
            .find_map(|(g, (_, _, items))| items.iter().position(|i| i.id == id).map(|k| (g, k)))
    }

    /// 할 일이 속한 모듈.
    #[must_use]
    pub fn module_of(&self, id: &str) -> Option<String> {
        self.find(id).map(|(g, _)| self.groups[g].1.clone())
    }

    /// 끝낸 일까지 넣어 할 일의 모듈을 찾는다 — 사람만 쓰는 `--relock`이 끝낸 일의 시험을 다시 잠글 때.
    #[must_use]
    pub fn module_of_any(&self, id: &str) -> Option<String> {
        self.module_of(id).or_else(|| self.done.iter().find(|d| d.id == id).map(|d| d.module.clone()))
    }

    #[must_use]
    pub fn render(&self) -> String {
        let mut s = format!("# {} 진행\n\n", self.title);
        let current = self.groups.iter().find(|(_, _, v)| !v.is_empty()).map(|(n, m, _)| format!("{n}. {m}"));
        let (total, done) = (self.total(), self.done.len());
        let _ = match current {
            Some(c) => writeln!(s, "> 전체 {total}개 중 {done}개 완료. 지금은 {c}를 하고 있어요.\n"),
            None => writeln!(s, "> 전체 {total}개 중 {done}개 완료. 남은 일이 없어요.\n"),
        };
        let _ = writeln!(s, "## 남은 일\n\n{REMAIN_NOTE}");
        for (n, m, items) in self.groups.iter().filter(|(_, _, v)| !v.is_empty()) {
            let _ = writeln!(s, "\n### {n}. {m}\n");
            for i in items {
                let _ = writeln!(s, "- [ ] {} {}", i.id, i.text);
            }
        }
        s.push_str("\n## 완료\n");
        if !self.done.is_empty() {
            s.push('\n');
        }
        for d in &self.done {
            let _ = writeln!(s, "- [x] {} {} ({})\n  - 검사: `{}`", d.id, d.text, d.module, d.test);
        }
        list(&mut s, "확인요청에 남길 것", &self.review);
        list(&mut s, "약속과 결정", &self.decisions);
        s
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut p = Self::default();
        let mut sec = String::new();
        let mut lines = text.lines().peekable();
        while let Some(line) = lines.next() {
            if let Some(t) = line.strip_prefix("# ") {
                p.title = t.strip_suffix(" 진행").ok_or("제목 줄은 '# <작업 이름> 진행'")?.to_string();
            } else if let Some(t) = line.strip_prefix("## ") {
                t.clone_into(&mut sec);
            } else if let Some(t) = line.strip_prefix("### ") {
                let (n, m) = t.split_once(". ").ok_or_else(|| format!("묶음 머리 모양: {line}"))?;
                let n: u32 = n.parse().map_err(|_| format!("묶음 번호: {line}"))?;
                p.groups.push((n, m.to_string(), Vec::new()));
            } else if let Some(t) = line.strip_prefix("- [ ] ") {
                let (id, text) = t.split_once(' ').ok_or_else(|| format!("할 일 모양: {line}"))?;
                let g = p.groups.last_mut().ok_or("묶음 머리 없이 할 일이 있다")?;
                g.2.push(Item { id: id.into(), text: text.into() });
            } else if let Some(t) = line.strip_prefix("- [x] ") {
                p.done.push(parse_done(t, lines.next())?);
            } else if let Some(t) = line.strip_prefix("- ") {
                match sec.as_str() {
                    "확인요청에 남길 것" => p.review.push(t.to_string()),
                    "약속과 결정" => p.decisions.push(t.to_string()),
                    _ => return Err(format!("'{sec}' 절에 둘 수 없는 줄: {line}")),
                }
            }
        }
        if p.title.is_empty() {
            return Err("제목 줄이 없다".into());
        }
        if p.render() != crate::core::proc::lf(text) {
            return Err("장부 모양이 명령이 쓴 것과 다르다(손으로 고친 흔적)".into());
        }
        Ok(p)
    }
}

fn parse_done(t: &str, next: Option<&str>) -> Result<Done, String> {
    let (id, rest) = t.split_once(' ').ok_or_else(|| format!("완료 모양: {t}"))?;
    let (text, module) =
        rest.strip_suffix(')').and_then(|r| r.rsplit_once(" (")).ok_or_else(|| format!("완료 줄 끝에 (모듈): {t}"))?;
    let test = next
        .and_then(|n| n.strip_prefix("  - 검사: `"))
        .and_then(|n| n.strip_suffix('`'))
        .ok_or_else(|| format!("완료 아래 '  - 검사: `<시험 파일>`' 줄: {t}"))?;
    Ok(Done { id: id.into(), text: text.into(), module: module.into(), test: test.into() })
}

fn list(s: &mut String, name: &str, v: &[String]) {
    let _ = writeln!(s, "\n## {name}");
    if !v.is_empty() {
        s.push('\n');
    }
    for x in v {
        let _ = writeln!(s, "- {x}");
    }
}

/// 스펙 작업내용으로 새 장부를 만든다(`task fill`).
#[must_use]
pub fn from_work(title: &str, work: &[(String, Vec<String>)]) -> Progress {
    let groups = work
        .iter()
        .zip(1u32..)
        .map(|((m, items), n)| {
            let v = items.iter().zip(1u32..).map(|(t, k)| Item { id: format!("{n}-{k}"), text: t.clone() }).collect();
            (n, m.clone(), v)
        })
        .collect();
    Progress { title: title.into(), groups, ..Progress::default() }
}

/// 모듈 묶음에서 다음 번호.
#[must_use]
pub fn next_id(p: &Progress, group: u32) -> String {
    let used = p
        .groups
        .iter()
        .flat_map(|(_, _, v)| v.iter().map(|i| i.id.clone()))
        .chain(p.done.iter().map(|d| d.id.clone()))
        .filter_map(|id| {
            id.split_once('-').and_then(|(g, k)| (g == group.to_string()).then(|| k.parse::<u32>().ok())).flatten()
        })
        .max()
        .unwrap_or(0);
    format!("{group}-{}", used + 1)
}

#[cfg(test)]
mod tests {
    use super::{Done, Progress, from_work, next_id};

    fn sample() -> Progress {
        let mut p = from_work(
            "빈 주문 막기",
            &[("paper".into(), vec!["수량 0은 거절해요.".into(), "이유를 돌려줘요.".into()])],
        );
        p.done.push(Done {
            id: "1-0".into(),
            text: "옛 일".into(),
            module: "paper".into(),
            test: "crates/paper/tests/a.rs".into(),
        });
        p.review.push("메모 하나".into());
        p.decisions.push("2026-12-06 정한 것".into());
        p
    }

    #[test]
    fn render_parse_round_trip() {
        let p = sample();
        let text = p.render();
        assert_eq!(Progress::parse(&text), Ok(p.clone()));
        assert!(text.contains("> 전체 3개 중 1개 완료. 지금은 1. paper를 하고 있어요."));
        assert_eq!(next_id(&p, 1), "1-3");
        assert_eq!(p.find("1-2"), Some((0, 1)));
    }

    /// 끝낸 일은 남은 일 찾기에 없지만, 다시 잠그기용 모듈 찾기에는 있다.
    #[test]
    fn module_of_any_sees_done() {
        let p = sample();
        assert_eq!(p.find("1-0"), None);
        assert_eq!(p.module_of("1-0"), None);
        assert_eq!(p.module_of_any("1-0").as_deref(), Some("paper"));
        assert_eq!(p.module_of_any("1-1").as_deref(), Some("paper"));
        assert_eq!(p.module_of_any("9-9"), None);
    }

    #[test]
    fn hand_edit_is_rejected() {
        let text = sample().render().replace("- [ ] 1-1", "- [x] 1-1");
        assert!(Progress::parse(&text).is_err());
        let extra = sample().render().replace("## 완료\n", "## 완료\n\n| 표 |\n");
        assert!(Progress::parse(&extra).is_err());
    }

    #[test]
    fn empty_progress_round_trip() {
        let p = from_work("끝", &[]);
        assert_eq!(Progress::parse(&p.render()), Ok(p));
    }
}
