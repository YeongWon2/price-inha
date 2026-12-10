//! (30차 1번 · C31 · V86 · R3-1 · R16-5) 모의계좌 읽기: 현금 · 보유 · 통화별 평가액 · 최고 · 낙폭.
//!
//! - 계좌는 모의계좌(pi-paper)뿐이다. 실제 증권사를 읽지 않는다(AGENTS 6번 · 결정 17).
//! - 평가액 · 그날 시작 · 최고는 주문 길이 하루 손실 · 낙폭 판정에 쓰는 장부([`Trading::books`] —
//!   `count_books`)를 **그대로** 쓰고, 낙폭은 판정과 같은 셈(`pi_rules::drawdown_pct`)이다. 따로 다시 세지 않으므로
//!   화면의 낙폭과 전체 정지 판정이 어긋나지 않는다. 낙폭 한도도 판정과 같이 `min(템플릿 값, 절대 상한)`이다.
//! - 보유 줄은 같은 장부의 보유(같은 순간의 모의계좌 읽기)에서 만든다. 지금 값은 받은 시세가 있을 때만 있다.
//! - 현금 줄은 모의계좌의 공개 읽기(`account_snapshot`)의 쓸 수 있는 · 묶인 · 결제 전 돈이다.
//! - 값은 모두 십진수 글자다(부동소수점 수를 쓰지 않는다).

use pi_market::{Currency, Market};
use pi_rules::{Book, Position};
use pi_template::AbsoluteCaps;
use rust_decimal::Decimal;
use serde::Serialize;
use ts_rs::TS;

use super::{ACCOUNT_PAPER, Trading};
use crate::TradingError;

/// 오름 · 내림 · 그대로(작업 2026-12-11-account-types).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Trend {
    /// 0보다 크다.
    Up,
    /// 0보다 작다.
    Down,
    /// 0이다.
    Flat,
}

impl Trend {
    /// 십진수의 오름내림(없으면 없음).
    #[must_use]
    pub fn of(value: Option<Decimal>) -> Option<Trend> {
        value.map(Trend::sign)
    }

    /// 십진수의 오름내림.
    fn sign(value: Decimal) -> Trend {
        if value.is_zero() {
            Trend::Flat
        } else if value.is_sign_negative() {
            Trend::Down
        } else {
            Trend::Up
        }
    }
}

/// 낙폭 막대의 비율 = 낙폭 ÷ 한도를 0~1로 자른 소수 넷째 자리 십진수. 한도가 없거나 0 이하면 없음.
#[must_use]
pub fn drawdown_ratio(drawdown_pct: Decimal, limit_pct: Option<Decimal>) -> Option<Decimal> {
    let limit = limit_pct.filter(|limit| *limit > Decimal::ZERO)?;
    let ratio = drawdown_pct.checked_div(limit)?;
    Some(
        ratio
            .clamp(Decimal::ZERO, Decimal::ONE)
            .round_dp(4)
            .normalize(),
    )
}

/// 십진수 칸: 응답에서는 뒤의 0을 걷어 낸 글자다(부동소수점 수를 쓰지 않는다).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Dec(Decimal);

impl Serialize for Dec {
    fn serialize<S: serde::Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        out.serialize_str(&self.0.normalize().to_string())
    }
}

/// 현금 한 줄(통화 하나).
#[derive(Debug, Serialize, TS)]
pub(crate) struct CashLine {
    /// 통화 글자(`KRW` · `USD`).
    currency: String,
    /// 쓸 수 있는 돈.
    #[ts(type = "string")]
    available: Dec,
    /// 주문에 묶인 돈.
    #[ts(type = "string")]
    held: Dec,
    /// 결제 전 돈.
    #[ts(type = "string")]
    unsettled: Dec,
}

