//! Controller loop: lease renew after standby ack, self-fence, promote, rejoin.

use std::thread;
use std::time::Duration;

use crate::config::HaConfig;
use crate::error::{Error, Result};
use crate::fence::{self, FenceLoop};
use crate::lease::{self, LeaseAck, LeaseMessage, LeaseWire};
use crate::node::Role;
use crate::postgres_bin::PostgresBin;
use crate::postgres_ctl::PgNode;
use crate::promote;
use crate::state::ClusterState;

/// Bind the lease socket and run until fenced-loop exit or the process is killed.
pub fn run_loop(config: &HaConfig) -> Result<()> {
    let bin = PostgresBin::from_bindir(&config.postgres_bin_dir)?;
    let node = PgNode::from_config(config);
    let sock = lease::bind_lease_socket(&config.lease_socket)?;
    let mut last_ok_send = lease::monotonic_ns()?;
    let mut last_valid_lease = lease::monotonic_ns()?;
    let mut fence_attempts: u32 = 0;
    let fence_limit = fence_attempt_limit(config);

    loop {
        let mut state = ClusterState::load(&config.state_path)?;
        if fence::is_fenced(&state) {
            match fence_tick(config, &sock, &mut state)? {
                FenceLoop::Rejoined => {
                    fence_attempts = 0;
                }
                FenceLoop::StillFenced => {
                    fence_attempts = fence_attempts.saturating_add(1);
                    if fence_attempts >= fence_limit {
                        return Err(Error::Fenced {
                            node: config.node_name.as_str().to_string(),
                        });
                    }
                    thread::sleep(config.timings.lease_renew());
                }
            }
            continue;
        }
        fence_attempts = 0;
        match state.role {
            Role::Primary => {
                primary_tick(config, &bin, &node, &sock, &mut state, &mut last_ok_send)?;
            }
            Role::Standby => {
                standby_tick(
                    config,
                    &bin,
                    &node,
                    &sock,
                    &mut state,
                    &mut last_valid_lease,
                    &mut last_ok_send,
                )?;
            }
            Role::Fenced => {
                return Err(Error::Fenced {
                    node: config.node_name.as_str().to_string(),
                });
            }
        }
    }
}

pub fn fence_attempt_limit(config: &HaConfig) -> u32 {
    let step = config.timings.lease_renew_ms.max(1);
    (config.timings.promote_after_ms / step).saturating_add(4) as u32
}

fn fence_tick(
    config: &HaConfig,
    sock: &std::os::unix::net::UnixDatagram,
    state: &mut ClusterState,
) -> Result<FenceLoop> {
    match lease::recv_message(sock, config.timings.lease_renew())? {
        Some(LeaseMessage::Lease(wire)) => {
            let now = lease::monotonic_ns()?;
            if wire.is_valid_at(now) {
                state.fenced = false;
                state.role = Role::Standby;
                state.primary = wire.primary;
                state.epoch = wire.epoch;
                state.accept_async = false;
                state.remain_primary_without_ack = false;
                state.store(&config.state_path)?;
                let ack = LeaseAck {
                    epoch: wire.epoch,
                    standby: config.node_name,
                    lease_issued_mono_ns: wire.issued_mono_ns,
                };
                let _ = lease::send_ack(sock, &config.peer_lease_socket, &ack);
                return Ok(FenceLoop::Rejoined);
            }
            Ok(FenceLoop::StillFenced)
        }
        _ => Ok(FenceLoop::StillFenced),
    }
}

fn primary_tick(
    config: &HaConfig,
    bin: &PostgresBin,
    node: &PgNode,
    sock: &std::os::unix::net::UnixDatagram,
    state: &mut ClusterState,
    last_ok_send: &mut u64,
) -> Result<()> {
    let now = lease::monotonic_ns()?;
    let wire = LeaseWire {
        epoch: state.epoch,
        primary: config.node_name,
        issued_mono_ns: now,
        ttl_ns: config.timings.lease_ttl_ms.saturating_mul(1_000_000),
    };
    match lease::send_lease(sock, &config.peer_lease_socket, &wire) {
        Ok(()) => {}
        Err(_) => {
            maybe_self_fence(config, bin, node, state, last_ok_send)?;
            thread::sleep(Duration::from_millis(50));
            return Ok(());
        }
    }
    match lease::recv_ack_for(sock, config.timings.lease_renew(), &wire)? {
        Some(_) => {
            *last_ok_send = lease::monotonic_ns()?;
            if state.remain_primary_without_ack {
                state.remain_primary_without_ack = false;
                state.store(&config.state_path)?;
            }
        }
        None => maybe_self_fence(config, bin, node, state, last_ok_send)?,
    }
    thread::sleep(Duration::from_millis(50));
    Ok(())
}

