//! 설정 값 하나하나를 글자에서 읽는 함수들(인자 · 환경 변수 공통).

use std::path::PathBuf;

use pi_market::{Market, Symbol};

use super::ARG_LOG_FILE;
use crate::SettingsError;

pub(super) fn parsed<T: std::str::FromStr>(
    value: &str,
    name: &'static str,
) -> Result<T, SettingsError> {
    value
        .trim()
        .parse()
        .map_err(|_| SettingsError::InvalidValue { name })
}

/// 쉼표로 나눈 종목들. 빈 칸은 빼고, 종목 코드로 볼 수 없는 글자가 있으면 거부한다.
pub(super) fn symbols(value: &str, name: &'static str) -> Result<Vec<Symbol>, SettingsError> {
    value
        .split(',')
        .map(str::trim)
        .filter(|code| !code.is_empty())
        .map(|code| symbol(code).ok_or(SettingsError::InvalidValue { name }))
        .collect()
}

/// 종목 코드 하나. 글자 규칙은 `pi_market::Symbol::parse`(market 2차)에 맡긴다(7차 4번):
/// 비었거나, 너무 길거나, 영문 · 숫자 · `.` · `-` 밖의 글자가 있으면 `None`.
/// 더해서 점이 둘 이어지면(`..`, 경로처럼 읽힐 수 있다) `None`. 점 하나(`BRK.B`)는 받는다.
/// 인자(`--symbols`) · 화면의 종목 등록 · 저장된 종목 파일이 모두 이 검사를 쓴다.
pub(crate) fn symbol(code: &str) -> Option<Symbol> {
    if code.contains("..") {
        return None;
    }
    Symbol::parse(code).ok()
}

/// `--log-file`의 값(인자로만 받는다). 빈 글자는 거부한다. 여기서는 파일도 폴더도 만들지 않는다.
pub(super) fn log_file(value: Option<&str>) -> Result<Option<PathBuf>, SettingsError> {
    match value {
        Some(path) if path.trim().is_empty() => {
            Err(SettingsError::InvalidValue { name: ARG_LOG_FILE })
        }
        Some(path) => Ok(Some(PathBuf::from(path))),
        None => Ok(None),
    }
}

/// 원격 이름: 호스트 이름 글자(영문 · 숫자 · `.` · `-`)만 받는다. 포트 · 경로 · 빈칸 · 주소 모양(`https://`)은 거부한다.
pub(super) fn remote_name(value: &str, name: &'static str) -> Result<String, SettingsError> {
    let ok = !value.is_empty()
        && value.len() <= 253
        && !value.starts_with(['.', '-'])
        && !value.ends_with(['.', '-'])
        && !value.contains("..")
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    if ok {
        Ok(value.to_ascii_lowercase())
    } else {
        Err(SettingsError::InvalidValue { name })
    }
}

pub(super) fn market(value: &str, name: &'static str) -> Result<Market, SettingsError> {
    match value.trim().to_ascii_lowercase().as_str() {
        "kr" => Ok(Market::Kr),
        "us" => Ok(Market::Us),
        _ => Err(SettingsError::InvalidValue { name }),
    }
}
