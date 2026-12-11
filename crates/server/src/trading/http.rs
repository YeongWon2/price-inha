//! 주문 길의 경로(세션이 있어야 열린다): 팀 상태 · 다시 시작 · 승인 답하기 · 템플릿 고르기 · 값 맞추기 ·
//! (27차) 템플릿 화면 읽기 · 실전 템플릿 멈추기 · (30차) 모의계좌 읽기.
//! 모양은 [`super`]의 경로 상수 문서에 있다.

use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::http::header::CACHE_CONTROL;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use pi_store::TeamState;
use serde_json::{Value, json};

use super::day::{Restart, TeamActionReply, TeamRefusal, TeamRefusalCode};
use super::templates::{Refusal, TemplateSaveRefusal, TemplateSaveRefusalCode};
use super::view::Stopped;
use super::{
    ACCOUNT_PATH, APPROVAL_ANSWER_PATH, TEAM_PATH, TEAM_RESTART_PATH, TEAM_STOP_PATH,
    TEMPLATE_ADJUST_PATH, TEMPLATE_NOT_LIVE, TEMPLATE_OVER_CAP, TEMPLATE_PATH, TEMPLATE_STOP_PATH,
    TEMPLATES_VIEW_PATH, Trading,
};
use crate::TradingError;

/// `GateBuilder::protected_routes`에 끼운다.
pub(crate) fn routes(trading: Arc<Trading>) -> Router {
    Router::new()
        .route(TEAM_PATH, get(team))
        .route(TEAM_RESTART_PATH, post(restart))
        .route(TEAM_STOP_PATH, post(owner_stop))
        .route(APPROVAL_ANSWER_PATH, post(answer))
        .route(TEMPLATE_PATH, post(choose))
        .route(TEMPLATE_ADJUST_PATH, post(adjust))
        .route(TEMPLATES_VIEW_PATH, get(templates_view))
        .route(TEMPLATE_STOP_PATH, post(stop_template))
        .route(ACCOUNT_PATH, get(account))
        .with_state(Arc::clone(&trading))
        .merge(super::rules_config_http::routes(trading))
}

/// (30차 1번) 모의계좌 읽기.
async fn account(State(trading): State<Arc<Trading>>) -> Response {
    match trading.account_view().await {
        Ok(view) => reply(StatusCode::OK, view),
        Err(error) => failed(&error),
    }
}

/// JSON 응답. 브라우저나 중간 자리가 간직하지 않게 한다.
fn reply(status: StatusCode, body: impl serde::Serialize) -> Response {
    (status, [(CACHE_CONTROL, "no-store")], axum::Json(body)).into_response()
}

fn failed(error: &TradingError) -> Response {
    tracing::warn!(%error, "주문 길 요청을 처리하지 못했습니다");
    reply(
        StatusCode::INTERNAL_SERVER_ERROR,
        json!({ "error": "internal" }),
    )
}

/// 몸통을 JSON으로 읽는다. 읽을 수 없으면 `Null`.
fn json_of(body: &Bytes) -> Value {
    serde_json::from_slice(body).unwrap_or(Value::Null)
}

async fn team(State(trading): State<Arc<Trading>>) -> Response {
    match trading.view() {
        Ok(view) => reply(StatusCode::OK, view),
        Err(error) => failed(&error),
    }
}

async fn restart(State(trading): State<Arc<Trading>>) -> Response {
    match trading.restart() {
        // 다시 시작해도 쓰는 템플릿이 멈춤이거나 없으면 사는 주문은 나가지 않는다: 까닭을 함께 알린다.
        Ok(Restart::Done(state)) => reply(StatusCode::OK, action_reply(&trading, state)),
        Ok(Restart::KeysRequired) => refused(TeamRefusalCode::KeysRequired),
        Ok(Restart::NotStopped) => refused(TeamRefusalCode::NotStopped),
        Err(error) => failed(&error),
    }
}

/// (40차 1번) 사람이 내리는 전체 정지. 몸통은 없거나 `{}`이고 읽지 않는다(원격 세션도 된다 — 결정 25).
async fn owner_stop(State(trading): State<Arc<Trading>>) -> Response {
    match trading.owner_stop() {
        Ok(Some(state)) => reply(StatusCode::OK, action_reply(&trading, state)),
        Ok(None) => refused(TeamRefusalCode::AlreadyStopped),
        Err(error) => failed(&error),
    }
}