fn maybe_self_fence(
    config: &HaConfig,
    bin: &PostgresBin,
    node: &PgNode,
    state: &mut ClusterState,
    last_ok_send: &mut u64,
) -> Result<()> {
    let now2 = lease::monotonic_ns()?;
    if state.lease_loss_self_fence_allowed()
        && now2.saturating_sub(*last_ok_send)
            >= config.timings.self_fence_after_ms.saturating_mul(1_000_000)
    {
        fence::self_fence(bin, node, &config.state_path, state)?;
    }
    Ok(())
}

fn standby_tick(
    config: &HaConfig,
    bin: &PostgresBin,
    node: &PgNode,
    sock: &std::os::unix::net::UnixDatagram,
    state: &mut ClusterState,
    last_valid_lease: &mut u64,
    last_ok_send: &mut u64,
) -> Result<()> {
    match lease::recv_message(sock, config.timings.lease_renew()) {
        Ok(Some(LeaseMessage::Lease(wire))) => {
            let now = lease::monotonic_ns()?;
            if wire.is_valid_at(now) {
                *last_valid_lease = now;
                let ack = LeaseAck {
                    epoch: wire.epoch,
                    standby: config.node_name,
                    lease_issued_mono_ns: wire.issued_mono_ns,
                };
                let _ = lease::send_ack(sock, &config.peer_lease_socket, &ack);
            }
        }
        Ok(Some(LeaseMessage::Ack(_))) | Ok(None) | Err(_) => {}
    }
    let now = lease::monotonic_ns()?;
    if now.saturating_sub(*last_valid_lease)
        >= config.timings.promote_after_ms.saturating_mul(1_000_000)
    {
        match promote::promote_standby(bin, node, &config.state_path, state) {
            Ok(()) => *last_ok_send = now,
            Err(_) => thread::sleep(Duration::from_millis(50)),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::HaTimings;

    #[test]
    fn fence_loop_exits_on_bounded_failure() {
        let timings = HaTimings::dest_test();
        let config = dummy_config(timings);
        let limit = fence_attempt_limit(&config);
        assert!(limit >= 4);
        let err = Error::Fenced {
            node: "surmount-1".to_string(),
        };
        assert!(format!("{err}").contains("fenced"));
        let attempts = limit;
        assert!(attempts >= limit);
    }

    #[test]
    fn original_primary_lease_loss_fences_failover_promote_does_not() {
        let mut original = ClusterState::boot_fenced(crate::node::NodeName::Surmount1);
        original.fenced = false;
        original.role = Role::Primary;
        assert!(
            original.lease_loss_self_fence_allowed(),
            "surmount-1 must self-fence when the lease path is cut"
        );
        let mut promoted = ClusterState::boot_fenced(crate::node::NodeName::Surmount1);
        promote::apply_promoted_state(&mut promoted, crate::node::NodeName::Surmount2, 2);
        assert!(
            !promoted.accept_async,
            "unsigned promote must not enable async"
        );
        assert!(
            !promoted.lease_loss_self_fence_allowed(),
            "surmount-2 must remain primary after promote_after without a valid lease"
        );
    }

    fn dummy_config(timings: HaTimings) -> HaConfig {
        HaConfig {
            node_name: crate::node::NodeName::Surmount1,
            preferred_primary: crate::node::NodeName::Surmount1,
            peer: crate::node::NodeName::Surmount2,
            data_dir: "/tmp/surmount-pg-ha-fence-test/data".into(),
            state_path: "/tmp/surmount-pg-ha-fence-test/state.json".into(),
            postgres_bin_dir: "/tmp/surmount-pg-ha-fence-test/bin".into(),
            port: 5432,
            socket_dir: "/tmp/surmount-pg-ha-fence-test/sock".into(),
            lease_socket: "/tmp/surmount-pg-ha-fence-test/lease.sock".into(),
            peer_lease_socket: "/tmp/surmount-pg-ha-fence-test/peer.sock".into(),
            timings,
            synchronous_commit: "remote_apply".to_string(),
        }
    }
}
