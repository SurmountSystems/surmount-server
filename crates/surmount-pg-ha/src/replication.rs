//! Two-node streaming replication with `synchronous_commit = remote_apply`.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::error::{Error, Result};
use crate::node::NodeName;
use crate::postgres_bin::PostgresBin;
use crate::postgres_ctl::PgNode;

/// Heartwood T2 / dest pin: acknowledged commits have applied on the standby.
pub const SYNCHRONOUS_COMMIT: &str = "remote_apply";

const INIT_SQL: &str = r#"
SET synchronous_commit = local;
CREATE ROLE replicator REPLICATION LOGIN;
CREATE SCHEMA ha;
CREATE TABLE ha.cluster_epoch (
    id integer PRIMARY KEY CHECK (id = 1),
    epoch bigint NOT NULL
);
INSERT INTO ha.cluster_epoch (id, epoch) VALUES (1, 1);
CREATE TABLE ha.schema_migrations (
    id text PRIMARY KEY,
    checksum text NOT NULL,
    applied_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE ha.dest_kv (
    k text PRIMARY KEY,
    v text NOT NULL
);
CREATE OR REPLACE FUNCTION ha.require_epoch(caller_epoch bigint)
RETURNS void
LANGUAGE plpgsql
AS $fn$
DECLARE
    current_epoch bigint;
BEGIN
    SELECT epoch INTO current_epoch FROM ha.cluster_epoch WHERE id = 1 FOR SHARE;
    IF current_epoch IS DISTINCT FROM caller_epoch THEN
        RAISE EXCEPTION 'stale epoch: writer=% cluster=%', caller_epoch, current_epoch
            USING ERRCODE = '22023';
    END IF;
END;
$fn$;
"#;

pub fn write_postgresql_conf(
    data_dir: &Path,
    socket_dir: &Path,
    port: u16,
    standby_app_name: &str,
) -> Result<()> {
    let conf = data_dir.join("postgresql.conf");
    let body = format!(
        "listen_addresses = ''\n\
         port = {port}\n\
         unix_socket_directories = '{}'\n\
         unix_socket_permissions = 0700\n\
         wal_level = replica\n\
         fsync = on\n\
         full_page_writes = on\n\
         wal_log_hints = on\n\
         wal_compression = on\n\
         synchronous_commit = {SYNCHRONOUS_COMMIT}\n\
         synchronous_standby_names = 'FIRST 1 ({standby_app_name})'\n\
         hot_standby = on\n\
         hot_standby_feedback = on\n\
         max_wal_senders = 10\n\
         max_replication_slots = 10\n\
         wal_keep_size = 64MB\n\
         max_slot_wal_keep_size = 256MB\n\
         archive_mode = off\n\
         max_connections = 40\n\
         shared_buffers = 16MB\n\
         logging_collector = off\n\
         ",
        socket_dir.display()
    );
    fs::write(&conf, body)?;
    Ok(())
}

pub fn write_pg_hba_local_trust(data_dir: &Path) -> Result<()> {
    fs::write(
        data_dir.join("pg_hba.conf"),
        "local all all trust\nlocal replication replicator trust\n",
    )?;
    Ok(())
}

pub fn initdb_primary(bin: &PostgresBin, node: &PgNode, standby_app_name: &str) -> Result<()> {
    fs::create_dir_all(&node.socket_dir)?;
    if let Some(parent) = node.log_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let output = Command::new(bin.tool("initdb"))
        .arg("--data-checksums")
        .arg("--locale=C")
        .arg("--encoding=UTF8")
        .arg("-D")
        .arg(&node.data_dir)
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(Error::CommandFailed {
            program: "initdb".to_string(),
            status: output.status,
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    write_postgresql_conf(
        &node.data_dir,
        &node.socket_dir,
        node.port,
        standby_app_name,
    )?;
    write_pg_hba_local_trust(&node.data_dir)?;
    Ok(())
}

pub fn start_primary_with_schema(bin: &PostgresBin, node: &PgNode) -> Result<()> {
    node.start(bin)?;
    node.psql(bin, INIT_SQL)?;
    Ok(())
}

pub fn basebackup_standby(bin: &PostgresBin, primary: &PgNode, standby: &PgNode) -> Result<()> {
    basebackup_standby_opts(bin, primary, standby, true)
}

/// Rejoin fallback when the physical slot already exists on the new primary.
pub fn basebackup_standby_reuse_slot(
    bin: &PostgresBin,
    primary: &PgNode,
    standby: &PgNode,
) -> Result<()> {
    basebackup_standby_opts(bin, primary, standby, false)
}

fn basebackup_standby_opts(
    bin: &PostgresBin,
    primary: &PgNode,
    standby: &PgNode,
    create_slot: bool,
) -> Result<()> {
    fs::create_dir_all(&standby.socket_dir)?;
    if let Some(parent) = standby.log_path.parent() {
        fs::create_dir_all(parent)?;
    }
    if standby.data_dir.exists() {
        fs::remove_dir_all(&standby.data_dir)?;
    }
    let mut cmd = Command::new(bin.tool("pg_basebackup"));
    cmd.arg("-h")
        .arg(&primary.socket_dir)
        .arg("-p")
        .arg(primary.port.to_string())
        .arg("-U")
        .arg("replicator")
        .arg("-D")
        .arg(&standby.data_dir)
        .arg("-Fp")
        .arg("-Xs")
        .arg("-R");
    if create_slot {
        cmd.arg("-C")
            .arg("-S")
            .arg(standby.name.replication_app_name());
    }
    let output = cmd.stdin(Stdio::null()).output()?;
    if !output.status.success() {
        return Err(Error::CommandFailed {
            program: "pg_basebackup".to_string(),
            status: output.status,
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    write_postgresql_conf(
        &standby.data_dir,
        &standby.socket_dir,
        standby.port,
        primary.name.replication_app_name(),
    )?;
    write_pg_hba_local_trust(&standby.data_dir)?;
    rewrite_primary_conninfo(standby, primary)?;
    Ok(())
}

/// Rewrite `postgresql.auto.conf` after `pg_basebackup -R`.
/// Raw `-R` omits `application_name`; dest waits on that name.
pub fn rewrite_primary_conninfo(standby: &PgNode, primary: &PgNode) -> Result<()> {
    rewrite_primary_conninfo_host(
        &standby.data_dir,
        &primary.socket_dir.display().to_string(),
        primary.port,
        standby.name.replication_app_name(),
    )
}

/// Same rewrite with an explicit primary host (Unix socket dir or TCP peer).
pub fn rewrite_primary_conninfo_host(
    standby_data_dir: &Path,
    primary_host: &str,
    port: u16,
    app_name: &str,
) -> Result<()> {
    if primary_host.is_empty() {
        return Err(Error::Config("primary-host must not be empty".to_string()));
    }
    if app_name.is_empty() {
        return Err(Error::Config(
            "replication application_name must not be empty".to_string(),
        ));
    }
    let auto = standby_data_dir.join("postgresql.auto.conf");
    let existing = fs::read_to_string(&auto).unwrap_or_default();
    let mut out = String::new();
    for line in existing.lines() {
        if line.contains("primary_conninfo") || line.contains("primary_slot_name") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    let conn = format!(
        "primary_conninfo = 'user=replicator host={primary_host} port={port} application_name={app_name}'\n\
         primary_slot_name = '{app_name}'\n"
    );
    out.push_str(&conn);
    let mut file = fs::File::create(&auto)?;
    file.write_all(out.as_bytes())?;
    file.sync_all()?;
    Ok(())
}

pub fn wait_sync_replica(
    bin: &PostgresBin,
    primary: &PgNode,
    standby_app: &str,
    timeout: Duration,
) -> Result<()> {
    let start = Instant::now();
    loop {
        let sql = format!(
            "SELECT sync_state FROM pg_stat_replication WHERE application_name = '{standby_app}';"
        );
        if let Ok(state) = primary.psql(bin, &sql) {
            if state.trim() == "sync" {
                return Ok(());
            }
        }
        if start.elapsed() >= timeout {
            return Err(Error::Timeout(format!(
                "standby {standby_app} did not reach sync_state=sync"
            )));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

pub fn bump_cluster_epoch(bin: &PostgresBin, node: &PgNode) -> Result<u64> {
    let out = node.psql(
        bin,
        "SET synchronous_commit = local; \
         UPDATE ha.cluster_epoch SET epoch = epoch + 1 WHERE id = 1 RETURNING epoch;",
    )?;
    parse_u64_last_line(&out, "bump epoch")
}

fn parse_u64_last_line(out: &str, context: &str) -> Result<u64> {
    for line in out.lines().rev() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Ok(n) = t.parse::<u64>() {
            return Ok(n);
        }
    }
    Err(Error::postgres(context, format!("no integer in {out:?}")))
}

pub fn read_cluster_epoch(bin: &PostgresBin, node: &PgNode) -> Result<u64> {
    let out = node.psql(bin, "SELECT epoch FROM ha.cluster_epoch WHERE id = 1;")?;
    out.trim()
        .parse::<u64>()
        .map_err(|err| Error::postgres("read epoch", format!("parse {out:?}: {err}")))
}

pub fn write_with_epoch(
    bin: &PostgresBin,
    node: &PgNode,
    epoch: u64,
    k: &str,
    v: &str,
) -> Result<()> {
    let sql = format!(
        "SELECT ha.require_epoch({epoch}); INSERT INTO ha.dest_kv (k, v) VALUES ('{k}', '{v}') \
         ON CONFLICT (k) DO UPDATE SET v = EXCLUDED.v;"
    );
    match node.psql(bin, &sql) {
        Ok(_) => Ok(()),
        Err(err) => {
            let msg = err.to_string();
            if msg.contains("stale epoch") {
                let got = read_cluster_epoch(bin, node).unwrap_or(0);
                Err(Error::StaleEpoch {
                    expected: got,
                    got: epoch,
                })
            } else {
                Err(err)
            }
        }
    }
}

pub fn read_kv(bin: &PostgresBin, node: &PgNode, k: &str) -> Result<String> {
    node.psql(bin, &format!("SELECT v FROM ha.dest_kv WHERE k = '{k}';"))
}

pub fn set_synchronous_standby(bin: &PostgresBin, node: &PgNode, app_name: &str) -> Result<()> {
    node.psql(
        bin,
        &format!("ALTER SYSTEM SET synchronous_standby_names = 'FIRST 1 ({app_name})';"),
    )?;
    node.psql(bin, "SELECT pg_reload_conf();")?;
    Ok(())
}

/// Drop sync standbys so a newly promoted primary can commit without a replica.
pub fn clear_synchronous_standby(bin: &PostgresBin, node: &PgNode) -> Result<()> {
    node.psql(bin, "ALTER SYSTEM SET synchronous_standby_names = '';")?;
    node.psql(bin, "SELECT pg_reload_conf();")?;
    Ok(())
}

pub fn ensure_physical_slot(bin: &PostgresBin, node: &PgNode, slot: &str) -> Result<()> {
    let existing = node.psql(
        bin,
        &format!("SELECT slot_name FROM pg_replication_slots WHERE slot_name = '{slot}';"),
    )?;
    if existing.trim() == slot {
        return Ok(());
    }
    node.psql(
        bin,
        &format!("SELECT pg_create_physical_replication_slot('{slot}', true);"),
    )?;
    Ok(())
}

pub fn rewind_as_standby(
    bin: &PostgresBin,
    old_primary: &PgNode,
    new_primary: &PgNode,
) -> Result<()> {
    if old_primary.is_running(bin) {
        old_primary.stop_fast(bin)?;
    }
    let output = Command::new(bin.tool("pg_rewind"))
        .arg("--target-pgdata")
        .arg(&old_primary.data_dir)
        .arg("--source-server")
        .arg(format!(
            "host={} port={} dbname=postgres",
            new_primary.socket_dir.display(),
            new_primary.port
        ))
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(Error::CommandFailed {
            program: "pg_rewind".to_string(),
            status: output.status,
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    fs::write(old_primary.data_dir.join("standby.signal"), "")?;
    rewrite_primary_conninfo(old_primary, new_primary)?;
    write_postgresql_conf(
        &old_primary.data_dir,
        &old_primary.socket_dir,
        old_primary.port,
        new_primary.name.replication_app_name(),
    )?;
    Ok(())
}

/// Count currently writable primaries among the two dest nodes.
pub fn writable_primary_count(bin: &PostgresBin, a: &PgNode, b: &PgNode) -> Result<usize> {
    let mut n = 0;
    if a.is_writable(bin)? {
        n += 1;
    }
    if b.is_writable(bin)? {
        n += 1;
    }
    Ok(n)
}

pub fn timeline_id(bin: &PostgresBin, node: &PgNode) -> Result<String> {
    node.psql(bin, "SELECT timeline_id FROM pg_control_checkpoint();")
}

pub fn wait_replay_caught_up(
    bin: &PostgresBin,
    primary: &PgNode,
    standby: &PgNode,
    timeout: Duration,
) -> Result<()> {
    let start = Instant::now();
    loop {
        let primary_lsn = primary.psql(bin, "SELECT pg_current_wal_lsn();")?;
        let replayed = standby.psql(bin, "SELECT pg_last_wal_replay_lsn();")?;
        let cmp = primary.psql(
            bin,
            &format!(
                "SELECT '{}'::pg_lsn <= '{}'::pg_lsn;",
                primary_lsn.trim(),
                replayed.trim()
            ),
        )?;
        if cmp.trim() == "t" {
            return Ok(());
        }
        if start.elapsed() >= timeout {
            return Err(Error::Timeout(format!(
                "standby replay {replayed} behind primary {primary_lsn}"
            )));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

pub fn bootstrap_pair(bin: &PostgresBin, primary: &PgNode, standby: &PgNode) -> Result<()> {
    if primary.name != NodeName::Surmount1 {
        return Err(Error::Config(
            "bootstrap preferred primary is surmount-1".to_string(),
        ));
    }
    initdb_primary(bin, primary, standby.name.replication_app_name())?;
    start_primary_with_schema(bin, primary)?;
    basebackup_standby(bin, primary, standby)?;
    standby.start(bin)?;
    wait_sync_replica(
        bin,
        primary,
        standby.name.replication_app_name(),
        Duration::from_secs(30),
    )?;
    Ok(())
}
