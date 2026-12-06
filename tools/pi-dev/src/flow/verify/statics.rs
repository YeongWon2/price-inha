//! 빠른 정적 검사(4 ~ 11). 영향 범위에서도 모든 모듈에 돈다.

use std::path::{Path, PathBuf};

use regex::Regex;

use super::{Run, has, test_dir};
use crate::core::proc::{Cmd, Output, self_exe};
use crate::core::{Repo, git};
use crate::flow::affected::Plan;

const DENY_VERSION: &str = "0.20.2";
const ID_RX: &str = r"\b[A-Z]{1,2}[0-9]+(-[0-9]+)?\b";
/// 키처럼 생긴 글자. 이 파일 자체가 걸리지 않게 모양을 쪼개 쓴다.
const SECRET_RX: &str = concat!(
    "sk-ant",
    "-[A-Za-z0-9_-]{20,}|sk",
    "-[A-Za-z0-9]{32,}|gh[pousr]",
    "_[A-Za-z0-9]{30,}|AGE-SECRET",
    "-KEY-1[A-Z0-9]{20,}|-----BEGIN [A-Z ]*PRIVATE",
    " KEY|eyJ[A-Za-z0-9_-]{20,}\\.e",
    "yJ[A-Za-z0-9_-]{20,}\\."
);
const OUTSIDE_RX: &str = r"tossinvest\.com|anthropic\.com|openai\.com|googleapis\.com";
const RUST_OFF_RX: &str = r"#!?\[(cfg_attr\([^]]*)?(ignore|allow)\b";
const WEB_OFF_RX: &str = r"(//|/\*)[[:space:]]*(eslint-disable|eslint-enable|eslint[[:space:]]|@ts-(ignore|nocheck|expect-error))|\b(it|test|describe)\.(only|skip|fixme)\(|\bx(it|test|describe)\(";

/// 폴더 아래 파일(재귀, 이름 순). `skip_dirs` 이름의 폴더는 들어가지 않는다.
fn files_under(dir: &Path, skip_dirs: &[&str]) -> Vec<PathBuf> {
    if dir.is_file() {
        return vec![dir.to_path_buf()];
    }
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if !skip_dirs.contains(&name.as_str()) {
                    stack.push(p);
                }
            } else {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// 글로 읽을 수 있는 파일(NUL이 있으면 이진 파일로 보고 건너뜀 — `grep -I`).
fn text_of(p: &Path) -> Option<String> {
    let b = std::fs::read(p).ok()?;
    (!b.contains(&0)).then(|| String::from_utf8_lossy(&b).into_owned())
}

/// `grep -rn`처럼 `경로:줄:글`.
fn grep(root: &Path, files: &[PathBuf], rx: Option<&Regex>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(rx) = rx else { return out };
    for f in files {
        let Some(t) = text_of(f) else { continue };
        let rel = crate::core::util::rel(root, f);
        for (i, l) in t.lines().enumerate() {
            if rx.is_match(l) {
                out.push(format!("{rel}:{}:{l}", i + 1));
            }
        }
    }
    out
}

/// 고정 정규식(컴파일은 시험 `fixed_regexes_compile_and_catch`가 확인한다. 안 되면 아무것도 잡지 않는다).
fn rx(s: &str) -> Option<Regex> {
    Regex::new(s).ok()
}

fn found<'a>(r: Option<&Regex>, l: &'a str) -> Vec<&'a str> {
    r.map(|r| r.find_iter(l).map(|x| x.as_str()).collect()).unwrap_or_default()
}

