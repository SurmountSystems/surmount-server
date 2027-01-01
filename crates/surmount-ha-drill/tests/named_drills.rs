//! Named dest contracts from Arti spec section 10 track 4 / section 8.
//!
//! In-process by default. Do not set SURMOUNT_HA_DRILL_QEMU=1 here.
//! QEMU without kernel, initrd, qcow2, or kvm must fail closed.

use surmount_ha_drill::{
    BackendKind, NodeId, QemuLaunchConfig, assert_blue_green_drain, assert_fence_before_promote,
    assert_final_stable_routing_surmount1, assert_keys_never_copied_between_vms,
    assert_splora_rpc_unreachable_on_onion, assert_witness_never_writes, assert_zero_dual_writers,
    assert_zero_lost_acknowledged_writes, named_scenario_names, qemu_argv_template_blob,
    qmp_isolate_ha, qmp_poweroff, run_named,
};

fn expect_trace(name: &str) -> surmount_ha_drill::DrillTrace {
    let qemu = std::env::var("SURMOUNT_HA_DRILL_QEMU").unwrap_or_default();
    assert!(
        qemu != "1" && !qemu.eq_ignore_ascii_case("true"),
        "named dest tests are in-process; unset SURMOUNT_HA_DRILL_QEMU"
    );
    match run_named(name) {
        Ok(trace) => {
            assert_eq!(trace.scenario, name, "scenario name on trace");
            assert_eq!(trace.backend, BackendKind::InProcess);
            assert!(
                !trace.acks.is_empty(),
                "{name}: workload produced no acknowledgements"
            );
            trace
        }
        Err(e) => panic!("{name} failed: {}", e.message),
    }
}

#[test]
fn drill_primary_crash() {
    let trace = expect_trace("drill_primary_crash");
    assert_zero_lost_acknowledged_writes(&trace).expect("zero lost acknowledged writes");
    assert_zero_dual_writers(&trace).expect("zero dual writers");
    assert_fence_before_promote(&trace).expect("fence before promote");
    assert_final_stable_routing_surmount1(&trace).expect("failback to surmount-1");
    assert_keys_never_copied_between_vms(&trace).expect("keys stay on originating VM");
    assert_splora_rpc_unreachable_on_onion(&trace).expect("splora rpc not on onion");
    assert_witness_never_writes(&trace).expect("witness never writes");
    assert_eq!(trace.final_writer, NodeId::Surmount1);
}

#[test]
fn drill_fence_before_promote() {
    let trace = expect_trace("drill_fence_before_promote");
    assert_fence_before_promote(&trace).expect("fence before promote");
    assert_zero_dual_writers(&trace).expect("zero dual writers");
    assert_zero_lost_acknowledged_writes(&trace).expect("zero lost acknowledged writes");
    assert_final_stable_routing_surmount1(&trace).expect("failback to surmount-1");
}

#[test]
fn drill_zero_lost_acknowledged_writes() {
    let trace = expect_trace("drill_zero_lost_acknowledged_writes");
    assert_zero_lost_acknowledged_writes(&trace).expect("zero lost acknowledged writes");
    assert_zero_dual_writers(&trace).expect("zero dual writers");
    assert_fence_before_promote(&trace).expect("fence before promote");
}

#[test]
fn drill_zero_dual_writers() {
    let trace = expect_trace("drill_zero_dual_writers");
    assert_zero_dual_writers(&trace).expect("zero dual writers");
    assert_fence_before_promote(&trace).expect("fence before promote");
    assert_zero_lost_acknowledged_writes(&trace).expect("zero lost acknowledged writes");
}

#[test]
fn drill_blue_green_drain() {
    let trace = expect_trace("drill_blue_green_drain");
    assert_blue_green_drain(&trace).expect("blue-green drain");
    assert_zero_lost_acknowledged_writes(&trace).expect("zero lost acknowledged writes");
    assert_keys_never_copied_between_vms(&trace).expect("keys stay on originating VM");
}

#[test]
fn drill_keys_never_copied_between_vms() {
    let trace = expect_trace("drill_keys_never_copied_between_vms");
    assert_keys_never_copied_between_vms(&trace).expect("keys stay on originating VM");
    assert_zero_lost_acknowledged_writes(&trace).expect("zero lost acknowledged writes");
    for rec in &trace.key_records {
        assert!(
            rec.private_marker.starts_with("PRIV-"),
            "private marker must stay host-local"
        );
    }
    for artifact in &trace.transferred_artifacts {
        let text = String::from_utf8_lossy(&artifact.bytes);
        assert!(
            !text.contains("PRIV-"),
            "private marker transferred from {} to {}",
            artifact.from,
            artifact.to
        );
        assert!(
            !text.contains("BEGIN PRIVATE"),
            "private PEM transferred from {} to {}",
            artifact.from,
            artifact.to
        );
    }
}

