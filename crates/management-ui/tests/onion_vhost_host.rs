//! Finding 3: per-onion vhost Host bind.
//!
//! A request that arrives on onion A with Host of another vhost (clearnet
//! services console or another site onion) must not be served as the
//! management console. Fixture Hosts only. Never print live onion addresses.
//!
//! Path-include because `pub mod onion_discovery` is not on the library crate.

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
    OnionVhostBind, OnionVhostHostDecision, classify_onion_vhost_host, decide_cleartext_onion_host,
    decide_onion_http_path_host, enforce_bind_on_request, enforce_cleartext_onion_host_on_request,
    enforce_onion_http_path_on_request,
};

const EXTRA_CLEARNET: &str = "extra.test";
const SERVICES_CLEARNET: &str = "services.example.test";
const SERVICES_PRODUCTION_CLEARNET: &str = "services.surmount.systems";

struct SiteOnions {
    discovery: OnionDiscoveryConfig,
    extra_bind: OnionVhostBind,
    extra_onion: String,
    services_onion: String,
}

fn site_onions() -> SiteOnions {
    let extra_onion = unique_v3_onion_host(1);
    let services_onion = unique_v3_onion_host(2);
    let extra_map =
        OnionMapping::auto_derived(EXTRA_CLEARNET, &format!("http://{extra_onion}")).unwrap();
    let services_map =
        OnionMapping::auto_derived(SERVICES_CLEARNET, &format!("http://{services_onion}")).unwrap();
    let discovery = OnionDiscoveryConfig::from_mappings(true, true, [extra_map, services_map]);
    let extra_bind = OnionVhostBind::from_mapped_onion(&extra_onion, &discovery)
        .expect("extra onion must bind to extra.test");
    SiteOnions {
        discovery,
        extra_bind,
        extra_onion,
        services_onion,
    }
}

