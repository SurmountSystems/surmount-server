//! Restricted-discovery client X25519 keys.
//!
//! Each client generates its discovery key on the originating host and
//! exports only `descriptor:x25519:<public>`. Private material never
//! enters a `SignedEnvelope` or any other export path.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use x25519_dalek::{PublicKey, StaticSecret};

use crate::types::{
    ClientAuthConfig, ClientPublicKey, IdentityMode, KeyError, looks_like_private_key_material,
};

/// Linux `O_NOFOLLOW`.
const O_NOFOLLOW: i32 = 0x20000;

const SECRET_FILE: &str = "ks_hsc_desc_enc.x25519_private";
const PUBLIC_FILE: &str = "descriptor.x25519.public";
const DESCRIPTOR_PREFIX: &str = "descriptor:x25519:";

/// Generate or preserve a client discovery key. Never prints or returns the
/// private scalar. A second call on the same `state_dir` keeps the original
/// key.
pub fn client_init(config: &ClientAuthConfig) -> Result<ClientPublicKey, KeyError> {
    check_state_dir(&config.state_dir)?;
    if config.client_name.trim().is_empty() {
        return Err(KeyError::ConfigMissing {
            path: None,
            detail: "client_name is empty".to_string(),
        });
    }
    mkdir_private(&config.state_dir)?;
    let secret_path = secret_path(config);
    if secret_path.exists() {
        return load_public(config);
    }
    match config.identity.mode {
        IdentityMode::Bootstrap => {}
        IdentityMode::Existing | IdentityMode::MigrateLocal => {
            return Err(KeyError::IdentityMissing {
                service: config.client_name.clone(),
                detail: "client discovery key is missing".to_string(),
            });
        }
    }
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|e| KeyError::Crypto {
        detail: format!("getrandom: {e}"),
    })?;
    let secret = StaticSecret::from(seed);
    atomic_write_private(&secret_path, secret.as_bytes())?;
    load_public(config)
}

/// Load an existing client discovery public key. Never generates.
pub fn client_verify(config: &ClientAuthConfig) -> Result<ClientPublicKey, KeyError> {
    check_state_dir(&config.state_dir)?;
    let secret_path = secret_path(config);
    if !secret_path.exists() {
        return Err(KeyError::IdentityMissing {
            service: config.client_name.clone(),
            detail: "client discovery key is missing".to_string(),
        });
    }
    let public = load_public(config)?;
    refuse_private_export(&public)?;
    Ok(public)
}

fn secret_path(config: &ClientAuthConfig) -> PathBuf {
    config.state_dir.join(SECRET_FILE)
}

fn public_path(config: &ClientAuthConfig) -> PathBuf {
    config.state_dir.join(PUBLIC_FILE)
}

fn check_state_dir(path: &Path) -> Result<(), KeyError> {
    if path.starts_with("/run") {
        return Err(KeyError::ConfigMissing {
            path: Some(path.to_path_buf()),
            detail: "durable client key location must not be /run".to_string(),
        });
    }
    Ok(())
}

fn mkdir_private(path: &Path) -> Result<(), KeyError> {
    if path.exists() {
        return Ok(());
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
        .map_err(|e| KeyError::Io {
            path: Some(path.to_path_buf()),
            detail: format!("mkdir client state: {e}"),
        })
}

fn load_public(config: &ClientAuthConfig) -> Result<ClientPublicKey, KeyError> {
    let path = secret_path(config);
    let meta = fs::metadata(&path).map_err(|e| KeyError::IdentityMissing {
        service: config.client_name.clone(),
        detail: format!("stat client key: {e}"),
    })?;
    let mode = meta.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(KeyError::WrongPermission {
            path: path.clone(),
            detail: format!("client key mode {mode:o} must be 0600"),
        });
    }
    let bytes = fs::read(&path).map_err(|e| KeyError::Io {
        path: Some(path.clone()),
        detail: format!("read client key: {e}"),
    })?;
    if bytes.len() != 32 {
        return Err(KeyError::IdentityCorrupt {
            service: config.client_name.clone(),
            detail: "client discovery key must be 32 bytes".to_string(),
        });
    }
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&bytes);
    let secret = StaticSecret::from(seed);
    let public = PublicKey::from(&secret);
    let descriptor = format!(
        "{DESCRIPTOR_PREFIX}{}",
        base32_nopad_lower(public.as_bytes())
    );
    let out = ClientPublicKey {
        client_name: config.client_name.clone(),
        descriptor_x25519: descriptor,
    };
    refuse_private_export(&out)?;
    let public_bytes = out.descriptor_x25519.as_bytes();
    atomic_write_public(&public_path(config), public_bytes)?;
    Ok(out)
}