/// 다시 시작 · 전체 정지가 받아들여졌을 때의 몸통: 바뀐 상태와 사는 주문이 나가지 않는 까닭 안내.
fn action_reply(trading: &Trading, state: TeamState) -> TeamActionReply {
    TeamActionReply {
        state: state.into(),
        notice: trading.template_notice().map(str::to_owned),
    }
}

/// 다시 시작 · 전체 정지 거절(409): 까닭 글자와 화면에 보일 안내 글.
fn refused(code: TeamRefusalCode) -> Response {
    reply(StatusCode::CONFLICT, TeamRefusal::from(code))
}

async fn answer(State(trading): State<Arc<Trading>>, body: Bytes) -> Response {
    let body = json_of(&body);
    let text = |name: &str| body[name].as_str().unwrap_or_default().to_string();
    let answered = trading
        .answer(&text("number"), &text("fingerprint"), &text("answer"))
        .await;
    match answered {
        Ok(answered) => {
            let result = if answered.approved {
                "approved"
            } else {
                "rejected"
            };
            reply(
                StatusCode::OK,
                json!({ "result": result, "reason": answered.reason }),
            )
        }
        Err(error) => failed(&error),
    }
}

fn template_reply(outcome: Result<Value, Refusal>) -> Response {
    match outcome {
        Ok(body) => reply(StatusCode::OK, body),
        Err(Refusal::Invalid) => {
            reply(StatusCode::BAD_REQUEST, json!({ "error": "invalid_input" }))
        }
        Err(Refusal::NotFound) => reply(StatusCode::NOT_FOUND, json!({ "error": "not_found" })),
        Err(Refusal::Locked) => reply(StatusCode::CONFLICT, json!({ "error": "locked" })),
        Err(Refusal::OverCap(fields)) => reply(
            StatusCode::BAD_REQUEST,
            json!({ "error": TEMPLATE_OVER_CAP, "fields": fields }),
        ),
        Err(Refusal::Store(error)) => failed(&TradingError::Store(error)),
        Err(Refusal::Failed(error)) => failed(&error),
    }
}

async fn choose(State(trading): State<Arc<Trading>>, body: Bytes) -> Response {
    template_reply(trading.choose_template(&json_of(&body)))
}

/// 값 맞추기(작업 2026-12-11-template-save-types): 거절이면 까닭 글자와 화면에 보일 안내 글을 싣는다.
async fn adjust(State(trading): State<Arc<Trading>>, body: Bytes) -> Response {
    let (status, code, fields) = match trading.adjust_template(&json_of(&body)).await {
        Ok(saved) => return reply(StatusCode::OK, saved),
        Err(Refusal::Invalid) => (
            StatusCode::BAD_REQUEST,
            TemplateSaveRefusalCode::InvalidInput,
            None,
        ),
        Err(Refusal::NotFound) => (
            StatusCode::NOT_FOUND,
            TemplateSaveRefusalCode::NotFound,
            None,
        ),
        Err(Refusal::Locked) => (StatusCode::CONFLICT, TemplateSaveRefusalCode::Locked, None),
        Err(Refusal::OverCap(fields)) => (
            StatusCode::BAD_REQUEST,
            TemplateSaveRefusalCode::OverCap,
            Some(fields),
        ),
        Err(Refusal::Store(error)) => return failed(&TradingError::Store(error)),
        Err(Refusal::Failed(error)) => return failed(&error),
    };
    reply(status, TemplateSaveRefusal::new(code, fields))
}

async fn templates_view(State(trading): State<Arc<Trading>>) -> Response {
    match trading.templates_view().await {
        Ok(view) => reply(StatusCode::OK, view),
        Err(error) => failed(&error),
    }
}

async fn stop_template(State(trading): State<Arc<Trading>>, Path(id): Path<String>) -> Response {
    let Ok(id) = id.parse::<i64>() else {
        return reply(StatusCode::BAD_REQUEST, json!({ "error": "invalid_input" }));
    };
    match trading.stop_live_template(pi_store::TemplateId(id)) {
        Ok(Stopped::Done(id)) => reply(StatusCode::OK, json!({ "id": id.0, "state": "stopped" })),
        Ok(Stopped::NotLive(state)) => reply(
            StatusCode::CONFLICT,
            json!({ "error": TEMPLATE_NOT_LIVE, "state": state }),
        ),
        Ok(Stopped::Missing) => reply(StatusCode::NOT_FOUND, json!({ "error": "not_found" })),
        Err(error) => failed(&error),
    }
}
