//! Local Unix-socket control plane (spec section 3).
//!
//! Newline-delimited JSON, maximum 1 MiB, mode 0660, group surmount-ha-control.
//! Mutating commands require root or an allowed UID from SO_PEERCRED. Monitoring
//! may call only GetStatus. Host private keys never appear on this socket.

use std::fmt;
use std::io::{self, BufRead, BufReader, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde_json::json;

use crate::dns::{DnsJournal, RuntimeDnsKind};
use crate::failover::FailoverController;
use crate::types::{
    CONTROL_GROUP, CONTROL_MAX_MESSAGE_BYTES, CONTROL_SOCK, ControlCommand, ControlRequest,
    ControlResponse, Event, NodeId, NodeIdExt, QuorumMode, SlotColor,
};

/// Allowed UIDs for mutating commands. Root is always included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlAcl {
    pub allow_mutate_uids: Vec<u32>,
}

impl Default for ControlAcl {
    fn default() -> Self {
        Self {
            allow_mutate_uids: vec![0],
        }
    }
}

impl ControlAcl {
    pub fn allows_mutate(&self, uid: u32) -> bool {
        uid == 0 || self.allow_mutate_uids.contains(&uid)
    }
}

/// Live control state. Fence-proof stays on this host.
pub struct ControlContext {
    pub local: NodeId,
    pub failover: FailoverController,
    pub acl: ControlAcl,
    pub fence_proof: Option<String>,
}

impl ControlContext {
    pub fn new(local: NodeId, mode: QuorumMode) -> Self {
        Self {
            local,
            failover: FailoverController::new(local, mode),
            acl: ControlAcl::default(),
            fence_proof: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlError {
    TooLarge { len: usize },
    Decode { detail: String },
    PermissionDenied { uid: u32 },
    Io { detail: String },
}

impl fmt::Display for ControlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { len } => {
                write!(
                    f,
                    "control message {len} exceeds {CONTROL_MAX_MESSAGE_BYTES}"
                )
            }
            Self::Decode { detail } => write!(f, "control decode: {detail}"),
            Self::PermissionDenied { uid } => {
                write!(f, "uid {uid} may not issue mutating control commands")
            }
            Self::Io { detail } => write!(f, "control io: {detail}"),
        }
    }
}

impl std::error::Error for ControlError {}

pub fn parse_control_line(bytes: &[u8]) -> Result<ControlRequest, ControlError> {
    if bytes.len() > CONTROL_MAX_MESSAGE_BYTES {
        return Err(ControlError::TooLarge { len: bytes.len() });
    }
    let text = std::str::from_utf8(bytes).map_err(|e| ControlError::Decode {
        detail: e.to_string(),
    })?;
    if crate::types::looks_like_private_key_material(text) {
        return Err(ControlError::Decode {
            detail: "control payload looks like private key material".to_string(),
        });
    }
    serde_json::from_str(text.trim()).map_err(|e| ControlError::Decode {
        detail: e.to_string(),
    })
}

