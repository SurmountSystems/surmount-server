//! Public systems dashboard for Host `status.{primary}` (Axum, not nginx).
//!
//! Not the operator console. Rows come from a product inventory plus live
//! probes. A Splora indexer row is up only when that network's proxy socket
//! accepted a connection. systemd ActiveState=active is not enough. Other
//! rows still use ActiveState / SubState and optional HTTP samples. Host
//! uptime comes from `/proc/uptime`. No RAM, disk, IP, onion, or cookie bytes.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};

use crate::config::AppConfig;
use crate::mta_sts::{MtaStsMode, mta_sts_policy_hostname};
use crate::redirect::{host_for_url_authority, status_hostname};

#[path = "fleet_scanner_row.rs"]
mod fleet_scanner_row;

/// One named systems row the dashboard emits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SystemsComponent {
    pub name: String,
    pub role: String,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
}

/// Representative systems status body. Tests assert these field names exist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SystemsStatusPayload {
    pub surface: &'static str,
    pub service: &'static str,
    pub version: &'static str,
    pub host: String,
    pub primary_domain: String,
    pub uptime: String,
    /// Observed `SURMOUNT_SPLORA_REV`, or `absent` when the unit did not set it.
    pub splora_rev: String,
    pub systems: Vec<SystemsComponent>,
    /// Public aggregate HA health only. Topology lives on the admin payload.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ha: Option<HaPublicHealth>,
}

/// Public aggregate health. No node, slot, epoch, lag, onions, or private services.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct HaPublicHealth {
    pub healthy: bool,
    pub stale: bool,
}

/// Admin HA JSON. Full topology, not the public dashboard payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AdminHaStatusPayload {
    pub surface: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ha: Option<HaStatusSnapshot>,
}

/// Live or injected sample for one unit / HTTP check.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ComponentProbe {
    pub active_state: String,
    pub sub_state: String,
    pub load_state: String,
    pub http_status: Option<u16>,
    /// None: this row is not a Splora listen check.
    /// Some(true): that network's proxy socket accepted a connection.
    /// A first HTTP response of 401 on that connection is still up.
    /// Some(false): the socket is absent or refused. Not Up.
    /// HTTP status 0 is not up.
    pub socket_accepts: Option<bool>,
}

/// One product row the dashboard knows how to name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemsInventoryItem {
    pub id: &'static str,
    pub role: &'static str,
    pub unit: Option<&'static str>,
    pub href: Option<String>,
}

/// Product units this dashboard may probe. Not Vaultwarden, Lake, or Splora mainnet.
pub const DASHBOARD_UNITS: &[&str] = &[
    "stalwart-mail.service",
    "surmount-management-ui.service",
    "surmount-arti-hidden-service.service",
    "sshd.service",
    "surmount-scram.service",
    "surmount-fleet-scanner.service",
    "fail2ban.service",
    "splora-testnet3.service",
    "splora-testnet4.service",
    "splora-mutinynet.service",
    "splora-liquid.service",
];

/// Shared Arti unit. Dropped from probes when HA is enabled (spec 6).
pub const LEGACY_ARTI_UNIT: &str = "surmount-arti-hidden-service.service";

/// Isolated public catalog Arti units (spec 4.2). Restricted services and
/// Splora mainnet stay off the public dashboard.
pub const HA_ARTI_DASHBOARD_UNITS: &[&str] = &[
    "surmount-arti-mail-smtp.service",
    "surmount-arti-mail-client.service",
    "surmount-arti-mail-jmap.service",
    "surmount-arti-heartwood-peer.service",
    "surmount-arti-heartwood-http.service",
    "surmount-arti-git-bolt.service",
    "surmount-arti-splora-testnet3.service",
    "surmount-arti-splora-testnet4.service",
    "surmount-arti-splora-mutinynet.service",
    "surmount-arti-splora-liquid.service",
    "surmount-arti-directory.service",
];

/// Seconds after `generated_at` before a snapshot is marked stale.
pub const HA_STALE_AFTER_SECS: i64 = 30;

/// Default topology JSON. Tests may override with `SURMOUNT_HA_STATUS_SNAPSHOT`.
pub const DEFAULT_HA_STATUS_SNAPSHOT: &str = "/run/surmount-ha/status.json";

/// Default probe-sample JSON. Tests may override with `SURMOUNT_HA_PROBE_SAMPLES`.
pub const DEFAULT_HA_PROBE_SAMPLES: &str = "/run/surmount-ha/probe-samples.json";

/// Duplicated spec probe sample (status crate has no uptime-monitor dep).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProbeSample {
    #[serde(default)]
    pub observer: String,
    #[serde(default)]
    pub node: String,
    #[serde(default)]
    pub service: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub observed_at: i64,
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub latency_ms: u32,
    #[serde(default)]
    pub epoch: Option<u64>,
    #[serde(default)]
    pub slot: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub replication_lag_bytes: Option<u64>,
    #[serde(default)]
    pub replication_lag_ms: Option<u64>,
    #[serde(default)]
    pub uptime_seconds: Option<u64>,
    #[serde(default)]
    pub phase: Option<String>,
    #[serde(default)]
    pub availability_24h_ppm: Option<u32>,
}

/// One HA service row. Private topology stays on the admin surface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct HaServiceStatus {
    pub service: String,
    pub node: String,
    pub role: String,
    pub slot: String,
    pub epoch: u64,
    pub phase: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replication_lag_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replication_lag_ms: Option<u64>,
    pub uptime_seconds: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub availability_24h_ppm: Option<u32>,
    pub healthy: bool,
    pub stale: bool,
}

/// Cached HA view for HTML and JSON. T7 refreshes this in the background.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct HaStatusSnapshot {
    pub generated_at: i64,
    pub active_node: String,
    pub epoch: u64,
    pub phase: String,
    /// Active blue/green slot (spec SlotColor snake_case).
    pub slot: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replication_lag_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replication_lag_ms: Option<u64>,
    pub uptime_seconds: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub availability_24h_ppm: Option<u32>,
    pub stale: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<HaServiceStatus>,
}

fn ha_snapshot_cache() -> &'static Mutex<Option<HaStatusSnapshot>> {
    static CACHE: Mutex<Option<HaStatusSnapshot>> = Mutex::new(None);
    &CACHE
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// `SURMOUNT_HA_ENABLED=1` or `true`. Default off so existing rows stay shared.
pub fn ha_enabled() -> bool {
    match std::env::var("SURMOUNT_HA_ENABLED") {
        Ok(v) => {
            let t = v.trim();
            t == "1" || t.eq_ignore_ascii_case("true")
        }
        Err(_) => false,
    }
}

/// Probe list. When HA is enabled, drop the shared Arti unit and add isolated
/// per-service units. Does not send public writes to an inactive slot.
pub fn dashboard_units(ha_enabled: bool) -> Vec<&'static str> {
    if !ha_enabled {
        return DASHBOARD_UNITS.to_vec();
    }
    DASHBOARD_UNITS
        .iter()
        .copied()
        .filter(|u| *u != LEGACY_ARTI_UNIT)
        .chain(HA_ARTI_DASHBOARD_UNITS.iter().copied())
        .collect()
}

/// Mark a snapshot stale after 30 seconds. Stale rows are not healthy.
pub fn mark_ha_snapshot_stale(mut snap: HaStatusSnapshot, now_unix: i64) -> HaStatusSnapshot {
    snap.stale = now_unix.saturating_sub(snap.generated_at) > HA_STALE_AFTER_SECS;
    if snap.stale {
        for s in &mut snap.services {
            s.healthy = false;
            s.stale = true;
        }
    }
    snap
}

/// Install or clear the cached snapshot. Status requests never hit PostgreSQL.
pub fn install_ha_snapshot(snap: Option<HaStatusSnapshot>) {
    *ha_snapshot_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = snap;
}

/// Cached snapshot with stale bit applied. None when HA status is off.
pub fn cached_ha_snapshot() -> Option<HaStatusSnapshot> {
    ha_snapshot_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .map(|s| mark_ha_snapshot_stale(s, unix_now()))
}

fn probe_path_is_private(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.contains("onion")
        || p.contains("restricted")
        || p.contains("admin")
        || p.contains("replication")
}

fn service_is_private(service: &str) -> bool {
    let s = service.to_ascii_lowercase();
    s.contains(".onion")
        || s.contains("restricted")
        || s.contains("admin")
        || s.contains("replication")
}

fn ha_service_is_public(s: &HaServiceStatus) -> bool {
    !service_is_private(&s.service) && !s.role.eq_ignore_ascii_case("private")
}

/// Public aggregate from a cached snapshot. No topology fields.
pub fn public_ha_health(snap: &HaStatusSnapshot) -> HaPublicHealth {
    let public: Vec<&HaServiceStatus> = snap
        .services
        .iter()
        .filter(|s| ha_service_is_public(s))
        .collect();
    let healthy = if snap.stale {
        false
    } else if public.is_empty() {
        true
    } else {
        public.iter().all(|s| s.healthy)
    };
    HaPublicHealth {
        healthy,
        stale: snap.stale,
    }
}

