//! Heartwood spec 7.2 crate contracts for `surmount-mail-import`.
//! Fixture Maildir only. Never opens `/var/lib/stalwart-mail/db`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_mail_import::{
    BLOB_ENCRYPTION_OWNER_CRATE, BLOB_IMPORT_STAGES, LIVE_DB, mailbox_digest,
    mailbox_records_from_maildir, next_blob_stage, planned_stalwart_cli_invokes_import,
    refuse_live_store, stalwart_cli_query_args,
};

fn temp_dir(label: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!(
        "surmount-mail-import-hw72-{}-{}-{}",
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

/// Never calls `stalwart-cli import`.
#[test]
fn never_stalwart_cli_import() {
    let args = stalwart_cli_query_args("hunter@surmount.systems");
    assert!(
        !planned_stalwart_cli_invokes_import(&args),
        "planned stalwart-cli argv must not contain import: {args:?}"
    );
    assert!(args.iter().any(|a| a == "query"));
    assert!(args.iter().any(|a| a == "Account"));
    assert!(!args.iter().any(|a| a == "import"));
}

/// Fixture mailbox records match exactly on a second walk.
#[test]
fn maildir_fixture_lossless() {
    let root = temp_dir("maildir");
    fs::create_dir_all(root.join("cur")).unwrap();
    fs::create_dir_all(root.join("new")).unwrap();
    fs::create_dir_all(root.join(".Sent").join("cur")).unwrap();
    fs::write(root.join("cur").join("msg1:2,S"), b"From: a\n\nbody1\n").unwrap();
    fs::write(root.join("new").join("msg2"), b"From: b\n\nbody2\n").unwrap();
    fs::write(
        root.join(".Sent").join("cur").join("msg3:2,S"),
        b"From: c\n\nsent\n",
    )
    .unwrap();
    let first = mailbox_records_from_maildir(&root).unwrap();
    assert_eq!(first.len(), 3);
    assert!(
        first
            .iter()
            .any(|r| r.folder == "INBOX" && r.name.starts_with("msg1"))
    );
    assert!(first.iter().any(|r| r.folder == "Sent"));
    let digest = mailbox_digest(&first);
    let second = mailbox_records_from_maildir(&root).unwrap();
    assert_eq!(mailbox_digest(&second), digest);
    assert_eq!(first, second);
}

/// First import all blobs into PostgreSQL, then copy to Carbonado.
#[test]
fn blob_import_postgres_then_carbonado() {
    assert_eq!(BLOB_IMPORT_STAGES, &["postgresql", "carbonado"]);
    assert_eq!(BLOB_ENCRYPTION_OWNER_CRATE, "surmount-stalwart-ops");
    assert_eq!(next_blob_stage(&[]), Some("postgresql"));
    assert_eq!(next_blob_stage(&["postgresql"]), Some("carbonado"));
    assert_eq!(next_blob_stage(&["postgresql", "carbonado"]), None);
    assert_ne!(next_blob_stage(&[]), Some("carbonado"));
}

#[test]
fn refuse_live_db() {
    let err = refuse_live_store(Path::new(LIVE_DB)).unwrap_err();
    assert!(err.message.contains(LIVE_DB));
}