/// 보유 종목 한 줄. 받은 시세가 없으면 `last_price` · `value` · `pnl` · `trend`는 없음.
#[derive(Debug, Serialize, TS)]
pub(crate) struct HoldingLine {
    /// 종목 코드.
    symbol: String,
    /// 시장(`kr` · `us`).
    market: String,
    /// 통화 글자.
    currency: String,
    /// 수량.
    #[ts(type = "string")]
    quantity: Dec,
    /// 평균 단가.
    #[ts(type = "string")]
    average_price: Dec,
    /// 지금 값(받은 시세).
    #[ts(type = "string | null")]
    last_price: Option<Dec>,
    /// 평가 = 수량 × 지금 값.
    #[ts(type = "string | null")]
    value: Option<Dec>,
    /// 평가 손익 = 평가 − 수량 × 평균 단가.
    #[ts(type = "string | null")]
    pnl: Option<Dec>,
    /// 평가 손익의 오름내림.
    trend: Option<Trend>,
}

/// 통화 하나의 평가액 · 최고 · 낙폭. 쓰는 템플릿이 없으면 `drawdown_limit_pct` · `drawdown_ratio`는 없음.
#[derive(Debug, Serialize, TS)]
pub(crate) struct EquityLine {
    /// 통화 글자.
    currency: String,
    /// 평가액.
    #[ts(type = "string")]
    total: Dec,
    /// 그날 시작 평가액.
    #[ts(type = "string")]
    day_start: Dec,
    /// 오늘 손익 = 평가액 − 그날 시작.
    #[ts(type = "string")]
    day_pnl: Dec,
    /// 오늘 손익의 오름내림.
    day_trend: Trend,
    /// 최고 평가액.
    #[ts(type = "string")]
    peak: Dec,
    /// 낙폭 %(판정과 같은 셈, 소수 둘째 자리).
    #[ts(type = "string")]
    drawdown_pct: Dec,
    /// 낙폭 한도 %.
    #[ts(type = "string | null")]
    drawdown_limit_pct: Option<Dec>,
    /// 낙폭 막대 비율 = 낙폭 ÷ 한도(0~1, [`drawdown_ratio`]).
    #[ts(type = "string | null")]
    drawdown_ratio: Option<Dec>,
}

/// `GET /api/account`(C31). 계좌는 모의계좌뿐이다.
#[derive(Debug, Serialize, TS)]
pub(crate) struct AccountReply {
    /// 늘 `paper`(모의계좌).
    #[ts(type = "\"paper\"")]
    account: &'static str,
    /// 통화마다 현금.
    cash: Vec<CashLine>,
    /// 보유 종목(수량 0은 빼요).
    holdings: Vec<HoldingLine>,
    /// 통화마다 평가액.
    equity: Vec<EquityLine>,
}

/// 응답에 쓰는 통화 글자.
fn currency_word(currency: &Currency) -> &str {
    match currency {
        Currency::Krw => "KRW",
        Currency::Usd => "USD",
        Currency::Other(code) => code,
        _ => "",
    }
}

/// 응답에 쓰는 시장 글자.
fn market_word(market: Market) -> &'static str {
    match market {
        Market::Us => "us",
        _ => "kr",
    }
}

/// 보유 한 줄. `quote`는 받은 시세(없으면 지금 값 · 평가 · 평가 손익 · 오름내림이 없음).
fn holding_line(position: &Position, currency: &Currency, quote: Option<Decimal>) -> HoldingLine {
    let value = quote.map(|price| position.quantity.saturating_mul(price));
    let pnl = value.map(|value| value - position.quantity.saturating_mul(position.avg_price));
    HoldingLine {
        symbol: position.symbol.as_str().to_string(),
        market: market_word(position.market).to_string(),
        currency: currency_word(currency).to_string(),
        quantity: Dec(position.quantity),
        average_price: Dec(position.avg_price),
        last_price: quote.map(Dec),
        value: value.map(Dec),
        pnl: pnl.map(Dec),
        trend: Trend::of(pnl),
    }
}

