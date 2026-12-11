//! 근거 카드 칸(50차 · additions.md C23 · D13 · E53 · R6-4 · R6-5 · V68 · V69).
//!
//! 매매 하나의 담당 의견 · 팀장 요약(`pi_store::Store::trade_opinions`)을 화면이 그대로 그릴 칸으로 만든다.
//! 세기(찬반 수) · 정렬(팀 차례)은 여기서 하고 화면은 받은 차례대로 그린다. 근거 경로(`GET /api/trades/{id}/basis`)와
//! 히스토리의 매매 하나(`GET /api/trades/{id}`의 `basis`)가 같은 칸을 쓴다.
//!
//! - `"opinions"`: `[{"agent", "name", "score", "direction": "bull" | "bear" | "neutral" | null,
//!   "confidence": "low" | "mid" | "high" | null, "reason", "horizon_days": 수 | null, "abstained"}]` — 팀 차례
//!   (뉴스 → 전략 → 리스크 → 복기 → 매매 → 팀장, 모르는 담당은 뒤에 남은 차례로). 기권은 방향 · 확신도가 없다.
//! - `"leader"`: `{"decision": "buy" | "sell" | "watch", "summary", "flip_condition"}` | null(기록 없음).
//!   결정은 매매 계획의 방향이고 방향이 없으면 `watch`다.
//! - `"votes"`: `{"bull", "bear", "neutral", "abstain"}` — 기권은 중립과 따로 센다(승인 카드의 투표 수와 같은 셈).
//! - 칸이 생기기 전 매매는 빈 목록 · null · 0이다. 빈 칸을 추정해 채우지 않는다(E53).
//! - (작업 2026-12-11-basis-card-text) 화면이 그대로 그릴 글을 서버가 더한다: 담당 줄의 `direction_text` ·
//!   `confidence_text` · `confidence_level` · `horizon_text` · `reason_text`, 팀장 칸의 `decision_text`,
//!   `votes_text`("강세 n · 약세 n · 중립 n · 기권 n") · `sources_text`(겹친 이름은 한 번, " · "로 이음, 없으면 "없음").
//!   칸의 형은 화면 형 파일(결정 42)로 나간다.

use pi_agent::Role;
use pi_store::{Conviction, RoleOpinion, Stance, Trade, TradeOpinions, TradeSide};
use serde::Serialize;
use serde_json::{Map, Value};
use ts_rs::TS;

use super::build::role_name;

/// 빈 칸의 글.
const NONE: &str = "없음";
/// 기권의 글.
const ABSTAIN: &str = "기권";

/// 담당 의견의 방향(서버 글자).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(rename = "Direction")]
pub(crate) enum DirectionWord {
    Bull,
    Bear,
    Neutral,
}

/// 담당 의견의 확신도(서버 글자, 3등급).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(rename = "Confidence")]
pub(crate) enum ConfidenceWord {
    Low,
    Mid,
    High,
}

/// 팀장 결정(서버 글자).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(rename = "Decision")]
pub(crate) enum DecisionWord {
    Buy,
    Sell,
    Watch,
}

/// 근거 카드의 담당 한 줄.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub(crate) struct OpinionLine {
    /// 담당 id.
    pub(crate) agent: String,
    /// 담당 이름(모르는 담당이면 id).
    pub(crate) name: String,
    /// 담당 점수, 없으면 null.
    pub(crate) score: Option<i32>,
    /// 방향, 기권이면 null.
    pub(crate) direction: Option<DirectionWord>,
    /// 확신도, 기권이면 null.
    pub(crate) confidence: Option<ConfidenceWord>,
    /// 한 줄 이유(가린 글).
    pub(crate) reason: String,
    /// 보는 기간(거래일 수), 모르면 null.
    pub(crate) horizon_days: Option<u32>,
    /// 기권했는가.
    pub(crate) abstained: bool,
    /// "강세" · "약세" · "중립" · "기권".
    pub(crate) direction_text: String,
    /// "높음" · "보통" · "낮음", 기권이거나 없으면 "없음".
    pub(crate) confidence_text: String,
    /// 확신도 막대 칸 수(0~3).
    pub(crate) confidence_level: u8,
    /// "보는 기간 20거래일", 없으면 "보는 기간 없음".
    pub(crate) horizon_text: String,
    /// 한 줄 이유 글, 비었으면 "없음".
    pub(crate) reason_text: String,
}

