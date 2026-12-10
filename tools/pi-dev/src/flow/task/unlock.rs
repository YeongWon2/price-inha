//! 잠긴 시험이 틀렸을 때 에이전트가 까닭을 남기고 잠금을 푼다(사용자 "너가 알아서 동작할 수 있도록").
//! 푼 뒤에는 고쳐서 `task test`로 다시 잠근다. 까닭은 장부의 "확인요청에 남길 것"에 남아 검토 · 커밋에 보인다.

use super::cmd::{R, load_progress, load_state, save_progress, save_state};
use super::{TaskPaths, active};
use crate::core::args::Args;
use crate::core::{Repo, util};

/// `cargo pi task unlock <시험 파일> --why "<까닭>"` — 그 파일을 잠근 남은 일들의 잠금을 푼다.
pub fn unlock(repo: &Repo, mut a: Args) -> R {
    let why = a.value("--why")?.ok_or("까닭을 줘요: --why \"<시험이 왜 틀렸나>\"")?;
    if why.trim().chars().count() < 8 {
        return Err("까닭을 한 문장으로 써요(무엇이 틀렸고 어떻게 고치나)".into());
    }
    let given = util::slash(&a.next().ok_or("시험 파일 경로를 줘요")?);
    let file = crate::flow::hook::rel_path(&repo.root, &given)
        .ok_or_else(|| format!("시험 파일이 저장소 밖이에요: {given}"))?;
    for tid in active(repo) {
        let t = TaskPaths::new(repo, &tid);
        let mut st = load_state(&t);
        let ids: Vec<String> = st.tests.iter().filter(|(_, l)| l.file == file).map(|(k, _)| k.clone()).collect();
        if ids.is_empty() {
            continue;
        }
        let mut p = load_progress(&t)?;
        if let Some(d) = ids.iter().find(|id| p.find(id).is_none()) {
            return Err(format!(
                "{d}: 끝낸 일의 시험이에요 — 끝낸 일의 시험은 풀지 않아요. 새 할 일(`cargo pi task add`)로 시험을 바꿔요"
            ));
        }
        for id in &ids {
            st.tests.remove(id);
        }
        let note = format!("시험 잠금을 풀고 고침: {file} ({}) — {}", ids.join(", "), why.trim());
        p.review.push(note);
        save_progress(&t, &p)?;
        save_state(&t, &st)?;
        let first = ids.first().cloned().unwrap_or_default();
        return Ok(format!(
            "✓ {file} 잠금을 풀었어요({}) — 고친 뒤 할 일마다 `cargo pi task test {first} {file}` (구현이 이미 있으면 --lock). 까닭은 장부 확인요청에 남겼어요",
            ids.join(", ")
        ));
    }
    Err(format!("{file}을 잠근 남은 일이 없어요"))
}
