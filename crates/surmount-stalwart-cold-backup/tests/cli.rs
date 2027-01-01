//! Hermetic CLI contracts. Fake systemctl and rsync only. No live systemd.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_stalwart_cold_backup::sha256_hex_file;

fn temp_dir(label: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!(
        "surmount-stalwart-cold-backup-{}-{}-{}",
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

fn write_exec(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    write_exec_via_child_sh(&path, body);
    path
}

/// Write an executable fixture from a child sh, not from this process.
/// Tests run in parallel threads: if this process held the write fd, a
/// sibling test's fork could inherit it and the exec of the fixture would
/// fail with ETXTBSY (Text file busy). The child sh exits before this
/// returns, so no fd to the fixture is left in any process that forks.
fn write_exec_via_child_sh(path: &Path, body: &str) {
    let status = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(r#"printf '%s' "$2" > "$1" && chmod 0755 "$1""#)
        .arg("sh")
        .arg(path)
        .arg(body)
        .status()
        .unwrap();
    assert!(
        status.success(),
        "writing {} failed: {status}",
        path.display()
    );
}

struct Fixture {
    root: PathBuf,
    store: PathBuf,
    dest: PathBuf,
    systemctl: PathBuf,
    rsync: PathBuf,
    gen85: PathBuf,
    old_db: PathBuf,
    systemctl_log: PathBuf,
    rsync_log: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn setup(label: &str) -> Fixture {
    let root = temp_dir(label);
    let store = root.join("var-lib-stalwart-mail");
    let dest = root.join("mnt-hdd-backups-stalwart-mail");
    let bin = root.join("bin");
    let logs = root.join("logs");
    let gen85 = root.join("nix-profiles").join("system-85-link");
    let old_db = root.join("old-db").join("db");
    fs::create_dir_all(store.join("inbox")).unwrap();
    fs::create_dir_all(store.join("db")).unwrap();
    fs::create_dir_all(dest.join("inbox")).unwrap();
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&logs).unwrap();
    fs::create_dir_all(&gen85).unwrap();
    fs::create_dir_all(&old_db).unwrap();
    fs::write(
        store.join("inbox").join("msg.txt"),
        b"cold-backup-payload\n",
    )
    .unwrap();
    fs::write(store.join("db").join("data"), b"live-db\n").unwrap();
    fs::write(dest.join("inbox").join("msg.txt"), b"warm-stale-payload\n").unwrap();
    fs::write(gen85.join("system"), b"generation-85-keep\n").unwrap();
    fs::write(old_db.join("messages"), b"legacy-db-keep\n").unwrap();
    let systemctl_log = logs.join("systemctl.log");
    let rsync_log = logs.join("rsync.log");
    let systemctl = write_exec(
        &bin,
        "systemctl",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexit 0\n",
            systemctl_log.display()
        ),
    );
    let rsync = write_exec(
        &bin,
        "rsync",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{log}'\nsrc=\ndest=\nfor a in \"$@\"; do\n  case \"$a\" in\n    --) continue ;;\n    -*) continue ;;\n    *) src=$dest; dest=$a ;;\n  esac\ndone\nsrc=${{src%/}}\ndest=${{dest%/}}\nif [ -z \"$src\" ] || [ -z \"$dest\" ]; then\n  echo 'rsync fixture: missing src/dest' >&2\n  exit 1\nfi\nmkdir -p \"$dest\"\ncp -a \"$src/.\" \"$dest/\"\nexit 0\n",
            log = rsync_log.display()
        ),
    );
    Fixture {
        root,
        store,
        dest,
        systemctl,
        rsync,
        gen85,
        old_db,
        systemctl_log,
        rsync_log,
    }
}

fn env_clean(cmd: &mut Command) -> &mut Command {
    cmd.env_remove("SURMOUNT_COLD_BACKUP_UNIT")
        .env_remove("SURMOUNT_COLD_BACKUP_STORE")
        .env_remove("SURMOUNT_COLD_BACKUP_DEST")
        .env_remove("SURMOUNT_COLD_BACKUP_SYSTEMCTL")
        .env_remove("SURMOUNT_COLD_BACKUP_RSYNC")
}

fn run_cli_dest(fx: &Fixture, dest: &Path) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_surmount-stalwart-cold-backup"));
    env_clean(&mut cmd)
        .args([
            "--unit",
            "stalwart-mail",
            "--store",
            fx.store.to_str().unwrap(),
            "--backup-dest",
            dest.to_str().unwrap(),
            "--systemctl",
            fx.systemctl.to_str().unwrap(),
            "--rsync",
            fx.rsync.to_str().unwrap(),
        ])
        .output()
        .expect("run surmount-stalwart-cold-backup")
}

