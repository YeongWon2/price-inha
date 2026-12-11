//! (작업 2026-12-11-history-list-types) 히스토리 읽는 경로([`super::history_http`])의 응답 형: 매매 목록 · 승인
//! 요청 기록. 화면 형 파일(`web/src/api/types.gen.ts`, 결정 42)도 이 구조체에서 ts-rs로 만든다.

use pi_store::{AccountKind, ApprovalStatus, TradeListItem, TradeState};
use serde::Serialize;
use ts_rs::TS;

use crate::team::discussion_end::{DiscussionEnd, EndLine, end_lines};

/// 매매 상태 글자의 화면 형(`TradeState`). 글자는 `history_http::trade_state_word`와 같다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename = "TradeState")]
pub(crate) enum TradeStateName {
    /// 논의중.
    Discussing,
    /// 판단됨.
    Judged,
    /// 승인대기.
    AwaitingApproval,
    /// 막힘.
    Blocked,
    /// 주문됨.
    Ordered,
    /// 보유중.
    Holding,
    /// 매도됨.
    Sold,
    /// 복기됨.
    Reviewed,
}

impl From<TradeState> for TradeStateName {
    fn from(state: TradeState) -> Self {
        match state {
            TradeState::Discussing => TradeStateName::Discussing,
            TradeState::Judged => TradeStateName::Judged,
            TradeState::AwaitingApproval => TradeStateName::AwaitingApproval,
            TradeState::Blocked => TradeStateName::Blocked,
            TradeState::Ordered => TradeStateName::Ordered,
            TradeState::Holding => TradeStateName::Holding,
            TradeState::Sold => TradeStateName::Sold,
            TradeState::Reviewed => TradeStateName::Reviewed,
        }
    }
}

/// 계좌 종류 글자의 화면 형(`TradeAccount`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename = "TradeAccount")]
pub(crate) enum AccountName {
    /// 모의계좌.
    Paper,
    /// 실계좌.
    Live,
}

impl From<AccountKind> for AccountName {
    fn from(account: AccountKind) -> Self {
        match account {
            AccountKind::Paper => AccountName::Paper,
            AccountKind::Live => AccountName::Live,
        }
    }
}

/// 승인 요청 결과 글자의 화면 형(`ApprovalStatus`). 글자는 `crate::trading::approval_status_word`와 같다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename = "ApprovalStatus")]
pub(crate) enum ApprovalStatusName {
    /// 기다림.
    Pending,
    /// 승인.
    Approved,
    /// 거절.
    Rejected,
    /// 답 없음.
    NoAnswer,
    /// 만료.
    Expired,
}

impl From<ApprovalStatus> for ApprovalStatusName {
    fn from(status: ApprovalStatus) -> Self {
        match status {
            ApprovalStatus::Pending => ApprovalStatusName::Pending,
            ApprovalStatus::Approved => ApprovalStatusName::Approved,
            ApprovalStatus::Rejected => ApprovalStatusName::Rejected,
            ApprovalStatus::NoAnswer => ApprovalStatusName::NoAnswer,
            ApprovalStatus::Expired => ApprovalStatusName::Expired,
        }
    }
}

/// 매매 목록의 줄 하나(매매 하나의 앞 칸도 같다). 시각은 유닉스 밀리초.
#[derive(Debug, Serialize, TS)]
pub(crate) struct TradeItem {
    /// 매매 번호.
    #[ts(type = "number")]
    pub(crate) id: i64,
    /// 종목 코드.
    pub(crate) symbol: String,
    /// 계좌 종류.
    pub(crate) account: AccountName,
    /// 지금 상태.
    pub(crate) state: TradeStateName,
    /// 만든 시각.
    #[ts(type = "number")]
    pub(crate) created_at: i64,
    /// 마지막으로 바뀐 시각.
    #[ts(type = "number")]
    pub(crate) updated_at: i64,
    /// 판단한 시각. 판단 전이면 없음.
    #[ts(type = "number | null")]
    pub(crate) decided_at: Option<i64>,
    /// (69차) 논의중인데 마지막 논의가 지켜보기로 끝났으면 그 끝.
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) watched: Option<EndLine>,
    /// (69차) 논의중인데 마지막 논의가 오류로 끝났으면 그 끝.
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) failed: Option<EndLine>,
}

/// 매매 목록 응답. `next`는 다음 쪽의 `before` 값(더 없으면 없음).
#[derive(Debug, Serialize, TS)]
pub(crate) struct TradesReply {
    /// 줄들(최근 것부터).
    pub(crate) trades: Vec<TradeItem>,
    /// 다음 쪽의 `before` 값.
    #[ts(type = "number | null")]
    pub(crate) next: Option<i64>,
}

/// 매매 목록의 줄 하나. 끝난 논의가 있으면 그 칸을 더한다.
pub(crate) fn trade_item(item: &TradeListItem, end: Option<&DiscussionEnd>) -> TradeItem {
    let (watched, failed) = end_lines(end);
    TradeItem {
        id: item.id.0,
        symbol: item.symbol.clone(),
        account: item.account.into(),
        state: item.state.into(),
        created_at: item.created_at.0,
        updated_at: item.updated_at.0,
        decided_at: item.decided_at.map(|at| at.0),
        watched,
        failed,
    }
}

/// 승인 요청 기록의 줄 하나. 요약은 승인 카드와 같은 가린 사유 글이다. 시각은 유닉스 밀리초.
#[derive(Debug, Serialize, TS)]
pub(crate) struct ApprovalItem {
    /// 승인 요청 번호.
    #[ts(type = "number")]
    pub(crate) id: i64,
    /// 승인 번호 글.
    pub(crate) number: String,
    /// 가린 사유 글.
    pub(crate) summary: String,
    /// 결과.
    pub(crate) status: ApprovalStatusName,
    /// 요청한 시각.
    #[ts(type = "number")]
    pub(crate) created_at: i64,
    /// 답한 시각. 답 전이면 없음.
    #[ts(type = "number | null")]
    pub(crate) resolved_at: Option<i64>,
    /// 승인을 쓴 시각. 쓰기 전이면 없음.
    #[ts(type = "number | null")]
    pub(crate) consumed_at: Option<i64>,
}

/// 승인 요청 기록 응답. `next`는 다음 쪽의 `before` 값(더 없으면 없음).
#[derive(Debug, Serialize, TS)]
pub(crate) struct ApprovalsReply {
    /// 줄들(최근 것부터).
    pub(crate) approvals: Vec<ApprovalItem>,
    /// 다음 쪽의 `before` 값.
    #[ts(type = "number | null")]
    pub(crate) next: Option<i64>,
}
