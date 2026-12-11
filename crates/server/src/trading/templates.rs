//! 템플릿 고르기(C4)와 값 맞추기(C14 · E5). 값과 상한은 `pi_template`이, 판과 상태는 저장소가 맡는다.

use pi_approval::{Ask, Subject};
use pi_store::{NewTemplate, NewUserProposal, StoreError, TemplateId, TemplateState};
use pi_template::{
    AdjustPlan, CappedField, Change, OverCap, ParamField, RiskField, Style, Template, adjust,
    plan_adjust,
};
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::{Map, Value, json};
use ts_rs::TS;

use super::Trading;
use super::base::millis;
use super::view::{StateWord, state_word};

/// 템플릿 경로의 거부.
pub(super) enum Refusal {
    /// 몸통을 읽을 수 없거나 모르는 칸 · 값(400 `invalid_input`).
    Invalid,
    /// 그 번호의 템플릿이 없다(404).
    NotFound,
    /// 모의중이 아니라 값을 바꿀 수 없다(409).
    Locked,
    /// 절대 상한 · 아래쪽 경계(400 [`super::TEMPLATE_OVER_CAP`]). 어긴 칸의 받는 이름들.
    OverCap(Vec<&'static str>),
    /// 저장소 오류(500).
    Store(StoreError),
    /// 승인 요청 · 이벤트를 남기지 못했다(500).
    Failed(crate::TradingError),
}

/// 값 맞추기가 바로 반영됐을 때의 응답(200, 작업 2026-12-11-template-save-types, [`super::TEMPLATE_ADJUST_PATH`]).
#[derive(Debug, Serialize, TS)]
pub(crate) struct TemplateSaved {
    /// 템플릿 번호.
    #[ts(type = "number")]
    id: i64,
    /// 새 판 번호.
    revision: u32,
    /// 바뀐 뒤 상태.
    state: StateWord,
}

/// 실전중 템플릿의 위험을 키우는 값 바꾸기가 승인을 기다릴 때의 응답(200, E28).
#[derive(Debug, Serialize, TS)]
pub(crate) struct TemplateNeedsApproval {
    /// 늘 `"needs_approval"`.
    #[ts(type = "\"needs_approval\"")]
    state: &'static str,
    /// 사용자 변경 개선안 번호.
    #[ts(type = "number")]
    proposal: i64,
    /// 위험을 키운 칸의 받는 이름들.
    widened: Vec<String>,
    /// 승인 요청 번호.
    number: String,
}

/// 값 맞추기가 받아들여졌을 때의 응답(둘 중 하나).
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub(crate) enum TemplateSaveReply {
    /// 바로 반영(새 판).
    Saved(TemplateSaved),
    /// 승인 대기.
    NeedsApproval(TemplateNeedsApproval),
}

/// 값 맞추기 거절 까닭 글자.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TemplateSaveRefusalCode {
    /// 몸통을 읽을 수 없거나 모르는 칸 · 값(400).
    InvalidInput,
    /// 그 번호의 템플릿이 없다(404).
    NotFound,
    /// 잠긴 템플릿(409).
    Locked,
    /// 절대 상한 · 아래쪽 경계(400, [`super::TEMPLATE_OVER_CAP`]).
    OverCap,
}

impl TemplateSaveRefusalCode {
    /// 화면에 그대로 보일 안내 글(화면 말씨).
    fn message(self) -> &'static str {
        match self {
            TemplateSaveRefusalCode::InvalidInput => {
                "값을 읽을 수 없어 저장하지 않았어요. 수를 넣어 주세요."
            }
            TemplateSaveRefusalCode::NotFound => "템플릿을 찾지 못해 저장하지 않았어요.",
            TemplateSaveRefusalCode::Locked => {
                "실전중에는 위험을 키우는 변경만 승인을 거쳐 바꿀 수 있어요. 이 변경은 저장하지 않았어요."
            }
            TemplateSaveRefusalCode::OverCap => {
                "상한을 넘거나 허용 범위를 벗어난 값이 있어 저장하지 않았어요. 표시된 칸의 상한 안으로 맞춰 주세요."
            }
        }
    }
}

/// 값 맞추기가 거절됐을 때의 응답. 화면은 `message`를 그대로 보인다.
#[derive(Debug, Serialize, TS)]
pub(crate) struct TemplateSaveRefusal {
    /// 거절 까닭 글자.
    error: TemplateSaveRefusalCode,
    /// 화면에 보일 안내 글.
    message: &'static str,
    /// 상한을 어긴 칸의 받는 이름들(상한 넘음에만 실린다).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    fields: Option<Vec<&'static str>>,
}

