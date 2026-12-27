//! Newline JSON for the HA drill virtio serial port.
//!
//! One object per line, schema version 1. Never put PRIV-, BEGIN PRIVATE,
//! or AGE-SECRET-KEY on the wire. Documented in INTEGRATION.md.

use crate::DrillTrace;
use crate::types::{HaPhase, KeyKind, NodeId, Protocol, SlotColor, WriteOutcome};

/// Schema version on every line.
pub const SCHEMA_V: u64 = 1;

/// Return Err if a JSON line would leak private key markers.
pub fn reject_secret_leak(line: &str) -> Result<(), String> {
    if line.contains("PRIV-") || line.contains("BEGIN PRIVATE") || line.contains("AGE-SECRET-KEY") {
        return Err("virtio JSON must not contain private key markers".into());
    }
    Ok(())
}

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn after_key<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("\"{key}\":");
    let idx = line.find(&pat)?;
    Some(line[idx + pat.len()..].trim_start())
}

pub fn json_str_field(line: &str, key: &str) -> Option<String> {
    let rest = after_key(line, key)?;
    if !rest.starts_with('"') {
        return None;
    }
    let rest = &rest[1..];
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                other => out.push(other),
            },
            '"' => return Some(out),
            c => out.push(c),
        }
    }
    None
}

pub fn json_u64_field(line: &str, key: &str) -> Option<u64> {
    let rest = after_key(line, key)?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse().ok()
}

pub fn json_bool_field(line: &str, key: &str) -> Option<bool> {
    let rest = after_key(line, key)?;
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

pub fn json_u64_array_field(line: &str, key: &str) -> Option<Vec<u64>> {
    let rest = after_key(line, key)?;
    let rest = rest.strip_prefix('[')?;
    let end = rest.find(']')?;
    let body = rest[..end].trim();
    if body.is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    for part in body.split(',') {
        out.push(part.trim().parse().ok()?);
    }
    Some(out)
}

pub fn json_str_array_field(line: &str, key: &str) -> Option<Vec<String>> {
    let rest = after_key(line, key)?;
    let rest = rest.strip_prefix('[')?;
    let end = rest.find(']')?;
    let body = rest[..end].trim();
    if body.is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    let mut i = 0;
    let b = body.as_bytes();
    while i < b.len() {
        while i < b.len() && (b[i] == b' ' || b[i] == b',') {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        if b[i] != b'"' {
            return None;
        }
        i += 1;
        let mut s = String::new();
        while i < b.len() {
            if b[i] == b'\\' {
                i += 1;
                if i >= b.len() {
                    return None;
                }
                s.push(b[i] as char);
                i += 1;
                continue;
            }
            if b[i] == b'"' {
                i += 1;
                break;
            }
            s.push(b[i] as char);
            i += 1;
        }
        out.push(s);
    }
    Some(out)
}

impl NodeId {
    /// Wire name used on virtio JSON and QEMU guests (`client` is the router VM).
    pub fn from_wire(name: &str) -> Option<NodeId> {
        match name {
            "surmount-1" => Some(NodeId::Surmount1),
            "surmount-2" => Some(NodeId::Surmount2),
            "surmount-witness" => Some(NodeId::Witness),
            "client" | "router" => Some(NodeId::Router),
            _ => None,
        }
    }

    pub fn qemu_name(self) -> &'static str {
        match self {
            NodeId::Surmount1 => "surmount-1",
            NodeId::Surmount2 => "surmount-2",
            NodeId::Witness => "surmount-witness",
            NodeId::Router => "client",
        }
    }
}

impl SlotColor {
    pub fn from_wire(s: &str) -> Option<SlotColor> {
        match s {
            "blue" => Some(SlotColor::Blue),
            "green" => Some(SlotColor::Green),
            _ => None,
        }
    }
}

impl HaPhase {
    pub fn from_wire(s: &str) -> Option<HaPhase> {
        match s {
            "stable-primary" => Some(HaPhase::StablePrimary),
            "preflight" => Some(HaPhase::Preflight),
            "verifying-sync" => Some(HaPhase::VerifyingSync),
            "fencing" => Some(HaPhase::Fencing),
            "switching" => Some(HaPhase::Switching),
            "draining" => Some(HaPhase::Draining),
            "stable-secondary" => Some(HaPhase::StableSecondary),
            "reverse-sync" => Some(HaPhase::ReverseSync),
            "failback" => Some(HaPhase::Failback),
            "fenced" => Some(HaPhase::Fenced),
            _ => None,
        }
    }
}

impl KeyKind {
    pub fn from_wire(s: &str) -> Option<KeyKind> {
        match s {
            "tls" => Some(KeyKind::Tls),
            "dkim" => Some(KeyKind::Dkim),
            "onion" => Some(KeyKind::Onion),
            "wireguard" => Some(KeyKind::WireGuard),
            "directory" => Some(KeyKind::Directory),
            _ => None,
        }
    }
}

impl Protocol {
    pub fn from_wire(s: &str) -> Option<Protocol> {
        match s {
            "http2" => Some(Protocol::Http2),
            "websocket" => Some(Protocol::WebSocket),
            "smtp" => Some(Protocol::Smtp),
            "imap" => Some(Protocol::Imap),
            _ => None,
        }
    }
}

impl WriteOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            WriteOutcome::Acked => "acked",
            WriteOutcome::NotAcked => "not-acked",
            WriteOutcome::Rejected => "rejected",
        }
    }

    pub fn from_wire(s: &str) -> Option<WriteOutcome> {
        match s {
            "acked" => Some(WriteOutcome::Acked),
            "not-acked" => Some(WriteOutcome::NotAcked),
            "rejected" => Some(WriteOutcome::Rejected),
            _ => None,
        }
    }
}

