//! NIP-98 session origin binding, replay window, and cookie flags.
//!
//! Named dest tests for onion HTTP vs clearnet HTTPS. `public_base_url` must
//! not make those surfaces share one expected `u` tag. Session POST must
//! reject a replayed event id inside the 300s skew window.

use nostr::prelude::Keys;
use surmount_management_ui::auth::{
    AuthError, CSRF_COOKIE_NAME, HttpMethod, SESSION_COOKIE_NAME, absolute_request_url,
    accept_nip98_replay, csrf_set_cookie_header, now_unix, session_set_cookie_header,
    sign_nip98_event, verify_nip98_event_unlisted,
};

/// Synthetic v3 onion (56-char label). Not a live service.
const ONION_HOST: &str = "abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz2345.onion";
const CLEARNET_HOST: &str = "services.surmount.systems";
const SESSION_PATH: &str = "/api/v1/auth/session";
const PUBLIC_BASE: &str = "https://services.surmount.systems";
const EVIL_BASE: &str = "https://evil.example";

fn onion_session_url() -> String {
    format!("http://{ONION_HOST}{SESSION_PATH}")
}

fn clearnet_session_url() -> String {
    format!("https://{CLEARNET_HOST}{SESSION_PATH}")
}

/// GET challenge URL for an onion Host is `http://<onion>/api/v1/auth/session`.
/// Process HTTPS listen and `public_base_url` must not rewrite it to clearnet.
#[test]
fn auth_challenge_url_is_http_onion_session_when_host_is_onion() {
    let url = absolute_request_url(Some(PUBLIC_BASE), "https", ONION_HOST, SESSION_PATH);
    assert_eq!(url, onion_session_url());
    assert!(
        !url.contains(CLEARNET_HOST),
        "onion challenge must not use the clearnet public base: {url}"
    );
    assert!(
        url.starts_with("http://"),
        "onion challenge must be http, not https: {url}"
    );
}

/// GET challenge URL for the services Host is the clearnet HTTPS session URL.
/// A different `public_base_url` must not replace the request Host.
#[test]
fn auth_challenge_url_is_https_services_when_host_is_clearnet() {
    let url = absolute_request_url(Some(EVIL_BASE), "https", CLEARNET_HOST, SESSION_PATH);
    assert_eq!(url, clearnet_session_url());
    assert!(
        !url.contains("evil.example"),
        "clearnet challenge must bind the request Host, not public_base_url: {url}"
    );
}

/// Onion-signed NIP-98 event must not verify against the clearnet expected URL.
#[test]
fn nip98_session_u_tag_clearnet_https_rejects_onion_http_event() {
    let keys = Keys::generate();
    let now = now_unix();
    let event = sign_nip98_event(&keys, &onion_session_url(), HttpMethod::POST, Some(now))
        .expect("sign onion u");
    let expected = absolute_request_url(Some(PUBLIC_BASE), "https", CLEARNET_HOST, SESSION_PATH);
    let err = verify_nip98_event_unlisted(&event, &expected, "POST", now, 300).unwrap_err();
    assert_eq!(err, AuthError::UrlMismatch);
}

/// Clearnet-signed NIP-98 event must not verify when the request Host is onion.
/// `public_base_url` must not collapse the onion expected URL onto clearnet.
#[test]
fn nip98_session_u_tag_onion_http_rejects_clearnet_https_event() {
    let keys = Keys::generate();
    let now = now_unix();
    let event = sign_nip98_event(&keys, &clearnet_session_url(), HttpMethod::POST, Some(now))
        .expect("sign clearnet u");
    let expected = absolute_request_url(Some(PUBLIC_BASE), "https", ONION_HOST, SESSION_PATH);
    let err = verify_nip98_event_unlisted(&event, &expected, "POST", now, 300).unwrap_err();
    assert_eq!(err, AuthError::UrlMismatch);
}

/// Same as the onion Host case: a proxy base must not accept a clearnet `u`
/// on onion, or an onion `u` on clearnet.
#[test]
fn public_base_url_must_not_accept_cross_origin_nip98() {
    let now = now_unix();
    let onion_expected = absolute_request_url(Some(PUBLIC_BASE), "https", ONION_HOST, SESSION_PATH);
    let clear_expected =
        absolute_request_url(Some(PUBLIC_BASE), "https", CLEARNET_HOST, SESSION_PATH);
    assert_ne!(
        onion_expected, clear_expected,
        "onion and clearnet must not share one expected URL under public_base_url"
    );

    let keys_clear = Keys::generate();
    let clear_event = sign_nip98_event(
        &keys_clear,
        &clearnet_session_url(),
        HttpMethod::POST,
        Some(now),
    )
    .expect("sign clearnet");
    assert_eq!(
        verify_nip98_event_unlisted(&clear_event, &onion_expected, "POST", now, 300).unwrap_err(),
        AuthError::UrlMismatch
    );

    let keys_onion = Keys::generate();
    let onion_event = sign_nip98_event(
        &keys_onion,
        &onion_session_url(),
        HttpMethod::POST,
        Some(now),
    )
    .expect("sign onion");
    assert_eq!(
        verify_nip98_event_unlisted(&onion_event, &clear_expected, "POST", now, 300).unwrap_err(),
        AuthError::UrlMismatch
    );
}