impl TemplateSaveRefusal {
    /// 거절 까닭 하나 → 응답(상한 넘음이면 어긴 칸들).
    pub(super) fn new(error: TemplateSaveRefusalCode, fields: Option<Vec<&'static str>>) -> Self {
        TemplateSaveRefusal {
            error,
            message: error.message(),
            fields,
        }
    }
}

impl From<StoreError> for Refusal {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::TemplateNotFound(..) => Refusal::NotFound,
            StoreError::TemplateLocked { .. } => Refusal::Locked,
            other => Refusal::Store(other),
        }
    }
}

/// 받는 칸 이름 → 바꾸기 요청([`crate::TEMPLATE_ADJUST_PATH`]와 복기 담당의 규칙 바꾸기가 같이 쓴다).
pub(crate) fn change_of(field: &str, value: Decimal) -> Option<Change> {
    Some(match field {
        "risk_per_trade_pct" => Change::RiskPerTradePct(value),
        "daily_loss_limit_pct" => Change::DailyLossLimitPct(value),
        "max_drawdown_pct" => Change::MaxDrawdownPct(value),
        "symbol_weight_pct" => Change::SymbolWeightPct(value),
        "sector_weight_pct" => Change::SectorWeightPct(value),
        "min_cash_pct" => Change::MinCashPct(value),
        "auto_order_limit_pct" => Change::AutoOrderLimitPct(value),
        _ => return None,
    })
}

fn capped_name(field: CappedField) -> &'static str {
    match field {
        CappedField::RiskPerTrade => "risk_per_trade_pct",
        CappedField::DailyLossLimit => "daily_loss_limit_pct",
        CappedField::MaxDrawdown => "max_drawdown_pct",
        CappedField::SymbolWeight => "symbol_weight_pct",
        CappedField::ConvictionWeight => "conviction_weight_pct",
        CappedField::SectorWeight => "sector_weight_pct",
    }
}

fn param_name(field: ParamField) -> &'static str {
    match field {
        ParamField::RiskPerTrade => "risk_per_trade_pct",
        ParamField::DailyLossLimit => "daily_loss_limit_pct",
        ParamField::MaxDrawdown => "max_drawdown_pct",
        ParamField::SymbolWeight => "symbol_weight_pct",
        ParamField::SectorWeight => "sector_weight_pct",
        ParamField::MinCash => "min_cash_pct",
        ParamField::AutoOrderLimit => "auto_order_limit_pct",
        _ => "other",
    }
}

/// 위험을 키운 칸의 받는 이름(21차 1번 답의 `widened`). 받는 칸 이름과 같게 쓴다.
fn widened_name(field: RiskField) -> String {
    let fixed = match field {
        RiskField::RiskPerTrade => "risk_per_trade_pct",
        RiskField::DailyLossLimit => "daily_loss_limit_pct",
        RiskField::MaxDrawdown => "max_drawdown_pct",
        RiskField::SymbolWeight => "symbol_weight_pct",
        RiskField::ConvictionWeight => "conviction_weight_pct",
        RiskField::SectorWeight => "sector_weight_pct",
        RiskField::AutoOrderLimit => "auto_order_limit_pct",
        RiskField::MinCash => "min_cash_pct",
        other => {
            return serde_json::to_value(other)
                .ok()
                .and_then(|value| value.as_str().map(str::to_string))
                .unwrap_or_else(|| "other".to_string());
        }
    };
    fixed.to_string()
}

fn over_cap(over: &OverCap) -> Refusal {
    let mut fields: Vec<&'static str> = over
        .violations
        .iter()
        .map(|v| capped_name(v.field))
        .collect();
    fields.extend(over.invalid.iter().map(|i| param_name(i.field)));
    fields.dedup();
    Refusal::OverCap(fields)
}

fn changes_of(changes: &Map<String, Value>) -> Option<Vec<Change>> {
    changes
        .iter()
        .map(|(field, value)| {
            let value: Decimal = value.as_str()?.trim().parse().ok()?;
            change_of(field, value)
        })
        .collect()
}

fn template_value(template: &Template) -> Result<Value, Refusal> {
    serde_json::from_str(&template.to_json()).map_err(|_| Refusal::Invalid)
}