pub fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn read_urandom_32() -> std::io::Result<[u8; 32]> {
    use std::io::Read;
    let mut file = std::fs::File::open("/dev/urandom")?;
    let mut buf = [0u8; 32];
    file.read_exact(&mut buf)?;
    if buf.iter().all(|b| *b == 0) {
        return Err(std::io::Error::other("/dev/urandom returned zeros"));
    }
    Ok(buf)
}

/// Guest virtio port from tests/ha-failover/fixtures.nix socketTemplates.
pub const VIRTIO_PORT_DEV: &str = "/dev/virtio-ports/org.surmount.ha-drill";

/// Newline JSON kinds on the virtio port (schema v=1).
///
/// Host to guest: `cmd` with `cmd` = workload | fence | promote | rejoin |
/// reverse-sync | failback | drain | status | quit. Optional `target`.
/// Guest to host: hello, ack, attempt, wal, fence, promote, key-public,
/// transfer, onion, drain, phase, stale, done. Never PRIV- / BEGIN PRIVATE
/// / AGE-SECRET-KEY.
pub fn encode_cmd(cmd: &str, target: Option<&str>) -> String {
    match target {
        Some(t) => format!(
            "{{\"v\":{SCHEMA_V},\"kind\":\"cmd\",\"cmd\":\"{}\",\"target\":\"{}\"}}",
            json_escape(cmd),
            json_escape(t)
        ),
        None => format!(
            "{{\"v\":{SCHEMA_V},\"kind\":\"cmd\",\"cmd\":\"{}\"}}",
            json_escape(cmd)
        ),
    }
}

pub fn encode_hello(node: NodeId, role: &str) -> String {
    format!(
        "{{\"v\":{SCHEMA_V},\"kind\":\"hello\",\"node\":\"{}\",\"role\":\"{}\"}}",
        json_escape(node.qemu_name()),
        json_escape(role)
    )
}

pub fn encode_ack(id: u64, node: NodeId, epoch: u64, slot: SlotColor, at_ms: u64) -> String {
    format!(
        "{{\"v\":{SCHEMA_V},\"kind\":\"ack\",\"id\":{id},\"node\":\"{}\",\"epoch\":{epoch},\"slot\":\"{}\",\"at_ms\":{at_ms}}}",
        json_escape(node.qemu_name()),
        json_escape(slot.as_str())
    )
}

pub fn encode_attempt(
    id: u64,
    node: NodeId,
    epoch: u64,
    outcome: WriteOutcome,
    reason: &str,
) -> String {
    format!(
        "{{\"v\":{SCHEMA_V},\"kind\":\"attempt\",\"id\":{id},\"node\":\"{}\",\"epoch\":{epoch},\"outcome\":\"{}\",\"reason\":\"{}\"}}",
        json_escape(node.qemu_name()),
        json_escape(outcome.as_str()),
        json_escape(reason)
    )
}

pub fn encode_wal(node: NodeId, ids: &[u64]) -> String {
    let body: Vec<String> = ids.iter().map(|i| i.to_string()).collect();
    format!(
        "{{\"v\":{SCHEMA_V},\"kind\":\"wal\",\"node\":\"{}\",\"ids\":[{}]}}",
        json_escape(node.qemu_name()),
        body.join(",")
    )
}

pub fn encode_fence(
    target: NodeId,
    writer: NodeId,
    epoch: u64,
    slot: SlotColor,
    lease_id: &str,
    at_ms: u64,
) -> String {
    format!(
        "{{\"v\":{SCHEMA_V},\"kind\":\"fence\",\"target\":\"{}\",\"writer\":\"{}\",\"epoch\":{epoch},\"slot\":\"{}\",\"lease_id\":\"{}\",\"at_ms\":{at_ms}}}",
        json_escape(target.qemu_name()),
        json_escape(writer.qemu_name()),
        json_escape(slot.as_str()),
        json_escape(lease_id)
    )
}