/// Session POST must reject the same NIP-98 event id inside the 300s window.
#[test]
fn nip98_session_replays_same_event_id_rejected_inside_300s() {
    let keys = Keys::generate();
    let now = now_unix();
    let url = clearnet_session_url();
    let event = sign_nip98_event(&keys, &url, HttpMethod::POST, Some(now)).expect("sign");
    verify_nip98_event_unlisted(&event, &url, "POST", now, 300)
        .expect("first session POST of this event id must accept");
    let replay = verify_nip98_event_unlisted(&event, &url, "POST", now, 300);
    assert!(
        replay.is_err(),
        "replayed event id inside 300s must be rejected, got {replay:?}"
    );
}

/// `accept_nip98_replay` must record on first success and reject the same id.
#[test]
fn nip98_session_replay_helper_wired_on_success() {
    let event_id = "ab".repeat(32);
    let exp = i64::try_from(now_unix().saturating_add(300)).unwrap_or(i64::MAX);
    let first = accept_nip98_replay(&event_id, exp);
    assert_eq!(
        first.as_deref(),
        Some(event_id.as_str()),
        "first accept must record the event id (PG or in-memory)"
    );
    let second = accept_nip98_replay(&event_id, exp);
    assert!(
        second.is_none(),
        "second accept of the same event id in the window must reject"
    );
}

/// Session and CSRF set-cookie flags: HttpOnly, SameSite=Lax, Path=/, no Domain.
#[test]
fn session_set_cookie_httponly_samesite_lax_path_slash() {
    let session = session_set_cookie_header("tok", 60, false);
    assert!(
        session.starts_with(&format!("{SESSION_COOKIE_NAME}=")),
        "{session}"
    );
    assert!(session.contains("HttpOnly"), "{session}");
    assert!(session.contains("SameSite=Lax"), "{session}");
    assert!(session.contains("Path=/"), "{session}");
    assert!(
        !session.to_ascii_lowercase().contains("domain="),
        "session cookie must be host-only: {session}"
    );
    let csrf = csrf_set_cookie_header("csrf", 60, false);
    assert!(csrf.starts_with(&format!("{CSRF_COOKIE_NAME}=")), "{csrf}");
    assert!(csrf.contains("HttpOnly"), "{csrf}");
    assert!(csrf.contains("SameSite=Lax"), "{csrf}");
    assert!(csrf.contains("Path=/"), "{csrf}");
}

/// Secure on HTTPS clearnet. Do not force Secure on http onion even if listen is HTTPS.
#[test]
fn session_cookie_secure_on_https_clearnet_not_required_on_http_onion() {
    let onion_origin = absolute_request_url(Some(PUBLIC_BASE), "https", ONION_HOST, SESSION_PATH);
    assert_eq!(onion_origin, onion_session_url());
    let onion_hdr = session_set_cookie_header("tok", 60, onion_origin.starts_with("https://"));
    assert!(onion_hdr.contains("HttpOnly"), "{onion_hdr}");
    assert!(onion_hdr.contains("SameSite=Lax"), "{onion_hdr}");
    assert!(
        !onion_hdr.contains("Secure"),
        "http onion must not force Secure: {onion_hdr}"
    );

    let clear_origin =
        absolute_request_url(Some(PUBLIC_BASE), "https", CLEARNET_HOST, SESSION_PATH);
    assert_eq!(clear_origin, clearnet_session_url());
    let clear_hdr = session_set_cookie_header("tok", 60, clear_origin.starts_with("https://"));
    assert!(
        clear_hdr.contains("; Secure"),
        "HTTPS clearnet session cookie must set Secure: {clear_hdr}"
    );
}

/// A relative expected URL is not an origin wildcard for a signed absolute `u`.
#[test]
fn urls_match_for_nip98_does_not_treat_relative_path_as_any_origin() {
    let keys = Keys::generate();
    let now = now_unix();
    let event = sign_nip98_event(&keys, &clearnet_session_url(), HttpMethod::POST, Some(now))
        .expect("sign clearnet u");
    let err = verify_nip98_event_unlisted(&event, SESSION_PATH, "POST", now, 300).unwrap_err();
    assert_eq!(err, AuthError::UrlMismatch);
    let onion_event = sign_nip98_event(&keys, &onion_session_url(), HttpMethod::POST, Some(now))
        .expect("sign onion u");
    let err =
        verify_nip98_event_unlisted(&onion_event, SESSION_PATH, "POST", now, 300).unwrap_err();
    assert_eq!(err, AuthError::UrlMismatch);
}
