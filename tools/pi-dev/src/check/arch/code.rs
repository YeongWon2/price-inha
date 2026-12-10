//! 2. 금지 모양 · 3. 구조 · 4. 크기. 옛 단순함(줄 단위 정규식, `//` 앞까지 자르기, 중괄호 세기)을 그대로 따른다.

use regex::Regex;

use super::Ctx;
use super::py;
use super::rules::V;

/// `re.match(r"\s*#\[cfg\(test\)\]", line)`. 파이썬의 `\s`는 `\x1c`~`\x1f`도 받는다.
const CFG_TEST: &str = r"^[\s\x1c-\x1f]*#\[cfg\(test\)\]";
/// 옛 `fn_rx`(`re.match`라 앞에 `^`).
const FN_RX: &str = r"^[\s\x1c-\x1f]*(pub(\([^)]*\))?[\s\x1c-\x1f]+)?(const[\s\x1c-\x1f]+)?(async[\s\x1c-\x1f]+)?(unsafe[\s\x1c-\x1f]+)?fn[\s\x1c-\x1f]+(\w+)";

fn rx(p: &str) -> Result<Regex, String> {
    Regex::new(p).map_err(|e| format!("정규식 {p}: {e}"))
}

/// 유니코드 `\b`가 든 정규식은 ASCII가 아닌 줄에서 느린 길(PikeVM)로 빠진다. ASCII 줄에서는 뜻이 같은
/// 유니코드를 끈 바이트 판을 쓴다.
struct Rx {
    uni: Regex,
    ascii: regex::bytes::Regex,
}

impl Rx {
    fn new(p: &str) -> Result<Self, String> {
        let ascii =
            regex::bytes::RegexBuilder::new(p).unicode(false).build().map_err(|e| format!("정규식 {p}: {e}"))?;
        Ok(Self { uni: rx(p)?, ascii })
    }

    fn is_match(&self, s: &str) -> bool {
        if s.is_ascii() { self.ascii.is_match(s.as_bytes()) } else { self.uni.is_match(s) }
    }
}

/// 금지 모양 하나.
pub fn patterns(ctx: &mut Ctx) -> Result<(), String> {
    let cfg_test = rx(CFG_TEST)?;
    let list = ctx.rules.get("patterns").map_or_default(|p| p.items().to_vec());
    let mut seen = Seen::default();
    for pat in &list {
        pattern(ctx, pat, &cfg_test, &mut seen)?;
    }
    Ok(())
}

/// 규칙마다 같은 파일을 다시 훑고 읽지 않게 한 번 읽은 것을 둔다(결과와 차례는 같다).
#[derive(Default)]
struct Seen {
    lists: std::collections::HashMap<(String, bool), Vec<(String, std::path::PathBuf)>>,
    lines: std::collections::HashMap<std::path::PathBuf, Vec<String>>,
}

fn pattern(ctx: &mut Ctx, pat: &V, cfg_test: &Regex, seen: &mut Seen) -> Result<(), String> {
    let re = Rx::new(&pat.need("regex")?.py_str())?;
    let excepts: Vec<String> = pat.get("except").map_or_default(|e| e.items().iter().map(V::py_str).collect());
    let except_tests = pat.get("except_tests").is_some_and(V::truthy);
    for scope in pat.need("scope")?.items() {
        let key = (scope.py_str(), !except_tests);
        let files = seen.lists.entry(key).or_insert_with_key(|(s, t)| py::rs_files(&ctx.root, s, *t)).clone();
        for (rel, path) in files {
            if excepts.iter().any(|e| rel.starts_with(&format!("{e}/"))) {
                continue;
            }
            if !seen.lines.contains_key(&path) {
                let text = py::read(&path)?;
                seen.lines.insert(path.clone(), py::splitlines(&text).into_iter().map(str::to_string).collect());
            }
            let lines = seen.lines.get(&path).map_or_default(Vec::as_slice);
            let mut in_test_mod = false;
            for (i, line) in lines.iter().enumerate() {
                if except_tests && cfg_test.is_match(line) {
                    in_test_mod = true; // 파일 끝의 단위 테스트 모듈부터는 뺀다
                }
                if in_test_mod {
                    continue;
                }
                if re.is_match(py::strip_comment(line)) {
                    let (id, why, fix) =
                        (pat.need("id")?.py_str(), pat.need("why")?.py_str(), pat.need("fix")?.py_str());
                    ctx.report(&id, &format!("{rel}:{}", i + 1), &why, &fix);
                }
            }
        }
    }
    Ok(())
}

