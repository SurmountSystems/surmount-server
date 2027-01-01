//! Per-host onion identity generation, verification, and explicit rotation.
//!
//! Keys are generated on the machine that uses them. `ensure_identity` creates
//! a local Ed25519 identity once. `verify_identity` never generates.
//! `rotate_identity` writes a new local identity alongside the old one and
//! never ships private bytes.

use crate::keystore::{
    self, LoadedPublic, complete_in_progress, generate_and_store, generate_and_store_next,
    identity_private_exists, load_public, private_path,
};
use crate::types::{
    IdentityMode, KeyError, OnionEndpoint, PublicIdentity, ServiceKeyConfig,
    looks_like_private_key_material,
};

/// Create a local identity when missing (bootstrap), or load the existing one.
/// A second call on the same `state_dir` preserves the first identity.
pub fn ensure_identity(config: &ServiceKeyConfig) -> Result<PublicIdentity, KeyError> {
    config.check()?;
    let nickname = nickname(config)?;
    match config.identity.mode {
        IdentityMode::Existing => verify_identity(config),
        IdentityMode::MigrateLocal => crate::migrate::migrate_local(config),
        IdentityMode::Bootstrap => {
            keystore::mkdir_hss(&config.state_dir, nickname)?;
            if let Some(loaded) = complete_in_progress(&config.state_dir, nickname)? {
                return finish_public(config, loaded);
            }
            if identity_private_exists(&config.state_dir, nickname) {
                return verify_identity(config);
            }
            let loaded = generate_and_store(&config.state_dir, nickname)?;
            finish_public(config, loaded)
        }
    }
}

/// Verify an existing identity. Never generates. Missing, corrupt,
/// mismatched, or wrong-permission identities fail closed (exit 78).
pub fn verify_identity(config: &ServiceKeyConfig) -> Result<PublicIdentity, KeyError> {
    config.check()?;
    let nickname = nickname(config)?;
    if let Some(loaded) = complete_in_progress(&config.state_dir, nickname)? {
        return finish_verified(config, loaded);
    }
    let path = private_path(&config.state_dir, nickname);
    if !path.exists() {
        return Err(attach_service(
            KeyError::IdentityMissing {
                service: config.service.clone(),
                detail: "identity private key is missing".to_string(),
            },
            &config.service,
        ));
    }
    let loaded =
        load_public(&config.state_dir, nickname).map_err(|e| attach_service(e, &config.service))?;
    finish_verified(config, loaded)
}

/// Explicit rotation: require `confirm_old_onion` to match the current
/// identity, then generate a new local identity alongside it. Private bytes
/// stay on this host.
pub fn rotate_identity(
    config: &ServiceKeyConfig,
    confirm_old_onion: &str,
) -> Result<PublicIdentity, KeyError> {
    let current = verify_identity(config)?;
    if current.onion != confirm_old_onion {
        return Err(KeyError::IdentityMismatch {
            service: config.service.clone(),
            expected: confirm_old_onion.to_string(),
            actual: current.onion,
        });
    }
    let nickname = nickname(config)?;
    let loaded = generate_and_store_next(&config.state_dir, nickname)?;
    if loaded.onion == current.onion {
        return Err(KeyError::Crypto {
            detail: "rotation produced the same onion address".to_string(),
        });
    }
    finish_public(config, loaded)
}

fn nickname(config: &ServiceKeyConfig) -> Result<&str, KeyError> {
    let nick = if config.nickname.trim().is_empty() {
        config.service.trim()
    } else {
        config.nickname.trim()
    };
    if nick.is_empty() {
        return Err(KeyError::ConfigMissing {
            path: None,
            detail: "service nickname is empty".to_string(),
        });
    }
    Ok(nick)
}

fn finish_verified(
    config: &ServiceKeyConfig,
    loaded: LoadedPublic,
) -> Result<PublicIdentity, KeyError> {
    if let Some(expected) = config.identity.expected_onion()
        && expected != loaded.onion
    {
        return Err(KeyError::IdentityMismatch {
            service: config.service.clone(),
            expected: expected.to_string(),
            actual: loaded.onion,
        });
    }
    finish_public(config, loaded)
}

