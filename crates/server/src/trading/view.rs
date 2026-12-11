//! (27차 1 · 2번, C28 · E58 · F6-9a) 템플릿 화면 읽기와 실전 템플릿 멈추기.
//!
//! - 칸은 `pi_template::template_view`, 판 이력은 저장소의 `template_history`와 앞 판과의
//!   `pi_template::diff_params`, 승격 기준 줄은 `pi_template::promotion_lines`가 만든다. 여기서는 모아서 낸다.
//! - 승격 기준 줄의 모의 결과는 장 마감 뒤 승격 판정이 쓰는 것과 같은 길([`Trading::promotion_stats`])로 얻는다.
//! - 멈추기는 저장소의 사용자 멈춤 전이(`pi_store::Store::stop_template`)다. 승인을 거치지 않는다.
//! - 모양은 [`super::TEMPLATES_VIEW_PATH`] · [`super::TEMPLATE_STOP_PATH`]의 문서에 있다.

use pi_approval::Subject;
use pi_store::{ApprovalStatus, StoreError, TemplateId, TemplateState};
use pi_template::{Criterion, CriterionLine, FieldChange, RiskParams, Style, ViewField};
use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;

use super::Trading;
use super::base::millis;
use super::chosen::STATES;
use super::templates::change_of;
use crate::TradingError;

/// 템플릿 상태 글자(작업 2026-12-11-templates-types). 경로들의 글자와 같다([`state_word`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename = "TemplateState")]
pub(crate) enum StateWord {
    /// 모의중.
    Simulating,
    /// 승격대기.
    PromotionPending,
    /// 실전중.
    Live,
    /// 멈춤.
    Stopped,
}

impl From<TemplateState> for StateWord {
    fn from(state: TemplateState) -> Self {
        match state {
            TemplateState::Simulating => StateWord::Simulating,
            TemplateState::PromotionPending => StateWord::PromotionPending,
            TemplateState::Live => StateWord::Live,
            TemplateState::Stopped => StateWord::Stopped,
        }
    }
}

/// 스타일 글자(`pi_template::Style`의 글자와 같다).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StyleName {
    /// 단타.
    DayTrade,
    /// 스윙.
    Swing,
    /// 중장기.
    LongTerm,
}

impl From<Style> for StyleName {
    fn from(style: Style) -> Self {
        match style {
            Style::DayTrade => StyleName::DayTrade,
            Style::Swing => StyleName::Swing,
            Style::LongTerm => StyleName::LongTerm,
        }
    }
}

/// 승격 기준 글자(`pi_template::Criterion`의 글자와 같다).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CriterionName {
    /// 매매 건수.
    Trades,
    /// 거래일 수.
    TradingDays,
    /// 비용 뺀 손익.
    NetPnl,
    /// 최대 낙폭.
    MaxDrawdown,
    /// 표본 밖 성과.
    OutOfSample,
}

impl From<Criterion> for CriterionName {
    fn from(criterion: Criterion) -> Self {
        match criterion {
            Criterion::Trades => CriterionName::Trades,
            Criterion::TradingDays => CriterionName::TradingDays,
            Criterion::NetPnl => CriterionName::NetPnl,
            Criterion::MaxDrawdown => CriterionName::MaxDrawdown,
            Criterion::OutOfSample => CriterionName::OutOfSample,
        }
    }
}

/// 칸 하나(`template_view`). 값은 칸마다 모양이 달라 화면 형에서 `unknown`이다.
#[derive(Debug, Serialize, TS)]
pub(crate) struct TemplateField {
    /// 칸 이름(안정된 영문 키).
    key: String,
    /// 지금 값.
    #[ts(type = "unknown")]
    value: Value,
    /// 절대 상한(퍼센트 십진수 글자). 상한이 없으면 없음.
    cap: Option<String>,
    /// 지금 상태에서 값을 넣을 수 있는가(잠김의 반대).
    editable: bool,
    /// 이 화면의 값 맞추기 경로가 이 칸을 받는가.
    adjustable: bool,
}

/// 판 이력 · 개선안의 바뀐 칸 하나.
#[derive(Debug, Serialize, TS)]
pub(crate) struct TemplateChange {
    /// 칸 이름.
    key: String,
    /// 앞 값.
    #[ts(type = "unknown")]
    before: Value,
    /// 뒤 값.
    #[ts(type = "unknown")]
    after: Value,
    /// 넓힘인가.
    widened: bool,
}

impl From<FieldChange> for TemplateChange {
    fn from(change: FieldChange) -> Self {
        TemplateChange {
            key: change.key.to_string(),
            before: change.before,
            after: change.after,
            widened: change.widened,
        }
    }
}

