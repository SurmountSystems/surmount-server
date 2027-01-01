//! Same-host migration of an existing onion identity.
//!
//! Moves local Arti identity files into the isolated per-service keystore.
//! Never exports private material. Never copies private keys to another host.
//! surmount-2 generates its own identities and must not receive a migrate.

use std::fs;
use std::path::{Path, PathBuf};

use crate::identity::verify_identity;
use crate::keystore::{
    self, hostname_path, load_public_at, mkdir_hss, next_hostname_path, next_private_path,
    next_public_path, private_path, public_path, remove_if_exists,
};
use crate::types::{
    IdentityMode, KeyError, NodeId, PublicIdentity, ServiceKeyConfig,
    looks_like_private_key_material,
};

/// Move an existing identity within this host and preserve the onion address.
pub fn migrate_local(config: &ServiceKeyConfig) -> Result<PublicIdentity, KeyError> {
    config.check()?;
    if config.node == NodeId::Surmount2 {
        return Err(KeyError::Forbidden {
            detail: "migrate-local stays on the originating host; surmount-2 generates its own identities"
                .to_string(),
        });
    }
    if config.identity.mode != IdentityMode::MigrateLocal
        && config.identity.mode != IdentityMode::Existing
    {
        return Err(KeyError::ConfigMissing {
            path: None,
            detail: "migrate-local requires identity.mode migrate-local or existing".to_string(),
        });
    }
    let expected = config.require_expected_onion()?.to_string();
    let nickname = if config.nickname.trim().is_empty() {
        config.service.trim()
    } else {
        config.nickname.trim()
    };
    if nickname.is_empty() {
        return Err(KeyError::ConfigMissing {
            path: None,
            detail: "service nickname is empty".to_string(),
        });
    }

    let dest_private = private_path(&config.state_dir, nickname);
    if dest_private.is_file() {
        let identity = verify_identity(config)?;
        if identity.onion != expected {
            return Err(KeyError::IdentityMismatch {
                service: config.service.clone(),
                expected,
                actual: identity.onion,
            });
        }
        refuse_private(&identity)?;
        return Ok(identity);
    }

    let source = find_source(config, nickname)?;
    if source == dest_private {
        let identity = verify_identity(config)?;
        refuse_private(&identity)?;
        return Ok(identity);
    }

    mkdir_hss(&config.state_dir, nickname)?;
    let dest_public = public_path(&config.state_dir, nickname);
    let dest_host = hostname_path(&config.state_dir, nickname);
    let source_dir = source
        .parent()
        .ok_or_else(|| KeyError::Io {
            path: Some(source.clone()),
            detail: "source identity has no parent".to_string(),
        })?
        .to_path_buf();

    let loaded = load_public_at(&source).map_err(|e| attach_service(e, &config.service))?;
    if loaded.onion != expected {
        return Err(KeyError::IdentityMismatch {
            service: config.service.clone(),
            expected,
            actual: loaded.onion,
        });
    }

    let copy_result = (|| {
        keystore::copy_file_atomic(&source, &dest_private, 0o600)?;
        let src_public = source_dir.join(keystore::PUBLIC_FILE);
        if src_public.is_file() {
            keystore::copy_file_atomic(&src_public, &dest_public, 0o644)?;
        }
        let src_host = source_dir.join(keystore::HOSTNAME_FILE);
        if src_host.is_file() {
            keystore::copy_file_atomic(&src_host, &dest_host, 0o644)?;
        }
        Ok::<(), KeyError>(())
    })();

    if let Err(err) = copy_result {
        restore_dest(&dest_private, &dest_public, &dest_host);
        return Err(err);
    }

    let identity = match verify_identity(config) {
        Ok(id) => id,
        Err(err) => {
            restore_dest(&dest_private, &dest_public, &dest_host);
            return Err(err);
        }
    };
    if identity.onion != expected {
        restore_dest(&dest_private, &dest_public, &dest_host);
        return Err(KeyError::IdentityMismatch {
            service: config.service.clone(),
            expected,
            actual: identity.onion,
        });
    }
    refuse_private(&identity)?;

    if source != dest_private {
        let _ = remove_if_exists(&source);
        let _ = remove_if_exists(&source_dir.join(keystore::PUBLIC_FILE));
        let _ = remove_if_exists(&source_dir.join(keystore::HOSTNAME_FILE));
    }
    Ok(identity)
}

fn restore_dest(private: &Path, public: &Path, host: &Path) {
    let _ = fs::remove_file(private);
    let _ = fs::remove_file(public);
    let _ = fs::remove_file(host);
}

fn find_source(config: &ServiceKeyConfig, nickname: &str) -> Result<PathBuf, KeyError> {
    let legacy = config
        .identity
        .legacy_nickname
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(nickname);
    for dir in candidate_hss_dirs(config, nickname, legacy) {
        let path = dir.join(keystore::PRIVATE_FILE);
        if path.is_file() {
            return Ok(path);
        }
    }
    Err(KeyError::IdentityMissing {
        service: config.service.clone(),
        detail: "no same-host source identity for migrate-local".to_string(),
    })
}

