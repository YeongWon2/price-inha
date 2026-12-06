//! 작업을 닫을 때: 코드에 없는 지식(결정 · 원본 근거)을 도메인 문서로 올리고 작업 문서를 지운다.

use std::fmt::Write as _;

use super::TaskPaths;
use super::cmd::{COAUTHOR, R, load_progress, load_state, save_state};
use super::spec::{ORIGIN, Spec};
use crate::core::args::Args;
use crate::core::{DOMAIN, Repo, git, util};

pub fn move_out(repo: &Repo, mut a: Args) -> R {
    let id = a.next().ok_or("작업 id를 줘요")?;
    let t = TaskPaths::new(repo, &id);
    let p = load_progress(&t)?;
    if p.remaining_count() > 0 {
        return Err(format!("{id}: 남은 일이 {}개 있어요", p.remaining_count()));
    }
    let mut st = load_state(&t);
    if st.moved {
        return Ok(format!("✓ {id}: 이미 옮겼어요 — 다음: `cargo pi task close {id}`"));
    }
    let date = &util::now_iso()[..10];
    let decisions: Vec<String> = p.decisions.iter().map(|d| format!("- ({date} · {id}) {d}")).collect();
    append_under(&repo.path(&format!("{DOMAIN}/decisions.md")), DECISIONS_HEAD, &decisions)?;
    let sp = Spec::parse(&util::read(&t.spec).unwrap_or_default());
    let mut mods: Vec<&str> = p.done.iter().map(|d| d.module.as_str()).collect();
    mods.sort_unstable();
    mods.dedup();
    let origins: Vec<String> = sp
        .bullets("원본 동작 근거")
        .iter()
        .filter(|b| {
            ORIGIN.as_ref().is_some_and(|r| r.is_match(b)) && !b.trim_start_matches("- ").starts_with("원본에 없음")
        })
        .map(|b| format!("- ({date} · {id} · {}) {b}", mods.join(" · ")))
        .collect();
    append_under(&repo.path(&format!("{DOMAIN}/origins.md")), ORIGINS_HEAD, &origins)?;
    st.moved = true;
    save_state(&t, &st)?;
    Ok(format!(
        "✓ {id}: 결정 {}개 · 원본 근거 {}개를 {DOMAIN}/에 올렸어요. 바깥 서비스의 새 사실이 있으면 {DOMAIN}/external.md 에 \
         쉬운 말로 더해요(틀: tools/pi-dev/templates/domain/) — 다음: `cargo pi task close {id}`",
        decisions.len(),
        origins.len()
    ))
}

/// 도메인 문서에서 작업이 덧붙이는 절.
const DECISIONS_HEAD: &str = "## 작업에서 정한 것";
const ORIGINS_HEAD: &str = "## 작업에서 더한 근거";

/// `path`의 `head` 절 끝에 줄들을 덧붙인다. 절이 없으면 문서 끝에 만든다. 줄이 없으면 그대로.
fn append_under(path: &std::path::Path, head: &str, lines: &[String]) -> Result<(), String> {
    if lines.is_empty() {
        return Ok(());
    }
    let text = util::read(path)?;
    util::write(path, &insert_under(&text, head, lines))
}

fn insert_under(text: &str, head: &str, lines: &[String]) -> String {
    let mut all: Vec<String> = text.lines().map(str::to_string).collect();
    let at = all.iter().position(|l| l == head);
    let Some(h) = at else {
        let mut out = text.trim_end().to_string();
        let _ = write!(out, "\n\n{head}\n\n");
        for l in lines {
            let _ = writeln!(out, "{l}");
        }
        return out;
    };
    let end = all.iter().skip(h + 1).position(|l| l.starts_with("## ")).map_or(all.len(), |k| h + 1 + k);
    let mut cut = end;
    while cut > h + 1 && all[cut - 1].trim().is_empty() {
        cut -= 1;
    }
    let mut add: Vec<String> = Vec::new();
    if cut == h + 1 || !all[cut - 1].starts_with("- ") {
        add.push(String::new());
    }
    add.extend(lines.iter().cloned());
    if end < all.len() {
        add.push(String::new());
    }
    all.splice(cut..end, add);
    let mut out = all.join("\n");
    out.push('\n');
    out
}

pub fn close(repo: &Repo, mut a: Args) -> R {
    let id = a.next().ok_or("작업 id를 줘요")?;
    let t = TaskPaths::new(repo, &id);
    if !load_state(&t).moved {
        return Err(format!("{id}: 먼저 `cargo pi task move {id}`"));
    }
    let rel = format!("docs/tasks/{id}");
    git::out(&repo.root, &["rm", "-r", "-q", "--", &rel])?;
    let paths = [rel, DOMAIN.to_string()];
    git::out(&repo.root, &["add", "--", DOMAIN])?;
    let msg = format!("docs(tasks): {id} 작업 문서 정리{COAUTHOR}");
    let mut args = vec!["commit", "-q", "-m", &msg, "--"];
    args.extend(paths.iter().map(String::as_str));
    git::out(&repo.root, &args)?;
    let _ = std::fs::remove_file(&t.state);
    Ok(format!("✓ {id}: 작업 문서를 지우는 커밋을 만들었어요"))
}

#[cfg(test)]
mod tests {
    use super::insert_under;

    #[test]
    fn insert_under_heading_keeps_next_section() {
        let doc = "# 정한 것\n\n## 작업에서 정한 것\n\n<!-- 여기 -->\n\n## 끝\n\n- x\n";
        let out = insert_under(doc, "## 작업에서 정한 것", &["- 하나".into()]);
        assert_eq!(out, "# 정한 것\n\n## 작업에서 정한 것\n\n<!-- 여기 -->\n\n- 하나\n\n## 끝\n\n- x\n");
        let again = insert_under(&out, "## 작업에서 정한 것", &["- 둘".into()]);
        assert!(again.contains("- 하나\n- 둘\n\n## 끝"));
    }

    #[test]
    fn insert_under_makes_missing_heading() {
        let out = insert_under("# 문서\n", "## 작업에서 더한 근거", &["- a".into()]);
        assert_eq!(out, "# 문서\n\n## 작업에서 더한 근거\n\n- a\n");
    }
}
