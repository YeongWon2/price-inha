//! (작업 2026-12-10-demo-live) 체험판 가짜 AI가 읽는 계좌([`DemoDesk`]): 주문 길의 지금 시세 · 기준가와 저장소의
//! 보유중 매매(근거 값). 체험판으로 만든 팀만 가짜 AI에 잇는다. 읽기만 한다.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use pi_market::Clock;
use pi_store::{Store, Trade, TradeState};
use rust_decimal::Decimal;

use super::demo_words::{DemoDesk, Held, change, minor, money};
use crate::Trading;
use crate::demo::demo_name;
use crate::desk::Desk;

/// 주문 길 · 저장소 · 설정 책상으로 읽는 체험판 계좌.
pub(super) struct CrewDesk {
    pub(super) trading: Arc<Trading>,
    pub(super) store: Store,
    pub(super) desk: Arc<Desk>,
    pub(super) clock: Arc<dyn Clock>,
}

impl CrewDesk {
    fn now(&self) -> DateTime<Utc> {
        self.clock.now()
    }

    /// 보유중 매매들(만든 순서).
    fn holding(&self) -> Vec<Trade> {
        let mut trades = self
            .store
            .trades_in_state(TradeState::Holding)
            .unwrap_or_default();
        trades.sort_by_key(|trade| trade.id.0);
        trades
    }
}

/// 보유중 매매의 근거 값. 하나라도 없으면 없음.
fn held_of(trade: &Trade) -> Option<Held> {
    let rationale = &trade.rationale;
    Some(Held {
        entry: rationale.entry?.0,
        stop: rationale.stop?.0,
        target: rationale.target?.0,
    })
}

impl DemoDesk for CrewDesk {
    fn price(&self, symbol: &str) -> Option<Decimal> {
        self.trading.last_quote(symbol).map(|quote| quote.price)
    }

    fn reference(&self, symbol: &str) -> Option<Decimal> {
        self.trading.reference_price(symbol, self.now())
    }

    fn held(&self, symbol: &str) -> Option<Held> {
        self.holding()
            .iter()
            .filter(|trade| trade.symbol == symbol)
            .find_map(held_of)
    }

    fn holdings(&self) -> Vec<(String, Held)> {
        self.holding()
            .iter()
            .filter_map(|trade| held_of(trade).map(|held| (trade.symbol.clone(), held)))
            .collect()
    }

    fn watched(&self) -> Vec<String> {
        self.desk
            .symbols()
            .iter()
            .map(|symbol| symbol.as_str().to_string())
            .collect()
    }
}

/// 사무실 채팅의 답: 그 담당 이름 · 물음 한 줄 되받기 · 지금 보유와 손익(없으면 지켜보는 종목의 시세). 한 줄이다.
pub(super) fn chat_reply(name: &str, echo: &str, desk: Option<&Arc<dyn DemoDesk>>) -> String {
    let head = if echo.is_empty() {
        format!("{name}입니다.")
    } else {
        format!("{name}입니다. '{echo}'에 답하면,")
    };
    let Some(desk) = desk else {
        return format!("{head} 지금은 보유 종목이 없고 시세를 기다리고 있습니다.");
    };
    let holdings = desk.holdings();
    if !holdings.is_empty() {
        let parts: Vec<String> = holdings
            .iter()
            .map(|(symbol, held)| {
                let now = desk
                    .price(symbol)
                    .map(|price| minor(symbol, price))
                    .unwrap_or(held.entry);
                format!(
                    "{} 보유 중(평균 단가 {}, 현재가 {}, 손익 {})",
                    demo_name(symbol),
                    money(symbol, held.entry),
                    money(symbol, now),
                    change(now, held.entry)
                )
            })
            .collect();
        return format!("{head} 지금 {}입니다.", parts.join(", "));
    }
    let quotes: Vec<String> = desk
        .watched()
        .iter()
        .filter_map(|symbol| {
            desk.price(symbol).map(|price| {
                format!(
                    "{} {}",
                    demo_name(symbol),
                    money(symbol, minor(symbol, price))
                )
            })
        })
        .collect();
    if quotes.is_empty() {
        format!("{head} 지금은 보유 종목이 없고 시세를 기다리고 있습니다.")
    } else {
        format!(
            "{head} 지금 보유 종목은 없고, 시세는 {}입니다.",
            quotes.join(", ")
        )
    }
}