/// 4 잠긴 테스트(red 태그 뒤로 tests/가 바뀌지 않았는가).
pub fn locked(r: &mut Run<'_>, mods: &[String], picked: bool, focus: &str) {
    let root = r.repo.root.clone();
    for m in mods {
        let dir = test_dir(m);
        let tag = format!("red/{m}");
        if git::tag_exists(&root, &tag) {
            if !git::run(&root, &["diff", "--quiet", &tag, "--", &dir]).ok() {
                r.bad(&format!("4 잠긴 테스트가 바뀜: {m} — 고치기: git checkout red/{m} -- <tests 폴더> 로 되돌리고 src 를 고친다. 테스트가 틀렸으면 멈추고 알린다"));
                print!("{}", git::run(&root, &["diff", "--stat", &tag, "--", &dir]).stdout);
                continue;
            }
            let new = git::run(&root, &["ls-files", "-o", "--exclude-standard", "--", &dir]).stdout;
            if new.trim().is_empty() {
                r.ok(&format!("4 잠긴 테스트 그대로: {m}"));
            } else {
                r.bad(&format!(
                    "4 잠긴 뒤 새 테스트 파일: {m} — 고치기: 그 파일을 지운다. 더 볼 것은 src 안의 단위 테스트로 쓴다"
                ));
                print!("{new}");
            }
        } else if picked || has(focus, m) {
            r.bad(&format!("4 red 태그 없음: {m} — 고치기: G1(cargo pi red {m})을 통과시키고 잠근 뒤에 구현한다"));
        } else {
            println!("- 4 {m}: red 태그 없음 (아직 G1 전)");
        }
    }
}

/// 지시서의 `## <절>` 아래 줄들.
fn section(doc: &str, name: &str) -> Vec<String> {
    let mut on = false;
    let mut out = Vec::new();
    for l in doc.lines() {
        if l.starts_with(&format!("## {name}")) {
            on = true;
        } else if l.starts_with("## ") {
            on = false;
        } else if on {
            out.push(l.to_string());
        }
    }
    out
}

/// 지시서의 "필수 번호" 가운데 시험의 `// 검증:` 주석에 없는 것(이름 순).
#[must_use]
pub fn missing_ids(repo: &Repo, m: &str, doc: &str) -> Vec<String> {
    let id = rx(ID_RX);
    let need: std::collections::BTreeSet<String> =
        section(doc, "필수 번호").iter().flat_map(|l| found(id.as_ref(), l)).map(str::to_string).collect();
    let mut have = std::collections::BTreeSet::new();
    for f in files_under(&repo.path(&test_dir(m)), &[]) {
        for l in text_of(&f).unwrap_or_default().lines().filter(|l| l.trim_start().starts_with("// 검증:")) {
            have.extend(found(id.as_ref(), l).into_iter().map(str::to_string));
        }
    }
    need.difference(&have).cloned().collect()
}

/// 모듈 시험에서 실제 바깥 주소를 쓰는 줄(`경로:줄:글`).
#[must_use]
pub fn outside_hits(repo: &Repo, m: &str) -> Vec<String> {
    grep(&repo.root, &files_under(&repo.path(&test_dir(m)), &[]), rx(OUTSIDE_RX).as_ref())
}

/// 5 필수 번호 · 5b 원본 동작 근거.
pub fn ids(r: &mut Run<'_>, mods: &[String]) {
    let mut docs = Vec::new();
    for m in mods {
        let Ok(doc) = crate::core::util::read(&r.repo.path(&format!("docs/dev/modules/{m}.md"))) else {
            r.bad(&format!("5 지시서 없음: {m}"));
            continue;
        };
        let miss = missing_ids(r.repo, m, &doc);
        if miss.is_empty() {
            r.ok(&format!("5 필수 번호: {m}"));
        } else {
            r.bad(&format!(
                "5 필수 번호 빠짐 ({m}): {} — 고치기: 그 번호를 확인하는 테스트에 '// 검증: 번호' 주석을 단다",
                miss.join(" ")
            ));
        }
        docs.push((m.clone(), doc));
    }
    let origin = rx(r"docs/research/[a-z-]+\.md|원본에 없음");
    for (m, doc) in docs {
        if section(&doc, "원본 동작 근거").iter().any(|l| origin.as_ref().is_some_and(|o| o.is_match(l))) {
            r.ok(&format!("5b 원본 동작 근거: {m}"));
        } else {
            r.bad(&format!("5b 원본 동작 근거 없음 ({m}) — 고치기: 지시서에 '## 원본 동작 근거' 절을 두고 따르는 조사 문서(docs/research/…)의 절을 적는다. 원본에 없는 기능이면 '원본에 없음(우리 고유)'이라고 적는다"));
        }
    }
}

