//! 실행기 기록(`.git/pi-dev/`)을 보는 작은 명령: 검사 캐시 지우기 · 흔들린 시험 목록.

use serde_json::Value;

use crate::core::args::Args;
use crate::core::{Repo, util};

/// `cargo pi cache clear`.
pub fn cache(repo: &Repo, mut a: Args) -> i32 {
    if a.next().as_deref() != Some("clear") {
        println!("쓰는 법: cargo pi cache clear");
        return 2;
    }
    let _ = std::fs::remove_dir_all(repo.state("cache"));
    println!("검사 캐시를 지웠다 (.git/pi-dev/cache)");
    0
}

/// `cargo pi flaky` — 흔들려 다시 돌린 시험을 많은 순으로.
pub fn flaky(repo: &Repo, _a: Args) -> i32 {
    let Some(d) = util::read(&repo.state("flaky.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
    else {
        println!("흔들린 시험 기록 없음");
        return 0;
    };
    let mut rows: Vec<(i64, String, String)> = d
        .iter()
        .map(|(k, v)| {
            let c = v.get("count").and_then(Value::as_i64).unwrap_or(0);
            let last = v
                .get("last")
                .map_or_else(|| "?".to_string(), |x| x.as_str().map_or_else(|| x.to_string(), str::to_string));
            (c, k.clone(), last)
        })
        .collect();
    rows.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (c, k, last) in rows {
        println!("{c:3}번  {k}  (마지막 {last})");
    }
    0
}
