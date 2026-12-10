//! (24차 4번, E56 · 작업 2026-12-10-demo-live) 실행 파일의 체험판 조립이 쓰는 자료 어댑터: 바깥(DART · ECOS ·
//! FRED)에 묻지 않고, 논의가 받을 자료 자리마다 숫자가 든 그럴듯한 값 하나를 돌려준다(키가 등록돼 있어도 묻지 않는다).
//!
//! 키 없이 묻지 않기만 하면 논의의 자료가 모두 비어(내용 없음) 팀이 늘 지켜보기(`missing_data`, E32)로 끝나
//! 체험판에서 논의가 열리지 않는다. 그래서 자료 자리마다 값을 준다. 값은 날짜로 조금씩 바뀐다(같은 날은 같다).
//! 공시는 "공시 없음"이다(공시는 [`super::demo_feed`]가 깨우기로만 넣는다). 실제 출처 주소는 쓰지 않는다.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::Datelike;
use pi_data::{
    DataAdapter, DataError, Fact, FactKind, FactRequest, FactValue, Fetched, Source, SourceName,
};
use pi_market::Clock;

/// 체험판 자료의 출처 주소 자리(실제 주소가 아니다).
const DEMO_URL: &str = "체험판 자료";

/// 체험판 자료 어댑터.
pub(super) struct DemoData {
    clock: Arc<dyn Clock>,
}

impl DemoData {
    pub(super) fn new(clock: Arc<dyn Clock>) -> DemoData {
        DemoData { clock }
    }
}

/// 그 종류의 이름 · 출처.
fn label_of(kind: FactKind) -> (&'static str, SourceName) {
    match kind {
        FactKind::Financials => ("재무", SourceName::Dart),
        FactKind::KoreaRate => ("국내 금리", SourceName::Ecos),
        FactKind::KoreaFx => ("환율", SourceName::Ecos),
        FactKind::UsRate => ("미국 금리", SourceName::Fred),
        _ => ("공시", SourceName::Dart),
    }
}

/// 그 종류 · 날짜 차례(0부터)의 값 글.
fn value_of(kind: FactKind, turn: u32) -> String {
    let wobble = i64::from(turn % 7) - 3;
    match kind {
        FactKind::Financials => format!(
            "직전 분기 매출액 {}조 {}억원 · 영업이익 {}조 {}억원",
            74 + wobble.abs(),
            1_000 + 250 * (turn % 4),
            9 + (turn % 3),
            4_000 + 300 * (turn % 5)
        ),
        FactKind::KoreaRate => format!(
            "한국은행 기준금리 {}%",
            ["2.75", "2.50", "2.75"][turn as usize % 3]
        ),
        FactKind::KoreaFx => format!("원/달러 환율 1,{}.{}원", 380 + wobble * 4, turn % 10),
        FactKind::UsRate => format!(
            "미국 연방기금금리 {}%",
            ["4.25", "4.50", "4.25"][turn as usize % 3]
        ),
        _ => "공시 없음".to_string(),
    }
}

#[async_trait]
impl DataAdapter for DemoData {
    async fn fetch(&self, request: &FactRequest) -> Result<Fetched, DataError> {
        let kind = request.kind();
        if kind == FactKind::Disclosure {
            return Ok(Fetched::Missing(kind));
        }
        let (label, name) = label_of(kind);
        let now = self.clock.now();
        let turn = now.date_naive().num_days_from_ce().unsigned_abs();
        Ok(Fetched::Facts(vec![Fact {
            kind,
            subject: format!("demo-{label}"),
            label: label.to_string(),
            period: None,
            value: FactValue::Text(value_of(kind, turn)),
            unit: None,
            reference: None,
            source: Source {
                name,
                url: DEMO_URL.to_string(),
            },
            published_on: None,
            known_at: now,
        }]))
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;
    use pi_market::SystemClock;

    use super::*;

    #[tokio::test]
    async fn 거시_자료_자리마다_숫자가_든_값_하나를_준다() {
        let data = DemoData::new(Arc::new(SystemClock));
        let date = NaiveDate::from_ymd_opt(2026, 11, 21).unwrap_or_default();
        for request in super::super::facts::macros(&crate::TeamWiring::official(), date) {
            let fetched = data.fetch(&request).await;
            let facts = match fetched {
                Ok(Fetched::Facts(facts)) => facts,
                _ => Vec::new(),
            };
            assert_eq!(facts.len(), 1, "자료 자리마다 값 하나");
            assert!(
                matches!(&facts[0].value, FactValue::Text(text) if text.chars().any(|c| c.is_ascii_digit()))
            );
            assert!(
                !facts[0].source.url.starts_with("http"),
                "실제 주소가 아니다"
            );
        }
    }
}