fn candidate_hss_dirs(config: &ServiceKeyConfig, nickname: &str, legacy: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut push = |dir: PathBuf| {
        if !out.contains(&dir) {
            out.push(dir);
        }
    };
    push(keystore::hss_dir(&config.state_dir, nickname));
    if legacy != nickname {
        push(keystore::hss_dir(&config.state_dir, legacy));
    }
    if let Some(parent) = config.state_dir.parent() {
        push(keystore::hss_dir(&parent.join("onion-service"), legacy));
        push(keystore::hss_dir(&parent.join("onion-service"), nickname));
    }
    if let Some(svc_dir) = config.state_dir.parent()
        && let Some(arti_services) = svc_dir.parent()
        && let Some(root) = arti_services.parent()
    {
        let old = root.join("arti").join("onion-service");
        push(keystore::hss_dir(&old, legacy));
        push(keystore::hss_dir(&old, nickname));
    }
    let _ = next_private_path(&config.state_dir, nickname);
    let _ = next_public_path(&config.state_dir, nickname);
    let _ = next_hostname_path(&config.state_dir, nickname);
    out
}

fn refuse_private(identity: &PublicIdentity) -> Result<(), KeyError> {
    let json = serde_json::to_string(identity).map_err(|e| KeyError::Io {
        path: None,
        detail: format!("public identity json: {e}"),
    })?;
    if looks_like_private_key_material(&json) {
        return Err(KeyError::Forbidden {
            detail: "migrate-local refused to export private material".to_string(),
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
    use crate::identity::ensure_identity;
    use crate::types::{EX_CONFIG, IdentitySpec, ServiceAccess};
    use std::collections::BTreeMap;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(label: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "onion-keys-1b1-migrate-{label}-{}-{}",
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
            clearnet_hosts: vec![],
            listeners: vec![],
        }
    }

    #[test]
    fn onion_local_migration_preserves_address() {
        let root = temp_root("preserve");
        let legacy_state = root.join("arti").join("onion-service");
        let dest_state = root.join("arti-services").join("mail-smtp").join("state");
        let mut source_cfg = bootstrap_cfg(legacy_state.clone());
        source_cfg.identity.legacy_nickname = Some("mail-smtp".to_string());
        let created = ensure_identity(&source_cfg).expect("legacy identity");
        let source_private = private_path(&legacy_state, "mail-smtp");
        assert!(source_private.is_file());
        let source_bytes = fs::read(&source_private).expect("source bytes");

        let mut dest_cfg = bootstrap_cfg(dest_state.clone());
        dest_cfg.identity.mode = IdentityMode::MigrateLocal;
        dest_cfg.identity.expected_onion = Some(created.onion.clone());
        dest_cfg.identity.legacy_nickname = Some("mail-smtp".to_string());

        let migrated = migrate_local(&dest_cfg).expect("migrate-local");
        assert_eq!(migrated.onion, created.onion);
        assert_eq!(migrated.public_ed25519, created.public_ed25519);
        let json = serde_json::to_string(&migrated).expect("json");
        assert!(!looks_like_private_key_material(&json));
        assert!(!json.contains("BEGIN"));
        let dest_private = private_path(&dest_state, "mail-smtp");
        assert!(dest_private.is_file());
        assert_eq!(fs::read(&dest_private).unwrap(), source_bytes);
        assert!(
            !source_private.exists(),
            "source private key must be moved, not left as a second publisher"
        );

        let other_host = root.join("surmount-2-state");
        fs::create_dir_all(&other_host).unwrap();
        assert!(
            !other_host.join(keystore::PRIVATE_FILE).exists(),
            "private key must not appear on another host"
        );
        assert!(
            fs::read_dir(&other_host).unwrap().next().is_none()
                || fs::read_dir(&other_host).unwrap().all(|e| !e
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .contains("ed25519")),
            "no identity files on the other host"
        );

        let again = migrate_local(&dest_cfg).expect("idempotent migrate");
        assert_eq!(again.onion, created.onion);

        dest_cfg.node = NodeId::Surmount2;
        let refuse = migrate_local(&dest_cfg).expect_err("never move private keys to surmount-2");
        assert!(matches!(refuse, KeyError::Forbidden { .. }));
        assert!(!private_path(&other_host, "mail-smtp").exists());

        let missing_dir = root.join("arti-services").join("empty").join("state");
        fs::create_dir_all(&missing_dir).unwrap();
        let mut missing = dest_cfg;
        missing.node = NodeId::Surmount1;
        missing.state_dir = missing_dir.clone();
        missing.identity.expected_onion = Some(created.onion.clone());
        let err = migrate_local(&missing).expect_err("missing source");
        assert_eq!(err.exit_code(), EX_CONFIG);
        assert!(matches!(err, KeyError::IdentityMissing { .. }));
        assert!(!private_path(&missing_dir, "mail-smtp").exists());
    }
}
