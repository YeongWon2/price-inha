//! 실측으로 고르기(2026-12-08 결정 24, QMIT 07 "실측으로 고르기"): 항목 이름 도달(결정 13)이 고른 시험 대상 중
//! 측정 기록으로 "바뀐 줄을 한 번도 지나지 않는다"가 증명된 대상을 뺀다.
//!
//! - 기록: 시험 대상마다 `cargo pi measure`가 `-C instrument-coverage`로 돌려 남긴다 — 파일마다 그때의 blob,
//!   지나간 함수의 줄 범위(`hit`), 모든 함수의 줄 범위(`all`). 자리는 저장소의 `tools/test-map/<모듈>/<대상>.json`(결정 26 — 커밋해 다른 컴퓨터도 pull만으로 쓴다).
//! - 판정: 바뀐 줄 덩어리를 기록의 줄 번호로 놓고, 지나간 함수에 걸치거나 함수 밖이면(구조체 · 상수 · `use`)
//!   닿는다. 주석 · 빈 줄만 바뀐 덩어리는 보지 않는다. 두 갈래를 모두 본다:
//!   ① 이번 변경 중 측정 전에 들어간 것 — 기준 blob → 기록 blob 차이의 새 쪽 줄,
//!   ② 측정 뒤 쌓인 것(이번 변경 포함) — 기록 blob → 지금 blob 차이의 옛 쪽 줄.
//! - 함수 밖이라도 `const` · `static` 항목 하나의 값만 바뀌면(결정 25) 그 이름이 지나간 함수 · 함수 밖 · 기록에 없는
//!   파일 어디에도 나오지 않을 때만 닿지 않는다(`consts`).
//! - 이 컴퓨터에서 도는 시험이 없는 대상(`#![cfg(unix)]` 등)은 `none` 기록 — 자기 시험 파일이 바뀔 때만 고른다.
//! - 모르면 뺀다지 않는다: 기록이 없거나 · 바뀐 파일이 기록에 없거나 · 옛 blob을 못 읽으면 그 대상은 이름 도달대로 돈다.
//!   기록 뒤의 변경까지 함께 보므로 기록이 낡아도 안전하다 — 낡을수록 덜 뺄 뿐이다. 기록은 사람이 다시 잰다.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::{Repo, git, util};

mod consts;

/// 시험 대상 하나의 측정 기록.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// 잰 때(사람이 읽는 글).
    pub at: String,
    /// 저장소 기준 경로(`crates/...`) → 그 파일의 기록.
    pub files: BTreeMap<String, FileRec>,
    /// 이 컴퓨터에서 도는 시험이 없다 — `files`는 대상 자기 시험 파일들(범위 없음).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub none: bool,
}

/// 파일 하나: 잴 때의 blob, 지나간 함수 · 모든 함수의 줄 범위(1부터, 끝 포함).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRec {
    pub blob: String,
    pub hit: Vec<(u32, u32)>,
    pub all: Vec<(u32, u32)>,
}

/// 바뀐 줄 덩어리(한쪽 글 기준): `start`부터 `len`줄(0이면 `start` 줄 뒤에 끼움).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hunk {
    pub start: u32,
    pub len: u32,
    /// 지우고 더한 줄이 모두 주석 · 빈 줄.
    pub trivia: bool,
    /// 반대쪽 글의 줄들(`side`가 옛 쪽이면 더한 줄, 새 쪽이면 지운 줄).
    pub other: Vec<String>,
}

/// 기록 자리(저장소 기준). 크레이트 시험과 무관한 곳으로 분류된다(`affected::classify`).
pub const DIR: &str = "tools/test-map";

