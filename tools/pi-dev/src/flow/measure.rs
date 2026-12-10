//! 실측 기록 만들기(2026-12-08 결정 24, QMIT 07 "실측으로 고르기"): 크레이트의 통합 시험 대상마다
//! `-C instrument-coverage`로 돌려 지나간 함수를 남긴다. 고르기는 `affected::measured`가 한다.
//!
//!   cargo pi measure [--all] [모듈…]   (모듈을 안 주면 기록이 있는 모듈 — 하나도 없으면 쓰는 법)
//!
//! 기록이 없거나 낡은(기록한 파일 중 하나라도 지금 글과 다른) 대상만 잰다 — 모두 그대로면 빌드도 하지 않는다.
//! `--all`은 전부 다시 잰다. 무거운 검사와 같은 차례(`heavy`)를 쓴다. 빌드는 `target/measure`에 따로 —
//! 보통 빌드 캐시를 흔들지 않는다. 계측 빌드는 수십 GB라 끝나면 지운다(`--keep`이면 남겨 다음 측정이 이어 쓴다).
//! 실패한 시험 대상은 한 번 더 돌린다(부하로 흔들림). 또 실패하면 기록하지 않는다(그 대상은 이름 도달대로 돈다).
//! 이 컴퓨터에서 도는 시험이 없는 대상(`#![cfg(unix)]` 등)은 `none` 기록을 남긴다(결정 25).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::core::args::Args;
use crate::core::proc::Cmd;
use crate::core::{Repo, git, util};
use crate::flow::affected::{fp, measured};
use crate::flow::heavy;

const USAGE: &str =
    "쓰는 법: cargo pi measure [--all] [--keep] <모듈…>   (시험 대상마다 지나간 함수를 잰다 — 영향 범위 검사가 쓴다)";

/// `cargo pi measure`.
pub fn run(repo: &Repo, mut a: Args) -> i32 {
    let (mut mods, mut all, mut keep) = (Vec::new(), false, false);
    while let Some(m) = a.next() {
        if m == "--all" {
            all = true;
        } else if m == "--keep" {
            keep = true;
        } else {
            mods.push(m);
        }
    }
    if mods.is_empty() {
        let d = measured::dir(repo);
        mods = std::fs::read_dir(&d)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        mods.sort();
    }
    if mods.is_empty() {
        println!("{USAGE}");
        return 2;
    }
    let Some(tools) = llvm_tools(repo) else {
        println!("✗ llvm-tools 가 없다 — 고치기: rustup component add llvm-tools");
        return 1;
    };
    let turn = heavy::begin(repo, "measure", "실측 기록");
    let mut fail = false;
    for m in &mods {
        fail |= !one(repo, m, &tools, all);
    }
    let build = repo.root.join("target").join("measure");
    let n = util::dir_bytes(&build);
    if keep {
        println!("- 계측 빌드를 남겼다: target/measure ({})", util::bytes(n));
    } else if n > 0 && std::fs::remove_dir_all(&build).is_ok() {
        println!("- 계측 빌드를 지웠다: target/measure ({}) — 남기려면 --keep", util::bytes(n));
    }
    turn.finish();
    i32::from(fail)
}

struct Tools {
    profdata: PathBuf,
    cov: PathBuf,
}

fn llvm_tools(repo: &Repo) -> Option<Tools> {
    let sysroot = Cmd::new("rustc").cwd(&repo.root).args(["--print", "sysroot"]).run().stdout.trim().to_string();
    let vv = Cmd::new("rustc").cwd(&repo.root).arg("-vV").run().stdout;
    let host = vv.lines().find_map(|l| l.strip_prefix("host: "))?.trim().to_string();
    let bin = Path::new(&sysroot).join("lib").join("rustlib").join(host).join("bin");
    let exe = |n: &str| bin.join(format!("{n}{}", std::env::consts::EXE_SUFFIX));
    let t = Tools { profdata: exe("llvm-profdata"), cov: exe("llvm-cov") };
    (t.profdata.is_file() && t.cov.is_file()).then_some(t)
}

