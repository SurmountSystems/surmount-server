//! Heartwood spec 7.2 crate contracts for `surmount-stalwart-ops`.
//! Fixture dumps only. Never opens `/var/lib/stalwart-mail/db`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;
use surmount_stalwart_ops::{
    BLOB_KEY_ENV, BlobStoreKind, CARBONADO_NAMESPACE, DEFAULT_MAX_LAG_SECONDS, DEFAULT_PG_PORT,
    DEFAULT_POOL_MAX_CONNECTIONS, DEFAULT_REPLICA_PORT, DkimAlgorithm, EXPORT_FAMILIES,
    KeepCluster, KeepStoreOptions, LIVE_DB, LogicalDump, PgTarget, PostgresStoreOptions,
    QueryClass, QueuedMail, SUBSPACE_K, SUBSPACE_T, TEST_BLOB_KEY, blob_copy, dkim_key_path,
    dkim_selector, dump_contains_private_key_material, encrypt, host_owns_selector,
    import_logical_dump, import_logical_dump_after_interrupt, load_logical_dump,
    logical_dump_digest, published_selectors, refuse_engine_on_legacy_db,
    refuse_live_stalwart_store, restore_blobs_from_carbonado, rollback_import, route_query,
    sanitize_export_dump, signing_plan, verify_carbonado_blobs, write_logical_dump,
};

/// Serializes tests that mutate `SURMOUNT_STALWART_BLOB_KEY`.
static BLOB_KEY_ENV_LOCK: Mutex<()> = Mutex::new(());

struct BlobKeyEnvGuard {
    prev: Option<String>,
}

impl BlobKeyEnvGuard {
    fn lock() -> std::sync::MutexGuard<'static, ()> {
        BLOB_KEY_ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn unset(_lock: &std::sync::MutexGuard<'static, ()>) -> Self {
        let prev = std::env::var(BLOB_KEY_ENV).ok();
        // SAFETY: BLOB_KEY_ENV_LOCK is held for this process-global env key.
        unsafe {
            std::env::remove_var(BLOB_KEY_ENV);
        }
        Self { prev }
    }

    fn set_test_key(_lock: &std::sync::MutexGuard<'static, ()>) -> Self {
        let prev = std::env::var(BLOB_KEY_ENV).ok();
        let value = std::str::from_utf8(TEST_BLOB_KEY).expect("TEST_BLOB_KEY is UTF-8");
        // SAFETY: BLOB_KEY_ENV_LOCK is held for this process-global env key.
        unsafe {
            std::env::set_var(BLOB_KEY_ENV, value);
        }
        Self { prev }
    }

    fn set_empty(_lock: &std::sync::MutexGuard<'static, ()>) -> Self {
        let prev = std::env::var(BLOB_KEY_ENV).ok();
        // SAFETY: BLOB_KEY_ENV_LOCK is held for this process-global env key.
        unsafe {
            std::env::set_var(BLOB_KEY_ENV, "");
        }
        Self { prev }
    }
}

impl Drop for BlobKeyEnvGuard {
    fn drop(&mut self) {
        // SAFETY: BLOB_KEY_ENV_LOCK is held by the caller that constructed this guard.
        unsafe {
            match self.prev.take() {
                Some(value) => std::env::set_var(BLOB_KEY_ENV, value),
                None => std::env::remove_var(BLOB_KEY_ENV),
            }
        }
    }
}

