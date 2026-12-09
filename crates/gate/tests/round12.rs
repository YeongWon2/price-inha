//! pi-gate 12차 테스트: Tailscale 기기는 접속 키 없이(작업 2026-12-09-tailnet-entry 1-1 ~ 1-6 · 1-9).
//!
//! Tailscale serve 뒤의 요청은 "루프백 상대 + 전달 헤더 + 원격 이름 Host + `Tailscale-User-Login`"으로
//! 흉내 낸다. 원격 이름 · 로그인 이름은 `.test` 이름만 쓴다.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::routing::{get, post};
use pi_gate::{
    ACCESS_ENTER, Gate, GateConfig, GateServer, LAST_SEQ_PARAM, LOCAL_ONLY_STATUS, SESSION_PATH,
    WS_PATH,
};
use pi_store::Store;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderName;

const STEP: Duration = Duration::from_secs(10);
const HOME_PATH: &str = "/";
const PING_PATH: &str = "/api/ping";
const POKE_PATH: &str = "/api/poke";
const LOCAL_PATH: &str = "/api/local-only";
const REMOTE_NAME: &str = "pi-box.tailnet.test";
const REMOTE_ORIGIN: &str = "https://pi-box.tailnet.test";
const LOGIN: &str = "pat@example.test";
const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
/// Tailscale serve 가 붙이는 전달 헤더와 사용자 표시.
const PROXIED: (&str, &str) = ("X-Forwarded-For", "100.64.0.7");
const TAILNET_USER: (&str, &str) = ("Tailscale-User-Login", LOGIN);

struct Harness {
    _dir: TempDir,
    store: Store,
    _server: GateServer,
    addr: SocketAddr,
}

async fn start() -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("gate.sqlite")).unwrap();
    let peer = Arc::new(Mutex::new(LOOPBACK));
    let public = Router::new().route(HOME_PATH, get(|| async { "home" }));
    let protected = Router::new()
        .route(PING_PATH, get(|| async { "pong" }))
        .route(POKE_PATH, post(|| async { "poked" }));
    let local = Router::new().route(LOCAL_PATH, post(|| async { "local" }));
    let config = GateConfig {
        remote_hosts: vec![REMOTE_NAME.to_string()],
        ..GateConfig::local(0)
    };
    let seen = Arc::clone(&peer);
    let builder = Gate::builder(store.clone(), config)
        .public_routes(public)
        .protected_routes(protected)
        .local_routes(local)
        .peer_override(Arc::new(move |actual: SocketAddr| {
            SocketAddr::new(*seen.lock().unwrap(), actual.port())
        }));
    let server = tokio::time::timeout(STEP, builder.build().serve())
        .await
        .expect("서버가 시간 안에 떠야 한다")
        .expect("서버가 떠야 한다");
    let addr = server.local_addr();
    Harness {
        _dir: dir,
        store,
        _server: server,
        addr,
    }
}

/// HTTP/1.1 요청 하나를 날것으로 보내고 상태 코드를 돌려준다.
async fn status(addr: SocketAddr, method: &str, path: &str, headers: &[(&str, &str)]) -> u16 {
    let work = async {
        let mut stream = TcpStream::connect(addr).await.unwrap();
        let mut request = format!("{method} {path} HTTP/1.1\r\n");
        for (name, value) in headers {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        request.push_str("Content-Length: 0\r\nConnection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).await.unwrap();
        String::from_utf8_lossy(&raw).into_owned()
    };
    let text = tokio::time::timeout(STEP, work)
        .await
        .expect("응답이 시간 안에 와야 한다");
    text.lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .expect("상태 줄이 있어야 한다")
}

/// Tailscale 기기의 읽기 요청 헤더.
fn tailnet_read() -> Vec<(&'static str, &'static str)> {
    vec![("Host", REMOTE_NAME), PROXIED, TAILNET_USER]
}

/// Tailscale 기기의 같은 출처 쓰기 요청 헤더.
fn tailnet_change() -> Vec<(&'static str, &'static str)> {
    vec![
        ("Host", REMOTE_NAME),
        ("Origin", REMOTE_ORIGIN),
        PROXIED,
        TAILNET_USER,
    ]
}

// 1-1
#[tokio::test]
async fn tailscale_기기는_키_없이_화면_주소가_열린다() {
    let h = start().await;
    assert_eq!(status(h.addr, "GET", HOME_PATH, &tailnet_read()).await, 200);
}

// 1-2
#[tokio::test]
async fn tailscale_기기는_키_없이_api_읽기가_된다() {
    let h = start().await;
    assert_eq!(status(h.addr, "GET", PING_PATH, &tailnet_read()).await, 200);
}

// 1-3
#[tokio::test]
async fn tailscale_기기는_같은_출처의_api_쓰기도_키_없이_된다() {
    let h = start().await;
    assert_eq!(
        status(h.addr, "POST", POKE_PATH, &tailnet_change()).await,
        200
    );
}

// 1-4
#[tokio::test]
async fn tailscale_기기는_실시간_연결도_키_없이_열린다() {
    let h = start().await;
    let url = format!(
        "ws://127.0.0.1:{}{WS_PATH}?{LAST_SEQ_PARAM}=0",
        h.addr.port()
    );
    let mut request = url.into_client_request().unwrap();
    let headers = request.headers_mut();
    for (name, value) in tailnet_change() {
        let name = HeaderName::from_bytes(name.as_bytes()).unwrap();
        headers.insert(name, value.parse().unwrap());
    }
    let result = tokio::time::timeout(STEP, tokio_tungstenite::connect_async(request))
        .await
        .expect("웹소켓 응답이 시간 안에 와야 한다");
    assert!(
        result.is_ok(),
        "실시간 연결이 열려야 한다: {:?}",
        result.err()
    );
}

// 1-5
#[tokio::test]
async fn tailscale_기기도_그_컴퓨터_전용_기능은_막힌다() {
    let h = start().await;
    assert_eq!(
        status(h.addr, "POST", LOCAL_PATH, &tailnet_change()).await,
        LOCAL_ONLY_STATUS
    );
}

// 1-6
#[tokio::test]
async fn tailscale_기기가_들어오면_로그인_이름으로_접속_기록이_남는다() {
    let h = start().await;
    assert_eq!(
        status(h.addr, "POST", SESSION_PATH, &tailnet_change()).await,
        204,
        "키 없이 들어온다"
    );
    let log = h.store.access_log().unwrap();
    assert!(
        log.iter()
            .any(|r| r.action == ACCESS_ENTER && r.origin == LOGIN),
        "들어옴이 로그인 이름으로 남아야 한다: {log:?}"
    );
}

// 1-9
#[tokio::test]
async fn 다른_출처의_쓰기는_사용자_표시가_있어도_막힌다() {
    let h = start().await;
    let headers = [
        ("Host", REMOTE_NAME),
        ("Origin", "https://evil.example.test"),
        PROXIED,
        TAILNET_USER,
    ];
    assert_eq!(status(h.addr, "POST", POKE_PATH, &headers).await, 403);
}
