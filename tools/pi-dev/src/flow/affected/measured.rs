//! 실측으로 고르기(2026-12-08 결정 24, QMIT 07 "실측으로 고르기"): 항목 이름 도달(결정 13)이 고른 시험 대상 중
//! 측정 기록으로 "바뀐 줄을 한 번도 지나지 않는다"가 증명된 대상을 뺀다.
//!
//! - 기록: 시험 대상마다 `cargo pi measure`가 `-C instrument-coverage`로 돌려 남긴다 — 파일마다 그때의 blob,
//!   지나간 함수의 줄 범위(`hit`), 모든 함수의 줄 범위(`all`). 자리는 git 공용 폴더 `pi-dev/test-map/<모듈>/<대상>.json`.
//! - 판정: 바뀐 줄 덩어리를 기록의 줄 번호로 놓고, 지나간 함수에 걸치거나 함수 밖이면(구조체 · 상수 · `use`)
//!   닿는다. 주석 · 빈 줄만 바뀐 덩어리는 보지 않는다. 두 갈래를 모두 본다:
//!   ① 이번 변경 중 측정 전에 들어간 것 — 기준 blob → 기록 blob 차이의 새 쪽 줄,
//!   ② 측정 뒤 쌓인 것(이번 변경 포함) — 기록 blob → 지금 blob 차이의 옛 쪽 줄.
//! - 모르면 뺀다지 않는다: 기록이 없거나 · 바뀐 파일이 기록에 없거나 · 옛 blob을 못 읽으면 그 대상은 이름 도달대로 돈다.
//!   기록 뒤의 변경까지 함께 보므로 기록이 낡아도 안전하다 — 낡을수록 덜 뺄 뿐이다. 기록은 사람이 다시 잰다.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::{Repo, git, util};

/// 시험 대상 하나의 측정 기록.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// 잰 때(사람이 읽는 글).
    pub at: String,
    /// 저장소 기준 경로(`crates/...`) → 그 파일의 기록.
    pub files: BTreeMap<String, FileRec>,
}

/// 파일 하나: 잴 때의 blob, 지나간 함수 · 모든 함수의 줄 범위(1부터, 끝 포함).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRec {
    pub blob: String,
    pub hit: Vec<(u32, u32)>,
    pub all: Vec<(u32, u32)>,
}

/// 바뀐 줄 덩어리(한쪽 글 기준): `start`부터 `len`줄(0이면 `start` 줄 뒤에 끼움).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hunk {
    pub start: u32,
    pub len: u32,
    /// 지우고 더한 줄이 모두 주석 · 빈 줄.
    pub trivia: bool,
}

/// 기록 자리: git 공용 폴더 `pi-dev/test-map/`.
#[must_use]
pub fn dir(repo: &Repo) -> PathBuf {
    crate::flow::heavy::shared_dir(repo).join("test-map")
}

/// 덩어리 줄 번호를 어느 쪽 글로 읽나.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Old,
    New,
}

/// `git diff -U0` 출력 → `side` 글 기준 덩어리들.
#[must_use]
pub fn hunks(diff: &str, side: Side) -> Vec<Hunk> {
    let mut out: Vec<Hunk> = Vec::new();
    for l in diff.lines() {
        if let Some(rest) = l.strip_prefix("@@ -") {
            let mut parts = rest.split_whitespace();
            let old = parts.next().unwrap_or("");
            let new = parts.next().and_then(|x| x.strip_prefix('+')).unwrap_or("");
            let pick = if side == Side::Old { old } else { new };
            let (s, n) = pick.split_once(',').unwrap_or((pick, "1"));
            let (Ok(start), Ok(len)) = (s.parse(), n.parse()) else { continue };
            out.push(Hunk { start, len, trivia: true });
        } else if let Some(h) = out.last_mut()
            && (l.starts_with('-') || l.starts_with('+'))
            && !l.starts_with("---")
            && !l.starts_with("+++")
        {
            let t = l[1..].trim();
            if !(t.is_empty() || t.starts_with("//")) {
                h.trivia = false;
            }
        }
    }
    out
}

/// 덩어리가 이 파일 기록에서 시험에 닿는가: 지나간 함수에 걸치거나, 어느 함수 안에도 다 들지 않는다(함수 밖).
#[must_use]
pub fn touches(rec: &FileRec, h: &Hunk) -> bool {
    if h.trivia {
        return false;
    }
    // 끼움(len 0)은 앞뒤 줄 사이 — 두 줄 모두 같은 함수 안이어야 함수 안이다.
    let (a, b) = if h.len == 0 { (h.start, h.start + 1) } else { (h.start, h.start + h.len - 1) };
    let overlaps = |&(s, e): &(u32, u32)| a <= e && s <= b;
    let inside = |&(s, e): &(u32, u32)| s <= a && b <= e;
    rec.hit.iter().any(overlaps) || !rec.all.iter().any(inside)
}

