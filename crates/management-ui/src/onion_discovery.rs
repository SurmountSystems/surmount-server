//! Clearnet Host -> onion discovery headers (`Onion-Location` + `Alt-Svc`).
//!
//! Static mappings still load from env / map file at process start. HA
//! discovery uses [`start_onion_discovery`], which loads a signed directory
//! on start and reloads when `directory.json` changes. This module is
//! self-contained (no `crate::config` / `crate::redirect`) so
//! `tests/onion_reload.rs` can path-include it while `pub mod onion_discovery`
//! is not on the library crate.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(test)]
use axum::http::uri::PathAndQuery;
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, Uri};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64_STANDARD;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
#[cfg(test)]
use ed25519_dalek::{Signer, SigningKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
#[cfg(test)]
use surmount_ha_contracts::Epoch;
use surmount_ha_contracts::{
    NodeId, OnionDirectoryBundle, SIGNED_ENVELOPE_DOMAIN, SIGNED_ENVELOPE_SCHEMA, SignedEnvelope,
};

/// Canonical header name for onion discovery (HTTP is case-insensitive).
pub static ONION_LOCATION: HeaderName = HeaderName::from_static("onion-location");
/// Canonical Alt-Svc header name.
pub static ALT_SVC: HeaderName = HeaderName::from_static("alt-svc");

/// Default Alt-Svc max-age (seconds) for onion mappings (spec 4.5).
pub const DEFAULT_MA_SECONDS: u64 = 60;
/// Default onion port for auto-derived mappings (served onion HTTP).
pub const DEFAULT_ONION_PORT: u16 = 80;

/// Issued_at skew allowed into the future (spec section 3).
const MAX_FUTURE_SKEW_SECS: i64 = 30;
const PAYLOAD_NODE_DIRECTORY: &str = "node_directory";

fn host_without_port(host: &str) -> &str {
    let host = host.trim();
    if host.is_empty() {
        return host;
    }
    if let Some(rest) = host.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            return &host[..=end + 1];
        }
        return host;
    }
    if let Some((name, maybe_port)) = host.rsplit_once(':')
        && maybe_port.chars().all(|c| c.is_ascii_digit())
        && !maybe_port.is_empty()
    {
        if name.contains(':') {
            return host;
        }
        return name;
    }
    host
}

fn host_for_url_authority(host_header: &str) -> String {
    let h = host_without_port(host_header);
    if let Some(inner) = h.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        return inner.to_string();
    }
    h.to_string()
}

fn parse_env_flag_truthy(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

fn redact_onion_in_text(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(rel) = rest.find(".onion") {
        let end_rel = rel + ".onion".len();
        let before = &rest[..rel];
        let start_rel = before
            .rfind(|c: char| !matches!(c, 'a'..='z' | '2'..='7' | 'A'..='Z'))
            .map(|i| i + 1)
            .unwrap_or(0);
        let candidate = &before[start_rel..];
        if candidate.len() == 56 || candidate.len() == 16 {
            out.push_str(&rest[..start_rel]);
            out.push_str("<onion-redacted>");
            rest = &rest[end_rel..];
        } else {
            out.push_str(&rest[..end_rel]);
            rest = &rest[end_rel..];
        }
    }
    out.push_str(rest);
    out
}

fn normalize_onion_url(raw: &str) -> Option<String> {
    let t = raw.trim().trim_end_matches('/').trim();
    if t.is_empty() {
        return None;
    }
    if t.starts_with("http://") || t.starts_with("https://") {
        return Some(t.to_string());
    }
    Some(format!("http://{t}"))
}

fn onion_url_from_file(path: &Path) -> Option<String> {
    let contents = std::fs::read_to_string(path).ok()?;
    let line = contents
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    normalize_onion_url(line)
}

/// Marker inserted on the local Arti / loopback cleartext socket so discovery
/// headers are not emitted as if that bind were TLS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CleartextSocket;

/// One clearnet host -> onion discovery mapping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OnionMapping {
    pub clearnet_host: String,
    pub onion_host: String,
    pub onion_port: u16,
    pub protocols: Vec<String>,
    pub onion_scheme: String,
    pub ma_seconds: u64,
    /// Pre-computed `{onion_host}:{onion_port}` for Alt-Svc.
    pub onion_authority: String,
    pub onion_location_enabled: bool,
    pub alt_svc_enabled: bool,
    /// Always empty. Each public HTTP Host has its own v3 onion, so
    /// Onion-Location is `{scheme}://{that-host-onion}{path}` (no shared
    /// `/_o/{host}` discriminator; that prefix correlated sites).
    pub onion_path_prefix: String,
    /// Peer-node v3 onions that rewrite to the same clearnet Host.
    pub extra_onion_hosts: Vec<String>,
}

/// Process-wide onion discovery table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OnionDiscoveryConfig {
    pub onion_location_enabled: bool,
    pub alt_svc_enabled: bool,
    mappings: BTreeMap<String, OnionMapping>,
    expires_at: Option<i64>,
    fail_closed: bool,
}

/// Machine-readable dump for `GET /api/v1/system` (admin-gated when auth is on).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OnionDiscoveryDump {
    pub onion_location_enabled: bool,
    pub alt_svc_enabled: bool,
    pub mappings: Vec<OnionMapping>,
}

impl OnionDiscoveryConfig {
    /// No mappings. Global header switches default on (emit still needs a map).
    pub fn empty() -> Self {
        Self {
            onion_location_enabled: true,
            alt_svc_enabled: true,
            mappings: BTreeMap::new(),
            expires_at: None,
            fail_closed: false,
        }
    }

    pub fn from_mappings(
        onion_location_enabled: bool,
        alt_svc_enabled: bool,
        mappings: impl IntoIterator<Item = OnionMapping>,
    ) -> Self {
        let mut map = BTreeMap::new();
        for m in mappings {
            map.insert(m.clearnet_host.clone(), m);
        }
        Self {
            onion_location_enabled,
            alt_svc_enabled,
            mappings: map,
            expires_at: None,
            fail_closed: false,
        }
    }

    pub fn lookup(&self, host: &str) -> Option<&OnionMapping> {
        if self.fail_closed {
            return None;
        }
        let key = normalize_clearnet_host(host);
        if key.is_empty() {
            return None;
        }
        self.mappings.get(&key)
    }

    /// Incoming onion Host -> mapping for that v3 (per-site onion root).
    pub fn lookup_by_onion_host(&self, onion_host: &str) -> Option<&OnionMapping> {
        if self.fail_closed {
            return None;
        }
        let key = parse_v3_onion_host(onion_host)?;
        self.mappings
            .values()
            .find(|m| m.onion_host == key || m.extra_onion_hosts.iter().any(|h| h == &key))
    }

    pub fn is_fail_closed(&self) -> bool {
        self.fail_closed
    }

    pub fn mappings(&self) -> impl Iterator<Item = &OnionMapping> {
        self.mappings.values()
    }

    pub fn dump(&self) -> OnionDiscoveryDump {
        OnionDiscoveryDump {
            onion_location_enabled: self.onion_location_enabled,
            alt_svc_enabled: self.alt_svc_enabled,
            mappings: self.mappings.values().cloned().collect(),
        }
    }
}

/// Per-mapping discovery headers: Alt-Svc `ma` lifetime and whether this
/// Host emits Onion-Location and Alt-Svc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnionHeaders {
    pub ma_seconds: u64,
    pub onion_location_enabled: bool,
    pub alt_svc_enabled: bool,
}

/// Table-wide discovery header switches plus per-Host opt-outs.
#[derive(Debug, Clone, Copy)]
pub struct OnionHeaderSwitches<'a> {
    pub onion_location_enabled: bool,
    pub alt_svc_enabled: bool,
    pub location_disabled_hosts: &'a [String],
    pub alt_svc_disabled_hosts: &'a [String],
}

impl OnionMapping {
    /// Build a mapping after validating v3 onion, scheme, port, and protocols.
    /// Returns `None` for invalid input (never panics).
    pub fn try_new(
        clearnet_host: &str,
        onion_host: &str,
        onion_port: u16,
        protocols: Vec<String>,
        onion_scheme: &str,
        headers: OnionHeaders,
    ) -> Option<Self> {
        let OnionHeaders {
            ma_seconds,
            onion_location_enabled,
            alt_svc_enabled,
        } = headers;
        let clearnet_host = normalize_clearnet_host(clearnet_host);
        if clearnet_host.is_empty() || host_is_onion(&clearnet_host) {
            return None;
        }
        let onion_host = parse_v3_onion_host(onion_host)?;
        if onion_port == 0 {
            return None;
        }
        // Legacy auto-derived mappings used 443; served onion HTTP is port 80.
        let onion_port = if onion_port == 443 {
            DEFAULT_ONION_PORT
        } else {
            onion_port
        };
        let onion_scheme = parse_onion_scheme(onion_scheme)?;
        let protocols = sanitize_protocols(protocols);
        if protocols.is_empty() {
            return None;
        }
        let onion_authority = format!("{onion_host}:{onion_port}");
        Some(Self {
            clearnet_host,
            onion_host,
            onion_port,
            protocols,
            onion_scheme: onion_scheme.to_string(),
            ma_seconds,
            onion_authority,
            onion_location_enabled,
            alt_svc_enabled,
            onion_path_prefix: String::new(),
            extra_onion_hosts: Vec::new(),
        })
    }

    /// Auto-derive defaults: port 80, `h2c` + `http/1.1`, ma 60, both headers on.
    ///
    /// Onion-Location is onion root plus the clearnet path. Prefix stays empty
    /// (per-site v3; never `/_o/{host}`).
    pub fn auto_derived(clearnet_host: &str, onion_url: &str) -> Option<Self> {
        let onion_host = parse_v3_onion_host(onion_url)?;
        Self::try_new(
            clearnet_host,
            &onion_host,
            DEFAULT_ONION_PORT,
            vec!["h2c".into(), "http/1.1".into()],
            "http",
            OnionHeaders {
                ma_seconds: DEFAULT_MA_SECONDS,
                onion_location_enabled: true,
                alt_svc_enabled: true,
            },
        )
    }
}

