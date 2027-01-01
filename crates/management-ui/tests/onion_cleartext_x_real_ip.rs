//! Finding 1: Arti onion / local-cleartext must not trust client `X-Real-IP`.
//!
//! The marked loopback bind is not nginx dual-run. Onion clients can send
//! `X-Real-IP: 203.0.113.9` (or any TEST-NET address) and must not pick the
//! rate-limit/ban key. The unmarked primary listen still prefers `X-Real-IP`
//! from loopback so nginx dual-run stays quoted.
//!
//! Path-include because `pub mod onion_discovery` / `client_ip` /
//! `cleartext_socket` are not on the library crate.

#[path = "../src/onion_discovery.rs"]
mod onion_discovery;

#[path = "../src/client_ip.rs"]
mod client_ip;

#[path = "../src/cleartext_socket.rs"]
mod cleartext_socket;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::from_fn;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use client_ip::client_ip_for_rate_limit;
use surmount_management_ui::ban::{
    BanEnforcement, BanGuard, BanReason, BanSignalOutcome, MemoryBanBackend,
};
use surmount_management_ui::rate_limit::{FixedWindowRateLimiter, RateLimitDecision};

const SPOOF: &str = "203.0.113.9";
const SPOOF_BAN: &str = "198.51.100.40";

fn header_ip<'a>(headers: &'a HeaderMap, name: &'static str) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

fn key_from_headers(peer: IpAddr, headers: &HeaderMap) -> String {
    client_ip_for_rate_limit(
        peer,
        header_ip(headers, "x-real-ip"),
        header_ip(headers, "x-forwarded-for"),
    )
}

#[test]
fn unmarked_loopback_still_trusts_x_real_ip() {
    let peer = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let key = client_ip_for_rate_limit(peer, Some(SPOOF), None);
    assert_eq!(
        key, SPOOF,
        "nginx dual-run on the unmarked primary still prefers X-Real-IP"
    );
}

#[test]
fn cleartext_socket_ignores_x_real_ip_for_rate_limit_key() {
    let mut headers = HeaderMap::new();
    headers.insert("x-real-ip", SPOOF.parse().unwrap());
    headers.insert("x-forwarded-for", "198.51.100.1".parse().unwrap());
    cleartext_socket::strip_untrusted_forwarding_headers(&mut headers);
    let peer = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let key = key_from_headers(peer, &headers);
    assert_eq!(key, "127.0.0.1");
    assert_ne!(key, SPOOF);
    assert!(headers.get("x-real-ip").is_none());
}

#[test]
fn cleartext_socket_ignores_x_real_ip_for_unauthorized_ban_signal() {
    let mut headers = HeaderMap::new();
    headers.insert("x-real-ip", SPOOF.parse().unwrap());
    cleartext_socket::strip_untrusted_forwarding_headers(&mut headers);
    let peer = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let key = key_from_headers(peer, &headers);
    let ip: IpAddr = key.parse().expect("rate-limit key is an IP");
    let backend = MemoryBanBackend::new();
    let ban = BanGuard::with_backend(BanEnforcement::Enforce, Box::new(backend));
    let (_decision, outcome) = ban.signal_unauthorized(ip).unwrap();
    assert_eq!(
        outcome,
        BanSignalOutcome::Recorded {
            reason: BanReason::Unauthorized
        }
    );
    assert!(
        ban.is_banned(IpAddr::V4(Ipv4Addr::LOCALHOST)),
        "unauthorized signal on the marked bind must record the peer, not the spoofed header"
    );
    assert!(
        !ban.is_banned(SPOOF.parse().unwrap()),
        "onion client must not choose the banned identity via X-Real-IP"
    );
}

async fn echo_key(ConnectInfo(addr): ConnectInfo<SocketAddr>, headers: HeaderMap) -> String {
    key_from_headers(addr.ip(), &headers)
}

fn marked_echo_router() -> Router {
    Router::new()
        .route("/key", get(echo_key))
        .layer(from_fn(cleartext_socket::mark_cleartext_socket_middleware))
}

fn unmarked_echo_router() -> Router {
    Router::new().route("/key", get(echo_key))
}

async fn serve(app: Router) -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind test listener");
    let addr = listener.local_addr().expect("local addr");
    let handle = tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .ok();
    });
    (addr, handle)
}

