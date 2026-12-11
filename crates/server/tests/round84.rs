//! server 84차(작업 2026-12-11-templates-types, 1-1 ~ 1-8): 템플릿 읽기(`GET /api/templates/current`)에
//! 칸마다 이 화면에서 값을 보낼 수 있는지(`adjustable`), 템플릿마다 실전 운용 시작(`can_promote`) ·
//! 멈추기(`can_stop`)를 서버가 정해 싣고, 화면 형 파일(`web/src/api/types.gen.ts`)은 서버 구조체에서 만든다.
//! 실제 AI · 증권사를 부르지 않는다(아무도 듣지 않는 로컬 주소 · 시연 모드).

#[path = "round29/common.rs"]
pub mod common;

use pi_store::{NewTemplate, TemplateId, TemplateState};
use pi_template::{Style, Template};
use price_inha::{TEMPLATES_VIEW_PATH, web_types};
use serde_json::{Value, json};

use crate::common::{Bench, entry, get, now_ms, post, stop_path};

/// 화면 형 파일(저장소 안 자리).
const TYPES_FILE: &str = "web/src/api/types.gen.ts";

/// 이 값이 `1`이면 화면 형 파일을 다시 쓴다.
const WRITE_ENV: &str = "PI_WRITE_WEB_TYPES";

/// 값 맞추기 경로가 받는 위험 한도 일곱 칸.
const RISK_KEYS: [&str; 7] = [
    "risk_per_trade_pct",
    "daily_loss_limit_pct",
    "max_drawdown_pct",
    "symbol_weight_pct",
    "sector_weight_pct",
    "min_cash_pct",
    "auto_order_limit_pct",
];

async fn view(bench: &Bench) -> Value {
    let reply = get(bench.addr(), TEMPLATES_VIEW_PATH, None).await;
    assert_eq!(reply.status, 200, "읽기: {}", reply.text);
    reply.body
}

/// 그 템플릿의 칸 목록.
fn fields(template: &Value) -> Vec<Value> {
    template["fields"].as_array().expect("칸 목록").clone()
}

/// 승인 요청 없이 승격대기로만 둔 스윙 템플릿.
fn pending_without_approval(bench: &Bench) -> TemplateId {
    let store = bench.store();
    let value: Value = serde_json::from_str(&Template::new(Style::Swing).to_json()).unwrap();
    let saved = store
        .create_template(NewTemplate {
            value,
            at: now_ms(),
        })
        .unwrap();
    let pending = store
        .submit_template_for_promotion(saved.id, &json!({ "passed": true }), now_ms())
        .unwrap();
    assert_eq!(pending.state, TemplateState::PromotionPending);
    pending.id
}

/// 멈춤 템플릿: 실전중을 만든 뒤 멈추기 경로로 멈춘다.
async fn stopped_template(bench: &Bench) -> TemplateId {
    let id = bench.live_template().await;
    let reply = post(bench.addr(), &stop_path(id), &json!({}), None).await;
    assert_eq!(reply.status, 200, "멈추기: {}", reply.text);
    assert_eq!(bench.state_of(id), TemplateState::Stopped);
    id
}

// 검증: 1-1
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 칸마다_이_화면에서_값을_보낼_수_있는지가_실린다() {
    let bench = Bench::start().await;
    let id = bench.choose("swing").await;
    let template = entry(&view(&bench).await, id);
    let fields = fields(&template);
    assert_eq!(fields.len(), 26, "{template}");
    for field in &fields {
        assert!(
            field["adjustable"].is_boolean(),
            "칸마다 참 · 거짓이 실린다: {field}"
        );
    }
    bench.close().await;
}

// 검증: 1-2
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 위험_한도_일곱_칸은_값을_보낼_수_있는_칸으로_실린다() {
    let bench = Bench::start().await;
    let id = bench.choose("swing").await;
    let template = entry(&view(&bench).await, id);
    for key in RISK_KEYS {
        let field = fields(&template)
            .into_iter()
            .find(|field| field["key"] == json!(key))
            .unwrap_or_else(|| panic!("칸 {key}: {template}"));
        assert_eq!(field["adjustable"], json!(true), "{field}");
    }
    bench.close().await;
}

// 검증: 1-3
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 그_밖의_칸은_보기만_하는_칸으로_실린다() {
    let bench = Bench::start().await;
    let id = bench.choose("swing").await;
    let template = entry(&view(&bench).await, id);
    let others: Vec<Value> = fields(&template)
        .into_iter()
        .filter(|field| !RISK_KEYS.iter().any(|key| field["key"] == json!(key)))
        .collect();
    assert_eq!(others.len(), 19, "{template}");
    for field in &others {
        assert_eq!(field["adjustable"], json!(false), "{field}");
    }
    bench.close().await;
}

// 검증: 1-4
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 승격대기이고_승인_번호가_있으면_실전_운용을_시작할_수_있다고_실린다() {
    let bench = Bench::start().await;
    let (id, number, _) = bench.pending_template();
    let template = entry(&view(&bench).await, id);
    assert_eq!(template["approval"], json!(number), "{template}");
    assert_eq!(template["can_promote"], json!(true), "{template}");
    bench.close().await;
}

// 검증: 1-5
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 승격대기가_아니거나_승인_번호가_없으면_실전_운용을_시작할_수_없다고_실린다() {
    let bench = Bench::start().await;
    let simulating = bench.choose("swing").await;
    let bare_pending = pending_without_approval(&bench);
    let live = bench.live_template().await;
    let body = view(&bench).await;
    for id in [simulating, bare_pending, live] {
        let template = entry(&body, id);
        assert_eq!(template["can_promote"], json!(false), "{template}");
    }
    bench.close().await;
}

// 검증: 1-6
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 실전중이면_멈출_수_있다고_실린다() {
    let bench = Bench::start().await;
    let id = bench.live_template().await;
    let template = entry(&view(&bench).await, id);
    assert_eq!(template["state"], json!("live"), "{template}");
    assert_eq!(template["can_stop"], json!(true), "{template}");
    bench.close().await;
}

// 검증: 1-7
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 실전중이_아니면_멈출_수_없다고_실린다() {
    let bench = Bench::start().await;
    let simulating = bench.choose("swing").await;
    let (pending, _, _) = bench.pending_template();
    let stopped = stopped_template(&bench).await;
    let body = view(&bench).await;
    for id in [simulating, pending, stopped] {
        let template = entry(&body, id);
        assert_eq!(template["can_stop"], json!(false), "{template}");
    }
    bench.close().await;
}

// 검증: 1-8
#[test]
fn 화면_형_파일은_템플릿_응답_형에서_만든_것과_같다() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(TYPES_FILE);
    let made = web_types();
    for name in [
        "TemplatesReply",
        "TemplateEntry",
        "TemplateField",
        "TemplateRevision",
        "TemplateChange",
        "PromotionLine",
        "TemplateState",
        "StyleName",
        "CriterionName",
    ] {
        assert!(
            made.contains(&format!("export type {name} ")),
            "{name} 형이 있어야 한다:\n{made}"
        );
    }
    assert!(made.contains("adjustable: boolean"), "{made}");
    assert!(made.contains("can_promote: boolean"), "{made}");
    assert!(made.contains("can_stop: boolean"), "{made}");
    if std::env::var(WRITE_ENV).as_deref() == Ok("1") {
        std::fs::write(&path, &made).expect("화면 형 파일을 써야 한다");
    }
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        committed == made,
        "{TYPES_FILE} 이 서버 응답 형과 다르다 — 다시 만들기: {WRITE_ENV}=1 cargo test -p price-inha --test round84 화면_형"
    );
}