/// 근거 카드의 팀장 칸.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub(crate) struct LeaderLine {
    /// 매매 계획의 방향, 없으면 지켜보기.
    pub(crate) decision: DecisionWord,
    /// "사기" · "팔기" · "지켜보기".
    pub(crate) decision_text: String,
    /// 팀장 요약(가린 글).
    pub(crate) summary: String,
    /// 뒤집힐 조건(가린 글).
    pub(crate) flip_condition: String,
}

/// 강세 · 약세 · 중립 · 기권 수(기권은 중립과 따로 센다).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, TS)]
pub(crate) struct VoteCount {
    pub(crate) bull: u32,
    pub(crate) bear: u32,
    pub(crate) neutral: u32,
    pub(crate) abstain: u32,
}

/// 근거 카드에 더하는 칸 전부.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub(crate) struct BasisCardFields {
    /// 담당 줄(팀 차례).
    pub(crate) opinions: Vec<OpinionLine>,
    /// 팀장 칸, 기록이 없으면 null.
    pub(crate) leader: Option<LeaderLine>,
    /// 찬반 수.
    pub(crate) votes: VoteCount,
    /// "강세 n · 약세 n · 중립 n · 기권 n".
    pub(crate) votes_text: String,
    /// 자료 이름을 " · "로 이은 글(겹친 이름은 한 번), 없으면 "없음".
    pub(crate) sources_text: String,
}

/// 근거 카드에 더하는 칸(`opinions` · `leader` · `votes` · 글 칸). 글은 `hide`로 가린 뒤 싣는다.
pub(crate) fn card_fields(
    trade: &Trade,
    side: Option<TradeSide>,
    record: &TradeOpinions,
    hide: &dyn Fn(&str) -> String,
) -> Map<String, Value> {
    let fields = basis_card(trade, side, record, hide);
    match serde_json::to_value(fields) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// 근거 카드 칸을 만든다.
pub(crate) fn basis_card(
    trade: &Trade,
    side: Option<TradeSide>,
    record: &TradeOpinions,
    hide: &dyn Fn(&str) -> String,
) -> BasisCardFields {
    let mut sorted: Vec<&RoleOpinion> = record.opinions.iter().collect();
    sorted.sort_by_key(|o| team_order(&o.role));
    let opinions = sorted
        .into_iter()
        .map(|o| opinion_line(trade, o, hide))
        .collect();
    let leader = record.summary.as_ref().map(|s| {
        let decision = decision_word(side);
        LeaderLine {
            decision,
            decision_text: decision_text(decision).to_string(),
            summary: hide(&s.summary),
            flip_condition: hide(&s.reversal),
        }
    });
    let votes = votes(&record.opinions);
    let names: Vec<String> = trade.sources.iter().map(|s| hide(&s.name)).collect();
    BasisCardFields {
        opinions,
        leader,
        votes,
        votes_text: votes_text(&votes),
        sources_text: sources_text(&names),
    }
}

/// 찬반 수 글: "강세 n · 약세 n · 중립 n · 기권 n"(승인 카드의 투표 줄과 같은 말).
pub(crate) fn votes_text(votes: &VoteCount) -> String {
    format!(
        "강세 {} · 약세 {} · 중립 {} · 기권 {}",
        votes.bull, votes.bear, votes.neutral, votes.abstain
    )
}

/// 자료 이름 글: 앞뒤 공백을 떼고 빈 이름은 빼며, 겹친 이름은 처음 것만 " · "로 잇는다. 없으면 "없음".
fn sources_text(names: &[String]) -> String {
    let mut seen: Vec<&str> = Vec::new();
    for name in names.iter().map(|n| n.trim()).filter(|n| !n.is_empty()) {
        if !seen.contains(&name) {
            seen.push(name);
        }
    }
    if seen.is_empty() {
        NONE.to_string()
    } else {
        seen.join(" · ")
    }
}

/// 담당의 팀 차례. 모르는 담당은 뒤로(정렬이 안정적이라 받은 차례가 남는다).
fn team_order(role: &str) -> usize {
    Role::from_id(role)
        .and_then(|role| Role::ALL.iter().position(|r| *r == role))
        .unwrap_or(usize::MAX)
}

fn opinion_line(trade: &Trade, o: &RoleOpinion, hide: &dyn Fn(&str) -> String) -> OpinionLine {
    let name = Role::from_id(&o.role).map_or_else(|| o.role.clone(), |r| role_name(r).to_string());
    let score = trade
        .scores
        .iter()
        .find(|s| s.role == o.role)
        .map(|s| s.score);
    let (direction, confidence) = if o.abstained {
        (None, None)
    } else {
        (o.stance.map(stance_word), o.conviction.map(conviction_word))
    };
    let reason = hide(&o.reason);
    let reason_text = if reason.trim().is_empty() {
        NONE.to_string()
    } else {
        reason.trim().to_string()
    };
    // 방향이 없으면 기권으로 보인다(화면과 같은 셈). 그때는 확신도 글도 없다.
    let shown = direction.and(confidence);
    let horizon = o
        .horizon_days
        .filter(|days| *days > 0)
        .map_or_else(|| NONE.to_string(), |days| format!("{days}거래일"));
    OpinionLine {
        agent: o.role.clone(),
        name,
        score,
        direction,
        confidence,
        reason,
        horizon_days: o.horizon_days,
        abstained: o.abstained,
        direction_text: direction.map_or(ABSTAIN, direction_text).to_string(),
        confidence_text: shown.map_or(NONE, confidence_text).to_string(),
        confidence_level: shown.map_or(0, confidence_level),
        horizon_text: format!("보는 기간 {horizon}"),
        reason_text,
    }
}

fn stance_word(stance: Stance) -> DirectionWord {
    match stance {
        Stance::Bullish => DirectionWord::Bull,
        Stance::Bearish => DirectionWord::Bear,
        Stance::Neutral => DirectionWord::Neutral,
    }
}

fn conviction_word(conviction: Conviction) -> ConfidenceWord {
    match conviction {
        Conviction::Low => ConfidenceWord::Low,
        Conviction::Medium => ConfidenceWord::Mid,
        Conviction::High => ConfidenceWord::High,
    }
}

fn decision_word(side: Option<TradeSide>) -> DecisionWord {
    match side {
        Some(TradeSide::Buy) => DecisionWord::Buy,
        Some(TradeSide::Sell) => DecisionWord::Sell,
        None => DecisionWord::Watch,
    }
}

fn direction_text(word: DirectionWord) -> &'static str {
    match word {
        DirectionWord::Bull => "강세",
        DirectionWord::Bear => "약세",
        DirectionWord::Neutral => "중립",
    }
}