#[tokio::test]
async fn cleartext_marked_http_does_not_use_spoofed_x_real_ip_as_key() {
    let (addr, serve) = serve(marked_echo_router()).await;
    let client = reqwest::Client::new();
    let body = client
        .get(format!("http://{addr}/key"))
        .header("X-Real-IP", SPOOF)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(
        body, "127.0.0.1",
        "marked onion/cleartext request must not use spoofed X-Real-IP as the rate-limit/ban key"
    );
    assert_ne!(body, SPOOF);
    serve.abort();
    let _ = serve.await;
}

#[tokio::test]
async fn unmarked_http_loopback_still_prefers_x_real_ip() {
    let (addr, serve) = serve(unmarked_echo_router()).await;
    let client = reqwest::Client::new();
    let body = client
        .get(format!("http://{addr}/key"))
        .header("X-Real-IP", SPOOF)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(
        body, SPOOF,
        "unmarked loopback still prefers X-Real-IP (nginx dual-run)"
    );
    serve.abort();
    let _ = serve.await;
}

async fn limited(
    State(limiter): State<Arc<FixedWindowRateLimiter<String>>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let key = key_from_headers(addr.ip(), &headers);
    match limiter.check(key, Instant::now()) {
        RateLimitDecision::Allowed { .. } => (StatusCode::OK, "ok").into_response(),
        RateLimitDecision::Limited { retry_after } => {
            let secs = retry_after.as_secs().max(1);
            (
                StatusCode::TOO_MANY_REQUESTS,
                [(axum::http::header::RETRY_AFTER, secs.to_string())],
                "rate limit exceeded",
            )
                .into_response()
        }
    }
}

#[tokio::test]
async fn cleartext_socket_x_real_ip_does_not_split_rate_limit_buckets() {
    let limiter = Arc::new(FixedWindowRateLimiter::new(1, Duration::from_secs(60)));
    let app = Router::new()
        .route("/health", get(limited))
        .with_state(limiter)
        .layer(from_fn(cleartext_socket::mark_cleartext_socket_middleware));
    let (addr, serve) = serve(app).await;
    let client = reqwest::Client::new();
    let url = format!("http://{addr}/health");
    let first = client.get(&url).send().await.unwrap();
    assert_eq!(first.status(), reqwest::StatusCode::OK);
    let second = client.get(&url).send().await.unwrap();
    assert_eq!(second.status(), reqwest::StatusCode::TOO_MANY_REQUESTS);
    let spoofed = client
        .get(&url)
        .header("X-Real-IP", SPOOF)
        .send()
        .await
        .unwrap();
    assert_eq!(
        spoofed.status(),
        reqwest::StatusCode::TOO_MANY_REQUESTS,
        "spoofed X-Real-IP on the marked bind must not open a second rate-limit bucket"
    );
    serve.abort();
    let _ = serve.await;
}

async fn ban_gate(
    State(ban): State<Arc<BanGuard>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let key = key_from_headers(addr.ip(), &headers);
    let ip: IpAddr = key.parse().unwrap_or_else(|_| addr.ip());
    if ban.is_banned(ip) {
        (StatusCode::FORBIDDEN, "banned").into_response()
    } else {
        (StatusCode::OK, "ok").into_response()
    }
}

#[tokio::test]
async fn cleartext_socket_x_real_ip_cannot_bypass_loopback_ban() {
    let backend = MemoryBanBackend::new();
    let banned = IpAddr::V4(Ipv4Addr::LOCALHOST);
    backend.ban(banned, BanReason::Unauthorized).unwrap();
    let ban = Arc::new(BanGuard::with_backend(
        BanEnforcement::Enforce,
        Box::new(backend),
    ));
    let app = Router::new()
        .route("/health", get(ban_gate))
        .with_state(ban)
        .layer(from_fn(cleartext_socket::mark_cleartext_socket_middleware));
    let (addr, serve) = serve(app).await;
    let client = reqwest::Client::new();
    let url = format!("http://{addr}/health");
    let r = client.get(&url).send().await.unwrap();
    assert_eq!(r.status(), reqwest::StatusCode::FORBIDDEN);
    let spoofed = client
        .get(&url)
        .header("X-Real-IP", SPOOF_BAN)
        .send()
        .await
        .unwrap();
    assert_eq!(
        spoofed.status(),
        reqwest::StatusCode::FORBIDDEN,
        "X-Real-IP on the marked bind must not bypass a loopback ban"
    );
    serve.abort();
    let _ = serve.await;
}
