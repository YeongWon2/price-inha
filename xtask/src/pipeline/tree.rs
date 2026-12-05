//! 작업 트리 지문(옛 affected.py 의 tree_fp 와 같은 값). G1 이 확인한 트리를 잠글 때 다시 확인한다.

use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::process::{Command, Stdio};

/// 지문에 넣는 규칙 파일(옛 affected.py 의 RULE_INPUTS 와 같다).
const RULE_INPUTS: [&str; 5] = [
    "scripts",
    "xtask",
    "docs/dev/architecture.toml",
    "docs/dev/graph.toml",
    "deny.toml",
];

/// git 을 돌려 (끝 코드, 표준 출력만).
fn git_out(root: &Path, args: &[&str], env: &[(&str, &Path)]) -> (i32, String) {
    let mut c = Command::new("git");
    c.args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    for (k, v) in env {
        c.env(k, v);
    }
    match c.output() {
        Ok(o) => (
            o.status.code().unwrap_or(1),
            String::from_utf8_lossy(&o.stdout).into_owned(),
        ),
        Err(_) => (127, String::new()),
    }
}

/// 작업 트리(커밋 안 된 것 · 새 파일 포함, .gitignore 밖)를 git 트리로 적는다. 진짜 색인은 건드리지 않는다.
fn work_tree(root: &Path) -> String {
    let (_, idx) = git_out(root, &["rev-parse", "--git-path", "index"], &[]);
    let real = Path::new(idx.trim());
    let real = if real.is_absolute() {
        real.to_path_buf()
    } else {
        root.join(real)
    };
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("xtask-index-{}-{nanos}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let tmp = dir.join("index");
    let env = [("GIT_INDEX_FILE", tmp.as_path())];
    if real.exists() {
        let _ = std::fs::copy(&real, &tmp);
    } else {
        git_out(root, &["read-tree", "HEAD"], &env);
    }
    git_out(root, &["add", "-A", "--", "."], &env);
    let (code, tree) = git_out(root, &["write-tree"], &env);
    let _ = std::fs::remove_dir_all(&dir);
    if code == 0 {
        tree.trim().to_string()
    } else {
        String::new()
    }
}

/// 트리 안 경로마다 "경로=객체 id"(없으면 '-'). 같은 폴더의 것은 ls-tree 한 번으로 읽는다.
fn path_ids(
    root: &Path,
    tree: &str,
    paths: &[&str],
    ids: &mut HashMap<String, String>,
) -> Vec<String> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut outv = Vec::new();
    for p in paths {
        let parent = p
            .rsplit_once('/')
            .map(|(a, _)| a.to_string())
            .unwrap_or_default();
        if seen.insert(parent.clone()) {
            let mut args = vec!["ls-tree", "-z", tree];
            let dir = format!("{parent}/");
            if !parent.is_empty() {
                args.push(&dir);
            }
            let (_, o) = git_out(root, &args, &[]);
            for ent in o.split('\0') {
                if let Some((meta, name)) = ent.split_once('\t')
                    && let Some(id) = meta.split_whitespace().nth(2)
                {
                    ids.insert(name.to_string(), id.to_string());
                }
            }
        }
        outv.push(format!(
            "{p}={}",
            ids.get(*p).map(String::as_str).unwrap_or("-")
        ));
    }
    outv
}

/// 작업 트리에서 그 경로들(+ 규칙 파일)의 지문(옛 affected.py 의 tree_fp 와 같은 값).
pub fn tree_fp(root: &Path, paths: &[&str]) -> String {
    let tree = work_tree(root);
    let mut ids = HashMap::new();
    let mut parts = path_ids(root, &tree, paths, &mut ids);
    parts.extend(path_ids(root, &tree, &RULE_INPUTS, &mut ids));
    let h = hex::encode(Sha256::digest(parts.join("\n").as_bytes()));
    h.chars().take(20).collect()
}
