//! Local Arti / loopback cleartext socket mark and onion-ingress header policy.
//!
//! Nginx dual-run talks to the unmarked primary listen (`SURMOUNT_LISTEN`)
//! and may set X-Real-IP. Arti onion talks to this marked bind
//! (`SURMOUNT_LOCAL_CLEARTEXT_LISTEN`). Arti does not send X-Real-IP.
//! A Tor client can. That header is not a trusted hop on this socket.

use axum::extract::Request;
use axum::http::HeaderMap;
use axum::middleware::Next;
use axum::response::Response;

use crate::onion_discovery::CleartextSocket;

/// Strip forwarding headers onion clients can spoof on the marked bind.
///
/// This is not nginx dual-run. Dual-run proxyPass targets the unmarked
/// primary listen, where loopback still trusts X-Real-IP. On this marked
/// socket, X-Real-IP is a client-supplied spoof, not a trusted hop.
pub fn strip_untrusted_forwarding_headers(headers: &mut HeaderMap) {
    let _ = headers.remove("x-real-ip");
    let _ = headers.remove("x-forwarded-for");
}

/// Mark this request as arriving on the local Arti / loopback cleartext bind
/// so onion discovery headers are not treated as TLS-terminated, and so
/// client X-Real-IP is not trusted for rate-limit/ban identity.
pub async fn mark_cleartext_socket_middleware(mut request: Request, next: Next) -> Response {
    request.extensions_mut().insert(CleartextSocket);
    strip_untrusted_forwarding_headers(request.headers_mut());
    next.run(request).await
}
