//! Per-onion vhost Host bind (onion HTTP SNI-equivalent).
//!
//! Onion HTTP has no TLS SNI. A request that arrives on onion A with Host of
//! another vhost (clearnet services console or another site onion) must not
//! be served as the management console. Tests use fixture Hosts only.

use axum::extract::Request;
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::onion_discovery::{
    OnionDiscoveryConfig, host_is_onion, match_onion_host_rewrite, normalize_clearnet_host,
    parse_v3_onion_host,
};

/// Expected Hosts for one onion listener (the SNI-equivalent).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnionVhostBind {
    /// Canonical v3 onion hostname this ingress is bound to.
    pub onion_host: String,
    /// Clearnet Hosts this onion may serve (that site only).
    pub allowed_clearnet_hosts: Vec<String>,
}

/// Host check against one onion bind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OnionVhostHostDecision {
    /// Host is this onion. Rewrite Host to the mapped clearnet name.
    RewriteToClearnet(String),
    /// Host is an allowed clearnet Host for this onion.
    AllowAsClearnet,
    /// Host is another vhost or another onion.
    Reject,
}

impl OnionVhostBind {
    /// Bind this onion hostname to the clearnet Hosts it may serve.
    pub fn new(onion_host: &str, allowed_clearnet_hosts: &[&str]) -> Option<Self> {
        let onion_host = parse_v3_onion_host(onion_host)?;
        let mut allowed = Vec::new();
        for h in allowed_clearnet_hosts {
            let n = normalize_clearnet_host(h);
            if n.is_empty() || host_is_onion(&n) {
                return None;
            }
            if !allowed.iter().any(|e| e == &n) {
                allowed.push(n);
            }
        }
        if allowed.is_empty() {
            return None;
        }
        Some(Self {
            onion_host,
            allowed_clearnet_hosts: allowed,
        })
    }

    /// Bind from a mapped onion hostname in discovery (that site's clearnet).
    pub fn from_mapped_onion(onion_host: &str, discovery: &OnionDiscoveryConfig) -> Option<Self> {
        let onion_host = parse_v3_onion_host(onion_host)?;
        let clearnet = match_onion_host_rewrite(&onion_host, discovery)?;
        Self::new(&onion_host, &[clearnet.as_str()])
    }
}

/// Classify request Host against a dest-pinned onion bind.
///
/// Onion HTTP has no TLS SNI. This onion may rewrite only its own v3 Host to
/// a mapped clearnet in `allowed_clearnet_hosts`, and may pass only those
/// clearnet Hosts. A services console Host (`services.example.test` or
/// `services.surmount.systems`) or another site onion is Reject (HTTP 421).
pub fn classify_onion_vhost_host(
    bind: &OnionVhostBind,
    request_host: &str,
    discovery: &OnionDiscoveryConfig,
) -> OnionVhostHostDecision {
    let host = request_host.trim();
    if host.is_empty() {
        return OnionVhostHostDecision::Reject;
    }
    if host_is_onion(host) {
        let Some(onion) = parse_v3_onion_host(host) else {
            return OnionVhostHostDecision::Reject;
        };
        if onion != bind.onion_host {
            return OnionVhostHostDecision::Reject;
        }
        match match_onion_host_rewrite(&onion, discovery) {
            Some(clearnet) if bind.allowed_clearnet_hosts.iter().any(|h| h == &clearnet) => {
                OnionVhostHostDecision::RewriteToClearnet(clearnet)
            }
            Some(_) => OnionVhostHostDecision::Reject,
            None => match bind.allowed_clearnet_hosts.first() {
                Some(clearnet) => OnionVhostHostDecision::RewriteToClearnet(clearnet.clone()),
                None => OnionVhostHostDecision::Reject,
            },
        }
    } else {
        let n = normalize_clearnet_host(host);
        if bind.allowed_clearnet_hosts.iter().any(|h| h == &n) {
            OnionVhostHostDecision::AllowAsClearnet
        } else {
            OnionVhostHostDecision::Reject
        }
    }
}

/// Rewrite Host to the bound site, or 421 if Host is a foreign vhost.
pub fn apply_onion_vhost_bind(
    bind: &OnionVhostBind,
    request_host: &str,
    discovery: &OnionDiscoveryConfig,
) -> Result<Option<String>, StatusCode> {
    match classify_onion_vhost_host(bind, request_host, discovery) {
        OnionVhostHostDecision::RewriteToClearnet(h) => Ok(Some(h)),
        OnionVhostHostDecision::AllowAsClearnet => Ok(None),
        OnionVhostHostDecision::Reject => Err(StatusCode::MISDIRECTED_REQUEST),
    }
}

/// Closed 421 for a Host that does not belong on this onion.
pub fn misdirected_onion_vhost() -> Response {
    (StatusCode::MISDIRECTED_REQUEST, "misdirected request").into_response()
}

/// Shared onion ingress with no dest bind: honest clients send a v3 Host.
/// A clearnet Host equal to the services console hostname is a foreign vhost.
pub fn shared_onion_ingress_rejects_console_clearnet(
    request_host: &str,
    services_hostname: &str,
) -> bool {
    if host_is_onion(request_host) {
        return false;
    }
    let want = normalize_clearnet_host(services_hostname);
    if want.is_empty() {
        return false;
    }
    normalize_clearnet_host(request_host) == want
}

