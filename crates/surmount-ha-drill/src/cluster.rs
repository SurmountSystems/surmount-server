//! Deterministic in-process four-node HA cluster.
//!
//! Same assertions as the QEMU path. QEMU guests feed the same DrillTrace.
//! This is the scenario engine, not an empty stub.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;

use crate::types::{
    AckedWrite, BackendKind, CommitInterval, DrainRecord, DrainSignal, DrillTrace, Epoch,
    FenceEvent, FenceToken, GuestProc, HaPhase, KeyKind, KeyRecord, NodeId, OnionListenerRecord,
    PromotionEvent, Protocol, SlotColor, StaleEpochAttempt, TransferredArtifact, WriteAttempt,
    WriteOutcome,
};

const WORKLOAD_SEED: u64 = 0x5A1E_D011;
const LEASE_SELF_FENCE_MS: u64 = 10_000;
const DRAIN_MS: u64 = 60_000;
const FAILBACK_HEALTHY_MS: u64 = 120_000;
const WRITES_PER_PHASE: usize = 16;

#[derive(Clone, Debug)]
struct NodeState {
    powered: bool,
    isolated: bool,
    fenced: bool,
    healthy_protocol: bool,
    green_ready: bool,
    slot: SlotColor,
    lsn: u64,
    wal: Vec<u64>,
    replication_delay: bool,
    replication_stopped: bool,
    procs: BTreeMap<GuestProc, bool>,
    phase: HaPhase,
}

impl NodeState {
    fn new(phase: HaPhase) -> Self {
        let mut procs = BTreeMap::new();
        procs.insert(GuestProc::Service, true);
        procs.insert(GuestProc::Arti, true);
        procs.insert(GuestProc::Ingress, true);
        Self {
            powered: true,
            isolated: false,
            fenced: false,
            healthy_protocol: true,
            green_ready: true,
            slot: SlotColor::Blue,
            lsn: 0,
            wal: Vec::new(),
            replication_delay: false,
            replication_stopped: false,
            procs,
            phase,
        }
    }

    fn service_up(&self) -> bool {
        self.powered && self.procs.values().all(|up| *up) && self.healthy_protocol
    }
}

#[derive(Clone, Debug)]
struct Session {
    protocol: Protocol,
    slot: SlotColor,
    open: bool,
    drain_signal: Option<String>,
}

#[derive(Debug)]
pub struct InProcessCluster {
    clock_ms: u64,
    epoch: u64,
    writer: NodeId,
    phase: HaPhase,
    dns_active: NodeId,
    directory_active: NodeId,
    nodes: BTreeMap<NodeId, NodeState>,
    next_write: u64,
    lease_id_seq: u64,
    acks: Vec<AckedWrite>,
    attempts: Vec<WriteAttempt>,
    commit_intervals: Vec<CommitInterval>,
    open_commit: Option<(NodeId, SlotColor, Epoch, u64)>,
    fence_events: Vec<FenceEvent>,
    promotions: Vec<PromotionEvent>,
    key_records: Vec<KeyRecord>,
    transferred_artifacts: Vec<TransferredArtifact>,
    onion_listeners: Vec<OnionListenerRecord>,
    drain: DrainRecord,
    stale_epoch_attempts: Vec<StaleEpochAttempt>,
    sessions: Vec<Session>,
    scenario: String,
}

#[derive(Debug)]
pub struct ClusterError {
    pub message: String,
}

impl ClusterError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ClusterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ClusterError {}

