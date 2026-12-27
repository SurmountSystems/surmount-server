//! Public JSON config produced by `modules/carbonado.nix` `generatedConfig`.
//! Host private keys are never written and never appear in this JSON.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::{HostPublic, HostSecret, StoreError};

/// Keys match `generatedConfig` in `modules/carbonado.nix`.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct GeneratedConfig {
    pub replication: String,
    pub put_ack: String,
    pub replication_socket: String,
    pub socket: String,
    pub live_dir: String,
    pub backup_dir: String,
    pub format_decode_existing: String,
    pub envelope: String,
    pub compression: CompressionConfig,
    pub gc: GcConfig,
    #[serde(default)]
    pub namespaces: BTreeMap<String, NamespaceConfig>,
    #[serde(default)]
    pub peer_public_keys: BTreeMap<String, String>,
    #[serde(default)]
    pub recovery_public_key: String,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct CompressionConfig {
    pub live: i32,
    pub backup: i32,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct GcConfig {
    pub respect_pins: bool,
    pub respect_backup_retained: bool,
    pub live_never_deletes_backup: bool,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct NamespaceConfig {
    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub readers: Vec<String>,
}

impl GeneratedConfig {
    pub fn load_path(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let text = std::fs::read_to_string(path.as_ref())?;
        load_generated_config(&text)
    }

    pub fn data_dir(&self, backup: bool) -> PathBuf {
        if backup {
            PathBuf::from(&self.backup_dir)
        } else {
            PathBuf::from(&self.live_dir)
        }
    }

    pub fn listen_socket(&self, backup: bool) -> PathBuf {
        if backup {
            PathBuf::from(&self.replication_socket)
        } else {
            PathBuf::from(&self.socket)
        }
    }

    pub fn zstd_level(&self, backup: bool) -> i32 {
        if backup {
            self.compression.backup
        } else {
            self.compression.live
        }
    }

    /// Public wrap material only. Never includes host secrets.
    pub fn recipients(&self) -> Result<Vec<HostPublic>, StoreError> {
        let mut out = Vec::new();
        for (host, hex) in &self.peer_public_keys {
            if hex.is_empty() {
                continue;
            }
            out.push(HostPublic::from_hex(host.clone(), hex)?);
        }
        if !self.recovery_public_key.is_empty() {
            out.push(HostPublic::from_hex("recovery", &self.recovery_public_key)?);
        }
        Ok(out)
    }
}

pub fn load_generated_config(json: &str) -> Result<GeneratedConfig, StoreError> {
    serde_json::from_str(json).map_err(|e| StoreError::Envelope(format!("config json: {e}")))
}

/// Load host secret from systemd `LoadCredential` (`host-mlkem`).
/// Never writes. Missing credential yields an in-memory generated key.
pub fn load_host_secret(host: &str) -> Result<HostSecret, StoreError> {
    if let Ok(dir) = std::env::var("CREDENTIALS_DIRECTORY") {
        let path = PathBuf::from(dir).join("host-mlkem");
        if path.is_file() {
            let bytes = std::fs::read(&path)?;
            return HostSecret::from_credential_bytes(host, &bytes);
        }
    }
    HostSecret::generate(host)
}
