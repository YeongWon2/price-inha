//! 검사들이 함께 쓰는 표와 판정(옛 `scripts/lib.sh`). `docs/dev/pipeline.md` 6장과 같아야 한다.
//!
//! 경로는 모두 저장소 뿌리에서 본 상대 경로(`/` 구분)로 다룬다.

use std::collections::BTreeSet;
use std::path::Path;

use regex::Regex;

/// 모든 모듈(그래프 `docs/dev/graph.toml`과 같은 순서). 폴더는 `crates/<모듈>`.
pub const ALL_MODULES: [&str; 20] = [
    "store",
    "secrets",
    "ai",
    "market",
    "paper",
    "gate",
    "server",
    "template",
    "rules",
    "approval",
    "exec",
    "data",
    "trigger",
    "agent",
    "journal",
    "knowledge",
    "backup",
    "office",
    "notify",
    "channel",
];

/// 공급망 검사기 cargo-deny 의 고정 판(QMIT 결정 8).
pub const DENY_VERSION: &str = "0.20.2";

/// 아는 모듈인가.
pub fn is_module(m: &str) -> bool {
    ALL_MODULES.contains(&m)
}

/// 모듈 → `cargo -p` 인자.
pub fn module_pkgs(m: &str) -> Vec<String> {
    let pkg = if m == "server" {
        "price-inha".to_string()
    } else {
        format!("pi-{m}")
    };
    vec!["-p".to_string(), pkg]
}

/// 여러 모듈의 `cargo -p` 인자.
pub fn pkgs_of(mods: &[String]) -> Vec<String> {
    mods.iter().flat_map(|m| module_pkgs(m)).collect()
}

/// 검사하는 모듈: 크레이트가 이미 있는 것만.
pub fn existing_modules(root: &Path) -> Vec<String> {
    ALL_MODULES
        .iter()
        .filter(|m| root.join(format!("crates/{m}/Cargo.toml")).is_file())
        .map(|m| (*m).to_string())
        .collect()
}

/// 모듈들의 폴더(`crates/<모듈>`).
pub fn module_dirs_of(mods: &[String]) -> Vec<String> {
    mods.iter().map(|m| format!("crates/{m}")).collect()
}

/// 줄 목록을 한 줄씩 적는다(비었으면 아무것도 적지 않는다).
pub fn say_lines(lines: &[String]) {
    for l in lines {
        crate::common::say(l);
    }
}

/// 모듈의 시험 폴더.
pub fn test_dir(m: &str) -> String {
    format!("crates/{m}/tests")
}

/// 모듈의 화면 프로젝트(Vite) 폴더. `crates/<모듈>/web/package.json`이 있을 때만.
pub fn module_web(root: &Path, m: &str) -> Option<String> {
    let w = format!("crates/{m}/web");
    root.join(format!("{w}/package.json"))
        .is_file()
        .then_some(w)
}

/// 폴더 아래 모든 파일(재귀, 이름순). 폴더가 없으면 빈 목록. `skip_dirs` 이름의 폴더는 들어가지 않는다.
pub fn walk_files(root: &Path, rel: &str, skip_dirs: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    walk_into(root, rel.trim_end_matches('/'), skip_dirs, &mut out);
    out.sort();
    out
}

fn walk_into(root: &Path, rel: &str, skip_dirs: &[&str], out: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(root.join(rel)) else {
        return;
    };
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        let path = format!("{rel}/{name}");
        let Ok(ft) = ent.file_type() else { continue };
        if ft.is_dir() {
            if !skip_dirs.contains(&name.as_str()) {
                walk_into(root, &path, skip_dirs, out);
            }
        } else if ft.is_file() {
            out.push(path);
        }
    }
}

/// 파일을 글자로 읽는다(깨진 UTF-8 은 바꿔 읽음). NUL 이 있으면 이진 파일로 보고 `None`.
pub fn read_text(root: &Path, rel: &str) -> Option<String> {
    let bytes = std::fs::read(root.join(rel)).ok()?;
    if bytes.contains(&0) {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))
}

/// `grep -rn` 처럼 맞는 줄을 `경로:줄:글` 로 돌려준다.
pub fn grep_lines(root: &Path, files: &[String], rx: &Regex) -> Vec<String> {
    let mut out = Vec::new();
    for f in files {
        let Some(text) = read_text(root, f) else {
            continue;
        };
        for (i, line) in text.lines().enumerate() {
            if rx.is_match(line) {
                out.push(format!("{f}:{}:{line}", i + 1));
            }
        }
    }
    out
}

