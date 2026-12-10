//! server 82차 d(작업 2026-12-10-demo-live, 1-17): 체험판의 가짜 시세는 하루 동안 손절 · 목표가에 닿을 수 있을
//! 만큼 오르내린다. 오른 날 · 내린 날이 생기고, 하루를 오래 돌려도(받는 횟수가 많아도) 폭이 끝없이 커지지 않는다.
//! 체험 시세의 하루 흐름([`price_inha::demo_day_path`])을 그대로 잰다. 바깥으로 아무것도 보내지 않는다.

use pi_market::Market;
use price_inha::demo_day_path;
use rust_decimal::Decimal;

/// 2026-11-17부터 센 날.
fn day(n: i64) -> chrono::NaiveDate {
    chrono::NaiveDate::from_ymd_opt(2026, 11, 17).unwrap() + chrono::Duration::days(n)
}

/// 체험판 하루(장중 15분)에 0.25초마다 받는 횟수.
const DEMO_DAY_TICKS: usize = 15 * 60 * 4;

// 검증: 1-17
#[test]
fn 체험_시세는_오른_날과_내린_날의_폭이_손절과_목표가에_닿을_만큼_크다() {
    let open = Decimal::from(50_000);
    let target = open * Decimal::new(110, 2);
    let stop = open * Decimal::new(95, 2);
    let (mut up_days, mut down_days) = (0, 0);
    for symbol in ["005930", "000660", "035420"] {
        for n in 0..20 {
            let path = demo_day_path(Market::Kr, symbol, day(n), open, DEMO_DAY_TICKS);
            assert_eq!(path.len(), DEMO_DAY_TICKS, "받을 때마다 값이 하나");
            for pair in path.windows(2) {
                assert_ne!(pair[0], pair[1], "받을 때마다 값이 바뀐다");
            }
            let high = path.iter().max().unwrap();
            let low = path.iter().min().unwrap();
            if *high >= target {
                up_days += 1;
            }
            if *low <= stop {
                down_days += 1;
            }
        }
    }
    assert!(
        up_days >= 3,
        "목표가(+10%)에 닿는 오른 날이 생긴다: {up_days}일"
    );
    assert!(
        down_days >= 3,
        "손절가(-5%)에 닿는 내린 날이 생긴다: {down_days}일"
    );
    assert!(up_days + down_days < 60, "모든 날이 크게 움직이지는 않는다");
}

// 검증: 1-17
#[test]
fn 하루를_오래_돌려도_체험_시세의_폭은_끝없이_커지지_않는다() {
    let open = Decimal::from(50_000);
    for n in 0..5 {
        let path = demo_day_path(Market::Kr, "005930", day(n), open, 86_400);
        let high = path.iter().max().unwrap();
        let low = path.iter().min().unwrap();
        assert!(
            *high <= open * Decimal::new(125, 2) && *low >= open * Decimal::new(80, 2),
            "하루 폭은 -20% ~ +25% 안이다: {low} ~ {high}"
        );
    }
}