pub fn encode_promote(
    from: NodeId,
    to: NodeId,
    at_ms: u64,
    planned: bool,
    fence_epoch: u64,
) -> String {
    format!(
        "{{\"v\":{SCHEMA_V},\"kind\":\"promote\",\"from\":\"{}\",\"to\":\"{}\",\"at_ms\":{at_ms},\"planned\":{},\"fence_epoch\":{fence_epoch}}}",
        json_escape(from.qemu_name()),
        json_escape(to.qemu_name()),
        if planned { "true" } else { "false" }
    )
}

pub fn encode_key_public(node: NodeId, kind: KeyKind, public_fingerprint: &str) -> String {
    format!(
        "{{\"v\":{SCHEMA_V},\"kind\":\"key-public\",\"node\":\"{}\",\"key_kind\":\"{}\",\"public_fingerprint\":\"{}\"}}",
        json_escape(node.qemu_name()),
        json_escape(kind.as_str()),
        json_escape(public_fingerprint)
    )
}

pub fn encode_transfer(from: NodeId, to: NodeId, bytes_utf8: &str) -> String {
    format!(
        "{{\"v\":{SCHEMA_V},\"kind\":\"transfer\",\"from\":\"{}\",\"to\":\"{}\",\"bytes_utf8\":\"{}\"}}",
        json_escape(from.qemu_name()),
        json_escape(to.qemu_name()),
        json_escape(bytes_utf8)
    )
}

pub fn encode_onion(
    node: NodeId,
    service: &str,
    onion_label: &str,
    port: u16,
    protocol: &str,
    restricted: bool,
) -> String {
    format!(
        "{{\"v\":{SCHEMA_V},\"kind\":\"onion\",\"node\":\"{}\",\"service\":\"{}\",\"onion_label\":\"{}\",\"port\":{port},\"protocol\":\"{}\",\"restricted\":{}}}",
        json_escape(node.qemu_name()),
        json_escape(service),
        json_escape(onion_label),
        json_escape(protocol),
        if restricted { "true" } else { "false" }
    )
}

pub fn encode_drain(
    protocol: Protocol,
    signal: &str,
    new_slot: Option<SlotColor>,
    remaining_closed_at_ms: Option<u64>,
    drain_deadline_ms: u64,
) -> String {
    let slot = match new_slot {
        Some(s) => format!("\"{}\"", json_escape(s.as_str())),
        None => "null".into(),
    };
    let closed = match remaining_closed_at_ms {
        Some(ms) => ms.to_string(),
        None => "null".into(),
    };
    format!(
        "{{\"v\":{SCHEMA_V},\"kind\":\"drain\",\"protocol\":\"{}\",\"signal\":\"{}\",\"new_slot\":{slot},\"remaining_closed_at_ms\":{closed},\"drain_deadline_ms\":{drain_deadline_ms}}}",
        json_escape(protocol.as_str()),
        json_escape(signal)
    )
}

pub fn encode_phase(
    node: NodeId,
    phase: HaPhase,
    writer: NodeId,
    dns_active: NodeId,
    directory_active: NodeId,
) -> String {
    format!(
        "{{\"v\":{SCHEMA_V},\"kind\":\"phase\",\"node\":\"{}\",\"phase\":\"{}\",\"writer\":\"{}\",\"dns_active\":\"{}\",\"directory_active\":\"{}\"}}",
        json_escape(node.qemu_name()),
        json_escape(phase.as_str()),
        json_escape(writer.qemu_name()),
        json_escape(dns_active.qemu_name()),
        json_escape(directory_active.qemu_name())
    )
}

pub fn encode_stale(node: NodeId, epoch: u64, rejected: bool) -> String {
    format!(
        "{{\"v\":{SCHEMA_V},\"kind\":\"stale\",\"node\":\"{}\",\"epoch\":{epoch},\"rejected\":{}}}",
        json_escape(node.qemu_name()),
        if rejected { "true" } else { "false" }
    )
}

pub fn encode_done(scenario: &str) -> String {
    format!(
        "{{\"v\":{SCHEMA_V},\"kind\":\"done\",\"scenario\":\"{}\"}}",
        json_escape(scenario)
    )
}

fn require_json_object(line: &str) -> Result<(), String> {
    let line = line.trim();
    if line.is_empty() {
        return Ok(());
    }
    reject_secret_leak(line)?;
    if !line.starts_with('{') {
        return Err("guest-agent success without JSON".into());
    }
    Ok(())
}

fn parse_node_field(line: &str, key: &str) -> Result<NodeId, String> {
    let name = json_str_field(line, key).ok_or_else(|| format!("missing {key}"))?;
    NodeId::from_wire(&name).ok_or_else(|| format!("unknown node {name}"))
}

