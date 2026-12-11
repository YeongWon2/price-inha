//! 폰 경로(세션이 있어야 열린다): 푸시 공개키 · 구독 · 알림 목록 · 승인 카드 · 승인/거절 · 하루 정리.
//! 히스토리 화면의 경로(29차)도 같은 상태로 함께 끼운다([`super::history_http`]).
//! (90차 · 결정 42) 푸시 키 · 알림 · 승인 카드 · 승인 결과 응답의 모양은 아래 구조체가 정하고, 화면 형 파일
//! (`web/src/api/types.gen.ts`)도 여기서 만든다.

use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, RawQuery, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use pi_notify::NewSubscription;
use pi_store::Store;
use serde::Serialize;
use serde_json::{Value, json};
use ts_rs::TS;
use url::{Host, Url};

use super::linked::Linked;
use super::office_http::reply;
use super::summary::{daily_summary, parse_date};
use super::{
    APPROVAL_DECIDE_PATH, APPROVAL_PATH, DAILY_SUMMARY_PATH, NOTICES_PATH, PUSH_KEY_PATH,
    PUSH_SUBSCRIBE_PATH, SUBSCRIBE_REFUSED,
};
use crate::trading::{ApprovalExtras, approval_status_word};
use crate::{Crew, Trading};

/// 푸시 공개키 응답.
#[derive(Debug, Serialize, TS)]
pub(crate) struct PushKey {
    /// VAPID 공개키.
    pub(crate) key: String,
}

/// 알림 목록의 한 줄.
#[derive(Debug, Serialize, TS)]
pub(crate) struct NoticeLine {
    /// 알림 차례 번호(`after=`에 넘긴다).
    #[ts(type = "number")]
    pub(crate) seq: u64,
    /// 알림 종류 이름.
    pub(crate) kind: String,
    pub(crate) title: String,
    pub(crate) body: String,
    /// 만든 시각(밀리초). 모르면 없음.
    #[ts(type = "number | null")]
    pub(crate) at: Option<i64>,
    /// 누르면 열 주소.
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) link: Option<String>,
}

/// 승인 카드(`GET /api/approvals/{id}`). 투표 수 · 한도 기록이 있는 요청이면 그 칸과 글이 더해진다.
#[derive(Debug, Serialize, TS)]
pub(crate) struct ApprovalCard {
    pub(crate) number: String,
    /// 요청 사유(비밀 값은 가린 글).
    pub(crate) summary: String,
    /// 승인 지문(보낼 때 그대로 돌려준다).
    pub(crate) fingerprint: String,
    /// 확인 칸에 보일 짧은 코드(지문 앞 6자).
    pub(crate) short_code: String,
    /// 상태 이름.
    pub(crate) status: String,
    #[serde(flatten)]
    pub(crate) extras: ApprovalExtras,
}

/// 승인 · 거절 결과.
#[derive(Debug, Serialize, TS)]
pub(crate) struct DecideReply {
    /// `"approved"` · `"rejected"`.
    pub(crate) result: String,
    /// 거절됐으면 그 까닭(승인됐으면 없음).
    pub(crate) reason: Option<String>,
}

fn ok_json(value: &impl Serialize) -> Response {
    match serde_json::to_value(value) {
        Ok(body) => reply(StatusCode::OK, body),
        Err(error) => internal_error(error),
    }
}

/// 폰 경로의 상태.
pub(crate) struct Phone {
    pub(crate) linked: Arc<Linked>,
    pub(crate) trading: Arc<Trading>,
    pub(crate) crew: Option<Arc<Crew>>,
    /// (29차) 히스토리 조회(매매 목록 · 매매 하나 · 승인 요청 기록)를 읽는 저장소.
    pub(crate) store: Store,
}

impl Phone {
    /// 승인 요청 사유를 사람에게 보일 글로: 비밀 값을 가린다. 승인 카드와 승인 기록이 함께 쓴다.
    pub(crate) fn shown_reason(&self, reason: &str) -> String {
        self.linked.secrets.redact(reason)
    }
}

pub(super) fn refuse(status: StatusCode, error: &str) -> Response {
    reply(status, json!({ "error": error }))
}

pub(super) fn internal_error(error: impl std::fmt::Display) -> Response {
    tracing::warn!(%error, "폰 요청을 처리하지 못했습니다");
    refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal")
}

fn inside_v4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || (a == 100 && (64..128).contains(&b))
}

fn inside_v6(ip: Ipv6Addr) -> bool {
    let first = ip.segments()[0];
    ip.is_loopback()
        || ip.is_unspecified()
        || (first & 0xfe00) == 0xfc00
        || (first & 0xffc0) == 0xfe80
        || ip.to_ipv4_mapped().is_some_and(inside_v4)
}

/// 구독 주소의 이름이 내부망인가(해석 전 글자로 본다).
fn inside(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            name == "localhost"
                || [".localhost", ".local", ".internal"]
                    .iter()
                    .any(|end| name.ends_with(end))
        }
        Some(Host::Ipv4(ip)) => inside_v4(ip),
        Some(Host::Ipv6(ip)) => inside_v6(ip),
        None => true,
    }
}

async fn push_key(State(phone): State<Arc<Phone>>) -> Response {
    ok_json(&PushKey {
        key: phone.linked.notifier.vapid_public_key(),
    })
}