fn finish_public(
    config: &ServiceKeyConfig,
    loaded: LoadedPublic,
) -> Result<PublicIdentity, KeyError> {
    let identity = PublicIdentity {
        node: config.node,
        service: config.service.clone(),
        nickname: nickname(config)?.to_string(),
        onion: loaded.onion,
        restricted: config.is_restricted(),
        key_id: keystore::key_id_hex(&loaded.public),
        public_ed25519: keystore::public_ed25519_b64(&loaded.public),
        endpoints: config
            .listeners
            .iter()
            .map(|l| OnionEndpoint {
                virtual_port: l.virtual_port,
                protocol: l.protocol.clone(),
            })
            .collect(),
        clearnet_hosts: config.clearnet_hosts.clone(),
    };
    refuse_private_export(&identity)?;
    Ok(identity)
}

fn refuse_private_export(identity: &PublicIdentity) -> Result<(), KeyError> {
    let json = serde_json::to_string(identity).map_err(|e| KeyError::Io {
        path: None,
        detail: format!("public identity json: {e}"),
    })?;
    if looks_like_private_key_material(&json)
        || looks_like_private_key_material(&identity.onion)
        || looks_like_private_key_material(&identity.public_ed25519)
        || json.contains("BEGIN")
    {
        return Err(KeyError::Forbidden {
            detail: "refusing to export private identity material".to_string(),
        });
    }
    Ok(())
}

