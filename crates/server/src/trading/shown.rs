//! 승인 카드 보강(50차 · additions.md C24 · R4-4 · V55 · 결정 15).
//!
//! - 주문 승인 요청을 만들 때 규칙 엔진이 수량을 줄인 기록(`pi_rules::limit_clamps`)을 승인 모듈의
//!   [`ClampNote`]로 옮겨 넘긴다(투표 수는 승인 모듈이 그 매매의 담당 의견에서 센다). 두 칸은 보여 주기용이라
//!   지문에 들어가지 않는다.
//! - "후" 수량은 승인할 주문의 수량과 같아야 한다. 다르면 카드를 만들지 않는다(승인 확인 실패 쪽 — P19).
//! - 승인 카드(`GET /api/approvals/{id}` · `office.approval`)에는 요청의 summary에 든 두 칸을 그대로 꺼내 싣고,
//!   한도 줄마다 사람이 읽는 사유(`"reason"`)를 더한다: `"votes": {"bull", "bear", "neutral", "abstain"}`,
//!   `"clamps": [{"limit", "before", "after", "reason"}]`. 두 칸이 없는 요청이면 싣지 않는다.
//! - (90차 · 결정 42) 화면이 그릴 글도 서버가 정한다: 투표 글 `"votes_text"`("강세 n · 약세 n · 중립 n · 기권 n")와
//!   한도 줄마다 `"text"`("12주 → 9주(종목 비중 한도)"). 모양은 [`ApprovalExtras`] · [`ClampLine`]이다.

use pi_approval::ClampNote;
use pi_rules::{LimitClamp, LimitKind};
use pi_store::ApprovalStatus;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ts_rs::TS;

use super::Trading;
use super::base::exec_text;
use crate::TradingError;
use crate::team::card::{VoteCount, votes_text};

/// 승인 카드의 한도 적용 한 줄(수량은 저장된 글자 그대로).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub(crate) struct ClampLine {
    /// 한도의 영문 키.
    pub(crate) limit: String,
    /// 줄이기 전 수량.
    pub(crate) before: String,
    /// 줄인 뒤 수량.
    pub(crate) after: String,
    /// 사람이 읽는 사유(모르는 키면 키 그대로).
    pub(crate) reason: String,
    /// 화면에 보일 글("12주 → 9주(종목 비중 한도)").
    pub(crate) text: String,
}

/// 승인 카드에 더하는 칸(투표 수 · 한도 기록이 없는 요청이면 그 칸이 없다).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
pub(crate) struct ApprovalExtras {
    /// 담당 투표 수.
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) votes: Option<VoteCount>,
    /// 투표 글("강세 n · 약세 n · 중립 n · 기권 n").
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) votes_text: Option<String>,
    /// 한도 적용 줄들(적용한 순서).
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) clamps: Option<Vec<ClampLine>>,
}

/// 저장된 투표 칸(모양이 틀리면 없는 것으로 본다).
#[derive(Deserialize)]
struct StoredVotes {
    bull: u32,
    bear: u32,
    neutral: u32,
    abstain: u32,
}

/// 한도의 안정된 영문 키.
fn limit_key(kind: LimitKind) -> &'static str {
    match kind {
        LimitKind::RiskPerTrade => "risk_per_trade",
        LimitKind::SymbolWeight => "symbol_weight",
        LimitKind::ConvictionWeight => "conviction_weight",
        LimitKind::SectorWeight => "sector_weight",
        LimitKind::AutoOrderLimit => "auto_order_limit",
        LimitKind::MinCash => "min_cash",
        LimitKind::MaxPositions => "max_positions",
    }
}

/// 한도 키 → 사람이 읽는 사유. 모르는 키면 `None`.
fn limit_reason(key: &str) -> Option<&'static str> {
    Some(match key {
        "risk_per_trade" => "1회 위험 한도",
        "symbol_weight" => "종목 비중 한도",
        "conviction_weight" => "확신 종목 비중 한도",
        "sector_weight" => "업종 비중 한도",
        "auto_order_limit" => "자동 주문 금액 한도",
        "min_cash" => "최소 현금",
        "max_positions" => "동시 보유 수",
        _ => return None,
    })
}

