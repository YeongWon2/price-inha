//! (24차 2 · 3번, D14 · R2-3 · 작업 2026-12-10-demo-live) 체험판의 공시 · 뉴스: 실행 파일의 체험판 조립에서 간격
//! ([`crate::DemoWiring::disclosure_every`], 시계 기준)마다 지켜보는 종목을 돌아가며 공시와 뉴스를 번갈아 한 건씩
//! 만든다. 깨우기 엔진의 자료 사건 길([`super::poll::Poller`] → `Trigger::push_data` → 뉴스 공시 시세 담당 →
//! 종목 논의)로 넣는다.
//!
//! - 공시 제목은 "종목 이름 + 흔한 공시 종류"(실적 · 공급계약 · 자기주식 · 배당 · 투자 · 주주총회), 뉴스 제목은
//!   종목 이름이 든 흔한 시황 제목이다. 돌아가며 고른다. 실제 출처 주소는 쓰지 않는다(출처 이름은 [`DEMO_SOURCE`]).
//! - 바깥에 묻지 않는다. 그래서 "아직 논의하지 않은 공시인가"를 DART에 묻지 않고 바로 논의한다
//!   ([`super::scout`]가 [`DEMO_SOURCE`]를 공시만 묶인 것으로 보지 않는다).

use std::time::Duration;

use chrono::{DateTime, Utc};
use pi_market::Symbol;
use pi_trigger::{DataChange, DataKind};

use super::Crew;
use super::poll::short;
use crate::demo::{demo_name, demo_symbol};

/// 체험판 공시 · 뉴스의 출처 이름(실제 출처가 아니다).
pub(super) const DEMO_SOURCE: &str = "demo";

/// 흔한 공시 종류(돌아가며 고른다).
const DISCLOSURE_KINDS: [&str; 6] = [
    "영업(잠정)실적(공정공시)",
    "단일판매ㆍ공급계약체결",
    "자기주식취득결정",
    "현금ㆍ현물배당결정",
    "신규시설투자등",
    "주주총회소집결의",
];

/// 흔한 시황 뉴스 제목 틀(`{name}`에 종목 이름).
const NEWS_TITLES: [&str; 5] = [
    "{name}, 외국인 순매수 이어지며 강세",
    "{name} 목표주가 상향…\"실적 개선 기대\"",
    "{name}, 업황 회복 기대에 거래량 늘어",
    "{name} 차익 실현 매물에 약세",
    "{name}, 기관 매수세 유입…장중 변동성 커져",
];

/// 공시 · 뉴스를 내는 차례.
pub(super) struct DemoDisclosures {
    every: Duration,
    /// 지난번에 낸(처음에는 세기 시작한) 시각.
    last: Option<DateTime<Utc>>,
    /// 지금까지 낸 수(종목 · 종류를 돌아가며 고르고, 짝수 번째는 공시 · 홀수 번째는 뉴스다).
    count: u64,
}

impl DemoDisclosures {
    pub(super) fn new(every: Duration) -> DemoDisclosures {
        DemoDisclosures {
            every,
            last: None,
            count: 0,
        }
    }

    /// 간격이 지났으면 다음 공시 · 뉴스 하나. 처음 부르면 세기만 시작한다(한 간격 뒤에 첫 건을 낸다).
    /// 시계가 뒤로 가면 지금부터 다시 센다.
    pub(super) fn next(&mut self, crew: &Crew, now: DateTime<Utc>) -> Option<DataChange> {
        let Some(last) = self.last.filter(|last| *last <= now) else {
            self.last = Some(now);
            return None;
        };
        let gone = now.signed_duration_since(last).to_std().unwrap_or_default();
        if gone < self.every {
            return None;
        }
        self.last = Some(now);
        let symbol = self.pick(crew);
        let change = self.change(crew, symbol, now);
        self.count += 1;
        Some(change)
    }

    /// 지켜보는 종목을 돌아가며 고른다(공시 · 뉴스 한 쌍마다 다음 종목). 없으면 체험 종목 하나.
    fn pick(&self, crew: &Crew) -> Symbol {
        let symbols = crew.desk.symbols();
        let turn = usize::try_from(self.count / 2).unwrap_or(0);
        match symbols.len() {
            0 => demo_symbol(crew.trading.market()),
            len => symbols[turn % len].clone(),
        }
    }

    fn change(&self, crew: &Crew, symbol: Symbol, now: DateTime<Utc>) -> DataChange {
        let name = demo_name(symbol.as_str());
        let turn = usize::try_from(self.count / 2).unwrap_or(0);
        let news = !self.count.is_multiple_of(2);
        let (kind, title) = if news {
            let title = NEWS_TITLES[turn % NEWS_TITLES.len()].replace("{name}", name);
            (DataKind::News, title)
        } else {
            let title = format!("{name} {}", DISCLOSURE_KINDS[turn % DISCLOSURE_KINDS.len()]);
            (DataKind::Disclosure, title)
        };
        DataChange {
            kind,
            source: DEMO_SOURCE.to_string(),
            id: format!(
                "{DEMO_SOURCE}-{}-{}",
                symbol.as_str(),
                now.timestamp_millis()
            ),
            revision: None,
            market: crew.trading.market(),
            symbol: Some(symbol),
            title: short(crew, &title),
            published_at: now,
            learned_at: now,
        }
    }
}