/// 판 이력의 판 하나.
#[derive(Debug, Serialize, TS)]
pub(crate) struct TemplateRevision {
    /// 판 번호.
    revision: u32,
    /// 쓴 시각(유닉스 밀리초).
    #[ts(type = "number")]
    at: i64,
    /// 앞 판과의 바뀐 칸(첫 판은 빈 목록).
    changes: Vec<TemplateChange>,
    /// 사용자 변경 개선안 번호.
    #[ts(type = "number | null")]
    proposal: Option<i64>,
}

/// 승격 기준 줄 하나(`promotion_lines`).
#[derive(Debug, Serialize, TS)]
pub(crate) struct PromotionLine {
    /// 기준.
    criterion: CriterionName,
    /// 필요한 값(십진수 글자).
    need: String,
    /// 지금 값(십진수 글자). 아직 없으면 없음.
    have: Option<String>,
    /// 채웠는가.
    met: bool,
}

/// 템플릿 하나의 보기.
#[derive(Debug, Serialize, TS)]
pub(crate) struct TemplateEntry {
    /// 템플릿 번호.
    #[ts(type = "number")]
    id: i64,
    /// 스타일. 값을 읽지 못하면 없음.
    style: Option<StyleName>,
    /// 상태.
    state: StateWord,
    /// 지금 판 번호.
    revision: u32,
    /// 칸 목록(`template_view` 순서).
    fields: Vec<TemplateField>,
    /// 판 이력.
    revisions: Vec<TemplateRevision>,
    /// 승격 기준 줄.
    promotion: Vec<PromotionLine>,
    /// 승격대기일 때 기다리는 실전 승격 승인 번호.
    approval: Option<String>,
    /// "실전 운용 시작"을 누를 수 있는가: 승격대기이고 승인 번호가 있을 때만.
    can_promote: bool,
    /// "멈추기"를 띄우는가: 실전중일 때만.
    can_stop: bool,
}

/// `GET /api/templates/current`(C28).
#[derive(Debug, Serialize, TS)]
pub(crate) struct TemplatesReply {
    /// 쓰는 템플릿 번호(가장 늦게 만든 것). 없으면 없음.
    #[ts(type = "number | null")]
    current: Option<i64>,
    /// 모든 템플릿(번호 차례).
    templates: Vec<TemplateEntry>,
}

/// 실전 운용을 시작할 수 있는가(승격대기 + 기다리는 승인 번호).
fn can_promote(state: TemplateState, approval: Option<&str>) -> bool {
    state == TemplateState::PromotionPending && approval.is_some_and(|number| !number.is_empty())
}

/// 멈추기의 결과.
pub(super) enum Stopped {
    /// 실전중 → 멈춤이 됐다.
    Done(TemplateId),
    /// 실전중이 아니라 그대로다(지금 상태 글자).
    NotLive(&'static str),
    /// 그 번호의 템플릿이 없다.
    Missing,
}

/// 상태 글자(템플릿 경로들과 같은 글자).
pub(super) fn state_word(state: TemplateState) -> &'static str {
    match state {
        TemplateState::Simulating => "simulating",
        TemplateState::PromotionPending => "promotion_pending",
        TemplateState::Live => "live",
        TemplateState::Stopped => "stopped",
    }
}

/// 값을 넣을 수 있는 상태인가(27차 보강): 모의중 · 실전중은 참, 승격대기 · 멈춤은 잠겨 거짓.
fn editable_in(state: TemplateState) -> bool {
    matches!(state, TemplateState::Simulating | TemplateState::Live)
}

fn parsed_of(value: &Value) -> Option<pi_template::Template> {
    pi_template::Template::from_json(&value.to_string()).ok()
}

fn field_of(field: ViewField, editable: bool) -> TemplateField {
    TemplateField {
        key: field.key.to_string(),
        adjustable: change_of(field.key, rust_decimal::Decimal::ZERO).is_some(),
        value: field.value,
        cap: field.cap.map(|cap| cap.to_string()),
        editable: field.editable && editable,
    }
}

/// 판 이력 · 개선안의 바뀐 칸 하나(`{"key", "before", "after", "widened"}`).
pub(crate) fn change_json(change: FieldChange) -> Value {
    serde_json::to_value(TemplateChange::from(change)).unwrap_or(Value::Null)
}

fn line_of(line: CriterionLine) -> PromotionLine {
    PromotionLine {
        criterion: line.criterion.into(),
        need: line.need.to_string(),
        have: line.have.map(|have| have.to_string()),
        met: line.met,
    }
}

impl Trading {
    /// 템플릿 화면 읽기(C28). 아무것도 바꾸지 않는다.
    pub(super) async fn templates_view(&self) -> Result<TemplatesReply, TradingError> {
        let mut all = Vec::new();
        for state in STATES {
            all.extend(self.store.templates_in_state(state)?);
        }
        all.sort_by_key(|template| template.id);
        let current = all.last().map(|template| template.id.0);
        let mut templates = Vec::with_capacity(all.len());
        for template in &all {
            templates.push(self.template_entry(template).await?);
        }
        Ok(TemplatesReply { current, templates })
    }

