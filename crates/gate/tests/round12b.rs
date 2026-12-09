//! pi-gate 12차 동작 잠금: Tailscale 사용자 표시를 믿지 않는 경우는 지금처럼 키를 요구한다
//! (작업 2026-12-09-tailnet-entry 1-7 · 1-8 · 1-10 · 1-11).
//!
//! Tailscale serve 뒤의 요청은 "루프백 상대 + 전달 헤더 + 원격 이름 Host + `Tailscale-User-Login`"으로
//! 흉내 낸다. 원격 이름 · 로그인 이름은 `.test` 이름만 쓴다.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::routing::get;
use pi_gate::{Gate, GateConfig, GateServer};
use pi_store::Store;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const STEP: Duration = Duration::from_secs(10);
const PING_PATH: &str = "/api/ping";
const REMOTE_NAME: &str = "pi-box.tailnet.test";
const LOGIN: &str = "pat@example.test";
const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const OUTSIDE: IpAddr = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 9));
const PROXIED: (&str, &str) = ("X-Forwarded-For", "100.64.0.7");
const TAILNET_USER: (&str, &str) = ("Tailscale-User-Login", LOGIN);
const NEED_KEY: &str = "접속 키로 들어와야 합니다";

struct Harness {
    _dir: TempDir,
    _server: GateServer,
    addr: SocketAddr,
}

async fn start(remote: bool, peer: IpAddr) -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("gate.sqlite")).unwrap();
    let protected = Router::new().route(PING_PATH, get(|| async { "pong" }));
    let config = GateConfig {
        remote_hosts: if remote {
            vec![REMOTE_NAME.to_string()]
        } else {
            Vec::new()
        },
        ..GateConfig::local(0)
    };
    let seen = Arc::new(Mutex::new(peer));
    let builder = Gate::builder(store, config)
        .protected_routes(protected)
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
        _server: server,
        addr,
    }
}

/// HTTP/1.1 요청 하나를 날것으로 보내고 (상태, 본문)을 돌려준다.
async fn http(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
) -> (u16, String) {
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
    let status = text
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .expect("상태 줄이 있어야 한다");
    let body = text
        .split_once("\r\n\r\n")
        .map_or(String::new(), |(_, b)| b.to_string());
    (status, body)
}

fn assert_needs_key(reply: (u16, String), why: &str) {
    assert_eq!(reply.0, 401, "{why}");
    assert!(reply.1.contains(NEED_KEY), "{why}: {}", reply.1);
}

// 1-7
#[tokio::test]
async fn 사용자_표시가_없으면_지금처럼_키를_요구한다() {
    let h = start(true, LOOPBACK).await;
    let reply = http(h.addr, "GET", PING_PATH, &[("Host", REMOTE_NAME), PROXIED]).await;
    assert_needs_key(reply, "Funnel 처럼 사용자 표시가 없는 요청");
}

// 1-8
#[tokio::test]
async fn 사용자_표시가_비었거나_둘_이상이면_지금처럼_키를_요구한다() {
    let h = start(true, LOOPBACK).await;
    let empty = [("Host", REMOTE_NAME), PROXIED, ("Tailscale-User-Login", "")];
    assert_needs_key(http(h.addr, "GET", PING_PATH, &empty).await, "빈 표시");
    let twice = [
        ("Host", REMOTE_NAME),
        PROXIED,
        TAILNET_USER,
        ("Tailscale-User-Login", "other@example.test"),
    ];
    assert_needs_key(http(h.addr, "GET", PING_PATH, &twice).await, "표시 둘");
}

// 1-10
#[tokio::test]
async fn 원격_이름이_없으면_사용자_표시가_있어도_키를_요구한다() {
    let h = start(false, LOOPBACK).await;
    let host = format!("127.0.0.1:{}", h.addr.port());
    let headers = [("Host", host.as_str()), PROXIED, TAILNET_USER];
    assert_needs_key(
        http(h.addr, "GET", PING_PATH, &headers).await,
        "원격 이름 없음",
    );
}

// 1-11
#[tokio::test]
async fn 상대가_그_컴퓨터가_아니면_사용자_표시가_있어도_키를_요구한다() {
    let h = start(true, OUTSIDE).await;
    let headers = [("Host", REMOTE_NAME), TAILNET_USER];
    assert_needs_key(
        http(h.addr, "GET", PING_PATH, &headers).await,
        "바깥 상대 주소",
    );
}