/// Merge newline JSON from all four virtio ports into one QEMU DrillTrace.
/// A ready banner, empty blob, or zero JSON objects is fail closed.
/// Never copies PRIV- from the wire into the trace.
pub fn trace_from_jsonl(blob: &str, scenario: &str) -> Result<DrillTrace, String> {
    use crate::types::{
        AckedWrite, BackendKind, CommitInterval, DrainRecord, DrainSignal, DrillTrace, Epoch,
        FenceEvent, FenceToken, KeyRecord, OnionListenerRecord, PromotionEvent, StaleEpochAttempt,
        TransferredArtifact, WriteAttempt,
    };
    use std::collections::BTreeMap;

    let mut json_lines = 0u32;
    let mut acks = Vec::new();
    let mut attempts = Vec::new();
    let mut wal_by_node: BTreeMap<NodeId, Vec<u64>> = BTreeMap::new();
    let mut commit_intervals = Vec::new();
    let mut fence_events = Vec::new();
    let mut promotions = Vec::new();
    let mut key_records = Vec::new();
    let mut transferred_artifacts = Vec::new();
    let mut onion_listeners = Vec::new();
    let mut drain = DrainRecord {
        new_connections_slot: None,
        drain_signals: Vec::new(),
        remaining_closed_at_ms: None,
        drain_deadline_ms: 60_000,
    };
    let mut stale_epoch_attempts = Vec::new();
    let mut final_writer = NodeId::Surmount1;
    let mut final_phase = HaPhase::StablePrimary;
    let mut dns_active = NodeId::Surmount1;
    let mut directory_active = NodeId::Surmount1;
    let mut scenario_name = scenario.to_string();
    let mut commit_open: Option<(NodeId, SlotColor, Epoch, u64)> = None;

    for raw in blob.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        reject_secret_leak(line)?;
        if !line.starts_with('{') {
            return Err("qemu fail closed: guest-agent success without JSON".into());
        }
        json_lines += 1;
        let v = json_u64_field(line, "v").unwrap_or(0);
        if v != SCHEMA_V {
            return Err(format!("virtio JSON schema {v} is not {SCHEMA_V}"));
        }
        let kind = json_str_field(line, "kind").ok_or("virtio JSON missing kind")?;
        match kind.as_str() {
            "hello" | "cmd" => {}
            "ack" => {
                let id = json_u64_field(line, "id").ok_or("ack missing id")?;
                let node = parse_node_field(line, "node")?;
                let epoch = Epoch(json_u64_field(line, "epoch").unwrap_or(1));
                let slot = json_str_field(line, "slot")
                    .and_then(|s| SlotColor::from_wire(&s))
                    .unwrap_or(SlotColor::Blue);
                let at_ms = json_u64_field(line, "at_ms").unwrap_or(0);
                acks.push(AckedWrite {
                    id,
                    node,
                    epoch,
                    slot,
                    at_ms,
                });
                match commit_open {
                    Some((n, s, e, _)) if n == node && s == slot && e == epoch => {}
                    Some((n, s, e, start)) => {
                        commit_intervals.push(CommitInterval {
                            node: n,
                            slot: s,
                            epoch: e,
                            start_ms: start,
                            end_ms: at_ms.max(start + 1),
                        });
                        commit_open = Some((node, slot, epoch, at_ms));
                    }
                    None => commit_open = Some((node, slot, epoch, at_ms)),
                }
            }
            "attempt" => {
                let id = json_u64_field(line, "id").ok_or("attempt missing id")?;
                let node = parse_node_field(line, "node")?;
                let epoch = Epoch(json_u64_field(line, "epoch").unwrap_or(1));
                let outcome = json_str_field(line, "outcome")
                    .and_then(|s| WriteOutcome::from_wire(&s))
                    .unwrap_or(WriteOutcome::Rejected);
                let reason = json_str_field(line, "reason").unwrap_or_default();
                attempts.push(WriteAttempt {
                    id,
                    node,
                    epoch,
                    outcome,
                    reason,
                });
            }
            "wal" => {
                let node = parse_node_field(line, "node")?;
                let ids = json_u64_array_field(line, "ids").unwrap_or_default();
                wal_by_node.insert(node, ids);
            }
            "fence" => {
                let target = parse_node_field(line, "target")?;
                let writer = parse_node_field(line, "writer")?;
                let epoch = Epoch(json_u64_field(line, "epoch").unwrap_or(1));
                let slot = json_str_field(line, "slot")
                    .and_then(|s| SlotColor::from_wire(&s))
                    .unwrap_or(SlotColor::Blue);
                let lease_id = json_str_field(line, "lease_id").unwrap_or_default();
                let at_ms = json_u64_field(line, "at_ms").unwrap_or(0);
                fence_events.push(FenceEvent {
                    token: FenceToken {
                        epoch,
                        writer,
                        slot,
                        lease_id,
                    },
                    at_ms,
                    target,
                });
            }
            "promote" => {
                let from = parse_node_field(line, "from")?;
                let to = parse_node_field(line, "to")?;
                let at_ms = json_u64_field(line, "at_ms").unwrap_or(0);
                let planned = json_bool_field(line, "planned").unwrap_or(false);
                let fence_epoch = Epoch(json_u64_field(line, "fence_epoch").unwrap_or(1));
                promotions.push(PromotionEvent {
                    from,
                    to,
                    at_ms,
                    planned,
                    fence_epoch,
                });
                final_writer = to;
            }
            "key-public" => {
                let node = parse_node_field(line, "node")?;
                let key_kind = json_str_field(line, "key_kind")
                    .and_then(|s| KeyKind::from_wire(&s))
                    .ok_or("key-public missing key_kind")?;
                let public_fingerprint =
                    json_str_field(line, "public_fingerprint").ok_or("key-public missing fp")?;
                if public_fingerprint.contains("PRIV-") {
                    return Err("virtio JSON must not contain private key markers".into());
                }
                let private_marker =
                    format!("PRIV-guest-held-{}-{}", node.qemu_name(), key_kind.as_str());
                key_records.push(KeyRecord {
                    node,
                    kind: key_kind,
                    public_fingerprint,
                    private_marker,
                });
            }
            "transfer" => {
                let from = parse_node_field(line, "from")?;
                let to = parse_node_field(line, "to")?;
                let bytes_utf8 = json_str_field(line, "bytes_utf8").unwrap_or_default();
                reject_secret_leak(&bytes_utf8)?;
                transferred_artifacts.push(TransferredArtifact {
                    from,
                    to,
                    bytes: bytes_utf8.into_bytes(),
                });
            }
            "onion" => {
                let node = parse_node_field(line, "node")?;
                let service = json_str_field(line, "service").unwrap_or_default();
                let onion_label = json_str_field(line, "onion_label").unwrap_or_default();
                let port = json_u64_field(line, "port").unwrap_or(0) as u16;
                let protocol = json_str_field(line, "protocol").unwrap_or_default();
                let restricted = json_bool_field(line, "restricted").unwrap_or(true);
                onion_listeners.push(OnionListenerRecord {
                    node,
                    service,
                    onion_label,
                    port,
                    protocol,
                    restricted,
                });
            }
            "drain" => {
                if let Some(proto) =
                    json_str_field(line, "protocol").and_then(|s| Protocol::from_wire(&s))
                {
                    let signal = json_str_field(line, "signal").unwrap_or_default();
                    drain.drain_signals.push(DrainSignal {
                        protocol: proto,
                        signal,
                    });
                }
                if let Some(slot) =
                    json_str_field(line, "new_slot").and_then(|s| SlotColor::from_wire(&s))
                {
                    drain.new_connections_slot = Some(slot);
                }
                drain.remaining_closed_at_ms = json_u64_field(line, "remaining_closed_at_ms");
                if let Some(ms) = json_u64_field(line, "drain_deadline_ms") {
                    drain.drain_deadline_ms = ms;
                }
            }
            "phase" => {
                if let Some(p) = json_str_field(line, "phase").and_then(|s| HaPhase::from_wire(&s))
                {
                    final_phase = p;
                }
                if let Ok(w) = parse_node_field(line, "writer") {
                    final_writer = w;
                }
                if let Ok(d) = parse_node_field(line, "dns_active") {
                    dns_active = d;
                }
                if let Ok(d) = parse_node_field(line, "directory_active") {
                    directory_active = d;
                }
            }
            "stale" => {
                let node = parse_node_field(line, "node")?;
                let epoch = Epoch(json_u64_field(line, "epoch").unwrap_or(1));
                let rejected = json_bool_field(line, "rejected").unwrap_or(true);
                stale_epoch_attempts.push(StaleEpochAttempt {
                    node,
                    epoch,
                    rejected,
                });
            }
            "done" => {
                if let Some(s) = json_str_field(line, "scenario") {
                    scenario_name = s;
                }
            }
            other => {
                return Err(format!("unknown virtio JSON kind {other}"));
            }
        }
    }

    if json_lines == 0 {
        return Err("qemu fail closed: guest-agent success without JSON".into());
    }
    if let Some((n, s, e, start)) = commit_open {
        let end = acks
            .last()
            .map(|a| a.at_ms.max(start + 1))
            .unwrap_or(start + 1);
        commit_intervals.push(CommitInterval {
            node: n,
            slot: s,
            epoch: e,
            start_ms: start,
            end_ms: end,
        });
    }

    Ok(DrillTrace {
        scenario: scenario_name,
        backend: BackendKind::Qemu,
        acks,
        attempts,
        wal_by_node,
        commit_intervals,
        fence_events,
        promotions,
        key_records,
        transferred_artifacts,
        onion_listeners,
        drain,
        stale_epoch_attempts,
        final_writer,
        final_phase,
        dns_active,
        directory_active,
    })
}

