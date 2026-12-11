//! (91차 · 결정 42) 사무실 화면이 받는 응답의 모양: 접속 스냅샷([`OfficeSnapshot`]) · 말하기 응답([`ChatReply`],
//! 화면 이름 `ChatResponse`) · 기다리는 승인 줄([`OfficePendingApproval`]) · 승인 알림([`OfficeApproval`]).
//! 화면 형 파일(`web/src/api/types.gen.ts`)도 여기서 만든다. 칸 이름 · 값은 옛 응답 그대로다.
//! 팀 대화(`talk`) · 논의 진행(`progress`)은 모양이 넓어 화면 형은 `unknown`이다.

use pi_office::{ChatResponse, Room};
use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;

use crate::trading::ApprovalExtras;

/// 응답 객체(`office.chat` 이벤트 · 말하기 응답 · 스냅샷의 기다리는 응답이 같은 모양).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ChatResponse")]
pub(crate) struct ChatReply {
    /// 서버가 붙인 응답 번호.
    pub(crate) request_id: String,
    /// 화면이 만든 사용자 글 번호.
    pub(crate) source_message_id: String,
    /// 답하는 담당 id.
    pub(crate) agent: String,
    /// `"team"` · `"direct"`.
    pub(crate) room: String,
    /// 단계(`queued` · `thinking` · `complete` · `failed` 등).
    pub(crate) status: String,
    /// 답 본문(끝나기 전에는 빈 글).
    pub(crate) content: String,
    /// 마지막으로 바뀐 시각(밀리초).
    #[ts(type = "number")]
    pub(crate) updated_at: i64,
    /// 실패 까닭(실패했을 때만).
    pub(crate) error: Option<String>,
}

impl From<&ChatResponse> for ChatReply {
    fn from(response: &ChatResponse) -> Self {
        let room = match response.room {
            Room::Team => "team",
            Room::Direct => "direct",
        };
        Self {
            request_id: response.request_id.clone(),
            source_message_id: response.source_message_id.clone(),
            agent: response.agent.id().to_string(),
            room: room.to_string(),
            status: response.status.as_str().to_string(),
            content: response.content.clone(),
            updated_at: response.updated_at.0,
            error: response.error.clone(),
        }
    }
}

/// 스냅샷의 담당 줄.
#[derive(Debug, Clone, Serialize, TS)]
pub(crate) struct OfficeAgentLine {
    pub(crate) agent: String,
    /// 자리 이름(`bed` · `desk` · `meeting`).
    pub(crate) place: String,
    /// 일 이름(`idle` · `queued` · `thinking` · `failed`).
    pub(crate) work: String,
    /// (33차 4번) 부르기 단계.
    pub(crate) phase: String,
    /// 부른 까닭(부르지 않았으면 없음).
    pub(crate) reason: Option<String>,
}

/// 스냅샷의 기다리는 승인 줄(34차 1번, C27): 정확히 다섯 칸. 전체 지문은 싣지 않는다.
#[derive(Debug, Clone, Serialize, TS)]
pub(crate) struct OfficePendingApproval {
    /// ✋를 띄울 담당 id.
    pub(crate) agent: String,
    pub(crate) number: String,
    /// 요청을 만든 시각(밀리초).
    #[ts(type = "number")]
    pub(crate) created_at: i64,
    /// 비밀 값을 가린 요약.
    pub(crate) summary: String,
    /// 지문 앞 6자.
    pub(crate) short_code: String,
}

/// 접속 스냅샷(`GET /api/office`).
#[derive(Debug, Serialize, TS)]
pub(crate) struct OfficeSnapshot {
    pub(crate) agents: Vec<OfficeAgentLine>,
    /// 끝나지 않은 응답들.
    pub(crate) pending: Vec<ChatReply>,
    /// 스냅샷 직전의 마지막 이벤트 번호(그 뒤는 `/ws?last_seq=`로 받는다).
    #[ts(type = "number")]
    pub(crate) last_seq: u64,
    /// (22차 1번) 최근 팀 대화(`last_seq`까지, 번호가 붙은 줄).
    #[ts(type = "Array<unknown>")]
    pub(crate) talk: Vec<Value>,
    /// (34차 1번) 아직 기다리는 승인 요청(오래된 것부터).
    pub(crate) pending_approvals: Vec<OfficePendingApproval>,
    /// (51차, C21) 지금 도는 논의의 진행 단계(없으면 null).
    #[ts(type = "unknown")]
    pub(crate) progress: Value,
}

/// 사무실 승인 알림(`office.approval` 이벤트). 투표 수 · 한도 기록이 있는 요청이면 그 칸과 글이 더해진다.
#[derive(Debug, Serialize, TS)]
pub(crate) struct OfficeApproval {
    pub(crate) number: String,
    /// 비밀 값을 가린 요약.
    pub(crate) summary: String,
    /// 지문 앞 6자.
    pub(crate) short_code: String,
    /// 상태 이름.
    pub(crate) status: String,
    /// (34차 1번, C27) ✋를 띄울 담당 id.
    pub(crate) agent: String,
    /// `waiting` · `answered` · `expired`.
    pub(crate) state: String,
    #[serde(flatten)]
    pub(crate) extras: ApprovalExtras,
}