/// v3 onion host: 56 chars of `a-z` / `2-7` plus `.onion`.
/// Accepts a bare host or `http(s)://` URL. Invalid -> `None`.
pub fn parse_v3_onion_host(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    let without_scheme = t
        .strip_prefix("https://")
        .or_else(|| t.strip_prefix("http://"))
        .or_else(|| t.strip_prefix("HTTPS://"))
        .or_else(|| t.strip_prefix("HTTP://"))
        .unwrap_or(t);
    let host_only = without_scheme.split('/').next().unwrap_or(without_scheme);
    let host_only = host_only.split('?').next().unwrap_or(host_only);
    let host_only = host_only.trim().trim_end_matches('.');
    // Onion labels do not use a numeric port in the host field.
    if host_only.contains(':') {
        return None;
    }
    let host = host_only.to_ascii_lowercase();
    let label = host.strip_suffix(".onion")?;
    if label.len() != 56 {
        return None;
    }
    if !label
        .bytes()
        .all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7'))
    {
        return None;
    }
    Some(format!("{label}.onion"))
}

pub fn host_is_onion(host: &str) -> bool {
    host_for_url_authority(host)
        .to_ascii_lowercase()
        .ends_with(".onion")
}

pub fn normalize_clearnet_host(host: &str) -> String {
    host_for_url_authority(host).to_ascii_lowercase()
}

fn parse_onion_scheme(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "http" => Some("http"),
        "https" => Some("https"),
        _ => None,
    }
}

fn sanitize_protocols(protocols: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for p in protocols {
        let t = p.trim().to_ascii_lowercase();
        if t.is_empty() || t.len() > 16 {
            continue;
        }
        if !t
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'/'))
        {
            continue;
        }
        if !out.iter().any(|e| e == &t) {
            out.push(t);
        }
    }
    out
}

/// Public HTTP Hosts that may receive a per-site v3 onion.
///
/// Apex, `www.{apex}`, services, `mta-sts.{apex}`, `status.{apex}`, plus
/// extra static Hosts. Never mail. Never onion names. De-duplicated,
/// insertion order.
#[cfg(test)]
pub fn auto_clearnet_hosts(
    primary_domain: &str,
    services_hostname: &str,
    extra_static_hosts: impl IntoIterator<Item = impl AsRef<str>>,
) -> Vec<String> {
    auto_clearnet_hosts_excluding_mail(primary_domain, services_hostname, extra_static_hosts, &[])
}

/// Same as [`auto_clearnet_hosts`], also skipping extra mail Hosts.
#[cfg(test)]
pub fn auto_clearnet_hosts_excluding_mail(
    primary_domain: &str,
    services_hostname: &str,
    extra_static_hosts: impl IntoIterator<Item = impl AsRef<str>>,
    extra_mail_hosts: &[String],
) -> Vec<String> {
    let mut out = Vec::new();
    let apex = normalize_clearnet_host(primary_domain);
    let mail_block = mail_hosts_blocked(&apex, extra_mail_hosts);
    if !apex.is_empty() && !host_is_onion(&apex) {
        out.push(apex.clone());
        let www = format!("www.{apex}");
        if www != apex {
            out.push(www);
        }
    }
    let services = normalize_clearnet_host(services_hostname);
    if !services.is_empty() && !host_is_onion(&services) && !out.iter().any(|h| h == &services) {
        out.push(services);
    }
    if !apex.is_empty() && !host_is_onion(&apex) {
        let mta = format!("mta-sts.{apex}");
        if !out.iter().any(|h| h == &mta) {
            out.push(mta);
        }
        let status = format!("status.{apex}");
        if !out.iter().any(|h| h == &status) {
            out.push(status);
        }
    }
    for raw in extra_static_hosts {
        let host = normalize_clearnet_host(raw.as_ref());
        if host.is_empty() || host_is_onion(&host) {
            continue;
        }
        if mail_block.iter().any(|m| m == &host) {
            continue;
        }
        if !out.iter().any(|h| h == &host) {
            out.push(host);
        }
    }
    out.into_iter()
        .filter(|h| !mail_block.iter().any(|m| m == h))
        .collect()
}

fn mail_hosts_blocked(apex: &str, extra_mail_hosts: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    if !apex.is_empty() {
        out.push(format!("mail.{apex}"));
    }
    for raw in extra_mail_hosts {
        let host = normalize_clearnet_host(raw);
        if !host.is_empty() && !out.iter().any(|h| h == &host) {
            out.push(host);
        }
    }
    out
}

fn host_is_blocked_mail(host: &str, mail_block: &[String]) -> bool {
    mail_block.iter().any(|m| m == host)
}

/// Distinct v3 onion URL for tests (56-char label; `seed` changes the host).
#[cfg(test)]
pub fn unique_v3_onion_host(seed: u8) -> String {
    let alphabet = b"abcdefghijklmnopqrstuvwxyz234567";
    let mut label = [b'2'; 56];
    label[0] = alphabet[(seed as usize) % alphabet.len()];
    label[1] = alphabet[((seed as usize) / alphabet.len()) % alphabet.len()];
    format!("{}.onion", String::from_utf8_lossy(&label))
}

/// One mapping per Host, each with its own v3 onion. Mail Hosts omitted.
#[cfg(test)]
pub fn per_site_mappings(
    primary_domain: &str,
    services_hostname: &str,
    extra_static_hosts: impl IntoIterator<Item = impl AsRef<str>>,
) -> Vec<OnionMapping> {
    auto_clearnet_hosts(primary_domain, services_hostname, extra_static_hosts)
        .into_iter()
        .enumerate()
        .filter_map(|(i, host)| {
            let onion = unique_v3_onion_host(i as u8);
            OnionMapping::auto_derived(&host, &format!("http://{onion}"))
        })
        .collect()
}

/// Build the table. `onion_url` maps **only** the services hostname (console).
/// Other public Hosts need their own onion in `extra` (map file / sites dir).
/// Sharing one v3 across Hosts is a correlation leak; do not auto-copy it.
#[cfg(test)]
pub fn build_onion_discovery(
    primary_domain: &str,
    services_hostname: &str,
    onion_url: Option<&str>,
    switches: OnionHeaderSwitches<'_>,
    extra: impl IntoIterator<Item = OnionMapping>,
) -> OnionDiscoveryConfig {
    build_onion_discovery_with_mail(
        primary_domain,
        services_hostname,
        onion_url,
        switches,
        extra,
        &[],
    )
}

pub fn build_onion_discovery_with_mail(
    primary_domain: &str,
    services_hostname: &str,
    onion_url: Option<&str>,
    switches: OnionHeaderSwitches<'_>,
    extra: impl IntoIterator<Item = OnionMapping>,
    extra_mail_hosts: &[String],
) -> OnionDiscoveryConfig {
    let OnionHeaderSwitches {
        onion_location_enabled,
        alt_svc_enabled,
        location_disabled_hosts,
        alt_svc_disabled_hosts,
    } = switches;
    let apex = normalize_clearnet_host(primary_domain);
    let mail_block = mail_hosts_blocked(&apex, extra_mail_hosts);
    let services = normalize_clearnet_host(services_hostname);
    let mut mappings = BTreeMap::new();
    for m in extra {
        if host_is_blocked_mail(&m.clearnet_host, &mail_block) {
            continue;
        }
        mappings.insert(m.clearnet_host.clone(), m);
    }
    if let Some(url) = onion_url
        && !services.is_empty()
        && !host_is_blocked_mail(&services, &mail_block)
        && !mappings.contains_key(&services)
        && let Some(m) = OnionMapping::auto_derived(&services, url)
    {
        mappings.insert(m.clearnet_host.clone(), m);
    }
    for host in location_disabled_hosts {
        let key = normalize_clearnet_host(host);
        if let Some(m) = mappings.get_mut(&key) {
            m.onion_location_enabled = false;
        }
    }
    for host in alt_svc_disabled_hosts {
        let key = normalize_clearnet_host(host);
        if let Some(m) = mappings.get_mut(&key) {
            m.alt_svc_enabled = false;
        }
    }
    OnionDiscoveryConfig {
        onion_location_enabled,
        alt_svc_enabled,
        mappings,
        expires_at: None,
        fail_closed: false,
    }
}

/// Load once at process start. Never panics. Invalid map entries are skipped.
///
/// No hot-reload: callers must restart after env / map-file / hostname-file
/// changes (same as PEMs).
pub fn onion_discovery_from_env(
    primary_domain: &str,
    services_hostname: &str,
    onion_url: Option<&str>,
) -> OnionDiscoveryConfig {
    let onion_location_enabled = env_flag("SURMOUNT_ONION_LOCATION_ENABLED", true);
    let alt_svc_enabled = env_flag("SURMOUNT_ONION_ALT_SVC_ENABLED", true);
    let mut extra = load_map_file_extras();
    extra.extend(load_sites_dir_extras());
    extra.extend(load_nickname_published_extras());
    let location_disabled = env_host_list("SURMOUNT_ONION_LOCATION_DISABLED_HOSTS");
    let alt_disabled = env_host_list("SURMOUNT_ONION_ALT_SVC_DISABLED_HOSTS");
    let mut mail_hosts = env_host_list("SURMOUNT_EXTRA_MAIL_HOSTNAMES");
    if let Ok(v) = std::env::var("SURMOUNT_MAIL_HOSTNAME") {
        let h = normalize_clearnet_host(&v);
        if !h.is_empty() {
            mail_hosts.push(h);
        }
    }
    build_onion_discovery_with_mail(
        primary_domain,
        services_hostname,
        onion_url,
        OnionHeaderSwitches {
            onion_location_enabled,
            alt_svc_enabled,
            location_disabled_hosts: &location_disabled,
            alt_svc_disabled_hosts: &alt_disabled,
        },
        extra,
        &mail_hosts,
    )
}

