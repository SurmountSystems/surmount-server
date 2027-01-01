//! Named Heartwood spec 8.3 / T11 crate contracts. Tests are the spec.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_backup::carbonado_blob::{
    STORED_MAGIC, ensure_generated_envelope_keys, stored_contains_content_key_window,
};
use surmount_backup::chunks::{CHUNK_PLAINTEXT_MAX, chunk_offsets};
use surmount_backup::paths::{
    ALIAS_TO_HISTORICAL, ARCHIVE_COMMAND, HISTORICAL_STALWART_PARENT, is_historical_stalwart_dest,
};
use surmount_backup::pitr::restore_pitr;
use surmount_backup::postgres::{
    POSTGRES_18_GC_ROOT, looks_like_running_data_dir, pg_basebackup_argv, pg_verifybackup_tar_argv,
};
use surmount_backup::run::{
    COVERAGE_STORES, EXCLUDED_STORES, PLAINTEXT_CANARY, backup_run, heartwood_backup,
    heartwood_restore, read_manifest_stores, splora_checkpoint, splora_restore, store_encrypted,
    stored_contains_plaintext_canary, verify_stored,
};
use surmount_backup::wal::{requires_replica, wal_archive};

fn temp_dir(label: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!(
        "surmount-backup-{}-{}-{}",
        std::process::id(),
        label,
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
    ensure_generated_envelope_keys().expect("test envelope public wrap keys");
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

/// Verified pg_basebackup layout (plain format): PG_VERSION plus backup_manifest.
/// Not rows.tsv. Tar format is covered by pg_basebackup_argv (--format=tar writes base.tar).
fn write_pg_base_backup(base: &Path) {
    fs::create_dir_all(base).unwrap();
    fs::write(base.join("PG_VERSION"), b"18\n").unwrap();
    fs::write(base.join("backup_manifest"), b"{}\n").unwrap();
    fs::write(
        base.join("postgresql.conf"),
        b"# pg_basebackup verified stub\n",
    )
    .unwrap();
}

/// Opaque PostgreSQL WAL segment bytes. Not tab-separated INSERT/DELETE TSV.
fn write_opaque_wal(path: &Path, payload: &[u8]) {
    fs::write(path, payload).unwrap();
}

fn git_ok(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "Surmount")
        .env("GIT_AUTHOR_EMAIL", "backup@surmount.systems")
        .env("GIT_COMMITTER_NAME", "Surmount")
        .env("GIT_COMMITTER_EMAIL", "backup@surmount.systems")
        .output()
        .expect("git")
}

/// Serializes env writes for coverage backup_run. dest cargo can use many test threads.
static COVER_ENV: Mutex<()> = Mutex::new(());

fn postgres_bindir() -> PathBuf {
    for key in ["POSTGRES_BINDIR", "SURMOUNT_PG_BINDIR"] {
        if let Ok(d) = std::env::var(key) {
            let p = PathBuf::from(&d);
            if p.join("initdb").is_file() {
                return p;
            }
        }
    }
    let gc = PathBuf::from(POSTGRES_18_GC_ROOT);
    if gc.join("initdb").is_file() {
        return gc;
    }
    if let Ok(path) = std::env::var("PATH") {
        for dir in path.split(':') {
            if Path::new(dir).join("initdb").is_file() {
                return PathBuf::from(dir);
            }
        }
    }
    panic!("initdb not found; set POSTGRES_BINDIR or dest gc-root {POSTGRES_18_GC_ROOT}");
}

struct CoverPg {
    datadir: PathBuf,
    sockdir: PathBuf,
    bindir: PathBuf,
}

impl Drop for CoverPg {
    fn drop(&mut self) {
        if let Some(data) = self.datadir.to_str() {
            let _ = Command::new(self.bindir.join("pg_ctl"))
                .args(["-D", data, "-m", "fast", "stop"])
                .status();
        }
        let _ = fs::remove_dir_all(&self.sockdir);
    }
}

fn start_cover_postgres(sc: &Path) -> CoverPg {
    let bindir = postgres_bindir();
    let sockdir = sc.join("pgsock");
    let datadir = sc.join("pgdata");
    fs::create_dir_all(&sockdir).unwrap();
    let init = Command::new(bindir.join("initdb"))
        .args([
            "--pgdata",
            datadir.to_str().unwrap(),
            "--username",
            "postgres",
            "--auth-local",
            "trust",
            "--auth-host",
            "trust",
            "--encoding",
            "UTF8",
            "--locale",
            "C",
            "--no-sync",
        ])
        .output()
        .expect("initdb");
    assert!(
        init.status.success(),
        "initdb failed: {}",
        String::from_utf8_lossy(&init.stderr)
    );
    let conf = datadir.join("postgresql.conf");
    let mut body = fs::read_to_string(&conf).unwrap();
    body.push_str(&format!(
        "\nlisten_addresses = ''\nport = 55441\nunix_socket_directories = '{}'\nmax_connections = 20\nshared_buffers = 16MB\n",
        sockdir.display()
    ));
    fs::write(&conf, body).unwrap();
    let log = datadir.join("pg.log");
    let start = Command::new(bindir.join("pg_ctl"))
        .args([
            "-D",
            datadir.to_str().unwrap(),
            "-l",
            log.to_str().unwrap(),
            "-w",
            "-t",
            "60",
            "start",
        ])
        .output()
        .expect("pg_ctl start");
    assert!(
        start.status.success(),
        "pg_ctl start failed: stdout={} stderr={} log={}",
        String::from_utf8_lossy(&start.stdout),
        String::from_utf8_lossy(&start.stderr),
        fs::read_to_string(&log).unwrap_or_default()
    );
    CoverPg {
        datadir,
        sockdir,
        bindir,
    }
}

fn seed_git_repo(dir: &Path, blob: &[u8]) {
    fs::create_dir_all(dir).unwrap();
    let init = git_ok(dir, &["init", "-b", "main"]);
    assert!(
        init.status.success(),
        "git init: {}",
        String::from_utf8_lossy(&init.stderr)
    );
    fs::write(dir.join("README"), blob).unwrap();
    assert!(git_ok(dir, &["add", "README"]).status.success());
    assert!(
        git_ok(dir, &["commit", "-m", "seed"]).status.success(),
        "git commit failed"
    );
}

fn write_regular_store(dir: &Path, name: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("blob"), format!("{name}-bytes\n").as_bytes()).unwrap();
}