async fn bound_site_handler(headers: HeaderMap) -> impl IntoResponse {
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

async fn spawn_bound_app(bind: OnionVhostBind, discovery: OnionDiscoveryConfig) -> SocketAddr {
    let app = Router::new()
        .route("/", get(bound_site_handler))
        .layer(from_fn(move |request: Request, next: Next| {
            let bind = bind.clone();
            let discovery = discovery.clone();
            async move { enforce_bind_on_request(&bind, &discovery, request, next).await }
        }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.ok();
    });
    addr
}

fn assert_not_management_console(status: reqwest::StatusCode, body: &str) {
    assert_ne!(
        status,
        reqwest::StatusCode::OK,
        "foreign Host on a site onion must not 200 the console: {body}"
    );
    assert!(
        !body.contains("Operator console") && !body.contains("Overview"),
        "foreign Host on a site onion must not reach the management console: {body}"
    );
}

/// Named contract: Host of the services console (fixture or production
/// clearnet name) on an extra-site onion must not reach the operator console.
#[tokio::test]
async fn foreign_clearnet_host_on_site_onion_does_not_reach_management_console() {
    let site = site_onions();
    for foreign in [
        SERVICES_CLEARNET,
        SERVICES_PRODUCTION_CLEARNET,
        "services.example.test:443",
    ] {
        let decision = classify_onion_vhost_host(&site.extra_bind, foreign, &site.discovery);
        assert_eq!(
            decision,
            OnionVhostHostDecision::Reject,
            "extra-site onion must reject foreign clearnet Host {foreign:?}"
        );
    }

    let addr = spawn_bound_app(site.extra_bind.clone(), site.discovery.clone()).await;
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
            "foreign clearnet Host {foreign} must 421, got {status} body {body}"
        );
        assert_not_management_console(status, &body);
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

/// Named contract: Host of a different site onion on this onion bind must
/// not rewrite into the management console.
#[tokio::test]
async fn onion_vhost_rejects_host_of_a_different_onion() {
    let site = site_onions();
    let decision =
        classify_onion_vhost_host(&site.extra_bind, &site.services_onion, &site.discovery);
    assert_eq!(
        decision,
        OnionVhostHostDecision::Reject,
        "extra-site onion must reject the services onion Host"
    );

    let addr = spawn_bound_app(site.extra_bind, site.discovery).await;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let res = client
        .get(format!("http://{addr}/"))
        .header("Host", site.services_onion.as_str())
        .send()
        .await
        .unwrap();
    let status = res.status();
    let body = res.text().await.unwrap();
    assert_eq!(
        status,
        reqwest::StatusCode::MISDIRECTED_REQUEST,
        "Host of a different onion must 421, got {status} body {body}"
    );
    assert_not_management_console(status, &body);
}

async fn spawn_cleartext_bound_app(
    bind: Option<OnionVhostBind>,
    discovery: OnionDiscoveryConfig,
    services_hostname: String,
) -> SocketAddr {
    let app = Router::new()
        .route("/", get(bound_site_handler))
        .layer(from_fn(move |request: Request, next: Next| {
            let bind = bind.clone();
            let discovery = discovery.clone();
            let services_hostname = services_hostname.clone();
            async move {
                enforce_cleartext_onion_host_on_request(
                    bind.as_ref(),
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

/// Named contract: extra-site onion surface with Host of the services
/// console (fixture or production clearnet name) must not reach the operator
/// console. Closed 421.
#[tokio::test]
async fn onion_extra_site_rejects_services_clearnet_host() {
    let site = site_onions();
    for foreign in [
        SERVICES_CLEARNET,
        SERVICES_PRODUCTION_CLEARNET,
        "services.example.test:443",
    ] {
        let decision = decide_cleartext_onion_host(
            foreign,
            Some(&site.extra_bind),
            &site.discovery,
            SERVICES_CLEARNET,
        );
        assert_eq!(
            decision,
            OnionVhostHostDecision::Reject,
            "extra-site onion must reject foreign clearnet Host {foreign:?}"
        );
    }
    for (foreign, services_hostname) in [
        (SERVICES_CLEARNET, SERVICES_CLEARNET),
        (SERVICES_PRODUCTION_CLEARNET, SERVICES_PRODUCTION_CLEARNET),
        ("services.example.test:443", SERVICES_CLEARNET),
        (
            "services.surmount.systems:443",
            SERVICES_PRODUCTION_CLEARNET,
        ),
    ] {
        let shared = decide_cleartext_onion_host(foreign, None, &site.discovery, services_hostname);
        assert_eq!(
            shared,
            OnionVhostHostDecision::Reject,
            "shared onion ingress must reject console clearnet Host {foreign:?}"
        );
    }

    let addr = spawn_cleartext_bound_app(
        Some(site.extra_bind.clone()),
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
            "foreign clearnet Host {foreign} must 421, got {status} body {body}"
        );
        assert_not_management_console(status, &body);
    }
}

/// Named contract: extra-site onion with Host of the services onion must not
/// rewrite into the console. Closed 421.
#[tokio::test]
async fn onion_extra_site_rejects_services_onion_host() {
    let site = site_onions();
    let decision = decide_cleartext_onion_host(
        site.services_onion.as_str(),
        Some(&site.extra_bind),
        &site.discovery,
        SERVICES_CLEARNET,
    );
    assert_eq!(
        decision,
        OnionVhostHostDecision::Reject,
        "extra-site onion must reject Host of the services onion"
    );

    let addr = spawn_cleartext_bound_app(
        Some(site.extra_bind.clone()),
        site.discovery.clone(),
        SERVICES_CLEARNET.to_string(),
    )
    .await;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let res = client
        .get(format!("http://{addr}/"))
        .header("Host", site.services_onion.as_str())
        .send()
        .await
        .unwrap();
    let status = res.status();
    let body = res.text().await.unwrap();
    assert_eq!(
        status,
        reqwest::StatusCode::MISDIRECTED_REQUEST,
        "services onion Host on extra-site onion must 421, got {status} body {body}"
    );
    assert_not_management_console(status, &body);
}

async fn spawn_http_path_app(
    bind: Option<OnionVhostBind>,
    discovery: OnionDiscoveryConfig,
    services_hostname: String,
) -> SocketAddr {
    let app = Router::new()
        .route("/", get(bound_site_handler))
        .layer(from_fn(move |request: Request, next: Next| {
            let bind = bind.clone();
            let discovery = discovery.clone();
            let services_hostname = services_hostname.clone();
            async move {
                enforce_onion_http_path_on_request(
                    bind.as_ref(),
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

/// Named contract: dest-pinned extra-site onion HTTP path with Host of the
/// services console (`services.surmount.systems` or fixture
/// `services.example.test`) must not reach the operator console. Closed 421.
#[tokio::test]
async fn onion_http_path_extra_site_rejects_services_surmount_systems_host() {
    let site = site_onions();
    for foreign in [
        SERVICES_PRODUCTION_CLEARNET,
        SERVICES_CLEARNET,
        "services.surmount.systems:443",
        "services.example.test:443",
    ] {
        let decision = decide_onion_http_path_host(
            foreign,
            Some(&site.extra_bind),
            &site.discovery,
            SERVICES_CLEARNET,
        );
        assert_eq!(
            decision,
            OnionVhostHostDecision::Reject,
            "dest-pinned extra-site HTTP path must reject foreign clearnet Host {foreign:?}"
        );
    }

    let addr = spawn_http_path_app(
        Some(site.extra_bind.clone()),
        site.discovery.clone(),
        SERVICES_CLEARNET.to_string(),
    )
    .await;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    for foreign in [SERVICES_PRODUCTION_CLEARNET, SERVICES_CLEARNET] {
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
            "HTTP path foreign clearnet Host {foreign} must 421, got {status} body {body}"
        );
        assert_not_management_console(status, &body);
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
        "this onion Host must still serve that site on the HTTP path: {own_body}"
    );
    assert!(
        !own_body.contains("Operator console") && !own_body.contains("Overview"),
        "this onion Host must not serve console on the HTTP path: {own_body}"
    );
}