fn temp_dir(label: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!(
        "surmount-stalwart-ops-hw72-{}-{}-{}",
        label,
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

fn fixture_dump() -> LogicalDump {
    LogicalDump {
        mailboxes: json!([{"name": "INBOX", "uid": 1, "flags": ["\\Seen"]}]),
        queue: json!([{"id": "q1", "rcpt": "hunter@example.test"}]),
        attachments: json!([{"blob": "a1", "bytes": 12}]),
        families: EXPORT_FAMILIES.iter().map(|s| (*s).to_string()).collect(),
    }
}

const FAKE_PEM: &str = concat!(
    "-----BEGIN ",
    "PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----\n"
);

/// Typed options render valid config without secrets in the Nix store.
#[test]
fn stalwart_pg_options_render() {
    let pg = PostgresStoreOptions::for_host("surmount-1").unwrap();
    let keep = KeepStoreOptions::two_hosts();
    let rendered = surmount_stalwart_ops::render_typed_plan(&pg, &keep, BlobStoreKind::Carbonado);
    let data = &rendered["dataStore"];
    assert_eq!(data["@type"], "PostgreSql");
    assert_eq!(data["host"], "127.0.0.1");
    assert_eq!(data["port"], DEFAULT_PG_PORT);
    assert_eq!(data["database"], "stalwart");
    assert_eq!(data["authUsername"], "stalwart_surmount_1");
    assert_eq!(data["authSecret"]["@type"], "File");
    assert_eq!(
        data["authSecret"]["filePath"],
        "/run/credentials/stalwart-mail.service/postgresql-password"
    );
    assert_eq!(data["poolMaxConnections"], DEFAULT_POOL_MAX_CONNECTIONS);
    let replicas = &rendered["readReplicas"];
    assert_eq!(replicas[0]["host"], "127.0.0.1");
    assert_eq!(replicas[0]["port"], DEFAULT_REPLICA_PORT);
    assert_eq!(replicas[0]["maxLagSeconds"], DEFAULT_MAX_LAG_SECONDS);
    assert_eq!(rendered["blobStore"]["@type"], "Carbonado");
    assert_eq!(rendered["blobStore"]["namespace"], "stalwart");
    assert_eq!(rendered["blobStore"]["encryption"]["@type"], "Enabled");
    assert_eq!(
        rendered["blobStore"]["encryption"]["algorithm"],
        "hmac-sha256-ctr"
    );
    assert_eq!(rendered["inMemoryStore"]["@type"], "Keep");
    assert_eq!(rendered["inMemoryStore"]["clusterDiscovery"], false);
    assert_eq!(rendered["coordinator"]["@type"], "Default");
    assert!(!surmount_stalwart_ops::rendered_contains_secret(
        &rendered,
        "super-secret-password"
    ));
    let text = rendered.to_string();
    assert!(!dump_contains_private_key_material(&text));
    assert!(!text.contains(concat!("BEGIN ", "PRIVATE KEY")));
    assert_eq!(
        surmount_stalwart_ops::postgres_role_for_host("surmount-2").unwrap(),
        "stalwart_surmount_2"
    );
}

/// Fixture mailbox, queue, and attachments match exactly after migration.
#[test]
fn stalwart_export_import_lossless() {
    let work = temp_dir("lossless");
    let src = work.join("src");
    let dest = work.join("dest");
    let dump = fixture_dump();
    write_logical_dump(&src, &dump).unwrap();
    let loaded = load_logical_dump(&src).unwrap();
    assert_eq!(loaded.mailboxes, dump.mailboxes);
    assert_eq!(loaded.queue, dump.queue);
    assert_eq!(loaded.attachments, dump.attachments);
    let imported = import_logical_dump(&src, &dest).unwrap();
    assert_eq!(imported.mailboxes, dump.mailboxes);
    assert_eq!(imported.queue, dump.queue);
    assert_eq!(imported.attachments, dump.attachments);
    let src_digest = logical_dump_digest(&loaded).unwrap();
    let dest_digest = logical_dump_digest(&imported).unwrap();
    assert_eq!(src_digest, dest_digest);
    assert_eq!(imported.families.len(), EXPORT_FAMILIES.len());
    let nonempty = import_logical_dump(&src, &dest);
    assert!(nonempty.is_err(), "nonempty dest must be rejected");
}

/// Imported database and peer copies contain no source host private keys.
#[test]
fn stalwart_migration_strips_private_keys() {
    let work = temp_dir("sanitize");
    let src = work.join("src");
    let dest = work.join("dest");
    let dump = fixture_dump();
    write_logical_dump(&src, &dump).unwrap();
    fs::write(
        src.join("data").join("dkim.json"),
        json!({
            "privateKey": FAKE_PEM,
            "selector": "stalwart"
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        src.join("registry").join("tls.ndjson"),
        format!("{{\"tlsKey\":{}}}", json!(FAKE_PEM)),
    )
    .unwrap();
    assert!(dump_contains_private_key_material(
        &fs::read_to_string(src.join("data").join("dkim.json")).unwrap()
    ));
    let report = sanitize_export_dump(&src, &dest).unwrap();
    assert!(report.replaced >= 1);
    let dest_dkim = fs::read_to_string(dest.join("data").join("dkim.json")).unwrap();
    assert!(
        !dump_contains_private_key_material(&dest_dkim),
        "sanitized dump still has PEM"
    );
    let src_dkim = fs::read_to_string(src.join("data").join("dkim.json")).unwrap();
    assert!(
        dump_contains_private_key_material(&src_dkim),
        "unsanitized dump must remain on the source tree"
    );
}

/// Mail from each host verifies against that host's published selector.
#[test]
fn stalwart_dkim_selects_local_host() {
    let s1_ed = dkim_selector("surmount-1", DkimAlgorithm::Ed25519).unwrap();
    let s1_rsa = dkim_selector("surmount-1", DkimAlgorithm::Rsa).unwrap();
    let s2_ed = dkim_selector("surmount-2", DkimAlgorithm::Ed25519).unwrap();
    let s2_rsa = dkim_selector("surmount-2", DkimAlgorithm::Rsa).unwrap();
    assert_eq!(s1_ed, "surmount-1-ed25519-202612");
    assert_eq!(s1_rsa, "surmount-1-rsa-202612");
    assert_eq!(s2_ed, "surmount-2-ed25519-202612");
    assert_eq!(s2_rsa, "surmount-2-rsa-202612");
    assert!(host_owns_selector("surmount-1", &s1_ed));
    assert!(host_owns_selector("surmount-1", &s1_rsa));
    assert!(!host_owns_selector("surmount-1", &s2_ed));
    assert!(!host_owns_selector("surmount-1", &s2_rsa));
    assert!(host_owns_selector("surmount-2", &s2_ed));
    assert!(!host_owns_selector("surmount-2", &s1_ed));
    assert_eq!(
        dkim_key_path(DkimAlgorithm::Ed25519),
        "/var/lib/surmount/secrets/mail/dkim/ed25519.pem"
    );
    assert_eq!(
        dkim_key_path(DkimAlgorithm::Rsa),
        "/var/lib/surmount/secrets/mail/dkim/rsa.pem"
    );
    let published = published_selectors("surmount.systems").unwrap();
    assert_eq!(published.len(), 4);
    assert!(
        published
            .iter()
            .any(|p| p.contains("surmount-1-ed25519-202612._domainkey.surmount.systems"))
    );
    let plan = signing_plan("surmount-1", "surmount.systems").unwrap();
    assert_eq!(plan["host"], "surmount-1");
    assert!(!dump_contains_private_key_material(&plan.to_string()));
}

/// Replica serves eligible reads; read-after-write remains consistent.
#[test]
fn stalwart_read_replica_no_enterprise() {
    assert!(!surmount_stalwart_ops::requires_enterprise_license());
    let pg = PostgresStoreOptions::spec_defaults();
    let replicas = surmount_stalwart_ops::render_read_replicas(&pg);
    let text = replicas.to_string();
    assert!(!text.to_ascii_lowercase().contains("enterprise"));
    assert!(!text.to_ascii_lowercase().contains("license"));
    assert_eq!(
        route_query(QueryClass::EligibleRead, 10, 10, 1),
        PgTarget::Replica
    );
    assert_eq!(
        route_query(QueryClass::ReadAfterWrite, 10, 10, 1),
        PgTarget::Primary
    );
    assert_eq!(
        route_query(QueryClass::EligibleRead, 20, 10, 1),
        PgTarget::Primary
    );
    assert_eq!(
        route_query(QueryClass::EligibleRead, 10, 10, 6),
        PgTarget::Primary
    );
    assert_eq!(route_query(QueryClass::Auth, 0, 0, 0), PgTarget::Primary);
    assert_eq!(route_query(QueryClass::Quota, 0, 0, 0), PgTarget::Primary);
    assert_eq!(
        route_query(QueryClass::Submission, 0, 0, 0),
        PgTarget::Primary
    );
}

/// After failover, only the new epoch delivers queued mail.
#[test]
fn stalwart_keep_failover() {
    let mut cluster = KeepCluster::two_hosts();
    assert_eq!(cluster.members.len(), 2);
    assert!(cluster.grants_locks("surmount-1"));
    assert!(!cluster.grants_locks("surmount-2"));
    let mail = QueuedMail {
        id: "m1".into(),
        created_epoch: cluster.epoch,
    };
    assert!(cluster.can_deliver("surmount-1", &mail));
    assert!(!cluster.can_deliver("surmount-2", &mail));
    cluster.failover_to("surmount-2").unwrap();
    assert_eq!(cluster.epoch, 2);
    assert!(cluster.grants_locks("surmount-2"));
    assert!(!cluster.grants_locks("surmount-1"));
    assert!(cluster.can_deliver("surmount-2", &mail));
    assert!(
        !cluster.can_deliver("surmount-1", &mail),
        "old epoch must not deliver after failover"
    );
    let keep = KeepStoreOptions::two_hosts();
    let rendered = surmount_stalwart_ops::render_keep_in_memory_store(&keep);
    assert_eq!(rendered["clusterDiscovery"], false);
    assert_eq!(rendered["hosts"].as_array().map(|a| a.len()), Some(2));
    assert!(!rendered.to_string().contains("clusterSecret"));
}

/// Messages and attachments survive migration, failover, and restore.
#[test]
fn stalwart_carbonado_blob_roundtrip() {
    let lock = BlobKeyEnvGuard::lock();
    let _env = BlobKeyEnvGuard::set_test_key(&lock);
    let work = temp_dir("blobs");
    let src = work.join("pg");
    let carbonado = work.join("carbonado");
    let restored = work.join("restored");
    fs::create_dir_all(src.join("blob").join(SUBSPACE_K)).unwrap();
    fs::create_dir_all(src.join("blob").join(SUBSPACE_T)).unwrap();
    fs::write(src.join("blob").join(SUBSPACE_K).join("id1"), b"link-id1").unwrap();
    fs::write(
        src.join("blob").join(SUBSPACE_T).join("id1"),
        b"body-id1-bytes",
    )
    .unwrap();
    let report = blob_copy(&src, &carbonado).unwrap();
    assert_eq!(report.copied, 2);
    assert_eq!(report.verified, 2);
    assert!(
        carbonado
            .join(CARBONADO_NAMESPACE)
            .join(SUBSPACE_K)
            .join("id1")
            .is_file()
    );
    assert!(
        carbonado
            .join(CARBONADO_NAMESPACE)
            .join(SUBSPACE_T)
            .join("id1")
            .is_file()
    );
    let stored_t = fs::read(
        carbonado
            .join(CARBONADO_NAMESPACE)
            .join(SUBSPACE_T)
            .join("id1"),
    )
    .unwrap();
    assert_ne!(stored_t.as_slice(), b"body-id1-bytes");
    let verified = verify_carbonado_blobs(&src, &carbonado).unwrap();
    assert_eq!(verified, 2);
    let n = restore_blobs_from_carbonado(&carbonado, &restored).unwrap();
    assert_eq!(n, 2);
    assert_eq!(
        fs::read(restored.join("blob").join(SUBSPACE_T).join("id1")).unwrap(),
        b"body-id1-bytes"
    );
    assert_eq!(
        fs::read(restored.join("blob").join(SUBSPACE_K).join("id1")).unwrap(),
        b"link-id1"
    );
}

/// Production encrypt/decrypt must fail closed when `SURMOUNT_STALWART_BLOB_KEY`
/// is unset. Falling back to [`TEST_BLOB_KEY`] is a test-only helper, not a
/// production path.
#[test]
fn stalwart_blob_key_missing_fails_closed() {
    let lock = BlobKeyEnvGuard::lock();
    let _env = BlobKeyEnvGuard::unset(&lock);
    let work = temp_dir("blob-key-missing");
    let src = work.join("pg");
    let carbonado = work.join("carbonado");
    let restored = work.join("restored");
    fs::create_dir_all(src.join("blob").join(SUBSPACE_K)).unwrap();
    fs::create_dir_all(src.join("blob").join(SUBSPACE_T)).unwrap();
    fs::write(src.join("blob").join(SUBSPACE_K).join("id1"), b"link-id1").unwrap();
    fs::write(
        src.join("blob").join(SUBSPACE_T).join("id1"),
        b"body-id1-bytes",
    )
    .unwrap();

    let copy_err = blob_copy(&src, &carbonado).expect_err(
        "blob_copy must fail closed when SURMOUNT_STALWART_BLOB_KEY is unset (must not fall back to TEST_BLOB_KEY)",
    );
    assert!(
        copy_err.message.contains(BLOB_KEY_ENV),
        "encrypt fail-closed error must name {BLOB_KEY_ENV}: {}",
        copy_err.message
    );
    assert!(
        !copy_err
            .message
            .contains("surmount-test-blob-key-32-bytes!"),
        "fail-closed error must not mention TEST_BLOB_KEY: {}",
        copy_err.message
    );
    assert!(
        !carbonado
            .join(CARBONADO_NAMESPACE)
            .join(SUBSPACE_K)
            .join("id1")
            .is_file(),
        "must not write subspace_k when the blob key is missing"
    );
    assert!(
        !carbonado
            .join(CARBONADO_NAMESPACE)
            .join(SUBSPACE_T)
            .join("id1")
            .is_file(),
        "must not write subspace_t ciphertext when the blob key is missing"
    );

    let sealed = encrypt(TEST_BLOB_KEY, b"id1", b"body-id1-bytes").expect("test-only encrypt");
    fs::create_dir_all(carbonado.join(CARBONADO_NAMESPACE).join(SUBSPACE_K)).unwrap();
    fs::create_dir_all(carbonado.join(CARBONADO_NAMESPACE).join(SUBSPACE_T)).unwrap();
    fs::write(
        carbonado
            .join(CARBONADO_NAMESPACE)
            .join(SUBSPACE_K)
            .join("id1"),
        b"link-id1",
    )
    .unwrap();
    fs::write(
        carbonado
            .join(CARBONADO_NAMESPACE)
            .join(SUBSPACE_T)
            .join("id1"),
        &sealed,
    )
    .unwrap();
    let restore_err = restore_blobs_from_carbonado(&carbonado, &restored).expect_err(
        "restore decrypt must fail closed when SURMOUNT_STALWART_BLOB_KEY is unset (must not fall back to TEST_BLOB_KEY)",
    );
    assert!(
        restore_err.message.contains(BLOB_KEY_ENV),
        "decrypt fail-closed error must name {BLOB_KEY_ENV}: {}",
        restore_err.message
    );
    assert!(
        !restored.join("blob").join(SUBSPACE_K).join("id1").is_file(),
        "must not write restored subspace_k when the blob key is missing"
    );
    assert!(
        !restored.join("blob").join(SUBSPACE_T).join("id1").is_file(),
        "must not write decrypted subspace_t when the blob key is missing"
    );
}

/// Empty `SURMOUNT_STALWART_BLOB_KEY` is the same fail-closed as unset.
/// Must not fall back to [`TEST_BLOB_KEY`].
#[test]
fn stalwart_blob_key_empty_fails_closed() {
    let lock = BlobKeyEnvGuard::lock();
    let _env = BlobKeyEnvGuard::set_empty(&lock);
    let work = temp_dir("blob-key-empty");
    let src = work.join("pg");
    let carbonado = work.join("carbonado");
    fs::create_dir_all(src.join("blob").join(SUBSPACE_K)).unwrap();
    fs::create_dir_all(src.join("blob").join(SUBSPACE_T)).unwrap();
    fs::write(src.join("blob").join(SUBSPACE_K).join("id1"), b"link-id1").unwrap();
    fs::write(
        src.join("blob").join(SUBSPACE_T).join("id1"),
        b"body-id1-bytes",
    )
    .unwrap();
    let copy_err = blob_copy(&src, &carbonado).expect_err(
        "blob_copy must fail closed when SURMOUNT_STALWART_BLOB_KEY is empty (must not fall back to TEST_BLOB_KEY)",
    );
    assert!(
        copy_err.message.contains(BLOB_KEY_ENV),
        "empty-key fail-closed error must name {BLOB_KEY_ENV}: {}",
        copy_err.message
    );
    assert!(
        !carbonado
            .join(CARBONADO_NAMESPACE)
            .join(SUBSPACE_T)
            .join("id1")
            .is_file(),
        "must not write subspace_t ciphertext when the blob key is empty"
    );
}

#[test]
fn refuse_live_db_and_legacy_engine() {
    let err = refuse_live_stalwart_store(Path::new(LIVE_DB)).unwrap_err();
    assert!(err.message.contains(LIVE_DB));
    let err = refuse_engine_on_legacy_db("1.3.2", Path::new(LIVE_DB)).unwrap_err();
    assert!(err.message.contains("1.3.2") || err.message.contains(LIVE_DB));
}

#[test]
fn malformed_dump_rejected() {
    let work = temp_dir("malformed");
    fs::create_dir_all(work.join("data")).unwrap();
    let err = load_logical_dump(&work).unwrap_err();
    assert!(err.message.contains("missing dump file") || err.message.contains("mailboxes"));
}

#[test]
fn rerun_after_interrupt_and_rollback() {
    let work = temp_dir("interrupt");
    let src = work.join("src");
    let dest = work.join("dest");
    write_logical_dump(&src, &fixture_dump()).unwrap();
    fs::create_dir_all(dest.join("data")).unwrap();
    fs::copy(
        src.join("data").join("mailboxes.json"),
        dest.join("data").join("mailboxes.json"),
    )
    .unwrap();
    let imported = import_logical_dump_after_interrupt(&src, &dest).unwrap();
    assert_eq!(imported.mailboxes, fixture_dump().mailboxes);
    assert_eq!(imported.queue, fixture_dump().queue);
    rollback_import(&dest).unwrap();
    assert!(!dest.exists());
    rollback_import(Path::new(LIVE_DB)).unwrap_err();
}