/// 이번 검사에서 쓰는 기록 · 지금 blob · 차이 캐시.
pub struct Store {
    root: PathBuf,
    dir: PathBuf,
    /// 지금 작업 트리의 `crates/` 경로 → blob.
    now: BTreeMap<String, String>,
    /// 기준 커밋의 `crates/` 경로 → blob.
    base: BTreeMap<String, String>,
    records: HashMap<(String, String), Option<Record>>,
    diffs: HashMap<(String, String, bool), Option<Vec<Hunk>>>,
}

impl Store {
    /// 작업 트리 `tree`(`fp::work_tree`)와 기준 커밋 `start`의 blob을 읽는다.
    /// 기록 폴더가 없으면 `None` — 아무것도 빼지 않는다.
    #[must_use]
    pub fn open(repo: &Repo, tree: &str, start: &str) -> Option<Self> {
        let dir = dir(repo);
        if tree.is_empty() || start.is_empty() || !dir.is_dir() {
            return None;
        }
        let (now, base) = (blobs(&repo.root, tree), blobs(&repo.root, start));
        Some(Self { root: repo.root.clone(), dir, now, base, records: HashMap::new(), diffs: HashMap::new() })
    }

    #[cfg(test)]
    fn with(root: &Path, dir: &Path, now: BTreeMap<String, String>, base: BTreeMap<String, String>) -> Self {
        Self {
            root: root.to_path_buf(),
            dir: dir.to_path_buf(),
            now,
            base,
            records: HashMap::new(),
            diffs: HashMap::new(),
        }
    }

    fn record(&mut self, m: &str, t: &str) -> Option<Record> {
        let (dir, key) = (&self.dir, (m.to_string(), t.to_string()));
        self.records
            .entry(key)
            .or_insert_with(|| {
                let text = util::read(&dir.join(m).join(format!("{t}.json"))).ok()?;
                serde_json::from_str(&text).ok()
            })
            .clone()
    }

    fn diff(&mut self, old: &str, new: &str, side: Side) -> Option<Vec<Hunk>> {
        let root = &self.root;
        self.diffs
            .entry((old.to_string(), new.to_string(), side == Side::New))
            .or_insert_with(|| {
                let o = git::run(root, &["diff", "-U0", "--no-color", "--no-ext-diff", old, new]);
                o.ok().then(|| hunks(&o.stdout, side))
            })
            .clone()
    }

    /// 모듈 `m`의 시험 대상 `t`가 바뀐 곳에 닿지 않음이 기록으로 증명되는가. `changed`는 이번에 바뀐 `crates/` Rust 파일.
    pub fn untouched(&mut self, m: &str, t: &str, changed: &[String]) -> bool {
        let Some(rec) = self.record(m, t) else { return false };
        // ① 이번 변경 중 측정 전에 들어간 것: 기준 → 기록(새 쪽 = 기록의 줄 번호).
        for f in changed {
            if !rec.files.contains_key(f) && other_target_root(f, t) {
                continue; // 다른 시험 대상의 뿌리 파일은 이 바이너리에 들지 않는다
            }
            // 이 대상의 바이너리에 함수가 없는 파일(형 · 상수만 있을 수 있음) · 새 파일은 이름 도달에 맡긴다.
            let (Some(fr), Some(b)) = (rec.files.get(f), self.base.get(f).cloned()) else { return false };
            if b == fr.blob {
                continue;
            }
            let Some(hs) = self.diff(&b, &fr.blob, Side::New) else { return false };
            if hs.iter().any(|h| touches(fr, h)) {
                return false;
            }
        }
        // ② 측정 뒤 쌓인 것: 기록 → 지금(옛 쪽 = 기록의 줄 번호).
        for (f, fr) in &rec.files {
            let Some(now) = self.now.get(f).cloned() else { return false }; // 지운 파일
            if now == fr.blob {
                continue;
            }
            let Some(hs) = self.diff(&fr.blob, &now, Side::Old) else { return false }; // 옛 blob을 못 읽음
            if hs.iter().any(|h| touches(fr, h)) {
                return false;
            }
        }
        true
    }
}

/// `crates/<c>/tests/<x>.rs` · `crates/<c>/tests/<x>/main.rs`이고 `x`가 대상 `t`가 아니다.
fn other_target_root(f: &str, t: &str) -> bool {
    let parts: Vec<&str> = f.split('/').collect();
    match parts.as_slice() {
        ["crates", _, "tests", x] => x.strip_suffix(".rs").is_some_and(|x| x != t),
        ["crates", _, "tests", x, "main.rs"] => *x != t,
        _ => false,
    }
}