/// 코드가 있는 `.rs`가 하나라도 있는가(빈 줄 · `//` 줄만 있으면 없다).
fn has_code(ctx: &Ctx, src: &std::path::Path) -> Result<bool, String> {
    if !src.exists() {
        return Ok(false);
    }
    for p in py::rs_all(&ctx.root, src) {
        let text = py::read(&p)?;
        if py::splitlines(&text).iter().any(|l| !py::strip(l).is_empty() && !py::strip(l).starts_with("//")) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// ARCH-ONE-BIN · CONV-ERROR-FILE.
pub fn structure(ctx: &mut Ctx) -> Result<(), String> {
    let st = ctx.rules.get("structure").cloned().unwrap_or(V::Tab(Vec::new()));
    let flag = |k: &str| st.get(k).is_some_and(V::truthy);
    let bin = st.get("binary").map(V::py_str);
    let crates = ctx.rules.need("crates")?.clone();
    for (name, rule) in crates.entries() {
        let d = rule.need("dir")?.py_str();
        let is_bin = bin.as_deref() == Some(name.as_str());
        if flag("lib_crates_have_no_main") && !is_bin && ctx.root.join(&d).join("src/main.rs").exists() {
            ctx.report(
                "ARCH-ONE-BIN",
                &format!("{d}/src/main.rs"),
                &format!("실행 파일은 {} 하나다", bin.as_deref().unwrap_or("[structure] binary")),
                "main.rs 를 지우고 필요한 것은 lib 의 공개 함수로 둔다",
            );
        }
        if flag("lib_crates_have_error_rs") && !is_bin {
            let src = ctx.root.join(&d).join("src");
            if has_code(ctx, &src)? && !src.join("error.rs").exists() {
                ctx.report(
                    "CONV-ERROR-FILE",
                    &format!("{d}/src/"),
                    "라이브러리의 오류 타입은 src/error.rs 에 둔다",
                    "오류 enum(thiserror)을 src/error.rs 로 옮기고 lib.rs 에서 pub use 한다",
                );
            }
        }
    }
    Ok(())
}

/// 한도 값(`lim.get(k, 10**9)`)과 찍을 글.
fn limit(lim: &V, key: &str) -> (i64, String) {
    match lim.get(key) {
        Some(V::Int(n)) => (*n, n.to_string()),
        Some(v) => (1_000_000_000, v.py_str()),
        None => (1_000_000_000, String::new()),
    }
}

/// CONV-FILE-SIZE · CONV-FN-SIZE.
pub fn limits(ctx: &mut Ctx) -> Result<(), String> {
    let lim = ctx.rules.get("limits").cloned().unwrap_or(V::Tab(Vec::new()));
    let (max_src, max_src_s) = limit(&lim, "max_src_lines");
    let (max_fn, max_fn_s) = limit(&lim, "max_fn_lines");
    let cfg_test = rx(CFG_TEST)?;
    let fn_rx = rx(FN_RX)?;
    let crates = ctx.rules.need("crates")?.clone();
    for (_, rule) in crates.entries() {
        let base = format!("{}/src", rule.need("dir")?.py_str());
        for (rel, path) in py::rs_files(&ctx.root, &base, true) {
            let text = py::read(&path)?;
            let lines = py::splitlines(&text);
            let cut = lines.iter().position(|l| cfg_test.is_match(l)).unwrap_or(lines.len());
            let body = &lines[..cut];
            if len_i64(body.len()) > max_src {
                ctx.report(
                    "CONV-FILE-SIZE",
                    &rel,
                    &format!("{}줄이다 (한도 {max_src_s}줄, 단위 테스트 제외)", body.len()),
                    "책임별로 파일을 나눈다",
                );
            }
            functions(ctx, &rel, body, &fn_rx, (max_fn, &max_fn_s));
        }
    }
    Ok(())
}

fn len_i64(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// 함수 길이: 머리 줄부터 중괄호가 닫히는 줄까지(닫히지 않으면 파일 끝 + 1 — 옛 셈 그대로).
fn functions(ctx: &mut Ctx, rel: &str, body: &[&str], fn_rx: &Regex, max: (i64, &str)) {
    let mut i = 0;
    while i < body.len() {
        let Some(m) = fn_rx.captures(body[i]) else {
            i += 1;
            continue;
        };
        let name = m.get(6).map_or("", |g| g.as_str());
        let (mut depth, mut started, mut j) = (0i64, false, i);
        while j < body.len() {
            let code = py::strip_comment(body[j]);
            depth += len_i64(code.matches('{').count()) - len_i64(code.matches('}').count());
            if code.contains('{') {
                started = true;
            }
            if (started && depth <= 0) || (!started && py::rstrip(code).ends_with(';')) {
                break;
            }
            j += 1;
        }
        let length = j - i + 1;
        if started && len_i64(length) > max.0 {
            ctx.report(
                "CONV-FN-SIZE",
                &format!("{rel}:{}", i + 1),
                &format!("함수 {name} 가 {length}줄이다 (한도 {}줄)", max.1),
                "단계별로 작은 함수로 나눈다",
            );
        }
        i = j + 1;
    }
}
