//! Public config types. Private key bytes are not serializable here.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::HostKeysError;

/// Default operator config path from Heartwood spec section 4.5.
pub const DEFAULT_CONFIG_PATH: &str = "/etc/surmount/host-keys.json";

/// Service directory mode (spec 4.5).
pub const DIR_MODE: u32 = 0o700;
/// Private file mode (spec 4.5: 0400 or 0600). Exact 0400.
pub const PRIVATE_FILE_MODE: u32 = 0o400;
/// Public file mode.
pub const PUBLIC_FILE_MODE: u32 = 0o444;

/// Algorithms this tool generates on the local host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Algorithm {
    Ed25519,
    #[serde(rename = "ml-kem-768")]
    MlKem768,
    X25519,
    #[serde(rename = "slh-dsa-sha2-128s")]
    SlhDsaSha2_128s,
    #[serde(rename = "tls-p256")]
    TlsP256,
}

impl Algorithm {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ed25519 => "ed25519",
            Self::MlKem768 => "ml-kem-768",
            Self::X25519 => "x25519",
            Self::SlhDsaSha2_128s => "slh-dsa-sha2-128s",
            Self::TlsP256 => "tls-p256",
        }
    }
}

/// One named key in the declarative config.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeySpec {
    pub name: String,
    pub service: String,
    pub algorithm: Algorithm,
    pub private_file: String,
    pub public_file: String,
}

/// Declarative host-keys.json. Secret *values* never belong in this struct.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostKeysConfig {
    /// `/var/lib/surmount/secrets` on this host. Never a git or store path.
    pub secrets_root: PathBuf,
    pub keys: Vec<KeySpec>,
}

impl HostKeysConfig {
    pub fn check(&self) -> Result<(), HostKeysError> {
        if !self.secrets_root.is_absolute() {
            return Err(HostKeysError::config(
                Some(self.secrets_root.clone()),
                "secrets_root must be an absolute host path",
            ));
        }
        refuse_forbidden_dest(&self.secrets_root)?;
        if self.keys.is_empty() {
            return Err(HostKeysError::config(None, "keys list must not be empty"));
        }
        let mut names = Vec::new();
        for spec in &self.keys {
            validate_token("name", &spec.name)?;
            validate_token("service", &spec.service)?;
            validate_filename("private_file", &spec.private_file)?;
            validate_filename("public_file", &spec.public_file)?;
            if spec.private_file == spec.public_file {
                return Err(HostKeysError::config(
                    None,
                    format!("{}: private_file and public_file must differ", spec.name),
                ));
            }
            if names.iter().any(|n| n == &spec.name) {
                return Err(HostKeysError::config(
                    None,
                    format!("duplicate key name {}", spec.name),
                ));
            }
            names.push(spec.name.clone());
        }
        Ok(())
    }

    pub fn find(&self, name: &str) -> Result<&KeySpec, HostKeysError> {
        self.keys
            .iter()
            .find(|k| k.name == name)
            .ok_or_else(|| HostKeysError::config(None, format!("unknown key name {name}")))
    }

    pub fn service_dir(&self, spec: &KeySpec) -> PathBuf {
        self.secrets_root.join(&spec.service)
    }

    pub fn private_path(&self, spec: &KeySpec) -> PathBuf {
        self.service_dir(spec).join(&spec.private_file)
    }

    pub fn public_path(&self, spec: &KeySpec) -> PathBuf {
        self.service_dir(spec).join(&spec.public_file)
    }

    pub fn previous_public_path(&self, spec: &KeySpec) -> PathBuf {
        let public = self.public_path(spec);
        let mut prev = public.into_os_string();
        prev.push(".previous");
        PathBuf::from(prev)
    }
}

fn validate_token(label: &str, value: &str) -> Result<(), HostKeysError> {
    if value.is_empty() {
        return Err(HostKeysError::config(
            None,
            format!("{label} must not be empty"),
        ));
    }
    if !value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(HostKeysError::config(
            None,
            format!("{label} must be alphanumeric plus '-' or '_'"),
        ));
    }
    Ok(())
}

fn validate_filename(label: &str, value: &str) -> Result<(), HostKeysError> {
    if value.is_empty() {
        return Err(HostKeysError::config(
            None,
            format!("{label} must not be empty"),
        ));
    }
    if value.starts_with('.') {
        return Err(HostKeysError::config(
            None,
            format!("{label} must not start with '.'"),
        ));
    }
    if value.contains("..") || value.contains('/') || value.contains('\\') {
        return Err(HostKeysError::config(
            None,
            format!("{label} must be a single filename, not a path"),
        ));
    }
    if !value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    {
        return Err(HostKeysError::config(
            None,
            format!("{label} must be alphanumeric plus '-', '_', or '.'"),
        ));
    }
    Ok(())
}

/// Refuse `/nix/store` and git object paths. Private keys never land there.
pub fn refuse_forbidden_dest(path: &Path) -> Result<(), HostKeysError> {
    let text = path.to_string_lossy();
    if text == "/nix/store" || text.starts_with("/nix/store/") {
        return Err(HostKeysError::forbidden(format!(
            "refusing destination under /nix/store: {}",
            path.display()
        )));
    }
    if text.contains("/.git/") || text.ends_with("/.git") {
        return Err(HostKeysError::forbidden(format!(
            "refusing git path: {}",
            path.display()
        )));
    }
    Ok(())
}

/// True when `text` looks like private key material.
pub fn looks_like_private_key_material(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("begin private")
        || lower.contains("begin rsa private")
        || lower.contains("begin openssh private")
        || lower.contains("begin openssl private")
        || lower.contains("begin ec private")
        || lower.contains("age-secret-key-1")
        || lower.contains("ed25519-expanded@spec.torproject.org")
        || lower.contains("dkim-private")
}

/// Hex encode. Public files and stdout use this, never private PEM.
pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Public record printed by ensure/public/rotate. No private fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicRecord {
    pub name: String,
    pub service: String,
    pub algorithm: String,
    pub status: String,
    pub public_hex: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_public_hex: Option<String>,
}

impl PublicRecord {
    pub fn to_json_line(&self) -> Result<String, HostKeysError> {
        let json = serde_json::to_string(self)
            .map_err(|e| HostKeysError::io(None, format!("public json: {e}")))?;
        if looks_like_private_key_material(&json) {
            return Err(HostKeysError::forbidden(
                "refusing to print public record that looks like private key material",
            ));
        }
        Ok(json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_like_private_key_material_catches_pem() {
        assert!(looks_like_private_key_material(concat!(
            "-----BEGIN ",
            "PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----"
        )));
        assert!(!looks_like_private_key_material(
            "-----BEGIN PUBLIC KEY-----\nAAAA\n-----END PUBLIC KEY-----"
        ));
        assert!(!looks_like_private_key_material("deadbeef0123"));
    }

    #[test]
    fn store_path_shape() {
        assert!(refuse_forbidden_dest(Path::new("/nix/store")).is_err());
        assert!(refuse_forbidden_dest(Path::new("/nix/store/foo")).is_err());
        assert!(refuse_forbidden_dest(Path::new("/var/lib/surmount/secrets")).is_ok());
    }
}
