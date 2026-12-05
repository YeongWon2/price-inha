//! 아키텍처 · 컨벤션 기계 검사(옛 `scripts/check_arch.py`). 규칙은 `docs/dev/architecture.toml` 에 있다.
//!
//! 어긴 곳마다 `[규칙 번호] 파일:줄` · 왜 · 고치는 법을 찍는다. 하나라도 있으면 1로 끝난다.
//! `--root <폴더>` 로 다른 저장소를, `--only <폴더,폴더>` 로 그 폴더의 문제만(전체에 걸친 문제는 늘) 본다.

mod code;
mod deps;
mod py;

use std::path::{Path, PathBuf};

use crate::common::{say, say_err};

/// 검사를 끝까지 하지 못한 까닭. `stdout` 이 참이면 표준 출력에 찍는다(옛 검사기의 `ARCH-MANIFEST`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fatal {
    /// 찍을 글.
    pub message: String,
    /// 표준 출력이면 참, 표준 오류면 거짓.
    pub stdout: bool,
}

impl Fatal {
    pub(crate) fn err(message: String) -> Self {
        Fatal {
            message,
            stdout: false,
        }
    }
}

/// 검사 하나가 함께 쓰는 것: 뿌리, 규칙, 크레이트 순서, 모인 문제.
pub(crate) struct Ctx {
    pub root: PathBuf,
    pub rules: toml::Table,
    /// `[crates]` 의 크레이트 이름(규칙 파일에 적힌 순서).
    pub crates: Vec<String>,
    pub problems: Vec<String>,
}

impl Ctx {
    fn report(&mut self, rule: &str, place: &str, why: &str, fix: &str) {
        self.problems.push(format!(
            "✗ [{rule}] {place}\n    왜: {why}\n    고치기: {fix}"
        ));
    }

    fn crate_rule(&self, name: &str) -> Option<&toml::Table> {
        self.rules.get("crates")?.as_table()?.get(name)?.as_table()
    }

    fn section(&self, name: &str) -> Option<&toml::Table> {
        self.rules.get(name)?.as_table()
    }
}

/// `root` 저장소를 검사해 어긴 곳(찍을 글)을 찾은 순서대로 돌려준다.
pub fn check(root: &Path) -> Result<Vec<String>, Fatal> {
    let path = root.join("docs/dev/architecture.toml");
    let text = py::read_text(&path).map_err(Fatal::err)?;
    let rules: toml::Table =
        toml::from_str(&text).map_err(|e| Fatal::err(format!("{}: {e}", path.display())))?;
    let crates_table = rules
        .get("crates")
        .and_then(toml::Value::as_table)
        .cloned()
        .unwrap_or_default();
    let crates = py::ordered_keys(&crates_table, &py::toml_key_order(&text, &["crates"]));
    let mut cx = Ctx {
        root: root.to_path_buf(),
        rules,
        crates,
        problems: Vec::new(),
    };
    let meta = deps::metadata(root)?;
    deps::check(&mut cx, &meta)?;
    code::patterns(&mut cx)?;
    code::structure(&mut cx);
    code::sizes(&mut cx);
    Ok(cx.problems)
}

/// `--only` : 그 폴더의 문제만 남긴다. `Cargo.` · `docs/` 로 시작하는 곳(전체에 걸친 문제)은 늘 남긴다.
pub fn only(problems: Vec<String>, dirs: &[String]) -> Vec<String> {
    if dirs.is_empty() {
        return problems;
    }
    let mine = |p: &String| {
        let place = p.split_once("] ").map_or("", |(_, rest)| rest);
        let place = place.split('\n').next().unwrap_or("");
        place.starts_with("Cargo.")
            || place.starts_with("docs/")
            || dirs.iter().any(|d| place.starts_with(&format!("{d}/")))
    };
    problems.into_iter().filter(mine).collect()
}

/// `args` 에서 `flag` 바로 뒤의 값. 깃발이 없으면 `None`, 값이 없으면 `Some(None)`.
fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<Option<&'a str>> {
    let i = args.iter().position(|a| a == flag)?;
    Some(args.get(i + 1).map(String::as_str))
}

/// 명령 입구. 종료 코드를 돌려준다.
pub fn main(args: &[String]) -> i32 {
    let root = match flag_value(args, "--root") {
        None => py::resolve(&crate::common::root()),
        Some(Some(v)) => py::resolve(Path::new(v)),
        Some(None) => {
            say_err("--root 뒤에 폴더가 없다");
            return 1;
        }
    };
    let problems = match check(&root) {
        Ok(p) => p,
        Err(f) => {
            if f.stdout {
                say(&f.message)
            } else {
                say_err(&f.message)
            }
            return 1;
        }
    };
    let problems = match flag_value(args, "--only") {
        None => problems,
        Some(Some(v)) => {
            let dirs: Vec<String> = v
                .split(',')
                .filter(|d| !d.is_empty())
                .map(str::to_string)
                .collect();
            only(problems, &dirs)
        }
        Some(None) => {
            say_err("--only 뒤에 폴더가 없다");
            return 1;
        }
    };
    for p in &problems {
        say(p);
    }
    if problems.is_empty() {
        return 0;
    }
    say(&format!(
        "\n어긴 곳 {}개. 규칙: docs/dev/architecture.toml",
        problems.len()
    ));
    1
}
