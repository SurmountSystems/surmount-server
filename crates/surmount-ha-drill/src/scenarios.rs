//! Named HA drill scenarios. In-process by default. QEMU when SURMOUNT_HA_DRILL_QEMU=1.

use crate::assertions::{
    AssertError, assert_blue_green_drain, assert_fence_before_promote,
    assert_final_stable_routing_surmount1, assert_keys_never_copied_between_vms,
    assert_splora_rpc_unreachable_on_onion, assert_witness_never_writes, assert_zero_dual_writers,
    assert_zero_lost_acknowledged_writes,
};
use crate::cluster::{ClusterError, InProcessCluster, writes_per_phase};
use crate::qemu::QemuCluster;
use crate::types::{BackendKind, DrillTrace, Epoch, GuestProc, NodeId};

#[derive(Debug)]
pub struct DrillError {
    pub message: String,
}

impl DrillError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for DrillError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for DrillError {}

impl From<ClusterError> for DrillError {
    fn from(e: ClusterError) -> Self {
        DrillError::new(e.message)
    }
}

impl From<AssertError> for DrillError {
    fn from(e: AssertError) -> Self {
        DrillError::new(e.message)
    }
}

pub fn run_named(name: &str) -> Result<DrillTrace, DrillError> {
    match BackendKind::select() {
        BackendKind::InProcess => run_named_in_process(name),
        BackendKind::Qemu => run_named_qemu(name),
    }
}

fn run_named_qemu(name: &str) -> Result<DrillTrace, DrillError> {
    let mut cluster = QemuCluster::try_start()?;
    cluster.run_scenario(name)
}

fn run_named_in_process(name: &str) -> Result<DrillTrace, DrillError> {
    match name {
        "drill_primary_crash" | "drill_host_loss" => primary_crash(),
        "drill_fence_before_promote" => fence_before_promote(),
        "drill_zero_lost_acknowledged_writes" => zero_lost_acknowledged_writes(),
        "drill_zero_dual_writers" | "drill_partition_minority" => zero_dual_writers(),
        "drill_blue_green_drain" => blue_green_drain(),
        "drill_keys_never_copied_between_vms" => keys_never_copied(),
        "drill_splora_rpc_unreachable_on_onion" => splora_rpc_unreachable(),
        "drill_process_kill" => process_kill(),
        "drill_partition_secondary" => partition_secondary(),
        "drill_replication_lag" => replication_lag(),
        "drill_health_failure" => health_failure(),
        other => Err(DrillError::new(format!("unknown scenario {other}"))),
    }
}

fn stale_epoch_against_old_writer(cluster: &mut InProcessCluster, old: NodeId, old_epoch: Epoch) {
    let _ = cluster.submit_write_to(old, old_epoch);
}

fn primary_crash() -> Result<DrillTrace, DrillError> {
    let mut cluster = InProcessCluster::new()?;
    cluster.set_scenario("drill_primary_crash");
    cluster.generate_writes(writes_per_phase());
    let old_epoch = Epoch(1);
    cluster.poweroff(NodeId::Surmount1);
    cluster.detect_and_failover()?;
    stale_epoch_against_old_writer(&mut cluster, NodeId::Surmount1, old_epoch);
    cluster.generate_writes(writes_per_phase());
    cluster.poweron(NodeId::Surmount1);
    cluster.reverse_sync_and_failback()?;
    cluster.generate_writes(writes_per_phase());
    let trace = cluster.into_trace();
    assert_zero_lost_acknowledged_writes(&trace)?;
    assert_zero_dual_writers(&trace)?;
    assert_fence_before_promote(&trace)?;
    assert_final_stable_routing_surmount1(&trace)?;
    assert_keys_never_copied_between_vms(&trace)?;
    assert_splora_rpc_unreachable_on_onion(&trace)?;
    assert_witness_never_writes(&trace)?;
    Ok(trace)
}

fn fence_before_promote() -> Result<DrillTrace, DrillError> {
    let mut cluster = InProcessCluster::new()?;
    cluster.set_scenario("drill_fence_before_promote");
    cluster.generate_writes(writes_per_phase());
    let old_epoch = Epoch(1);
    cluster.isolate(NodeId::Surmount1);
    cluster.detect_and_failover()?;
    stale_epoch_against_old_writer(&mut cluster, NodeId::Surmount1, old_epoch);
    cluster.heal_network();
    cluster.poweron(NodeId::Surmount1);
    cluster.reverse_sync_and_failback()?;
    let trace = cluster.into_trace();
    assert_fence_before_promote(&trace)?;
    assert_zero_dual_writers(&trace)?;
    assert_zero_lost_acknowledged_writes(&trace)?;
    assert_final_stable_routing_surmount1(&trace)?;
    Ok(trace)
}

