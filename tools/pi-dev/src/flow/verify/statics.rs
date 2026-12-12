//! 빠른 정적 검사(4 · 5b ~ 11). 영향 범위에서도 모든 모듈에 돈다.

use std::path::{Path, PathBuf};

use regex::Regex;

use super::{Run, test_dir};
use crate::core::proc::{Cmd, Output, self_exe};
use crate::core::{DOMAIN, Repo, git};
use crate::flow::affected::Plan;
use crate::flow::task;

const DENY_VERSION: &str = "0.20.2";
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
/// 원본 동작 근거(AGENTS 8): 따른 원본 이름이나 "원본에 없음".
pub const ORIGIN_RX: &str = r"원본: *(Hermes|OpenClaw|DeskRPG)|원본에 없음";
const OUTSIDE_RX: &str = r"tossinvest\.com|anthropic\.com|openai\.com|googleapis\.com";
const RUST_OFF_RX: &str = r"#!?\[(cfg_attr\([^]]*)?(ignore|allow)\b";
const WEB_OFF_RX: &str = r"(//|/\*)[[:space:]]*(eslint-disable|eslint-enable|eslint[[:space:]]|oxlint-disable|oxlint-enable|@ts-(ignore|nocheck|expect-error))|\b(it|test|describe)\.(only|skip|fixme)\(|\bx(it|test|describe)\(";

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

/// 4 잠긴 시험: 작업이 잠근 시험 파일이 잠근 때 지문 그대로인가(AGENTS 3).
pub fn locked(r: &mut Run<'_>, mods: &[String]) {
    let mut any = false;
    for l in task::locked_tests(r.repo).iter().filter(|l| mods.contains(&l.module)) {
        any = true;
        let at = format!("{} ({} {})", l.file, l.task, l.item);
        match task::lock_holds(r.repo, &l.file, &l.hash) {
            Some(true) if !l.hash.is_empty() => r.ok(&format!("4 잠긴 시험 그대로: {at}")),
            Some(_) if l.hash.is_empty() => r.bad(&format!(
                "4 잠근 지문이 없음: {at} — 고치기: cargo pi task test {} {} 로 다시 잠근다",
                l.item, l.file
            )),
            Some(_) => r.bad(&format!(
                "4 잠긴 시험이 바뀜: {at} — 고치기: 시험을 잠근 때로 되돌리고 src 를 고친다. 시험이 틀렸으면 멈추고 사람에게 알린다"
            )),
            None => r.bad(&format!("4 잠긴 시험이 없어짐: {at} — 고치기: 시험 파일을 되살린다")),
        }
    }
    if !any {
        println!("- 4 잠긴 시험 없음(이 범위에 작업이 잠근 시험이 없다)");
    }
}

/// 도메인 문서 `### <모듈>` 아래 줄들(다음 `###` · `##` 앞까지).
fn module_section(doc: &str, m: &str) -> Vec<String> {
    let head = format!("### {m}");
    let mut on = false;
    let mut out = Vec::new();
    for l in doc.lines() {
        if l.trim_end() == head {
            on = true;
        } else if l.starts_with("## ") || l.starts_with("### ") {
            on = false;
        } else if on {
            out.push(l.to_string());
        }
    }
    out
}

/// 모듈 시험에서 실제 바깥 주소를 쓰는 줄(`경로:줄:글`).
#[must_use]
pub fn outside_hits(repo: &Repo, m: &str) -> Vec<String> {
    grep(&repo.root, &files_under(&repo.path(&test_dir(repo, m)), &[]), rx(OUTSIDE_RX).as_ref())
}

/// 5b 원본 동작 근거: `docs/domain/origins.md`의 `### <모듈>` 절에 조사 문서나 "원본에 없음"이 있는가(AGENTS 8).
pub fn origins(r: &mut Run<'_>, mods: &[String]) {
    let path = format!("{DOMAIN}/origins.md");
    let Ok(doc) = crate::core::util::read(&r.repo.path(&path)) else {
        r.bad(&format!("5b {path} 없음 — 고치기: {} 틀로 만든다", crate::core::kit("templates/domain/origins.md")));
        return;
    };
    let origin = rx(ORIGIN_RX);
    for m in mods {
        if module_section(&doc, m).iter().any(|l| origin.as_ref().is_some_and(|o| o.is_match(l))) {
            r.ok(&format!("5b 원본 동작 근거: {m}"));
        } else {
            r.bad(&format!("5b 원본 동작 근거 없음 ({m}) — 고치기: {path} 에 '### {m}' 절을 두고 따른 원본을 '원본: Hermes · OpenClaw · DeskRPG' 꼴로 적는다. 원본에 없는 기능이면 '원본에 없음(우리 고유)'이라고 적는다"));
        }
    }
}