/// 작업 트리의 `crates/` 아래 파일 → blob.
fn blobs(root: &Path, tree: &str) -> BTreeMap<String, String> {
    let o = git::run(root, &["ls-tree", "-r", "--full-tree", tree, "--", "crates"]);
    o.stdout
        .lines()
        .filter_map(|l| {
            let (meta, path) = l.split_once('\t')?;
            Some((path.to_string(), meta.split_whitespace().nth(2)?.to_string()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::util::TempDir;

    fn rec(hit: &[(u32, u32)], all: &[(u32, u32)]) -> FileRec {
        FileRec { blob: String::new(), hit: hit.to_vec(), all: all.to_vec() }
    }

    #[test]
    fn hunks_read_old_ranges_and_trivia() {
        let d = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -3 +3 @@\n-    a();\n+    b();\n@@ -10,2 +10,0 @@\n-// 옛 주석\n-\n@@ -20,0 +19,1 @@\n+fn c() {}\n";
        assert_eq!(
            hunks(d, Side::Old),
            [
                Hunk { start: 3, len: 1, trivia: false },
                Hunk { start: 10, len: 2, trivia: true },
                Hunk { start: 20, len: 0, trivia: false }
            ]
        );
        assert_eq!(hunks(d, Side::New)[2], Hunk { start: 19, len: 1, trivia: false });
        assert_eq!(hunks(d, Side::New)[1], Hunk { start: 10, len: 0, trivia: true });
    }

    #[test]
    fn touch_rules() {
        let r = rec(&[(1, 5)], &[(1, 5), (10, 20)]);
        assert!(touches(&r, &Hunk { start: 3, len: 1, trivia: false }), "지나간 함수 안");
        assert!(!touches(&r, &Hunk { start: 12, len: 2, trivia: false }), "지나가지 않은 함수 안");
        assert!(touches(&r, &Hunk { start: 7, len: 1, trivia: false }), "함수 밖(구조체 · 상수)");
        assert!(touches(&r, &Hunk { start: 19, len: 3, trivia: false }), "함수 끝을 넘음");
        assert!(!touches(&r, &Hunk { start: 7, len: 1, trivia: true }), "주석 · 빈 줄만");
        assert!(!touches(&r, &Hunk { start: 12, len: 0, trivia: false }), "지나가지 않은 함수 안에 끼움");
        assert!(touches(&r, &Hunk { start: 20, len: 0, trivia: false }), "함수 끝 뒤에 끼움 = 함수 밖");
    }

    #[test]
    fn untouched_needs_records_for_every_changed_file() {
        let d = TempDir::new("pi-measured").unwrap();
        let root = d.path();
        assert!(git::run(root, &["init", "-q"]).ok());
        let put = |text: &str| {
            util::write(&root.join("f.rs"), text).unwrap();
            git::run(root, &["hash-object", "-w", "f.rs"]).stdout.trim().to_string()
        };
        let old = put("fn a() {\n    1;\n}\n\nfn b() {\n    2;\n}\n");
        let in_b = put("fn a() {\n    1;\n}\n\nfn b() {\n    3;\n}\n");
        let in_a = put("fn a() {\n    9;\n}\n\nfn b() {\n    2;\n}\n");
        let map = d.path().join("map");
        let r = Record {
            at: "t".into(),
            files: BTreeMap::from([(
                "crates/x/src/f.rs".to_string(),
                FileRec { blob: old.clone(), hit: vec![(1, 3)], all: vec![(1, 3), (5, 7)] },
            )]),
        };
        util::write(&map.join("x").join("t.json"), &serde_json::to_string(&r).unwrap()).unwrap();
        let f = vec!["crates/x/src/f.rs".to_string()];
        let one = |b: &str| BTreeMap::from([(f[0].clone(), b.to_string())]);
        // 기준 = 기록(측정 뒤에 바뀜): 기록 → 지금.
        let s = |now: &str| Store::with(root, &map, one(now), one(&old));
        assert!(s(&in_b).untouched("x", "t", &f), "지나가지 않은 b만 바뀜");
        assert!(!s(&in_a).untouched("x", "t", &f), "지나간 a가 바뀜");
        assert!(s(&old).untouched("x", "t", &f), "기록 그대로");
        assert!(!s(&in_b).untouched("x", "없는대상", &f), "기록 없음");
        let other = vec!["crates/x/src/g.rs".to_string()];
        assert!(!s(&in_b).untouched("x", "t", &other), "기록에 없는 파일이 바뀜");
        assert!(!s("0000000000000000000000000000000000000000").untouched("x", "t", &f), "옛 blob과 비교 못 함");
        // 측정 전에 바뀜(기록 = 지금): 기준 → 기록의 새 쪽 줄로 본다.
        let before = |base: &str| Store::with(root, &map, one(&old), one(base));
        assert!(!before(&in_a).untouched("x", "t", &f), "이번 변경이 지나간 a — 기록이 지금과 같아도 고른다");
        assert!(before(&in_b).untouched("x", "t", &f), "이번 변경이 지나가지 않은 b");
        assert!(!Store::with(root, &map, one(&old), BTreeMap::new()).untouched("x", "t", &f), "새 파일");
        let with_new_test = vec![f[0].clone(), "crates/x/tests/u.rs".to_string()];
        assert!(before(&in_b).untouched("x", "t", &with_new_test), "다른 시험 대상의 새 파일은 이 대상과 무관");
        let helper = vec![f[0].clone(), "crates/x/tests/common/mod.rs".to_string()];
        assert!(!before(&in_b).untouched("x", "t", &helper), "기록에 없는 시험 도우미는 모름");
    }
}