/// 6 아키텍처 · 컨벤션(`cargo pi arch`를 같은 실행 파일로 부른다).
pub fn arch(r: &mut Run<'_>, picks: &[String]) {
    let only: String = picks.iter().flat_map(|m| [",crates/", m.as_str()]).collect();
    let exe = self_exe();
    let o = Cmd::new(&exe)
        .cwd(&r.repo.root)
        .env("PI_ROOT", &r.repo.root.to_string_lossy())
        .args(["arch", "--only", &only])
        .run_merged();
    if o.ok() {
        r.ok("6 아키텍처 · 컨벤션");
    } else {
        r.bad("6 아키텍처 · 컨벤션");
        print!("{}", o.stdout);
    }
}

/// 7 비밀 글자.
pub fn secrets(r: &mut Run<'_>) {
    let root = r.repo.root.clone();
    let listed = git::run(&root, &["ls-files", "-co", "--exclude-standard"]).stdout;
    let files: Vec<PathBuf> = listed.lines().map(|f| root.join(f)).filter(|p| p.is_file()).collect();
    let sec = grep(&root, &files, rx(SECRET_RX).as_ref());
    let env_rx = rx(r"(^|/)(\.env(\..*)?|auth\.json)$");
    let named: Vec<&str> = listed
        .lines()
        .filter(|f| env_rx.as_ref().is_some_and(|r| r.is_match(f)) && !f.ends_with(".env.example"))
        .collect();
    if sec.is_empty() && named.is_empty() {
        r.ok("7 비밀 글자 없음");
        return;
    }
    r.bad("7 비밀 글자 — 고치기: 그 값을 지우고 진짜처럼 보이지 않는 시험용 글자로 바꾼다. 진짜 키였다면 멈추고 사용자에게 알린다(재발급 필요)");
    for l in sec.iter().map(String::as_str).chain(named) {
        println!("{}", l.chars().take(100).collect::<String>());
    }
}

/// 8 테스트에 바깥 주소.
pub fn outside(r: &mut Run<'_>, mods: &[String]) {
    let mut any = false;
    for m in mods {
        let hits = outside_hits(r.repo, m);
        if !hits.is_empty() {
            r.bad(&format!("8 테스트에 바깥 주소: {m} — 고치기: 로컬 가짜 서버 주소를 넘긴다"));
            println!("{}", hits.join("\n"));
            any = true;
        }
    }
    if !any {
        r.ok("8 테스트에 바깥 주소 없음");
    }
}

/// 9 검사 끄기(Rust의 #[ignore] · #[allow], 화면 · 시험 TS의 eslint-disable · @ts-ignore · .skip · .only).
pub fn off(r: &mut Run<'_>, picks: &[String]) {
    let dirs: Vec<String> =
        if picks.is_empty() { vec!["crates".into()] } else { picks.iter().map(|m| format!("crates/{m}")).collect() };
    let (mut rs, mut web) = (Vec::new(), Vec::new());
    for d in &dirs {
        for f in files_under(&r.repo.path(d), &[]) {
            if f.extension().is_some_and(|e| e == "rs") {
                rs.push(f);
            }
        }
        for f in files_under(&r.repo.path(d), &["node_modules", "dist"]) {
            let ext = f.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
            if ["ts", "js", "mjs", "cjs", "html"].contains(&ext.as_str()) {
                web.push(f);
            }
        }
    }
    let mut hits = grep(&r.repo.root, &rs, rx(RUST_OFF_RX).as_ref());
    hits.extend(grep(&r.repo.root, &web, rx(WEB_OFF_RX).as_ref()));
    if hits.is_empty() {
        r.ok("9 검사를 끈 곳 없음");
    } else {
        r.bad("9 검사를 끈 곳 — 고치기: #[ignore] · #[allow] · eslint-disable · @ts-ignore · .skip · .only 를 지우고 원인을 고친다");
        println!("{}", hits.join("\n"));
    }
}