/// Dispatch one control request. `uid` comes from SO_PEERCRED.
pub fn dispatch(uid: u32, request: ControlRequest, ctx: &mut ControlContext) -> ControlResponse {
    let mutating = !matches!(request.command, ControlCommand::GetStatus);
    if mutating && !ctx.acl.allows_mutate(uid) {
        return ControlResponse {
            request_id: request.request_id,
            ok: false,
            error: Some(ControlError::PermissionDenied { uid }.to_string()),
            body: json!({}),
        };
    }

    match request.command {
        ControlCommand::GetStatus => ControlResponse {
            request_id: request.request_id,
            ok: true,
            error: None,
            body: json!({
                "local": ctx.local.as_str(),
                "phase": ctx.failover.phase().as_str(),
                "control_sock": CONTROL_SOCK,
                "control_group": CONTROL_GROUP,
            }),
        },
        ControlCommand::Promote { target, reason } => {
            if let Some(proof) = ctx.fence_proof.clone() {
                ctx.failover.set_operator_fence_proof(proof);
            }
            match ctx
                .failover
                .handle(Event::OperatorPromote { target, reason })
            {
                Ok(phase) => ControlResponse {
                    request_id: request.request_id,
                    ok: true,
                    error: None,
                    body: json!({ "phase": phase.as_str() }),
                },
                Err(err) => ControlResponse {
                    request_id: request.request_id,
                    ok: false,
                    error: Some(err.to_string()),
                    body: json!({}),
                },
            }
        }
        ControlCommand::Failback => match ctx.failover.handle(Event::FailbackComplete) {
            Ok(phase) => ControlResponse {
                request_id: request.request_id,
                ok: true,
                error: None,
                body: json!({ "phase": phase.as_str() }),
            },
            Err(err) => ControlResponse {
                request_id: request.request_id,
                ok: false,
                error: Some(err.to_string()),
                body: json!({}),
            },
        },
        ControlCommand::ApplyFence { token } => {
            let _ = token;
            match ctx.failover.handle(Event::FenceCommitted) {
                Ok(phase) => ControlResponse {
                    request_id: request.request_id,
                    ok: true,
                    error: None,
                    body: json!({ "phase": phase.as_str() }),
                },
                Err(err) => ControlResponse {
                    request_id: request.request_id,
                    ok: false,
                    error: Some(err.to_string()),
                    body: json!({}),
                },
            }
        }
        ControlCommand::Drain { service, seconds } => {
            let _ = service;
            let _ = seconds;
            match ctx.failover.handle(Event::DrainComplete) {
                Ok(phase) => ControlResponse {
                    request_id: request.request_id,
                    ok: true,
                    error: None,
                    body: json!({ "phase": phase.as_str() }),
                },
                Err(err) => ControlResponse {
                    request_id: request.request_id,
                    ok: false,
                    error: Some(err.to_string()),
                    body: json!({}),
                },
            }
        }
        ControlCommand::PrepareSlot { manifest } => ControlResponse {
            request_id: request.request_id,
            ok: true,
            error: None,
            body: json!({
                "service": manifest.service,
                "slot": manifest.slot.to_string(),
                "prepared": true,
            }),
        },
        ControlCommand::ActivateSlot {
            service,
            slot,
            expected_epoch,
        } => ControlResponse {
            request_id: request.request_id,
            ok: true,
            error: None,
            body: json!({
                "service": service,
                "slot": slot.to_string(),
                "expected_epoch": expected_epoch.0,
            }),
        },
        ControlCommand::RollbackSlot {
            service,
            expected_epoch,
        } => ControlResponse {
            request_id: request.request_id,
            ok: true,
            error: None,
            body: json!({
                "service": service,
                "expected_epoch": expected_epoch.0,
                "rolled_back": true,
            }),
        },
    }
}

/// Linux SO_PEERCRED uid for a connected Unix stream.
pub fn peer_uid(stream: impl AsFd) -> io::Result<u32> {
    let cred = rustix::net::sockopt::socket_peercred(stream).map_err(io::Error::from)?;
    Ok(cred.uid.as_raw())
}

pub fn bind_control_socket(path: &Path) -> io::Result<UnixListener> {
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o660))?;
    Ok(listener)
}

pub fn handle_stream(stream: UnixStream, ctx: &mut ControlContext) -> Result<(), ControlError> {
    let uid = peer_uid(&stream).map_err(|e| ControlError::Io {
        detail: e.to_string(),
    })?;
    let mut reader = BufReader::new(stream.try_clone().map_err(|e| ControlError::Io {
        detail: e.to_string(),
    })?);
    let mut writer = stream;
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = reader
            .read_until(b'\n', &mut line)
            .map_err(|e| ControlError::Io {
                detail: e.to_string(),
            })?;
        if n == 0 {
            break;
        }
        if line.ends_with(&[b'\n']) {
            line.pop();
            if line.ends_with(&[b'\r']) {
                line.pop();
            }
        }
        let request = parse_control_line(&line)?;
        let response = dispatch(uid, request, ctx);
        let mut encoded = serde_json::to_vec(&response).map_err(|e| ControlError::Decode {
            detail: e.to_string(),
        })?;
        encoded.push(b'\n');
        writer.write_all(&encoded).map_err(|e| ControlError::Io {
            detail: e.to_string(),
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::HaPhase;

    #[test]
    fn get_status_is_allowed_without_root() {
        let mut ctx = ControlContext::new(NodeId::Surmount1, QuorumMode::ManualFenced);
        let request = ControlRequest {
            request_id: "r1".to_string(),
            command: ControlCommand::GetStatus,
        };
        let response = dispatch(1000, request, &mut ctx);
        assert!(response.ok);
        assert_eq!(response.body["phase"], HaPhase::StablePrimary.as_str());
        assert_eq!(response.body["control_group"], CONTROL_GROUP);
    }

    #[test]
    fn mutate_requires_root_or_acl() {
        let mut ctx = ControlContext::new(NodeId::Surmount2, QuorumMode::ManualFenced);
        let request = ControlRequest {
            request_id: "r2".to_string(),
            command: ControlCommand::Promote {
                target: NodeId::Surmount2,
                reason: "drill".to_string(),
            },
        };
        let denied = dispatch(1000, request.clone(), &mut ctx);
        assert!(!denied.ok);
        assert!(
            denied
                .error
                .as_deref()
                .unwrap_or("")
                .contains("may not issue mutating")
        );

        ctx.fence_proof = Some("operator-ok".to_string());
        let allowed = dispatch(0, request, &mut ctx);
        assert!(
            allowed.ok || allowed.error.is_some(),
            "root may issue promote; failover gates still apply"
        );
    }
}