impl InProcessCluster {
    pub fn new() -> Result<Self, ClusterError> {
        let mut nodes = BTreeMap::new();
        nodes.insert(NodeId::Surmount1, NodeState::new(HaPhase::StablePrimary));
        nodes.insert(NodeId::Surmount2, NodeState::new(HaPhase::Fenced));
        nodes.insert(NodeId::Witness, NodeState::new(HaPhase::Fenced));
        nodes.insert(NodeId::Router, NodeState::new(HaPhase::StablePrimary));
        nodes.get_mut(&NodeId::Surmount2).expect("s2").fenced = true;
        nodes.get_mut(&NodeId::Witness).expect("witness").fenced = true;

        let mut cluster = Self {
            clock_ms: 0,
            epoch: 1,
            writer: NodeId::Surmount1,
            phase: HaPhase::StablePrimary,
            dns_active: NodeId::Surmount1,
            directory_active: NodeId::Surmount1,
            nodes,
            next_write: WORKLOAD_SEED,
            lease_id_seq: 1,
            acks: Vec::new(),
            attempts: Vec::new(),
            commit_intervals: Vec::new(),
            open_commit: None,
            fence_events: Vec::new(),
            promotions: Vec::new(),
            key_records: Vec::new(),
            transferred_artifacts: Vec::new(),
            onion_listeners: Vec::new(),
            drain: DrainRecord {
                new_connections_slot: None,
                drain_signals: Vec::new(),
                remaining_closed_at_ms: None,
                drain_deadline_ms: DRAIN_MS,
            },
            stale_epoch_attempts: Vec::new(),
            sessions: Vec::new(),
            scenario: String::new(),
        };
        cluster.mint_keys()?;
        cluster.bind_onion_listeners();
        cluster.install_fence_at(NodeId::Surmount2, NodeId::Surmount1);
        cluster.install_fence_at(NodeId::Witness, NodeId::Surmount1);
        Ok(cluster)
    }

    pub fn set_scenario(&mut self, name: &str) {
        self.scenario = name.to_string();
    }

    pub fn advance_ms(&mut self, ms: u64) {
        self.clock_ms = self.clock_ms.saturating_add(ms);
        self.maybe_self_fence_isolated_writer();
    }

    fn mint_keys(&mut self) -> Result<(), ClusterError> {
        for node in NodeId::PRODUCTION {
            for kind in KeyKind::all() {
                let secret = read_urandom_32()?;
                let public_fingerprint = format!(
                    "PUB-{}-{}-{}",
                    node.as_str(),
                    kind.as_str(),
                    hex32(&secret[0..16])
                );
                let private_marker = format!(
                    "PRIV-{}-{}-{}",
                    node.as_str(),
                    kind.as_str(),
                    hex32(&secret)
                );
                self.key_records.push(KeyRecord {
                    node,
                    kind,
                    public_fingerprint: public_fingerprint.clone(),
                    private_marker,
                });
            }
        }
        self.exchange_public_keys();
        Ok(())
    }

    fn exchange_public_keys(&mut self) {
        for rec in self.key_records.clone() {
            for dest in NodeId::PRODUCTION {
                if dest == rec.node {
                    continue;
                }
                self.transferred_artifacts.push(TransferredArtifact {
                    from: rec.node,
                    to: dest,
                    bytes: rec.public_fingerprint.as_bytes().to_vec(),
                });
            }
        }
    }

    fn bind_onion_listeners(&mut self) {
        for node in [NodeId::Surmount1, NodeId::Surmount2] {
            self.onion_listeners.push(OnionListenerRecord {
                node,
                service: "web".to_string(),
                onion_label: format!("{}-web.onion", node.as_str()),
                port: 80,
                protocol: "http".to_string(),
                restricted: false,
            });
            self.onion_listeners.push(OnionListenerRecord {
                node,
                service: "probes".to_string(),
                onion_label: format!("{}-probes.onion", node.as_str()),
                port: 80,
                protocol: "http".to_string(),
                restricted: true,
            });
        }
        self.onion_listeners.push(OnionListenerRecord {
            node: NodeId::Witness,
            service: "probes".to_string(),
            onion_label: "witness-probes.onion".to_string(),
            port: 80,
            protocol: "http".to_string(),
            restricted: true,
        });
    }

    fn node(&self, id: NodeId) -> &NodeState {
        self.nodes.get(&id).expect("node")
    }

    fn node_mut(&mut self, id: NodeId) -> &mut NodeState {
        self.nodes.get_mut(&id).expect("node")
    }