struct CoverEnv {
    saved: Vec<(&'static str, Option<String>)>,
}

impl CoverEnv {
    fn set(pairs: &[(&'static str, String)]) -> Self {
        let saved = pairs
            .iter()
            .map(|(k, _)| (*k, std::env::var(k).ok()))
            .collect();
        for (k, v) in pairs {
            // SAFETY: COVER_ENV mutex is held for the whole backup_run.
            unsafe { std::env::set_var(k, v) };
        }
        Self { saved }
    }
}

impl Drop for CoverEnv {
    fn drop(&mut self) {
        for (k, old) in &self.saved {
            match old {
                Some(v) => unsafe { std::env::set_var(k, v) },
                None => unsafe { std::env::remove_var(k) },
            }
        }
    }
}

#[test]
fn archive_command_is_wal_archive_percent_p_percent_f() {
    assert_eq!(ARCHIVE_COMMAND, "surmount-backup wal-archive %p %f");
    let out = bin().arg("--help").output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        text.contains("wal-archive %p %f"),
        "help must list archive_command argv wal-archive %p %f: {text}"
    );
}

#[test]
fn wal_archive_subcommand_exists() {
    let sc = scratch("wal-sub");
    let src = sc.root.join("pg_wal");
    fs::create_dir_all(&src).unwrap();
    let wal_name = "000000010000000000000001";
    fs::write(src.join(wal_name), b"WALBYTES-ONE\n").unwrap();
    let wal_dir = sc.root.join("wal");
    let local = sc.root.join("unified");
    let out = bin()
        .args([
            "wal-archive",
            "--wal-dir",
            wal_dir.to_str().unwrap(),
            "--local-copy",
            local.to_str().unwrap(),
            src.join(wal_name).to_str().unwrap(),
            wal_name,
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "wal-archive must exist and store WAL; status={:?} stdout={} stderr={}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stored = fs::read(wal_dir.join(wal_name)).expect("WAL in archive dir");
    assert_eq!(stored, b"WALBYTES-ONE\n");
    let uploaded = fs::read(local.join("wal").join(wal_name)).expect("WAL in local copy");
    assert_eq!(uploaded, b"WALBYTES-ONE\n");
}

#[test]
fn pg_basebackup_argv_includes_tar_and_stream() {
    let argv = pg_basebackup_argv();
    assert!(
        argv.contains(&"--format=tar"),
        "pg_basebackup argv must include --format=tar so the backup is base.tar: {argv:?}"
    );
    assert!(
        argv.contains(&"--wal-method=stream"),
        "pg_basebackup argv must include --wal-method=stream: {argv:?}"
    );
    let vargv = pg_verifybackup_tar_argv();
    assert!(
        vargv.contains(&"--no-parse-wal"),
        "pg_verifybackup tar argv must include --no-parse-wal (PostgreSQL 18): {vargv:?}"
    );
    assert_eq!(
        vargv,
        ["-F", "t", "--no-parse-wal"],
        "quoted pg_verifybackup tar argv after the program, dest dir follows"
    );
}

#[test]
fn postgres_18_tools_from_dest_gc_root() {
    let bindir = postgres_bindir();
    for name in [
        "pg_basebackup",
        "pg_verifybackup",
        "initdb",
        "pg_ctl",
        "postgres",
        "psql",
    ] {
        assert!(
            bindir.join(name).is_file(),
            "PostgreSQL 18 {name} missing in {} (set POSTGRES_BINDIR or dest gc-root {})",
            bindir.display(),
            POSTGRES_18_GC_ROOT
        );
    }
    let out = Command::new(bindir.join("postgres"))
        .arg("--version")
        .output()
        .expect("postgres --version");
    let banner = String::from_utf8_lossy(&out.stdout);
    assert!(
        banner.contains(" 18.") || banner.contains(" 18\n") || banner.contains("(PostgreSQL) 18"),
        "need PostgreSQL 18, got {banner:?} from {}",
        bindir.display()
    );
}

#[test]
fn backup_pitr_recovers_before_deletion() {
    let sc = scratch("pitr");
    let base = sc.root.join("base");
    let wal_dir = sc.root.join("wal");
    let dest = sc.root.join("restore");
    write_pg_base_backup(&base);
    fs::create_dir_all(&wal_dir).unwrap();
    write_opaque_wal(
        &wal_dir.join("000000010000000000000001"),
        b"\xd0\x07opaque-wal-before-delete\n",
    );
    write_opaque_wal(
        &wal_dir.join("000000010000000000000002"),
        b"\xd0\x07opaque-wal-after-delete\n",
    );

    restore_pitr("2026-12-26T00:03:00Z", &dest, &base, &wal_dir, None)
        .expect("restore-pitr of a pg_basebackup (PG_VERSION / base.tar), not TSV");

    assert!(
        dest.join("PG_VERSION").is_file(),
        "restore must unwrap a PostgreSQL base backup, not rows.tsv"
    );
    assert!(
        !dest.join("rows.tsv").exists(),
        "restore must not write TSV rows.tsv"
    );
    let auto = fs::read_to_string(dest.join("postgresql.auto.conf")).expect("recovery settings");
    assert!(
        auto.contains("recovery_target_time = '2026-12-26T00:03:00Z'"),
        "recovery_target_time missing: {auto}"
    );
    assert!(
        auto.contains("surmount-backup wal-restore %f %p"),
        "restore_command missing: {auto}"
    );
    assert!(
        dest.join("recovery.signal").is_file(),
        "recovery.signal must be written so a row deleted after target time must be recovered"
    );
}

#[test]
fn restore_pitr_refuses_tsv_as_wal() {
    let sc = scratch("tsv-refuse");
    let base = sc.root.join("base");
    let wal_dir = sc.root.join("wal");
    let dest = sc.root.join("restore");
    fs::create_dir_all(&base).unwrap();
    fs::create_dir_all(&wal_dir).unwrap();
    fs::write(base.join("rows.tsv"), b"user\tkeep-me\n").unwrap();
    write_opaque_wal(&wal_dir.join("000000010000000000000001"), b"\xd0\x07wal\n");
    let err = restore_pitr("2026-12-26T00:03:00Z", &dest, &base, &wal_dir, None)
        .expect_err("TSV rows.tsv is not a PostgreSQL base backup");
    assert!(
        err.message.contains("TSV") || err.message.contains("not PostgreSQL"),
        "must refuse TSV as WAL: {err}"
    );
    assert!(!dest.join("recovery.signal").exists());
}

#[test]
fn backup_covers_every_enabled_store() {
    let _env_lock = COVER_ENV.lock().expect("cover env lock");
    let sc = scratch("cover");
    let dest = sc.root.join("unified");
    let carbonado = sc.root.join("carbonado");
    let splora = sc.root.join("splora");
    let heartwood = sc.root.join("heartwood");
    let git_bolt = sc.root.join("git-bolt");
    let cold = sc.root.join("stalwart-cold");
    let vw = sc.root.join("vw-attach");
    let ui = sc.root.join("mgmt-ui");
    let bus = sc.root.join("bus-relay");
    let sites = sc.root.join("static-sites");

    let obj = carbonado.join("ns").join("objects").join("aa");
    fs::create_dir_all(&obj).unwrap();
    fs::write(obj.join("cafef00d"), b"SURMOUNT-COBJ1-fixture\n").unwrap();

    fs::create_dir_all(splora.join("sst")).unwrap();
    fs::write(
        splora.join("sst").join("000001.sst"),
        b"live-sst-must-not-copy",
    )
    .unwrap();
    fs::write(splora.join("TIP"), b"tip-v1\n").unwrap();
    fs::write(splora.join("CHECKPOINT"), b"tip-v1-checkpoint\n").unwrap();

    seed_git_repo(&heartwood, b"heartwood-cover\n");
    seed_git_repo(&git_bolt, b"git-bolt-cover\n");
    write_regular_store(&cold, "stalwart-cold");
    write_regular_store(&vw, "vaultwarden-attachments");
    write_regular_store(&ui, "management-ui");
    write_regular_store(&bus, "bus-relay");
    write_regular_store(&sites, "static-sites");

    let pg = start_cover_postgres(&sc.root);
    let _env = CoverEnv::set(&[
        ("PGHOST", pg.sockdir.to_string_lossy().into_owned()),
        ("PGPORT", "55441".into()),
        ("PGUSER", "postgres".into()),
        (
            "SURMOUNT_BACKUP_CARBONADO_DIR",
            carbonado.to_string_lossy().into_owned(),
        ),
        (
            "SURMOUNT_BACKUP_SPLORA_DIR",
            splora.to_string_lossy().into_owned(),
        ),
        (
            "SURMOUNT_BACKUP_HEARTWOOD_DIR",
            heartwood.to_string_lossy().into_owned(),
        ),
        (
            "SURMOUNT_BACKUP_GIT_BOLT_DIR",
            git_bolt.to_string_lossy().into_owned(),
        ),
        (
            "SURMOUNT_BACKUP_STALWART_COLD_DIR",
            cold.to_string_lossy().into_owned(),
        ),
        (
            "SURMOUNT_BACKUP_VAULTWARDEN_ATTACHMENTS_DIR",
            vw.to_string_lossy().into_owned(),
        ),
        (
            "SURMOUNT_BACKUP_MANAGEMENT_UI_DIR",
            ui.to_string_lossy().into_owned(),
        ),
        (
            "SURMOUNT_BACKUP_BUS_RELAY_DIR",
            bus.to_string_lossy().into_owned(),
        ),
        (
            "SURMOUNT_BACKUP_STATIC_SITES_DIR",
            sites.to_string_lossy().into_owned(),
        ),
    ]);

    let id = backup_run(&dest, COVERAGE_STORES).expect("backup run");
    assert!(!id.is_empty(), "backup id");
    let stores = read_manifest_stores(&dest).expect("manifest");
    for name in COVERAGE_STORES {
        assert!(
            stores.iter().any(|s| s == name),
            "manifest missing {name}; got {stores:?} (must not be only mail and Surmount state dirs)"
        );
    }
    for excluded in EXCLUDED_STORES {
        assert!(
            !stores.iter().any(|s| s == excluded),
            "host private keys must not be in the backup manifest: {stores:?}"
        );
    }
    assert!(
        !stores.iter().all(|s| s == "mail" || s == "surmount-state"),
        "manifest must include every enabled store, not only mail and Surmount state dirs: {stores:?}"
    );
}

#[test]
fn backup_splora_checkpoint_consistent() {
    let sc = scratch("splora");
    let live = sc.root.join("live");
    let chk = sc.root.join("checkpoint");
    let restored = sc.root.join("restored");
    fs::create_dir_all(live.join("sst")).unwrap();
    fs::write(
        live.join("sst").join("000001.sst"),
        b"live-sst-must-not-copy",
    )
    .unwrap();
    fs::write(live.join("TIP"), b"tip-v1\n").unwrap();
    fs::write(live.join("CHECKPOINT"), b"tip-v1-checkpoint\n").unwrap();
    fs::write(live.join("checkpoint"), b"tip-v1-checkpoint-file\n").unwrap();
    splora_checkpoint(&live, &chk).expect("checkpoint while indexer can write");
    fs::write(live.join("sst").join("000001.sst"), b"tip-v2-in-flight").unwrap();
    fs::write(live.join("TIP"), b"tip-v2-in-flight\n").unwrap();
    splora_restore(&chk, &restored).expect("restore checkpoint");
    let tip = fs::read_to_string(restored.join("TIP")).expect("tip");
    assert_eq!(
        tip, "tip-v1\n",
        "checkpoint restored while indexer writes must not include the in-flight write"
    );
    assert_eq!(
        fs::read_to_string(restored.join("CHECKPOINT")).unwrap(),
        "tip-v1-checkpoint\n"
    );
    assert_eq!(
        fs::read_to_string(restored.join("checkpoint")).unwrap(),
        "tip-v1-checkpoint-file\n"
    );
    assert!(
        !restored.join("sst").exists(),
        "documented checkpoint names TIP/CHECKPOINT/checkpoint only; live sst must not restore"
    );
    let sums = fs::read_to_string(chk.join("CHECKPOINT_SHA256")).expect("checkpoint digest");
    assert!(
        sums.contains("TIP") && sums.contains("CHECKPOINT") && sums.contains("checkpoint"),
        "checkpoint digest missing documented checkpoint names TIP/CHECKPOINT/checkpoint: {sums}"
    );
    assert!(
        !sums.contains("000001.sst") && !sums.contains("sst/"),
        "checkpoint digest must not list live sst: {sums}"
    );
}

#[test]
fn backup_heartwood_restore_fsck() {
    let sc = scratch("heartwood");
    let repo = sc.root.join("repo");
    let backup = sc.root.join("hw-backup");
    let restored = sc.root.join("restored.git");
    fs::create_dir_all(&repo).unwrap();
    let init = git_ok(&repo, &["init", "-b", "main"]);
    assert!(
        init.status.success(),
        "git init: {}",
        String::from_utf8_lossy(&init.stderr)
    );
    fs::write(repo.join("README"), b"heartwood-ref\n").unwrap();
    assert!(git_ok(&repo, &["add", "README"]).status.success());
    assert!(
        git_ok(&repo, &["commit", "-m", "seed"]).status.success(),
        "git commit failed"
    );
    heartwood_backup(&repo, &backup).expect("heartwood backup");
    heartwood_restore(&backup, &restored).expect("heartwood restore");
    let fsck = git_ok(&restored, &["fsck", "--full"]);
    assert!(
        fsck.status.success(),
        "restored repositories must pass git fsck --full: stdout={} stderr={}",
        String::from_utf8_lossy(&fsck.stdout),
        String::from_utf8_lossy(&fsck.stderr)
    );
}

#[test]
fn backup_encrypted_and_tamper_detected() {
    let sc = scratch("enc");
    let dest = sc.root.join("unified");
    fs::create_dir_all(&dest).unwrap();
    let payload = format!("{PLAINTEXT_CANARY} secret-row");
    store_encrypted(&dest, "component.bin", payload.as_bytes()).expect("store");
    assert!(
        !stored_contains_plaintext_canary(&dest).expect("scan"),
        "stored backup contains plaintext canary"
    );
    let got = verify_stored(&dest, "component.bin").expect("verify");
    assert_eq!(got, payload.as_bytes());
    let stored = dest.join("objects").join("component.bin");
    let mut bytes = fs::read(&stored).expect("ciphertext");
    assert!(
        bytes.len() > STORED_MAGIC.len(),
        "stored envelope must be longer than SURMOUNT-COBJ1"
    );
    // Flip a byte after magic so happy-path decode already succeeded and
    // tamper is not only a magic mismatch.
    bytes[STORED_MAGIC.len()] ^= 0xff;
    fs::write(&stored, bytes).unwrap();
    let err = verify_stored(&dest, "component.bin").expect_err("tamper must fail");
    assert!(
        err.message.contains("tamper") || err.message.contains("digest"),
        "altered data must fail verification: {err}"
    );
}

#[test]
fn pg_basebackup_tar_chunks_under_carbonado_max() {
    assert_eq!(
        CHUNK_PLAINTEXT_MAX,
        16 * 1024 * 1024,
        "quoted Carbonado MAX_IN_MEMORY_OBJECT is 16 MiB"
    );
    let n = 25_179_136;
    assert!(
        n > CHUNK_PLAINTEXT_MAX,
        "dest fail was envelope encode object too large: 25179136 bytes"
    );
    let parts = chunk_offsets(n, CHUNK_PLAINTEXT_MAX);
    assert_eq!(parts.len(), 2, "25 MiB tar is two 16 MiB-capped chunks");
    assert!(
        parts
            .iter()
            .all(|(start, end)| end.saturating_sub(*start) <= CHUNK_PLAINTEXT_MAX),
        "every chunk must be <= 16777216: {parts:?}"
    );
    assert_eq!(parts[0], (0, CHUNK_PLAINTEXT_MAX));
    assert_eq!(parts[1], (CHUNK_PLAINTEXT_MAX, n));
}

#[test]
fn stored_backup_contains_no_plaintext_content_key() {
    let sc = scratch("no-plain-key");
    let dest = sc.root.join("unified");
    fs::create_dir_all(&dest).unwrap();
    // Inject a known 32-byte canary as plaintext. encode_with_level never
    // returns the CSPRNG content key, so this test cannot memmem that key
    // without decode. Do not decode. Do not memmem all-zero 32-byte padding.
    let payload = PLAINTEXT_CANARY.as_bytes();
    assert_eq!(
        payload.len(),
        32,
        "injected canary is 32 bytes, not zero-padded"
    );
    store_encrypted(&dest, "obj.c15", payload).expect("store envelope");
    let stored_path = dest.join("objects").join("obj.c15");
    let stored = fs::read(&stored_path).expect("stored object file");
    assert!(
        stored.starts_with(STORED_MAGIC),
        "object file must be SURMOUNT-COBJ1, got {:?}",
        stored.get(..14)
    );
    assert!(
        stored.len() >= STORED_MAGIC.len() + 32,
        "envelope must be longer than magic plus a 32-byte content-key window"
    );
    let mut canary = [0u8; 32];
    canary.copy_from_slice(payload);
    assert!(
        canary.iter().any(|&b| b != 0),
        "injected canary must not be all-zero (padding false positive)"
    );
    assert!(
        !stored_contains_content_key_window(&stored, &canary),
        "dest file must not contain the injected 32-byte canary as a window"
    );
    assert!(
        !stored.windows(payload.len()).any(|w| w == payload),
        "dest file must not contain plaintext canary as a window"
    );
    assert_eq!(
        stored[STORED_MAGIC.len()],
        1,
        "bytes after SURMOUNT-COBJ1 are envelope version, not a raw 32-byte content key"
    );
    assert_eq!(
        stored[STORED_MAGIC.len() + 1],
        15,
        "bytes after version are format 15, not a raw 32-byte content key"
    );
    assert!(
        !stored.windows(5).any(|w| w == b"SMBK1"),
        "dest file must not contain leftover SMBK1 plus a raw 32-byte content key"
    );
}

#[test]
fn backup_preserves_historical_stalwart() {
    let sc = scratch("hist");
    let parent = sc.root.join("stalwart-mail");
    let dated = parent.join("2026-12-12");
    fs::create_dir_all(&dated).unwrap();
    let keep = dated.join("keep");
    fs::write(&keep, b"historical-keep\n").unwrap();
    let src = sc.root.join("pg_wal");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("000000010000000000000001"), b"wal\n").unwrap();

    let err = wal_archive(
        &src.join("000000010000000000000001"),
        "000000010000000000000001",
        &parent,
        &sc.root.join("unified"),
    )
    .expect_err("historical parent dest must fail");
    assert!(
        err.message.contains("historical") || err.message.contains(HISTORICAL_STALWART_PARENT),
        "refuse message: {err}"
    );
    assert_eq!(fs::read(&keep).unwrap(), b"historical-keep\n");
    assert!(keep.is_file());

    let err = wal_archive(
        &src.join("000000010000000000000001"),
        "000000010000000000000001",
        &dated,
        &sc.root.join("unified"),
    )
    .expect_err("dated historical dest must fail");
    let _ = err;
    assert_eq!(fs::read(&keep).unwrap(), b"historical-keep\n");

    let err = wal_archive(
        &src.join("000000010000000000000001"),
        "000000010000000000000001",
        Path::new(HISTORICAL_STALWART_PARENT),
        Path::new(HISTORICAL_STALWART_PARENT),
    )
    .expect_err("literal historical parent must fail");
    let _ = err;
    assert_eq!(fs::read(&keep).unwrap(), b"historical-keep\n");

    let link = sc.root.join("alias-to-dated");
    std::os::unix::fs::symlink(&dated, &link).unwrap();
    assert!(
        is_historical_stalwart_dest(&link),
        "symlink to dated historical dest must be refused"
    );
    let err = wal_archive(
        &src.join("000000010000000000000001"),
        "000000010000000000000001",
        &link,
        &sc.root.join("unified"),
    )
    .expect_err("symlink dest must fail");
    let _ = err;
    assert_eq!(fs::read(&keep).unwrap(), b"historical-keep\n");

    let alias_src = sc.root.join("alias-src");
    fs::create_dir_all(alias_src.join("2026-12-12")).unwrap();
    let alias = sc.root.join(ALIAS_TO_HISTORICAL);
    std::os::unix::fs::symlink(&alias_src, &alias).unwrap();
    assert!(
        is_historical_stalwart_dest(&alias),
        "alias-to-historical dest must be refused"
    );
    let err = wal_archive(
        &src.join("000000010000000000000001"),
        "000000010000000000000001",
        &alias,
        &sc.root.join("unified"),
    )
    .expect_err("wal-archive to alias-to-historical dest must fail closed");
    let _ = err;
    assert_eq!(fs::read(&keep).unwrap(), b"historical-keep\n");
}

#[test]
fn backup_independent_of_replication() {
    assert!(
        !requires_replica(),
        "WAL archive and backups must not require a replica"
    );
    let sc = scratch("norepl");
    let live = sc.root.join("live");
    let replica = sc.root.join("replica");
    let wal_dir = sc.root.join("wal");
    let local = sc.root.join("unified");
    fs::create_dir_all(&live).unwrap();
    fs::create_dir_all(&replica).unwrap();
    fs::write(live.join("row"), b"live-row\n").unwrap();
    fs::write(replica.join("row"), b"live-row\n").unwrap();
    let wal_src = sc.root.join("pg_wal");
    fs::create_dir_all(&wal_src).unwrap();
    fs::write(
        wal_src.join("000000010000000000000001"),
        b"independent-wal\n",
    )
    .unwrap();

    wal_archive(
        &wal_src.join("000000010000000000000001"),
        "000000010000000000000001",
        &wal_dir,
        &local,
    )
    .expect("wal-archive with replication off");

    fs::remove_dir_all(&live).unwrap();
    fs::remove_dir_all(&replica).unwrap();
    let stored = fs::read(wal_dir.join("000000010000000000000001")).expect("backup WAL remains");
    assert_eq!(stored, b"independent-wal\n");
    let uploaded = fs::read(local.join("wal").join("000000010000000000000001"))
        .expect("local copy remains after live and replica delete");
    assert_eq!(uploaded, b"independent-wal\n");
}

#[test]
fn restore_pitr_never_overwrites_running_data_dir() {
    let sc = scratch("running");
    let running = sc.root.join("pgdata");
    fs::create_dir_all(&running).unwrap();
    let marker = running.join("PG_VERSION");
    fs::write(&marker, b"18\n").unwrap();
    let base = sc.root.join("base");
    write_pg_base_backup(&base);
    let wal_dir = sc.root.join("wal");
    fs::create_dir_all(&wal_dir).unwrap();
    let err = restore_pitr(
        "2026-12-26T00:03:00Z",
        &running,
        &base,
        &wal_dir,
        Some(&running),
    )
    .expect_err("must not overwrite running data directory");
    assert!(
        err.message.contains("running") || err.message.contains("overwrite"),
        "refuse running dest: {err}"
    );
    assert_eq!(fs::read(&marker).unwrap(), b"18\n");
}

#[test]
fn restore_pitr_running_data_directory_must_remain() {
    let sc = scratch("remain");
    let base = sc.root.join("base");
    write_pg_base_backup(&base);
    let wal_dir = sc.root.join("wal");
    fs::create_dir_all(&wal_dir).unwrap();
    write_opaque_wal(&wal_dir.join("000000010000000000000001"), b"\xd0\x07wal\n");

    let pid_dest = sc.root.join("pid-dest");
    fs::create_dir_all(&pid_dest).unwrap();
    let pid = pid_dest.join("postmaster.pid");
    fs::write(&pid, b"1234\n").unwrap();
    assert!(
        looks_like_running_data_dir(&pid_dest),
        "postmaster.pid is the PostgreSQL file lock on the data directory"
    );
    let err = restore_pitr("2026-12-26T00:03:00Z", &pid_dest, &base, &wal_dir, None)
        .expect_err("restore refuses dest with postmaster.pid file lock");
    assert!(
        err.message.contains("running") || err.message.contains("overwrite"),
        "running data directory must remain: {err}"
    );
    assert_eq!(fs::read(&pid).unwrap(), b"1234\n");

    let ver_dest = sc.root.join("ver-dest");
    fs::create_dir_all(&ver_dest).unwrap();
    let version = ver_dest.join("PG_VERSION");
    fs::write(&version, b"18\n").unwrap();
    assert!(looks_like_running_data_dir(&ver_dest));
    let err = restore_pitr("2026-12-26T00:03:00Z", &ver_dest, &base, &wal_dir, None)
        .expect_err("restore refuses dest with PG_VERSION");
    assert!(
        err.message.contains("running") || err.message.contains("PG_VERSION"),
        "running data directory must remain: {err}"
    );
    assert_eq!(fs::read(&version).unwrap(), b"18\n");

    let both = sc.root.join("both-dest");
    fs::create_dir_all(&both).unwrap();
    fs::write(both.join("postmaster.pid"), b"99\n").unwrap();
    fs::write(both.join("PG_VERSION"), b"18\n").unwrap();
    let err = restore_pitr("2026-12-26T00:03:00Z", &both, &base, &wal_dir, None)
        .expect_err("restore refuses dest with file lock and PG_VERSION");
    assert!(
        err.message.contains("running"),
        "running data directory must remain: {err}"
    );
    assert_eq!(fs::read(both.join("postmaster.pid")).unwrap(), b"99\n");
    assert_eq!(fs::read(both.join("PG_VERSION")).unwrap(), b"18\n");
}

#[test]
fn restore_pitr_refuses_nonempty_dest() {
    let sc = scratch("nonempty");
    let dest = sc.root.join("dest");
    fs::create_dir_all(&dest).unwrap();
    fs::write(dest.join("stale"), b"nope\n").unwrap();
    let base = sc.root.join("base");
    write_pg_base_backup(&base);
    let wal_dir = sc.root.join("wal");
    fs::create_dir_all(&wal_dir).unwrap();
    let err = restore_pitr("2026-12-26T00:03:00Z", &dest, &base, &wal_dir, None)
        .expect_err("non-empty dest must fail");
    assert!(
        err.message.contains("empty") || err.message.contains("non-empty"),
        "nonempty dest: {err}"
    );
    assert_eq!(fs::read(dest.join("stale")).unwrap(), b"nope\n");
}