/// Derive a cached snapshot from probe samples. Never queries PostgreSQL.
pub fn ha_snapshot_from_probe_samples(
    samples: &[ProbeSample],
    now: i64,
) -> Option<HaStatusSnapshot> {
    if samples.is_empty() {
        return None;
    }
    let mut ordered: Vec<&ProbeSample> = samples.iter().collect();
    ordered.sort_by_key(|s| s.observed_at);
    let latest = *ordered.last()?;
    let generated_at = latest.observed_at;

    let mut epoch = 0u64;
    let mut slot = String::new();
    let mut active_node = String::new();
    let mut phase = String::from("stable_primary");
    let mut replication_lag_bytes = None;
    let mut replication_lag_ms = None;
    let mut uptime_seconds = 0u64;
    let mut availability_24h_ppm = None;
    for s in &ordered {
        if !s.node.is_empty() {
            active_node = s.node.clone();
        }
        if let Some(e) = s.epoch {
            epoch = e;
        }
        if let Some(ref sl) = s.slot {
            slot = sl.clone();
        }
        if let Some(ref p) = s.phase {
            phase = p.clone();
        }
        if s.replication_lag_bytes.is_some() {
            replication_lag_bytes = s.replication_lag_bytes;
        }
        if s.replication_lag_ms.is_some() {
            replication_lag_ms = s.replication_lag_ms;
        } else if s.service == "replication" || s.path.contains("replication") {
            replication_lag_ms = Some(s.latency_ms as u64);
        }
        if let Some(u) = s.uptime_seconds {
            uptime_seconds = u;
        }
        if s.availability_24h_ppm.is_some() {
            availability_24h_ppm = s.availability_24h_ppm;
        }
    }
    if availability_24h_ppm.is_none() {
        let window_start = now.saturating_sub(86_400);
        let in_window: Vec<&ProbeSample> = samples
            .iter()
            .filter(|s| s.observed_at >= window_start)
            .collect();
        if !in_window.is_empty() {
            let ok = in_window.iter().filter(|s| s.ok).count() as u64;
            availability_24h_ppm = Some(((ok * 1_000_000) / in_window.len() as u64) as u32);
        }
    }

    let services = ordered
        .iter()
        .map(|s| HaServiceStatus {
            service: s.service.clone(),
            node: s.node.clone(),
            role: if probe_path_is_private(&s.path) || service_is_private(&s.service) {
                "private".into()
            } else {
                "public".into()
            },
            slot: s.slot.clone().unwrap_or_else(|| slot.clone()),
            epoch: s.epoch.unwrap_or(epoch),
            phase: s.phase.clone().unwrap_or_else(|| phase.clone()),
            replication_lag_bytes: s.replication_lag_bytes.or(replication_lag_bytes),
            replication_lag_ms: s.replication_lag_ms.or(replication_lag_ms),
            uptime_seconds: s.uptime_seconds.unwrap_or(uptime_seconds),
            availability_24h_ppm,
            healthy: s.ok && now.saturating_sub(s.observed_at) <= HA_STALE_AFTER_SECS,
            stale: now.saturating_sub(s.observed_at) > HA_STALE_AFTER_SECS,
        })
        .collect();

    Some(HaStatusSnapshot {
        generated_at,
        active_node,
        epoch,
        phase,
        slot,
        replication_lag_bytes,
        replication_lag_ms,
        uptime_seconds,
        availability_24h_ppm,
        stale: false,
        services,
    })
}

fn read_probe_samples_from_disk() -> Option<Vec<ProbeSample>> {
    let path = std::env::var("SURMOUNT_HA_PROBE_SAMPLES")
        .unwrap_or_else(|_| DEFAULT_HA_PROBE_SAMPLES.to_string());
    let text = std::fs::read_to_string(&path).ok()?;
    serde_json::from_str::<Vec<ProbeSample>>(&text).ok()
}

fn refresh_ha_snapshot_from_disk() {
    let path = std::env::var("SURMOUNT_HA_STATUS_SNAPSHOT")
        .unwrap_or_else(|_| DEFAULT_HA_STATUS_SNAPSHOT.to_string());
    let Some(text) = std::fs::read_to_string(&path).ok() else {
        return;
    };
    let Ok(parsed) = serde_json::from_str::<HaStatusSnapshot>(&text) else {
        return;
    };
    install_ha_snapshot(Some(mark_ha_snapshot_stale(parsed, unix_now())));
}

/// Probe samples win when present. Topology JSON is the fallback. Never PG.
fn refresh_ha_snapshot() {
    let now = unix_now();
    if let Some(samples) = read_probe_samples_from_disk() {
        if let Some(derived) = ha_snapshot_from_probe_samples(&samples, now) {
            install_ha_snapshot(Some(mark_ha_snapshot_stale(derived, now)));
            return;
        }
    }
    refresh_ha_snapshot_from_disk();
}

/// Background HA snapshot refresh. T7 calls this from `main.rs`.
/// Never queries the database on a status page request.
pub fn start_ha_status(config: &crate::config::AppConfig) -> tokio::task::JoinHandle<()> {
    let _primary = config.primary_domain.clone();
    tokio::spawn(async move {
        let _ = _primary;
        loop {
            refresh_ha_snapshot();
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    })
}

/// Cached admin payload. Status requests never hit PostgreSQL.
pub fn admin_ha_status_payload() -> AdminHaStatusPayload {
    AdminHaStatusPayload {
        surface: "ha_admin",
        ha: cached_ha_snapshot(),
    }
}

fn ha_arti_inventory_rows() -> Vec<SystemsInventoryItem> {
    HA_ARTI_DASHBOARD_UNITS
        .iter()
        .map(|unit| {
            let id: &'static str = match *unit {
                "surmount-arti-mail-smtp.service" => "arti-mail-smtp",
                "surmount-arti-mail-client.service" => "arti-mail-client",
                "surmount-arti-mail-jmap.service" => "arti-mail-jmap",
                "surmount-arti-heartwood-peer.service" => "arti-heartwood-peer",
                "surmount-arti-heartwood-http.service" => "arti-heartwood-http",
                "surmount-arti-git-bolt.service" => "arti-git-bolt",
                "surmount-arti-splora-testnet3.service" => "arti-splora-testnet3",
                "surmount-arti-splora-testnet4.service" => "arti-splora-testnet4",
                "surmount-arti-splora-mutinynet.service" => "arti-splora-mutinynet",
                "surmount-arti-splora-liquid.service" => "arti-splora-liquid",
                "surmount-arti-directory.service" => "arti-directory",
                _ => "arti",
            };
            SystemsInventoryItem {
                id,
                role: "hidden service",
                unit: Some(*unit),
                href: None,
            }
        })
        .collect()
}

/// Ordinary English status from listen result, ActiveState / SubState, or HTTP.
///
/// Never returns a constant "ok". HTTP client errors win over a running unit
/// when that row did not accept a proxy socket. An accepted socket is
/// "running" even when the first HTTP status is 401 (Splora's auth gate
/// with public health off). Status 0 is not a response and stays "inactive".
/// `socket_accepts` Some(false) is "inactive" (the existing down word).
/// Some(true) is "running" (the existing up word). None keeps systemd.
pub fn classify_component_status(probe: &ComponentProbe) -> String {
    if probe.http_status == Some(0) {
        return "inactive".to_string();
    }
    // 401 on an accepted connection is the indexer auth gate, not a down row.
    // Other 4xx/5xx still win when the socket did not accept, and they still
    // win on an accepted socket except for that 401 gate.
    if probe.socket_accepts == Some(true)
        && !matches!(probe.http_status, Some(code) if code >= 400 && code != 401)
    {
        return "running".to_string();
    }
    if let Some(code) = probe.http_status
        && code >= 400
    {
        return format!("HTTP {code}");
    }
    let load = probe.load_state.trim();
    let active = probe.active_state.trim();
    let sub = probe.sub_state.trim();
    if load.eq_ignore_ascii_case("not-found") && probe.socket_accepts != Some(true) {
        return "not installed".to_string();
    }
    if probe.socket_accepts == Some(false) {
        return "inactive".to_string();
    }
    if active.eq_ignore_ascii_case("failed") || sub.eq_ignore_ascii_case("failed") {
        return "failed".to_string();
    }
    if sub.eq_ignore_ascii_case("listening") {
        return "listening".to_string();
    }
    if active.eq_ignore_ascii_case("inactive") {
        return "inactive".to_string();
    }
    if active.eq_ignore_ascii_case("activating") {
        return "starting".to_string();
    }
    if active.eq_ignore_ascii_case("deactivating") {
        return "stopping".to_string();
    }
    if active.eq_ignore_ascii_case("reloading") {
        return "reloading".to_string();
    }
    if active.eq_ignore_ascii_case("maintenance") {
        return "maintenance".to_string();
    }
    if active.eq_ignore_ascii_case("active") && sub.eq_ignore_ascii_case("running") {
        return "running".to_string();
    }
    if active.eq_ignore_ascii_case("active") && sub.eq_ignore_ascii_case("exited") {
        return "exited".to_string();
    }
    if active.eq_ignore_ascii_case("active") {
        return "running".to_string();
    }
    if !sub.is_empty() {
        return sub.to_ascii_lowercase();
    }
    if !active.is_empty() {
        return active.to_ascii_lowercase();
    }
    "unknown".to_string()
}