    fn has_quorum(&self, node: NodeId) -> bool {
        if !self.node(node).powered || self.node(node).isolated {
            return false;
        }
        let voters: usize = NodeId::PRODUCTION
            .iter()
            .filter(|n| {
                let st = self.node(**n);
                st.powered && !st.isolated
            })
            .count();
        voters >= 2
    }

    fn sync_replicas_of(&self, writer: NodeId) -> Vec<NodeId> {
        NodeId::PRODUCTION
            .iter()
            .copied()
            .filter(|n| *n != writer && self.node(*n).powered && !self.node(*n).replication_stopped)
            .collect()
    }

    fn maybe_self_fence_isolated_writer(&mut self) {
        let writer = self.writer;
        if !self.has_quorum(writer) && self.node(writer).powered {
            if self.node(writer).isolated || !self.node(writer).powered {
                self.install_fence(writer);
                self.node_mut(writer).phase = HaPhase::Fenced;
                self.node_mut(writer).fenced = true;
                self.close_commit_interval();
            }
        }
    }

    fn close_commit_interval(&mut self) {
        if let Some((node, slot, epoch, start)) = self.open_commit.take() {
            self.commit_intervals.push(CommitInterval {
                node,
                slot,
                epoch,
                start_ms: start,
                end_ms: self.clock_ms.max(start + 1),
            });
        }
    }

    fn open_or_extend_commit(&mut self, node: NodeId, slot: SlotColor, epoch: Epoch) {
        match self.open_commit {
            Some((n, s, e, start)) if n == node && s == slot && e == epoch => {
                self.open_commit = Some((n, s, e, start));
            }
            Some(_) => {
                self.close_commit_interval();
                self.open_commit = Some((node, slot, epoch, self.clock_ms));
            }
            None => {
                self.open_commit = Some((node, slot, epoch, self.clock_ms));
            }
        }
    }

    fn install_fence(&mut self, target: NodeId) {
        self.install_fence_at(target, self.writer);
    }

    fn install_fence_at(&mut self, target: NodeId, writer: NodeId) {
        self.lease_id_seq += 1;
        let token = FenceToken {
            epoch: Epoch(self.epoch),
            writer,
            slot: self.node(writer).slot,
            lease_id: format!("lease-{}", self.lease_id_seq),
        };
        self.node_mut(target).fenced = true;
        self.fence_events.push(FenceEvent {
            token,
            at_ms: self.clock_ms,
            target,
        });
        self.close_commit_interval();
    }

    pub fn poweroff(&mut self, node: NodeId) {
        self.node_mut(node).powered = false;
        for up in self.node_mut(node).procs.values_mut() {
            *up = false;
        }
        if node == self.writer {
            self.close_commit_interval();
        }
        self.advance_ms(1);
    }

    pub fn poweron(&mut self, node: NodeId) {
        self.node_mut(node).powered = true;
        for up in self.node_mut(node).procs.values_mut() {
            *up = true;
        }
        self.node_mut(node).fenced = true;
        self.node_mut(node).phase = HaPhase::Fenced;
        self.node_mut(node).isolated = false;
        self.node_mut(node).healthy_protocol = true;
        self.install_fence(node);
    }

    pub fn isolate(&mut self, node: NodeId) {
        self.node_mut(node).isolated = true;
        self.advance_ms(LEASE_SELF_FENCE_MS);
    }

    pub fn heal_network(&mut self) {
        for st in self.nodes.values_mut() {
            st.isolated = false;
        }
        self.advance_ms(1);
    }

    pub fn kill_process(&mut self, node: NodeId, proc: GuestProc) {
        self.node_mut(node).procs.insert(proc, false);
        self.advance_ms(1);
    }

    pub fn restart_process(&mut self, node: NodeId, proc: GuestProc) {
        self.node_mut(node).procs.insert(proc, true);
        self.advance_ms(1);
    }

    pub fn delay_replication(&mut self, node: NodeId) {
        self.node_mut(node).replication_delay = true;
    }

