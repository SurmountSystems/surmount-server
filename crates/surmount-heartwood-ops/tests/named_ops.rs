//! Named Heartwood ops contract tests (spec 5.3, 5.4, 5.6).
//! Tests use tempfile. Live host keys are never read or written.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::Command;

use surmount_heartwood_ops::{
    DEFAULT_RADICLE_KEY_PATH, LEGACY_PROTOCOL_VERSION, OpsError, PeerAuth, REQUIRED_ALPN,
    RepoRecord, SECURE_PROTOCOL_VERSION, TransportPolicy, Visibility, accept_transport,
    check_key_file, copy_key_between_hosts, import_sqlite, init_key, inventory_for, object_for,
    outbound_via_socks, private_seeding_permitted, rebuild_metadata, restore,
};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_surmount-heartwood-ops"))
}

fn public_repo() -> RepoRecord {
    RepoRecord {
        rid: "rad:zPublicRepo".to_string(),
        visibility: Visibility::Public,
    }
}

fn private_repo() -> RepoRecord {
    RepoRecord {
        rid: "rad:zPrivateRepo".to_string(),
        visibility: Visibility::Private,
    }
}

/// Unauthorized peers learn neither private inventory nor objects, including over Tor.
#[test]
fn private_repo_requires_authenticated_allowlist() {
    let mut policy = TransportPolicy::default();
    policy.allow_private_repos = true;
    let repos = vec![public_repo(), private_repo()];

    let unauth_direct = PeerAuth::unauthenticated();
    let mut unauth_tor = PeerAuth::unauthenticated();
    unauth_tor.via_socks = true;
    for peer in [&unauth_direct, &unauth_tor] {
        let inv = inventory_for(&policy, peer, &repos);
        assert_eq!(inv, vec!["rad:zPublicRepo".to_string()]);
        assert!(
            !inv.iter().any(|rid| rid.contains("Private")),
            "unauthorized inventory leaked a private rid: {inv:?}"
        );
        let err = object_for(&policy, peer, &private_repo()).unwrap_err();
        assert!(
            matches!(err, OpsError::Unauthenticated),
            "expected Unauthenticated, got {err:?}"
        );
        assert!(object_for(&policy, peer, &public_repo()).is_ok());
    }

    let authed_no = PeerAuth::authenticated_not_allowlisted("nid-unlisted");
    let inv = inventory_for(&policy, &authed_no, &repos);
    assert_eq!(inv, vec!["rad:zPublicRepo".to_string()]);
    assert!(!inv.iter().any(|rid| rid == "rad:zPrivateRepo"));
    assert!(matches!(
        object_for(&policy, &authed_no, &private_repo()),
        Err(OpsError::NotOnAllowlist)
    ));

    let authed_yes = PeerAuth::authenticated_allowlisted("nid-listed");
    let inv = inventory_for(&policy, &authed_yes, &repos);
    assert!(inv.contains(&"rad:zPublicRepo".to_string()));
    assert!(inv.contains(&"rad:zPrivateRepo".to_string()));
    assert!(object_for(&policy, &authed_yes, &private_repo()).is_ok());
}

/// `allowPrivateRepos` defaults to false. Allowlisted peers still do not see private repos.
#[test]
fn allow_private_repos_default_false() {
    let policy = TransportPolicy::default();
    assert!(
        !policy.allow_private_repos,
        "allowPrivateRepos must default to false"
    );
    assert_eq!(policy.required_alpn(), REQUIRED_ALPN);
    assert!(policy.uses_secure_protocol());

    let allowlisted = PeerAuth::authenticated_allowlisted("nid-listed");
    let repos = vec![public_repo(), private_repo()];
    let inv = inventory_for(&policy, &allowlisted, &repos);
    assert_eq!(inv, vec!["rad:zPublicRepo".to_string()]);
    assert!(matches!(
        private_seeding_permitted(&policy),
        Err(OpsError::PrivateReposDisabled)
    ));
    assert!(matches!(
        object_for(&policy, &allowlisted, &private_repo()),
        Err(OpsError::PrivateReposDisabled)
    ));
}