/// 평가액 한 줄: 판정 장부의 값 그대로, 낙폭은 판정과 같은 셈(소수 둘째 자리 반올림).
fn equity_line(book: &Book, limit: Option<Decimal>) -> EquityLine {
    let drawdown = pi_rules::drawdown_pct(book).round_dp(2);
    let day_pnl = book.equity - book.day_start_equity;
    EquityLine {
        currency: currency_word(&book.currency).to_string(),
        total: Dec(book.equity),
        day_start: Dec(book.day_start_equity),
        day_pnl: Dec(day_pnl),
        day_trend: Trend::sign(day_pnl),
        peak: Dec(book.peak_equity),
        drawdown_pct: Dec(drawdown),
        drawdown_limit_pct: limit.map(Dec),
        drawdown_ratio: drawdown_ratio(drawdown, limit).map(Dec),
    }
}

/// 현금 한 줄.
fn cash_line(currency: &str, cash: &pi_paper::CashBalance) -> CashLine {
    CashLine {
        currency: currency.to_string(),
        available: Dec(cash.available),
        held: Dec(cash.held),
        unsettled: Dec(cash.unsettled),
    }
}

impl Trading {
    /// `GET /api/account`의 몸통(모양은 [`super::ACCOUNT_PATH`] 문서).
    pub(super) async fn account_view(&self) -> Result<AccountReply, TradingError> {
        let now = self.clock.now();
        let books = self.books(now).await?;
        let snapshot = self.executor.broker().account_snapshot(now);
        // 판정의 낙폭 한도: 쓰는 템플릿(멈춤이어도)의 값을 절대 상한으로 다시 막는다(`pi_rules` 판정과 같다).
        let limit = self.params()?.map(|params| {
            params
                .max_drawdown_pct
                .min(AbsoluteCaps::FIXED.max_drawdown_pct)
        });
        let mut holdings = Vec::new();
        for book in &books {
            for position in book.positions.iter().filter(|p| !p.quantity.is_zero()) {
                let quote = self
                    .last_quote(position.symbol.as_str())
                    .map(|quote| quote.price);
                holdings.push(holding_line(position, &book.currency, quote));
            }
        }
        Ok(AccountReply {
            account: ACCOUNT_PAPER,
            cash: vec![
                cash_line("KRW", &snapshot.krw),
                cash_line("USD", &snapshot.usd),
            ],
            holdings,
            equity: books.iter().map(|book| equity_line(book, limit)).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(equity: &str, peak: &str) -> Book {
        Book {
            currency: Currency::Krw,
            equity: equity.parse().unwrap(),
            day_start_equity: "10000000".parse().unwrap(),
            peak_equity: peak.parse().unwrap(),
            positions: Vec::new(),
        }
    }

    #[test]
    fn 낙폭은_판정과_같은_셈을_소수_둘째_자리로_내고_최고_위면_0이다() {
        let line = serde_json::to_value(equity_line(
            &book("9974925", "10000000"),
            Some(Decimal::from(20)),
        ))
        .unwrap();
        assert_eq!(line["drawdown_pct"], "0.25");
        assert_eq!(line["day_pnl"], "-25075");
        assert_eq!(line["drawdown_limit_pct"], "20");
        let line = serde_json::to_value(equity_line(&book("10500000", "10000000"), None)).unwrap();
        assert_eq!(line["drawdown_pct"], "0");
        assert_eq!(line["drawdown_limit_pct"], serde_json::Value::Null);
    }

    #[test]
    fn 시세가_없으면_지금_값_평가_손익이_없다() {
        let position = Position {
            market: Market::Kr,
            symbol: pi_market::Symbol::new("000660"),
            quantity: Decimal::from(5),
            avg_price: Decimal::from(100_015),
            last_price: Decimal::from(100_015),
        };
        let line = serde_json::to_value(holding_line(&position, &Currency::Krw, None)).unwrap();
        assert_eq!(line["last_price"], serde_json::Value::Null);
        assert_eq!(line["pnl"], serde_json::Value::Null);
        assert_eq!(line["trend"], serde_json::Value::Null);
        let line = serde_json::to_value(holding_line(
            &position,
            &Currency::Krw,
            Some(Decimal::from(95_000)),
        ))
        .unwrap();
        assert_eq!(line["value"], "475000");
        assert_eq!(line["pnl"], "-25075");
        assert_eq!(line["market"], "kr");
    }
}