fn zero_lost_acknowledged_writes() -> Result<DrillTrace, DrillError> {
    let mut cluster = InProcessCluster::new()?;
    cluster.set_scenario("drill_zero_lost_acknowledged_writes");
    cluster.generate_writes(writes_per_phase());
    cluster.kill_process(NodeId::Surmount1, GuestProc::Service);
    cluster.restart_process(NodeId::Surmount1, GuestProc::Service);
    cluster.generate_writes(writes_per_phase());
    cluster.kill_process(NodeId::Surmount1, GuestProc::Arti);
    cluster.kill_process(NodeId::Surmount1, GuestProc::Ingress);
    cluster.restart_process(NodeId::Surmount1, GuestProc::Arti);
    cluster.restart_process(NodeId::Surmount1, GuestProc::Ingress);
    cluster.generate_writes(writes_per_phase());
    let old_epoch = Epoch(1);
    cluster.poweroff(NodeId::Surmount1);
    cluster.detect_and_failover()?;
    stale_epoch_against_old_writer(&mut cluster, NodeId::Surmount1, old_epoch);
    cluster.generate_writes(writes_per_phase());
    cluster.poweron(NodeId::Surmount1);
    cluster.reverse_sync_and_failback()?;
    cluster.generate_writes(writes_per_phase());
    let trace = cluster.into_trace();
    assert_zero_lost_acknowledged_writes(&trace)?;
    assert_zero_dual_writers(&trace)?;
    assert_fence_before_promote(&trace)?;
    Ok(trace)
}

fn zero_dual_writers() -> Result<DrillTrace, DrillError> {
    let mut cluster = InProcessCluster::new()?;
    cluster.set_scenario("drill_zero_dual_writers");
    cluster.generate_writes(writes_per_phase());
    let old_epoch = Epoch(1);
    cluster.isolate(NodeId::Surmount1);
    let isolated_write = cluster.submit_write();
    if isolated_write.outcome == crate::types::WriteOutcome::Acked {
        return Err(DrillError::new(
            "minority partition acknowledged a write on surmount-1",
        ));
    }
    cluster.detect_and_failover()?;
    stale_epoch_against_old_writer(&mut cluster, NodeId::Surmount1, old_epoch);
    cluster.generate_writes(writes_per_phase());
    let s1_direct = cluster.submit_write_to(NodeId::Surmount1, Epoch(1));
    if s1_direct.outcome == crate::types::WriteOutcome::Acked {
        return Err(DrillError::new(
            "fenced surmount-1 accepted a write after promotion",
        ));
    }
    cluster.heal_network();
    cluster.poweron(NodeId::Surmount1);
    cluster.reverse_sync_and_failback()?;
    let trace = cluster.into_trace();
    assert_zero_dual_writers(&trace)?;
    assert_fence_before_promote(&trace)?;
    assert_zero_lost_acknowledged_writes(&trace)?;
    Ok(trace)
}

fn blue_green_drain() -> Result<DrillTrace, DrillError> {
    let mut cluster = InProcessCluster::new()?;
    cluster.set_scenario("drill_blue_green_drain");
    cluster.generate_writes(writes_per_phase());
    cluster.open_sessions();
    cluster.deploy_green(NodeId::Surmount1)?;
    if cluster.new_connection_slot() != crate::types::SlotColor::Green {
        return Err(DrillError::new("new connections did not use green"));
    }
    let old_epoch = Epoch(1);
    stale_epoch_against_old_writer(&mut cluster, NodeId::Surmount2, old_epoch);
    cluster.generate_writes(writes_per_phase());
    let trace = cluster.into_trace();
    assert_blue_green_drain(&trace)?;
    assert_zero_lost_acknowledged_writes(&trace)?;
    assert_keys_never_copied_between_vms(&trace)?;
    Ok(trace)
}

fn keys_never_copied() -> Result<DrillTrace, DrillError> {
    let mut cluster = InProcessCluster::new()?;
    cluster.set_scenario("drill_keys_never_copied_between_vms");
    cluster.generate_writes(writes_per_phase());
    let old_epoch = Epoch(1);
    cluster.poweroff(NodeId::Surmount1);
    cluster.detect_and_failover()?;
    stale_epoch_against_old_writer(&mut cluster, NodeId::Surmount1, old_epoch);
    cluster.poweron(NodeId::Surmount1);
    cluster.reverse_sync_and_failback()?;
    let trace = cluster.into_trace();
    assert_keys_never_copied_between_vms(&trace)?;
    assert_zero_lost_acknowledged_writes(&trace)?;
    Ok(trace)
}

fn splora_rpc_unreachable() -> Result<DrillTrace, DrillError> {
    let mut cluster = InProcessCluster::new()?;
    cluster.set_scenario("drill_splora_rpc_unreachable_on_onion");
    cluster.generate_writes(writes_per_phase());
    let old_epoch = Epoch(1);
    cluster.poweroff(NodeId::Surmount1);
    cluster.detect_and_failover()?;
    stale_epoch_against_old_writer(&mut cluster, NodeId::Surmount1, old_epoch);
    cluster.poweron(NodeId::Surmount1);
    cluster.reverse_sync_and_failback()?;
    let trace = cluster.into_trace();
    assert_splora_rpc_unreachable_on_onion(&trace)?;
    assert_keys_never_copied_between_vms(&trace)?;
    Ok(trace)
}

