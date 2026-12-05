//! 통과 기록(캐시) .pipeline/cache/passed.json. 옛 affected.py 의 `load_passed` · `record` · `passed`.
//! 모양은 옛것과 같다: `{"<단위>": [{"fp": …, "items": [...], "at": "YYYY-MM-DDTHH:MM:SS"}, …]}` (열쇠 차례 그대로).

use std::path::{Path, PathBuf};

use super::ojson::J;
use super::sys::Ctx;

/// 단위마다 남기는 통과 지문 수.
const KEEP: usize = 40;

/// 통과 기록 파일. `.pipeline/` 은 git 이 무시한다. 지우기: pipeline cache clear.
pub fn passed_path(root: &Path) -> PathBuf {
    root.join(".pipeline/cache/passed.json")
}

fn load(root: &Path) -> J {
    match std::fs::read(passed_path(root)) {
        Ok(b) => J::parse_obj(&String::from_utf8_lossy(&b)),
        Err(_) => J::Obj(Vec::new()),
    }
}

fn entries<'a>(d: &'a J, unit: &str) -> &'a [J] {
    match d.get(unit) {
        Some(J::Arr(v)) => v,
        _ => &[],
    }
}

/// 통과한 검사 단위를 적는다(같은 지문 · 항목의 옛 기록은 지우고 끝에 붙인다).
pub fn record(ctx: &Ctx, unit: &str, fp: &str, items: &[String]) -> Result<(), String> {
    let mut d = load(&ctx.root);
    let want = J::strs(items);
    let mut lst: Vec<J> = entries(&d, unit)
        .iter()
        .filter(|e| !(e.get("fp").and_then(J::as_str) == Some(fp) && e.get("items") == Some(&want)))
        .cloned()
        .collect();
    lst.push(J::Obj(vec![
        ("fp".into(), J::Str(fp.into())),
        ("items".into(), want),
        ("at".into(), J::Str(ctx.local_now())),
    ]));
    let cut = lst.len().saturating_sub(KEEP);
    d.set(unit, J::Arr(lst.split_off(cut)));
    let path = passed_path(&ctx.root);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, d.dump()).map_err(|e| format!("{}: {e}", path.display()))
}

/// 같은 지문으로 통과한 때(글) 또는 None. items 가 있으면 그때 돈 항목이 지금 필요한 것을 다 덮어야 한다('*' 는 전부).
/// 실패는 적지 않으므로(통과만 --record) 실패한 결과를 캐시로 넘기는 일은 없다.
pub fn passed(ctx: &Ctx, unit: &str, fp: &str, items: Option<&[String]>) -> Option<String> {
    if ctx.no_cache {
        return None;
    }
    let d = load(&ctx.root);
    for e in entries(&d, unit).iter().rev() {
        if e.get("fp").and_then(J::as_str) != Some(fp) {
            continue;
        }
        let got: Vec<&str> = match e.get("items") {
            Some(J::Arr(v)) => v.iter().filter_map(J::as_str).collect(),
            _ => Vec::new(),
        };
        let covers = match items {
            None => true,
            Some(want) => got.contains(&"*") || want.iter().all(|w| got.contains(&w.as_str())),
        };
        if covers {
            return Some(match e.get("at") {
                Some(J::Str(s)) => s.clone(),
                _ => "?".to_string(),
            });
        }
    }
    None
}
