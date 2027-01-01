//! Extra HTTP leftover: dest-pinned extra-site onion listener Host bind.
//!
//! Live onion HTTP has no TLS SNI. An extra-site onion listener with dest
//! bind must reject Host of the services console (`services.example.test`).
//! Shared-ingress rewrite (`onion_vhost_rewrite_middleware` / live HTTP
//! path) ignores dest bind and AllowAsClearnet. Closed 421. Fixture Hosts
//! only. Never print live onion addresses.
//!
//! Path-include because `pub mod onion_discovery` is not on the library crate.
//! Do not add dest-tests to `onion_vhost_host.rs` (helper dest-green).

#[path = "../src/onion_discovery.rs"]
mod onion_discovery;
#[path = "../src/onion_vhost.rs"]
mod onion_vhost;

use std::net::SocketAddr;
use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{Next, from_fn};
use axum::response::IntoResponse;
use axum::routing::get;
use onion_discovery::{OnionDiscoveryConfig, OnionMapping, unique_v3_onion_host};
use onion_vhost::{
    OnionVhostBind, OnionVhostHostDecision, decide_onion_http_path_host,
    enforce_onion_http_path_on_request,
};

const EXTRA_CLEARNET: &str = "extra.test";
const SERVICES_CLEARNET: &str = "services.example.test";
const SERVICES_PRODUCTION_CLEARNET: &str = "services.surmount.systems";

struct ExtraSiteOnion {
    discovery: OnionDiscoveryConfig,
    extra_bind: OnionVhostBind,
    extra_onion: String,
}

fn extra_site_onion() -> ExtraSiteOnion {
    let extra_onion = unique_v3_onion_host(1);
    let services_onion = unique_v3_onion_host(2);
    let extra_map =
        OnionMapping::auto_derived(EXTRA_CLEARNET, &format!("http://{extra_onion}")).unwrap();
    let services_map =
        OnionMapping::auto_derived(SERVICES_CLEARNET, &format!("http://{services_onion}")).unwrap();
    let discovery = OnionDiscoveryConfig::from_mappings(true, true, [extra_map, services_map]);
    let extra_bind = OnionVhostBind::from_mapped_onion(&extra_onion, &discovery)
        .expect("extra onion must bind to extra.test");
    ExtraSiteOnion {
        discovery,
        extra_bind,
        extra_onion,
    }
}

async fn extra_site_handler(headers: HeaderMap) -> impl IntoResponse {
    let host = headers
        .get(axum::http::header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let host = onion_discovery::normalize_clearnet_host(host);
    if host.eq_ignore_ascii_case(EXTRA_CLEARNET) {
        (StatusCode::OK, "extra site")
    } else {
        (StatusCode::OK, "Operator console")
    }
}

/// Extra-site onion listener using dest-pinned bind on the live HTTP path.
async fn spawn_extra_site_onion_listener(
    bind: OnionVhostBind,
    discovery: OnionDiscoveryConfig,
    services_hostname: String,
) -> SocketAddr {
    let app = Router::new()
        .route("/", get(extra_site_handler))
        .layer(from_fn(move |request: Request, next: Next| {
            let bind = bind.clone();
            let discovery = discovery.clone();
            let services_hostname = services_hostname.clone();
            async move {
                enforce_onion_http_path_on_request(
                    Some(&bind),
                    &discovery,
                    &services_hostname,
                    request,
                    next,
                )
                .await
            }
        }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.ok();
    });
    addr
}

/// Named contract: extra-site onion listener with dest-pinned bind. Host
/// `services.example.test` (and `services.surmount.systems`) must be Reject,
/// not AllowAsClearnet. Closed 421. Must not reach the operator console.
#[tokio::test]
async fn onion_extra_site_listener_rejects_services_clearnet_host() {
    let site = extra_site_onion();
    let decision = decide_onion_http_path_host(
        SERVICES_CLEARNET,
        Some(&site.extra_bind),
        &site.discovery,
        SERVICES_CLEARNET,
    );
    assert_eq!(
        decision,
        OnionVhostHostDecision::Reject,
        "extra-site onion listener must reject foreign clearnet Host {SERVICES_CLEARNET:?}"
    );

    let addr = spawn_extra_site_onion_listener(
        site.extra_bind.clone(),
        site.discovery.clone(),
        SERVICES_CLEARNET.to_string(),
    )
    .await;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    for foreign in [SERVICES_CLEARNET, SERVICES_PRODUCTION_CLEARNET] {
        let res = client
            .get(format!("http://{addr}/"))
            .header("Host", foreign)
            .send()
            .await
            .unwrap();
        let status = res.status();
        let body = res.text().await.unwrap();
        assert_eq!(
            status,
            reqwest::StatusCode::MISDIRECTED_REQUEST,
            "extra-site onion listener Host {foreign} must 421, got {status} body {body}"
        );
        assert_ne!(
            status,
            reqwest::StatusCode::OK,
            "foreign Host on extra-site onion must not 200 the console: {body}"
        );
        assert!(
            !body.contains("Operator console") && !body.contains("Overview"),
            "foreign Host on extra-site onion must not reach the management console: {body}"
        );
    }

    let own = client
        .get(format!("http://{addr}/"))
        .header("Host", site.extra_onion.as_str())
        .send()
        .await
        .unwrap();
    let own_status = own.status();
    let own_body = own.text().await.unwrap();
    assert_eq!(own_status, reqwest::StatusCode::OK, "{own_body}");
    assert!(
        own_body.contains("extra site"),
        "this onion Host must still serve that site: {own_body}"
    );
    assert!(
        !own_body.contains("Operator console") && !own_body.contains("Overview"),
        "this onion Host must not serve console: {own_body}"
    );
}
