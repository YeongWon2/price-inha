//! ISO 8601 시각 읽기 — 옛 `datetime.fromisoformat(s.replace("Z", "+00:00"))` 와 같은 값(UTC 마이크로초).

/// 하루의 마이크로초.
pub const DAY_US: i64 = 86_400_000_000;

/// 1970-01-01 부터 그 날까지의 날수(그레고리력).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn month_days(y: i64, m: i64) -> i64 {
    match m {
        2 if is_leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn num(s: &str) -> Option<i64> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

/// `YYYY-MM-DD` 또는 `YYYYMMDD` → 날수.
fn date(s: &str) -> Option<i64> {
    if !s.is_ascii() {
        return None;
    }
    let (y, m, d) = match s.len() {
        10 if &s[4..5] == "-" && &s[7..8] == "-" => (num(&s[..4])?, num(&s[5..7])?, num(&s[8..])?),
        8 => (num(&s[..4])?, num(&s[4..6])?, num(&s[6..])?),
        _ => return None,
    };
    if y < 1 || !(1..=12).contains(&m) || d < 1 || d > month_days(y, m) {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

/// `HH[:MM[:SS[.f…]]]` 또는 `HH[MM[SS[.f…]]]` → 마이크로초.
fn clock(s: &str) -> Option<i64> {
    let (main, frac) = match s.find(['.', ',']) {
        Some(i) => (&s[..i], Some(&s[i + 1..])),
        None => (s, None),
    };
    let parts: Vec<&str> = if main.contains(':') {
        main.split(':').collect()
    } else {
        (0..main.len())
            .step_by(2)
            .filter_map(|i| main.get(i..i + 2))
            .collect()
    };
    if parts.is_empty()
        || parts.len() > 3
        || parts.iter().any(|p| p.len() != 2)
        || parts.concat().len() != main.replace(':', "").len()
    {
        return None;
    }
    let get = |i: usize| parts.get(i).map_or(Some(0), |p| num(p));
    let (h, m, sec) = (get(0)?, get(1)?, get(2)?);
    if h > 23 || m > 59 || sec > 59 {
        return None;
    }
    let micros = match frac {
        None => 0,
        Some(f) if parts.len() == 3 && num(f).is_some() => {
            let six: String = f.chars().chain(std::iter::repeat('0')).take(6).collect();
            num(&six)?
        }
        Some(_) => return None,
    };
    Some(((h * 60 + m) * 60 + sec) * 1_000_000 + micros)
}

/// 시각 글자 → UTC 기준 1970 년부터의 마이크로초. 읽지 못하면 `None`.
/// 시간대가 없는 시각은 UTC 로 본다(레지스트리는 늘 시간대를 붙인다).
pub fn parse(s: &str) -> Option<i64> {
    let s = s.replace('Z', "+00:00");
    let date_len = if s.get(4..5) == Some("-") { 10 } else { 8 };
    let day = date(s.get(..date_len)?)?;
    let rest = &s[date_len..];
    let Some(sep) = rest.chars().next() else {
        return Some(day * DAY_US);
    };
    let time = &rest[sep.len_utf8()..];
    let (clock_part, offset) = match time.find(['+', '-']) {
        Some(i) => {
            let sign = if &time[i..=i] == "-" { -1 } else { 1 };
            (&time[..i], sign * clock(&time[i + 1..])?)
        }
        None => (time, 0),
    };
    Some(day * DAY_US + clock(clock_part)? - offset)
}