/// 10 공급망(cargo-deny, 오프라인으로 되는 것만).
pub fn deny(r: &mut Run<'_>) {
    if !r.cargo().args(["deny", "--version"]).run().ok() {
        r.bad(&format!("10 공급망 (cargo-deny): cargo-deny 가 없다 — 고치기: cargo install cargo-deny --version {DENY_VERSION} --locked"));
        return;
    }
    let o = r.cargo().args(["deny", "--offline", "check", "licenses", "bans", "sources"]).run_merged();
    if o.ok() {
        r.ok("10 공급망 (cargo-deny)");
        return;
    }
    r.bad("10 공급망 (cargo-deny) — 고치기: 아래 error 를 본다. 허용 밖 라이선스 · git 출처 · 금지 크레이트는 더하지 말고 멈춰 알린다(deny.toml 은 사용자 확인 뒤 조정자만 고친다)");
    println!("{}", error_blocks(&o));
}

/// `grep -E -A6 '^error' | head -60`.
fn error_blocks(o: &Output) -> String {
    let lines: Vec<&str> = o.stdout.lines().collect();
    let mut keep = vec![false; lines.len()];
    for (i, l) in lines.iter().enumerate() {
        if l.starts_with("error") {
            for k in keep.iter_mut().skip(i).take(7) {
                *k = true;
            }
        }
    }
    let mut out = Vec::new();
    let mut last: Option<usize> = None;
    for (i, l) in lines.iter().enumerate().filter(|(i, _)| keep[*i]) {
        if last.is_some_and(|j| i > j + 1) {
            out.push("--");
        }
        out.push(l);
        last = Some(i);
    }
    out.into_iter().take(60).collect::<Vec<_>>().join("\n")
}

/// 11 설치 스크립트 시험(전체 범위에서만).
pub fn install(r: &mut Run<'_>, p: &Plan) {
    match p.get("INSTALL") {
        "run" => {
            let exe = self_exe();
            let c = Cmd::new(&exe).cwd(&r.repo.root).env("PI_ROOT", &r.repo.root.to_string_lossy()).arg("test-install");
            if r.run_fix(
                "11 설치 스크립트 시험 (cargo pi test-install)",
                Some("아래 ✗ 줄의 동작을 install.sh 에서 고친다(sha256 확인 · https 만 · sudo 없음 · 셸 설정 안 고침). 시험이 틀렸으면 멈추고 알린다"),
                &c,
            ) {
                r.rec("install", p.get("FP_INSTALL"), &[]);
            }
        }
        "done" => r.ok("11 설치 스크립트 시험 — 캐시"),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::{ID_RX, OUTSIDE_RX, RUST_OFF_RX, SECRET_RX, WEB_OFF_RX, section};
    use regex::Regex;

    #[test]
    fn fixed_regexes_compile_and_catch() {
        for r in [ID_RX, OUTSIDE_RX, RUST_OFF_RX, SECRET_RX, WEB_OFF_RX] {
            assert!(Regex::new(r).is_ok(), "{r}");
        }
        let off = Regex::new(RUST_OFF_RX).ok();
        assert!(off.as_ref().is_some_and(|r| r.is_match("#[allow(dead_code)]")));
        assert!(off.as_ref().is_some_and(|r| r.is_match("#![cfg_attr(test, allow(x))]")));
        let web = Regex::new(WEB_OFF_RX).ok();
        assert!(web.as_ref().is_some_and(|r| r.is_match("  it.only('x', () => {})")));
        assert!(web.as_ref().is_some_and(|r| r.is_match("// eslint-disable-next-line")));
        let sec = Regex::new(SECRET_RX).ok();
        let fake = format!("{}{}", "sk-ant-", "a".repeat(24));
        assert!(sec.as_ref().is_some_and(|r| r.is_match(&fake)));
    }

    #[test]
    fn section_lines() {
        let doc = "# x\n## 필수 번호\n- E1, E2\n## 원본 동작 근거\n- 원본에 없음\n";
        assert_eq!(section(doc, "필수 번호"), ["- E1, E2"]);
    }
}