fn attach_service(err: KeyError, service: &str) -> KeyError {
    match err {
        KeyError::IdentityMissing { detail, .. } => KeyError::IdentityMissing {
            service: service.to_string(),
            detail,
        },
        KeyError::IdentityCorrupt { detail, .. } => KeyError::IdentityCorrupt {
            service: service.to_string(),
            detail,
        },
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keystore::private_tmp_path;
    use crate::types::{EX_CONFIG, IdentitySpec, NodeId, ServiceAccess};
    use std::collections::BTreeMap;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(label: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "onion-keys-1b1-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn bootstrap_cfg(state_dir: PathBuf) -> ServiceKeyConfig {
        ServiceKeyConfig {
            node: NodeId::Surmount1,
            service: "mail-smtp".to_string(),
            nickname: "mail-smtp".to_string(),
            access: ServiceAccess::Public,
            identity: IdentitySpec {
                mode: IdentityMode::Bootstrap,
                expected_onion: None,
                legacy_nickname: None,
            },
            state_dir,
            public_directory: None,
            private_directory: None,
            arti_bin: None,
            arti_args: vec![],
            authorized_clients: BTreeMap::new(),
            clearnet_hosts: vec!["smtp.example.test".to_string()],
            listeners: vec![],
        }
    }

    fn existing_cfg(state_dir: PathBuf, expected: &str) -> ServiceKeyConfig {
        let mut cfg = bootstrap_cfg(state_dir);
        cfg.identity.mode = IdentityMode::Existing;
        cfg.identity.expected_onion = Some(expected.to_string());
        cfg
    }

    fn dummy_onion() -> String {
        format!("{}.onion", "a".repeat(56))
    }

    #[test]
    fn onion_init_creates_local_ed25519_identity_once() {
        let root = temp_root("init-once");
        let state_dir = root.join("state");
        let cfg = bootstrap_cfg(state_dir.clone());
        let first = ensure_identity(&cfg).expect("first init");
        assert!(first.onion.ends_with(".onion"));
        assert_eq!(first.onion.len(), 62);
        assert_eq!(first.service, "mail-smtp");
        assert!(!first.restricted);
        let first_json = serde_json::to_string(&first).expect("json");
        assert!(!looks_like_private_key_material(&first_json));
        assert!(!first_json.contains("BEGIN"));
        let priv_path = private_path(&state_dir, "mail-smtp");
        assert!(priv_path.is_file());
        let first_bytes = fs::read(&priv_path).expect("read private");
        assert!(
            std::str::from_utf8(&first_bytes)
                .unwrap()
                .contains("BEGIN OPENSSH PRIVATE KEY")
        );

        let second = ensure_identity(&cfg).expect("second init");
        assert_eq!(second.onion, first.onion);
        assert_eq!(second.public_ed25519, first.public_ed25519);
        assert_eq!(second.key_id, first.key_id);
        let second_bytes = fs::read(&priv_path).expect("read private after second");
        assert_eq!(second_bytes, first_bytes);

        let tmp = private_tmp_path(&state_dir, "mail-smtp");
        fs::rename(&priv_path, &tmp).expect("simulate interrupted bootstrap");
        let _ = fs::remove_file(keystore::public_path(&state_dir, "mail-smtp"));
        let recovered = ensure_identity(&cfg).expect("complete from journal");
        assert_eq!(recovered.onion, first.onion);
        assert!(priv_path.is_file());
        assert!(!tmp.exists());

        let rotated = rotate_identity(&cfg, &first.onion).expect("rotate");
        assert_ne!(rotated.onion, first.onion);
        assert!(rotated.onion.ends_with(".onion"));
        let rotated_json = serde_json::to_string(&rotated).expect("rotated json");
        assert!(!looks_like_private_key_material(&rotated_json));
        assert!(priv_path.is_file());
        assert!(keystore::next_private_path(&state_dir, "mail-smtp").is_file());
        let after_rotate = verify_identity(&cfg).expect("current identity stays");
        assert_eq!(after_rotate.onion, first.onion);
        let other_host = root.join("other-host");
        fs::create_dir_all(&other_host).unwrap();
        assert!(
            !other_host.join(keystore::PRIVATE_FILE).exists(),
            "private key must not appear on another host"
        );
    }

    #[test]
    fn onion_missing_expected_identity_fails_closed() {
        let root = temp_root("fail-closed");
        let missing_dir = root.join("missing");
        fs::create_dir_all(&missing_dir).unwrap();
        let expected = dummy_onion();
        let missing_cfg = existing_cfg(missing_dir.clone(), &expected);
        let err = verify_identity(&missing_cfg).expect_err("missing identity");
        assert_eq!(err.exit_code(), EX_CONFIG);
        assert!(matches!(err, KeyError::IdentityMissing { .. }));
        assert!(!private_path(&missing_dir, "mail-smtp").exists());
        let ensure_err = ensure_identity(&missing_cfg).expect_err("existing never generates");
        assert_eq!(ensure_err.exit_code(), EX_CONFIG);
        assert!(!private_path(&missing_dir, "mail-smtp").exists());

        let corrupt_dir = root.join("corrupt");
        keystore::mkdir_hss(&corrupt_dir, "mail-smtp").unwrap();
        let corrupt_path = private_path(&corrupt_dir, "mail-smtp");
        fs::write(&corrupt_path, b"not-an-openssh-key\n").unwrap();
        fs::set_permissions(&corrupt_path, fs::Permissions::from_mode(0o600)).unwrap();
        let before = fs::read(&corrupt_path).unwrap();
        let corrupt_cfg = existing_cfg(corrupt_dir.clone(), &expected);
        let err = verify_identity(&corrupt_cfg).expect_err("corrupt identity");
        assert_eq!(err.exit_code(), EX_CONFIG);
        assert!(matches!(err, KeyError::IdentityCorrupt { .. }));
        let after = fs::read(&corrupt_path).unwrap();
        assert_eq!(after, before);

        let mismatch_dir = root.join("mismatch");
        let boot = bootstrap_cfg(mismatch_dir.clone());
        let created = ensure_identity(&boot).expect("bootstrap for mismatch");
        let wrong = dummy_onion();
        assert_ne!(created.onion, wrong);
        let mismatch_cfg = existing_cfg(mismatch_dir.clone(), &wrong);
        let priv_path = private_path(&mismatch_dir, "mail-smtp");
        let before = fs::read(&priv_path).unwrap();
        let err = verify_identity(&mismatch_cfg).expect_err("mismatched expected onion");
        assert_eq!(err.exit_code(), EX_CONFIG);
        assert!(matches!(err, KeyError::IdentityMismatch { .. }));
        let after = fs::read(&priv_path).unwrap();
        assert_eq!(after, before);

        fs::set_permissions(&priv_path, fs::Permissions::from_mode(0o644)).unwrap();
        let match_cfg = existing_cfg(mismatch_dir, &created.onion);
        let err = verify_identity(&match_cfg).expect_err("wrong permission");
        assert_eq!(err.exit_code(), EX_CONFIG);
        assert!(matches!(err, KeyError::WrongPermission { .. }));
        assert_eq!(fs::read(&priv_path).unwrap(), after);
    }
}