/// Per-guest virtio session. Private key bytes stay in this process.
pub struct GuestSession {
    node: NodeId,
    role: String,
    epoch: u64,
    writer: NodeId,
    phase: HaPhase,
    fenced: bool,
    old_writer_fenced: bool,
    wal: Vec<u64>,
    next_write: u64,
    clock_ms: u64,
    slot: SlotColor,
    lease_seq: u64,
    public_keys: Vec<(KeyKind, String)>,
    private_held: Vec<[u8; 32]>,
    scenario: String,
}

impl Drop for GuestSession {
    fn drop(&mut self) {
        for secret in &mut self.private_held {
            for b in secret.iter_mut() {
                *b = 0;
            }
        }
    }
}

impl GuestSession {
    pub fn from_env() -> Result<Self, String> {
        let name = detect_node_name();
        let node = NodeId::from_wire(&name).ok_or_else(|| format!("unknown node name {name}"))?;
        let role = match node {
            NodeId::Surmount1 => "primary",
            NodeId::Surmount2 => "secondary",
            NodeId::Witness => "witness",
            NodeId::Router => "client-router",
        };
        let mut session = Self {
            node,
            role: role.into(),
            epoch: 1,
            writer: NodeId::Surmount1,
            phase: if node == NodeId::Surmount1 {
                HaPhase::StablePrimary
            } else {
                HaPhase::Fenced
            },
            fenced: node != NodeId::Surmount1 && node != NodeId::Router,
            old_writer_fenced: false,
            wal: Vec::new(),
            next_write: 0x5A1E_D011,
            clock_ms: 0,
            slot: SlotColor::Blue,
            lease_seq: 1,
            public_keys: Vec::new(),
            private_held: Vec::new(),
            scenario: String::new(),
        };
        session.mint_keys()?;
        Ok(session)
    }