    /// 템플릿 하나의 보기.
    async fn template_entry(
        &self,
        template: &pi_store::Template,
    ) -> Result<TemplateEntry, TradingError> {
        let parsed = parsed_of(&template.value);
        let editable = editable_in(template.state);
        let fields: Vec<TemplateField> = parsed
            .as_ref()
            .map(|parsed| pi_template::template_view(&parsed.params))
            .unwrap_or_default()
            .into_iter()
            .map(|field| field_of(field, editable))
            .collect();
        let promotion: Vec<PromotionLine> = match &parsed {
            Some(parsed) => {
                let stats = self.promotion_stats(template).await?;
                pi_template::promotion_lines(&parsed.params.promotion, &stats)
                    .into_iter()
                    .map(line_of)
                    .collect()
            }
            None => Vec::new(),
        };
        let approval = if template.state == TemplateState::PromotionPending {
            self.waiting_promotion(template.id)?
        } else {
            None
        };
        Ok(TemplateEntry {
            id: template.id.0,
            style: parsed.as_ref().map(|parsed| parsed.style.into()),
            state: template.state.into(),
            revision: template.revision,
            fields,
            revisions: self.revisions_of(template.id)?,
            promotion,
            can_promote: can_promote(template.state, approval.as_deref()),
            can_stop: template.state == TemplateState::Live,
            approval,
        })
    }

    /// 판 이력: 판마다 앞 판과의 차이(첫 판은 빈 목록).
    fn revisions_of(&self, id: TemplateId) -> Result<Vec<TemplateRevision>, TradingError> {
        let mut before: Option<RiskParams> = None;
        let mut out = Vec::new();
        for line in self.store.template_history(id)? {
            let after = parsed_of(&line.value).map(|parsed| parsed.params);
            let changes: Vec<TemplateChange> = match (&before, &after) {
                (Some(before), Some(after)) => pi_template::diff_params(before, after)
                    .into_iter()
                    .map(TemplateChange::from)
                    .collect(),
                _ => Vec::new(),
            };
            out.push(TemplateRevision {
                revision: line.revision,
                at: line.at.0,
                changes,
                proposal: line.proposal.map(|proposal| proposal.0),
            });
            before = after;
        }
        Ok(out)
    }

    /// 그 템플릿의 기다리는 실전 승격 승인 번호.
    fn waiting_promotion(&self, id: TemplateId) -> Result<Option<String>, TradingError> {
        let requests = self.promotion_requests()?;
        Ok(requests
            .into_iter()
            .filter(|view| view.status == ApprovalStatus::Pending)
            .find(|view| matches!(view.subject, Subject::LivePromotion { template, .. } if template == id))
            .map(|view| view.number.as_str().to_string()))
    }

    /// 실전 템플릿 멈추기(F6-9a · E58): 실전중이면 멈춤으로, 그 밖은 그대로.
    pub(super) fn stop_live_template(&self, id: TemplateId) -> Result<Stopped, TradingError> {
        let template = match self.store.get_template(id) {
            Ok(template) => template,
            Err(StoreError::TemplateNotFound(..)) => return Ok(Stopped::Missing),
            Err(error) => return Err(error.into()),
        };
        if template.state != TemplateState::Live {
            return Ok(Stopped::NotLive(state_word(template.state)));
        }
        match self.store.stop_template(id, millis(self.clock.now())) {
            Ok(stopped) => Ok(Stopped::Done(stopped.id)),
            // 그 사이 다른 길(전체 정지 등)이 먼저 옮겼다: 지금 상태로 답한다.
            Err(StoreError::TransitionDenied { .. }) => {
                let now = self.store.get_template(id)?;
                Ok(Stopped::NotLive(state_word(now.state)))
            }
            Err(error) => Err(error.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 모의중과_실전중만_값을_넣을_수_있다() {
        assert!(editable_in(TemplateState::Simulating));
        assert!(editable_in(TemplateState::Live));
        assert!(!editable_in(TemplateState::PromotionPending));
        assert!(!editable_in(TemplateState::Stopped));
    }

    #[test]
    fn 상한은_글자로_나가고_잠긴_상태면_바꿀_수_없다() {
        let params = pi_template::Template::new(pi_template::Style::Swing).params;
        let first = pi_template::template_view(&params).remove(0);
        let shown = serde_json::to_value(field_of(first, false)).unwrap();
        assert_eq!(shown["key"], "risk_per_trade_pct");
        assert!(shown["cap"].is_string(), "{shown}");
        assert_eq!(shown["editable"], false);
        assert_eq!(shown["adjustable"], true);
    }
}