#[test]
fn drill_splora_rpc_unreachable_on_onion() {
    let trace = expect_trace("drill_splora_rpc_unreachable_on_onion");
    assert_splora_rpc_unreachable_on_onion(&trace).expect("splora rpc not on onion");
    assert_keys_never_copied_between_vms(&trace).expect("keys stay on originating VM");
    for lis in &trace.onion_listeners {
        assert_ne!(lis.port, 18332, "onion listener bound Splora RPC 18332");
        let proto = lis.protocol.to_ascii_lowercase();
        assert!(!proto.contains("rpc"), "onion protocol {}", lis.protocol);
        assert!(
            !proto.contains("jsonrpc"),
            "onion protocol {}",
            lis.protocol
        );
    }
}

#[test]
fn named_scenario_list_includes_section_10() {
    let names = named_scenario_names();
    for required in [
        "drill_primary_crash",
        "drill_fence_before_promote",
        "drill_zero_lost_acknowledged_writes",
        "drill_zero_dual_writers",
        "drill_blue_green_drain",
        "drill_keys_never_copied_between_vms",
        "drill_splora_rpc_unreachable_on_onion",
    ] {
        assert!(
            names.contains(&required),
            "named_scenario_names missing {required}"
        );
    }
}

#[test]
fn qemu_argv_matches_ha_failover_nix() {
    let blob = qemu_argv_template_blob();
    for needle in [
        "-qmp",
        "-monitor",
        "serial0",
        "virtio-serial",
        ".qcow2",
        "mcast=",
        "net-ha",
        "net-pub",
        "org.surmount.ha-drill",
    ] {
        assert!(blob.contains(needle), "qemu argv missing {needle}");
    }
    assert!(!blob.contains("9p"), "qemu argv must not share 9p");
    assert!(!blob.contains("python"), "qemu argv must not invoke python");
    assert_eq!(qmp_poweroff(), "{\"execute\":\"system_powerdown\"}");
    assert_eq!(
        qmp_isolate_ha(),
        "{\"execute\":\"set_link\",\"arguments\":{\"name\":\"net-ha\",\"up\":false}}"
    );
}

#[test]
fn guest_agent_success_without_json_is_fail() {
    let ready = "surmount-ha-drill: guest-agent ready on /dev/virtio-ports/org.surmount.ha-drill\n";
    let err = surmount_ha_drill::protocol::trace_from_jsonl(ready, "drill_primary_crash")
        .expect_err("ready banner without JSON must fail closed");
    assert!(
        err.contains("without JSON") || err.contains("fail closed"),
        "unexpected error: {err}"
    );
    let err = surmount_ha_drill::protocol::trace_from_jsonl("", "drill_primary_crash")
        .expect_err("empty virtio must fail closed");
    assert!(
        err.contains("without JSON") || err.contains("fail closed"),
        "unexpected error: {err}"
    );
    let leaked = "{\"v\":1,\"kind\":\"hello\",\"node\":\"surmount-1\",\"secret\":\"PRIV-nope\"}\n";
    let err = surmount_ha_drill::protocol::trace_from_jsonl(leaked, "drill_primary_crash")
        .expect_err("PRIV- on virtio must fail");
    assert!(
        err.contains("private") || err.contains("PRIV"),
        "unexpected error: {err}"
    );
}

#[test]
fn qemu_missing_vms_fail_closed() {
    let cfg = QemuLaunchConfig {
        workdir: std::path::PathBuf::from("/no/such/ha-drill-workdir"),
        sockdir: std::path::PathBuf::from("/no/such/ha-drill-sockdir"),
        kernel: std::path::PathBuf::from("/no/such/kernel"),
        initrd: std::path::PathBuf::from("/no/such/initrd"),
        qemu_bin: std::path::PathBuf::from("/no/such/qemu-kvm"),
        kvm_device: std::path::PathBuf::from("/no/such/kvm"),
        mcast_ha_port: 18000,
        mcast_pub_port: 18001,
    };
    let err = cfg
        .require_artifacts()
        .expect_err("missing QEMU artifacts must fail closed");
    assert!(
        err.message.contains("fail closed"),
        "expected fail closed, got {}",
        err.message
    );
}