fn run_cli(fx: &Fixture) -> std::process::Output {
    run_cli_dest(fx, &fx.dest)
}

fn log_text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

fn assert_success(out: &std::process::Output) {
    assert!(
        out.status.success(),
        "status={:?} stdout={} stderr={}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn parse_sha256sums(dest: &Path) -> Vec<(String, String)> {
    let text = fs::read_to_string(dest.join("SHA256SUMS")).expect("SHA256SUMS");
    text.lines()
        .map(|line| {
            let (hash, name) = line
                .split_once("  ")
                .unwrap_or_else(|| panic!("SHA256SUMS line: {line}"));
            (hash.to_string(), name.to_string())
        })
        .collect()
}

#[test]
fn cold_backup_stops_rsyncs_checksums_and_starts() {
    let fx = setup("stop-rsync-start");
    let out = run_cli(&fx);
    assert_success(&out);

    let ctl = fs::read_to_string(&fx.systemctl_log).unwrap();
    let ctl_lines: Vec<&str> = ctl.lines().collect();
    assert_eq!(
        ctl_lines,
        ["stop stalwart-mail", "start stalwart-mail"],
        "systemctl order: {ctl}"
    );

    let rsync_log = fs::read_to_string(&fx.rsync_log).unwrap();
    assert!(
        rsync_log.contains("-a"),
        "rsync log missing -a: {rsync_log}"
    );
    assert!(
        rsync_log.contains(&fx.store.to_string_lossy().into_owned()),
        "rsync log missing store: {rsync_log}"
    );
    assert!(
        rsync_log.contains(&fx.dest.to_string_lossy().into_owned()),
        "rsync log missing dest: {rsync_log}"
    );

    let copied = fs::read(fx.dest.join("inbox").join("msg.txt")).unwrap();
    assert_eq!(copied, b"cold-backup-payload\n");
    let copied_db = fs::read(fx.dest.join("db").join("data")).unwrap();
    assert_eq!(copied_db, b"live-db\n");

    let sums = parse_sha256sums(&fx.dest);
    let names: Vec<&str> = sums.iter().map(|(_, n)| n.as_str()).collect();
    assert!(
        names.contains(&"inbox/msg.txt"),
        "SHA256SUMS names: {names:?}"
    );
    assert!(names.contains(&"db/data"), "SHA256SUMS names: {names:?}");
    assert!(
        !names.iter().any(|n| n.contains("SHA256SUMS")),
        "SHA256SUMS must not hash itself: {names:?}"
    );
    for (hash, rel) in &sums {
        let path = fx.dest.join(rel);
        let got = sha256_hex_file(&path).expect("hash dest file");
        assert_eq!(hash, &got, "checksum mismatch for {rel}");
    }
}

#[test]
fn cold_backup_leaves_generation_and_old_db_untouched() {
    let fx = setup("leave-gen-db");
    let gen_before = fs::read(fx.gen85.join("system")).unwrap();
    let old_db_before = fs::read(fx.old_db.join("messages")).unwrap();
    let live_db_before = fs::read(fx.store.join("db").join("data")).unwrap();
    assert_eq!(gen_before, b"generation-85-keep\n");
    assert_eq!(old_db_before, b"legacy-db-keep\n");

    let out = run_cli(&fx);
    assert_success(&out);

    assert_eq!(
        fs::read(fx.gen85.join("system")).unwrap(),
        gen_before,
        "NixOS generation 85 must stay"
    );
    assert!(
        fx.gen85.join("system").is_file(),
        "generation 85 link path must remain a file"
    );
    assert_eq!(
        fs::read(fx.old_db.join("messages")).unwrap(),
        old_db_before,
        "old db outside dest must stay"
    );
    assert_eq!(
        fs::read(fx.store.join("db").join("data")).unwrap(),
        live_db_before,
        "live store db must not be wiped"
    );
    assert!(
        !fx.dest.join("system-85-link").exists(),
        "backup dest must not grow a generation 85 path"
    );
    let ctl = fs::read_to_string(&fx.systemctl_log).unwrap();
    assert!(
        !ctl.contains("nixos") && !ctl.contains("switch") && !ctl.contains("daemon-reload"),
        "systemctl log must only stop/start mail: {ctl}"
    );
    assert_eq!(
        ctl.lines().collect::<Vec<_>>(),
        ["stop stalwart-mail", "start stalwart-mail"]
    );
}

#[test]
fn cold_backup_refuses_historical_backups_parent_without_deleting() {
    let fx = setup("refuse-parent");
    fs::remove_dir_all(&fx.dest).unwrap();
    let keep_dir = fx.dest.join("2026-12-12");
    fs::create_dir_all(&keep_dir).unwrap();
    let keep_file = keep_dir.join("keep");
    fs::write(&keep_file, b"historical-keep\n").unwrap();

    let out = run_cli(&fx);
    assert!(
        !out.status.success(),
        "historical parent dest must EXIT non-zero; status={:?} stdout={} stderr={}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        keep_file.is_file(),
        "2026-12-12 keep file must still be present at {}",
        keep_file.display()
    );
    assert_eq!(
        fs::read(&keep_file).unwrap(),
        b"historical-keep\n",
        "2026-12-12 keep file must not be deleted"
    );
    let rsync_log = log_text(&fx.rsync_log);
    assert!(
        rsync_log.is_empty(),
        "rsync must not run when dest is the historical parent: {rsync_log}"
    );
    let ctl = log_text(&fx.systemctl_log);
    assert!(
        ctl.is_empty(),
        "systemctl must not run when dest is the historical parent: {ctl}"
    );
}

#[test]
fn cold_backup_succeeds_on_fresh_scoped_dest() {
    let fx = setup("fresh-scoped");
    let scoped = fx.root.join("live-store");
    fs::create_dir_all(&scoped).unwrap();
    let gen_before = fs::read(fx.gen85.join("system")).unwrap();
    let old_db_before = fs::read(fx.old_db.join("messages")).unwrap();
    let live_db_before = fs::read(fx.store.join("db").join("data")).unwrap();
    assert_eq!(gen_before, b"generation-85-keep\n");
    assert_eq!(old_db_before, b"legacy-db-keep\n");

    let out = run_cli_dest(&fx, &scoped);
    assert_success(&out);

    let ctl = log_text(&fx.systemctl_log);
    assert_eq!(
        ctl.lines().collect::<Vec<_>>(),
        ["stop stalwart-mail", "start stalwart-mail"],
        "systemctl order: {ctl}"
    );

    let rsync_log = log_text(&fx.rsync_log);
    assert!(
        rsync_log.contains("-a"),
        "rsync log missing -a: {rsync_log}"
    );
    assert!(
        rsync_log.contains(&fx.store.to_string_lossy().into_owned()),
        "rsync log missing store: {rsync_log}"
    );
    assert!(
        rsync_log.contains(&scoped.to_string_lossy().into_owned()),
        "rsync log missing scoped dest: {rsync_log}"
    );

    let copied = fs::read(scoped.join("inbox").join("msg.txt")).unwrap();
    assert_eq!(copied, b"cold-backup-payload\n");
    let copied_db = fs::read(scoped.join("db").join("data")).unwrap();
    assert_eq!(copied_db, b"live-db\n");

    let sums = parse_sha256sums(&scoped);
    let names: Vec<&str> = sums.iter().map(|(_, n)| n.as_str()).collect();
    assert!(
        names.contains(&"inbox/msg.txt"),
        "SHA256SUMS names: {names:?}"
    );
    assert!(names.contains(&"db/data"), "SHA256SUMS names: {names:?}");
    assert!(
        !names.iter().any(|n| n.contains("SHA256SUMS")),
        "SHA256SUMS must not hash itself: {names:?}"
    );
    for (hash, rel) in &sums {
        let path = scoped.join(rel);
        let got = sha256_hex_file(&path).expect("hash dest file");
        assert_eq!(hash, &got, "checksum mismatch for {rel}");
    }

    assert_eq!(
        fs::read(fx.gen85.join("system")).unwrap(),
        gen_before,
        "NixOS generation 85 must stay"
    );
    assert!(
        fx.gen85.join("system").is_file(),
        "generation 85 link path must remain a file"
    );
    assert_eq!(
        fs::read(fx.old_db.join("messages")).unwrap(),
        old_db_before,
        "old db outside dest must stay"
    );
    assert_eq!(
        fs::read(fx.store.join("db").join("data")).unwrap(),
        live_db_before,
        "live store db must not be wiped"
    );
    assert!(
        !scoped.join("system-85-link").exists(),
        "scoped dest must not grow a generation 85 path"
    );
}

#[test]
fn cold_backup_refuses_historical_dated_subdirectory_without_deleting() {
    let fx = setup("refuse-dated");
    fs::remove_dir_all(&fx.dest).unwrap();
    let dated = fx.dest.join("2026-12-12");
    fs::create_dir_all(&dated).unwrap();
    let keep_file = dated.join("keep");
    fs::write(&keep_file, b"historical-keep\n").unwrap();

    let out = run_cli_dest(&fx, &dated);
    assert!(
        !out.status.success(),
        "dated historical dest must EXIT non-zero; status={:?} stdout={} stderr={}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        keep_file.is_file(),
        "2026-12-12 keep file must still be present at {}",
        keep_file.display()
    );
    assert_eq!(
        fs::read(&keep_file).unwrap(),
        b"historical-keep\n",
        "2026-12-12 keep file must not be deleted"
    );
    let rsync_log = log_text(&fx.rsync_log);
    assert!(
        rsync_log.is_empty(),
        "rsync must not run when dest is a historical dated subdirectory: {rsync_log}"
    );
    let ctl = log_text(&fx.systemctl_log);
    assert!(
        ctl.is_empty(),
        "systemctl must not run when dest is a historical dated subdirectory: {ctl}"
    );
}

#[test]
fn cold_backup_refuses_symlink_to_historical_dated_subdirectory() {
    let fx = setup("refuse-symlink");
    fs::remove_dir_all(&fx.dest).unwrap();
    let dated = fx.dest.join("2026-12-12");
    fs::create_dir_all(&dated).unwrap();
    let keep_file = dated.join("keep");
    fs::write(&keep_file, b"historical-keep\n").unwrap();
    let link = fx.root.join("alias-to-2026-12-12");
    std::os::unix::fs::symlink(&dated, &link).unwrap();

    let out = run_cli_dest(&fx, &link);
    assert!(
        !out.status.success(),
        "symlink to dated historical dest must EXIT non-zero; status={:?} stdout={} stderr={}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        fs::read(&keep_file).unwrap(),
        b"historical-keep\n",
        "2026-12-12 keep file must not be deleted"
    );
    let rsync_log = log_text(&fx.rsync_log);
    assert!(
        rsync_log.is_empty(),
        "rsync must not run when dest is a symlink to a historical dated subdirectory: {rsync_log}"
    );
}