/// init-key writes mode 0600 and does not copy a second host key.
#[test]
fn init_key_writes_0600_and_does_not_copy_a_second_host_key() {
    assert_eq!(
        DEFAULT_RADICLE_KEY_PATH,
        "/var/lib/surmount-heartwood/keys/radicle"
    );

    let host_a = tempfile::tempdir().unwrap();
    let host_b = tempfile::tempdir().unwrap();
    let path_a = host_a.path().join("keys").join("radicle");
    let path_b = host_b.path().join("keys").join("radicle");

    let a = init_key(&path_a, false).expect("host A key");
    let b = init_key(&path_b, false).expect("host B key");
    assert_ne!(
        a.public_hex, b.public_hex,
        "two hosts must generate distinct Node IDs"
    );

    let meta_a = fs::metadata(&path_a).unwrap();
    let meta_b = fs::metadata(&path_b).unwrap();
    assert_eq!(meta_a.mode() & 0o777, 0o600, "host A secret mode");
    assert_eq!(meta_b.mode() & 0o777, 0o600, "host B secret mode");

    let bytes_a = fs::read(&path_a).unwrap();
    let bytes_b = fs::read(&path_b).unwrap();
    assert_ne!(bytes_a, bytes_b, "secret files must not be copies");
    assert!(
        std::str::from_utf8(&bytes_a)
            .unwrap()
            .starts_with(concat!("-----BEGIN ", "OPENSSH PRIVATE KEY-----"))
    );

    let copy_err = copy_key_between_hosts(&path_a, &path_b).unwrap_err();
    assert!(matches!(copy_err, OpsError::NeverCopyPerHostKeys));
    let after = fs::read(&path_b).unwrap();
    assert_eq!(after, bytes_b, "copy attempt must not rewrite host B");

    let from_host = bin()
        .args([
            "init-key",
            "--path",
            path_b.to_str().unwrap(),
            "--from-host",
            path_a.to_str().unwrap(),
        ])
        .output()
        .expect("spawn init-key --from-host");
    assert!(!from_host.status.success(), "CLI --from-host must refuse");
    let stderr = String::from_utf8_lossy(&from_host.stderr);
    assert!(
        stderr.contains("never copied"),
        "stderr should name the copy refusal, got {stderr}"
    );
    assert_eq!(fs::read(&path_b).unwrap(), bytes_b);

    let cli_dir = tempfile::tempdir().unwrap();
    let cli_path = cli_dir.path().join("radicle");
    let cli = bin()
        .args(["init-key", "--path", cli_path.to_str().unwrap()])
        .output()
        .expect("spawn init-key");
    assert!(
        cli.status.success(),
        "init-key CLI failed: {}",
        String::from_utf8_lossy(&cli.stderr)
    );
    let stdout = String::from_utf8_lossy(&cli.stdout);
    assert!(stdout.contains("mode 0600"), "stdout: {stdout}");
    assert!(
        !stdout.contains(concat!("-----BEGIN ", "OPENSSH PRIVATE KEY-----")),
        "CLI must not print the secret"
    );
    let cli_mode = fs::metadata(&cli_path).unwrap().mode() & 0o777;
    assert_eq!(cli_mode, 0o600);
}

/// check-key-file accepts an init-key secret and fails closed on missing or garbage.
#[test]
fn check_key_file_accepts_init_key_and_rejects_missing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("radicle");
    let created = init_key(&path, false).expect("init-key for check-key-file");
    let checked = check_key_file(&path).expect("check-key-file on init-key secret");
    assert_eq!(checked.public_hex, created.public_hex);

    let cli_ok = bin()
        .args(["check-key-file", "--path", path.to_str().unwrap()])
        .output()
        .expect("spawn check-key-file");
    assert!(
        cli_ok.status.success(),
        "check-key-file CLI failed: {}",
        String::from_utf8_lossy(&cli_ok.stderr)
    );
    let stdout = String::from_utf8_lossy(&cli_ok.stdout);
    assert!(stdout.contains("ok "), "stdout: {stdout}");
    assert!(stdout.contains(&created.public_hex), "stdout: {stdout}");
    assert!(
        !stdout.contains(concat!("-----BEGIN ", "OPENSSH PRIVATE KEY-----")),
        "CLI must not print the secret"
    );

    let missing_path = dir.path().join("missing");
    let missing = check_key_file(&missing_path).unwrap_err();
    assert!(matches!(missing, OpsError::KeyPath(_)));
    let cli_missing = bin()
        .args(["check-key-file", "--path", missing_path.to_str().unwrap()])
        .output()
        .expect("spawn check-key-file missing");
    assert!(
        !cli_missing.status.success(),
        "check-key-file must fail when the path is missing"
    );
    let stderr = String::from_utf8_lossy(&cli_missing.stderr);
    assert!(
        stderr.contains("does not exist"),
        "stderr should name the missing path, got {stderr}"
    );

    let garbage = dir.path().join("garbage");
    fs::write(&garbage, b"not-a-secret\n").unwrap();
    let garbage_err = check_key_file(&garbage).unwrap_err();
    assert!(matches!(garbage_err, OpsError::Identity(_)));
    let cli_garbage = bin()
        .args(["check-key-file", "--path", garbage.to_str().unwrap()])
        .output()
        .expect("spawn check-key-file garbage");
    assert!(
        !cli_garbage.status.success(),
        "check-key-file must fail on garbage"
    );
}

