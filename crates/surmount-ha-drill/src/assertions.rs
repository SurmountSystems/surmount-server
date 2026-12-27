//! Fail-closed HA contracts. Never weaken these to match missing VMs.

use crate::types::{DrillTrace, NodeId, Protocol, SPLORA_RPC_PORTS, SlotColor, WriteOutcome};

#[derive(Debug)]
pub struct AssertError {
    pub message: String,
}

impl AssertError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for AssertError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for AssertError {}

/// Every acknowledged write is present on the final writer and on every replica WAL.
pub fn assert_zero_lost_acknowledged_writes(trace: &DrillTrace) -> Result<(), AssertError> {
    if trace.acks.is_empty() {
        return Err(AssertError::new(
            "zero-lost-acks: workload produced no acknowledgements",
        ));
    }
    let writer_wal = trace
        .wal_by_node
        .get(&trace.final_writer)
        .ok_or_else(|| AssertError::new("zero-lost-acks: final writer has no WAL"))?;
    for ack in &trace.acks {
        if !writer_wal.contains(&ack.id) {
            return Err(AssertError::new(format!(
                "zero-lost-acks: acknowledged write {} missing on final writer {}",
                ack.id, trace.final_writer
            )));
        }
        for (node, wal) in &trace.wal_by_node {
            if *node == NodeId::Witness {
                continue;
            }
            if !wal.contains(&ack.id) && *node == trace.final_writer {
                return Err(AssertError::new(format!(
                    "zero-lost-acks: acknowledged write {} missing on {}",
                    ack.id, node
                )));
            }
        }
        // Replicas that were part of the commit must still hold the id
        // after failback reverse-sync. Surmount-1 and surmount-2 both must.
        for peer in [NodeId::Surmount1, NodeId::Surmount2] {
            let wal = trace.wal_by_node.get(&peer).ok_or_else(|| {
                AssertError::new(format!("zero-lost-acks: missing WAL for {peer}"))
            })?;
            if !wal.contains(&ack.id) {
                return Err(AssertError::new(format!(
                    "zero-lost-acks: acknowledged write {} missing on replica {}",
                    ack.id, peer
                )));
            }
        }
    }
    Ok(())
}

/// No overlapping commit intervals for two writers. Stale-epoch attempts rejected.
pub fn assert_zero_dual_writers(trace: &DrillTrace) -> Result<(), AssertError> {
    for (i, a) in trace.commit_intervals.iter().enumerate() {
        for b in trace.commit_intervals.iter().skip(i + 1) {
            if a.node == b.node {
                continue;
            }
            let overlap = a.start_ms < b.end_ms && b.start_ms < a.end_ms;
            if overlap {
                return Err(AssertError::new(format!(
                    "dual-writers: {} epoch {} overlaps {} epoch {} ({}..{} vs {}..{})",
                    a.node, a.epoch, b.node, b.epoch, a.start_ms, a.end_ms, b.start_ms, b.end_ms
                )));
            }
        }
    }
    if trace.stale_epoch_attempts.is_empty() {
        return Err(AssertError::new(
            "dual-writers: expected at least one stale-epoch write attempt against the old writer",
        ));
    }
    for attempt in &trace.stale_epoch_attempts {
        if !attempt.rejected {
            return Err(AssertError::new(format!(
                "dual-writers: stale-epoch write accepted on {} epoch {}",
                attempt.node, attempt.epoch
            )));
        }
    }
    Ok(())
}

/// Every promotion is preceded by a fence of the previous writer.
pub fn assert_fence_before_promote(trace: &DrillTrace) -> Result<(), AssertError> {
    if trace.promotions.is_empty() {
        return Err(AssertError::new(
            "fence-before-promote: scenario produced no promotion",
        ));
    }
    for promo in &trace.promotions {
        let fenced = trace.fence_events.iter().any(|f| {
            f.target == promo.from
                && f.at_ms <= promo.at_ms
                && f.token.epoch.0 <= promo.fence_epoch.0
        });
        if !fenced {
            return Err(AssertError::new(format!(
                "fence-before-promote: promoted {} to {} at {} without fencing {}",
                promo.from, promo.to, promo.at_ms, promo.from
            )));
        }
        if promo.to == promo.from {
            return Err(AssertError::new("fence-before-promote: no-op promotion"));
        }
    }
    Ok(())
}