async fn subscribe(State(phone): State<Arc<Phone>>, body: Bytes) -> Response {
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let text = |name: &str| body[name].as_str().unwrap_or_default().to_string();
    let endpoint = text("endpoint");
    let Ok(url) = Url::parse(&endpoint) else {
        return refuse(StatusCode::BAD_REQUEST, "invalid_input");
    };
    if url.scheme() != "https" {
        return refuse(StatusCode::BAD_REQUEST, "invalid_input");
    }
    if inside(&url) {
        return refuse(StatusCode::BAD_REQUEST, SUBSCRIBE_REFUSED);
    }
    let new = NewSubscription {
        endpoint,
        p256dh: text("p256dh"),
        auth: text("auth"),
        device: text("device").chars().take(60).collect(),
    };
    match phone.linked.notifier.subscribe(new) {
        Ok(_) => {
            // 구독이 없어 못 보낸 미룬 알림을 이 구독으로 보낸다.
            let linked = Arc::clone(&phone.linked);
            tokio::spawn(async move { linked.release_held().await });
            StatusCode::NO_CONTENT.into_response()
        }
        Err(_) => refuse(StatusCode::BAD_REQUEST, "invalid_input"),
    }
}

/// `after=` · `max=` 를 읽는다.
fn query_number(query: Option<&str>, name: &str) -> Option<u64> {
    query?
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == name)
        .and_then(|(_, value)| value.parse().ok())
}

async fn notices(State(phone): State<Arc<Phone>>, RawQuery(query): RawQuery) -> Response {
    let after = query_number(query.as_deref(), "after").unwrap_or(0);
    let max = query_number(query.as_deref(), "max")
        .unwrap_or(50)
        .clamp(1, 200);
    let max = usize::try_from(max).unwrap_or(50);
    match phone.linked.notifier.notices_after(after, max) {
        Ok(list) => {
            let items: Vec<NoticeLine> = list
                .iter()
                .map(|n| NoticeLine {
                    seq: n.seq,
                    kind: n.kind.name().to_string(),
                    title: n.title.clone(),
                    body: n.body.clone(),
                    at: n.at.map(|at| at.0),
                    link: n.link.clone(),
                })
                .collect();
            ok_json(&items)
        }
        Err(error) => internal_error(error),
    }
}

async fn approval(State(phone): State<Arc<Phone>>, Path(id): Path<String>) -> Response {
    match phone.trading.approval_view(&id) {
        // (50차 · C24) 요청의 summary에 든 투표 수 · 한도 기록과 그 글을 더한다(지문은 그대로).
        Ok(Some(view)) => ok_json(&ApprovalCard {
            extras: phone.trading.extras_or_empty(view.number.as_str()),
            number: view.number.as_str().to_string(),
            summary: phone.shown_reason(&view.reason),
            fingerprint: view.fingerprint.as_str().to_string(),
            short_code: view.short_code,
            status: approval_status_word(view.status).to_string(),
        }),
        Ok(None) => refuse(StatusCode::NOT_FOUND, "not_found"),
        Err(error) => internal_error(error),
    }
}

async fn decide(
    State(phone): State<Arc<Phone>>,
    Path((id, verb)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    if verb != "approve" && verb != "reject" {
        return refuse(StatusCode::NOT_FOUND, "not_found");
    }
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let shown = body["fingerprint"].as_str().unwrap_or_default();
    match phone.trading.answer(&id, shown, &verb).await {
        Ok(answered) => {
            let result = if answered.approved {
                "approved"
            } else {
                "rejected"
            };
            let status = if verb == "approve" && !answered.approved {
                StatusCode::CONFLICT
            } else {
                StatusCode::OK
            };
            let body = DecideReply {
                result: result.to_string(),
                reason: answered.reason.map(str::to_string),
            };
            match serde_json::to_value(&body) {
                Ok(body) => reply(status, body),
                Err(error) => internal_error(error),
            }
        }
        Err(error) => internal_error(error),
    }
}

/// `?date=YYYY-MM-DD`(29차): 없으면 오늘, 틀린 글자면 400.
async fn summary(State(phone): State<Arc<Phone>>, RawQuery(query): RawQuery) -> Response {
    let mut date = None;
    for (key, value) in url::form_urlencoded::parse(query.unwrap_or_default().as_bytes()) {
        if key == "date" && date.is_none() {
            let Some(parsed) = parse_date(&value) else {
                return refuse(StatusCode::BAD_REQUEST, "invalid_input");
            };
            date = Some(parsed);
        }
    }
    match daily_summary(&phone.linked, &phone.trading, phone.crew.as_ref(), date).await {
        Ok(body) => reply(StatusCode::OK, body),
        Err(error) => internal_error(error),
    }
}

/// `GateBuilder::protected_routes`에 끼운다.
pub(crate) fn routes(phone: Arc<Phone>) -> Router {
    Router::new()
        .route(PUSH_KEY_PATH, get(push_key))
        .route(PUSH_SUBSCRIBE_PATH, post(subscribe))
        .route(NOTICES_PATH, get(notices))
        .route(APPROVAL_PATH, get(approval))
        .route(APPROVAL_DECIDE_PATH, post(decide))
        .route(DAILY_SUMMARY_PATH, get(summary))
        .merge(super::history_http::routes())
        .merge(super::memo_http::routes())
        .with_state(phone)
}
