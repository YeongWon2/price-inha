//! 공급망 검사의 작은 조각: 시각 읽기(파이썬 `fromisoformat` 과 같은 값) · 인자 읽기(`argparse` 와 같은 꼴).

use xtask::supply::args::{self, ArgError};
use xtask::supply::time;

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

#[test]
fn parses_registry_times() {
    // 파이썬: datetime(2026,11,24,tzinfo=utc).timestamp() == 1795478400
    assert_eq!(
        time::parse("2026-11-24T00:00:00Z"),
        Some(1_795_478_400_000_000)
    );
    assert_eq!(
        time::parse("2026-11-24T00:00:00+00:00"),
        Some(1_795_478_400_000_000)
    );
    // crates.io: 마이크로초 + 시간대
    assert_eq!(
        time::parse("2026-11-24T00:00:01.250000+00:00"),
        Some(1_795_478_401_250_000)
    );
    // npm: 밀리초 + Z
    assert_eq!(
        time::parse("2026-11-24T00:00:00.5Z"),
        Some(1_795_478_400_500_000)
    );
    // 7자리 이상은 자른다
    assert_eq!(
        time::parse("2026-11-24T00:00:00.1234567Z"),
        Some(1_795_478_400_123_456)
    );
    // 다른 시간대는 UTC 로 옮긴다
    assert_eq!(
        time::parse("2026-11-24T09:00:00+09:00"),
        Some(1_795_478_400_000_000)
    );
    assert_eq!(
        time::parse("2026-11-23T15:00:00-09:00"),
        Some(1_795_478_400_000_000)
    );
    assert_eq!(time::parse("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(
        time::parse("2024-02-29T00:00:00Z"),
        Some(1_709_164_800_000_000)
    );
}

#[test]
fn rejects_broken_times() {
    for bad in [
        "",
        "2026-13-01T00:00:00Z",
        "2026-02-30T00:00:00Z",
        "2026-11-24T25:00:00Z",
        "어제",
        "2026-11-24Txx",
    ] {
        assert_eq!(time::parse(bad), None, "{bad}");
    }
}

#[test]
fn argument_defaults() {
    let a = args::parse(&[]).unwrap();
    assert_eq!(a.since, "origin/main");
    assert_eq!(a.head, None);
    assert!(!a.all);
    assert_eq!(a.days, None);
    assert_eq!(a.offline_fixture, None);
}

#[test]
fn argument_forms() {
    let a = args::parse(&s(&[
        "--since=v1",
        "--head",
        "abc",
        "--all",
        "--days",
        " 7 ",
        "--off",
        "f.json",
    ]))
    .unwrap();
    assert_eq!(a.since, "v1");
    assert_eq!(a.head.as_deref(), Some("abc"));
    assert!(a.all);
    assert_eq!(a.days, Some(7));
    assert_eq!(a.offline_fixture.as_deref(), Some("f.json"));
    assert_eq!(args::parse(&s(&["--days", "-3"])).unwrap().days, Some(-3));
    assert_eq!(args::parse(&s(&["--days", "1_0"])).unwrap().days, Some(10));
}

#[test]
fn argument_errors() {
    assert_eq!(args::parse(&s(&["-h"])), Err(ArgError::Help));
    assert_eq!(args::parse(&s(&["--hel"])), Err(ArgError::Help));
    for bad in [
        &["--days", "x"][..],
        &["--bogus"],
        &["--since"],
        &["--all=1"],
        &["pos"],
        &["--h"],
    ] {
        assert!(
            matches!(args::parse(&s(bad)), Err(ArgError::Usage(_))),
            "{bad:?}"
        );
    }
}