/// 모듈 하나를 잰다(`all`이 아니면 기록이 없거나 낡은 대상만). 실패가 없으면 true.
fn one(repo: &Repo, m: &str, tools: &Tools, all: bool) -> bool {
    let root = &repo.root;
    // 잴 때의 글(blob)을 남긴다 — 작업 트리를 git 트리로 적으면 blob이 객체 저장소에 든다.
    let blobs = tree_blobs(root, &fp::work_tree(root));
    let out_dir = measured::dir(repo).join(m);
    let want = |n: &str| all || !fresh(&repo.root, &out_dir.join(format!("{n}.json")), &blobs, m, n);
    if !fs_targets(root, m).iter().any(|n| want(n)) {
        println!("- 실측 {m}: 기록이 모두 지금 글과 같다 — 건너뜀(전부 다시 재려면 --all)");
        return true;
    }
    let Ok(scratch) = util::TempDir::new("pi-measure") else { return false };
    let run = Instr { root, pkg: repo.package(m), target_dir: root.join("target").join("measure") };
    println!("실측 {m}: 빌드(-C instrument-coverage, target/measure)");
    let built = run
        .cmd(&["--tests", "--no-run", "--message-format=json"])
        .env("LLVM_PROFILE_FILE", &scratch.path().join("build-%p-%m.profraw").to_string_lossy())
        .run();
    let exes = test_exes(&built.stdout);
    if !built.ok() || exes.is_empty() {
        println!("✗ 실측 {m}: 빌드 실패 또는 시험 대상 없음\n{}", crate::core::proc::tail(&built.stderr, 20));
        return false;
    }
    let _ = std::fs::create_dir_all(&out_dir);
    let mut ok = true;
    for (name, exe) in exes.iter().filter(|(n, _)| want(n)) {
        let prof_dir = scratch.path().join(name);
        let t0 = std::time::Instant::now();
        let path = out_dir.join(format!("{name}.json"));
        let Some(stdout) = run.target(m, name, &prof_dir) else {
            println!("✗ 실측 {m} {name}: 시험 실패(다시 돌려도) — 기록하지 않는다");
            let _ = std::fs::remove_file(&path);
            ok = false;
            continue;
        };
        let rec = if ran_none(&stdout) {
            println!("- 실측 {m} {name}: 이 컴퓨터에서 도는 시험이 없음 — 자기 시험 파일만 남긴다");
            Some(none_record(&repo.root, &blobs, m, name))
        } else {
            record_of(root, tools, &prof_dir, exe, &blobs)
        };
        let Some(rec) = rec else {
            println!("✗ 실측 {m} {name}: 커버리지를 읽지 못했다");
            ok = false;
            continue;
        };
        ok &= util::write(&path, &serde_json::to_string(&rec).unwrap_or_default()).is_ok();
        println!("✓ 실측 {m} {name}: 파일 {}개 ({})", rec.files.len(), util::took(t0.elapsed()));
    }
    ok
}

/// 계측 빌드로 부르는 `cargo test`.
struct Instr<'a> {
    root: &'a Path,
    pkg: String,
    target_dir: PathBuf,
}

impl Instr<'_> {
    fn cmd(&self, extra: &[&str]) -> Cmd {
        Cmd::new("cargo")
            .cwd(self.root)
            .args(["test", "-q", "-p", &self.pkg])
            .args(extra.iter().copied())
            .env("RUSTFLAGS", "-C instrument-coverage")
            .env("CARGO_TARGET_DIR", &self.target_dir.to_string_lossy())
            .env("CARGO_INCREMENTAL", "0")
    }

    /// 시험 대상 하나를 돌려 `prof_dir`에 기록을 모은다. 실패하면 기록을 비우고 한 번 더 — 또 실패하면 None.
    fn target(&self, m: &str, name: &str, prof_dir: &Path) -> Option<String> {
        for round in 0..2 {
            let _ = std::fs::remove_dir_all(prof_dir);
            let _ = std::fs::create_dir_all(prof_dir);
            let ran = self
                .cmd(&["--test", name])
                .env("LLVM_PROFILE_FILE", &prof_dir.join("%p-%m.profraw").to_string_lossy())
                .run();
            // 환경을 비우고 띄운 자식 프로세스는 기본 이름으로 작업 폴더에 남긴다 — 이 대상의 것으로 옮긴다.
            adopt_default_profiles(&self.root.join(crate::core::project::of(&self.root).module_dir(m)), prof_dir);
            if ran.ok() {
                return Some(ran.stdout);
            }
            if round == 0 {
                println!("  실측 {m} {name}: 시험 실패 — 한 번 더 돌린다(부하로 흔들렸을 수 있음)");
            }
        }
        None
    }
}

/// 기록 `path`가 있고, 기록한 파일이 모두 지금 글과 같다(도는 시험이 없는 대상은 자기 시험 파일도 늘지 않았다).
fn fresh(root: &Path, path: &Path, blobs: &BTreeMap<String, String>, m: &str, t: &str) -> bool {
    let Some(rec) = util::read(path).ok().and_then(|x| serde_json::from_str::<measured::Record>(&x).ok()) else {
        return false;
    };
    let same = rec.files.iter().all(|(f, fr)| blobs.get(f) == Some(&fr.blob));
    let grown = rec.none && blobs.keys().any(|f| measured::own_test_file(root, f, m, t) && !rec.files.contains_key(f));
    same && !grown
}

