//! CLI contracts for wal-archive. Hermetic temp dirs only.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_backup::paths::{ALIAS_TO_HISTORICAL, HISTORICAL_STALWART_PARENT};

fn temp_dir(label: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!(
        "surmount-backup-cli-{}-{}-{}",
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

struct Scratch {
    root: PathBuf,
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn scratch(label: &str) -> Scratch {
    Scratch {
        root: temp_dir(label),
    }
}

fn bin() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_surmount-backup"));
    cmd.env_remove("SURMOUNT_BACKUP_WAL_DIR")
        .env_remove("SURMOUNT_BACKUP_LOCAL_COPY")
        .env_remove("SURMOUNT_BACKUP_RUNNING_DATA_DIR")
        .env_remove("SURMOUNT_BACKUP_REPLICA");
    cmd
}

#[test]
fn wal_archive_is_idempotent() {
    let sc = scratch("idem");
    let src = sc.root.join("src");
    fs::create_dir_all(&src).unwrap();
    let name = "000000010000000000000001";
    fs::write(src.join(name), b"same-bytes\n").unwrap();
    let wal_dir = sc.root.join("wal");
    let local = sc.root.join("unified");
    for _ in 0..2 {
        let out = bin()
            .args([
                "wal-archive",
                "--wal-dir",
                wal_dir.to_str().unwrap(),
                "--local-copy",
                local.to_str().unwrap(),
                src.join(name).to_str().unwrap(),
                name,
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "idempotent wal-archive status={:?} stderr={}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert_eq!(fs::read(wal_dir.join(name)).unwrap(), b"same-bytes\n");
}

#[test]
fn wal_archive_refuses_mismatched_existing_file() {
    let sc = scratch("mismatch");
    let src = sc.root.join("src");
    fs::create_dir_all(&src).unwrap();
    let name = "000000010000000000000001";
    fs::write(src.join(name), b"new-bytes\n").unwrap();
    let wal_dir = sc.root.join("wal");
    fs::create_dir_all(&wal_dir).unwrap();
    fs::write(wal_dir.join(name), b"old-bytes\n").unwrap();
    let local = sc.root.join("unified");
    let out = bin()
        .args([
            "wal-archive",
            "--wal-dir",
            wal_dir.to_str().unwrap(),
            "--local-copy",
            local.to_str().unwrap(),
            src.join(name).to_str().unwrap(),
            name,
        ])
        .output()
        .unwrap();
    assert!(
        !out.status.success(),
        "mismatch must fail closed; stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(fs::read(wal_dir.join(name)).unwrap(), b"old-bytes\n");
}

#[test]
fn wal_archive_cli_refuses_historical_parent() {
    let sc = scratch("hist-cli");
    let src = sc.root.join("src");
    fs::create_dir_all(&src).unwrap();
    let name = "000000010000000000000001";
    fs::write(src.join(name), b"wal\n").unwrap();
    let out = bin()
        .args([
            "wal-archive",
            "--wal-dir",
            HISTORICAL_STALWART_PARENT,
            "--local-copy",
            sc.root.join("unified").to_str().unwrap(),
            src.join(name).to_str().unwrap(),
            name,
        ])
        .output()
        .unwrap();
    assert!(
        !out.status.success(),
        "historical parent dest must fail; stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("historical") || err.contains(HISTORICAL_STALWART_PARENT),
        "stderr: {err}"
    );
}

#[test]
fn wal_archive_cli_refuses_alias_to_historical() {
    let sc = scratch("alias-hist-cli");
    let src = sc.root.join("src");
    fs::create_dir_all(&src).unwrap();
    let name = "000000010000000000000001";
    fs::write(src.join(name), b"wal\n").unwrap();
    let alias_src = sc.root.join("alias-src");
    fs::create_dir_all(alias_src.join("2026-12-12")).unwrap();
    let alias = sc.root.join(ALIAS_TO_HISTORICAL);
    std::os::unix::fs::symlink(&alias_src, &alias).unwrap();
    let out = bin()
        .args([
            "wal-archive",
            "--wal-dir",
            alias.to_str().unwrap(),
            "--local-copy",
            sc.root.join("unified").to_str().unwrap(),
            src.join(name).to_str().unwrap(),
            name,
        ])
        .output()
        .unwrap();
    assert!(
        !out.status.success(),
        "alias-to-historical dest must fail closed; stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("historical")
            || err.contains(HISTORICAL_STALWART_PARENT)
            || err.contains(ALIAS_TO_HISTORICAL),
        "stderr: {err}"
    );
}

#[test]
fn restore_pitr_cli_writes_recovery_signal() {
    let sc = scratch("pitr-cli");
    let base = sc.root.join("base");
    let wal_dir = sc.root.join("wal");
    let dest = sc.root.join("restore");
    fs::create_dir_all(&base).unwrap();
    fs::create_dir_all(&wal_dir).unwrap();
    fs::write(base.join("PG_VERSION"), b"18\n").unwrap();
    fs::write(base.join("backup_manifest"), b"{}\n").unwrap();
    fs::write(
        base.join("postgresql.conf"),
        b"# pg_basebackup verified stub\n",
    )
    .unwrap();
    fs::write(
        wal_dir.join("000000010000000000000001"),
        b"\xd0\x07opaque-wal-segment\n",
    )
    .unwrap();
    let out = bin()
        .args([
            "restore-pitr",
            "--target-time",
            "2026-12-26T00:03:00Z",
            "--dest",
            dest.to_str().unwrap(),
            "--base",
            base.to_str().unwrap(),
            "--wal-dir",
            wal_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "restore-pitr CLI status={:?} stderr={}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        dest.join("recovery.signal").is_file(),
        "restore-pitr must write recovery.signal"
    );
    let auto = fs::read_to_string(dest.join("postgresql.auto.conf")).expect("auto.conf");
    assert!(
        auto.contains("surmount-backup wal-restore %f %p"),
        "restore_command missing: {auto}"
    );
    assert!(
        auto.contains("recovery_target_time = '2026-12-26T00:03:00Z'"),
        "recovery_target_time missing: {auto}"
    );
    assert_eq!(fs::read(dest.join("PG_VERSION")).unwrap(), b"18\n");
    assert!(
        !dest.join("rows.tsv").exists(),
        "restore-pitr must not write TSV rows.tsv"
    );
}

#[test]
fn restore_pitr_cli_refuses_tsv_base() {
    let sc = scratch("pitr-cli-tsv");
    let base = sc.root.join("base");
    let wal_dir = sc.root.join("wal");
    let dest = sc.root.join("restore");
    fs::create_dir_all(&base).unwrap();
    fs::create_dir_all(&wal_dir).unwrap();
    fs::write(base.join("rows.tsv"), "user\tkeep-me\ndoomed\tdelete-me\n").unwrap();
    let out = bin()
        .args([
            "restore-pitr",
            "--target-time",
            "2026-12-26T00:03:00Z",
            "--dest",
            dest.to_str().unwrap(),
            "--base",
            base.to_str().unwrap(),
            "--wal-dir",
            wal_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        !out.status.success(),
        "restore-pitr must refuse TSV rows.tsv as a base backup; stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
}
