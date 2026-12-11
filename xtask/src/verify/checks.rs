//! 정적 검사 4 ~ 10 (늘 모든 모듈에 돈다). 판정은 옛 verify.sh 와 같다.

use std::path::Path;

use regex::Regex;

use crate::common::say;

use super::report::Report;
use super::shared::{
    DENY_VERSION, grep_lines, missing_ids, module_dirs_of, origin_ok, outside_hosts, rust_off_rx,
    say_lines, secret_rx, test_dir, walk_files, web_off_rx,
};
use super::sys::{capture, cmd, git, strs, sub};

/// 잠긴 시험의 상태.
#[derive(Debug, PartialEq, Eq)]
pub enum Lock {
    /// red 태그가 있고 시험 폴더가 그대로다.
    Same,
    /// 태그 뒤 시험 파일이 바뀌었다(바뀐 목록 `git diff --stat`).
    Changed(String),
    /// 태그 뒤 새(추적 안 된) 시험 파일이 있다.
    NewFiles(String),
    /// red 태그가 없다.
    NoTag,
}

/// 모듈의 잠긴 시험이 red 태그 그대로인가.
pub fn lock_state(root: &Path, m: &str) -> Lock {
    let tag = format!("refs/tags/red/{m}");
    if git(root, &["rev-parse", "-q", "--verify", &tag]).0 != 0 {
        return Lock::NoTag;
    }
    let td = test_dir(m);
    let red = format!("red/{m}");
    if git(root, &["diff", "--quiet", &red, "--", &td]).0 != 0 {
        return Lock::Changed(git(root, &["diff", "--stat", &red, "--", &td]).1);
    }
    let (_, new) = git(root, &["ls-files", "-o", "--exclude-standard", "--", &td]);
    if new.trim().is_empty() {
        Lock::Same
    } else {
        Lock::NewFiles(new)
    }
}

/// 4 잠긴 테스트.
pub fn locked_tests(r: &mut Report, root: &Path, mods: &[String], strict: impl Fn(&str) -> bool) {
    for m in mods {
        match lock_state(root, m) {
            Lock::Same => r.ok(&format!("4 잠긴 테스트 그대로: {m}")),
            Lock::Changed(stat) => {
                r.bad(&format!("4 잠긴 테스트가 바뀜: {m} — 고치기: git checkout red/{m} -- <tests 폴더> 로 되돌리고 src 를 고친다. 테스트가 틀렸으면 멈추고 알린다"));
                say(stat.trim_end());
            }
            Lock::NewFiles(list) => {
                r.bad(&format!("4 잠긴 뒤 새 테스트 파일: {m} — 고치기: 그 파일을 지운다. 더 볼 것은 src 안의 단위 테스트로 쓴다"));
                say(list.trim_end());
            }
            Lock::NoTag if strict(m) => r.bad(&format!(
                "4 red 태그 없음: {m} — 고치기: G1(cargo xtask red {m})을 통과시키고 잠근 뒤에 구현한다"
            )),
            Lock::NoTag => say(&format!("- 4 {m}: red 태그 없음 (아직 G1 전)")),
        }
    }
}

/// 5 필수 번호 · 5b 원본 동작 근거.
pub fn ids_and_origin(r: &mut Report, root: &Path, mods: &[String]) {
    let doc = |m: &str| root.join(format!("docs/dev/modules/{m}.md")).is_file();
    for m in mods {
        if !doc(m) {
            r.bad(&format!("5 지시서 없음: {m}"));
            continue;
        }
        let miss = missing_ids(root, m);
        if miss.is_empty() {
            r.ok(&format!("5 필수 번호: {m}"));
        } else {
            r.bad(&format!("5 필수 번호 빠짐 ({m}): {} — 고치기: 그 번호를 확인하는 테스트에 '// 검증: 번호' 주석을 단다", miss.join(" ")));
        }
    }
    for m in mods.iter().filter(|m| doc(m)) {
        if origin_ok(root, m) {
            r.ok(&format!("5b 원본 동작 근거: {m}"));
        } else {
            r.bad(&format!("5b 원본 동작 근거 없음 ({m}) — 고치기: 지시서에 '## 원본 동작 근거' 절을 두고 따르는 조사 문서(docs/research/…)의 절을 적는다. 원본에 없는 기능이면 '원본에 없음(우리 고유)'이라고 적는다"));
        }
    }
}

/// 6 아키텍처 · 컨벤션 (`check-arch --only <폴더,…>`).
pub fn arch(r: &mut Report, root: &Path, picks: &[String]) {
    let only: String = module_dirs_of(picks)
        .iter()
        .map(|d| format!(",{d}"))
        .collect();
    let (code, out) = capture(sub(root, "check-arch", &strs(&["--only", &only])));
    if code == 0 {
        r.ok("6 아키텍처 · 컨벤션");
    } else {
        r.bad("6 아키텍처 · 컨벤션");
        say(out.trim_end_matches('\n'));
    }
}

