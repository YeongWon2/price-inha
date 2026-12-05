//! 인자 읽기 — 옛 `argparse` 와 같은 꼴(`--이름 값`, `--이름=값`, 겹치지 않는 앞부분 줄임).

/// 읽은 인자.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    /// 기준 판(이 판에 없던 것만 본다).
    pub since: String,
    /// 볼 판(없으면 작업 트리).
    pub head: Option<String>,
    /// 모든 판을 보고만 한다(늘 0).
    pub all: bool,
    /// 최소 나이(일). 없으면 architecture.toml `[supply]`.
    pub days: Option<i64>,
    /// 가짜 발행일 표 JSON(네트워크 없이 시험).
    pub offline_fixture: Option<String>,
}

/// 인자를 읽지 못한 까닭.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArgError {
    /// `-h` · `--help`: 도움말을 찍고 0으로 끝낸다.
    Help,
    /// 사용법 오류: 찍고 2로 끝낸다.
    Usage(String),
}

const NAMES: [&str; 6] = [
    "--since",
    "--head",
    "--all",
    "--days",
    "--offline-fixture",
    "--help",
];

/// 사용법 한 줄.
pub const USAGE: &str = "usage: cargo xtask supply [-h] [--since SINCE] [--head HEAD] [--all] [--days DAYS] [--offline-fixture OFFLINE_FIXTURE]";

/// 도움말 전부.
pub fn help() -> String {
    format!(
        "{USAGE}\n\n새 의존 판의 발행일 검사\n\noptions:\n  -h, --help            show this help message and exit\n  --since SINCE         기준 판(이 판에 없던 것만 본다)\n  --head HEAD           볼 판(기본: 작업 트리)\n  --all                 모든 판을 보고만 한다(늘 0)\n  --days DAYS           최소 나이(일). 기본 architecture.toml [supply]\n  --offline-fixture OFFLINE_FIXTURE\n                        가짜 발행일 표 JSON(네트워크 없이 시험)"
    )
}

/// `--이름` 의 앞부분 줄임을 온 이름으로 푼다.
fn full_name(given: &str) -> Result<&'static str, ArgError> {
    if let Some(n) = NAMES.iter().find(|n| **n == given) {
        return Ok(n);
    }
    let hits: Vec<&'static str> = NAMES
        .iter()
        .copied()
        .filter(|n| n.starts_with(given))
        .collect();
    match hits.as_slice() {
        [one] => Ok(one),
        [] => Err(ArgError::Usage(format!("unrecognized arguments: {given}"))),
        many => Err(ArgError::Usage(format!(
            "ambiguous option: {given} could match {}",
            many.join(", ")
        ))),
    }
}

/// 인자를 읽는다(명령 이름은 빼고 받는다).
pub fn parse(argv: &[String]) -> Result<Args, ArgError> {
    let mut a = Args {
        since: "origin/main".to_string(),
        head: None,
        all: false,
        days: None,
        offline_fixture: None,
    };
    let mut i = 0;
    while i < argv.len() {
        let raw = argv[i].as_str();
        i += 1;
        if raw == "-h" {
            return Err(ArgError::Help);
        }
        if !raw.starts_with("--") || raw == "--" {
            return Err(ArgError::Usage(format!("unrecognized arguments: {raw}")));
        }
        let (given, inline) = match raw.split_once('=') {
            Some((g, v)) => (g, Some(v.to_string())),
            None => (raw, None),
        };
        let name = full_name(given)?;
        if name == "--help" {
            return Err(ArgError::Help);
        }
        if name == "--all" {
            if inline.is_some() {
                return Err(ArgError::Usage(
                    "argument --all: ignored explicit argument".to_string(),
                ));
            }
            a.all = true;
            continue;
        }
        let value = match inline {
            Some(v) => v,
            None => match argv
                .get(i)
                .filter(|v| !v.starts_with('-') || v.parse::<f64>().is_ok())
            {
                Some(v) => {
                    i += 1;
                    v.clone()
                }
                None => {
                    return Err(ArgError::Usage(format!(
                        "argument {name}: expected one argument"
                    )));
                }
            },
        };
        match name {
            "--since" => a.since = value,
            "--head" => a.head = Some(value),
            "--offline-fixture" => a.offline_fixture = Some(value),
            _ => a.days = Some(parse_int(&value)?),
        }
    }
    Ok(a)
}

/// 파이썬 `int()` 처럼 앞뒤 공백 · 부호 · 밑줄 구분을 받는다.
fn parse_int(value: &str) -> Result<i64, ArgError> {
    let bad = || ArgError::Usage(format!("argument --days: invalid int value: '{value}'"));
    let t = value.trim();
    let (sign, digits) = match t.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, t.strip_prefix('+').unwrap_or(t)),
    };
    let ok = !digits.is_empty()
        && !digits.starts_with('_')
        && !digits.ends_with('_')
        && !digits.contains("__")
        && digits.chars().all(|c| c.is_ascii_digit() || c == '_');
    if !ok {
        return Err(bad());
    }
    digits
        .replace('_', "")
        .parse::<i64>()
        .map(|n| sign * n)
        .map_err(|_| bad())
}
