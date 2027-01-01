//! Verified startup, public status, and key-file reload without exporting secrets.

use std::convert::Infallible;
use std::os::unix::process::CommandExt;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::identity;
use crate::types::{
    IdentityMode, KeyError, PublicIdentity, ServiceKeyConfig, looks_like_private_key_material,
};

/// Public-only status snapshot. Never includes private key bytes or paths to
/// secret files that would be printed as secret contents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuperviseStatus {
    pub service: String,
    pub nickname: String,
    pub onion: String,
    pub identity_ok: bool,
    pub restricted: bool,
    pub mode: IdentityMode,
    pub node: crate::types::NodeId,
}

impl SuperviseStatus {
    pub fn from_identity(config: &ServiceKeyConfig, identity: &PublicIdentity) -> Self {
        Self {
            service: identity.service.clone(),
            nickname: identity.nickname.clone(),
            onion: identity.onion.clone(),
            identity_ok: true,
            restricted: identity.restricted,
            mode: config.identity.mode,
            node: identity.node,
        }
    }

    pub fn to_json(&self) -> Result<String, KeyError> {
        let json = serde_json::to_string(self).map_err(|e| KeyError::Io {
            path: None,
            detail: format!("status json: {e}"),
        })?;
        if looks_like_private_key_material(&json) {
            return Err(KeyError::Forbidden {
                detail: "status JSON would contain private key material".to_string(),
            });
        }
        Ok(json)
    }
}

/// Verify an existing identity. Never generates keys.
pub fn verify_startup(config: &ServiceKeyConfig) -> Result<PublicIdentity, KeyError> {
    config.check()?;
    identity::verify_identity(config)
}

/// Reload public identity metadata after SIGHUP. Re-reads key files only to
/// verify them; does not export private material.
pub fn reload_key_files(config: &ServiceKeyConfig) -> Result<PublicIdentity, KeyError> {
    verify_startup(config)
}

/// Public status for the `status` subcommand.
pub fn status_report(config: &ServiceKeyConfig) -> Result<SuperviseStatus, KeyError> {
    let identity = verify_startup(config)?;
    Ok(SuperviseStatus::from_identity(config, &identity))
}

/// Verify, then exec Arti in this process (`ExecStart`). A missing identity
/// returns `KeyError` with exit 78 instead of skipping the unit.
pub fn run_exec_start(config: &ServiceKeyConfig) -> Result<Infallible, KeyError> {
    let _identity = verify_startup(config)?;
    let bin = config
        .arti_bin
        .as_ref()
        .ok_or_else(|| KeyError::ConfigMissing {
            path: None,
            detail: "run requires arti_bin".to_string(),
        })?;
    let mut cmd = Command::new(bin);
    cmd.args(&config.arti_args);
    cmd.env("SURMOUNT_ARTI_REQUIRE_EXISTING_IDENTITY", "1");
    // Never pass private keys through the environment.
    cmd.env_remove("ARTI_HS_SECRET");
    cmd.env_remove("HS_ED25519_SECRET_KEY");
    let err = cmd.exec();
    Err(KeyError::Io {
        path: Some(bin.clone()),
        detail: format!("exec arti: {err}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{IdentitySpec, NodeId, ServiceAccess};
    use std::path::PathBuf;

    #[test]
    fn supervise_status_json_omits_private_markers() {
        let config = ServiceKeyConfig {
            node: NodeId::Surmount1,
            service: "directory".to_string(),
            nickname: "directory".to_string(),
            access: ServiceAccess::Public,
            identity: IdentitySpec {
                mode: IdentityMode::Existing,
                expected_onion: Some("publicexample.onion".to_string()),
                legacy_nickname: None,
            },
            state_dir: PathBuf::from("/var/lib/surmount/secrets/arti-services/directory/state"),
            public_directory: None,
            private_directory: None,
            arti_bin: None,
            arti_args: vec![],
            authorized_clients: std::collections::BTreeMap::new(),
            clearnet_hosts: vec![],
            listeners: vec![],
        };
        let identity = PublicIdentity {
            node: NodeId::Surmount1,
            service: "directory".to_string(),
            nickname: "directory".to_string(),
            onion: "publicexample.onion".to_string(),
            restricted: false,
            key_id: "aa".into(),
            public_ed25519: "AA".into(),
            endpoints: vec![],
            clearnet_hosts: vec![],
        };
        let status = SuperviseStatus::from_identity(&config, &identity);
        let json = status.to_json().expect("json");
        assert!(json.contains("publicexample.onion"));
        assert!(!looks_like_private_key_material(&json));
        assert!(!json.contains("state_dir"));
        assert!(!json.contains("signing_key"));
    }
}