fn env_flag(key: &str, default: bool) -> bool {
    match std::env::var(key) {
        Ok(v) => parse_env_flag_truthy(&v),
        Err(_) => default,
    }
}

fn env_host_list(key: &str) -> Vec<String> {
    match std::env::var(key) {
        Ok(s) => s
            .split(',')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(normalize_clearnet_host)
            .filter(|p| !p.is_empty())
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn load_map_file_extras() -> Vec<OnionMapping> {
    let path = match std::env::var("SURMOUNT_ONION_MAP_FILE") {
        Ok(s) => {
            let t = s.trim();
            if t.is_empty() {
                return Vec::new();
            }
            t.to_string()
        }
        Err(_) => return Vec::new(),
    };
    load_map_file(Path::new(&path))
}

/// Directory of `{clearnet-host}` files whose first line is a v3 onion.
/// `SURMOUNT_ONION_SITES_DIR`. Missing dir is empty (never panics).
fn load_sites_dir_extras() -> Vec<OnionMapping> {
    let path = match std::env::var("SURMOUNT_ONION_SITES_DIR") {
        Ok(s) => {
            let t = s.trim();
            if t.is_empty() {
                return Vec::new();
            }
            t.to_string()
        }
        Err(_) => return Vec::new(),
    };
    load_sites_dir(Path::new(&path))
}

fn nickname_is_safe(nick: &str) -> bool {
    !nick.is_empty()
        && nick
            .bytes()
            .all(|b| matches!(b, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-'))
}

/// `SURMOUNT_ONION_SITE_NICKNAMES_FILE` JSON object host -> Arti nickname,
/// plus `SURMOUNT_ONION_PUBLISHED_HOSTNAMES_DIR`/{nickname} address files.
fn load_nickname_published_extras() -> Vec<OnionMapping> {
    let nick_path = match std::env::var("SURMOUNT_ONION_SITE_NICKNAMES_FILE") {
        Ok(s) => {
            let t = s.trim();
            if t.is_empty() {
                return Vec::new();
            }
            t.to_string()
        }
        Err(_) => return Vec::new(),
    };
    let dir = match std::env::var("SURMOUNT_ONION_PUBLISHED_HOSTNAMES_DIR") {
        Ok(s) => {
            let t = s.trim();
            if t.is_empty() {
                return Vec::new();
            }
            t.to_string()
        }
        Err(_) => return Vec::new(),
    };
    let contents = match std::fs::read_to_string(&nick_path) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let parsed: BTreeMap<String, String> = match serde_json::from_str(&contents) {
        Ok(v) => v,
        Err(err) => {
            tracing::warn!(
                path = %nick_path,
                error = %err,
                "SURMOUNT_ONION_SITE_NICKNAMES_FILE is not valid JSON; skipping"
            );
            return Vec::new();
        }
    };
    let dir = Path::new(&dir);
    let mut out = Vec::new();
    for (host, nick) in parsed {
        if !nickname_is_safe(&nick) {
            continue;
        }
        let p = dir.join(&nick);
        let Some(url) = onion_url_from_file(&p) else {
            continue;
        };
        if let Some(m) = OnionMapping::auto_derived(&host, &url) {
            out.push(m);
        }
    }
    out
}

fn load_sites_dir(dir: &Path) -> Vec<OnionMapping> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return Vec::new(),
    };
    let mut out = Vec::new();
    let mut seen = 0usize;
    for ent in entries.flatten() {
        if seen >= 128 {
            break;
        }
        let p = ent.path();
        let ft = match ent.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        if !ft.is_file() {
            continue;
        }
        seen += 1;
        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if name.starts_with('.') {
            continue;
        }
        let host = normalize_clearnet_host(name);
        if host.is_empty() || host_is_onion(&host) {
            continue;
        }
        let Some(url) = onion_url_from_file(&p) else {
            continue;
        };
        if let Some(m) = OnionMapping::auto_derived(&host, &url) {
            out.push(m);
        }
    }
    out
}

#[derive(Debug, Deserialize)]
struct OnionMapFile {
    #[serde(default = "default_true")]
    onion_location_enabled: Option<bool>,
    #[serde(default)]
    alt_svc_enabled: Option<bool>,
    #[serde(default)]
    mappings: Vec<OnionMapFileEntry>,
}

fn default_true() -> Option<bool> {
    Some(true)
}

#[derive(Debug, Deserialize)]
struct OnionMapFileEntry {
    clearnet_host: Option<String>,
    onion_host: Option<String>,
    hostname_file: Option<String>,
    onion_port: Option<u16>,
    #[serde(default)]
    protocols: Option<Vec<String>>,
    onion_scheme: Option<String>,
    ma_seconds: Option<u64>,
    onion_location_enabled: Option<bool>,
    alt_svc_enabled: Option<bool>,
}

fn load_map_file(path: &Path) -> Vec<OnionMapping> {
    let contents = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(err) => {
            tracing::warn!(
                path = %path.display(),
                error = %err,
                "SURMOUNT_ONION_MAP_FILE unreadable; skipping extra mappings"
            );
            return Vec::new();
        }
    };
    let parsed: OnionMapFile = match serde_json::from_str(&contents) {
        Ok(v) => v,
        Err(err) => {
            tracing::warn!(
                path = %path.display(),
                error = %err,
                "SURMOUNT_ONION_MAP_FILE is not valid JSON; skipping extra mappings"
            );
            return Vec::new();
        }
    };
    let file_ol = parsed.onion_location_enabled.unwrap_or(true);
    let file_alt = parsed.alt_svc_enabled.unwrap_or(true);
    let mut out = Vec::new();
    for entry in parsed.mappings {
        let Some(host) = entry.clearnet_host.as_deref() else {
            continue;
        };
        let onion_from_file = entry
            .hostname_file
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .and_then(|p| onion_url_from_file(Path::new(p)));
        let onion = match (entry.onion_host.as_deref(), onion_from_file.as_deref()) {
            (Some(h), _) if !h.trim().is_empty() => h.to_string(),
            (_, Some(url)) => url.to_string(),
            _ => continue,
        };
        let protocols = entry
            .protocols
            .unwrap_or_else(|| vec!["h2c".into(), "http/1.1".into()]);
        let scheme = entry.onion_scheme.as_deref().unwrap_or("http");
        let Some(mapping) = OnionMapping::try_new(
            host,
            &onion,
            entry.onion_port.unwrap_or(DEFAULT_ONION_PORT),
            protocols,
            scheme,
            OnionHeaders {
                ma_seconds: entry.ma_seconds.unwrap_or(DEFAULT_MA_SECONDS),
                onion_location_enabled: entry.onion_location_enabled.unwrap_or(true) && file_ol,
                alt_svc_enabled: entry.alt_svc_enabled.unwrap_or(true) && file_alt,
            },
        ) else {
            tracing::warn!(
                clearnet_host = %redact_onion_in_text(host),
                "skipping invalid onion discovery map entry"
            );
            continue;
        };
        out.push(mapping);
    }
    out
}

pub fn onion_location_value(mapping: &OnionMapping, uri: &Uri) -> Option<String> {
    let path = uri.path();
    let path = if path.is_empty() { "/" } else { path };
    let prefix = mapping.onion_path_prefix.trim_end_matches('/');
    let mut loc = format!(
        "{}://{}{}{}",
        mapping.onion_scheme, mapping.onion_host, prefix, path
    );
    if let Some(q) = uri.query().filter(|q| !q.is_empty()) {
        loc.push('?');
        loc.push_str(q);
    }
    if loc.contains('\r') || loc.contains('\n') || loc.contains('\0') {
        return None;
    }
    Some(loc)
}

/// Shared `/_o/{host}` path rewrite is gone (it correlated sites on one onion).
/// Kept as a named None so leftover bookmarks are not a discovery path.
#[cfg(test)]
pub fn match_onion_vhost_rewrite(
    _path: &str,
    _cfg: &OnionDiscoveryConfig,
) -> Option<(String, String)> {
    None
}

/// Onion request Host -> that site's clearnet Host (per-site v3).
pub fn match_onion_host_rewrite(request_host: &str, cfg: &OnionDiscoveryConfig) -> Option<String> {
    cfg.lookup_by_onion_host(request_host)
        .map(|m| m.clearnet_host.clone())
}

/// Replace URI path, keep query. `new_path` must start with `/`.
#[cfg(test)]
pub fn rewrite_uri_path_keep_query(uri: &Uri, new_path: &str) -> Option<Uri> {
    if !new_path.starts_with('/') || new_path.contains('\r') || new_path.contains('\n') {
        return None;
    }
    let pq = match uri.query().filter(|q| !q.is_empty()) {
        Some(q) => format!("{new_path}?{q}"),
        None => new_path.to_string(),
    };
    let path_and_query: PathAndQuery = pq.parse().ok()?;
    // Always origin-form. Keeping scheme/authority (HTTP/2 `:authority` or
    // absolute-form) makes Axum miss `/.well-known/...` routes after rewrite.
    let mut origin = uri.clone().into_parts();
    origin.scheme = None;
    origin.authority = None;
    origin.path_and_query = Some(path_and_query);
    Uri::from_parts(origin).ok()
}

/// Rewrite closed onion virtual port 443 to served HTTP port 80.
/// Clearnet `h3=":443"` is unchanged: it has no `.onion:` prefix.
pub(crate) fn rewrite_closed_onion_alt_svc_port(value: &str) -> String {
    value.replace(".onion:443", ".onion:80")
}

/// Append an Alt-Svc token (comma-separated) so clearnet h3 and onion h2 coexist.
pub(crate) fn merge_alt_svc_token(headers: &mut HeaderMap, extra: &str) -> bool {
    if extra.is_empty() || extra.contains('\n') || extra.contains('\r') {
        return false;
    }
    let extra = rewrite_closed_onion_alt_svc_port(extra);
    let merged = match headers.get(&ALT_SVC).and_then(|v| v.to_str().ok()) {
        Some(existing) if !existing.trim().is_empty() => {
            format!("{}, {extra}", rewrite_closed_onion_alt_svc_port(existing))
        }
        _ => extra,
    };
    let Ok(hv) = HeaderValue::from_str(&merged) else {
        return false;
    };
    headers.insert(ALT_SVC.clone(), hv);
    true
}

pub fn alt_svc_value(mapping: &OnionMapping) -> Option<String> {
    if mapping.protocols.is_empty() {
        return None;
    }
    let authority = &mapping.onion_authority;
    if authority.contains('"') || authority.contains('\\') || authority.contains('\n') {
        return None;
    }
    let mut parts = Vec::with_capacity(mapping.protocols.len());
    for proto in &mapping.protocols {
        parts.push(format!(
            "{proto}=\"{authority}\"; ma={}",
            mapping.ma_seconds
        ));
    }
    Some(parts.join(", "))
}

pub fn discovery_eligible(
    listen_is_https: bool,
    cleartext_socket: bool,
    host: &str,
    status: StatusCode,
) -> bool {
    if !listen_is_https || cleartext_socket {
        return false;
    }
    if host_is_onion(host) {
        return false;
    }
    let code = status.as_u16();
    (200..400).contains(&code)
}

/// Log fields for a successful injection (onions redacted).
pub fn onion_discovery_trace_fields(clearnet_host: &str, onion_host: &str) -> (String, String) {
    (
        redact_onion_in_text(clearnet_host),
        redact_onion_in_text(onion_host),
    )
}

/// Insert Onion-Location and/or Alt-Svc when eligible. Never panics.
/// Returns true when at least one header was written.
pub fn apply_onion_discovery_headers(
    headers: &mut HeaderMap,
    cfg: &OnionDiscoveryConfig,
    listen_is_https: bool,
    cleartext_socket: bool,
    host: &str,
    uri: &Uri,
    status: StatusCode,
) -> bool {
    if !discovery_eligible(listen_is_https, cleartext_socket, host, status) {
        return false;
    }
    let Some(mapping) = cfg.lookup(host) else {
        return false;
    };
    let emit_ol = cfg.onion_location_enabled && mapping.onion_location_enabled;
    let emit_alt = cfg.alt_svc_enabled && mapping.alt_svc_enabled;
    if !emit_ol && !emit_alt {
        return false;
    }

    let mut injected = false;
    if emit_ol
        && let Some(val) = onion_location_value(mapping, uri)
        && let Ok(hv) = HeaderValue::from_str(&val)
    {
        headers.insert(ONION_LOCATION.clone(), hv);
        injected = true;
    }
    if emit_alt
        && let Some(val) = alt_svc_value(mapping)
        && merge_alt_svc_token(headers, &val)
    {
        injected = true;
    }
    if injected {
        let (clearnet, onion) = onion_discovery_trace_fields(host, &mapping.onion_host);
        tracing::debug!(
            clearnet_host = %clearnet,
            onion_host = %onion,
            "onion_discovery_headers"
        );
    }
    injected
}

/// Signed-directory record used by HA reload tests and [`signed_directory_json`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectoryRecordSpec {
    pub node: String,
    pub onion: String,
    pub clearnet_hosts: Vec<String>,
    pub virtual_port: u16,
    pub protocol: String,
    pub restricted: bool,
}

