//! 화면 형 파일(`web/src/api/types.gen.ts`)의 글(작업 2026-12-11-account-types · 결정 42): 서버 응답 구조체에서
//! ts-rs로 만든다. 파일은 시험(`tests/round83.rs` · `tests/round84.rs` · `tests/round85.rs` · `tests/round86.rs` · `tests/round87.rs` ·
//! `tests/round88.rs` · `tests/round89.rs` · `tests/round90.rs` · `tests/round91.rs`)이 지금 글과 같은지 보고,
//! `PI_WRITE_WEB_TYPES=1`이면 다시 쓴다.

use ts_rs::{Config, TS};

use crate::reach::history_view::{
    AccountName, ApprovalItem, ApprovalStatusName, ApprovalsReply, TradeItem, TradeStateName,
    TradesReply,
};
use crate::reach::office_view::{
    ChatReply, OfficeAgentLine, OfficeApproval, OfficePendingApproval, OfficeSnapshot,
};
use crate::reach::phone_http::{ApprovalCard, DecideReply, NoticeLine, PushKey};
use crate::team::card::{
    BasisCardFields, ConfidenceWord, DecisionWord, DirectionWord, LeaderLine, OpinionLine,
    VoteCount,
};
use crate::team::discussion_end::EndLine;
use crate::trading::{
    AccountReply, ApprovalExtras, CashLine, ClampLine, CriterionName, DayPlanName, EquityLine,
    HoldingLine, PromotionLine, StateWord, StopCauseName, StyleName, TeamActionReply, TeamRefusal,
    TeamRefusalCode, TeamReply, TeamStateName, TemplateChange, TemplateEntry, TemplateField,
    TemplateNeedsApproval, TemplateRevision, TemplateSaveRefusal, TemplateSaveRefusalCode,
    TemplateSaved, TemplatesReply, Trend,
};

/// 파일 머리말.
const HEAD: &str = "// 서버 응답 형(결정 42): 서버 Rust 구조체에서 만든 파일이라 손으로 고치지 않는다.\n\
// 다시 만들기: PI_WRITE_WEB_TYPES=1 cargo test -p price-inha --test round83 화면_형\n";

/// 화면 형 파일의 글 전부.
#[must_use]
pub fn web_types() -> String {
    let cfg = Config::new();
    let decls = [
        Trend::decl(&cfg),
        CashLine::decl(&cfg),
        HoldingLine::decl(&cfg),
        EquityLine::decl(&cfg),
        AccountReply::decl(&cfg),
        StateWord::decl(&cfg),
        StyleName::decl(&cfg),
        CriterionName::decl(&cfg),
        TemplateField::decl(&cfg),
        TemplateChange::decl(&cfg),
        TemplateRevision::decl(&cfg),
        PromotionLine::decl(&cfg),
        TemplateEntry::decl(&cfg),
        TemplatesReply::decl(&cfg),
        TeamStateName::decl(&cfg),
        DayPlanName::decl(&cfg),
        StopCauseName::decl(&cfg),
        TeamReply::decl(&cfg),
        TeamActionReply::decl(&cfg),
        TeamRefusalCode::decl(&cfg),
        TeamRefusal::decl(&cfg),
        TemplateSaved::decl(&cfg),
        TemplateNeedsApproval::decl(&cfg),
        TemplateSaveRefusalCode::decl(&cfg),
        TemplateSaveRefusal::decl(&cfg),
        TradeStateName::decl(&cfg),
        AccountName::decl(&cfg),
        EndLine::decl(&cfg),
        TradeItem::decl(&cfg),
        TradesReply::decl(&cfg),
        ApprovalStatusName::decl(&cfg),
        ApprovalItem::decl(&cfg),
        ApprovalsReply::decl(&cfg),
        DirectionWord::decl(&cfg),
        ConfidenceWord::decl(&cfg),
        DecisionWord::decl(&cfg),
        OpinionLine::decl(&cfg),
        LeaderLine::decl(&cfg),
        VoteCount::decl(&cfg),
        BasisCardFields::decl(&cfg),
        PushKey::decl(&cfg),
        NoticeLine::decl(&cfg),
        ClampLine::decl(&cfg),
        ApprovalExtras::decl(&cfg),
        ApprovalCard::decl(&cfg),
        DecideReply::decl(&cfg),
        ChatReply::decl(&cfg),
        OfficeAgentLine::decl(&cfg),
        OfficePendingApproval::decl(&cfg),
        OfficeSnapshot::decl(&cfg),
        OfficeApproval::decl(&cfg),
    ];
    let mut out = String::from(HEAD);
    for decl in decls {
        out.push_str("\nexport ");
        // 줄 끝 빈칸은 걷어 낸다(ts-rs가 칸 뒤에 남긴다).
        for line in decl.trim_end().lines() {
            out.push_str(line.trim_end());
            out.push('\n');
        }
    }
    out
}