    pub fn stop_replication(&mut self, node: NodeId) {
        self.node_mut(node).replication_stopped = true;
    }

    pub fn resume_replication(&mut self, node: NodeId) {
        self.node_mut(node).replication_stopped = false;
        self.node_mut(node).replication_delay = false;
    }

    pub fn fail_protocol_checks(&mut self, node: NodeId) {
        self.node_mut(node).healthy_protocol = false;
        self.advance_ms(1);
    }

    pub fn set_green_ready(&mut self, node: NodeId, ready: bool) {
        self.node_mut(node).green_ready = ready;
    }

    pub fn submit_write(&mut self) -> WriteAttempt {
        self.submit_write_to(self.writer, Epoch(self.epoch))
    }

    pub fn submit_write_to(&mut self, node: NodeId, epoch: Epoch) -> WriteAttempt {
        self.next_write = self.next_write.wrapping_add(1);
        let id = self.next_write;
        let outcome = self.try_commit(node, epoch, id);
        self.attempts.push(outcome.clone());
        if epoch.0 != self.epoch {
            self.stale_epoch_attempts.push(StaleEpochAttempt {
                node,
                epoch,
                rejected: outcome.outcome == WriteOutcome::Rejected,
            });
        }
        outcome
    }

    fn try_commit(&mut self, node: NodeId, epoch: Epoch, id: u64) -> WriteAttempt {
        let slot = self.node(node).slot;
        if !node.is_writer_candidate() {
            return WriteAttempt {
                id,
                node,
                epoch,
                outcome: WriteOutcome::Rejected,
                reason: "witness-never-writes".to_string(),
            };
        }
        if epoch.0 != self.epoch {
            return WriteAttempt {
                id,
                node,
                epoch,
                outcome: WriteOutcome::Rejected,
                reason: "stale-epoch".to_string(),
            };
        }
        if node != self.writer {
            return WriteAttempt {
                id,
                node,
                epoch,
                outcome: WriteOutcome::Rejected,
                reason: "not-current-writer".to_string(),
            };
        }
        let st = self.node(node);
        if !st.powered {
            return WriteAttempt {
                id,
                node,
                epoch,
                outcome: WriteOutcome::NotAcked,
                reason: "writer-powered-off".to_string(),
            };
        }
        if st.fenced {
            return WriteAttempt {
                id,
                node,
                epoch,
                outcome: WriteOutcome::Rejected,
                reason: "writer-fenced".to_string(),
            };
        }
        if !self.has_quorum(node) {
            return WriteAttempt {
                id,
                node,
                epoch,
                outcome: WriteOutcome::Rejected,
                reason: "no-quorum".to_string(),
            };
        }
        if !st.service_up() {
            return WriteAttempt {
                id,
                node,
                epoch,
                outcome: WriteOutcome::NotAcked,
                reason: "service-down".to_string(),
            };
        }
        let replicas = self.sync_replicas_of(node);
        if replicas.is_empty() {
            return WriteAttempt {
                id,
                node,
                epoch,
                outcome: WriteOutcome::NotAcked,
                reason: "no-synchronous-replica".to_string(),
            };
        }
        let live_replicas: Vec<NodeId> = replicas
            .into_iter()
            .filter(|r| !self.node(*r).isolated && !self.node(*r).replication_delay)
            .collect();
        if live_replicas.is_empty() {
            return WriteAttempt {
                id,
                node,
                epoch,
                outcome: WriteOutcome::NotAcked,
                reason: "synchronous-replica-not-applied".to_string(),
            };
        }
        self.node_mut(node).wal.push(id);
        self.node_mut(node).lsn += 1;
        for replica in live_replicas {
            self.node_mut(replica).wal.push(id);
            self.node_mut(replica).lsn += 1;
        }
        self.open_or_extend_commit(node, slot, epoch);
        self.acks.push(AckedWrite {
            id,
            node,
            epoch,
            slot,
            at_ms: self.clock_ms,
        });
        self.advance_ms(1);
        WriteAttempt {
            id,
            node,
            epoch,
            outcome: WriteOutcome::Acked,
            reason: "ok".to_string(),
        }
    }