/// 저장소의 파일(추적 · 새 파일, .gitignore 밖).
fn repo_files(root: &Path) -> Vec<String> {
    let (_, out) = git(root, &["ls-files", "-co", "--exclude-standard"]);
    out.lines()
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// 비밀처럼 보이는 줄과 들어오면 안 되는 비밀 파일 이름.
pub fn secrets_found(root: &Path) -> (Vec<String>, Vec<String>) {
    let files = repo_files(root);
    let hits = secret_rx().map_or_else(Vec::new, |rx| grep_lines(root, &files, &rx));
    let bad_name = Regex::new(r"(^|/)(\.env(\..*)?|auth\.json)$").ok();
    let names = files
        .into_iter()
        .filter(|f| {
            bad_name.as_ref().is_some_and(|rx| rx.is_match(f)) && !f.ends_with(".env.example")
        })
        .collect();
    (hits, names)
}

/// 7 비밀 글자.
pub fn secrets(r: &mut Report, root: &Path) {
    let (hits, names) = secrets_found(root);
    if hits.is_empty() && names.is_empty() {
        r.ok("7 비밀 글자 없음");
        return;
    }
    r.bad("7 비밀 글자 — 고치기: 그 값을 지우고 진짜처럼 보이지 않는 시험용 글자로 바꾼다. 진짜 키였다면 멈추고 사용자에게 알린다(재발급 필요)");
    for l in hits.iter().chain(names.iter()) {
        say(&l.chars().take(100).collect::<String>());
    }
}

/// 8 테스트에 바깥 주소.
pub fn outside(r: &mut Report, root: &Path, mods: &[String]) {
    let mut any = false;
    for m in mods {
        let oh = outside_hosts(root, m);
        if !oh.is_empty() {
            r.bad(&format!(
                "8 테스트에 바깥 주소: {m} — 고치기: 로컬 가짜 서버 주소를 넘긴다"
            ));
            say_lines(&oh);
            any = true;
        }
    }
    if !any {
        r.ok("8 테스트에 바깥 주소 없음");
    }
}

/// 검사를 끈 곳(`경로:줄:글`): Rust 의 `#[ignore]` · `#[allow]`, 화면 · 시험 TS 의 끄는 주석 · `.skip` · `.only`.
pub fn checks_off(root: &Path, srcdirs: &[String]) -> Vec<String> {
    let mut rs = Vec::new();
    let mut web = Vec::new();
    for d in srcdirs {
        for f in walk_files(root, d, &[]) {
            if f.ends_with(".rs") {
                rs.push(f);
            }
        }
        for f in walk_files(root, d, &["node_modules", "dist"]) {
            let web_ext = [".ts", ".js", ".mjs", ".cjs", ".html"];
            if web_ext.iter().any(|e| f.ends_with(e)) {
                web.push(f);
            }
        }
    }
    let mut out = rust_off_rx().map_or_else(Vec::new, |rx| grep_lines(root, &rs, &rx));
    out.extend(web_off_rx().map_or_else(Vec::new, |rx| grep_lines(root, &web, &rx)));
    out
}

/// 9 검사를 끈 곳.
pub fn off(r: &mut Report, root: &Path, srcdirs: &[String]) {
    let found = checks_off(root, srcdirs);
    if found.is_empty() {
        r.ok("9 검사를 끈 곳 없음");
    } else {
        r.bad("9 검사를 끈 곳 — 고치기: #[ignore] · #[allow] · eslint-disable · @ts-ignore · .skip · .only 를 지우고 원인을 고친다");
        say_lines(&found);
    }
}

/// `grep -E -A<n> '^error'` 처럼: `error` 로 시작하는 줄과 뒤 `n`줄, 떨어진 묶음 사이에는 `--`.
pub fn error_blocks(text: &str, after: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut keep = vec![false; lines.len()];
    for (i, l) in lines.iter().enumerate() {
        if l.starts_with("error") {
            for k in keep.iter_mut().skip(i).take(after + 1) {
                *k = true;
            }
        }
    }
    let mut out = Vec::new();
    let mut prev: Option<usize> = None;
    for (i, l) in lines.iter().enumerate().filter(|(i, _)| keep[*i]) {
        if prev.is_some_and(|p| i > p + 1) {
            out.push("--".to_string());
        }
        out.push((*l).to_string());
        prev = Some(i);
    }
    out
}

/// 10 공급망 (cargo-deny, 오프라인으로 되는 것만).
pub fn supply_chain(r: &mut Report, root: &Path) {
    if capture(cmd(root, "cargo", &strs(&["deny", "--version"]))).0 != 0 {
        r.bad(&format!("10 공급망 (cargo-deny): cargo-deny 가 없다 — 고치기: cargo install cargo-deny --version {DENY_VERSION} --locked"));
        return;
    }
    let args = strs(&["deny", "--offline", "check", "licenses", "bans", "sources"]);
    let (code, out) = capture(cmd(root, "cargo", &args));
    if code == 0 {
        r.ok("10 공급망 (cargo-deny)");
        return;
    }
    r.bad("10 공급망 (cargo-deny) — 고치기: 아래 error 를 본다. 허용 밖 라이선스 · git 출처 · 금지 크레이트는 더하지 말고 멈춰 알린다(deny.toml 은 사용자 확인 뒤 조정자만 고친다)");
    let blocks: Vec<String> = error_blocks(&out, 6).into_iter().take(60).collect();
    say_lines(&blocks);
}