impl Trading {
    /// 그 스타일의 기본값으로 새 템플릿을 만든다(모의중). 몸통 `{"style"}`.
    pub(super) fn choose_template(&self, body: &Value) -> Result<Value, Refusal> {
        let style: Style =
            serde_json::from_value(body["style"].clone()).map_err(|_| Refusal::Invalid)?;
        let value = template_value(&Template::new(style))?;
        let at = millis(self.clock.now());
        let saved = self.store.create_template(NewTemplate { value, at })?;
        Ok(json!({
            "id": saved.id.0,
            "style": body["style"],
            "state": state_word(saved.state),
        }))
    }

    /// 템플릿 값을 맞춘다. 몸통 `{"id", "changes": {칸: 십진수 글자}}`.
    ///
    /// (21차 1번, 결정 9 · R14-1 · E28) 실전중 템플릿만 `plan_adjust`로 가른다: 위험을 키우는 칸이 하나라도
    /// 있으면 템플릿은 그대로 두고 사용자 변경 개선안(제안됨)과 그 승인 요청을 만들어
    /// `{"state": "needs_approval", "proposal", "widened", "number": 승인 번호}`로 답한다. 줄이기만이면 지금 길(실전중 잠금이면 409).
    /// 상한 넘음(E5)은 어느 쪽이든 거부한다. 모의중 · 승격대기는 지금처럼 바로 반영(잠금은 저장소가 본다).
    pub(super) async fn adjust_template(&self, body: &Value) -> Result<TemplateSaveReply, Refusal> {
        let id = TemplateId(body["id"].as_i64().ok_or(Refusal::Invalid)?);
        let changes = body["changes"].as_object().ok_or(Refusal::Invalid)?;
        let changes = changes_of(changes).ok_or(Refusal::Invalid)?;
        let saved = self.store.get_template(id)?;
        let current =
            Template::from_json(&saved.value.to_string()).map_err(|_| Refusal::Invalid)?;
        let params = if saved.state == TemplateState::Live {
            match plan_adjust(&current.params, &changes).map_err(|over| over_cap(&over))? {
                AdjustPlan::ApplyNow(params) => params,
                AdjustPlan::NeedsApproval { after, widened } => {
                    let next = Template {
                        params: after,
                        ..current
                    };
                    let value = template_value(&next)?;
                    return self.propose_user_change(id, value, &widened).await;
                }
            }
        } else {
            adjust(&current.params, &changes).map_err(|over| over_cap(&over))?
        };
        let next = Template { params, ..current };
        let value = template_value(&next)?;
        let revised = self
            .store
            .revise_template(id, &value, millis(self.clock.now()))?;
        Ok(TemplateSaveReply::Saved(TemplateSaved {
            id: revised.id.0,
            revision: revised.revision,
            state: revised.state.into(),
        }))
    }

    /// 실전중 템플릿의 위험을 키우는 값 바꾸기를 사용자 변경 개선안으로 올린다(복기 개선안과 같은 길:
    /// 제안됨 → 승인 → 냉각중 → 다음 거래일 시작 반영). 승인 요청을 만들고 개선안 이벤트를 남긴다.
    async fn propose_user_change(
        &self,
        template: TemplateId,
        value: Value,
        widened: &[RiskField],
    ) -> Result<TemplateSaveReply, Refusal> {
        let at = millis(self.clock.now());
        let proposal = self.store.create_user_proposal(NewUserProposal {
            template,
            content: value,
            at,
        })?;
        let names: Vec<String> = widened.iter().copied().map(widened_name).collect();
        let requested = self
            .approvals
            .request(Ask {
                subject: Subject::RuleImprovement {
                    proposal: proposal.id,
                },
                reason: format!(
                    "실전중 템플릿 {}번의 위험을 키우는 값 바꾸기({})",
                    template.0,
                    names.join(", ")
                ),
            })
            .map_err(|error| Refusal::Failed(super::base::exec_text(error)))?;
        let payload = json!({
            "id": proposal.id.0,
            "number": requested.number.as_str(),
            "fingerprint": requested.fingerprint.as_str(),
            "source": "user",
            "template": template.0,
            "widened": names,
        });
        self.record(crate::KIND_PROPOSAL, payload)
            .await
            .map_err(Refusal::Failed)?;
        self.announce_proposal(&requested.number);
        Ok(TemplateSaveReply::NeedsApproval(TemplateNeedsApproval {
            state: "needs_approval",
            proposal: proposal.id.0,
            widened: names,
            number: requested.number.as_str().to_string(),
        }))
    }
}