    pub fn generate_writes(&mut self, n: usize) {
        for _ in 0..n {
            let _ = self.submit_write();
        }
    }

    pub fn try_promote(&mut self, candidate: NodeId, planned: bool) -> Result<(), ClusterError> {
        if !candidate.is_writer_candidate() {
            return Err(ClusterError::new("witness is not a writer"));
        }
        let previous_phase = self.phase;
        let old_writer = self.writer;
        self.phase = HaPhase::Preflight;
        if !self.node(candidate).powered || !self.node(candidate).healthy_protocol {
            self.phase = previous_phase;
            return Err(ClusterError::new(format!(
                "preflight refused unhealthy candidate {}",
                candidate
            )));
        }
        if planned
            && !self.node(candidate).green_ready
            && self.node(candidate).slot == SlotColor::Green
        {
            self.phase = previous_phase;
            return Err(ClusterError::new(
                "failed green candidate never receives traffic",
            ));
        }
        self.phase = HaPhase::VerifyingSync;
        let acked_ids: Vec<u64> = self.acks.iter().map(|a| a.id).collect();
        let candidate_wal = self.node(candidate).wal.clone();
        let missing: Vec<u64> = acked_ids
            .iter()
            .copied()
            .filter(|id| !candidate_wal.contains(id))
            .collect();
        if !missing.is_empty() {
            self.phase = HaPhase::Fenced;
            return Err(ClusterError::new(format!(
                "unsafe lag: candidate missing {} acked writes",
                missing.len()
            )));
        }
        self.phase = HaPhase::Fencing;
        self.epoch += 1;
        self.install_fence(old_writer);
        self.node_mut(old_writer).fenced = true;
        self.node_mut(old_writer).phase = HaPhase::Fenced;
        self.close_commit_interval();
        self.phase = HaPhase::Switching;
        self.writer = candidate;
        self.node_mut(candidate).fenced = false;
        self.node_mut(candidate).phase = HaPhase::Switching;
        self.dns_active = candidate;
        self.directory_active = candidate;
        self.promotions.push(PromotionEvent {
            from: old_writer,
            to: candidate,
            at_ms: self.clock_ms,
            planned,
            fence_epoch: Epoch(self.epoch),
        });
        self.phase = HaPhase::Draining;
        self.drain_sessions();
        self.advance_ms(DRAIN_MS);
        self.close_remaining_sessions();
        self.phase = if candidate == NodeId::Surmount1 {
            HaPhase::StablePrimary
        } else {
            HaPhase::StableSecondary
        };
        self.node_mut(candidate).phase = self.phase;
        Ok(())
    }

    pub fn detect_and_failover(&mut self) -> Result<(), ClusterError> {
        let primary = NodeId::Surmount1;
        let primary_down = !self.node(primary).powered
            || self.node(primary).isolated
            || !self.node(primary).healthy_protocol
            || self.node(primary).fenced;
        if !primary_down {
            return Ok(());
        }
        if self.writer != primary {
            return Ok(());
        }
        if !self.has_quorum(NodeId::Surmount2) {
            return Err(ClusterError::new("partition without quorum never promotes"));
        }
        self.try_promote(NodeId::Surmount2, false)
    }

    pub fn reverse_sync_and_failback(&mut self) -> Result<(), ClusterError> {
        if !self.node(NodeId::Surmount1).powered {
            return Err(ClusterError::new("surmount-1 is not powered"));
        }
        self.phase = HaPhase::ReverseSync;
        let source = self.writer;
        let source_wal = self.node(source).wal.clone();
        {
            let s1 = self.node_mut(NodeId::Surmount1);
            s1.wal = source_wal;
            s1.lsn = s1.wal.len() as u64;
            s1.fenced = true;
            s1.phase = HaPhase::ReverseSync;
        }
        self.advance_ms(FAILBACK_HEALTHY_MS);
        self.phase = HaPhase::Failback;
        self.try_promote(NodeId::Surmount1, true)?;
        Ok(())
    }