/// HTTP Unix socket the public Splora proxy uses for this indexer name.
///
/// `/testnet` is testnet3, `/testnet4` is testnet4, `/signet` and
/// `/mutinynet` are mutinynet, `/liquid` is liquid. Mainnet is not a
/// dashboard row (None). A configured instance socket wins; otherwise
/// the proxy default is `{DEFAULT_SOCKET_DIR}/{instance}.http.sock`.
pub fn splora_dashboard_socket(config: &AppConfig, instance: &str) -> Option<PathBuf> {
    if !matches!(instance, "testnet3" | "testnet4" | "mutinynet" | "liquid") {
        return None;
    }
    if let Some(inst) = config.splora_proxy.instance_by_name(instance) {
        return Some(inst.http_socket.clone());
    }
    Some(PathBuf::from(format!(
        "{}/{instance}.http.sock",
        crate::proxy_vaultwarden::splora::DEFAULT_SOCKET_DIR
    )))
}

/// True only when `path` accepts a Unix connection. Missing path is false.
pub fn unix_socket_accepts(path: &Path) -> bool {
    UnixStream::connect(path).is_ok()
}

/// Set `socket_accepts` on the four Splora dashboard units from the proxy socket.
fn annotate_splora_listen(config: &AppConfig, probes: &mut BTreeMap<String, ComponentProbe>) {
    const ROWS: &[(&str, &str)] = &[
        ("splora-testnet3.service", "testnet3"),
        ("splora-testnet4.service", "testnet4"),
        ("splora-mutinynet.service", "mutinynet"),
        ("splora-liquid.service", "liquid"),
    ];
    for (unit, instance) in ROWS {
        let Some(path) = splora_dashboard_socket(config, instance) else {
            continue;
        };
        let accepts = unix_socket_accepts(&path);
        probes
            .entry((*unit).to_string())
            .or_default()
            .socket_accepts = Some(accepts);
    }
}

/// Standing number law: seconds; minutes at most 60 minutes; N.N hours through
/// 24 hours; N.N days after that.
pub fn format_uptime_seconds(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "unknown".to_string();
    }
    let secs = seconds.floor() as u64;
    if secs < 60 {
        if secs == 1 {
            return "1 second".to_string();
        }
        return format!("{secs} seconds");
    }
    if secs <= 3600 {
        let minutes = secs / 60;
        if minutes == 1 {
            return "1 minute".to_string();
        }
        return format!("{minutes} minutes");
    }
    if secs <= 86_400 {
        return format!("{:.1} hours", seconds / 3600.0);
    }
    format!("{:.1} days", seconds / 86_400.0)
}

/// First field of `/proc/uptime` (seconds.centiseconds).
pub fn parse_proc_uptime(contents: &str) -> Option<f64> {
    let first = contents.split_whitespace().next()?;
    let n: f64 = first.parse().ok()?;
    if !n.is_finite() || n < 0.0 {
        return None;
    }
    Some(n)
}

/// Read host uptime seconds from a `/proc/uptime`-shaped file.
pub fn read_proc_uptime_file(path: &Path) -> Option<f64> {
    std::fs::read_to_string(path)
        .ok()
        .as_deref()
        .and_then(parse_proc_uptime)
}

/// `https://{hostname}{path}` for a DNS hostname. Refuses IP literals.
pub fn https_public_href(host: &str, path: &str) -> Option<String> {
    let authority = host_for_url_authority(host);
    if authority.is_empty() {
        return None;
    }
    if authority.parse::<IpAddr>().is_ok() {
        return None;
    }
    if authority.starts_with('[') {
        return None;
    }
    if authority.chars().all(|c| c.is_ascii_digit() || c == '.') && authority.contains('.') {
        // Dotted numeric that did not parse as IPv4 still must not become an href.
        return None;
    }
    let host = authority.to_ascii_lowercase();
    if host == "localhost" {
        return None;
    }
    let path = if path.is_empty() {
        "/"
    } else if path.starts_with('/') {
        path
    } else {
        return None;
    };
    Some(format!("https://{host}{path}"))
}