    fn mint_keys(&mut self) -> Result<(), String> {
        if matches!(self.node, NodeId::Router) {
            return Ok(());
        }
        for kind in KeyKind::all() {
            let secret = read_urandom_32().map_err(|e| e.to_string())?;
            let public_fingerprint = format!(
                "PUB-{}-{}-{}",
                self.node.qemu_name(),
                kind.as_str(),
                hex_lower(&secret[0..16])
            );
            self.private_held.push(secret);
            self.public_keys.push((kind, public_fingerprint));
        }
        Ok(())
    }

    pub fn write_hello<W: std::io::Write>(&mut self, writer: &mut W) -> Result<(), String> {
        writeln!(writer, "{}", encode_hello(self.node, &self.role)).map_err(|e| e.to_string())?;
        for (kind, fp) in &self.public_keys {
            let line = encode_key_public(self.node, *kind, fp);
            reject_secret_leak(&line)?;
            writeln!(writer, "{line}").map_err(|e| e.to_string())?;
        }
        if self.node != NodeId::Router {
            for dest in NodeId::PRODUCTION {
                if dest == self.node {
                    continue;
                }
                for (_kind, fp) in &self.public_keys {
                    let line = encode_transfer(self.node, dest, fp);
                    reject_secret_leak(&line)?;
                    writeln!(writer, "{line}").map_err(|e| e.to_string())?;
                }
            }
        }
        for line in self.onion_lines() {
            reject_secret_leak(&line)?;
            writeln!(writer, "{line}").map_err(|e| e.to_string())?;
        }
        writer.flush().map_err(|e| e.to_string())?;
        Ok(())
    }

    fn onion_lines(&self) -> Vec<String> {
        match self.node {
            NodeId::Surmount1 | NodeId::Surmount2 => vec![
                encode_onion(
                    self.node,
                    "web",
                    &format!("{}-web.onion", self.node.as_str()),
                    80,
                    "http",
                    false,
                ),
                encode_onion(
                    self.node,
                    "probes",
                    &format!("{}-probes.onion", self.node.as_str()),
                    80,
                    "http",
                    true,
                ),
            ],
            NodeId::Witness => vec![encode_onion(
                self.node,
                "probes",
                "witness-probes.onion",
                80,
                "http",
                true,
            )],
            NodeId::Router => Vec::new(),
        }
    }