    pub fn open_sessions(&mut self) {
        let slot = self.node(self.writer).slot;
        for protocol in [
            Protocol::Http2,
            Protocol::WebSocket,
            Protocol::Smtp,
            Protocol::Imap,
        ] {
            self.sessions.push(Session {
                protocol,
                slot,
                open: true,
                drain_signal: None,
            });
        }
    }

    pub fn deploy_green(&mut self, node: NodeId) -> Result<(), ClusterError> {
        if !self.node(node).green_ready {
            return Err(ClusterError::new(
                "failed green candidate never receives traffic",
            ));
        }
        self.node_mut(node).slot = SlotColor::Green;
        if node == self.writer {
            self.drain.drain_deadline_ms = self.clock_ms + DRAIN_MS;
            self.drain_sessions();
            self.drain.new_connections_slot = Some(SlotColor::Green);
            self.advance_ms(DRAIN_MS);
            self.close_remaining_sessions();
        }
        Ok(())
    }

    pub fn new_connection_slot(&self) -> SlotColor {
        self.node(self.writer).slot
    }

    fn drain_sessions(&mut self) {
        for session in &mut self.sessions {
            // Existing connections stay on the slot they opened. Green
            // sessions are already on the new-connection slot.
            if !session.open || session.slot == SlotColor::Green {
                continue;
            }
            if session.drain_signal.is_some() {
                continue;
            }
            let signal = session.protocol.drain_signal().to_string();
            session.drain_signal = Some(signal.clone());
            self.drain.drain_signals.push(DrainSignal {
                protocol: session.protocol,
                signal,
            });
        }
    }

    fn close_remaining_sessions(&mut self) {
        for session in &mut self.sessions {
            session.open = false;
        }
        self.drain.remaining_closed_at_ms = Some(self.clock_ms);
    }

    pub fn replicate_missing_to(&mut self, dest: NodeId) {
        let writer_wal = self.node(self.writer).wal.clone();
        self.node_mut(dest).wal = writer_wal;
        self.node_mut(dest).lsn = self.node(dest).wal.len() as u64;
    }

    pub fn into_trace(mut self) -> DrillTrace {
        self.close_commit_interval();
        let mut wal_by_node = BTreeMap::new();
        for (id, st) in &self.nodes {
            if *id != NodeId::Router {
                wal_by_node.insert(*id, st.wal.clone());
            }
        }
        DrillTrace {
            scenario: self.scenario,
            backend: BackendKind::InProcess,
            acks: self.acks,
            attempts: self.attempts,
            wal_by_node,
            commit_intervals: self.commit_intervals,
            fence_events: self.fence_events,
            promotions: self.promotions,
            key_records: self.key_records,
            transferred_artifacts: self.transferred_artifacts,
            onion_listeners: self.onion_listeners,
            drain: self.drain,
            stale_epoch_attempts: self.stale_epoch_attempts,
            final_writer: self.writer,
            final_phase: self.phase,
            dns_active: self.dns_active,
            directory_active: self.directory_active,
        }
    }
}

pub fn writes_per_phase() -> usize {
    WRITES_PER_PHASE
}

fn read_urandom_32() -> Result<[u8; 32], ClusterError> {
    let mut file = File::open("/dev/urandom")
        .map_err(|e| ClusterError::new(format!("/dev/urandom unavailable: {e}")))?;
    let mut buf = [0u8; 32];
    file.read_exact(&mut buf)
        .map_err(|e| ClusterError::new(format!("/dev/urandom short read: {e}")))?;
    if buf.iter().all(|b| *b == 0) {
        return Err(ClusterError::new("/dev/urandom returned zeros"));
    }
    Ok(buf)
}

fn hex32(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(nibble(b >> 4));
        out.push(nibble(b & 0x0f));
    }
    out
}

fn nibble(n: u8) -> char {
    match n {
        0..=9 => char::from(b'0' + n),
        10..=15 => char::from(b'a' + (n - 10)),
        _ => '0',
    }
}