/// 규칙 엔진의 한도 기록을 승인 모듈의 기록으로 옮긴다. 마지막 "후"가 주문 수량과 다르면 오류다.
pub(super) fn clamp_notes(
    clamps: &[LimitClamp],
    quantity: Decimal,
) -> Result<Vec<ClampNote>, TradingError> {
    if let Some(last) = clamps.last()
        && last.after != quantity.trunc()
    {
        return Err(exec_text(
            "한도 적용 기록의 뒤 수량이 승인할 주문 수량과 다릅니다",
        ));
    }
    Ok(clamps
        .iter()
        .map(|c| ClampNote {
            limit: limit_key(c.limit).to_string(),
            before: c.before,
            after: c.after,
        })
        .collect())
}

impl Trading {
    /// 승인 카드 몸통(객체)에 그 요청의 투표 수 · 한도 기록과 그 글을 더한다.
    pub(crate) fn with_approval_extras(&self, number: &str, mut body: Value) -> Value {
        if let (Value::Object(map), Ok(Value::Object(more))) = (
            &mut body,
            serde_json::to_value(self.extras_or_empty(number)),
        ) {
            map.extend(more);
        }
        body
    }

    /// 그 요청의 보강 칸. 읽지 못하면 빈 것(기록만 남긴다).
    pub(crate) fn extras_or_empty(&self, number: &str) -> ApprovalExtras {
        self.approval_extras(number).unwrap_or_else(|error| {
            tracing::warn!(%error, "승인 카드의 투표 수 · 한도 기록을 읽지 못했습니다");
            ApprovalExtras::default()
        })
    }

    /// 그 요청의 summary에 든 `votes` · `clamps`(한도 줄마다 사유 · 글을 더한 것).
    fn approval_extras(&self, number: &str) -> Result<ApprovalExtras, TradingError> {
        let Some(summary) = self.request_summary(number)? else {
            return Ok(ApprovalExtras::default());
        };
        Ok(summary.as_object().map(extras_of).unwrap_or_default())
    }

    /// 승인 번호의 요청 summary(저장소 그대로). 없으면 `None`.
    fn request_summary(&self, number: &str) -> Result<Option<Value>, TradingError> {
        for status in ApprovalStatus::ALL {
            let found = self
                .store
                .approvals_in_status(status)?
                .into_iter()
                .find(|row| row.summary.get("number").and_then(Value::as_str) == Some(number));
            if let Some(row) = found {
                return Ok(Some(row.summary));
            }
        }
        Ok(None)
    }
}

/// 요청 summary에서 승인 카드 보강 칸을 만든다.
fn extras_of(summary: &Map<String, Value>) -> ApprovalExtras {
    let votes = summary
        .get("votes")
        .and_then(|v| serde_json::from_value::<StoredVotes>(v.clone()).ok())
        .map(|v| VoteCount {
            bull: v.bull,
            bear: v.bear,
            neutral: v.neutral,
            abstain: v.abstain,
        });
    let clamps = match summary.get("clamps") {
        Some(Value::Array(list)) => Some(list.iter().map(clamp_line).collect()),
        _ => None,
    };
    ApprovalExtras {
        votes_text: votes.as_ref().map(votes_text),
        votes,
        clamps,
    }
}

/// 수량 칸(글자 · 숫자)을 글자로.
fn quantity_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

/// 한도 줄 하나에 사유와 화면 글을 더한다(모르는 키는 키 그대로).
fn clamp_line(clamp: &Value) -> ClampLine {
    let limit = clamp
        .get("limit")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let reason = limit_reason(&limit).map_or_else(|| limit.clone(), str::to_string);
    let before = quantity_text(clamp.get("before"));
    let after = quantity_text(clamp.get("after"));
    let text = format!("{before}주 → {after}주({reason})");
    ClampLine {
        limit,
        before,
        after,
        reason,
        text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 한도_키마다_사유가_있다() {
        for kind in [
            LimitKind::RiskPerTrade,
            LimitKind::SymbolWeight,
            LimitKind::ConvictionWeight,
            LimitKind::SectorWeight,
            LimitKind::AutoOrderLimit,
            LimitKind::MinCash,
            LimitKind::MaxPositions,
        ] {
            assert!(limit_reason(limit_key(kind)).is_some(), "{kind:?}");
        }
    }

    #[test]
    fn 뒤_수량이_주문과_다르면_옮기지_않는다() {
        let clamp = LimitClamp {
            limit: LimitKind::SymbolWeight,
            before: Decimal::from(15),
            after: Decimal::from(10),
        };
        assert!(clamp_notes(std::slice::from_ref(&clamp), Decimal::from(9)).is_err());
        let notes = clamp_notes(&[clamp], Decimal::from(10)).unwrap();
        assert_eq!(notes[0].limit, "symbol_weight");
        assert!(clamp_notes(&[], Decimal::from(3)).unwrap().is_empty());
    }
}