/// 도는 시험이 없는 대상의 기록: 자기 시험 파일들(범위 없음 — 바뀌면 고른다).
fn none_record(root: &Path, blobs: &BTreeMap<String, String>, m: &str, t: &str) -> measured::Record {
    let files = blobs
        .iter()
        .filter(|(f, _)| measured::own_test_file(root, f, m, t))
        .map(|(f, b)| (f.clone(), measured::FileRec { blob: b.clone(), hit: Vec::new(), all: Vec::new() }))
        .collect();
    measured::Record { at: util::now_iso(), files, none: true }
}

/// 시험 폴더의 대상 이름: `tests/<x>.rs` · `tests/<x>/main.rs`.
fn fs_targets(root: &Path, m: &str) -> Vec<String> {
    let dir = root.join(crate::core::project::of(root).module_dir(m)).join("tests");
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let (p, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
            if p.is_dir() {
                p.join("main.rs").is_file().then_some(name)
            } else {
                name.strip_suffix(".rs").map(str::to_string)
            }
        })
        .collect();
    out.sort();
    out
}

/// `dir`의 `default*.profraw`를 `into`로 옮긴다(옮기지 못하면 지운다 — 작업 트리에 남기지 않는다).
fn adopt_default_profiles(dir: &Path, into: &Path) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with("default")
            && name.ends_with(".profraw")
            && std::fs::rename(e.path(), into.join(&name)).is_err()
        {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// 시험 출력에 돈 시험이 하나도 없다(`running 0 tests`뿐).
fn ran_none(out: &str) -> bool {
    let counts: Vec<&str> = out.lines().filter_map(|l| l.strip_prefix("running ")).collect();
    !counts.is_empty() && counts.iter().all(|c| c.starts_with("0 tests"))
}

/// `cargo test --no-run --message-format=json` → 통합 시험 대상 이름 → 실행 파일.
fn test_exes(json_lines: &str) -> BTreeMap<String, String> {
    json_lines
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["reason"] == "compiler-artifact" && v["profile"]["test"] == true)
        .filter(|v| v["target"]["kind"].as_array().is_some_and(|k| k.iter().any(|x| x == "test")))
        .filter_map(|v| Some((v["target"]["name"].as_str()?.to_string(), v["executable"].as_str()?.to_string())))
        .collect()
}

fn tree_blobs(root: &Path, tree: &str) -> BTreeMap<String, String> {
    git::run(root, &["ls-tree", "-r", "--full-tree", tree, "--", &crate::core::mparent(root)])
        .stdout
        .lines()
        .filter_map(|l| {
            let (meta, path) = l.split_once('\t')?;
            Some((path.to_string(), meta.split_whitespace().nth(2)?.to_string()))
        })
        .collect()
}

fn record_of(
    root: &Path,
    tools: &Tools,
    prof_dir: &Path,
    exe: &str,
    blobs: &BTreeMap<String, String>,
) -> Option<measured::Record> {
    let raws: Vec<String> = std::fs::read_dir(prof_dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "profraw"))
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    if raws.is_empty() {
        return None;
    }
    let data = prof_dir.join("merged.profdata");
    let merged = Cmd::new(&tools.profdata.to_string_lossy())
        .args(["merge", "-sparse", "-o", &data.to_string_lossy()])
        .args(raws)
        .run();
    if !merged.ok() {
        return None;
    }
    let ex = Cmd::new(&tools.cov.to_string_lossy())
        .args(["export", "-format=text", "-skip-expansions", "-ignore-filename-regex", r"(\.cargo|rustlib|rustc)[\\/]"])
        .arg(format!("-instr-profile={}", data.to_string_lossy()))
        .arg(exe)
        .run();
    if !ex.ok() {
        return None;
    }
    let funcs = functions(&ex.stdout, root)?;
    let files = funcs
        .into_iter()
        .filter_map(|(f, (hit, all))| {
            let blob = blobs.get(&f)?.clone();
            Some((f, measured::FileRec { blob, hit: ranges(hit), all: ranges(all) }))
        })
        .collect();
    Some(measured::Record { at: util::now_iso(), files, none: false })
}

type Spans = BTreeSet<(u32, u32)>;