/// Public-pin wrapper around [`surmount_ha_contracts::TrustStore`].
///
/// Host startup uses [`load_host_ha_trust`] (fail-closed). [`TrustStore::ha_fixture`]
/// is the test helper: env `SURMOUNT_HA_TRUST_STORE` when set, otherwise empty
/// pins. Empty keys are rejected by [`load_host_ha_trust_from_path`].
/// [`start_onion_discovery`] never loads `{directory}/trust.json` as a fallback.
/// This type never holds a private key. Never prints key bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TrustStore(surmount_ha_contracts::TrustStore);

impl TrustStore {
    /// Public-pin loader. Name kept so `main.rs` still compiles.
    pub fn ha_fixture() -> Self {
        match std::env::var("SURMOUNT_HA_TRUST_STORE") {
            Ok(path) if !path.is_empty() => {
                load_trust_file(Path::new(&path)).unwrap_or_else(Self::empty)
            }
            _ => Self::empty(),
        }
    }

    pub fn empty() -> Self {
        Self(surmount_ha_contracts::TrustStore::empty())
    }

    pub fn public_key(&self, node: NodeId) -> Option<&str> {
        self.0.public_key(node)
    }

    fn keys_empty(&self) -> bool {
        self.0.keys.is_empty()
    }
}

/// Host HA public pins from an explicit environment lookup. Loads
/// `SURMOUNT_HA_TRUST_STORE` or `{DEFAULT_ONION_DIRECTORY}/trust.json`.
/// Missing, invalid, or empty-keys trust fails closed. Never loads
/// `{directory}/trust.json` as a fallback for empty pins. Never prints key
/// bytes. Host keys stay on the host.
pub fn load_host_ha_trust_from_env_map(
    get_env: impl Fn(&str) -> Option<String>,
) -> Result<TrustStore, String> {
    let env_path = get_env("SURMOUNT_HA_TRUST_STORE")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let path = match env_path {
        Some(p) => PathBuf::from(p),
        None => Path::new(surmount_management_ui::pg::DEFAULT_ONION_DIRECTORY).join("trust.json"),
    };
    load_host_ha_trust_from_path(&path)
}

/// Host HA public pins. Loads `SURMOUNT_HA_TRUST_STORE` or
/// `{DEFAULT_ONION_DIRECTORY}/trust.json`. Missing, invalid, or empty-keys
/// trust fails closed. Never loads `{directory}/trust.json` as a fallback for
/// empty pins. Never prints key bytes. Host keys stay on the host.
pub fn load_host_ha_trust() -> Result<TrustStore, String> {
    load_host_ha_trust_from_env_map(|k| std::env::var(k).ok())
}