fn refuse_private_export(public: &ClientPublicKey) -> Result<(), KeyError> {
    let json = serde_json::to_string(public).map_err(|e| KeyError::Io {
        path: None,
        detail: format!("client public json: {e}"),
    })?;
    if looks_like_private_key_material(&json)
        || looks_like_private_key_material(&public.descriptor_x25519)
        || !public.descriptor_x25519.starts_with(DESCRIPTOR_PREFIX)
        || public.descriptor_x25519.contains("BEGIN")
    {
        return Err(KeyError::Forbidden {
            detail: "refusing to export private client key material".to_string(),
        });
    }
    Ok(())
}

fn atomic_write_private(path: &Path, bytes: &[u8]) -> Result<(), KeyError> {
    atomic_write(path, bytes, 0o600)
}

fn atomic_write_public(path: &Path, bytes: &[u8]) -> Result<(), KeyError> {
    atomic_write(path, bytes, 0o644)
}

fn atomic_write(path: &Path, bytes: &[u8], mode: u32) -> Result<(), KeyError> {
    let parent = path.parent().ok_or_else(|| KeyError::Io {
        path: Some(path.to_path_buf()),
        detail: "client key path has no parent".to_string(),
    })?;
    let tmp = parent.join(format!(
        ".{}.tmp",
        path.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("client-key")
    ));
    {
        let mut opts = OpenOptions::new();
        opts.write(true).create(true).truncate(true).mode(mode);
        opts.custom_flags(O_NOFOLLOW);
        let mut file = opts.open(&tmp).map_err(|e| KeyError::Io {
            path: Some(tmp.clone()),
            detail: format!("create temp: {e}"),
        })?;
        file.write_all(bytes).map_err(|e| KeyError::Io {
            path: Some(tmp.clone()),
            detail: format!("write: {e}"),
        })?;
        file.sync_all().map_err(|e| KeyError::Io {
            path: Some(tmp.clone()),
            detail: format!("fsync file: {e}"),
        })?;
    }
    fs::set_permissions(&tmp, fs::Permissions::from_mode(mode)).map_err(|e| KeyError::Io {
        path: Some(tmp.clone()),
        detail: format!("chmod: {e}"),
    })?;
    fs::rename(&tmp, path).map_err(|e| KeyError::Io {
        path: Some(path.to_path_buf()),
        detail: format!("rename: {e}"),
    })?;
    if let Ok(dir) = fs::File::open(parent) {
        let _ = dir.sync_all();
    }
    Ok(())
}