/// 마크다운에서 `## <제목>`으로 시작하는 절의 본문(다음 `## ` 앞까지).
pub fn section(text: &str, heading: &str) -> String {
    let mut on = false;
    let mut body = String::new();
    for line in text.lines() {
        if line.starts_with(heading) {
            on = true;
            continue;
        }
        if line.starts_with("## ") {
            on = false;
        }
        if on {
            body.push_str(line);
            body.push('\n');
        }
    }
    body
}

fn id_rx() -> Option<Regex> {
    Regex::new(r"\b[A-Z]{1,2}[0-9]+(-[0-9]+)?\b").ok()
}

fn ids_in(text: &str) -> BTreeSet<String> {
    let Some(rx) = id_rx() else {
        return BTreeSet::new();
    };
    rx.find_iter(text).map(|m| m.as_str().to_string()).collect()
}

/// 지시서의 "## 필수 번호" 아래 줄에서 번호를 뽑는다.
pub fn required_ids(root: &Path, m: &str) -> BTreeSet<String> {
    let text = read_text(root, &format!("docs/dev/modules/{m}.md")).unwrap_or_default();
    ids_in(&section(&text, "## 필수 번호"))
}

/// 시험의 `// 검증:` 주석에 적힌 번호.
pub fn covered_ids(root: &Path, m: &str) -> BTreeSet<String> {
    let Ok(rx) = Regex::new(r"^\s*// 검증:") else {
        return BTreeSet::new();
    };
    let mut ids = BTreeSet::new();
    for f in walk_files(root, &test_dir(m), &[]) {
        let Some(text) = read_text(root, &f) else {
            continue;
        };
        for line in text.lines().filter(|l| rx.is_match(l)) {
            ids.extend(ids_in(line));
        }
    }
    ids
}

/// 지시서가 요구하는데 시험이 덮지 않는 번호.
pub fn missing_ids(root: &Path, m: &str) -> Vec<String> {
    let covered = covered_ids(root, m);
    required_ids(root, m)
        .into_iter()
        .filter(|id| !covered.contains(id))
        .collect()
}

/// 시험이 실제 바깥 주소를 쓰는 줄(`경로:줄:글`).
pub fn outside_hosts(root: &Path, m: &str) -> Vec<String> {
    let Ok(rx) = Regex::new(r"tossinvest\.com|anthropic\.com|openai\.com|googleapis\.com") else {
        return Vec::new();
    };
    grep_lines(root, &walk_files(root, &test_dir(m), &[]), &rx)
}

/// 지시서에 "## 원본 동작 근거" 절이 있고, 조사 문서를 가리키거나 "원본에 없음"이라고 적었는가.
pub fn origin_ok(root: &Path, m: &str) -> bool {
    let text = read_text(root, &format!("docs/dev/modules/{m}.md")).unwrap_or_default();
    let body = section(&text, "## 원본 동작 근거");
    Regex::new(r"docs/research/[a-z-]+\.md|원본에 없음").is_ok_and(|rx| rx.is_match(&body))
}

/// 키처럼 생긴 글자. 이 글자 자체가 걸리지 않게 모양을 쪼개 쓴다.
pub fn secret_rx() -> Option<Regex> {
    let pat = concat!(
        "sk-ant",
        "-[A-Za-z0-9_-]{20,}|sk",
        "-[A-Za-z0-9]{32,}|gh[pousr]",
        "_[A-Za-z0-9]{30,}|AGE-SECRET",
        "-KEY-1[A-Z0-9]{20,}|-----BEGIN [A-Z ]*PRIVATE",
        " KEY|eyJ[A-Za-z0-9_-]{20,}\\.eyJ[A-Za-z0-9_-]{20,}\\."
    );
    Regex::new(pat).ok()
}

/// 검사를 끈 곳(Rust): `#[ignore]` · `#[allow]` (cfg_attr 안도).
pub fn rust_off_rx() -> Option<Regex> {
    Regex::new(concat!("#!?\\[(cfg_attr\\([^\\]]*)?(ignore|al", "low)\\b")).ok()
}

/// 검사를 끈 곳(화면 · 시험 TS): 린트 · 형 검사를 끄는 주석과 시험 건너뛰기 · 하나만 돌리기.
pub fn web_off_rx() -> Option<Regex> {
    Regex::new(concat!(
        r"(//|/\*)\s*(eslint-dis",
        r"able|eslint-enable|eslint\s|@ts-(ign",
        r"ore|nocheck|expect-error))|\b(it|test|describe)\.(only|skip|fixme)\(|\bx(it|test|describe)\("
    ))
    .ok()
}
