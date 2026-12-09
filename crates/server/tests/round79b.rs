//! 원격 이름을 주지 않으면 지금처럼(작업 2026-12-09-remote-access 1번 server, 동작 잠금):
//! 바깥 이름의 Host는 403이다. 서버는 루프백 빈 포트에 시연 모드로 띄운다(실제 증권사 · AI 주소 없음).

use std::time::Duration;

use price_inha::{App, Launch, Settings, TradingWiring, Wiring};

const STEP: Duration = Duration::from_secs(15);

// 검증: 1-4
#[tokio::test]
async fn 원격_이름이_없으면_바깥_이름의_host는_403이다() {
    let home = tempfile::tempdir().unwrap();
    let list: Vec<String> = [
        "--home",
        home.path().to_str().unwrap(),
        "--port",
        "0",
        "--demo",
    ]
    .iter()
    .map(|arg| (*arg).to_string())
    .collect();
    let settings = Settings::parse(&list, &|_| None, None).unwrap();
    let wiring = Wiring {
        cli_locations: Vec::new(),
        ..Wiring::default()
    };
    let launch = Launch {
        trading: TradingWiring::default(),
        team: None,
        secrets: None,
    };
    let app = tokio::time::timeout(STEP, App::launch(settings, wiring, launch))
        .await
        .unwrap()
        .unwrap();
    let status = reqwest::Client::new()
        .get(format!("http://127.0.0.1:{}/", app.local_addr().port()))
        .header("Host", "mini.example.ts.net")
        .send()
        .await
        .unwrap()
        .status()
        .as_u16();
    tokio::time::timeout(STEP, app.shutdown())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(status, 403, "원격 이름이 없으면 바깥 이름은 거부해야 한다");
}