fn base32_nopad_lower(data: &[u8]) -> String {
    const ALPH: &[u8] = b"abcdefghijklmnopqrstuvwxyz234567";
    let mut bits: u32 = 0;
    let mut nbits: u32 = 0;
    let mut out = String::with_capacity((data.len() * 8).div_ceil(5));
    for &b in data {
        bits = (bits << 8) | u32::from(b);
        nbits += 8;
        while nbits >= 5 {
            nbits -= 5;
            out.push(ALPH[((bits >> nbits) & 0x1f) as usize] as char);
        }
    }
    if nbits > 0 {
        out.push(ALPH[((bits << (5 - nbits)) & 0x1f) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::directory::publish_node;
    use crate::types::{
        DirectoryConfig, Epoch, IdentitySpec, NodeId, OnionEndpoint, PublicIdentity,
        PublicIdentitySet,
    };
    use std::time::{SystemTime, UNIX_EPOCH};

    fn hex_lower(bytes: &[u8]) -> String {
        const HEX: &[u8] = b"0123456789abcdef";
        let mut out = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
        out
    }

    fn temp_root(label: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "onion-keys-1b2-client-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn bootstrap_cfg(state_dir: PathBuf, client_name: &str) -> ClientAuthConfig {
        ClientAuthConfig {
            node: NodeId::Surmount2,
            client_name: client_name.to_string(),
            state_dir,
            identity: IdentitySpec {
                mode: IdentityMode::Bootstrap,
                expected_onion: None,
                legacy_nickname: None,
            },
        }
    }

    #[test]
    fn onion_client_keys_remain_on_originating_host() {
        let root = temp_root("origin");
        let state_dir = root.join("originating-host");
        fs::create_dir_all(&state_dir).unwrap();
        let cfg = bootstrap_cfg(state_dir.clone(), "probes");
        let public = client_init(&cfg).expect("client_init");
        assert!(
            public.descriptor_x25519.starts_with(DESCRIPTOR_PREFIX),
            "{}",
            public.descriptor_x25519
        );
        assert_eq!(public.client_name, "probes");
        let public_json = serde_json::to_string(&public).expect("json");
        assert!(!looks_like_private_key_material(&public_json));
        assert!(!looks_like_private_key_material(&public.descriptor_x25519));
        assert!(!public_json.contains(SECRET_FILE));
        assert!(!public.descriptor_x25519.contains("BEGIN"));

        let secret_bytes = fs::read(state_dir.join(SECRET_FILE)).expect("secret stays on host");
        assert_eq!(secret_bytes.len(), 32);
        let secret_hex = hex_lower(&secret_bytes);
        let secret_b32 = base32_nopad_lower(&secret_bytes);
        assert!(
            !public_json.contains(&secret_hex),
            "exported JSON contains client secret hex"
        );
        assert!(
            !public.descriptor_x25519.contains(&secret_hex),
            "descriptor contains client secret hex"
        );
        assert!(
            !public.descriptor_x25519.contains(&secret_b32),
            "descriptor encoded the private scalar instead of the public key"
        );
        assert_ne!(
            public.descriptor_x25519,
            format!("{DESCRIPTOR_PREFIX}{secret_b32}")
        );

        let preserved = client_init(&cfg).expect("second init preserves");
        assert_eq!(preserved.descriptor_x25519, public.descriptor_x25519);
        let verified = client_verify(&cfg).expect("client_verify");
        assert_eq!(verified.descriptor_x25519, public.descriptor_x25519);

        let other_host = root.join("other-host");
        fs::create_dir_all(&other_host).unwrap();
        assert!(
            !other_host.join(SECRET_FILE).exists(),
            "client private key must not appear on another host"
        );

        let dir_root = root.join("dir");
        fs::create_dir_all(&dir_root).unwrap();
        let mut seed = [0u8; 32];
        getrandom::fill(&mut seed).unwrap();
        let sk = ed25519_dalek::SigningKey::from_bytes(&seed);
        let vk = sk.verifying_key();
        let key_path = dir_root.join("directory.ed25519");
        fs::write(&key_path, sk.to_bytes()).unwrap();
        fs::set_permissions(&key_path, fs::Permissions::from_mode(0o600)).unwrap();
        let key_id = {
            use sha2::{Digest, Sha256};
            hex_lower(&Sha256::digest(vk.as_bytes()))
        };
        let pin = crate::types::PinnedDirectoryKey {
            node: NodeId::Surmount1,
            key_id: key_id.clone(),
            public_ed25519: {
                use base64::Engine;
                base64::engine::general_purpose::STANDARD.encode(vk.as_bytes())
            },
        };
        let dir_cfg = DirectoryConfig {
            node: NodeId::Surmount1,
            public_directory: dir_root.join("onion-public"),
            private_directory: dir_root.join("onion-private"),
            signing_key_path: key_path,
            signing_key_id: key_id,
            sequence: 1,
            epoch: Epoch(1),
            ttl_seconds: 180,
            incoming_dir: None,
            certificate_path: None,
            trusted_keys: vec![pin],
        };
        let mut set = PublicIdentitySet::new(NodeId::Surmount1);
        set.identities.push(PublicIdentity {
            node: NodeId::Surmount1,
            service: "directory".to_string(),
            nickname: "directory".to_string(),
            onion: "directorypublicaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion".to_string(),
            restricted: false,
            key_id: "aa".into(),
            public_ed25519: "AA".into(),
            endpoints: vec![OnionEndpoint {
                virtual_port: 80,
                protocol: "http".to_string(),
            }],
            clearnet_hosts: vec![],
        });
        let envelope = publish_node(&dir_cfg, &set).expect("publish");
        let envelope_json = serde_json::to_string(&envelope).expect("envelope json");
        assert!(
            !envelope_json.contains(&secret_hex),
            "SignedEnvelope leaked client secret hex"
        );
        assert!(
            !envelope.payload.contains(&secret_hex),
            "envelope payload leaked client secret hex"
        );
        assert!(
            !envelope_json.contains(&secret_b32),
            "SignedEnvelope leaked client secret base32"
        );
        assert!(!envelope_json.contains(SECRET_FILE));
        assert!(!looks_like_private_key_material(&envelope_json));
        assert!(!looks_like_private_key_material(&envelope.payload));
    }
}