/// 기록 자리: 작업 트리의 `tools/test-map/` — 커밋해 나눈다.
#[must_use]
pub fn dir(repo: &Repo) -> PathBuf {
    repo.root.join(DIR)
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
            out.push(Hunk { start, len, trivia: true, other: Vec::new() });
        } else if let Some(h) = out.last_mut()
            && (l.starts_with('-') || l.starts_with('+'))
            && !l.starts_with("---")
            && !l.starts_with("+++")
        {
            let t = l[1..].trim();
            if !(t.is_empty() || t.starts_with("//")) {
                h.trivia = false;
            }
            if l.starts_with('+') == (side == Side::Old) {
                h.other.push(l[1..].to_string());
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
    /// 지금 작업 트리 · 기준 커밋(이름 찾기 `git grep`에 쓴다).
    trees: [String; 2],
    /// 지금 작업 트리의 `crates/` 경로 → blob.
    now: BTreeMap<String, String>,
    /// 기준 커밋의 `crates/` 경로 → blob.
    base: BTreeMap<String, String>,
    records: HashMap<(String, String), Option<Record>>,
    diffs: HashMap<(String, String, bool), Option<Vec<Hunk>>>,
    texts: HashMap<String, Option<String>>,
    /// 지금 보는 모듈이 기대는 크레이트(비면 모름 = 모든 크레이트). 상수 이름 찾기를 이 안으로 좁힌다.
    deps: BTreeSet<String>,
    /// (모듈, 대상) → 읽는 것(지나간 줄의 경로 · 글자).
    reads: HashMap<(String, String), Option<super::reads::Reads>>,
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
        Some(Self::with(&repo.root, &dir, [tree.to_string(), start.to_string()], now, base))
    }

    fn with(
        root: &Path,
        dir: &Path,
        trees: [String; 2],
        now: BTreeMap<String, String>,
        base: BTreeMap<String, String>,
    ) -> Self {
        Self {
            root: root.to_path_buf(),
            dir: dir.to_path_buf(),
            trees,
            now,
            base,
            records: HashMap::new(),
            diffs: HashMap::new(),
            texts: HashMap::new(),
            deps: BTreeSet::new(),
            reads: HashMap::new(),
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

    /// 대상 `t`가 실제로 읽는 것: 기록한 자기 시험 파일(도우미 포함)의 지나간 줄(도는 시험이 없는 `none` 기록은
    /// 그 파일 전부)에 적은 경로 · 글자. 기록이 없으면 `None`.
    pub fn reads(&mut self, m: &str, t: &str) -> Option<super::reads::Reads> {
        let key = (m.to_string(), t.to_string());
        if let Some(r) = self.reads.get(&key) {
            return r.clone();
        }
        let got = self.record(m, t).map(|rec| {
            let mut texts = Vec::new();
            for (f, fr) in &rec.files {
                if !own_test_file(&self.root, f, m, t) {
                    continue;
                }
                let hit = if rec.none { vec![(1, u32::MAX)] } else { fr.hit.clone() };
                if let Some(text) = self.text(&fr.blob) {
                    texts.push((text, hit));
                }
            }
            super::reads::collect(&self.root, m, &texts)
        });
        self.reads.insert(key, got.clone());
        got
    }

    /// 대상 `t`가 파일 `f`(저장소 기준)의 함수를 하나라도 지나갔나(기록이 없으면 아니다).
    pub fn ran_file(&mut self, m: &str, t: &str, f: &str) -> bool {
        self.record(m, t).is_some_and(|r| r.files.get(f).is_some_and(|fr| !fr.hit.is_empty()))
    }

    /// 대상 `t`의 기록에 파일 `f`가 있나(그 시험 바이너리에 든다).
    pub fn has_file(&mut self, m: &str, t: &str, f: &str) -> bool {
        self.record(m, t).is_some_and(|r| r.files.contains_key(f))
    }

    /// 대상 `t`의 기록이 있나.
    pub fn has_record(&mut self, m: &str, t: &str) -> bool {
        self.record(m, t).is_some()
    }

    /// 다음 판정들의 모듈이 기대는 크레이트(자기 포함).
    pub fn set_deps(&mut self, deps: BTreeSet<String>) {
        self.deps = deps;
    }

    /// 파일 `p`가 모듈 `m`의 시험 바이너리에 들 수 있나: 기대는 크레이트의 것이고, 남의 크레이트 시험 폴더가 아니다.
    fn linkable(&self, p: &str, m: &str) -> bool {
        let mut parts = p.split('/').skip(1);
        let Some(c) = parts.next() else { return true };
        (self.deps.is_empty() || self.deps.contains(c)) && (c == m || parts.next() != Some("tests"))
    }

    fn text(&mut self, blob: &str) -> Option<String> {
        let root = &self.root;
        self.texts
            .entry(blob.to_string())
            .or_insert_with(|| {
                let o = git::run(root, &["cat-file", "-p", blob]);
                o.ok().then_some(o.stdout)
            })
            .clone()
    }

    /// 덩어리 `h`(기록 `rec`의 파일 `f` 줄 번호)가 이 대상에 닿는가.
    fn hits(&mut self, rec: &Record, (m, t): (&str, &str), f: &str, h: &Hunk) -> bool {
        let fr = &rec.files[f];
        if !touches(fr, h) {
            return false;
        }
        // 함수 밖만 바뀐 덩어리가 상수 하나의 값만 바꾸면, 그 이름이 쓰인 곳으로 다시 본다.
        let (a, b) = if h.len == 0 { (h.start, h.start + 1) } else { (h.start, h.start + h.len - 1) };
        if rec.none || fr.all.iter().any(|&(s, e)| a <= e && s <= b) {
            return true;
        }
        let Some(text) = self.text(&fr.blob) else { return true };
        let Some((name, span)) = consts::value_edit(&text, h.start, h.len, &h.other) else { return true };
        self.name_used(rec, (m, t), f, span, &name)
    }

    /// 상수 `name`(파일 `decl`의 줄 `span`에 선언)이 이 대상에 닿을 수 있는 곳에 나오나.
    /// 기록 파일에서는 지나간 함수 안 · 함수 밖, 기록에 없는 파일(이 대상에 들 수 있는 것)에서는 어디든 나오면 닿는다고 본다.
    fn name_used(&mut self, rec: &Record, (m, t): (&str, &str), decl: &str, span: (u32, u32), name: &str) -> bool {
        let [now, start] = self.trees.clone();
        let o = git::run(
            &self.root,
            &["grep", "-l", "-w", "-F", "-e", name, &now, &start, "--", &crate::core::mparent(&self.root)],
        );
        if !(o.ok() || o.code == 1 && o.stderr.trim().is_empty()) {
            return true; // 찾지 못함 = 모름
        }
        let found: BTreeSet<String> = o.stdout.lines().filter_map(|l| Some(l.split_once(':')?.1.to_string())).collect();
        if found
            .iter()
            .any(|p| !rec.files.contains_key(p) && !other_target_root(&self.root, p, t) && self.linkable(p, m))
        {
            return true;
        }
        for (f, fr) in &rec.files {
            let seen = self.now.get(f) == Some(&fr.blob) || self.base.get(f) == Some(&fr.blob);
            if seen && !found.contains(f) {
                continue; // 기록 때 글이 지금 · 기준 중 하나와 같고 거기 이름이 없다
            }
            let Some(text) = self.text(&fr.blob) else { return true };
            for (i, l) in text.lines().enumerate() {
                let n = u32::try_from(i + 1).unwrap_or(u32::MAX);
                if !consts::has_word(l, name) || f == decl && span.0 <= n && n <= span.1 {
                    continue;
                }
                let within = |r: &[(u32, u32)]| r.iter().any(|&(s, e)| s <= n && n <= e);
                if within(&fr.hit) || !within(&fr.all) {
                    return true;
                }
            }
        }
        false
    }

    /// 모듈 `m`을 잰 적이 있는데 대상 `t`의 기록이 없거나, 기록한 파일 중 기준 · 지금 어느 글과도 다른 것이 있다
    /// (기록이 기준 커밋보다 뒤처짐 — 다시 재면 이번 변경만 남는다).
    pub fn stale(&mut self, m: &str, t: &str) -> bool {
        if !self.dir.join(m).is_dir() {
            return false;
        }
        let Some(r) = self.record(m, t) else { return true };
        r.files.iter().any(|(f, fr)| self.now.get(f) != Some(&fr.blob) && self.base.get(f) != Some(&fr.blob))
    }

    /// 모듈 `m`의 시험 대상 `t`가 바뀐 곳에 닿지 않음이 기록으로 증명되는가. `changed`는 이번에 바뀐 `crates/` Rust 파일.
    pub fn untouched(&mut self, m: &str, t: &str, changed: &[String]) -> bool {
        let Some(rec) = self.record(m, t) else { return false };
        // ① 이번 변경 중 측정 전에 들어간 것: 기준 → 기록(새 쪽 = 기록의 줄 번호).
        for f in changed {
            if !rec.files.contains_key(f) && other_target_root(&self.root, f, t) {
                continue; // 다른 시험 대상의 뿌리 파일은 이 바이너리에 들지 않는다
            }
            if rec.none && !own_test_file(&self.root, f, m, t) {
                continue; // 도는 시험이 없는 대상은 자기 시험 파일만 본다
            }
            // 이 대상의 바이너리에 함수가 없는 파일(형 · 상수만 있을 수 있음) · 새 파일은 이름 도달에 맡긴다.
            let (Some(fr), Some(b)) = (rec.files.get(f), self.base.get(f).cloned()) else { return false };
            if b == fr.blob {
                continue;
            }
            let Some(hs) = self.diff(&b, &fr.blob, Side::New) else { return false };
            if hs.iter().any(|h| self.hits(&rec, (m, t), f, h)) {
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
            if hs.iter().any(|h| self.hits(&rec, (m, t), f, h)) {
                return false;
            }
        }
        true
    }
}

/// `<모듈>/tests/<x>.rs` · `<모듈>/tests/<x>/main.rs`이고 `x`가 대상 `t`가 아니다.
fn other_target_root(root: &Path, f: &str, t: &str) -> bool {
    let Some((_, rest)) = crate::core::project::of(root).split(f) else { return false };
    let parts: Vec<&str> = rest.split('/').collect();
    match parts.as_slice() {
        ["tests", x] => x.strip_suffix(".rs").is_some_and(|x| x != t),
        ["tests", x, "main.rs"] => *x != t,
        _ => false,
    }
}

/// 모듈 `m`의 시험 폴더 파일 중 다른 대상의 뿌리가 아닌 것(대상 `t` 자기 파일 · 함께 쓰는 도우미).
#[must_use]
pub fn own_test_file(root: &Path, f: &str, m: &str, t: &str) -> bool {
    f.strip_prefix(&format!("{}/tests/", crate::core::project::of(root).module_dir(m))).is_some()
        && !other_target_root(root, f, t)
}

/// 작업 트리의 `crates/` 아래 파일 → blob.
fn blobs(root: &Path, tree: &str) -> BTreeMap<String, String> {
    let o = git::run(root, &["ls-tree", "-r", "--full-tree", tree, "--", &crate::core::mparent(root)]);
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

    fn h(start: u32, len: u32, trivia: bool) -> Hunk {
        Hunk { start, len, trivia, other: Vec::new() }
    }

    fn lines(x: &[&str]) -> Vec<String> {
        x.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn hunks_read_old_ranges_and_trivia() {
        let d = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -3 +3 @@\n-    a();\n+    b();\n@@ -10,2 +10,0 @@\n-// 옛 주석\n-\n@@ -20,0 +19,1 @@\n+fn c() {}\n";
        assert_eq!(
            hunks(d, Side::Old),
            [
                Hunk { other: lines(&["    b();"]), ..h(3, 1, false) },
                h(10, 2, true),
                Hunk { other: lines(&["fn c() {}"]), ..h(20, 0, false) }
            ]
        );
        assert_eq!(hunks(d, Side::New)[2], h(19, 1, false));
        assert_eq!(hunks(d, Side::New)[1], Hunk { other: lines(&["// 옛 주석", ""]), ..h(10, 0, true) });
        assert_eq!(hunks(d, Side::New)[0].other, ["    a();"]);
    }

    #[test]
    fn touch_rules() {
        let r = rec(&[(1, 5)], &[(1, 5), (10, 20)]);
        assert!(touches(&r, &h(3, 1, false)), "지나간 함수 안");
        assert!(!touches(&r, &h(12, 2, false)), "지나가지 않은 함수 안");
        assert!(touches(&r, &h(7, 1, false)), "함수 밖(구조체 · 상수)");
        assert!(touches(&r, &h(19, 3, false)), "함수 끝을 넘음");
        assert!(!touches(&r, &h(7, 1, true)), "주석 · 빈 줄만");
        assert!(!touches(&r, &h(12, 0, false)), "지나가지 않은 함수 안에 끼움");
        assert!(touches(&r, &h(20, 0, false)), "함수 끝 뒤에 끼움 = 함수 밖");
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
            none: false,
        };
        util::write(&map.join("x").join("t.json"), &serde_json::to_string(&r).unwrap()).unwrap();
        let f = vec!["crates/x/src/f.rs".to_string()];
        let one = |b: &str| BTreeMap::from([(f[0].clone(), b.to_string())]);
        // 기준 = 기록(측정 뒤에 바뀜): 기록 → 지금.
        let s = |now: &str| Store::with(root, &map, Default::default(), one(now), one(&old));
        assert!(s(&in_b).untouched("x", "t", &f), "지나가지 않은 b만 바뀜");
        assert!(!s(&in_a).untouched("x", "t", &f), "지나간 a가 바뀜");
        assert!(s(&old).untouched("x", "t", &f), "기록 그대로");
        assert!(!s(&old).stale("x", "t") && !s(&in_b).stale("x", "t"), "기록 = 기준이면 이번 변경만 다르다");
        let lag = Store::with(root, &map, Default::default(), one(&in_a), one(&in_b));
        assert!(
            {
                let mut l = lag;
                l.stale("x", "t")
            },
            "기록이 기준 · 지금 모두와 다름"
        );
        assert!(s(&old).stale("x", "없는대상") && !s(&old).stale("y", "t"), "잰 모듈의 기록 없는 대상만 낡음");
        assert!(!s(&in_b).untouched("x", "없는대상", &f), "기록 없음");
        let other = vec!["crates/x/src/g.rs".to_string()];
        assert!(!s(&in_b).untouched("x", "t", &other), "기록에 없는 파일이 바뀜");
        assert!(!s("0000000000000000000000000000000000000000").untouched("x", "t", &f), "옛 blob과 비교 못 함");
        // 측정 전에 바뀜(기록 = 지금): 기준 → 기록의 새 쪽 줄로 본다.
        let before = |base: &str| Store::with(root, &map, Default::default(), one(&old), one(base));
        assert!(!before(&in_a).untouched("x", "t", &f), "이번 변경이 지나간 a — 기록이 지금과 같아도 고른다");
        assert!(before(&in_b).untouched("x", "t", &f), "이번 변경이 지나가지 않은 b");
        assert!(
            !Store::with(root, &map, Default::default(), one(&old), BTreeMap::new()).untouched("x", "t", &f),
            "새 파일"
        );
        let with_new_test = vec![f[0].clone(), "crates/x/tests/u.rs".to_string()];
        assert!(before(&in_b).untouched("x", "t", &with_new_test), "다른 시험 대상의 새 파일은 이 대상과 무관");
        let helper = vec![f[0].clone(), "crates/x/tests/common/mod.rs".to_string()];
        assert!(!before(&in_b).untouched("x", "t", &helper), "기록에 없는 시험 도우미는 모름");
    }

    /// 커밋 하나를 만들고 (트리, 경로 → blob).
    fn commit(root: &Path, files: &[(&str, &str)]) -> (String, BTreeMap<String, String>) {
        for (p, text) in files {
            util::write(&root.join(p), text).unwrap();
        }
        assert!(git::run(root, &["add", "-A"]).ok());
        let tree = git::run(root, &["write-tree"]).stdout.trim().to_string();
        (tree.clone(), blobs(root, &tree))
    }

    #[test]
    fn const_value_edit_counts_only_where_the_name_is_used() {
        let d = TempDir::new("pi-measured-const").unwrap();
        let root = d.path();
        assert!(git::run(root, &["init", "-q"]).ok());
        let caps = "crates/x/src/caps.rs";
        let src = |a: &str| {
            format!(
                "const A: [&str; 1] = [\n    \"{a}\",\n];\nconst B: u32 = 1;\n\nfn hot() -> u32 {{\n    B\n}}\n\nfn cold() -> usize {{\n    A.len()\n}}\n"
            )
        };
        let (t0, b0) = commit(root, &[(caps, &src("a")), ("crates/x/src/other.rs", "fn z() {}\n")]);
        let map = root.join("map");
        let r = Record {
            at: "t".into(),
            files: BTreeMap::from([(
                caps.to_string(),
                FileRec { blob: b0[caps].clone(), hit: vec![(6, 8)], all: vec![(6, 8), (10, 12)] },
            )]),
            none: false,
        };
        util::write(&map.join("x").join("t.json"), &serde_json::to_string(&r).unwrap()).unwrap();
        let changed = vec![caps.to_string()];
        let store = |tree: &str, now: &BTreeMap<String, String>| {
            Store::with(root, &map, [tree.to_string(), t0.clone()], now.clone(), b0.clone())
        };
        // A는 지나가지 않은 cold에서만 쓴다 — 값만 바뀌면 뺀다.
        let (t1, b1) = commit(root, &[(caps, &src("z"))]);
        assert!(store(&t1, &b1).untouched("x", "t", &changed), "지나가지 않은 함수만 쓰는 상수");
        // B는 지나간 hot에서 쓴다.
        let (t2, b2) = commit(root, &[(caps, &src("a").replace("B: u32 = 1", "B: u32 = 2"))]);
        assert!(!store(&t2, &b2).untouched("x", "t", &changed), "지나간 함수가 쓰는 상수");
        // 기록에 없는 파일이 A를 쓰면 모른다.
        let (t3, b3) = commit(root, &[(caps, &src("z")), ("crates/x/src/other.rs", "const C: usize = A.len();\n")]);
        assert!(!store(&t3, &b3).untouched("x", "t", &changed), "기록에 없는 파일이 쓰는 상수");
        // 기대지 않는 크레이트 · 남의 시험 폴더에 같은 이름이 있어도 이 대상에는 들지 않는다.
        let far = [
            (
                "crates/y/src/lib.rs",
                "const C: usize = A.len();
",
            ),
            (
                "crates/w/tests/t.rs",
                "fn q() { A; }
",
            ),
        ];
        let (t5, b5) = commit(
            root,
            &[
                (caps, &src("z")),
                (
                    "crates/x/src/other.rs",
                    "fn z() {}
",
                ),
                far[0],
                far[1],
            ],
        );
        let mut s5 = store(&t5, &b5);
        assert!(!s5.untouched("x", "t", &changed), "기댐을 모르면 모든 크레이트를 본다");
        s5.set_deps(BTreeSet::from(["x".to_string(), "w".to_string()]));
        assert!(s5.untouched("x", "t", &changed), "기대지 않는 y · 남의 시험 폴더 w/tests");
        // 값이 아닌 함수 밖 변경(새 항목)은 예전처럼 닿는다.
        let (t4, b4) =
            commit(root, &[(caps, &format!("{}struct S;\n", src("a"))), ("crates/x/src/other.rs", "fn z() {}\n")]);
        assert!(!store(&t4, &b4).untouched("x", "t", &changed), "함수 밖 새 항목");
    }

    #[test]
    fn none_record_watches_only_its_own_test_files() {
        let d = TempDir::new("pi-measured-none").unwrap();
        let root = d.path();
        assert!(git::run(root, &["init", "-q"]).ok());
        let (own, help, lib) = ("crates/x/tests/u.rs", "crates/x/tests/common/mod.rs", "crates/x/src/lib.rs");
        let (_, b0) = commit(root, &[(own, "#![cfg(unix)]\n"), (help, "pub fn h() {}\n"), (lib, "fn a() {}\n")]);
        let map = root.join("map");
        let fr = |f: &str| FileRec { blob: b0[f].clone(), ..FileRec::default() };
        let r = Record {
            at: "t".into(),
            files: BTreeMap::from([(own.into(), fr(own)), (help.into(), fr(help))]),
            none: true,
        };
        util::write(&map.join("x").join("u.json"), &serde_json::to_string(&r).unwrap()).unwrap();
        let (_, b1) = commit(root, &[(lib, "fn a() { 1; }\n"), ("crates/x/tests/v.rs", "#[test] fn v() {}\n")]);
        let s = |now: &BTreeMap<String, String>| Store::with(root, &map, Default::default(), now.clone(), b0.clone());
        let changed = vec![lib.to_string(), "crates/x/tests/v.rs".to_string()];
        assert!(s(&b1).untouched("x", "u", &changed), "라이브러리 · 다른 대상이 바뀜");
        let (_, b2) = commit(root, &[(own, "#[test] fn u() {}\n")]);
        assert!(!s(&b2).untouched("x", "u", &[own.to_string()]), "자기 시험 파일이 바뀜");
        let (_, b3) = commit(root, &[(own, "#![cfg(unix)]\n"), ("crates/x/tests/common/more.rs", "\n")]);
        let grown = vec!["crates/x/tests/common/more.rs".to_string()];
        assert!(!s(&b3).untouched("x", "u", &grown), "자기 시험 폴더에 새 파일");
    }
}