/// ALPN SURMOUNT-RAD/2 is the handshake. Gossip PROTOCOL_VERSION stays 1.
#[test]
fn handshake_alpn_is_v2_gossip_frame_stays_1() {
    assert_eq!(REQUIRED_ALPN, "SURMOUNT-RAD/2");
    assert_eq!(SECURE_PROTOCOL_VERSION, 2);
    assert_eq!(LEGACY_PROTOCOL_VERSION, 1);
    assert!(accept_transport(Some(REQUIRED_ALPN), SECURE_PROTOCOL_VERSION, false).is_ok());
    assert!(matches!(
        accept_transport(Some(REQUIRED_ALPN), LEGACY_PROTOCOL_VERSION, false),
        Err(OpsError::LegacyProtocolRejected)
    ));
}

#[test]
fn transport_rejects_plaintext_version_one_and_wrong_alpn() {
    assert!(matches!(
        accept_transport(Some(REQUIRED_ALPN), 2, true),
        Err(OpsError::PlaintextRejected)
    ));
    assert!(matches!(
        accept_transport(Some(REQUIRED_ALPN), 1, false),
        Err(OpsError::LegacyProtocolRejected)
    ));
    assert!(matches!(
        accept_transport(Some("radicle/1"), 2, false),
        Err(OpsError::HandshakeFailed(_))
    ));
    assert!(accept_transport(Some(REQUIRED_ALPN), 2, false).is_ok());
}

#[test]
fn import_sqlite_rebuild_and_restore_cli_surface() {
    let missing = import_sqlite(Path::new("/no/such/sqlite-source-dir")).unwrap_err();
    assert!(matches!(missing, OpsError::ImportSourceMissing));

    let src = tempfile::tempdir().unwrap();
    fs::write(src.path().join("node.db"), b"sqlite-stub").unwrap();
    let report = import_sqlite(src.path()).unwrap();
    assert_eq!(report.found, vec!["node.db".to_string()]);
    assert!(!report.postgres_written);

    let storage = tempfile::tempdir().unwrap();
    let rid_dir = storage.path().join("rad:zExample");
    fs::create_dir_all(rid_dir.join("refs/heads")).unwrap();
    fs::create_dir_all(rid_dir.join("objects")).unwrap();
    fs::write(rid_dir.join("HEAD"), "ref: refs/heads/master\n").unwrap();
    fs::write(rid_dir.join("refs/heads/master"), "0".repeat(40) + "\n").unwrap();
    let rebuilt = rebuild_metadata(storage.path()).unwrap();
    assert_eq!(rebuilt.rids, vec!["rad:zExample".to_string()]);
    assert!(rebuilt.refs >= 1);

    let dest = tempfile::tempdir().unwrap();
    let dest_repo = dest.path().join("rad:zExample");
    let empty_manifest = restore("rad:zExample", "   ", &dest_repo).unwrap_err();
    assert!(matches!(empty_manifest, OpsError::RestoreRequiresCarbonado));
    let restored = restore("rad:zExample", "manifest-stub-id", &dest_repo).unwrap();
    assert!(restored.fsck_ok);
    assert!(dest_repo.join("HEAD").is_file() || dest_repo.join("config").is_file());

    let cli_src = bin()
        .args(["import-sqlite", "--source", src.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(cli_src.status.success());

    let cli_rebuild = bin()
        .args([
            "rebuild-metadata",
            "--storage",
            storage.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(cli_rebuild.status.success());

    let cli_restore_dir = tempfile::tempdir().unwrap();
    let cli_restore_path = cli_restore_dir.path().join("restored");
    let cli_restore = bin()
        .args([
            "restore",
            "--rid",
            "rad:zExample",
            "--manifest",
            "manifest-stub-id",
            "--dest",
            cli_restore_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        cli_restore.status.success(),
        "restore CLI: {}",
        String::from_utf8_lossy(&cli_restore.stderr)
    );
}

#[test]
fn socks_has_no_direct_fallback() {
    assert!(outbound_via_socks(true).is_ok());
    assert!(matches!(
        outbound_via_socks(false),
        Err(OpsError::SocksUnavailable { .. })
    ));
}