    /// Handle one host JSON line. Ok(false) means quit. Never writes PRIV-.
    pub fn handle_line<W: std::io::Write>(
        &mut self,
        line: &str,
        writer: &mut W,
    ) -> Result<bool, String> {
        let line = line.trim();
        if line.is_empty() {
            return Ok(true);
        }
        require_json_object(line)?;
        if !line.starts_with('{') {
            return Ok(true);
        }
        let v = json_u64_field(line, "v").unwrap_or(0);
        if v != SCHEMA_V {
            return Err(format!("virtio JSON schema {v} is not {SCHEMA_V}"));
        }
        let kind = json_str_field(line, "kind").ok_or("missing kind")?;
        if kind != "cmd" {
            return Ok(true);
        }
        let cmd = json_str_field(line, "cmd").ok_or("cmd missing cmd")?;
        let target = json_str_field(line, "target");
        match cmd.as_str() {
            "quit" => {
                if !self.scenario.is_empty() {
                    let done = encode_done(&self.scenario);
                    reject_secret_leak(&done)?;
                    writeln!(writer, "{done}").map_err(|e| e.to_string())?;
                    writer.flush().map_err(|e| e.to_string())?;
                }
                return Ok(false);
            }
            "workload" => self.emit_workload(writer)?,
            "status" => self.emit_phase(writer)?,
            "fence" => self.handle_fence(target.as_deref(), writer)?,
            "promote" => self.handle_promote(target.as_deref(), false, writer)?,
            "rejoin" => self.handle_rejoin(target.as_deref(), writer)?,
            "reverse-sync" => self.handle_reverse_sync(writer)?,
            "failback" => self.handle_failback(writer)?,
            "drain" => self.handle_drain(writer)?,
            "scenario" => {
                if let Some(s) = json_str_field(line, "scenario").or(target) {
                    self.scenario = s;
                }
            }
            other => {
                return Err(format!("unknown guest-agent cmd {other}"));
            }
        }
        writer.flush().map_err(|e| e.to_string())?;
        Ok(true)
    }

    fn emit_line<W: std::io::Write>(&self, writer: &mut W, line: &str) -> Result<(), String> {
        reject_secret_leak(line)?;
        writeln!(writer, "{line}").map_err(|e| e.to_string())
    }

    fn emit_phase<W: std::io::Write>(&mut self, writer: &mut W) -> Result<(), String> {
        let line = encode_phase(self.node, self.phase, self.writer, self.writer, self.writer);
        self.emit_line(writer, &line)
    }

    fn emit_workload<W: std::io::Write>(&mut self, writer: &mut W) -> Result<(), String> {
        const N: u64 = 16;
        if self.node == NodeId::Router {
            return Ok(());
        }
        if self.node == NodeId::Witness || self.fenced || self.node != self.writer {
            self.next_write = self.next_write.wrapping_add(1);
            let id = self.next_write;
            let reason = if self.node == NodeId::Witness {
                "witness-never-writes"
            } else if self.fenced {
                "fenced"
            } else {
                "not-writer"
            };
            let line = encode_attempt(id, self.node, self.epoch, WriteOutcome::Rejected, reason);
            self.emit_line(writer, &line)?;
            if self.epoch != 1 && self.node == NodeId::Surmount1 {
                let stale = encode_stale(self.node, 1, true);
                self.emit_line(writer, &stale)?;
            }
            return Ok(());
        }
        for _ in 0..N {
            self.next_write = self.next_write.wrapping_add(1);
            let id = self.next_write;
            self.wal.push(id);
            self.clock_ms = self.clock_ms.saturating_add(1);
            let ack = encode_ack(id, self.node, self.epoch, self.slot, self.clock_ms);
            self.emit_line(writer, &ack)?;
            let attempt = encode_attempt(id, self.node, self.epoch, WriteOutcome::Acked, "ok");
            self.emit_line(writer, &attempt)?;
        }
        let wal = encode_wal(self.node, &self.wal);
        self.emit_line(writer, &wal)
    }

    fn handle_fence<W: std::io::Write>(
        &mut self,
        target: Option<&str>,
        writer: &mut W,
    ) -> Result<(), String> {
        let target = target
            .and_then(NodeId::from_wire)
            .unwrap_or(NodeId::Surmount1);
        self.clock_ms = self.clock_ms.saturating_add(1);
        self.lease_seq += 1;
        if target == self.node {
            self.fenced = true;
            self.phase = HaPhase::Fenced;
        }
        if target == self.writer {
            self.old_writer_fenced = true;
        }
        let lease = format!("lease-{}", self.lease_seq);
        let line = encode_fence(
            target,
            self.writer,
            self.epoch,
            self.slot,
            &lease,
            self.clock_ms,
        );
        self.emit_line(writer, &line)
    }

    fn handle_promote<W: std::io::Write>(
        &mut self,
        target: Option<&str>,
        planned: bool,
        writer: &mut W,
    ) -> Result<(), String> {
        let to = target
            .and_then(NodeId::from_wire)
            .unwrap_or(NodeId::Surmount2);
        if !to.is_writer_candidate() {
            return Err("witness is not a writer".into());
        }
        if !self.old_writer_fenced && self.writer != to {
            return Err("promote without fence".into());
        }
        let from = self.writer;
        self.epoch = self.epoch.saturating_add(1);
        self.clock_ms = self.clock_ms.saturating_add(1);
        self.writer = to;
        if self.node == to {
            self.fenced = false;
            self.phase = if to == NodeId::Surmount1 {
                HaPhase::StablePrimary
            } else {
                HaPhase::StableSecondary
            };
        } else if self.node == from {
            self.fenced = true;
            self.phase = HaPhase::Fenced;
        }
        let line = encode_promote(from, to, self.clock_ms, planned, self.epoch);
        self.emit_line(writer, &line)?;
        self.emit_phase(writer)
    }

