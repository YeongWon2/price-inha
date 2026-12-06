//! `task` 하위 명령 본체. 쓰기 전에 판정하고(PD47), 막히면 푸는 명령을 알린다(PD38).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use super::progress::{Done, Item, Progress, from_work, next_id};
use super::spec::{self, Spec};
use super::{TaskPaths, active};
use crate::core::args::Args;
use crate::core::proc::{Cmd, tail};
use crate::core::{Repo, git, util};
use crate::model::{self, Graph};

const COAUTHOR: &str = "\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>";

/// `.pipeline/tasks/<id>.json` — 할 일마다 잠근 시험.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct State {
    #[serde(default)]
    tests: BTreeMap<String, Locked>,
    #[serde(default)]
    moved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Locked {
    file: String,
    module: String,
    lock: bool,
    at: String,
}

type R = Result<String, String>;

fn modules(repo: &Repo) -> Result<Vec<String>, String> {
    Ok(Graph::load(repo)?.order)
}

fn load_state(t: &TaskPaths) -> State {
    util::read(&t.state).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save_state(t: &TaskPaths, s: &State) -> Result<(), String> {
    let text = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    util::write(&t.state, &(text + "\n"))
}

/// 시험을 잠근 할 일 번호들(수정 전 훅이 본다).
#[must_use]
pub fn locked_ids(t: &TaskPaths) -> std::collections::BTreeSet<String> {
    load_state(t).tests.into_keys().collect()
}

pub fn load_progress(t: &TaskPaths) -> Result<Progress, String> {
    let text = util::read(&t.progress)
        .map_err(|_| format!("{} 장부가 없어요 — 고치기: 사람 동의 뒤 `cargo pi task fill {}`", t.id, t.id))?;
    Progress::parse(&text).map_err(|e| {
        format!(
            "{} 장부: {e} — 고치기: 완료가 없으면 `cargo pi task fill {} --reset`, 메모는 edit-note · remove-note",
            t.id, t.id
        )
    })
}

fn save_progress(t: &TaskPaths, p: &Progress) -> Result<(), String> {
    util::write(&t.progress, &p.render())
}

/// 할 일 번호로 작업을 찾는다(채운 작업 가운데 하나뿐이어야 한다).
fn task_of_item(repo: &Repo, id: &str) -> Result<(TaskPaths, Progress), String> {
    let mut found = Vec::new();
    for tid in active(repo) {
        let t = TaskPaths::new(repo, &tid);
        let p = load_progress(&t)?;
        if p.find(id).is_some() {
            found.push((t, p));
        }
    }
    match found.len() {
        1 => found.pop().ok_or_else(String::new),
        0 => Err(format!("남은 일에 {id}가 없어요 — `cargo pi task check`로 장부를 봐요")),
        _ => Err(format!("{id}가 여러 작업에 있어요 — 작업은 한 번에 하나만 채워요")),
    }
}

fn valid_id(id: &str) -> bool {
    let b = id.as_bytes();
    id.len() > 11
        && b[..10].iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
        && b[10] == b'-'
        && id[11..].bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

pub fn new(repo: &Repo, mut a: Args) -> R {
    let id = a.next().ok_or("작업 id를 줘요(YYYY-MM-DD-영문-이름)")?;
    if !valid_id(&id) {
        return Err(format!("작업 id 모양: YYYY-MM-DD-영문-이름(소문자 · 숫자 · -) — {id}"));
    }
    let t = TaskPaths::new(repo, &id);
    if t.spec.exists() {
        return Err(format!("{} 가 이미 있어요", util::rel(&repo.root, &t.spec)));
    }
    util::write(&t.spec, include_str!("../../../templates/spec.md"))?;
    Ok(format!(
        "✓ {} 를 만들었어요. 빈칸(<…>)을 채우고 `cargo pi task check {id}` 뒤 사람에게 보여 줘요",
        util::rel(&repo.root, &t.spec)
    ))
}

fn check_one(repo: &Repo, mods: &[String], id: &str) -> Vec<String> {
    let t = TaskPaths::new(repo, id);
    let Ok(text) = util::read(&t.spec) else {
        return vec![format!("[spec-missing] {id}/spec.md가 없어요")];
    };
    let sp = Spec::parse(&text);
    let mut errs = spec::check(&sp, mods);
    if t.progress.exists() {
        match load_progress(&t) {
            Err(e) => errs.push(format!("[progress-shape] {e}")),
            Ok(p) => errs.extend(consistency(&sp, &p, &load_state(&t))),
        }
    }
    errs
}

/// 장부의 할 일이 스펙에 있고, 완료마다 잠근 시험이 있는가.
fn consistency(sp: &Spec, p: &Progress, st: &State) -> Vec<String> {
    let work = sp.work();
    let in_spec = |m: &str, text: &str| work.iter().any(|(wm, items)| wm == m && items.iter().any(|i| i == text));
    let mut out = Vec::new();
    for (_, m, items) in &p.groups {
        for i in items.iter().filter(|i| !in_spec(m, &i.text)) {
            out.push(format!(
                "[progress-scope] {} 는 스펙 작업내용({m})에 없어요 — 스펙에 없는 일은 '확인요청에 남길 것'에 써요",
                i.id
            ));
        }
    }
    for d in &p.done {
        if st.tests.get(&d.id).is_none_or(|l| l.file != d.test) {
            out.push(format!("[progress-done] {} 완료에 잠근 시험 기록이 없어요 — 완료는 `task done`으로만", d.id));
        }
    }
    out
}

pub fn check(repo: &Repo, mut a: Args) -> R {
    let mods = modules(repo)?;
    let ids = a.next().map_or_else(|| super::list(repo), |id| vec![id]);
    if ids.is_empty() {
        return Ok("✓ 작업 문서 없음".into());
    }
    let mut bad = Vec::new();
    for id in &ids {
        bad.extend(check_one(repo, &mods, id).into_iter().map(|e| format!("  {id}: {e}")));
    }
    if bad.is_empty() {
        Ok(format!("✓ 작업 문서 {}개 통과", ids.len()))
    } else {
        Err(format!("작업 문서 검사\n{}", bad.join("\n")))
    }
}

pub fn fill(repo: &Repo, mut a: Args) -> R {
    let reset = a.flag("--reset");
    let id = a.next().ok_or("작업 id를 줘요")?;
    let t = TaskPaths::new(repo, &id);
    let sp = Spec::parse(&util::read(&t.spec)?);
    let errs = spec::check(&sp, &modules(repo)?);
    if !errs.is_empty() {
        return Err(format!("스펙이 판정을 통과하지 않아요 — 고친 뒤 다시\n  {}", errs.join("\n  ")));
    }
    let mut p = from_work(&sp.title, &sp.work());
    if t.progress.exists() {
        if !reset {
            return Err(format!("{id} 장부가 이미 있어요(다시 만들려면 --reset)"));
        }
        keep_done(&t, &mut p);
    }
    save_progress(&t, &p)?;
    Ok(format!(
        "✓ {id}: 남은 일 {}개 — 다음: 할 일마다 시험을 쓰고 `cargo pi task test <번호> <시험 파일>`",
        p.remaining_count()
    ))
}

/// `--reset`: 옛 장부의 완료 · 메모를 살리되, 완료는 잠근 시험이 지금 통과하는 것만 남긴다(PD38).
fn keep_done(t: &TaskPaths, p: &mut Progress) {
    let old = util::read(&t.progress).unwrap_or_default();
    let st = load_state(t);
    let notes = |name: &str| -> Vec<String> {
        let mut on = false;
        old.lines()
            .filter_map(|l| {
                if let Some(h) = l.strip_prefix("## ") {
                    on = h == name;
                    return None;
                }
                if on { l.strip_prefix("- ").map(str::to_string) } else { None }
            })
            .collect()
    };
    p.review = notes("확인요청에 남길 것").into_iter().filter(|n| spec::check_note(n).is_ok()).collect();
    p.decisions = notes("약속과 결정").into_iter().filter(|n| spec::check_note(n).is_ok()).collect();
    for (id, l) in &st.tests {
        let Some((g, k)) = p.find(id) else { continue };
        if !l.lock && run_test(&t.dir, &l.file, &l.module).is_ok() {
            let it = p.groups[g].2.remove(k);
            p.done.push(Done { id: it.id, text: it.text, module: l.module.clone(), test: l.file.clone() });
        }
    }
}

/// 시험 파일 → 돌리는 명령. Rust(`tests/x.rs`, `tests/d/main.rs`)와 화면(`tests/web/*.test.ts`).
fn test_cmd(root: &std::path::Path, file: &str, module: &str) -> Result<Cmd, String> {
    let base = format!("{}/tests/", model::module_dir(module));
    let rest = file.strip_prefix(&base).ok_or_else(|| format!("시험 파일은 {base} 아래여야 해요 — {file}"))?;
    if rest.starts_with("web/") && rest.ends_with(".test.ts") {
        let web = format!("{}/web", model::module_dir(module));
        return Ok(Cmd::new("npm")
            .cwd(&root.join(&web))
            .args(["exec", "--", "vitest", "run"])
            .arg(format!("../tests/{rest}")));
    }
    let target = rest
        .strip_suffix(".rs")
        .filter(|r| !r.contains('/'))
        .or_else(|| rest.strip_suffix("/main.rs"))
        .ok_or_else(|| format!("시험 대상 모양: tests/<이름>.rs 또는 tests/<폴더>/main.rs — {file}"))?;
    Ok(Cmd::new("cargo").cwd(root).args(["test", "-q", "-p", &model::package(module), "--test", target]))
}

fn run_test(task_dir: &std::path::Path, file: &str, module: &str) -> Result<(), String> {
    let root = task_dir.ancestors().nth(3).ok_or("루트를 찾지 못함")?;
    let o = test_cmd(root, file, module)?.run();
    if o.ok() { Ok(()) } else { Err(tail(&o.combined(), 30)) }
}

pub fn test(repo: &Repo, mut a: Args) -> R {
    let lock = a.flag("--lock");
    let id = a.next().ok_or("할 일 번호를 줘요(예: 1-2)")?;
    let file = util::slash(&a.next().ok_or("시험 파일 경로를 줘요")?);
    let (t, p) = task_of_item(repo, &id)?;
    let module = p.module_of(&id).unwrap_or_default();
    if !repo.path(&file).is_file() {
        return Err(format!("시험 파일이 없어요: {file}"));
    }
    let cmd = test_cmd(&repo.root, &file, &module)?;
    if std::path::Path::new(&file).extension().is_some_and(|e| e.eq_ignore_ascii_case("rs")) {
        let build =
            Cmd::new("cargo").cwd(&repo.root).args(["test", "-q", "--no-run", "-p", &model::package(&module)]).run();
        if !build.ok() {
            return Err(format!(
                "{id}: 시험이 컴파일되지 않아요 — 뼈대(todo!())를 두고 다시\n{}",
                tail(&build.combined(), 30)
            ));
        }
    }
    let o = cmd.run();
    match (lock, o.ok()) {
        (false, true) => {
            return Err(format!("{id}: 시험이 이미 통과해요 — red가 아니에요. 아무것도 확인하지 않는 시험인지 봐요"));
        }
        (true, false) => {
            return Err(format!("{id}: 동작 잠금인데 지금 구현에서 실패해요\n{}", tail(&o.combined(), 30)));
        }
        _ => {}
    }
    let mut st = load_state(&t);
    st.tests.insert(id.clone(), Locked { file: file.clone(), module, lock, at: util::now_iso() });
    save_state(&t, &st)?;
    let how = if lock { "지금 통과(동작 잠금)" } else { "실패(red)" };
    Ok(format!("✓ {id}: {file} {how} 확인, 시험을 잠갔어요 — 구현 뒤 `cargo pi task done {id}`"))
}

pub fn done(repo: &Repo, mut a: Args) -> R {
    let id = a.next().ok_or("할 일 번호를 줘요")?;
    let (t, mut p) = task_of_item(repo, &id)?;
    let st = load_state(&t);
    let l = st
        .tests
        .get(&id)
        .ok_or_else(|| format!("{id}: 잠근 시험이 없어요 — 먼저 `cargo pi task test {id} <시험 파일>`"))?;
    run_test(&t.dir, &l.file, &l.module).map_err(|e| format!("{id}: 시험이 아직 실패해요\n{e}"))?;
    let (g, k) = p.find(&id).ok_or("장부에서 할 일을 잃었어요")?;
    let it: Item = p.groups[g].2.remove(k);
    p.done.push(Done { id: it.id, text: it.text, module: l.module.clone(), test: l.file.clone() });
    save_progress(&t, &p)?;
    let left = p.remaining_count();
    Ok(if left == 0 {
        format!(
            "✓ {id} 완료 — 남은 일 없음. 다음: G2 `cargo pi verify --affected`, 검토 뒤 `cargo pi task move {}`",
            t.id
        )
    } else {
        format!("✓ {id} 완료 — 남은 일 {left}개")
    })
}

pub fn add(repo: &Repo, mut a: Args) -> R {
    let module = a.value("--module")?.ok_or("--module <모듈>을 줘요")?;
    let after = a.value("--after")?;
    let first = a.flag("--first");
    let text = a.next().ok_or("더할 문장을 줘요")?;
    spec::check_item(&text)?;
    if !modules(repo)?.contains(&module) {
        return Err(format!("모르는 모듈: {module}"));
    }
    let ids = active(repo);
    let [tid] = ids.as_slice() else {
        return Err("채운 작업이 하나여야 해요(`cargo pi task check`)".into());
    };
    let t = TaskPaths::new(repo, tid);
    let mut p = load_progress(&t)?;
    let new_spec = spec::add_work_item(&util::read(&t.spec)?, &module, &text);
    let errs = spec::check(&Spec::parse(&new_spec), &modules(repo)?);
    if !errs.is_empty() {
        return Err(format!("더하면 스펙이 판정을 어겨요 — 쓰지 않았어요\n  {}", errs.join("\n  ")));
    }
    let g = if let Some(g) = p.groups.iter().position(|(_, m, _)| *m == module) {
        g
    } else {
        let n = p.groups.iter().map(|(n, _, _)| *n).max().unwrap_or(0) + 1;
        p.groups.push((n, module.clone(), Vec::new()));
        p.groups.len() - 1
    };
    let item = Item { id: next_id(&p, p.groups[g].0), text };
    let pos = match (&after, first) {
        (_, true) => 0,
        (Some(x), _) => p.groups[g]
            .2
            .iter()
            .position(|i| i.id == *x)
            .map(|k| k + 1)
            .ok_or_else(|| format!("{module} 묶음에 {x}가 없어요"))?,
        _ => p.groups[g].2.len(),
    };
    let new_id = item.id.clone();
    p.groups[g].2.insert(pos, item);
    if first {
        let grp = p.groups.remove(g);
        p.groups.insert(0, grp);
    }
    util::write(&t.spec, &new_spec)?;
    save_progress(&t, &p)?;
    Ok(format!("✓ {new_id}를 더했어요(스펙 작업내용 · 남은 일). 바뀐 스펙을 사람에게 보여 줘요"))
}

pub fn note(repo: &Repo, sub: &str, mut a: Args) -> R {
    let decision = a.flag("--decision");
    let ids = active(repo);
    let [tid] = ids.as_slice() else {
        return Err("채운 작업이 하나여야 해요".into());
    };
    let t = TaskPaths::new(repo, tid);
    let mut p = load_progress(&t)?;
    let list = if decision { &mut p.decisions } else { &mut p.review };
    let msg = if sub == "note" {
        let mut text = a.next().ok_or("메모 글을 줘요")?;
        spec::check_note(&text)?;
        if decision {
            text = format!("{} {text}", &util::now_iso()[..10]);
        }
        list.push(text);
        format!("✓ 메모 {}번", list.len())
    } else {
        let n: usize = a.next().and_then(|s| s.parse().ok()).ok_or("순번(1부터)을 줘요")?;
        if n == 0 || n > list.len() {
            return Err(format!("순번 {n}이 없어요(1~{})", list.len()));
        }
        if sub == "edit-note" {
            let text = a.next().ok_or("새 글을 줘요")?;
            spec::check_note(&text)?;
            list[n - 1] = text;
            format!("✓ 메모 {n}번을 고쳤어요")
        } else {
            list.remove(n - 1);
            format!("✓ 메모 {n}번을 지웠어요")
        }
    };
    save_progress(&t, &p)?;
    Ok(msg)
}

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
    if !p.decisions.is_empty() {
        let path = repo.path("docs/dev/decisions.md");
        let mut text = util::read(&path)?.trim_end().to_string();
        let _ = write!(text, "\n\n## {date} {} (작업 {id})\n\n", p.title);
        for d in &p.decisions {
            let _ = writeln!(text, "- {d}");
        }
        util::write(&path, &text)?;
    }
    let mut mods: Vec<&String> = p.done.iter().map(|d| &d.module).collect();
    mods.sort();
    mods.dedup();
    for m in mods {
        let n = p.done.iter().filter(|d| &d.module == m).count();
        append_finished(repo, m, &format!("- {date} 작업 {id} {} — 할 일 {n}개", p.title))?;
    }
    st.moved = true;
    save_state(&t, &st)?;
    Ok(format!("✓ {id}: 약속과 결정 · 끝난 일을 옮겼어요 — 다음: `cargo pi task close {id}`"))
}

fn append_finished(repo: &Repo, m: &str, line: &str) -> Result<(), String> {
    let path = repo.path(&format!("docs/dev/modules/{m}.md"));
    let mut text = util::read(&path)?.trim_end().to_string();
    if !text.lines().any(|l| l == "## 끝난 작업") {
        text.push_str("\n\n## 끝난 작업\n");
    }
    text.push('\n');
    text.push_str(line);
    text.push('\n');
    util::write(&path, &text)
}

pub fn close(repo: &Repo, mut a: Args) -> R {
    let id = a.next().ok_or("작업 id를 줘요")?;
    let t = TaskPaths::new(repo, &id);
    if !load_state(&t).moved {
        return Err(format!("{id}: 먼저 `cargo pi task move {id}`"));
    }
    let rel = format!("docs/tasks/{id}");
    git::out(&repo.root, &["rm", "-r", "-q", "--", &rel])?;
    let mut paths = vec![rel, "docs/dev/decisions.md".to_string(), "docs/dev/modules".to_string()];
    paths.retain(|p| repo.path(p).exists() || p.starts_with("docs/tasks/"));
    git::out(&repo.root, &["add", "--", "docs/dev/decisions.md", "docs/dev/modules"])?;
    let msg = format!("docs(tasks): {id} 작업 문서 정리{COAUTHOR}");
    let mut args = vec!["commit", "-q", "-m", &msg, "--"];
    args.extend(paths.iter().map(String::as_str));
    git::out(&repo.root, &args)?;
    let _ = std::fs::remove_file(&t.state);
    Ok(format!("✓ {id}: 작업 문서를 지우는 커밋을 만들었어요"))
}

#[cfg(test)]
mod tests {
    use super::valid_id;

    #[test]
    fn ids() {
        assert!(valid_id("2026-12-06-empty-order"));
        assert!(!valid_id("2026-12-6-x"));
        assert!(!valid_id("2026-12-06-Empty"));
        assert!(!valid_id("2026-12-06-"));
    }
}
