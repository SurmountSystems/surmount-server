//! Local host key provisioning. Private keys never leave this host.
//!
//! Throwaway dest temp directories only. Never copy per-host keys.
//! Never write under `/nix/store`. Never follow dest symlinks.

pub mod config;
pub mod error;
pub mod generate;
pub mod store;
pub mod types;

pub use config::load_config;
pub use error::{EX_CONFIG, HostKeysError};
pub use generate::{GeneratedKey, generate_key};
pub use store::{copy_private_to_peer, ensure_keys, rotate_key, show_public};
pub use types::{
    Algorithm, DEFAULT_CONFIG_PATH, DIR_MODE, HostKeysConfig, KeySpec, PRIVATE_FILE_MODE,
    PUBLIC_FILE_MODE, PublicRecord, hex_encode, looks_like_private_key_material,
    refuse_forbidden_dest,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    fn mode_of(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    fn spec(name: &str, service: &str, algorithm: Algorithm) -> KeySpec {
        KeySpec {
            name: name.to_string(),
            service: service.to_string(),
            algorithm,
            private_file: format!("{name}.priv"),
            public_file: format!("{name}.pub"),
        }
    }

    fn temp_config(keys: Vec<KeySpec>) -> (tempfile::TempDir, HostKeysConfig) {
        let dir = tempfile::tempdir().expect("throwaway dest temp dir");
        let secrets_root = dir.path().join("secrets");
        let cfg = HostKeysConfig { secrets_root, keys };
        (dir, cfg)
    }

    fn assert_public_only(text: &str, private_bytes: &[u8]) {
        assert!(
            !looks_like_private_key_material(text),
            "output looked like private key material: {text}"
        );
        assert!(!text.contains("BEGIN PRIVATE"));
        assert!(!text.contains("age-secret-key-1"));
        let priv_hex = hex_encode(private_bytes);
        assert!(
            !text.to_ascii_lowercase().contains(&priv_hex),
            "output contained private hex"
        );
    }

    /// Spec 4.6 / docs/PG-HA.md: repeated ensure preserves keys; modes
    /// are exact; printed output is public material only.
    #[test]
    fn host_keys_idempotent_and_local() {
        let (_dir, cfg) = temp_config(vec![
            spec("identity", "online-requests", Algorithm::Ed25519),
            spec("object-x25519", "object-wrap", Algorithm::X25519),
            spec("object-kem", "object-wrap", Algorithm::MlKem768),
            spec("tls-interlink", "interlink", Algorithm::TlsP256),
        ]);

        let first = ensure_keys(&cfg).expect("first ensure");
        assert_eq!(first.len(), 4);
        for rec in &first {
            assert_eq!(rec.status, "created");
            assert!(!rec.public_hex.is_empty());
            assert!(rec.previous_public_hex.is_none());
            let line = rec.to_json_line().expect("public json");
            let priv_path = cfg.private_path(cfg.find(&rec.name).unwrap());
            let private = fs::read(&priv_path).unwrap();
            assert_public_only(&line, &private);
            assert_eq!(mode_of(&priv_path), PRIVATE_FILE_MODE);
            assert_eq!(
                mode_of(&cfg.public_path(cfg.find(&rec.name).unwrap())),
                PUBLIC_FILE_MODE
            );
            assert_eq!(
                mode_of(&cfg.service_dir(cfg.find(&rec.name).unwrap())),
                DIR_MODE
            );
        }
        assert_eq!(mode_of(&cfg.secrets_root), DIR_MODE);

        let mut first_priv = Vec::new();
        let mut first_pub = Vec::new();
        for spec in &cfg.keys {
            first_priv.push(fs::read(cfg.private_path(spec)).unwrap());
            first_pub.push(fs::read_to_string(cfg.public_path(spec)).unwrap());
        }

        let second = ensure_keys(&cfg).expect("second ensure");
        assert_eq!(second.len(), 4);
        for (i, rec) in second.iter().enumerate() {
            assert_eq!(rec.status, "exists");
            assert_eq!(rec.public_hex, first[i].public_hex);
            let priv_now = fs::read(cfg.private_path(&cfg.keys[i])).unwrap();
            assert_eq!(priv_now, first_priv[i], "ensure must not overwrite private");
            let pub_now = fs::read_to_string(cfg.public_path(&cfg.keys[i])).unwrap();
            assert_eq!(pub_now, first_pub[i]);
            assert_eq!(mode_of(&cfg.private_path(&cfg.keys[i])), PRIVATE_FILE_MODE);
            assert_eq!(mode_of(&cfg.public_path(&cfg.keys[i])), PUBLIC_FILE_MODE);
        }

        let shown = show_public(&cfg, "identity").expect("public");
        let shown_json = shown.to_json_line().unwrap();
        assert_public_only(&shown_json, &first_priv[0]);
        assert_eq!(shown.public_hex, first[0].public_hex);

        match copy_private_to_peer(&cfg) {
            Ok(bytes) => panic!(
                "copy_private_to_peer must not return private bytes (got {} bytes)",
                bytes.len()
            ),
            Err(e) => {
                let s = e.to_string();
                assert!(!looks_like_private_key_material(&s));
                assert!(s.contains("never leave this host"));
            }
        }

        let rotated = rotate_key(&cfg, "identity").expect("rotate");
        assert_eq!(rotated.status, "rotated");
        assert_ne!(rotated.public_hex, first[0].public_hex);
        assert_eq!(
            rotated.previous_public_hex.as_deref(),
            Some(first[0].public_hex.as_str())
        );
        let after_rotate = fs::read(cfg.private_path(cfg.find("identity").unwrap())).unwrap();
        assert_ne!(after_rotate, first_priv[0]);
        let rotate_json = rotated.to_json_line().unwrap();
        assert_public_only(&rotate_json, &after_rotate);
        assert_public_only(&rotate_json, &first_priv[0]);

        let third = ensure_keys(&cfg).expect("ensure after rotate");
        let ident = third.iter().find(|r| r.name == "identity").unwrap();
        assert_eq!(ident.status, "exists");
        assert_eq!(ident.public_hex, rotated.public_hex);
        assert_eq!(
            ident.previous_public_hex.as_deref(),
            Some(first[0].public_hex.as_str())
        );

        let store_cfg = HostKeysConfig {
            secrets_root: PathBuf::from("/nix/store/surmount-host-keys-must-refuse"),
            keys: vec![spec("identity", "online-requests", Algorithm::Ed25519)],
        };
        let err = ensure_keys(&store_cfg).expect_err("must refuse /nix/store");
        assert!(err.to_string().contains("/nix/store"));

        let link_dir = tempfile::tempdir().expect("symlink fixture");
        let real = link_dir.path().join("real");
        fs::create_dir(&real).unwrap();
        let link = link_dir.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let link_cfg = HostKeysConfig {
            secrets_root: link,
            keys: vec![spec("identity", "online-requests", Algorithm::Ed25519)],
        };
        let err = ensure_keys(&link_cfg).expect_err("must refuse symlink dest");
        assert!(err.to_string().contains("symlink"));
    }

    #[test]
    fn generated_key_debug_redacts_private() {
        let key = generate_key(Algorithm::Ed25519).unwrap();
        let debug = format!("{key:?}");
        assert!(debug.contains("<redacted>"));
        assert_public_only(&debug, key.private.as_slice());
    }

    #[test]
    fn nix_generated_config_loads() {
        let dir = tempfile::tempdir().unwrap();
        let key_dir = dir.path().join("keys");
        let path = dir.path().join("host-keys.json");
        let body = serde_json::json!({
            "key_dir": key_dir,
            "never_overwrite": true,
            "algorithms": [
                {"name": "identity", "alg": "ed25519", "purpose": "online-requests"},
                {"name": "manifest", "alg": "slh-dsa-sha2-128s", "purpose": "durable-manifests"},
                {"name": "tls-interlink", "alg": "tls", "purpose": "interlink"}
            ]
        });
        fs::write(&path, serde_json::to_vec(&body).unwrap()).unwrap();
        let cfg = load_config(&path).expect("nix generatedConfig");
        assert_eq!(cfg.secrets_root, key_dir);
        assert_eq!(cfg.keys.len(), 3);
        assert_eq!(cfg.keys[0].algorithm, Algorithm::Ed25519);
        assert_eq!(cfg.keys[1].algorithm, Algorithm::SlhDsaSha2_128s);
        assert_eq!(cfg.keys[2].algorithm, Algorithm::TlsP256);
    }
}