fn confidence_text(word: ConfidenceWord) -> &'static str {
    match word {
        ConfidenceWord::Low => "낮음",
        ConfidenceWord::Mid => "보통",
        ConfidenceWord::High => "높음",
    }
}

fn confidence_level(word: ConfidenceWord) -> u8 {
    match word {
        ConfidenceWord::Low => 1,
        ConfidenceWord::Mid => 2,
        ConfidenceWord::High => 3,
    }
}

fn decision_text(word: DecisionWord) -> &'static str {
    match word {
        DecisionWord::Buy => "사기",
        DecisionWord::Sell => "팔기",
        DecisionWord::Watch => "지켜보기",
    }
}

/// 강세 · 약세 · 중립 · 기권 수. 기권(또는 방향 없음)은 중립과 따로 센다.
pub(crate) fn votes(opinions: &[RoleOpinion]) -> VoteCount {
    let mut count = VoteCount::default();
    for o in opinions {
        match (o.abstained, o.stance) {
            (true, _) | (false, None) => count.abstain += 1,
            (false, Some(Stance::Bullish)) => count.bull += 1,
            (false, Some(Stance::Bearish)) => count.bear += 1,
            (false, Some(Stance::Neutral)) => count.neutral += 1,
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(role: &str, stance: Option<Stance>) -> RoleOpinion {
        RoleOpinion {
            role: role.to_string(),
            stance,
            conviction: stance.map(|_| Conviction::Medium),
            reason: String::new(),
            horizon_days: None,
            abstained: stance.is_none(),
        }
    }

    #[test]
    fn 자료_글은_겹친_이름을_한_번만_잇고_없으면_없음이다() {
        let names = ["시세", " 공시 ", "시세", ""].map(String::from);
        assert_eq!(sources_text(&names), "시세 · 공시");
        assert_eq!(sources_text(&[]), "없음");
    }

    #[test]
    fn 모르는_담당은_팀_차례_뒤에_남는다() {
        assert!(team_order("scout") < team_order("leader"));
        assert_eq!(team_order("누구"), usize::MAX);
    }

    #[test]
    fn 기권은_중립과_따로_센다() {
        let list = [
            line("scout", None),
            line("risk", Some(Stance::Neutral)),
            line("strategy", Some(Stance::Bullish)),
        ];
        let count = votes(&list);
        assert_eq!(
            count,
            VoteCount {
                bull: 1,
                bear: 0,
                neutral: 1,
                abstain: 1
            }
        );
        assert_eq!(votes_text(&count), "강세 1 · 약세 0 · 중립 1 · 기권 1");
        assert_eq!(decision_word(None), DecisionWord::Watch);
    }
}