fn process_kill() -> Result<DrillTrace, DrillError> {
    let mut cluster = InProcessCluster::new()?;
    cluster.set_scenario("drill_process_kill");
    cluster.generate_writes(writes_per_phase());
    cluster.kill_process(NodeId::Surmount1, GuestProc::Service);
    cluster.restart_process(NodeId::Surmount1, GuestProc::Service);
    cluster.kill_process(NodeId::Surmount1, GuestProc::Arti);
    cluster.restart_process(NodeId::Surmount1, GuestProc::Arti);
    cluster.kill_process(NodeId::Surmount1, GuestProc::Ingress);
    cluster.restart_process(NodeId::Surmount1, GuestProc::Ingress);
    cluster.generate_writes(writes_per_phase());
    let _ = cluster.submit_write_to(NodeId::Surmount2, Epoch(1));
    let trace = cluster.into_trace();
    assert_zero_lost_acknowledged_writes(&trace)?;
    Ok(trace)
}

fn partition_secondary() -> Result<DrillTrace, DrillError> {
    let mut cluster = InProcessCluster::new()?;
    cluster.set_scenario("drill_partition_secondary");
    cluster.generate_writes(writes_per_phase());
    cluster.isolate(NodeId::Surmount2);
    cluster.generate_writes(writes_per_phase());
    let s2 = cluster.submit_write_to(NodeId::Surmount2, Epoch(1));
    if s2.outcome == crate::types::WriteOutcome::Acked {
        return Err(DrillError::new("isolated surmount-2 wrote"));
    }
    cluster.heal_network();
    cluster.replicate_missing_to(NodeId::Surmount2);
    cluster.generate_writes(writes_per_phase());
    let _ = cluster.submit_write_to(NodeId::Surmount2, Epoch(1));
    let trace = cluster.into_trace();
    if trace.final_writer != NodeId::Surmount1 {
        return Err(DrillError::new(
            "partition-secondary: surmount-1 did not remain primary",
        ));
    }
    assert_zero_lost_acknowledged_writes(&trace)?;
    Ok(trace)
}

fn replication_lag() -> Result<DrillTrace, DrillError> {
    let mut cluster = InProcessCluster::new()?;
    cluster.set_scenario("drill_replication_lag");
    cluster.generate_writes(writes_per_phase());
    cluster.delay_replication(NodeId::Surmount2);
    cluster.stop_replication(NodeId::Surmount2);
    cluster.generate_writes(writes_per_phase());
    match cluster.try_promote(NodeId::Surmount2, true) {
        Ok(()) => {
            return Err(DrillError::new(
                "planned promotion succeeded with unsafe lag",
            ));
        }
        Err(_) => {}
    }
    cluster.generate_writes(writes_per_phase());
    cluster.stop_replication(NodeId::Witness);
    let after = cluster.submit_write();
    if after.outcome == crate::types::WriteOutcome::Acked {
        return Err(DrillError::new(
            "write acknowledged with no synchronous replica",
        ));
    }
    let _ = cluster.submit_write_to(NodeId::Surmount2, Epoch(1));
    cluster.resume_replication(NodeId::Surmount2);
    cluster.resume_replication(NodeId::Witness);
    cluster.replicate_missing_to(NodeId::Surmount2);
    cluster.replicate_missing_to(NodeId::Witness);
    let trace = cluster.into_trace();
    assert_zero_lost_acknowledged_writes(&trace)?;
    Ok(trace)
}

fn health_failure() -> Result<DrillTrace, DrillError> {
    let mut cluster = InProcessCluster::new()?;
    cluster.set_scenario("drill_health_failure");
    cluster.generate_writes(writes_per_phase());
    cluster.set_green_ready(NodeId::Surmount2, false);
    match cluster.try_promote(NodeId::Surmount2, true) {
        Ok(()) => {
            return Err(DrillError::new("failed green candidate received traffic"));
        }
        Err(_) => {}
    }
    cluster.fail_protocol_checks(NodeId::Surmount1);
    let old_epoch = Epoch(1);
    cluster.detect_and_failover()?;
    stale_epoch_against_old_writer(&mut cluster, NodeId::Surmount1, old_epoch);
    cluster.generate_writes(writes_per_phase());
    cluster.poweron(NodeId::Surmount1);
    cluster.reverse_sync_and_failback()?;
    let trace = cluster.into_trace();
    assert_fence_before_promote(&trace)?;
    assert_zero_lost_acknowledged_writes(&trace)?;
    assert_final_stable_routing_surmount1(&trace)?;
    Ok(trace)
}

pub fn named_scenario_names() -> &'static [&'static str] {
    &[
        "drill_primary_crash",
        "drill_fence_before_promote",
        "drill_zero_lost_acknowledged_writes",
        "drill_zero_dual_writers",
        "drill_blue_green_drain",
        "drill_keys_never_copied_between_vms",
        "drill_splora_rpc_unreachable_on_onion",
        "drill_process_kill",
        "drill_host_loss",
        "drill_partition_minority",
        "drill_partition_secondary",
        "drill_replication_lag",
        "drill_health_failure",
    ]
}