/// llvm-cov export JSON → 저장소 경로(`crates/…`) → (지나간 함수, 모든 함수) 줄 범위.
fn functions(json: &str, root: &Path) -> Option<BTreeMap<String, (Spans, Spans)>> {
    let v: Value = serde_json::from_str(json).ok()?;
    let prefix = root.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase() + "/";
    let mut out: BTreeMap<String, (Spans, Spans)> = BTreeMap::new();
    for d in v["data"].as_array()? {
        for f in d["functions"].as_array().into_iter().flatten() {
            let Some(file) = f["filenames"].get(0).and_then(Value::as_str) else { continue };
            let norm = file.replace('\\', "/");
            let Some(rel) = norm.to_lowercase().starts_with(&prefix).then(|| norm[prefix.len()..].to_string()) else {
                continue;
            };
            if crate::core::project::of(root).split(&rel).is_none() {
                continue;
            }
            let regions = f["regions"].as_array().into_iter().flatten().filter_map(Value::as_array);
            let lines: Vec<(u32, u32)> = regions
                .filter(|r| r.get(5).and_then(Value::as_u64) == Some(0))
                .filter_map(|r| Some((u32::try_from(r[0].as_u64()?).ok()?, u32::try_from(r[2].as_u64()?).ok()?)))
                .collect();
            let (Some(s), Some(e)) = (lines.iter().map(|x| x.0).min(), lines.iter().map(|x| x.1).max()) else {
                continue;
            };
            let e2 = out.entry(rel).or_default();
            e2.1.insert((s, e));
            if f["count"].as_u64().unwrap_or(0) > 0 {
                e2.0.insert((s, e));
            }
        }
    }
    Some(out)
}

/// 겹치거나 같은 범위를 합친다(제네릭은 같은 함수가 여러 번 나온다).
fn ranges(s: Spans) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for (a, b) in s {
        match out.last_mut() {
            Some(l) if a <= l.1 => l.1 = l.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_integration_test_executables_only() {
        let j = r#"{"reason":"compiler-artifact","profile":{"test":true},"target":{"name":"flow","kind":["test"]},"executable":"C:/t/flow-1.exe"}
{"reason":"compiler-artifact","profile":{"test":true},"target":{"name":"pi_ai","kind":["lib"]},"executable":"C:/t/pi_ai-2.exe"}
{"reason":"compiler-artifact","profile":{"test":false},"target":{"name":"pi_ai","kind":["lib"]},"executable":null}
{"reason":"build-finished","success":true}"#;
        assert_eq!(test_exes(j), BTreeMap::from([("flow".to_string(), "C:/t/flow-1.exe".to_string())]));
    }

    #[test]
    fn functions_keep_repo_crates_with_hit_and_all_spans() {
        let j = r#"{"data":[{"functions":[
          {"name":"a","count":3,"filenames":["C:\\r\\crates\\ai\\src\\caps.rs"],"regions":[[10,1,14,2,3,0,0,0],[12,5,12,9,0,0,0,0],[1,1,99,1,0,1,0,1]]},
          {"name":"b","count":0,"filenames":["C:\\r\\crates\\ai\\src\\caps.rs"],"regions":[[20,1,25,2,0,0,0,0]]},
          {"name":"b","count":2,"filenames":["C:\\r\\crates\\ai\\src\\caps.rs"],"regions":[[20,1,25,2,2,0,0,0]]},
          {"name":"c","count":1,"filenames":["C:\\r\\tools\\x.rs"],"regions":[[1,1,2,2,1,0,0,0]]},
          {"name":"d","count":1,"filenames":["C:\\Users\\u\\.cargo\\registry\\x.rs"],"regions":[[1,1,2,2,1,0,0,0]]}
        ]}]}"#;
        let f = functions(j, Path::new("C:\\r")).unwrap();
        assert_eq!(f.len(), 1, "{f:?}");
        let (hit, all) = &f["crates/ai/src/caps.rs"];
        assert_eq!(ranges(hit.clone()), [(10, 14), (20, 25)], "제네릭 사본 하나라도 지나가면 지나간 것");
        assert_eq!(ranges(all.clone()), [(10, 14), (20, 25)]);
    }

    #[test]
    fn no_tests_ran_only_when_every_binary_ran_zero() {
        assert!(ran_none(
            "
running 0 tests

test result: ok. 0 passed;"
        ));
        assert!(!ran_none(
            "running 0 tests
running 3 tests
..."
        ));
        assert!(!ran_none(""), "출력을 못 읽으면 돈 것으로 본다");
    }

    #[test]
    fn default_profiles_move_out_of_the_crate_folder() {
        let d = util::TempDir::new("pi-measure-t").unwrap();
        let (krate, into) = (d.path().join("crate"), d.path().join("into"));
        util::write(&krate.join("default_1_0_2.profraw"), "p").unwrap();
        util::write(&krate.join("Cargo.toml"), "x").unwrap();
        std::fs::create_dir_all(&into).unwrap();
        adopt_default_profiles(&krate, &into);
        assert!(!krate.join("default_1_0_2.profraw").exists() && into.join("default_1_0_2.profraw").exists());
        assert!(krate.join("Cargo.toml").exists());
    }

    #[test]
    fn ranges_merge_overlaps() {
        assert_eq!(ranges(BTreeSet::from([(1, 5), (3, 8), (10, 12)])), [(1, 8), (10, 12)]);
    }
}