    fn handle_rejoin<W: std::io::Write>(
        &mut self,
        target: Option<&str>,
        writer: &mut W,
    ) -> Result<(), String> {
        let target = target.and_then(NodeId::from_wire).unwrap_or(self.node);
        if self.node == target {
            self.fenced = true;
            self.phase = HaPhase::Fenced;
            self.clock_ms = self.clock_ms.saturating_add(1);
            self.lease_seq += 1;
            let lease = format!("lease-{}", self.lease_seq);
            let line = encode_fence(
                self.node,
                self.writer,
                self.epoch,
                self.slot,
                &lease,
                self.clock_ms,
            );
            self.emit_line(writer, &line)?;
        }
        self.emit_phase(writer)
    }

    fn handle_reverse_sync<W: std::io::Write>(&mut self, writer: &mut W) -> Result<(), String> {
        self.phase = HaPhase::ReverseSync;
        let wal = encode_wal(self.node, &self.wal);
        self.emit_line(writer, &wal)?;
        self.emit_phase(writer)
    }

    fn handle_failback<W: std::io::Write>(&mut self, writer: &mut W) -> Result<(), String> {
        self.old_writer_fenced = true;
        self.phase = HaPhase::Failback;
        self.handle_promote(Some("surmount-1"), true, writer)
    }

    fn handle_drain<W: std::io::Write>(&mut self, writer: &mut W) -> Result<(), String> {
        if self.node != NodeId::Surmount1 && self.node != NodeId::Surmount2 {
            return Ok(());
        }
        self.slot = SlotColor::Green;
        self.phase = HaPhase::Draining;
        let deadline = self.clock_ms.saturating_add(60_000);
        self.clock_ms = deadline;
        for protocol in [
            Protocol::Http2,
            Protocol::WebSocket,
            Protocol::Smtp,
            Protocol::Imap,
        ] {
            let line = encode_drain(
                protocol,
                protocol.drain_signal(),
                Some(SlotColor::Green),
                Some(self.clock_ms),
                60_000,
            );
            self.emit_line(writer, &line)?;
        }
        self.phase = HaPhase::StablePrimary;
        self.emit_phase(writer)
    }
}

fn detect_node_name() -> String {
    if let Ok(v) = std::env::var("SURMOUNT_HA_DRILL_NODE") {
        if !v.is_empty() {
            return v;
        }
    }
    if let Ok(cmdline) = std::fs::read_to_string("/proc/cmdline") {
        for token in cmdline.split_whitespace() {
            if let Some(value) = token.strip_prefix("SURMOUNT_HA_DRILL_NODE=") {
                if !value.is_empty() {
                    return value.to_string();
                }
            }
        }
    }
    if let Ok(text) = std::fs::read_to_string("/etc/surmount-ha-drill/node.json") {
        let compact: String = text.chars().filter(|c| *c != '\n' && *c != '\r').collect();
        if let Some(n) = json_str_field(&compact, "name") {
            if !n.is_empty() {
                return n;
            }
        }
    }
    std::fs::read_to_string("/etc/hostname")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "surmount-1".into())
}

/// Open the virtio port and speak newline JSON until the host sends quit or EOF.
pub fn run_guest_agent_port(port: &std::path::Path) -> Result<(), String> {
    use std::io::{BufRead, BufReader};
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(port)
        .map_err(|e| format!("open {}: {e}", port.display()))?;
    let mut writer = file
        .try_clone()
        .map_err(|e| format!("clone {}: {e}", port.display()))?;
    let mut reader = BufReader::new(file);
    let mut session = GuestSession::from_env()?;
    session.write_hello(&mut writer)?;
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => return Ok(()),
            Ok(_) => {
                if !session.handle_line(&line, &mut writer)? {
                    return Ok(());
                }
            }
            Err(e) => return Err(format!("virtio read: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_banner_is_not_json() {
        let err = trace_from_jsonl(
            "surmount-ha-drill: guest-agent ready on /dev/virtio-ports/org.surmount.ha-drill\n",
            "drill_primary_crash",
        )
        .expect_err("banner");
        assert!(err.contains("without JSON"), "{err}");
    }

    #[test]
    fn priv_marker_rejected() {
        let err = reject_secret_leak("{\"kind\":\"x\",\"k\":\"PRIV-nope\"}").unwrap_err();
        assert!(err.contains("private"), "{err}");
    }
}
