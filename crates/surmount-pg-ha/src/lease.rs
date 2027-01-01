//! 15-second lease exchanged over a Unix datagram socket.
//! Time is CLOCK_MONOTONIC. Renew requires a standby ack, not send-success.

use std::os::unix::net::UnixDatagram;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::node::NodeName;

/// On-wire lease. `issued_mono_ns` is CLOCK_MONOTONIC nanoseconds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseWire {
    pub epoch: u64,
    pub primary: NodeName,
    pub issued_mono_ns: u64,
    pub ttl_ns: u64,
}

impl LeaseWire {
    pub fn is_valid_at(&self, now_mono_ns: u64) -> bool {
        now_mono_ns.saturating_sub(self.issued_mono_ns) < self.ttl_ns
    }
}

/// Standby acknowledgement of a specific lease. Send-success is not this.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseAck {
    pub epoch: u64,
    pub standby: NodeName,
    pub lease_issued_mono_ns: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LeaseMessage {
    Lease(LeaseWire),
    Ack(LeaseAck),
}

/// Linux CLOCK_MONOTONIC in nanoseconds.
pub fn monotonic_ns() -> Result<u64> {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: ts is a valid timespec; CLOCK_MONOTONIC is defined on Linux.
    let rc = unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    if rc != 0 {
        return Err(Error::Io(std::io::Error::last_os_error()));
    }
    let sec = u64::try_from(ts.tv_sec)
        .map_err(|_| Error::Config("CLOCK_MONOTONIC seconds did not fit u64".to_string()))?;
    let nsec = u64::try_from(ts.tv_nsec)
        .map_err(|_| Error::Config("CLOCK_MONOTONIC nanoseconds did not fit u64".to_string()))?;
    Ok(sec.saturating_mul(1_000_000_000).saturating_add(nsec))
}

/// Bind a Unix datagram socket, replacing any leftover path.
pub fn bind_lease_socket(path: &Path) -> Result<UnixDatagram> {
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    Ok(UnixDatagram::bind(path)?)
}

pub fn send_lease(sock: &UnixDatagram, peer: &Path, lease: &LeaseWire) -> Result<()> {
    let bytes = serde_json::to_vec(&LeaseMessage::Lease(lease.clone()))?;
    sock.send_to(&bytes, peer)?;
    Ok(())
}

pub fn send_ack(sock: &UnixDatagram, peer: &Path, ack: &LeaseAck) -> Result<()> {
    let bytes = serde_json::to_vec(&LeaseMessage::Ack(ack.clone()))?;
    sock.send_to(&bytes, peer)?;
    Ok(())
}

pub fn recv_message(sock: &UnixDatagram, timeout: Duration) -> Result<Option<LeaseMessage>> {
    sock.set_read_timeout(Some(timeout))?;
    let mut buf = [0u8; 4096];
    match sock.recv_from(&mut buf) {
        Ok((n, _)) => Ok(Some(serde_json::from_slice(&buf[..n])?)),
        Err(err)
            if err.kind() == std::io::ErrorKind::WouldBlock
                || err.kind() == std::io::ErrorKind::TimedOut =>
        {
            Ok(None)
        }
        Err(err) => Err(err.into()),
    }
}

/// Non-blocking receive of a lease (not an ack).
pub fn recv_lease(sock: &UnixDatagram, timeout: Duration) -> Result<Option<LeaseWire>> {
    match recv_message(sock, timeout)? {
        Some(LeaseMessage::Lease(lease)) => Ok(Some(lease)),
        Some(LeaseMessage::Ack(_)) | None => Ok(None),
    }
}

/// Wait for a standby ack matching this lease. Send-success is not enough.
pub fn recv_ack_for(
    sock: &UnixDatagram,
    timeout: Duration,
    lease: &LeaseWire,
) -> Result<Option<LeaseAck>> {
    match recv_message(sock, timeout)? {
        Some(LeaseMessage::Ack(ack))
            if ack.epoch == lease.epoch && ack.lease_issued_mono_ns == lease.issued_mono_ns =>
        {
            Ok(Some(ack))
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::NodeName;
    use tempfile::TempDir;

    #[test]
    fn send_success_is_not_standby_ack() {
        let dir = TempDir::new().unwrap();
        let a = dir.path().join("a.sock");
        let b = dir.path().join("b.sock");
        let sa = bind_lease_socket(&a).unwrap();
        let sb = bind_lease_socket(&b).unwrap();
        let lease = LeaseWire {
            epoch: 1,
            primary: NodeName::Surmount1,
            issued_mono_ns: 10,
            ttl_ns: 1_000_000_000,
        };
        send_lease(&sa, &b, &lease).expect("datagram send");
        let got = recv_ack_for(&sa, Duration::from_millis(20), &lease).unwrap();
        assert!(got.is_none(), "send-success must not count as ack");
        let msg = recv_message(&sb, Duration::from_millis(20)).unwrap();
        assert!(matches!(msg, Some(LeaseMessage::Lease(_))));
        send_ack(
            &sb,
            &a,
            &LeaseAck {
                epoch: 1,
                standby: NodeName::Surmount2,
                lease_issued_mono_ns: 10,
            },
        )
        .unwrap();
        let ack = recv_ack_for(&sa, Duration::from_millis(50), &lease)
            .unwrap()
            .expect("standby ack");
        assert_eq!(ack.standby, NodeName::Surmount2);
    }
}
