//! 2. 금지 모양 · 3. 구조 · 4. 크기.

use regex::Regex;

use super::{Ctx, Fatal, py};

const CFG_TEST: &str = r"^\s*#\[cfg\(test\)\]";
const FN_START: &str = r"^\s*(pub(\([^)]*\))?\s+)?(const\s+)?(async\s+)?(unsafe\s+)?fn\s+(\w+)";

fn rx(pattern: &str) -> Result<Regex, Fatal> {
    Regex::new(pattern).map_err(|e| Fatal::err(format!("정규식 {pattern}: {e}")))
}

/// 코드에 있으면 안 되는 모양(`[[patterns]]`). 주석(`//` 뒤)은 보지 않는다.
pub fn patterns(cx: &mut Ctx) -> Result<(), Fatal> {
    let cfg_test = rx(CFG_TEST)?;
    let list = cx
        .rules
        .get("patterns")
        .and_then(toml::Value::as_array)
        .cloned()
        .unwrap_or_default();
    for pat in list.iter().filter_map(toml::Value::as_table) {
        let re = rx(py::tstr(pat, "regex"))?;
        let excepts = py::tlist(pat, "except");
        let except_tests = py::truthy(pat.get("except_tests"));
        let (id, why, fix) = (
            py::tstr(pat, "id"),
            py::tstr(pat, "why"),
            py::tstr(pat, "fix"),
        );
        for scope in py::tlist(pat, "scope") {
            for (path, rel) in py::rs_files(&cx.root, &scope, !except_tests) {
                if excepts.iter().any(|e| rel.starts_with(&format!("{e}/"))) {
                    continue;
                }
                let text = py::read_text(&path).map_err(Fatal::err)?;
                for (idx, line) in py::splitlines(&text).into_iter().enumerate() {
                    if except_tests && cfg_test.is_match(line) {
                        break; // 파일 끝의 단위 테스트 모듈부터는 뺀다
                    }
                    if re.is_match(py::strip_comment(line)) {
                        cx.report(id, &format!("{rel}:{}", idx + 1), why, fix);
                    }
                }
            }
        }
    }
    Ok(())
}

/// 실행 파일은 하나 · 라이브러리의 오류 타입은 `src/error.rs`.
pub fn structure(cx: &mut Ctx) {
    let st = cx.section("structure").cloned().unwrap_or_default();
    let no_main = py::truthy(st.get("lib_crates_have_no_main"));
    let error_rs = py::truthy(st.get("lib_crates_have_error_rs"));
    for name in cx.crates.clone() {
        let Some(rule) = cx.crate_rule(&name).cloned() else {
            continue;
        };
        let d = py::tstr(&rule, "dir");
        // 결정 38: 하네스(xtask)는 개발 도구 실행 파일
        let is_bin = name == "price-inha" || py::truthy(rule.get("tool"));
        if no_main && !is_bin && cx.root.join(d).join("src/main.rs").exists() {
            cx.report(
                "ARCH-ONE-BIN",
                &format!("{d}/src/main.rs"),
                "실행 파일은 price-inha 하나다",
                "main.rs 를 지우고 필요한 것은 lib 의 공개 함수로 둔다",
            );
        }
        if error_rs && !is_bin {
            let src = cx.root.join(d).join("src");
            let has_code = py::rglob_rs(&cx.root, &format!("{d}/src"))
                .iter()
                .any(|(p, _)| {
                    py::read_text(p).is_ok_and(|t| {
                        py::splitlines(&t).iter().any(|l| {
                            let s = py::strip(l);
                            !s.is_empty() && !s.starts_with("//")
                        })
                    })
                });
            if has_code && !src.join("error.rs").exists() {
                cx.report(
                    "CONV-ERROR-FILE",
                    &format!("{d}/src/"),
                    "라이브러리의 오류 타입은 src/error.rs 에 둔다",
                    "오류 enum(thiserror)을 src/error.rs 로 옮기고 lib.rs 에서 pub use 한다",
                );
            }
        }
    }
}

/// 한도 값(정수). 없으면 `None`(한도 없음).
fn limit(cx: &Ctx, key: &str) -> Option<i64> {
    let v = cx.section("limits")?.get(key)?;
    v.as_integer()
        .or_else(|| v.as_float().map(|f| f.ceil() as i64))
}

/// 파일 하나 · 함수 하나의 줄 수 한도(단위 테스트 모듈은 빼고 센다).
pub fn sizes(cx: &mut Ctx) {
    let (Ok(cfg_test), Ok(fn_rx)) = (Regex::new(CFG_TEST), Regex::new(FN_START)) else {
        return;
    };
    let (max_src, max_fn) = (limit(cx, "max_src_lines"), limit(cx, "max_fn_lines"));
    for name in cx.crates.clone() {
        let Some(rule) = cx.crate_rule(&name).cloned() else {
            continue;
        };
        let base = format!("{}/src", py::tstr(&rule, "dir"));
        for (path, rel) in py::rs_files(&cx.root, &base, true) {
            let Ok(text) = py::read_text(&path) else {
                continue;
            };
            let lines = py::splitlines(&text);
            let cut = lines
                .iter()
                .position(|l| cfg_test.is_match(l))
                .unwrap_or(lines.len());
            let body = &lines[..cut];
            if let Some(max) = max_src.filter(|m| body.len() as i64 > *m) {
                cx.report(
                    "CONV-FILE-SIZE",
                    &rel,
                    &format!("{}줄이다 (한도 {max}줄, 단위 테스트 제외)", body.len()),
                    "책임별로 파일을 나눈다",
                );
            }
            for (start, len, fname) in functions(body, &fn_rx) {
                if let Some(max) = max_fn.filter(|m| len as i64 > *m) {
                    cx.report(
                        "CONV-FN-SIZE",
                        &format!("{rel}:{}", start + 1),
                        &format!("함수 {fname} 가 {len}줄이다 (한도 {max}줄)"),
                        "단계별로 작은 함수로 나눈다",
                    );
                }
            }
        }
    }
}

/// 본문이 있는 함수마다 (시작 줄 번호(0부터), 줄 수, 이름). 중괄호의 깊이로 끝을 찾는다.
fn functions(body: &[&str], fn_rx: &Regex) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < body.len() {
        let Some(caps) = fn_rx.captures(body[i]) else {
            i += 1;
            continue;
        };
        let (mut depth, mut started, mut j) = (0i64, false, i);
        while j < body.len() {
            let code = py::strip_comment(body[j]);
            depth += code.matches('{').count() as i64 - code.matches('}').count() as i64;
            if code.contains('{') {
                started = true;
            }
            if (started && depth <= 0) || (!started && py::rstrip(code).ends_with(';')) {
                break;
            }
            j += 1;
        }
        if started {
            let name = caps.get(6).map_or("", |m| m.as_str()).to_string();
            out.push((i, j - i + 1, name));
        }
        i = j + 1;
    }
    out
}