/// Parse `systemctl show -p Id -p ActiveState -p SubState -p LoadState` text.
pub fn parse_systemctl_show(text: &str) -> BTreeMap<String, ComponentProbe> {
    let mut map = BTreeMap::new();
    let mut id = String::new();
    let mut probe = ComponentProbe::default();
    let flush = |id: &mut String,
                 probe: &mut ComponentProbe,
                 map: &mut BTreeMap<String, ComponentProbe>| {
        if !id.is_empty() {
            map.insert(std::mem::take(id), std::mem::take(probe));
        }
        *probe = ComponentProbe::default();
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            flush(&mut id, &mut probe, &mut map);
            continue;
        }
        if let Some(v) = line.strip_prefix("Id=") {
            if !id.is_empty() {
                flush(&mut id, &mut probe, &mut map);
            }
            id = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("ActiveState=") {
            probe.active_state = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("SubState=") {
            probe.sub_state = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("LoadState=") {
            probe.load_state = v.trim().to_string();
        }
    }
    flush(&mut id, &mut probe, &mut map);
    map
}

fn splora_portal_host(config: &AppConfig) -> String {
    if let Some(h) = config
        .splora_proxy
        .portal_host
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return host_for_url_authority(h).to_ascii_lowercase();
    }
    let primary = host_for_url_authority(&config.primary_domain);
    if primary.is_empty() {
        return String::new();
    }
    format!("splora.{}", primary.to_ascii_lowercase())
}

fn classify_tls_state(https: bool) -> String {
    if https {
        "listening".to_string()
    } else {
        "plain HTTP".to_string()
    }
}

fn classify_mta_sts_state(mode: MtaStsMode) -> String {
    match mode {
        MtaStsMode::Off => "off".to_string(),
        MtaStsMode::Testing => "testing".to_string(),
        MtaStsMode::Enforce => "enforcing".to_string(),
    }
}

/// Named services this Host actually runs. Splora mainnet, Vaultwarden, and Lake
/// stay off this list unless a later inventory finds them installed.
pub fn systems_status_inventory(config: &AppConfig) -> Vec<SystemsInventoryItem> {
    let mail = https_public_href(&config.mail_hostname, "/");
    let services = https_public_href(&config.services_hostname, "/");
    let status = https_public_href(&status_hostname(&config.primary_domain), "/");
    let site = https_public_href(&config.primary_domain, "/");
    let mta = https_public_href(
        &mta_sts_policy_hostname(&config.primary_domain),
        "/.well-known/mta-sts.txt",
    );
    let portal = splora_portal_host(config);
    let splora_testnet = https_public_href(&portal, "/testnet/");
    let splora_testnet4 = https_public_href(&portal, "/testnet4/");
    let splora_mutinynet = https_public_href(&portal, "/mutinynet/");
    let splora_liquid = https_public_href(&portal, "/liquid/");
    let mut items = vec![
        SystemsInventoryItem {
            id: "mail",
            role: "mail",
            unit: Some("stalwart-mail.service"),
            href: mail,
        },
        SystemsInventoryItem {
            id: "edge",
            role: "HTTPS edge",
            unit: Some("surmount-management-ui.service"),
            href: site.clone(),
        },
        SystemsInventoryItem {
            id: "tls",
            role: "certificate",
            unit: None,
            href: site.clone(),
        },
        SystemsInventoryItem {
            id: "mta_sts",
            role: "MTA-STS policy",
            unit: None,
            href: mta,
        },
        SystemsInventoryItem {
            id: "console",
            role: "operator console",
            unit: Some("surmount-management-ui.service"),
            href: services,
        },
        SystemsInventoryItem {
            id: "status",
            role: "systems dashboard",
            unit: Some("surmount-management-ui.service"),
            href: status,
        },
        SystemsInventoryItem {
            id: "site",
            role: "public site",
            unit: Some("surmount-management-ui.service"),
            href: site,
        },
        SystemsInventoryItem {
            id: "arti",
            role: "hidden service",
            unit: Some(LEGACY_ARTI_UNIT),
            href: None,
        },
        SystemsInventoryItem {
            id: "sshd",
            role: "SSH",
            unit: Some("sshd.service"),
            href: None,
        },
        SystemsInventoryItem {
            id: "splora-testnet3",
            role: "Splora testnet3",
            unit: Some("splora-testnet3.service"),
            href: splora_testnet,
        },
        SystemsInventoryItem {
            id: "splora-testnet4",
            role: "Splora testnet4",
            unit: Some("splora-testnet4.service"),
            href: splora_testnet4,
        },
        SystemsInventoryItem {
            id: "splora-mutinynet",
            role: "Splora mutinynet",
            unit: Some("splora-mutinynet.service"),
            href: splora_mutinynet,
        },
        SystemsInventoryItem {
            id: "splora-liquid",
            role: "Splora liquid",
            unit: Some("splora-liquid.service"),
            href: splora_liquid,
        },
        SystemsInventoryItem {
            id: "splora-pin",
            role: "Splora git pin",
            unit: None,
            href: None,
        },
        SystemsInventoryItem {
            id: "scram",
            role: "builder memory guard",
            unit: Some("surmount-scram.service"),
            href: None,
        },
        SystemsInventoryItem {
            id: "fleet-scanner",
            role: "fleet-probe ingest",
            unit: Some("surmount-fleet-scanner.service"),
            href: None,
        },
        SystemsInventoryItem {
            id: "fail2ban",
            role: "intrusion prevention",
            unit: Some("fail2ban.service"),
            href: None,
        },
    ];
    if ha_enabled() {
        items.retain(|i| i.unit != Some(LEGACY_ARTI_UNIT));
        items.extend(ha_arti_inventory_rows());
    }
    items
}

/// Build the payload from config, formatted uptime, and unit/HTTP samples.
pub fn systems_status_from_probes(
    config: &AppConfig,
    uptime: &str,
    probes: &BTreeMap<String, ComponentProbe>,
) -> SystemsStatusPayload {
    let host = status_hostname(&config.primary_domain);
    let https = config.listen_mode.is_https();
    let splora_rev = crate::splora_pin::observed_rev();
    let splora_pin_state = crate::splora_pin::classify(&splora_rev).to_string();
    let systems = systems_status_inventory(config)
        .into_iter()
        .map(|item| {
            let state = match item.id {
                "tls" => classify_tls_state(https),
                "mta_sts" => classify_mta_sts_state(config.mta_sts_mode),
                "splora-pin" => splora_pin_state.clone(),
                _ => {
                    let probe = item
                        .unit
                        .and_then(|u| probes.get(u))
                        .cloned()
                        .unwrap_or_default();
                    classify_component_status(&probe)
                }
            };
            SystemsComponent {
                name: item.id.to_string(),
                role: item.role.to_string(),
                state,
                href: item.href,
            }
        })
        .collect();
    SystemsStatusPayload {
        surface: "systems_status",
        service: "surmount",
        version: env!("CARGO_PKG_VERSION"),
        host,
        primary_domain: config.primary_domain.clone(),
        uptime: uptime.to_string(),
        splora_rev,
        systems,
        ha: cached_ha_snapshot().as_ref().map(public_ha_health),
    }
}

fn read_host_uptime() -> String {
    #[cfg(test)]
    {
        if let Ok(raw) = std::env::var("SURMOUNT_STATUS_UPTIME_SECONDS")
            && let Ok(n) = raw.parse::<f64>()
        {
            return format_uptime_seconds(n);
        }
        format_uptime_seconds(720.0)
    }
    #[cfg(not(test))]
    {
        read_proc_uptime_file(Path::new("/proc/uptime"))
            .map(format_uptime_seconds)
            .unwrap_or_else(|| "unknown".to_string())
    }
}

fn live_unit_probes() -> BTreeMap<String, ComponentProbe> {
    #[cfg(test)]
    {
        if std::env::var_os("SURMOUNT_STATUS_SYSTEMCTL").is_none() {
            return BTreeMap::new();
        }
    }
    let systemctl =
        std::env::var("SURMOUNT_STATUS_SYSTEMCTL").unwrap_or_else(|_| "systemctl".to_string());
    let mut cmd = Command::new(systemctl);
    cmd.args([
        "show",
        "-p",
        "Id",
        "-p",
        "ActiveState",
        "-p",
        "SubState",
        "-p",
        "LoadState",
        "--no-pager",
    ]);
    cmd.args(dashboard_units(ha_enabled()));
    match cmd.output() {
        Ok(out) => parse_systemctl_show(&String::from_utf8_lossy(&out.stdout)),
        Err(_) => BTreeMap::new(),
    }
}

/// Build the payload the status Host handler actually emits.
pub fn systems_status_from_config(config: &AppConfig) -> SystemsStatusPayload {
    // Keep `start_ha_status` live until T7 wires it from main.rs. Do not spawn
    // here: this function is sync and tests call it without a Tokio runtime.
    let _ha_status_entry: fn(&AppConfig) -> tokio::task::JoinHandle<()> = start_ha_status;
    let _ = _ha_status_entry;
    let mut probes = live_unit_probes();
    annotate_splora_listen(config, &mut probes);
    systems_status_from_probes(config, &read_host_uptime(), &probes)
}

/// Serve HTML dashboard, JSON (`/status.json` or Accept), or closed 404.
/// `/admin` and `/admin.json` are the admin HA surface (topology).
pub fn serve_systems_status(config: &AppConfig, path: &str, accept: Option<&str>) -> Response {
    let path_only = path.split('?').next().unwrap_or(path);
    if path_only == "/admin.json" {
        let body = serde_json::to_string(&admin_ha_status_payload())
            .unwrap_or_else(|_| r#"{"surface":"ha_admin"}"#.into());
        return (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
            body,
        )
            .into_response();
    }
    if path_only == "/admin" {
        return (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
            render_admin_ha_status_html(cached_ha_snapshot().as_ref()),
        )
            .into_response();
    }
    let payload = systems_status_from_config(config);
    let want_json = path_only == "/status.json"
        || (path_only == "/"
            && accept.is_some_and(|a| a.to_ascii_lowercase().contains("application/json")));
    if path_only == "/status.json" || (path_only == "/" && want_json) {
        let body = serde_json::to_string(&payload).unwrap_or_else(|_| {
            r#"{"surface":"systems_status","service":"surmount","systems":[]}"#.into()
        });
        return (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
            body,
        )
            .into_response();
    }
    if path_only == "/" {
        return (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
            render_systems_status_html(&payload),
        )
            .into_response();
    }
    (StatusCode::NOT_FOUND, "not found").into_response()
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn linked_text(text: &str, href: Option<&str>) -> String {
    let t = html_escape(text);
    match href {
        Some(h) if !h.is_empty() => format!("<a href=\"{}\">{t}</a>", html_escape(h)),
        _ => t,
    }
}

/// Public HA line: aggregate health only. No node, slot, epoch, lag, or onions.
fn render_public_ha_status_fragment(ha: Option<&HaPublicHealth>) -> String {
    let Some(ha) = ha else {
        return String::new();
    };
    let stale = if ha.stale { "true" } else { "false" };
    let healthy = if ha.healthy { "true" } else { "false" };
    let body = if ha.stale {
        "Public services: status data is stale."
    } else if ha.healthy {
        "Public services are healthy."
    } else {
        "Public services are degraded."
    };
    format!(
        "<p class=\"ha-status\" data-ha-healthy=\"{healthy}\" data-ha-stale=\"{stale}\">{body}</p>\n"
    )
}

/// Admin HA line: node, slot, epoch, lag, process uptime, 24-hour availability.
fn render_admin_ha_status_fragment(ha: Option<&HaStatusSnapshot>) -> String {
    let Some(ha) = ha else {
        return String::new();
    };
    let slot = html_escape(&ha.slot);
    let epoch = ha.epoch;
    let node = html_escape(&ha.active_node);
    let phase = html_escape(&ha.phase);
    let stale = if ha.stale { "true" } else { "false" };
    let lag = match (ha.replication_lag_bytes, ha.replication_lag_ms) {
        (Some(b), Some(ms)) => format!(" Replication lag {b} bytes, {ms} ms."),
        (Some(b), None) => format!(" Replication lag {b} bytes."),
        (None, Some(ms)) => format!(" Replication lag {ms} ms."),
        (None, None) => String::new(),
    };
    let avail = ha
        .availability_24h_ppm
        .map(|p| format!(" 24-hour availability {p} ppm."))
        .unwrap_or_default();
    let proc_up = html_escape(&format_uptime_seconds(ha.uptime_seconds as f64));
    let stale_note = if ha.stale {
        " Status data is stale."
    } else {
        ""
    };
    format!(
        "<p class=\"ha-status\" data-ha-slot=\"{slot}\" data-ha-epoch=\"{epoch}\" \
data-ha-node=\"{node}\" data-ha-phase=\"{phase}\" data-ha-stale=\"{stale}\">\
Active slot {slot}. Epoch {epoch}. Node {node}.{lag} Process uptime {proc_up}.{avail}{stale_note}</p>\n"
    )
}

/// Admin HTML page. Topology stays off the public dashboard.
pub fn render_admin_ha_status_html(ha: Option<&HaStatusSnapshot>) -> String {
    let fragment = render_admin_ha_status_fragment(ha);
    format!(
        r#"<!DOCTYPE html>
<html lang="en" data-surface="ha-admin">
<head>
<meta charset="utf-8"/>
<meta name="robots" content="noindex"/>
<title>Surmount HA admin</title>
</head>
<body data-surface="ha-admin">
<h1>HA admin</h1>
{fragment}</body>
</html>
"#
    )
}

/// Public HTML dashboard. Named systems fields appear in the body.
pub fn render_systems_status_html(payload: &SystemsStatusPayload) -> String {
    let host = html_escape(&payload.host);
    let host_link = linked_text(
        &payload.host,
        https_public_href(&payload.host, "/").as_deref(),
    );
    let primary_link = linked_text(
        &payload.primary_domain,
        https_public_href(&payload.primary_domain, "/").as_deref(),
    );
    let version = html_escape(payload.version);
    let uptime = html_escape(&payload.uptime);
    let splora_rev = html_escape(&payload.splora_rev);
    let splora_state = html_escape(crate::splora_pin::classify(&payload.splora_rev));
    let splora_line = html_escape(&crate::splora_pin::status_line(&payload.splora_rev));
    let ha_line = render_public_ha_status_fragment(payload.ha.as_ref());
    let mut rows = String::new();
    for c in &payload.systems {
        let name = html_escape(&c.name);
        let role = html_escape(&c.role);
        let state = html_escape(&c.state);
        let label = linked_text(&c.name, c.href.as_deref());
        rows.push_str(&format!(
            "<tr data-system=\"{name}\"><th>{label}</th><td data-role=\"{role}\">{role}</td>\
<td data-state=\"{state}\">{state}</td></tr>\n"
        ));
    }
    format!(
        r#"<!DOCTYPE html>
<html lang="en" data-theme="doge" data-surface="systems-status">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width, initial-scale=1"/>
<meta name="color-scheme" content="only dark"/>
<meta name="robots" content="index,follow"/>
<title>Surmount systems status · {host}</title>
<style>
:root, [data-theme="doge"] {{
  color-scheme: only dark;
  --bg: #000000;
  --fg: #FFFFFF;
  --muted: #00FFFF;
  --accent: #00FFFF;
  --ok: #00FF00;
  --border: #FFFFFF;
}}
* {{ box-sizing: border-box; }}
body {{
  margin: 0;
  font-family: ui-sans-serif, system-ui, sans-serif;
  background: var(--bg);
  color: var(--fg);
  min-height: 100vh;
  display: flex;
  flex-direction: column;
}}
main {{
  max-width: 40rem;
  margin: 2rem auto;
  padding: 0 1rem;
  flex: 1;
}}
.eyebrow {{ color: var(--muted); letter-spacing: 0.08em; text-transform: uppercase; font-size: 0.75rem; }}
h1 {{ font-size: 1.5rem; margin: 0.5rem 0 1rem; }}
.host {{ color: var(--muted); }}
a {{ color: var(--accent); }}
a:hover {{ color: var(--ok); }}
table {{ width: 100%; border-collapse: collapse; }}
th, td {{ text-align: left; padding: 0.5rem 0; border-bottom: 1px solid var(--border); }}
th {{ color: var(--ok); }}
th a {{ color: var(--ok); }}
footer {{ padding: 1rem; color: var(--muted); font-size: 0.75rem; }}
</style>
</head>
<body data-theme="doge" data-surface="systems-status">
<main>
<p class="eyebrow">Surmount</p>
<h1>Systems status</h1>
<p class="host">{host_link}</p>
<p>Primary domain {primary_link}. Public systems dashboard on the Axum HTTPS edge. Not the operator console.</p>
<p class="uptime">Host uptime {uptime}.</p>
{ha_line}<p class="splora-pin" data-splora-rev="{splora_rev}" data-splora-pin="{splora_state}">{splora_line}</p>
<table>
<thead><tr><th>system</th><th>role</th><th>status</th></tr></thead>
<tbody>
{rows}</tbody>
</table>
</main>
<footer>surmount {version} · surface systems_status · service surmount</footer>
</body>
</html>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;

    fn probe(active: &str, sub: &str, load: &str, http: Option<u16>) -> ComponentProbe {
        ComponentProbe {
            active_state: active.into(),
            sub_state: sub.into(),
            load_state: load.into(),
            http_status: http,
            socket_accepts: None,
        }
    }

    /// Named contract: payload is non-empty and names the systems the handler emits.
    #[test]
    fn systems_status_payload_emits_named_fields() {
        let cfg = AppConfig::example_test();
        let payload = systems_status_from_config(&cfg);
        assert_eq!(payload.surface, "systems_status");
        assert_eq!(payload.service, "surmount");
        assert!(!payload.version.is_empty());
        assert_eq!(payload.splora_rev, "absent");
        assert_eq!(crate::splora_pin::classify(&payload.splora_rev), "absent");
        assert_eq!(payload.host, "status.example.test");
        assert_eq!(payload.primary_domain, "example.test");
        assert!(
            !payload.systems.is_empty(),
            "systems list must be non-empty"
        );
        let names: Vec<&str> = payload.systems.iter().map(|c| c.name.as_str()).collect();
        for must in ["mail", "edge", "tls", "mta_sts", "console"] {
            assert!(
                names.contains(&must),
                "handler must emit system {must}; got {names:?}"
            );
        }
        let html = render_systems_status_html(&payload);
        assert!(
            html.contains(crate::splora_pin::EXPECTED_SPLORA_REV),
            "status HTML must observe the Splora pin"
        );
        assert!(html.contains("data-surface=\"systems-status\""));
        assert!(html.contains("Systems status"));
        assert!(html.contains("status.example.test"));
        assert!(html.contains("data-system=\"mail\""));
        assert!(html.contains("data-system=\"edge\""));
        assert!(html.contains("data-system=\"tls\""));
        assert!(!html.to_ascii_lowercase().contains("operator console nav"));
        assert!(
            !html.contains("href=\"/mail\"") && !html.contains("href=\"/mail/"),
            "must not link to the operator console mail path: {html}"
        );
        assert!(!html.contains("Dashboard Overview"));
        let json = serde_json::to_value(&payload).unwrap();
        assert_eq!(json["surface"], "systems_status");
        assert!(json["systems"].as_array().unwrap().len() >= 5);
    }

    static HA_SNAPSHOT_TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// Named contract: GET / calls the shipped handler and is 200 non-empty.
    #[tokio::test]
    async fn serve_systems_status_root_is_200_from_real_handler() {
        let _guard = HA_SNAPSHOT_TEST_LOCK.lock().await;
        install_ha_snapshot(None);
        let cfg = AppConfig::example_test();
        let payload = systems_status_from_config(&cfg);
        let resp = serve_systems_status(&cfg, "/", None);
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(resp.into_body(), 64 * 1024)
            .await
            .unwrap();
        let body = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(!body.is_empty(), "systems status body must be non-empty");
        assert_eq!(body, render_systems_status_html(&payload));
        assert!(body.contains(&payload.host));
        assert!(body.contains("data-surface=\"systems-status\""));
        assert!(!body.contains("Dashboard Overview"));
    }

    /// Named contract: JSON is the handler payload, not a hardcoded live blob.
    #[tokio::test]
    async fn serve_systems_status_json_matches_handler_payload() {
        let _guard = HA_SNAPSHOT_TEST_LOCK.lock().await;
        install_ha_snapshot(None);
        let cfg = AppConfig::example_test();
        let expected = serde_json::to_value(systems_status_from_config(&cfg)).unwrap();
        let resp = serve_systems_status(&cfg, "/status.json", None);
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(resp.into_body(), 64 * 1024)
            .await
            .unwrap();
        assert!(!bytes.is_empty(), "JSON body must be non-empty");
        let got: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(got, expected, "JSON must be the live handler payload");
        assert_eq!(got["surface"], "systems_status");
        assert!(got["systems"].as_array().unwrap().len() >= 5);
    }

    /// Named contract: operator console API on the status Host is closed 404.
    #[tokio::test]
    async fn serve_systems_status_console_api_is_404() {
        let cfg = AppConfig::example_test();
        let resp = serve_systems_status(&cfg, "/api/v1/system", None);
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }

    /// Names, hosts, and public URLs are real https hrefs for hosts this product serves.
    #[test]
    fn systems_status_html_includes_https_href_for_named_host() {
        let cfg = AppConfig::example_test();
        let payload = systems_status_from_config(&cfg);
        let html = render_systems_status_html(&payload);
        assert!(
            html.contains("href=\"https://status.example.test/\""),
            "status host must be a clickable https link: {html}"
        );
        assert!(
            html.contains("href=\"https://mail.example.test/\""),
            "mail host must be a clickable https link: {html}"
        );
        assert!(
            html.contains("href=\"https://services.example.test/\""),
            "services host must be a clickable https link: {html}"
        );
        assert!(
            html.contains("href=\"https://example.test/\""),
            "site host must be a clickable https link: {html}"
        );
        assert!(
            html.contains("href=\"https://splora.example.test/testnet/\""),
            "Splora testnet path must be a clickable https link: {html}"
        );
        assert!(
            !html.contains("href=\"#\""),
            "placeholder hash hrefs are not enough: {html}"
        );
        assert!(
            !html.contains("href=\"https://127."),
            "must not put loopback IPs in hrefs: {html}"
        );
        let hrefs: Vec<&str> = payload
            .systems
            .iter()
            .filter_map(|c| c.href.as_deref())
            .collect();
        assert!(
            hrefs.iter().any(|h| h.starts_with("https://")),
            "payload must carry at least one https href: {hrefs:?}"
        );
        assert!(https_public_href("127.0.0.1", "/").is_none());
        assert!(https_public_href("::1", "/").is_none());
        assert_eq!(
            https_public_href("mail.example.test", "/"),
            Some("https://mail.example.test/".into())
        );
    }

    /// Status strings come from the classifier given ActiveState/HTTP samples.
    #[test]
    fn classify_component_status_uses_unit_and_http_samples_not_constant_ok() {
        assert_eq!(
            classify_component_status(&probe("active", "running", "loaded", None)),
            "running"
        );
        assert_eq!(
            classify_component_status(&probe("failed", "failed", "loaded", None)),
            "failed"
        );
        assert_eq!(
            classify_component_status(&probe("inactive", "dead", "loaded", None)),
            "inactive"
        );
        assert_eq!(
            classify_component_status(&probe("active", "listening", "loaded", None)),
            "listening"
        );
        assert_eq!(
            classify_component_status(&probe("active", "running", "loaded", Some(502))),
            "HTTP 502"
        );
        assert_eq!(
            classify_component_status(&probe("inactive", "dead", "not-found", None)),
            "not installed"
        );
        for sample in [
            probe("active", "running", "loaded", None),
            probe("failed", "failed", "loaded", None),
            probe("inactive", "dead", "loaded", None),
            probe("active", "running", "loaded", Some(502)),
        ] {
            let got = classify_component_status(&sample);
            assert_ne!(got, "ok", "must not hard-code ok; got {got} for {sample:?}");
        }
        let cfg = AppConfig::example_test();
        let mut probes = BTreeMap::new();
        probes.insert(
            "stalwart-mail.service".into(),
            probe("failed", "failed", "loaded", None),
        );
        probes.insert(
            "surmount-management-ui.service".into(),
            probe("active", "running", "loaded", Some(502)),
        );
        let payload = systems_status_from_probes(&cfg, "12 minutes", &probes);
        let mail = payload
            .systems
            .iter()
            .find(|c| c.name == "mail")
            .expect("mail row");
        assert_eq!(mail.state, "failed");
        let edge = payload
            .systems
            .iter()
            .find(|c| c.name == "edge")
            .expect("edge row");
        assert_eq!(edge.state, "HTTP 502");
        let html = render_systems_status_html(&payload);
        assert!(html.contains("data-state=\"failed\""));
        assert!(html.contains("data-state=\"HTTP 502\""));
        assert!(!html.contains("data-state=\"ok\""));
    }

    /// Uptime formatter uses standing number law. Quote the exact strings.
    #[test]
    fn format_uptime_seconds_matches_standing_number_law() {
        assert_eq!(format_uptime_seconds(45.0), "45 seconds");
        assert_eq!(format_uptime_seconds(720.0), "12 minutes");
        assert_eq!(format_uptime_seconds(5400.0), "1.5 hours");
        assert_eq!(format_uptime_seconds(90_000.0), "1.0 days");
        assert_eq!(parse_proc_uptime("12345.67 88888.00\n"), Some(12345.67));
        let dir = std::env::temp_dir();
        let path = dir.join(format!(
            "surmount-status-uptime-{}-{}.txt",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::write(&path, "5400.12 100.00\n").unwrap();
        assert_eq!(read_proc_uptime_file(&path), Some(5400.12));
        let _ = std::fs::remove_file(&path);
        let cfg = AppConfig::example_test();
        let payload = systems_status_from_probes(&cfg, "1.5 hours", &BTreeMap::new());
        let html = render_systems_status_html(&payload);
        assert!(
            html.contains("Host uptime 1.5 hours."),
            "HTML must show the formatted uptime: {html}"
        );
        assert_eq!(payload.uptime, "1.5 hours");
    }

    /// Inventory names mail, UI, status, Arti, and Splora testnet (not mainnet).
    #[test]
    fn systems_status_inventory_lists_mail_ui_status_arti_splora_testnet() {
        let cfg = AppConfig::example_test();
        let items = systems_status_inventory(&cfg);
        let ids: Vec<&str> = items.iter().map(|i| i.id).collect();
        for must in [
            "mail",
            "console",
            "status",
            "arti",
            "splora-testnet3",
            "splora-testnet4",
            "splora-mutinynet",
            "splora-liquid",
            "splora-pin",
            "sshd",
        ] {
            assert!(
                ids.contains(&must),
                "inventory must name {must}; got {ids:?}"
            );
        }
        assert!(
            !ids.iter().any(|id| id.contains("mainnet")),
            "must not revive Splora mainnet: {ids:?}"
        );
        assert!(
            !ids.iter().any(|id| *id == "vaultwarden" || *id == "lake"),
            "must not invent Vaultwarden or Lake: {ids:?}"
        );
        let payload = systems_status_from_config(&cfg);
        let names: Vec<&str> = payload.systems.iter().map(|c| c.name.as_str()).collect();
        assert!(names.len() > 5, "more than a stub handful: {names:?}");
        for must in ["mail", "console", "status", "arti", "splora-testnet3"] {
            assert!(
                names.contains(&must),
                "payload must name {must}; got {names:?}"
            );
        }
        let show = parse_systemctl_show(
            "Id=stalwart-mail.service\nLoadState=loaded\nActiveState=active\nSubState=running\n\n\
Id=sshd.service\nLoadState=loaded\nActiveState=failed\nSubState=failed\n",
        );
        assert_eq!(show["stalwart-mail.service"].active_state, "active");
        assert_eq!(show["sshd.service"].active_state, "failed");
    }

    /// Named contract: inventory names the fleet-scanner row.
    #[test]
    fn systems_status_inventory_lists_fleet_scanner() {
        let cfg = AppConfig::example_test();
        let items = systems_status_inventory(&cfg);
        let ids: Vec<&str> = items.iter().map(|i| i.id).collect();
        assert!(
            ids.contains(&"fleet-scanner"),
            "inventory must name fleet-scanner; got {ids:?}"
        );
    }

    /// Named contract: unit active and socket absent is not Up.
    ///
    /// The page's up word is "running". The existing not-up word for a
    /// service that is down is "inactive" (ActiveState=inactive).
    #[test]
    fn splora_active_unit_with_absent_socket_is_not_up() {
        let cfg = AppConfig::example_test();
        assert_eq!(
            splora_dashboard_socket(&cfg, "testnet3")
                .unwrap()
                .to_str()
                .unwrap(),
            "/run/splora/testnet3.http.sock"
        );
        assert_eq!(
            splora_dashboard_socket(&cfg, "testnet4")
                .unwrap()
                .to_str()
                .unwrap(),
            "/run/splora/testnet4.http.sock"
        );
        assert_eq!(
            splora_dashboard_socket(&cfg, "mutinynet")
                .unwrap()
                .to_str()
                .unwrap(),
            "/run/splora/mutinynet.http.sock"
        );
        assert_eq!(
            splora_dashboard_socket(&cfg, "liquid")
                .unwrap()
                .to_str()
                .unwrap(),
            "/run/splora/liquid.http.sock"
        );
        assert!(
            splora_dashboard_socket(&cfg, "mainnet").is_none(),
            "mainnet stays off and must not be shown as Up"
        );
        assert!(
            !DASHBOARD_UNITS.iter().any(|unit| unit.contains("mainnet")),
            "mainnet must not be a dashboard unit: {DASHBOARD_UNITS:?}"
        );

        let mut custom = cfg.clone();
        custom
            .splora_proxy
            .instances
            .push(crate::proxy_vaultwarden::splora::SploraInstance {
                name: "testnet3".into(),
                hosts: Vec::new(),
                http_socket: PathBuf::from("/run/splora/testnet3.http.sock"),
            });
        assert_eq!(
            splora_dashboard_socket(&custom, "testnet3")
                .unwrap()
                .to_str()
                .unwrap(),
            "/run/splora/testnet3.http.sock"
        );

        let missing = std::env::temp_dir().join(format!(
            "surmount-status-absent-socket-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        assert!(
            !unix_socket_accepts(&missing),
            "a missing socket must not count as accepted"
        );

        let mut probes = BTreeMap::new();
        for unit in [
            "splora-testnet3.service",
            "splora-testnet4.service",
            "splora-mutinynet.service",
            "splora-liquid.service",
        ] {
            probes.insert(
                unit.to_string(),
                ComponentProbe {
                    active_state: "active".into(),
                    sub_state: "running".into(),
                    load_state: "loaded".into(),
                    http_status: None,
                    socket_accepts: Some(false),
                },
            );
        }
        let payload = systems_status_from_probes(&cfg, "1 minute", &probes);
        for id in [
            "splora-testnet3",
            "splora-testnet4",
            "splora-mutinynet",
            "splora-liquid",
        ] {
            let row = payload
                .systems
                .iter()
                .find(|c| c.name == id)
                .unwrap_or_else(|| panic!("missing row {id}"));
            assert_eq!(
                row.state, "inactive",
                "{id} unit active with absent socket must not be Up (got {})",
                row.state
            );
            assert_ne!(row.state, "running");
            assert_ne!(row.state, "Up");
        }
        let html = render_systems_status_html(&payload);
        assert!(html.contains("data-state=\"inactive\""));
        assert!(
            !html.contains("data-state=\"running\""),
            "absent socket must not paint running/Up: {html}"
        );
        assert!(!html.contains("data-state=\"Up\""));
        assert!(
            !html.contains("mainnet"),
            "mainnet must not appear on the status page"
        );

        let mut accepting = BTreeMap::new();
        accepting.insert(
            "splora-testnet3.service".into(),
            ComponentProbe {
                active_state: "active".into(),
                sub_state: "running".into(),
                load_state: "loaded".into(),
                http_status: None,
                socket_accepts: Some(true),
            },
        );
        let up = systems_status_from_probes(&cfg, "1 minute", &accepting);
        let up_row = up
            .systems
            .iter()
            .find(|c| c.name == "splora-testnet3")
            .expect("splora-testnet3");
        assert_eq!(
            up_row.state, "running",
            "an accepting socket uses the page up word"
        );
    }

    /// Named contract: an accepted socket whose first HTTP response is 401 is up.
    ///
    /// Splora with public health off uses 401 as the auth gate. That is not
    /// down. The page up word is "running". Status 0 and a real HTTP error
    /// other than that gate stay not up.
    #[test]
    fn splora_accepted_socket_with_http_401_is_up() {
        use std::io::{Read, Write};
        use std::os::unix::net::UnixListener;
        use std::sync::atomic::{AtomicBool, Ordering};

        let dir = std::env::temp_dir().join(format!(
            "sm401-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let sock_path = dir.join("t4.sock");
        let _ = std::fs::remove_file(&sock_path);
        let listener = UnixListener::bind(&sock_path).unwrap();
        let ready = std::sync::Arc::new(AtomicBool::new(false));
        let ready2 = ready.clone();
        let join = std::thread::spawn(move || {
            ready2.store(true, Ordering::SeqCst);
            let response =
                b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.write_all(response);
                let _ = stream.flush();
            }
        });
        while !ready.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        std::thread::sleep(std::time::Duration::from_millis(20));

        assert!(
            unix_socket_accepts(&sock_path),
            "an accepted socket is up when the indexer answers HTTP 401"
        );

        let mut reader = UnixStream::connect(&sock_path).expect("second connect to the 401 stub");
        reader
            .set_read_timeout(Some(std::time::Duration::from_secs(2)))
            .expect("read timeout");
        let mut buf = [0u8; 64];
        let n = reader.read(&mut buf).expect("read the stub status line");
        let text = std::str::from_utf8(&buf[..n]).expect("status line is utf-8");
        let code: u16 = text
            .split_whitespace()
            .nth(1)
            .expect("HTTP status code")
            .parse()
            .expect("numeric status");
        assert_eq!(
            code, 401,
            "the stub's first HTTP response is 401, got {text}"
        );

        let cfg = AppConfig::example_test();
        let mut probes = BTreeMap::new();
        probes.insert(
            "splora-testnet4.service".into(),
            ComponentProbe {
                active_state: "active".into(),
                sub_state: "running".into(),
                load_state: "loaded".into(),
                http_status: Some(code),
                socket_accepts: Some(true),
            },
        );
        let payload = systems_status_from_probes(&cfg, "1 minute", &probes);
        let row = payload
            .systems
            .iter()
            .find(|c| c.name == "splora-testnet4")
            .expect("splora-testnet4");
        assert_eq!(
            row.state, "running",
            "HTTP 401 on an accepted socket is up, not down (got {})",
            row.state
        );
        assert_ne!(row.state, "inactive");
        assert_ne!(row.state, "HTTP 401");
        let html = render_systems_status_html(&payload);
        assert!(
            html.contains("data-system=\"splora-testnet4\""),
            "testnet4 row must be on the page"
        );
        assert!(
            html.contains("data-state=\"running\""),
            "accepted 401 socket must paint the up word: {html}"
        );
        assert_eq!(
            classify_component_status(&ComponentProbe {
                active_state: "active".into(),
                sub_state: "running".into(),
                load_state: "loaded".into(),
                http_status: Some(0),
                socket_accepts: Some(true),
            }),
            "inactive",
            "HTTP 000 stays not up"
        );
        assert_eq!(
            classify_component_status(&ComponentProbe {
                active_state: "active".into(),
                sub_state: "running".into(),
                load_state: "loaded".into(),
                http_status: Some(502),
                socket_accepts: Some(true),
            }),
            "HTTP 502",
            "HTTP 502 on an accepted socket stays not the up word"
        );

        let _ = join.join();
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn sample_ha_snapshot(generated_at: i64) -> HaStatusSnapshot {
        HaStatusSnapshot {
            generated_at,
            active_node: "surmount-1".into(),
            epoch: 7,
            phase: "stable_primary".into(),
            slot: "blue".into(),
            replication_lag_bytes: Some(128),
            replication_lag_ms: Some(12),
            uptime_seconds: 45,
            availability_24h_ppm: Some(999_000),
            stale: false,
            services: vec![
                HaServiceStatus {
                    service: "mail".into(),
                    node: "surmount-1".into(),
                    role: "public".into(),
                    slot: "blue".into(),
                    epoch: 7,
                    phase: "stable_primary".into(),
                    replication_lag_bytes: Some(128),
                    replication_lag_ms: Some(12),
                    uptime_seconds: 45,
                    availability_24h_ppm: Some(999_000),
                    healthy: true,
                    stale: false,
                },
                HaServiceStatus {
                    service: "restricted-admin".into(),
                    node: "surmount-2".into(),
                    role: "private".into(),
                    slot: "green".into(),
                    epoch: 7,
                    phase: "stable_primary".into(),
                    replication_lag_bytes: Some(128),
                    replication_lag_ms: Some(12),
                    uptime_seconds: 45,
                    availability_24h_ppm: Some(999_000),
                    healthy: true,
                    stale: false,
                },
            ],
        }
    }

    async fn response_text(resp: Response) -> String {
        let bytes = axum::body::to_bytes(resp.into_body(), 64 * 1024)
            .await
            .unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    /// Named dest alias: admin HTML/JSON render the active slot and epoch.
    /// Public HTML hides topology; HA fields stay on the admin surface.
    #[tokio::test]
    async fn status_renders_active_slot_and_epoch() {
        let _guard = HA_SNAPSHOT_TEST_LOCK.lock().await;
        let cfg = AppConfig::example_test();
        let handle = start_ha_status(&cfg);
        handle.abort();
        let _ = handle.await;

        install_ha_snapshot(Some(sample_ha_snapshot(unix_now())));

        let cached = cached_ha_snapshot().expect("ha snapshot in cache");
        assert_eq!(cached.slot, "blue");
        assert_eq!(cached.epoch, 7);
        assert!(!cached.stale, "fresh snapshot must not be stale");

        let admin_html_resp = serve_systems_status(&cfg, "/admin", None);
        assert_eq!(admin_html_resp.status(), StatusCode::OK);
        let html = response_text(admin_html_resp).await;
        assert!(
            html.contains("data-ha-slot=\"blue\""),
            "admin HTML must render active slot: {html}"
        );
        assert!(
            html.contains("data-ha-epoch=\"7\""),
            "admin HTML must render epoch: {html}"
        );
        assert!(
            html.contains("Active slot blue."),
            "admin HTML must show slot in English: {html}"
        );
        assert!(
            html.contains("Epoch 7."),
            "admin HTML must show epoch in English: {html}"
        );

        let admin_json_resp = serve_systems_status(&cfg, "/admin.json", None);
        assert_eq!(admin_json_resp.status(), StatusCode::OK);
        let json: serde_json::Value =
            serde_json::from_str(&response_text(admin_json_resp).await).expect("admin json");
        assert_eq!(json["ha"]["slot"], "blue");
        assert_eq!(json["ha"]["epoch"], 7);

        let ha_units = dashboard_units(true);
        assert!(
            !ha_units.contains(&LEGACY_ARTI_UNIT),
            "HA probes must drop the shared Arti unit: {ha_units:?}"
        );
        assert!(
            ha_units
                .iter()
                .any(|u| *u == "surmount-arti-mail-smtp.service"),
            "HA probes must include isolated catalog units: {ha_units:?}"
        );
        assert!(
            dashboard_units(false).contains(&LEGACY_ARTI_UNIT),
            "non-HA probes keep the shared Arti unit"
        );

        install_ha_snapshot(None);
    }

    /// Spec 10: admin JSON and HTML contain node, slot, epoch, lag, uptime, 24h availability.
    #[tokio::test]
    async fn status_reports_node_slot_epoch_lag_uptime() {
        let _guard = HA_SNAPSHOT_TEST_LOCK.lock().await;
        let cfg = AppConfig::example_test();
        let now = unix_now();
        let samples = vec![ProbeSample {
            observer: "surmount-witness".into(),
            node: "surmount-1".into(),
            service: "mail".into(),
            path: "external-clearnet".into(),
            observed_at: now,
            ok: true,
            latency_ms: 12,
            epoch: Some(7),
            slot: Some("blue".into()),
            detail: None,
            replication_lag_bytes: Some(128),
            replication_lag_ms: Some(12),
            uptime_seconds: Some(45),
            phase: Some("stable_primary".into()),
            availability_24h_ppm: Some(999_000),
        }];
        let derived = ha_snapshot_from_probe_samples(&samples, now).expect("derive from samples");
        assert_eq!(derived.active_node, "surmount-1");
        assert_eq!(derived.slot, "blue");
        assert_eq!(derived.epoch, 7);
        assert_eq!(derived.replication_lag_bytes, Some(128));
        assert_eq!(derived.replication_lag_ms, Some(12));
        assert_eq!(derived.uptime_seconds, 45);
        assert_eq!(derived.availability_24h_ppm, Some(999_000));

        let samples_path = std::env::temp_dir().join(format!(
            "surmount-ha-probe-samples-{}-{now}.json",
            std::process::id()
        ));
        std::fs::write(
            &samples_path,
            serde_json::to_vec(&samples).expect("samples json"),
        )
        .expect("write probe samples");
        // SAFETY: dest `--exact` runs this test alone; env is restored below.
        unsafe {
            std::env::set_var("SURMOUNT_HA_PROBE_SAMPLES", &samples_path);
        }
        refresh_ha_snapshot();
        unsafe {
            std::env::remove_var("SURMOUNT_HA_PROBE_SAMPLES");
        }
        let _ = std::fs::remove_file(&samples_path);

        let html = response_text(serve_systems_status(&cfg, "/admin", None)).await;
        assert!(html.contains("data-ha-node=\"surmount-1\""), "{html}");
        assert!(html.contains("data-ha-slot=\"blue\""), "{html}");
        assert!(html.contains("data-ha-epoch=\"7\""), "{html}");
        assert!(html.contains("Node surmount-1."), "{html}");
        assert!(html.contains("Active slot blue."), "{html}");
        assert!(html.contains("Epoch 7."), "{html}");
        assert!(html.contains("Replication lag 128 bytes, 12 ms."), "{html}");
        assert!(html.contains("Process uptime"), "{html}");
        assert!(html.contains("24-hour availability 999000 ppm."), "{html}");

        let json: serde_json::Value = serde_json::from_str(
            &response_text(serve_systems_status(&cfg, "/admin.json", None)).await,
        )
        .expect("admin json");
        assert_eq!(json["ha"]["active_node"], "surmount-1");
        assert_eq!(json["ha"]["slot"], "blue");
        assert_eq!(json["ha"]["epoch"], 7);
        assert_eq!(json["ha"]["replication_lag_bytes"], 128);
        assert_eq!(json["ha"]["replication_lag_ms"], 12);
        assert_eq!(json["ha"]["uptime_seconds"], 45);
        assert_eq!(json["ha"]["availability_24h_ppm"], 999_000);
        assert_eq!(json["ha"]["stale"], false);

        install_ha_snapshot(None);
    }

    /// Spec 10: public HTML/JSON omit private onions, nodes, epochs, lag, private services.
    #[tokio::test]
    async fn status_public_surface_hides_private_topology() {
        let _guard = HA_SNAPSHOT_TEST_LOCK.lock().await;
        let cfg = AppConfig::example_test();
        let mut snap = sample_ha_snapshot(unix_now());
        snap.services.push(HaServiceStatus {
            service: "privatenodeaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion".into(),
            node: "surmount-2".into(),
            role: "private".into(),
            slot: "green".into(),
            epoch: 7,
            phase: "stable_primary".into(),
            replication_lag_bytes: Some(128),
            replication_lag_ms: Some(12),
            uptime_seconds: 45,
            availability_24h_ppm: Some(999_000),
            healthy: true,
            stale: false,
        });
        install_ha_snapshot(Some(snap));

        let public_html = response_text(serve_systems_status(&cfg, "/", None)).await;
        assert!(
            !public_html.contains("surmount-1"),
            "public HTML must hide node: {public_html}"
        );
        assert!(
            !public_html.contains("surmount-2"),
            "public HTML must hide peer node: {public_html}"
        );
        assert!(
            !public_html.contains("data-ha-slot"),
            "public HTML must hide slot: {public_html}"
        );
        assert!(
            !public_html.contains("data-ha-epoch"),
            "public HTML must hide epoch: {public_html}"
        );
        assert!(
            !public_html.contains("Active slot"),
            "public HTML must hide slot English: {public_html}"
        );
        assert!(
            !public_html.contains("Epoch 7"),
            "public HTML must hide epoch English: {public_html}"
        );
        assert!(
            !public_html.contains("Replication lag"),
            "public HTML must hide lag: {public_html}"
        );
        assert!(
            !public_html.contains(".onion"),
            "public HTML must hide onions: {public_html}"
        );
        assert!(
            !public_html.contains("restricted-admin"),
            "public HTML must hide private services: {public_html}"
        );

        let public_json: serde_json::Value = serde_json::from_str(
            &response_text(serve_systems_status(&cfg, "/status.json", None)).await,
        )
        .expect("public json");
        assert!(public_json["ha"]["active_node"].is_null());
        assert!(public_json["ha"]["slot"].is_null());
        assert!(public_json["ha"]["epoch"].is_null());
        assert!(public_json["ha"]["replication_lag_bytes"].is_null());
        assert!(public_json["ha"]["replication_lag_ms"].is_null());
        assert!(
            public_json["ha"].get("services").is_none(),
            "public JSON must omit HA services: {}",
            public_json["ha"]
        );
        let public_text = public_json.to_string();
        assert!(
            !public_text.contains(".onion"),
            "public JSON must hide onions: {public_text}"
        );
        assert!(
            !public_text.contains("restricted-admin"),
            "public JSON must hide private services: {public_text}"
        );
        assert!(
            !public_text.contains("surmount-1"),
            "public JSON must hide node: {public_text}"
        );

        install_ha_snapshot(None);
    }

    /// Spec 10: data older than 30 seconds is marked stale, not healthy.
    #[tokio::test]
    async fn status_marks_stale_snapshot() {
        let _guard = HA_SNAPSHOT_TEST_LOCK.lock().await;
        let cfg = AppConfig::example_test();
        let now = unix_now();
        let mut snap = sample_ha_snapshot(now.saturating_sub(HA_STALE_AFTER_SECS + 1));
        snap.stale = false;
        for s in &mut snap.services {
            s.healthy = true;
            s.stale = false;
        }
        install_ha_snapshot(Some(snap));

        let cached = cached_ha_snapshot().expect("stale snapshot");
        assert!(cached.stale, "snapshot older than 30s must be stale");
        assert!(
            cached.services.iter().all(|s| !s.healthy && s.stale),
            "stale rows must not report healthy: {:?}",
            cached.services
        );

        let public_html = response_text(serve_systems_status(&cfg, "/", None)).await;
        assert!(
            public_html.to_ascii_lowercase().contains("stale"),
            "public HTML must show stale: {public_html}"
        );
        let public_json: serde_json::Value = serde_json::from_str(
            &response_text(serve_systems_status(&cfg, "/status.json", None)).await,
        )
        .expect("public json");
        assert_eq!(public_json["ha"]["stale"], true);
        assert_ne!(public_json["ha"]["healthy"], true);

        let admin_html = response_text(serve_systems_status(&cfg, "/admin", None)).await;
        assert!(
            admin_html.to_ascii_lowercase().contains("stale"),
            "admin HTML must show stale: {admin_html}"
        );
        let admin_json: serde_json::Value = serde_json::from_str(
            &response_text(serve_systems_status(&cfg, "/admin.json", None)).await,
        )
        .expect("admin json");
        assert_eq!(admin_json["ha"]["stale"], true);

        install_ha_snapshot(Some(sample_ha_snapshot(now)));
        let fresh = cached_ha_snapshot().expect("fresh snapshot");
        assert!(!fresh.stale, "fresh snapshot must not be stale");

        install_ha_snapshot(None);
    }
}
