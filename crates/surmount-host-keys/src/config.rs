//! Load host-keys.json. Secret values never appear in this file.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::HostKeysError;
use crate::types::{Algorithm, HostKeysConfig, KeySpec};

#[derive(Debug, Deserialize)]
struct NixGenerated {
    key_dir: PathBuf,
    algorithms: Vec<NixAlgorithm>,
}

#[derive(Debug, Deserialize)]
struct NixAlgorithm {
    name: String,
    alg: String,
    purpose: String,
}

/// Read `HostKeysConfig` or the Nix dest-eval generatedConfig shape.
pub fn load_config(path: &Path) -> Result<HostKeysConfig, HostKeysError> {
    let bytes = fs::read(path).map_err(|e| {
        HostKeysError::config(Some(path.to_path_buf()), format!("read config: {e}"))
    })?;
    let value: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|e| HostKeysError::config(Some(path.to_path_buf()), format!("json: {e}")))?;
    let cfg = if value.get("secrets_root").is_some() {
        serde_json::from_value::<HostKeysConfig>(value).map_err(|e| {
            HostKeysError::config(Some(path.to_path_buf()), format!("host-keys.json: {e}"))
        })?
    } else if value.get("key_dir").is_some() {
        nix_generated_to_config(path, value)?
    } else {
        return Err(HostKeysError::config(
            Some(path.to_path_buf()),
            "config must have secrets_root or key_dir",
        ));
    };
    cfg.check()?;
    Ok(cfg)
}

fn nix_generated_to_config(
    path: &Path,
    value: serde_json::Value,
) -> Result<HostKeysConfig, HostKeysError> {
    let nix: NixGenerated = serde_json::from_value(value).map_err(|e| {
        HostKeysError::config(Some(path.to_path_buf()), format!("generatedConfig: {e}"))
    })?;
    if nix.algorithms.is_empty() {
        return Err(HostKeysError::config(
            Some(path.to_path_buf()),
            "algorithms list must not be empty",
        ));
    }
    let mut keys = Vec::with_capacity(nix.algorithms.len());
    for alg in nix.algorithms {
        let algorithm = parse_nix_alg(&alg.alg)?;
        keys.push(KeySpec {
            name: alg.name.clone(),
            service: alg.purpose,
            algorithm,
            private_file: format!("{}.priv", alg.name),
            public_file: format!("{}.pub", alg.name),
        });
    }
    Ok(HostKeysConfig {
        secrets_root: nix.key_dir,
        keys,
    })
}

fn parse_nix_alg(alg: &str) -> Result<Algorithm, HostKeysError> {
    match alg {
        "ed25519" => Ok(Algorithm::Ed25519),
        "x25519" => Ok(Algorithm::X25519),
        "ml-kem-768" => Ok(Algorithm::MlKem768),
        "slh-dsa-sha2-128s" => Ok(Algorithm::SlhDsaSha2_128s),
        "tls" | "tls-p256" => Ok(Algorithm::TlsP256),
        other => Err(HostKeysError::config(
            None,
            format!("unknown algorithm {other}"),
        )),
    }
}