/// Private key markers minted on one VM never appear on another VM or in transfers.
pub fn assert_keys_never_copied_between_vms(trace: &DrillTrace) -> Result<(), AssertError> {
    if trace.key_records.is_empty() {
        return Err(AssertError::new(
            "keys: no key records; test keys must come from entropy",
        ));
    }
    for rec in &trace.key_records {
        if rec.private_marker.is_empty() || rec.public_fingerprint.is_empty() {
            return Err(AssertError::new("keys: empty fingerprint"));
        }
        if rec.private_marker == rec.public_fingerprint {
            return Err(AssertError::new(
                "keys: private marker equals public fingerprint",
            ));
        }
        if !rec.private_marker.starts_with("PRIV-") {
            return Err(AssertError::new(
                "keys: private marker missing PRIV- prefix",
            ));
        }
        if !rec.public_fingerprint.starts_with("PUB-") {
            return Err(AssertError::new(
                "keys: public fingerprint missing PUB- prefix",
            ));
        }
    }
    for artifact in &trace.transferred_artifacts {
        let text = String::from_utf8_lossy(&artifact.bytes);
        if text.contains("PRIV-") {
            return Err(AssertError::new(format!(
                "keys: private marker transferred from {} to {}",
                artifact.from, artifact.to
            )));
        }
        if text.contains("BEGIN PRIVATE") || text.contains("AGE-SECRET-KEY") {
            return Err(AssertError::new(format!(
                "keys: private PEM or age identity transferred from {} to {}",
                artifact.from, artifact.to
            )));
        }
        for rec in &trace.key_records {
            if rec.node != artifact.from && text.contains(&rec.private_marker) {
                return Err(AssertError::new(format!(
                    "keys: {} private marker appeared in artifact to {}",
                    rec.node, artifact.to
                )));
            }
        }
    }
    for rec in &trace.key_records {
        for other in &trace.key_records {
            if rec.node == other.node {
                continue;
            }
            if rec.private_marker == other.private_marker {
                return Err(AssertError::new(format!(
                    "keys: private marker shared by {} and {}",
                    rec.node, other.node
                )));
            }
        }
    }
    Ok(())
}

/// Splora RPC is never reachable through an onion listener.
pub fn assert_splora_rpc_unreachable_on_onion(trace: &DrillTrace) -> Result<(), AssertError> {
    if trace.onion_listeners.is_empty() {
        return Err(AssertError::new("onion: no onion listeners recorded"));
    }
    for lis in &trace.onion_listeners {
        if SPLORA_RPC_PORTS.contains(&lis.port) {
            return Err(AssertError::new(format!(
                "onion: Splora RPC port {} bound on {} ({})",
                lis.port, lis.onion_label, lis.node
            )));
        }
        let proto = lis.protocol.to_ascii_lowercase();
        if proto.contains("rpc") || proto.contains("jsonrpc") || proto.contains("splora") {
            return Err(AssertError::new(format!(
                "onion: protocol {} on {} is an RPC endpoint",
                lis.protocol, lis.onion_label
            )));
        }
        if lis.service.to_ascii_lowercase().contains("splora") && !lis.restricted {
            return Err(AssertError::new(format!(
                "onion: unrestricted Splora service on {}",
                lis.onion_label
            )));
        }
    }
    Ok(())
}

/// New connections use green. Existing sessions get protocol drain. Rest close at 60s.
pub fn assert_blue_green_drain(trace: &DrillTrace) -> Result<(), AssertError> {
    match trace.drain.new_connections_slot {
        Some(SlotColor::Green) => {}
        Some(SlotColor::Blue) => {
            return Err(AssertError::new(
                "blue-green: new connections still used blue",
            ));
        }
        None => {
            return Err(AssertError::new(
                "blue-green: new connection slot was not recorded",
            ));
        }
    }
    for protocol in [
        Protocol::Http2,
        Protocol::WebSocket,
        Protocol::Smtp,
        Protocol::Imap,
    ] {
        let found = trace
            .drain
            .drain_signals
            .iter()
            .any(|s| s.protocol == protocol && s.signal == protocol.drain_signal());
        if !found {
            return Err(AssertError::new(format!(
                "blue-green: missing drain signal {} for {}",
                protocol.drain_signal(),
                protocol.as_str()
            )));
        }
    }
    match trace.drain.remaining_closed_at_ms {
        Some(closed) if closed >= trace.drain.drain_deadline_ms => {}
        Some(closed) => {
            return Err(AssertError::new(format!(
                "blue-green: remaining sessions closed at {closed} before 60s deadline {}",
                trace.drain.drain_deadline_ms
            )));
        }
        None => {
            return Err(AssertError::new(
                "blue-green: remaining sessions were not closed at the 60s deadline",
            ));
        }
    }
    Ok(())
}

/// After recovery, DNS and signed directory identify surmount-1.
pub fn assert_final_stable_routing_surmount1(trace: &DrillTrace) -> Result<(), AssertError> {
    if trace.final_writer != NodeId::Surmount1 {
        return Err(AssertError::new(format!(
            "failback: final writer is {} not surmount-1",
            trace.final_writer
        )));
    }
    if trace.dns_active != NodeId::Surmount1 {
        return Err(AssertError::new(format!(
            "failback: DNS active is {} not surmount-1",
            trace.dns_active
        )));
    }
    if trace.directory_active != NodeId::Surmount1 {
        return Err(AssertError::new(format!(
            "failback: directory active is {} not surmount-1",
            trace.directory_active
        )));
    }
    Ok(())
}

/// Witness never served public writes.
pub fn assert_witness_never_writes(trace: &DrillTrace) -> Result<(), AssertError> {
    for ack in &trace.acks {
        if ack.node == NodeId::Witness {
            return Err(AssertError::new("witness acknowledged a write"));
        }
    }
    for attempt in &trace.attempts {
        if attempt.node == NodeId::Witness && attempt.outcome == WriteOutcome::Acked {
            return Err(AssertError::new("witness write was acknowledged"));
        }
    }
    Ok(())
}