/// Enforce a dest-pinned onion bind on this request, then continue.
pub async fn enforce_bind_on_request(
    bind: &OnionVhostBind,
    discovery: &OnionDiscoveryConfig,
    mut request: Request,
    next: Next,
) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .unwrap_or("");
    match apply_onion_vhost_bind(bind, host, discovery) {
        Ok(Some(clearnet)) => {
            if let Ok(hv) = HeaderValue::from_str(&clearnet) {
                request.headers_mut().insert(header::HOST, hv);
            }
            next.run(request).await
        }
        Ok(None) => next.run(request).await,
        Err(_) => misdirected_onion_vhost(),
    }
}

/// Shared local-cleartext onion ingress Host policy (onion HTTP SNI-equivalent).
///
/// Dest-pinned bind when present: classify against that onion's allowlist.
/// Shared daemon: reject console clearnet Host (`services.example.test` or
/// `services.surmount.systems`). Honest onion Host still rewrites to that
/// site's mapped clearnet. Unknown onion Host is Reject (not console).
pub fn decide_cleartext_onion_host(
    request_host: &str,
    bind: Option<&OnionVhostBind>,
    discovery: &OnionDiscoveryConfig,
    services_hostname: &str,
) -> OnionVhostHostDecision {
    if let Some(bind) = bind {
        return classify_onion_vhost_host(bind, request_host, discovery);
    }
    let host = request_host.trim();
    if host.is_empty() {
        return OnionVhostHostDecision::Reject;
    }
    if host_is_onion(host) {
        match match_onion_host_rewrite(host, discovery) {
            Some(clearnet) => OnionVhostHostDecision::RewriteToClearnet(clearnet),
            None => OnionVhostHostDecision::Reject,
        }
    } else if shared_onion_ingress_rejects_console_clearnet(host, services_hostname) {
        OnionVhostHostDecision::Reject
    } else {
        OnionVhostHostDecision::AllowAsClearnet
    }
}

/// Enforce shared-cleartext or dest-pinned Host policy, then continue.
pub async fn enforce_cleartext_onion_host_on_request(
    bind: Option<&OnionVhostBind>,
    discovery: &OnionDiscoveryConfig,
    services_hostname: &str,
    mut request: Request,
    next: Next,
) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .unwrap_or("");
    match decide_cleartext_onion_host(host, bind, discovery, services_hostname) {
        OnionVhostHostDecision::RewriteToClearnet(clearnet) => {
            if let Ok(hv) = HeaderValue::from_str(&clearnet) {
                request.headers_mut().insert(header::HOST, hv);
            }
            next.run(request).await
        }
        OnionVhostHostDecision::AllowAsClearnet => next.run(request).await,
        OnionVhostHostDecision::Reject => misdirected_onion_vhost(),
    }
}

/// Host used by live onion HTTP rewrite (Host header, else URI host).
///
/// Matches the live middleware: HTTP/1.1 Host first, HTTP/2 `:authority`
/// on the URI when Host is empty.
pub fn onion_http_path_request_host(request: &Request) -> String {
    let header = request
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(h) = header {
        return h.to_string();
    }
    request
        .uri()
        .host()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("")
        .to_string()
}

/// Dest-pinned bind for an onion Host (that site's clearnet only).
///
/// None when Host is not a mapped v3 (including console clearnet Host).
pub fn dest_pinned_bind_for_http_host(
    request_host: &str,
    discovery: &OnionDiscoveryConfig,
) -> Option<OnionVhostBind> {
    OnionVhostBind::from_mapped_onion(request_host, discovery)
}

/// HTTP-path Host policy for dest-pinned onion listeners.
///
/// Dest-pinned extra-site bind: console clearnet Host (`services.example.test`
/// or `services.surmount.systems`) is Reject. Shared daemon (no bind): same
/// console Host reject. Honest onion Host rewrites to that site's mapped
/// clearnet. Dest-pins via the dest-green helper (not shared-ingress rewrite).
pub fn decide_onion_http_path_host(
    request_host: &str,
    bind: Option<&OnionVhostBind>,
    discovery: &OnionDiscoveryConfig,
    services_hostname: &str,
) -> OnionVhostHostDecision {
    decide_cleartext_onion_host(request_host, bind, discovery, services_hostname)
}

/// Enforce live onion HTTP Host policy, then continue.
pub async fn enforce_onion_http_path_on_request(
    bind: Option<&OnionVhostBind>,
    discovery: &OnionDiscoveryConfig,
    services_hostname: &str,
    mut request: Request,
    next: Next,
) -> Response {
    let host = onion_http_path_request_host(&request);
    match decide_onion_http_path_host(&host, bind, discovery, services_hostname) {
        OnionVhostHostDecision::RewriteToClearnet(clearnet) => {
            if let Ok(hv) = HeaderValue::from_str(&clearnet) {
                request.headers_mut().insert(header::HOST, hv);
            }
            next.run(request).await
        }
        OnionVhostHostDecision::AllowAsClearnet => next.run(request).await,
        OnionVhostHostDecision::Reject => misdirected_onion_vhost(),
    }
}