/// 6 아키텍처 · 컨벤션(`cargo pi arch`를 같은 실행 파일로 부른다).
pub fn arch(r: &mut Run<'_>, picks: &[String]) {
    let only: String = picks.iter().fold(String::new(), |mut acc, m| {
        acc.push(',');
        acc.push_str(&r.repo.module_dir(m));
        acc
    });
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

/// 9 검사 끄기(Rust의 #[ignore] · #[allow], 화면 · 시험 TS의 eslint-disable · oxlint-disable · @ts-ignore · .skip · .only).
pub fn off(r: &mut Run<'_>, picks: &[String]) {
    let dirs: Vec<String> = if picks.is_empty() {
        vec![r.repo.modules_parent()]
    } else {
        picks.iter().map(|m| r.repo.module_dir(m)).collect()
    };
    let (mut rs, mut web) = (Vec::new(), Vec::new());
    for d in &dirs {
        for f in files_under(&r.repo.path(d), &[]) {
            if f.extension().is_some_and(|e| e == "rs") {
                rs.push(f);
            }
        }
        for f in files_under(&r.repo.path(d), &["node_modules", "dist"]) {
            let ext = f.extension().map_or_default(|e| e.to_string_lossy().into_owned());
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
        r.bad("9 검사를 끈 곳 — 고치기: #[ignore] · #[allow] · eslint-disable · oxlint-disable · @ts-ignore · .skip · .only 를 지우고 원인을 고친다");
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

/// 저장소 검사(`[[check]]`, 결정 40): 저장소가 선언한 명령을 루트에서 부른다. 실행기는 그 일을 모른다.
pub fn repo_checks(r: &mut Run<'_>, p: &Plan) {
    let checks = r.repo.project().checks.clone();
    for (i, c) in checks.iter().enumerate() {
        match p.get(&format!("CHECK_{i}")) {
            "run" => {
                let Some((prog, args)) = c.run.split_first() else {
                    r.bad(&format!(
                        "{} — 명령이 비었다 — 고치기: workflow/project.toml [[check]] run 을 채운다",
                        c.name
                    ));
                    continue;
                };
                let cmd = Cmd::new(prog).cwd(&r.repo.root).args(args.iter().map(String::as_str));
                let label = format!("{} ({})", c.name, c.run.join(" "));
                if r.run_fix(&label, c.fix.as_deref(), &cmd) {
                    r.rec(&format!("check:{}", c.name), p.get(&format!("FP_CHECK_{i}")), &[]);
                }
            }
            "done" => r.ok(&format!("{} — 캐시", c.name)),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ORIGIN_RX, OUTSIDE_RX, RUST_OFF_RX, SECRET_RX, WEB_OFF_RX, module_section};
    use regex::Regex;

    #[test]
    fn fixed_regexes_compile_and_catch() {
        for r in [ORIGIN_RX, OUTSIDE_RX, RUST_OFF_RX, SECRET_RX, WEB_OFF_RX] {
            assert!(Regex::new(r).is_ok(), "{r}");
        }
        let off = Regex::new(RUST_OFF_RX).ok();
        assert!(off.as_ref().is_some_and(|r| r.is_match("#[allow(dead_code)]")));
        assert!(off.as_ref().is_some_and(|r| r.is_match("#![cfg_attr(test, allow(x))]")));
        let web = Regex::new(WEB_OFF_RX).ok();
        assert!(web.as_ref().is_some_and(|r| r.is_match("  it.only('x', () => {})")));
        assert!(web.as_ref().is_some_and(|r| r.is_match("// eslint-disable-next-line")));
        assert!(web.as_ref().is_some_and(|r| r.is_match("// oxlint-disable-next-line")));
        assert!(web.as_ref().is_some_and(|r| r.is_match("/* oxlint-enable */")));
        let sec = Regex::new(SECRET_RX).ok();
        let fake = format!("{}{}", "sk-ant-", "a".repeat(24));
        assert!(sec.as_ref().is_some_and(|r| r.is_match(&fake)));
    }

    #[test]
    fn module_section_lines() {
        let doc = "# x\n### ai\n- 따른 것: a — 원본: Hermes\n### agent\n- 원본에 없음\n## 끝\n- y\n";
        assert_eq!(module_section(doc, "ai"), ["- 따른 것: a — 원본: Hermes"]);
        assert_eq!(module_section(doc, "agent"), ["- 원본에 없음"]);
        assert_eq!(module_section(doc, "a"), [] as [std::string::String; 0]);
    }
}
