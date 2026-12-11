//! server 87차(작업 2026-12-11-template-save-types, 1-1 ~ 1-5): 템플릿 값 저장(`POST /api/templates/adjust`)이
//! 거절되면 까닭 글자(`error`)와 함께 화면에 보일 안내 글(`message`)을 서버가 늘 싣고, 값 저장 응답의 형은 화면 형
//! 파일(`web/src/api/types.gen.ts`)에서 서버 구조체로 만든다. 실제 AI · 증권사를 부르지 않는다(시연 모드).

#[path = "round29/common.rs"]
pub mod common;

use price_inha::{TEMPLATE_ADJUST_PATH, TEMPLATE_OVER_CAP, web_types};
use serde_json::json;

use crate::common::{Bench, Reply, post};

/// 화면 형 파일(저장소 안 자리).
const TYPES_FILE: &str = "web/src/api/types.gen.ts";

/// 이 값이 `1`이면 화면 형 파일을 다시 쓴다.
const WRITE_ENV: &str = "PI_WRITE_WEB_TYPES";

/// 거절 응답: 상태 번호, 까닭 글자와 안내 글.
fn assert_refused(reply: &Reply, status: u16, error: &str, message: &str) {
    assert_eq!(reply.status, status, "{}", reply.text);
    assert_eq!(reply.body["error"], json!(error), "{}", reply.text);
    assert_eq!(reply.body["message"], json!(message), "{}", reply.text);
}

// 검증: 1-1
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 값을_읽을_수_없거나_모르는_칸이면_값_저장은_읽을_수_없다는_안내와_거절된다() {
    let bench = Bench::start().await;
    let id = bench.choose("swing").await;
    let unknown = json!({ "id": id.0, "changes": { "nope": "1" } });
    let reply = post(bench.addr(), TEMPLATE_ADJUST_PATH, &unknown, None).await;
    assert_refused(
        &reply,
        400,
        "invalid_input",
        "값을 읽을 수 없어 저장하지 않았어요. 수를 넣어 주세요.",
    );
    let unreadable = json!({ "id": id.0, "changes": { "risk_per_trade_pct": "한 개" } });
    let reply = post(bench.addr(), TEMPLATE_ADJUST_PATH, &unreadable, None).await;
    assert_refused(
        &reply,
        400,
        "invalid_input",
        "값을 읽을 수 없어 저장하지 않았어요. 수를 넣어 주세요.",
    );
    bench.close().await;
}

// 검증: 1-2
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 그_번호의_템플릿이_없으면_값_저장은_찾지_못했다는_안내와_거절된다() {
    let bench = Bench::start().await;
    let body = json!({ "id": 9_999, "changes": { "risk_per_trade_pct": "0.5" } });
    let reply = post(bench.addr(), TEMPLATE_ADJUST_PATH, &body, None).await;
    assert_refused(
        &reply,
        404,
        "not_found",
        "템플릿을 찾지 못해 저장하지 않았어요.",
    );
    bench.close().await;
}

// 검증: 1-3
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 잠긴_템플릿이면_값_저장은_승인을_거쳐야_한다는_안내와_거절된다() {
    let bench = Bench::start().await;
    let (id, _, _) = bench.pending_template();
    let body = json!({ "id": id.0, "changes": { "risk_per_trade_pct": "0.5" } });
    let reply = post(bench.addr(), TEMPLATE_ADJUST_PATH, &body, None).await;
    assert_refused(
        &reply,
        409,
        "locked",
        "실전중에는 위험을 키우는 변경만 승인을 거쳐 바꿀 수 있어요. 이 변경은 저장하지 않았어요.",
    );
    bench.close().await;
}

// 검증: 1-4
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 상한을_넘으면_값_저장은_어긴_칸과_상한_안으로_맞추라는_안내와_거절된다() {
    let bench = Bench::start().await;
    let id = bench.choose("swing").await;
    let body = json!({ "id": id.0, "changes": { "risk_per_trade_pct": "99" } });
    let reply = post(bench.addr(), TEMPLATE_ADJUST_PATH, &body, None).await;
    assert_refused(
        &reply,
        400,
        TEMPLATE_OVER_CAP,
        "상한을 넘거나 허용 범위를 벗어난 값이 있어 저장하지 않았어요. 표시된 칸의 상한 안으로 맞춰 주세요.",
    );
    assert_eq!(
        reply.body["fields"],
        json!(["risk_per_trade_pct"]),
        "{}",
        reply.text
    );
    bench.close().await;
}

// 검증: 1-5
#[test]
fn 화면_형_파일은_템플릿_값_저장_응답_형에서_만든_것과_같다() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(TYPES_FILE);
    let made = web_types();
    for name in [
        "TemplateSaved",
        "TemplateNeedsApproval",
        "TemplateSaveRefusal",
        "TemplateSaveRefusalCode",
    ] {
        assert!(
            made.contains(&format!("export type {name} ")),
            "{name} 형이 있어야 한다:\n{made}"
        );
    }
    assert!(made.contains("\"over_cap\""), "{made}");
    if std::env::var(WRITE_ENV).as_deref() == Ok("1") {
        std::fs::write(&path, &made).expect("화면 형 파일을 써야 한다");
    }
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        committed == made,
        "{TYPES_FILE} 이 서버 응답 형과 다르다 — 다시 만들기: {WRITE_ENV}=1 cargo test -p price-inha --test round87 화면_형"
    );
}