/// Testable host-trust loader. Missing file, invalid JSON, and empty keys fail
/// closed. Never prints key bytes (errors omit file contents). Never loads
/// `{directory}/trust.json` as a fallback for empty pins.
pub fn load_host_ha_trust_from_path(path: &Path) -> Result<TrustStore, String> {
    if path_looks_like_secret(path) {
        return Err(
            "HA public-pin trust path refused (looks like a secret path; fail-closed; never prints key bytes)"
                .into(),
        );
    }
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(_) => {
            return Err(
                "HA public-pin trust file is missing or unreadable (fail-closed; never prints key bytes)"
                    .into(),
            );
        }
    };
    if looks_like_pem_private(&raw) {
        return Err(
            "HA public-pin trust file looks like a private key (fail-closed; never prints key bytes)"
                .into(),
        );
    }
    let trust = serde_json::from_str::<surmount_ha_contracts::TrustStore>(&raw)
        .map(TrustStore)
        .map_err(|_| {
            "HA public-pin trust file is not valid JSON (fail-closed; never prints key bytes)"
                .to_string()
        })?;
    if trust.keys_empty() {
        return Err(
            "HA public-pin trust file has empty keys (fail-closed; never prints key bytes)".into(),
        );
    }
    Ok(trust)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct NodeDirectoryPayload {
    node: NodeId,
    records: Vec<NodeDirectoryRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct NodeDirectoryRecord {
    node: NodeId,
    service: String,
    onion: String,
    endpoints: Vec<NodeDirectoryEndpoint>,
    clearnet_hosts: Vec<String>,
    restricted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct NodeDirectoryEndpoint {
    virtual_port: u16,
    protocol: String,
}

fn path_looks_like_secret(path: &Path) -> bool {
    let s = path.to_string_lossy();
    s.contains("signing.key") || s.contains("arti-directory")
}

fn looks_like_pem_private(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    lower.contains("begin") && lower.contains("private key")
}

fn load_trust_file(path: &Path) -> Option<TrustStore> {
    if path_looks_like_secret(path) {
        return None;
    }
    let raw = std::fs::read_to_string(path).ok()?;
    if looks_like_pem_private(&raw) {
        return None;
    }
    serde_json::from_str::<surmount_ha_contracts::TrustStore>(&raw)
        .ok()
        .map(TrustStore)
}

fn resolve_trust(trust: TrustStore, _directory: &Path) -> TrustStore {
    // Reject empty host trust by keeping it empty. Never load
    // directory/trust.json as a fallback. Host startup already fail-closed
    // via load_host_ha_trust_from_path.
    trust
}

fn parse_node_id(raw: &str) -> Result<NodeId, String> {
    match raw {
        "surmount-1" => Ok(NodeId::Surmount1),
        "surmount-2" => Ok(NodeId::Surmount2),
        "surmount-witness" => Ok(NodeId::Witness),
        other => Err(format!("unknown node {other}")),
    }
}

fn key_id_hex(public: &[u8]) -> String {
    let digest = Sha256::digest(public);
    hex_lower(&digest)
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn envelope_canonical_bytes(envelope: &SignedEnvelope) -> Vec<u8> {
    let schema = envelope.schema.to_string();
    let sequence = envelope.sequence.to_string();
    let epoch = envelope.epoch.0.to_string();
    let issued = envelope.issued_at.to_string();
    let expires = envelope.expires_at.to_string();
    let node = envelope.node.as_str();
    let fields: [&[u8]; 10] = [
        SIGNED_ENVELOPE_DOMAIN.as_bytes(),
        schema.as_bytes(),
        envelope.key_id.as_bytes(),
        node.as_bytes(),
        sequence.as_bytes(),
        epoch.as_bytes(),
        issued.as_bytes(),
        expires.as_bytes(),
        envelope.payload_type.as_bytes(),
        envelope.payload.as_bytes(),
    ];
    let mut out = Vec::new();
    for field in fields {
        let len = u32::try_from(field.len()).unwrap_or(u32::MAX);
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(field);
    }
    out
}

fn verify_envelope(trust: &TrustStore, env: &SignedEnvelope, now: i64) -> Result<(), String> {
    if env.schema != SIGNED_ENVELOPE_SCHEMA {
        return Err(format!("unsupported envelope schema {}", env.schema));
    }
    if now > env.expires_at {
        return Err("envelope expired".into());
    }
    if env.issued_at > now.saturating_add(MAX_FUTURE_SKEW_SECS) {
        return Err("issued_at is more than 30 seconds in the future".into());
    }
    let Some(pin_b64) = trust.public_key(env.node) else {
        return Err("directory signing key is not pinned to the claimed node".into());
    };
    let vk_bytes = B64_STANDARD
        .decode(pin_b64.as_bytes())
        .map_err(|e| format!("pinned public key base64: {e}"))?;
    let vk_arr: [u8; 32] = vk_bytes
        .as_slice()
        .try_into()
        .map_err(|_| "pinned public key must be 32 bytes".to_string())?;
    if key_id_hex(&vk_arr) != env.key_id {
        return Err("key_id does not match SHA-256 of the pinned public key".into());
    }
    let verifying = VerifyingKey::from_bytes(&vk_arr).map_err(|e| format!("verifying key: {e}"))?;
    let sig_bytes = B64_STANDARD
        .decode(env.signature.as_bytes())
        .map_err(|e| format!("signature base64: {e}"))?;
    let sig_arr: [u8; 64] = sig_bytes
        .as_slice()
        .try_into()
        .map_err(|_| "signature must be 64 bytes".to_string())?;
    let signature = Signature::from_bytes(&sig_arr);
    verifying
        .verify(&envelope_canonical_bytes(env), &signature)
        .map_err(|_| "envelope signature mismatch".to_string())?;
    Ok(())
}

fn records_from_payload(payload: &str) -> Result<Vec<DirectoryRecordSpec>, String> {
    let dir: NodeDirectoryPayload =
        serde_json::from_str(payload).map_err(|e| format!("node directory payload: {e}"))?;
    Ok(dir
        .records
        .into_iter()
        .map(|r| {
            let (virtual_port, protocol) = r
                .endpoints
                .first()
                .map(|e| (e.virtual_port, e.protocol.clone()))
                .unwrap_or_else(|| (DEFAULT_ONION_PORT, "http".into()));
            DirectoryRecordSpec {
                node: r.node.as_str().to_string(),
                onion: r.onion,
                clearnet_hosts: r.clearnet_hosts,
                virtual_port,
                protocol,
                restricted: r.restricted,
            }
        })
        .collect())
}

/// Parsed public directory after Ed25519 `SignedEnvelope` verify.
struct VerifiedDirectoryFile {
    expires_at: i64,
    records: Vec<DirectoryRecordSpec>,
}

fn parse_directory_envelopes(raw: &str) -> Result<Vec<SignedEnvelope>, String> {
    if looks_like_pem_private(raw) {
        return Err("directory looks like a private key".into());
    }
    if let Ok(env) = serde_json::from_str::<SignedEnvelope>(raw) {
        return Ok(vec![env]);
    }
    match serde_json::from_str::<OnionDirectoryBundle>(raw) {
        Ok(bundle) => {
            let mut envelopes = bundle.nodes;
            envelopes.push(bundle.routing);
            Ok(envelopes)
        }
        Err(e) => Err(format!("directory json: {e}")),
    }
}

/// Canonical Ed25519 verify of a public `directory.json` (`SignedEnvelope` or
/// `OnionDirectoryBundle`) against [`TrustStore`] pins. Never reads a secret.
fn verify_signed_directory(trust: &TrustStore, raw: &str) -> Result<VerifiedDirectoryFile, String> {
    let envelopes = parse_directory_envelopes(raw)?;
    if envelopes.is_empty() {
        return Err("directory has no node envelopes".into());
    }
    let mut records = Vec::new();
    let mut expires_at: Option<i64> = None;
    let mut saw_node_directory = false;
    for env in &envelopes {
        // Signature, schema, pin, and key_id only. Load applies wall-clock expiry.
        verify_envelope(trust, env, env.issued_at)?;
        if env.payload_type != PAYLOAD_NODE_DIRECTORY {
            continue;
        }
        saw_node_directory = true;
        records.extend(records_from_payload(&env.payload)?);
        expires_at = Some(match expires_at {
            Some(prev) => prev.min(env.expires_at),
            None => env.expires_at,
        });
    }
    if !saw_node_directory {
        return Err("directory has no node_directory envelopes".into());
    }
    Ok(VerifiedDirectoryFile {
        expires_at: expires_at.unwrap_or(0),
        records,
    })
}

#[cfg(test)]
pub fn mint_directory_signing_key() -> SigningKey {
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).expect("entropy");
    SigningKey::from_bytes(&seed)
}

#[cfg(test)]
pub fn public_pin_trust(signing: &SigningKey) -> TrustStore {
    let b64 = B64_STANDARD.encode(signing.verifying_key().as_bytes());
    let mut keys = BTreeMap::new();
    keys.insert(NodeId::Surmount1, b64.clone());
    keys.insert(NodeId::Surmount2, b64);
    TrustStore(surmount_ha_contracts::TrustStore {
        keys,
        operator_key: None,
    })
}

#[cfg(test)]
pub fn write_trust_json(dir: &Path, trust: &TrustStore) {
    std::fs::create_dir_all(dir).expect("trust dir");
    let json = serde_json::to_string(trust).expect("trust json");
    std::fs::write(dir.join("trust.json"), json).expect("write trust.json");
}

/// Encode a signed `directory.json` envelope for tests.
#[cfg(test)]
pub fn signed_directory_json(
    signing: &SigningKey,
    issued_at: i64,
    expires_at: i64,
    records: &[DirectoryRecordSpec],
) -> Result<String, String> {
    let node = records
        .first()
        .map(|r| parse_node_id(&r.node))
        .transpose()?
        .unwrap_or(NodeId::Surmount1);
    let payload_records: Result<Vec<NodeDirectoryRecord>, String> = records
        .iter()
        .map(|r| {
            Ok(NodeDirectoryRecord {
                node: parse_node_id(&r.node)?,
                service: "http".to_string(),
                onion: r.onion.clone(),
                endpoints: vec![NodeDirectoryEndpoint {
                    virtual_port: r.virtual_port,
                    protocol: r.protocol.clone(),
                }],
                clearnet_hosts: r.clearnet_hosts.clone(),
                restricted: r.restricted,
            })
        })
        .collect();
    let payload = NodeDirectoryPayload {
        node,
        records: payload_records?,
    };
    let payload_json = serde_json::to_string(&payload).map_err(|e| format!("payload json: {e}"))?;
    let key_id = key_id_hex(signing.verifying_key().as_bytes());
    let mut envelope = SignedEnvelope {
        schema: SIGNED_ENVELOPE_SCHEMA,
        key_id,
        node,
        sequence: 1,
        epoch: Epoch(1),
        issued_at,
        expires_at,
        payload_type: PAYLOAD_NODE_DIRECTORY.to_string(),
        payload: payload_json,
        signature: String::new(),
    };
    let sig = signing.sign(&envelope_canonical_bytes(&envelope));
    envelope.signature = B64_STANDARD.encode(sig.to_bytes());
    serde_json::to_string(&envelope).map_err(|e| format!("encode directory: {e}"))
}

fn insert_directory_mapping(
    mappings: &mut BTreeMap<String, OnionMapping>,
    spec: &DirectoryRecordSpec,
) -> Result<(), String> {
    if spec.restricted {
        return Ok(());
    }
    let onion =
        parse_v3_onion_host(&spec.onion).ok_or_else(|| "invalid onion in directory".to_string())?;
    let protocols = vec!["h2c".to_string(), "http/1.1".to_string()];
    for host in &spec.clearnet_hosts {
        let Some(mapping) = OnionMapping::try_new(
            host,
            &onion,
            spec.virtual_port,
            protocols.clone(),
            &spec.protocol,
            OnionHeaders {
                ma_seconds: DEFAULT_MA_SECONDS,
                onion_location_enabled: true,
                alt_svc_enabled: true,
            },
        ) else {
            return Err("invalid directory mapping".into());
        };
        let key = mapping.clearnet_host.clone();
        if let Some(existing) = mappings.get_mut(&key) {
            if existing.onion_port != mapping.onion_port {
                return Err("directory port mismatch for host".into());
            }
            let new_onion = mapping.onion_host;
            if existing.onion_host == new_onion
                || existing.extra_onion_hosts.iter().any(|h| h == &new_onion)
            {
                continue;
            }
            if spec.node == "surmount-1" {
                existing.extra_onion_hosts.push(existing.onion_host.clone());
                existing.onion_host = new_onion.clone();
                existing.onion_authority = format!("{new_onion}:{}", existing.onion_port);
            } else {
                existing.extra_onion_hosts.push(new_onion);
            }
        } else {
            mappings.insert(key, mapping);
        }
    }
    Ok(())
}

fn load_signed_directory(
    dir: &Path,
    trust: &TrustStore,
    now: i64,
) -> Result<OnionDiscoveryConfig, String> {
    let path = dir.join("directory.json");
    let raw =
        std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let file = verify_signed_directory(trust, &raw)?;
    if now >= file.expires_at {
        return Err("directory expired".into());
    }
    let mut mappings = BTreeMap::new();
    for spec in &file.records {
        insert_directory_mapping(&mut mappings, spec)?;
    }
    Ok(OnionDiscoveryConfig {
        onion_location_enabled: true,
        alt_svc_enabled: true,
        mappings,
        expires_at: Some(file.expires_at),
        fail_closed: false,
    })
}

fn fail_closed_config(expires_at: Option<i64>) -> OnionDiscoveryConfig {
    OnionDiscoveryConfig {
        onion_location_enabled: true,
        alt_svc_enabled: true,
        mappings: BTreeMap::new(),
        expires_at,
        fail_closed: true,
    }
}

/// Hot-reload handle for the signed onion directory.
pub struct OnionDiscoveryHandle {
    inner: RwLock<Arc<OnionDiscoveryConfig>>,
    directory: PathBuf,
    trust: TrustStore,
    invalid_reload_count: AtomicU64,
    last_mtime_ns: AtomicU64,
    last_reload_error: Mutex<Option<String>>,
    stop: AtomicBool,
    #[cfg(test)]
    now_unix: Mutex<Option<i64>>,
}

impl OnionDiscoveryHandle {
    pub fn snapshot(&self) -> Arc<OnionDiscoveryConfig> {
        self.reload_if_mtime_changed();
        self.current_locked()
    }

    pub fn current(&self) -> Arc<OnionDiscoveryConfig> {
        self.snapshot()
    }

    fn current_locked(&self) -> Arc<OnionDiscoveryConfig> {
        let now = self.now();
        let stored = self.inner.read().unwrap_or_else(|e| e.into_inner()).clone();
        if stored.fail_closed {
            return stored;
        }
        if let Some(exp) = stored.expires_at
            && now >= exp
        {
            return Arc::new(fail_closed_config(stored.expires_at));
        }
        stored
    }

    fn reload_from_disk(&self) -> Result<(), String> {
        let path = self.directory.join("directory.json");
        if !path.exists() {
            return Ok(());
        }
        let now = self.now();
        match load_signed_directory(&self.directory, &self.trust, now) {
            Ok(cfg) => {
                *self.inner.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(cfg);
                *self
                    .last_reload_error
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = None;
                Ok(())
            }
            Err(err) => {
                self.invalid_reload_count.fetch_add(1, Ordering::Relaxed);
                *self
                    .last_reload_error
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = Some(err.clone());
                Err(err)
            }
        }
    }

    fn reload_if_mtime_changed(&self) {
        let mtime = directory_mtime_ns(&self.directory);
        if mtime == 0 {
            return;
        }
        let prev = self.last_mtime_ns.load(Ordering::Relaxed);
        if prev == mtime {
            return;
        }
        let _ = self.reload_from_disk();
        self.last_mtime_ns.store(mtime, Ordering::Relaxed);
    }

    pub fn invalid_reload_count(&self) -> u64 {
        self.invalid_reload_count.load(Ordering::Relaxed)
    }

    pub fn last_reload_error(&self) -> Option<String> {
        self.last_reload_error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    #[cfg(test)]
    pub fn set_now_unix(&self, t: i64) {
        *self.now_unix.lock().unwrap_or_else(|e| e.into_inner()) = Some(t);
    }

    fn now(&self) -> i64 {
        #[cfg(test)]
        {
            if let Some(t) = *self.now_unix.lock().unwrap_or_else(|e| e.into_inner()) {
                return t;
            }
        }
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }
}

impl Drop for OnionDiscoveryHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn directory_mtime_ns(dir: &Path) -> u64 {
    std::fs::metadata(dir.join("directory.json"))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

/// Start a reloadable discovery handle. Loads `{directory}/directory.json`
/// immediately and reloads when that file's mtime changes. Never loads
/// `{directory}/trust.json` as a fallback for empty host trust.
pub fn start_onion_discovery(
    initial: OnionDiscoveryConfig,
    directory: PathBuf,
    trust: TrustStore,
) -> Arc<OnionDiscoveryHandle> {
    let trust = resolve_trust(trust, &directory);
    let handle = Arc::new(OnionDiscoveryHandle {
        inner: RwLock::new(Arc::new(initial)),
        directory,
        trust,
        invalid_reload_count: AtomicU64::new(0),
        last_mtime_ns: AtomicU64::new(0),
        last_reload_error: Mutex::new(None),
        stop: AtomicBool::new(false),
        #[cfg(test)]
        now_unix: Mutex::new(None),
    });
    let _ = handle.reload_from_disk();
    handle
        .last_mtime_ns
        .store(directory_mtime_ns(&handle.directory), Ordering::Relaxed);
    let watcher = Arc::downgrade(&handle);
    let _ = std::thread::Builder::new()
        .name("onion-discovery-reload".into())
        .spawn(move || {
            loop {
                let Some(handle) = watcher.upgrade() else {
                    break;
                };
                if handle.stop.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
                handle.reload_if_mtime_changed();
            }
        });
    handle
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const FIXTURE_ONION: &str =
        "abcdefghijklmnopqrstuvwxyz234567abcdefghijklmnopqrstuvwx.onion";

    fn fixture_url() -> String {
        format!("http://{FIXTURE_ONION}")
    }

    fn mapping() -> OnionMapping {
        OnionMapping::auto_derived("example.test", &fixture_url()).unwrap()
    }

    #[test]
    fn parse_v3_rejects_short_long_and_bad_charset() {
        assert!(parse_v3_onion_host("not-an-onion").is_none());
        assert!(parse_v3_onion_host("abc.onion").is_none());
        let mut bad = "a".repeat(56);
        bad.push_str(".onion");
        // 'a' is fine; use '1' (not in base32 onion alphabet).
        let bad_charset = format!("{}1.onion", "a".repeat(55));
        assert!(parse_v3_onion_host(&bad_charset).is_none());
        assert!(parse_v3_onion_host(&format!("{FIXTURE_ONION}.evil")).is_none());
        assert_eq!(
            parse_v3_onion_host(&format!("https://{FIXTURE_ONION}/path")),
            Some(FIXTURE_ONION.to_string())
        );
    }

    #[test]
    fn try_new_rejects_port_zero_and_empty_protocols() {
        assert!(
            OnionMapping::try_new(
                "example.test",
                FIXTURE_ONION,
                0,
                vec!["h2".into()],
                "http",
                OnionHeaders {
                    ma_seconds: 60,
                    onion_location_enabled: true,
                    alt_svc_enabled: true
                }
            )
            .is_none()
        );
        assert!(
            OnionMapping::try_new(
                "example.test",
                FIXTURE_ONION,
                443,
                vec![],
                "http",
                OnionHeaders {
                    ma_seconds: 60,
                    onion_location_enabled: true,
                    alt_svc_enabled: true
                }
            )
            .is_none()
        );
        assert!(
            OnionMapping::try_new(
                "example.test",
                FIXTURE_ONION,
                443,
                vec!["h2".into()],
                "ftp",
                OnionHeaders {
                    ma_seconds: 60,
                    onion_location_enabled: true,
                    alt_svc_enabled: true
                }
            )
            .is_none()
        );
    }

    /// Named contract: try_new remaps legacy onion port 443 to served port 80.
    #[test]
    fn try_new_remaps_legacy_onion_port_443_to_80() {
        let mapping = OnionMapping::try_new(
            "example.test",
            FIXTURE_ONION,
            443,
            vec!["h2c".into(), "http/1.1".into()],
            "http",
            OnionHeaders {
                ma_seconds: 60,
                onion_location_enabled: true,
                alt_svc_enabled: true,
            },
        )
        .expect("legacy 443 remaps to 80");
        assert_eq!(mapping.onion_port, 80);
        assert_eq!(mapping.onion_authority, format!("{FIXTURE_ONION}:80"));
        let alt = alt_svc_value(&mapping).expect("alt-svc");
        assert!(!alt.contains(":443"), "must not advertise 443: {alt}");
        assert!(
            alt.contains(&format!("{FIXTURE_ONION}:80")),
            "must advertise served onion port 80: {alt}"
        );
        let uri: Uri = "/".parse().unwrap();
        let loc = onion_location_value(&mapping, &uri).expect("Onion-Location");
        assert!(
            !loc.contains(":443"),
            "Onion-Location must not advertise 443: {loc}"
        );
    }

    #[test]
    fn auto_clearnet_hosts_apex_www_and_services() {
        let hosts = auto_clearnet_hosts("Example.TEST", "services.example.test", &[] as &[&str]);
        assert_eq!(
            hosts,
            vec![
                "example.test".to_string(),
                "www.example.test".to_string(),
                "services.example.test".to_string(),
                "mta-sts.example.test".to_string(),
                "status.example.test".to_string(),
            ]
        );
    }

    #[test]
    fn auto_clearnet_hosts_includes_extra_static_not_mail() {
        let hosts = auto_clearnet_hosts(
            "example.test",
            "services.example.test",
            ["extra.test", "www.extra.test", "mail.example.test"],
        );
        assert!(hosts.contains(&"extra.test".to_string()));
        assert!(hosts.contains(&"www.extra.test".to_string()));
        assert!(hosts.contains(&"mta-sts.example.test".to_string()));
        assert!(hosts.contains(&"status.example.test".to_string()));
        assert!(
            !hosts.contains(&"mail.example.test".to_string()),
            "mail is not a public site and must not auto-map: {hosts:?}"
        );
    }

    /// Named contract: two public Hosts emit two different Onion-Location
    /// onion hostnames, each at that Host's onion root (not `/_o/{host}`).
    #[test]
    fn two_hosts_emit_distinct_onion_location_roots() {
        const ONION_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion";
        const ONION_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.onion";
        let extra = vec![
            OnionMapping::try_new(
                "example.test",
                ONION_A,
                DEFAULT_ONION_PORT,
                vec!["h2".into()],
                "http",
                OnionHeaders {
                    ma_seconds: DEFAULT_MA_SECONDS,
                    onion_location_enabled: true,
                    alt_svc_enabled: true,
                },
            )
            .unwrap(),
            OnionMapping::try_new(
                "www.example.test",
                ONION_B,
                DEFAULT_ONION_PORT,
                vec!["h2".into()],
                "http",
                OnionHeaders {
                    ma_seconds: DEFAULT_MA_SECONDS,
                    onion_location_enabled: true,
                    alt_svc_enabled: true,
                },
            )
            .unwrap(),
        ];
        let cfg = build_onion_discovery(
            "example.test",
            "services.example.test",
            None,
            OnionHeaderSwitches {
                onion_location_enabled: true,
                alt_svc_enabled: true,
                location_disabled_hosts: &[],
                alt_svc_disabled_hosts: &[],
            },
            extra,
        );
        let apex = cfg.lookup("example.test").expect("apex mapped");
        let www = cfg.lookup("www.example.test").expect("www mapped");
        assert_ne!(
            apex.onion_host, www.onion_host,
            "each public Host must have its own v3 onion, not a shared onion"
        );
        assert!(
            apex.onion_path_prefix.is_empty(),
            "Onion-Location must be this Host's onion root, not /_o/{{host}}: {:?}",
            apex.onion_path_prefix
        );
        assert!(
            www.onion_path_prefix.is_empty(),
            "Onion-Location must be this Host's onion root, not /_o/{{host}}: {:?}",
            www.onion_path_prefix
        );
        let uri: Uri = "/about".parse().unwrap();
        let loc_a = onion_location_value(apex, &uri).unwrap();
        let loc_b = onion_location_value(www, &uri).unwrap();
        assert_eq!(loc_a, format!("http://{ONION_A}/about"));
        assert_eq!(loc_b, format!("http://{ONION_B}/about"));
        assert!(
            !loc_a.contains("/_o/"),
            "Onion-Location must not use a shared path prefix: {loc_a}"
        );
        assert!(
            !loc_b.contains("/_o/"),
            "Onion-Location must not use a shared path prefix: {loc_b}"
        );
        assert!(
            cfg.lookup("mail.example.test").is_none(),
            "mail Hosts stay unmapped"
        );
    }

    /// Named contract: extra mail Hosts stay unmapped even if a mapping is supplied.
    #[test]
    fn extra_mail_hosts_stay_unmapped_even_if_supplied() {
        let mail_onion = unique_v3_onion_host(7);
        let extra_onion = unique_v3_onion_host(8);
        let extra = vec![
            OnionMapping::auto_derived("mail.cryptoquick.com", &format!("http://{mail_onion}"))
                .unwrap(),
            OnionMapping::auto_derived("extra.test", &format!("http://{extra_onion}")).unwrap(),
        ];
        let cfg = build_onion_discovery_with_mail(
            "example.test",
            "services.example.test",
            None,
            OnionHeaderSwitches {
                onion_location_enabled: true,
                alt_svc_enabled: true,
                location_disabled_hosts: &[],
                alt_svc_disabled_hosts: &[],
            },
            extra,
            &["mail.cryptoquick.com".into()],
        );
        assert!(
            cfg.lookup("mail.cryptoquick.com").is_none(),
            "extra mail Hosts stay unmapped"
        );
        assert!(
            cfg.lookup("mail.example.test").is_none(),
            "primary mail Host stays unmapped"
        );
        let extra_map = cfg.lookup("extra.test").expect("static extra mapped");
        assert_eq!(extra_map.onion_host, extra_onion);
        assert!(extra_map.onion_path_prefix.is_empty());
    }

    #[test]
    fn match_onion_host_rewrite_selects_that_sites_clearnet_host() {
        let extra = per_site_mappings("example.test", "services.example.test", ["extra.test"]);
        let cfg = build_onion_discovery(
            "example.test",
            "services.example.test",
            None,
            OnionHeaderSwitches {
                onion_location_enabled: true,
                alt_svc_enabled: true,
                location_disabled_hosts: &[],
                alt_svc_disabled_hosts: &[],
            },
            extra,
        );
        let extra_map = cfg.lookup("extra.test").expect("extra mapped");
        let apex = cfg.lookup("example.test").expect("apex mapped");
        let mta = cfg.lookup("mta-sts.example.test").expect("mta-sts mapped");
        assert_ne!(extra_map.onion_host, apex.onion_host);
        assert_eq!(
            match_onion_host_rewrite(&extra_map.onion_host, &cfg),
            Some("extra.test".into())
        );
        assert_eq!(
            match_onion_host_rewrite(&apex.onion_host, &cfg),
            Some("example.test".into())
        );
        assert_eq!(
            match_onion_host_rewrite(&mta.onion_host, &cfg),
            Some("mta-sts.example.test".into())
        );
        assert_eq!(
            match_onion_vhost_rewrite("/_o/extra.test/", &cfg),
            None,
            "shared /_o/{{host}} is not a discovery path"
        );
        let well_known = rewrite_uri_path_keep_query(
            &"/.well-known/mta-sts.txt".parse().unwrap(),
            "/.well-known/mta-sts.txt",
        )
        .expect("well-known path rewrite must parse");
        assert_eq!(well_known.path(), "/.well-known/mta-sts.txt");
        assert_eq!(match_onion_host_rewrite("unknown.onion", &cfg), None);
        let services = cfg.lookup("services.example.test").unwrap();
        assert!(
            services.onion_path_prefix.is_empty(),
            "each site including services uses onion root"
        );
    }

    #[test]
    fn build_skips_invalid_onion_url_without_panic() {
        let cfg = build_onion_discovery(
            "example.test",
            "services.example.test",
            Some("http://not-valid.onion"),
            OnionHeaderSwitches {
                onion_location_enabled: true,
                alt_svc_enabled: true,
                location_disabled_hosts: &[],
                alt_svc_disabled_hosts: &[],
            },
            Vec::new(),
        );
        assert_eq!(cfg.mappings().count(), 0);
    }

    #[test]
    fn onion_location_preserves_path_and_query() {
        let m = mapping();
        let uri: Uri = "/mail/inbox?tab=unread".parse().unwrap();
        assert_eq!(
            onion_location_value(&m, &uri).unwrap(),
            format!("http://{FIXTURE_ONION}/mail/inbox?tab=unread")
        );
        let root: Uri = "/".parse().unwrap();
        assert_eq!(
            onion_location_value(&m, &root).unwrap(),
            format!("http://{FIXTURE_ONION}/")
        );
    }

    #[test]
    fn alt_svc_h2_persist_and_extra_protocol() {
        let mut m = mapping();
        assert_eq!(
            alt_svc_value(&m).unwrap(),
            format!("h2c=\"{FIXTURE_ONION}:80\"; ma=60, http/1.1=\"{FIXTURE_ONION}:80\"; ma=60")
        );
        m.protocols = vec!["h2".into(), "h3".into()];
        assert_eq!(
            alt_svc_value(&m).unwrap(),
            format!("h2=\"{FIXTURE_ONION}:80\"; ma=60, h3=\"{FIXTURE_ONION}:80\"; ma=60")
        );
    }

    #[test]
    fn apply_https_2xx_emits_both_and_disable_flags() {
        let cfg = OnionDiscoveryConfig::from_mappings(true, true, [mapping()]);
        let uri: Uri = "/health?x=1".parse().unwrap();
        let mut headers = HeaderMap::new();
        assert!(apply_onion_discovery_headers(
            &mut headers,
            &cfg,
            true,
            false,
            "example.test",
            &uri,
            StatusCode::OK,
        ));
        assert_eq!(
            headers.get(&ONION_LOCATION).and_then(|v| v.to_str().ok()),
            Some(format!("http://{FIXTURE_ONION}/health?x=1").as_str())
        );
        assert_eq!(
            headers.get(&ALT_SVC).and_then(|v| v.to_str().ok()),
            Some(
                format!(
                    "h2c=\"{FIXTURE_ONION}:80\"; ma=60, http/1.1=\"{FIXTURE_ONION}:80\"; ma=60"
                )
                .as_str()
            )
        );

        let mut headers = HeaderMap::new();
        assert!(!apply_onion_discovery_headers(
            &mut headers,
            &cfg,
            false,
            false,
            "example.test",
            &uri,
            StatusCode::OK,
        ));
        assert!(headers.get(&ONION_LOCATION).is_none());
        assert!(headers.get(&ALT_SVC).is_none());

        let mut headers = HeaderMap::new();
        assert!(!apply_onion_discovery_headers(
            &mut headers,
            &cfg,
            true,
            true,
            "example.test",
            &uri,
            StatusCode::OK,
        ));

        let mut headers = HeaderMap::new();
        assert!(!apply_onion_discovery_headers(
            &mut headers,
            &cfg,
            true,
            false,
            FIXTURE_ONION,
            &uri,
            StatusCode::OK,
        ));

        let mut headers = HeaderMap::new();
        assert!(!apply_onion_discovery_headers(
            &mut headers,
            &cfg,
            true,
            false,
            "mail.example.test",
            &uri,
            StatusCode::OK,
        ));

        let mut headers = HeaderMap::new();
        assert!(!apply_onion_discovery_headers(
            &mut headers,
            &cfg,
            true,
            false,
            "example.test",
            &uri,
            StatusCode::NOT_FOUND,
        ));
        assert!(!apply_onion_discovery_headers(
            &mut headers,
            &cfg,
            true,
            false,
            "example.test",
            &uri,
            StatusCode::INTERNAL_SERVER_ERROR,
        ));

        let ol_off = OnionDiscoveryConfig::from_mappings(false, true, [mapping()]);
        let mut headers = HeaderMap::new();
        assert!(apply_onion_discovery_headers(
            &mut headers,
            &ol_off,
            true,
            false,
            "example.test",
            &uri,
            StatusCode::FOUND,
        ));
        assert!(headers.get(&ONION_LOCATION).is_none());
        assert!(headers.get(&ALT_SVC).is_some());

        let mut per = mapping();
        per.alt_svc_enabled = false;
        let per_cfg = OnionDiscoveryConfig::from_mappings(true, true, [per]);
        let mut headers = HeaderMap::new();
        assert!(apply_onion_discovery_headers(
            &mut headers,
            &per_cfg,
            true,
            false,
            "example.test",
            &uri,
            StatusCode::OK,
        ));
        assert!(headers.get(&ONION_LOCATION).is_some());
        assert!(headers.get(&ALT_SVC).is_none());
    }

    #[test]
    fn dump_reflects_loaded_map() {
        let extra = per_site_mappings("example.test", "services.example.test", &[] as &[&str]);
        let cfg = build_onion_discovery(
            "example.test",
            "services.example.test",
            None,
            OnionHeaderSwitches {
                onion_location_enabled: true,
                alt_svc_enabled: true,
                location_disabled_hosts: &[],
                alt_svc_disabled_hosts: &[],
            },
            extra,
        );
        let dump = cfg.dump();
        assert!(dump.onion_location_enabled);
        assert!(dump.alt_svc_enabled);
        let hosts: Vec<_> = dump
            .mappings
            .iter()
            .map(|m| m.clearnet_host.as_str())
            .collect();
        assert!(hosts.contains(&"example.test"));
        assert!(hosts.contains(&"www.example.test"));
        assert!(hosts.contains(&"services.example.test"));
        assert!(hosts.contains(&"mta-sts.example.test"));
        assert!(hosts.contains(&"status.example.test"));
        assert!(!hosts.contains(&"mail.example.test"));
    }

    #[test]
    fn onion_discovery_trace_fields_redact_onion() {
        let (c, o) = onion_discovery_trace_fields("example.test", FIXTURE_ONION);
        assert_eq!(c, "example.test");
        assert_eq!(o, "<onion-redacted>");
        assert!(!o.contains(FIXTURE_ONION));
    }

    #[test]
    fn malformed_map_file_never_panics() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!(
            "surmount-onion-map-bad-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::write(&path, "{not json").unwrap();
        let extras = load_map_file(&path);
        assert!(extras.is_empty());
        std::fs::write(
            &path,
            r#"{"mappings":[{"clearnet_host":"x.test","onion_host":"nope"}]}"#,
        )
        .unwrap();
        let extras = load_map_file(&path);
        assert!(extras.is_empty());
        let _ = std::fs::remove_file(&path);
    }

    const ONION_1: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion";
    const ONION_2: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.onion";
    const ONION_3: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccc.onion";

    fn unique_root(tag: &str) -> PathBuf {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let p = std::env::temp_dir().join(format!(
            "surmount-onion-reload-unit-{}-{}-{}-{}",
            tag,
            std::process::id(),
            nanos,
            n
        ));
        std::fs::create_dir_all(&p).expect("temp root");
        p
    }

    struct TempRoot(PathBuf);

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn unix_now() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }

    fn write_signed_dir(
        dir: &Path,
        signing: &SigningKey,
        issued_at: i64,
        expires_at: i64,
        records: &[DirectoryRecordSpec],
    ) {
        std::fs::create_dir_all(dir).expect("directory");
        write_trust_json(dir, &public_pin_trust(signing));
        let json = signed_directory_json(signing, issued_at, expires_at, records).expect("sign");
        std::fs::write(dir.join("directory.json"), json).expect("write directory.json");
    }

    fn spec(node: &str, onion: &str, host: &str, port: u16) -> DirectoryRecordSpec {
        DirectoryRecordSpec {
            node: node.to_string(),
            onion: onion.to_string(),
            clearnet_hosts: vec![host.to_string()],
            virtual_port: port,
            protocol: "http".into(),
            restricted: false,
        }
    }

    fn wait_until(timeout: Duration, mut pred: impl FnMut() -> bool) -> bool {
        let start = std::time::Instant::now();
        while start.elapsed() < timeout {
            if pred() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        pred()
    }

    fn wait_mapped(handle: &OnionDiscoveryHandle, host: &str) -> OnionMapping {
        let mut found = None;
        let ok = wait_until(Duration::from_secs(2), || {
            if let Some(m) = handle.snapshot().lookup(host).cloned() {
                found = Some(m);
                true
            } else {
                false
            }
        });
        assert!(ok, "timed out waiting for first signed-directory load");
        found.expect("mapped after start")
    }

    #[test]
    fn discovery_alt_svc_matches_onion_port_80() {
        assert_eq!(DEFAULT_ONION_PORT, 80);
        let mapping = OnionMapping::auto_derived("example.test", &format!("http://{ONION_1}"))
            .expect("auto_derived");
        assert_eq!(mapping.onion_port, 80);
        assert_eq!(mapping.onion_authority, format!("{ONION_1}:80"));
        let alt = alt_svc_value(&mapping).expect("alt-svc");
        assert!(
            alt.contains(&format!("{ONION_1}:80")),
            "must advertise served onion port 80: {alt}"
        );
        assert!(!alt.contains(":443"), "must not advertise 443: {alt}");
        assert!(
            alt.contains("h2c="),
            "must emit h2c on onion port 80: {alt}"
        );
        assert!(
            alt.contains("http/1.1="),
            "must emit http/1.1 on onion port 80: {alt}"
        );
        assert!(
            !alt.contains("persist=1"),
            "onion Alt-Svc must omit persist=1: {alt}"
        );
        assert!(alt.contains("ma=60"), "onion Alt-Svc max-age is 60: {alt}");
        let uri: Uri = "/health".parse().unwrap();
        let loc = onion_location_value(&mapping, &uri).expect("Onion-Location");
        assert!(
            !loc.contains(":443"),
            "Onion-Location must not advertise 443: {loc}"
        );
        assert!(
            loc.starts_with("http://"),
            "Onion-Location is served HTTP on port 80: {loc}"
        );
        let _cfg = OnionDiscoveryConfig::from_mappings(true, true, [mapping]);
    }

    #[test]
    fn discovery_reloads_after_atomic_directory_replace() {
        let root = TempRoot(unique_root("replace"));
        let live = root.0.join("onion-public");
        let signing = mint_directory_signing_key();
        let now = unix_now();
        write_signed_dir(
            &live,
            &signing,
            now.saturating_sub(10),
            now.saturating_add(3600),
            &[spec("surmount-1", ONION_1, "example.test", 80)],
        );

        let handle = start_onion_discovery(
            OnionDiscoveryConfig::empty(),
            live.clone(),
            public_pin_trust(&signing),
        );
        let first_map = wait_mapped(&handle, "example.test");
        assert_eq!(first_map.onion_host, ONION_1);

        let next = root.0.join("onion-public.next");
        write_signed_dir(
            &next,
            &signing,
            now.saturating_sub(5),
            now.saturating_add(3700),
            &[spec("surmount-1", ONION_3, "example.test", 80)],
        );
        let backup = root.0.join("onion-public.bak");
        std::fs::rename(&live, &backup).expect("rename live aside");
        std::fs::rename(&next, &live).expect("atomic directory replace");
        let ok = wait_until(Duration::from_secs(2), || {
            handle
                .snapshot()
                .lookup("example.test")
                .is_some_and(|m| m.onion_host == ONION_3)
        });
        assert!(
            ok,
            "replaced directory must change discovery without restarting the process"
        );
        let second_map = handle
            .snapshot()
            .lookup("example.test")
            .cloned()
            .expect("mapped after replace");
        assert_eq!(
            second_map.onion_host, ONION_3,
            "replaced directory must change discovery without restarting the process"
        );
        assert_ne!(second_map.onion_host, first_map.onion_host);
    }

    #[test]
    fn discovery_invalid_reload_keeps_last_valid_until_expiry() {
        let root = TempRoot(unique_root("expiry"));
        let live = root.0.join("onion-public");
        let signing = mint_directory_signing_key();
        let now = unix_now();
        let expires_at = now.saturating_add(3600);
        write_signed_dir(
            &live,
            &signing,
            now.saturating_sub(10),
            expires_at,
            &[spec("surmount-1", ONION_1, "example.test", 80)],
        );

        let handle = start_onion_discovery(
            OnionDiscoveryConfig::empty(),
            live.clone(),
            public_pin_trust(&signing),
        );
        let _ = wait_mapped(&handle, "example.test");
        assert_eq!(
            handle
                .snapshot()
                .lookup("example.test")
                .map(|m| m.onion_host.as_str()),
            Some(ONION_1)
        );

        std::fs::write(live.join("directory.json"), "{not-valid-json").expect("corrupt");
        let ok = wait_until(Duration::from_secs(2), || {
            handle.invalid_reload_count() >= 1
        });
        assert!(ok, "invalid directory must not apply");
        let err = handle
            .last_reload_error()
            .expect("invalid directory must not apply");
        assert!(!err.is_empty(), "invalid reload returns an error string");
        assert!(
            handle.invalid_reload_count() >= 1,
            "invalid reload increments the error metric"
        );
        let kept = handle.snapshot();
        assert_eq!(
            kept.lookup("example.test").map(|m| m.onion_host.as_str()),
            Some(ONION_1),
            "invalid update keeps last valid until expiry"
        );
        assert!(!kept.is_fail_closed());

        handle.set_now_unix(expires_at);
        let closed = handle.snapshot();
        assert!(
            closed.is_fail_closed() || closed.lookup("example.test").is_none(),
            "after expiry, discovery fails closed instead of serving stale mappings"
        );
        let still_closed = handle.snapshot();
        assert!(
            still_closed.is_fail_closed() || still_closed.lookup("example.test").is_none(),
            "invalid directory after expiry stays fail-closed"
        );
    }

    #[test]
    fn discovery_recognizes_both_node_onions() {
        let root = TempRoot(unique_root("both"));
        let live = root.0.join("onion-public");
        let signing = mint_directory_signing_key();
        let now = unix_now();
        write_signed_dir(
            &live,
            &signing,
            now.saturating_sub(10),
            now.saturating_add(3600),
            &[
                spec("surmount-1", ONION_1, "example.test", 80),
                spec("surmount-2", ONION_2, "example.test", 80),
            ],
        );

        let handle = start_onion_discovery(
            OnionDiscoveryConfig::empty(),
            live,
            public_pin_trust(&signing),
        );
        let mapping = wait_mapped(&handle, "example.test");
        let snap = handle.snapshot();
        assert!(
            mapping.onion_host == ONION_1 || mapping.onion_host == ONION_2,
            "primary onion is one of the two nodes: {}",
            mapping.onion_host
        );
        assert_eq!(
            match_onion_host_rewrite(ONION_1, &snap).as_deref(),
            Some("example.test"),
            "surmount-1 onion must rewrite to the clearnet host"
        );
        assert_eq!(
            match_onion_host_rewrite(ONION_2, &snap).as_deref(),
            Some("example.test"),
            "surmount-2 onion must rewrite to the same clearnet host"
        );
    }
}
