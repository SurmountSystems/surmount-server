//! Rust HA failover drill. No Python test driver.
//!
//! In-process by default. QEMU when `SURMOUNT_HA_DRILL_QEMU=1`. Missing
//! QEMU artifacts then fail closed. Private keys never leave the VM that
//! minted them.

pub mod assertions;
pub mod cluster;
pub mod pack;
pub mod protocol;
pub mod qemu;
pub mod scenarios;
pub mod types;

pub use assertions::{
    AssertError, assert_blue_green_drain, assert_fence_before_promote,
    assert_final_stable_routing_surmount1, assert_keys_never_copied_between_vms,
    assert_splora_rpc_unreachable_on_onion, assert_witness_never_writes, assert_zero_dual_writers,
    assert_zero_lost_acknowledged_writes,
};
pub use cluster::{ClusterError, InProcessCluster, writes_per_phase};
pub use qemu::{
    QEMU_NODE_NAMES, QemuCluster, QemuError, QemuLaunchConfig, QemuNodePlan, qemu_argv_for,
    qemu_argv_template_blob, qmp_isolate_ha, qmp_poweroff, qmp_quit,
};
pub use scenarios::{DrillError, named_scenario_names, run_named};
pub use types::{
    AckedWrite, BackendKind, CommitInterval, DrainRecord, DrainSignal, DrillTrace, Epoch,
    FenceEvent, FenceToken, GuestProc, HaPhase, KeyKind, KeyRecord, NodeId, OnionListenerRecord,
    PromotionEvent, Protocol, SPLORA_RPC_PORTS, SlotColor, StaleEpochAttempt, TransferredArtifact,
    WriteAttempt, WriteOutcome,
};
