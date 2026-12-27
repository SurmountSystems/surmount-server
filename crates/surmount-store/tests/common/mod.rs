//! Dest PostgreSQL 18 cluster for surmount-store named tests. Never /dev/shm.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU16, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use surmount_store::error::{Result, StoreError};
use surmount_store::migrate::apply_crate_migrations;
use surmount_store::pool::PgPool;
use surmount_store::types::{HaStore, NodeId, StoreConfig};

static NEXT_PORT: AtomicU16 = AtomicU16::new(0);

fn alloc_port() -> u16 {
    let pid_off = (std::process::id() % 500) as u16 * 20;
    27_100u16
        .saturating_add(pid_off)
        .saturating_add(NEXT_PORT.fetch_add(1, Ordering::Relaxed))
}

pub struct PostgresBin {
    pub bindir: PathBuf,
}

impl PostgresBin {
    pub fn discover() -> Result<Self> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Ok(dir) = std::env::var("POSTGRES_BINDIR") {
            candidates.push(PathBuf::from(dir));
        }
        if let Ok(dir) = std::env::var("SURMOUNT_PG_BINDIR") {
            candidates.push(PathBuf::from(dir));
        }
        candidates.push(PathBuf::from("/tmp/surmount-2-gc-roots/postgresql-18/bin"));
        if let Ok(path) = std::env::var("PATH") {
            for entry in path.split(':') {
                if !entry.is_empty() {
                    candidates.push(PathBuf::from(entry));
                }
            }
        }
        let mut last = StoreError::NotFound(
            "PostgreSQL 18 bindir not found (set POSTGRES_BINDIR)".to_string(),
        );
        for dir in candidates {
            match Self::from_bindir(&dir) {
                Ok(found) => return Ok(found),
                Err(err) => last = err,
            }
        }
        Err(last)
    }

    fn from_bindir(bindir: &Path) -> Result<Self> {
        for tool in [
            "postgres",
            "initdb",
            "pg_ctl",
            "pg_basebackup",
            "pg_rewind",
            "psql",
            "pg_isready",
        ] {
            if !bindir.join(tool).is_file() {
                return Err(StoreError::NotFound(format!(
                    "no {tool} in {}",
                    bindir.display()
                )));
            }
        }
        let output = Command::new(bindir.join("postgres"))
            .arg("--version")
            .output()?;
        if !output.status.success() {
            return Err(StoreError::Config("postgres --version failed".to_string()));
        }
        let version = String::from_utf8_lossy(&output.stdout);
        if !version.contains("PostgreSQL) 18")
            && !version.split_whitespace().any(|t| t.starts_with("18."))
        {
            return Err(StoreError::Config(format!(
                "need PostgreSQL 18, got {}",
                version.trim()
            )));
        }
        Ok(Self {
            bindir: bindir.to_path_buf(),
        })
    }

    pub fn tool(&self, name: &str) -> PathBuf {
        self.bindir.join(name)
    }
}

#[derive(Clone, Debug)]
pub struct PgNode {
    pub name: NodeId,
    pub data_dir: PathBuf,
    pub socket_dir: PathBuf,
    pub port: u16,
    pub log_path: PathBuf,
}

impl PgNode {
    pub fn is_running(&self, bin: &PostgresBin) -> bool {
        Command::new(bin.tool("pg_ctl"))
            .arg("-D")
            .arg(&self.data_dir)
            .arg("status")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    pub fn start(&self, bin: &PostgresBin) -> Result<()> {
        fs::create_dir_all(&self.socket_dir)?;
        let status = Command::new(bin.tool("pg_ctl"))
            .arg("-D")
            .arg(&self.data_dir)
            .arg("-l")
            .arg(&self.log_path)
            .arg("-w")
            .arg("-t")
            .arg("60")
            .arg("start")
            .stdin(Stdio::null())
            .output()?;
        if !status.status.success() {
            let log = fs::read_to_string(&self.log_path).unwrap_or_default();
            return Err(StoreError::Config(format!(
                "pg_ctl start: {} {log}",
                String::from_utf8_lossy(&status.stderr)
            )));
        }
        wait_ready(self, bin, Duration::from_secs(30))
    }

    pub fn stop_fast(&self, bin: &PostgresBin) -> Result<()> {
        self.stop_mode(bin, "fast", "30")
    }

    pub fn stop_immediate(&self, bin: &PostgresBin) -> Result<()> {
        self.stop_mode(bin, "immediate", "10")
    }

    fn stop_mode(&self, bin: &PostgresBin, mode: &str, timeout_secs: &str) -> Result<()> {
        if !self.is_running(bin) {
            return Ok(());
        }
        let status = Command::new(bin.tool("pg_ctl"))
            .arg("-D")
            .arg(&self.data_dir)
            .arg("-m")
            .arg(mode)
            .arg("-w")
            .arg("-t")
            .arg(timeout_secs)
            .arg("stop")
            .stdin(Stdio::null())
            .output()?;
        if !status.status.success() && self.is_running(bin) {
            return Err(StoreError::Config(format!(
                "pg_ctl stop -m {mode}: {}",
                String::from_utf8_lossy(&status.stderr)
            )));
        }
        Ok(())
    }

    pub fn promote(&self, bin: &PostgresBin) -> Result<()> {
        let status = Command::new(bin.tool("pg_ctl"))
            .arg("-D")
            .arg(&self.data_dir)
            .arg("-w")
            .arg("promote")
            .stdin(Stdio::null())
            .output()?;
        if !status.status.success() {
            return Err(StoreError::Config(format!(
                "pg_ctl promote: {}",
                String::from_utf8_lossy(&status.stderr)
            )));
        }
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if !self.is_in_recovery(bin)? {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(StoreError::Timeout(format!(
                    "{} still in recovery after promote",
                    self.name
                )));
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    pub fn is_in_recovery(&self, bin: &PostgresBin) -> Result<bool> {
        let out = self.psql(bin, "SELECT pg_is_in_recovery();")?;
        Ok(out.trim().eq_ignore_ascii_case("t") || out.trim() == "true")
    }

    pub fn is_writable(&self, bin: &PostgresBin) -> Result<bool> {
        if !self.is_running(bin) {
            return Ok(false);
        }
        if self.is_in_recovery(bin)? {
            return Ok(false);
        }
        let ro = self.psql(bin, "SHOW transaction_read_only;")?;
        Ok(!ro.trim().eq_ignore_ascii_case("on"))
    }

    pub fn psql(&self, bin: &PostgresBin, sql: &str) -> Result<String> {
        let output = psql_output(bin, self, sql)?;
        if !output.status.success() {
            return Err(StoreError::postgres(
                "psql",
                format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&output.stderr),
                    String::from_utf8_lossy(&output.stdout)
                ),
            ));
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    pub fn store_config(&self) -> StoreConfig {
        StoreConfig::unix(
            self.name,
            self.socket_dir.to_string_lossy().into_owned(),
            self.port,
        )
    }
}

fn wait_ready(node: &PgNode, bin: &PostgresBin, timeout: Duration) -> Result<()> {
    let start = Instant::now();
    loop {
        let ok = Command::new(bin.tool("pg_isready"))
            .arg("-h")
            .arg(&node.socket_dir)
            .arg("-p")
            .arg(node.port.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            return Ok(());
        }
        if start.elapsed() >= timeout {
            let log = fs::read_to_string(&node.log_path).unwrap_or_default();
            return Err(StoreError::Timeout(format!(
                "pg_isready {} port {}: {log}",
                node.name, node.port
            )));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn psql_output(bin: &PostgresBin, node: &PgNode, sql: &str) -> Result<Output> {
    Ok(Command::new(bin.tool("psql"))
        .arg("-h")
        .arg(&node.socket_dir)
        .arg("-p")
        .arg(node.port.to_string())
        .arg("-d")
        .arg("postgres")
        .arg("-v")
        .arg("ON_ERROR_STOP=1")
        .arg("-A")
        .arg("-t")
        .arg("-c")
        .arg(sql)
        .env("PGOPTIONS", "-c statement_timeout=60s")
        .stdin(Stdio::null())
        .output()?)
}

pub struct TestCluster {
    pub _workdir: tempfile::TempDir,
    pub bin: PostgresBin,
    pub primary: PgNode,
    pub standby: Option<PgNode>,
    dummy_controller: Option<Child>,
}

impl Drop for TestCluster {
    fn drop(&mut self) {
        if let Some(mut child) = self.dummy_controller.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = self.primary.stop_fast(&self.bin);
        if let Some(standby) = &self.standby {
            let _ = standby.stop_fast(&self.bin);
        }
    }
}

impl TestCluster {
    pub fn single() -> Result<Self> {
        let bin = PostgresBin::discover()?;
        let workdir = tempfile::Builder::new()
            .prefix("surmount-store")
            .tempdir_in("/tmp")?;
        let port = alloc_port();
        let primary = PgNode {
            name: NodeId::Surmount1,
            data_dir: workdir.path().join("p1/data"),
            socket_dir: workdir.path().join("p1/sock"),
            port,
            log_path: workdir.path().join("p1/pg.log"),
        };
        initdb(&bin, &primary, "local", "")?;
        primary.start(&bin)?;
        let pool = PgPool::connect(&primary.store_config())?;
        apply_crate_migrations(&pool)?;
        Ok(Self {
            _workdir: workdir,
            bin,
            primary,
            standby: None,
            dummy_controller: None,
        })
    }

    pub fn pair() -> Result<Self> {
        let bin = PostgresBin::discover()?;
        let workdir = tempfile::Builder::new()
            .prefix("surmount-store-ha")
            .tempdir_in("/tmp")?;
        let pport = alloc_port();
        let sport = alloc_port();
        let primary = PgNode {
            name: NodeId::Surmount1,
            data_dir: workdir.path().join("p1/data"),
            socket_dir: workdir.path().join("p1/sock"),
            port: pport,
            log_path: workdir.path().join("p1/pg.log"),
        };
        let standby = PgNode {
            name: NodeId::Surmount2,
            data_dir: workdir.path().join("p2/data"),
            socket_dir: workdir.path().join("p2/sock"),
            port: sport,
            log_path: workdir.path().join("p2/pg.log"),
        };
        initdb(&bin, &primary, "remote_apply", "surmount_2")?;
        primary.start(&bin)?;
        let pool = PgPool::connect(&primary.store_config())?;
        apply_crate_migrations(&pool)?;
        drop(pool);
        primary.psql(
            &bin,
            "SET synchronous_commit = local; CREATE ROLE replicator REPLICATION LOGIN;",
        )?;
        basebackup(&bin, &primary, &standby, true)?;
        standby.start(&bin)?;
        wait_sync(&bin, &primary, "surmount_2", Duration::from_secs(30))?;
        Ok(Self {
            _workdir: workdir,
            bin,
            primary,
            standby: Some(standby),
            dummy_controller: None,
        })
    }

    pub fn connect_pool(&self, node: &PgNode) -> Result<PgPool> {
        PgPool::connect(&node.store_config())
    }

    pub fn connect_store(&self, node: &PgNode) -> Result<Arc<dyn HaStore>> {
        surmount_store::connect(&node.store_config())
    }

    pub fn standby(&self) -> &PgNode {
        self.standby.as_ref().expect("pair cluster")
    }

    pub fn writable_count(&self) -> Result<usize> {
        let mut n = 0;
        if self.primary.is_writable(&self.bin)? {
            n += 1;
        }
        if let Some(s) = &self.standby {
            if s.is_writable(&self.bin)? {
                n += 1;
            }
        }
        Ok(n)
    }

    pub fn clear_sync_standby(&self, node: &PgNode) -> Result<()> {
        // PostgreSQL 18 psql -c wraps multiple statements in one
        // transaction. ALTER SYSTEM cannot run inside a transaction.
        node.psql(&self.bin, "ALTER SYSTEM SET synchronous_standby_names = ''")?;
        node.psql(&self.bin, "SELECT pg_reload_conf();")?;
        Ok(())
    }

    pub fn spawn_dummy_controller_and_watchdog(&mut self) -> Result<()> {
        let child = Command::new("sleep")
            .arg("3600")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let pid = child.id();
        let bin = PostgresBin {
            bindir: self.bin.bindir.clone(),
        };
        let node = self.primary.clone();
        thread::spawn(move || {
            loop {
                if !pid_alive(pid) {
                    let _ = node.stop_immediate(&bin);
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        });
        self.dummy_controller = Some(child);
        thread::sleep(Duration::from_millis(100));
        Ok(())
    }

    pub fn kill_dummy_controller(&mut self) -> Result<()> {
        if let Some(mut child) = self.dummy_controller.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        Ok(())
    }

    pub fn sleep_fence_window(&self) {
        thread::sleep(Duration::from_millis(800));
    }

    pub fn rejoin_old_primary_as_standby(&self) -> Result<()> {
        let standby = self.standby();
        if self.primary.is_running(&self.bin) {
            self.primary.stop_fast(&self.bin)?;
        }
        match rewind(&self.bin, &self.primary, standby) {
            Ok(()) => {}
            Err(_) => {
                basebackup(&self.bin, standby, &self.primary, false)?;
            }
        }
        self.primary.start(&self.bin)?;
        if !self.primary.is_in_recovery(&self.bin)? {
            return Err(StoreError::postgres(
                "rejoin",
                "old primary started writable; expected recovery",
            ));
        }
        wait_replay(&self.bin, standby, &self.primary, Duration::from_secs(30))
    }
}

fn pid_alive(pid: u32) -> bool {
    Path::new("/proc").join(pid.to_string()).exists()
}

fn initdb(bin: &PostgresBin, node: &PgNode, sync_commit: &str, standby_app: &str) -> Result<()> {
    fs::create_dir_all(&node.socket_dir)?;
    if let Some(parent) = node.log_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let output = Command::new(bin.tool("initdb"))
        .arg("--data-checksums")
        .arg("--locale=C")
        .arg("--encoding=UTF8")
        .arg("--auth-local=trust")
        .arg("--no-sync")
        .arg("-D")
        .arg(&node.data_dir)
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(StoreError::Config(format!(
            "initdb: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    write_conf(node, sync_commit, standby_app)?;
    write_hba(&node.data_dir)?;
    Ok(())
}

fn write_conf(node: &PgNode, sync_commit: &str, standby_app: &str) -> Result<()> {
    let names = if standby_app.is_empty() {
        String::new()
    } else {
        format!("synchronous_standby_names = 'FIRST 1 ({standby_app})'\n")
    };
    let body = format!(
        "listen_addresses = ''\n\
         port = {}\n\
         unix_socket_directories = '{}'\n\
         unix_socket_permissions = 0700\n\
         wal_level = replica\n\
         fsync = on\n\
         full_page_writes = on\n\
         wal_log_hints = on\n\
         wal_compression = on\n\
         synchronous_commit = {sync_commit}\n\
         {names}\
         hot_standby = on\n\
         hot_standby_feedback = on\n\
         max_wal_senders = 10\n\
         max_replication_slots = 10\n\
         wal_keep_size = 64MB\n\
         archive_mode = off\n\
         max_connections = 40\n\
         shared_buffers = 16MB\n\
         logging_collector = off\n",
        node.port,
        node.socket_dir.display()
    );
    fs::write(node.data_dir.join("postgresql.conf"), body)?;
    Ok(())
}

fn write_hba(data_dir: &Path) -> Result<()> {
    fs::write(
        data_dir.join("pg_hba.conf"),
        "local all all trust\nlocal replication all trust\n",
    )?;
    Ok(())
}

fn basebackup(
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
        return Err(StoreError::Config(format!(
            "pg_basebackup: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    write_conf(standby, "on", "")?;
    write_hba(&standby.data_dir)?;
    rewrite_primary_conninfo(standby, primary)?;
    Ok(())
}

fn rewrite_primary_conninfo(standby: &PgNode, primary: &PgNode) -> Result<()> {
    // Product replication.rs rewrite_primary_conninfo, not a test-side rewrite.
    surmount_pg_ha::replication::rewrite_primary_conninfo(
        &ha_pg_node(standby)?,
        &ha_pg_node(primary)?,
    )
    .map_err(|err| StoreError::Config(err.to_string()))
}

fn ha_pg_node(node: &PgNode) -> Result<surmount_pg_ha::PgNode> {
    let name = match node.name {
        NodeId::Surmount1 => surmount_pg_ha::NodeName::Surmount1,
        NodeId::Surmount2 => surmount_pg_ha::NodeName::Surmount2,
        NodeId::Witness => {
            return Err(StoreError::Config(
                "witness is not a replication pair node".to_string(),
            ));
        }
    };
    Ok(surmount_pg_ha::PgNode {
        name,
        data_dir: node.data_dir.clone(),
        socket_dir: node.socket_dir.clone(),
        port: node.port,
        log_path: node.log_path.clone(),
    })
}

fn rewind(bin: &PostgresBin, target: &PgNode, source: &PgNode) -> Result<()> {
    let output = Command::new(bin.tool("pg_rewind"))
        .arg("--target-pgdata")
        .arg(&target.data_dir)
        .arg("--source-server")
        .arg(format!(
            "host={} port={} user=replicator dbname=postgres",
            source.socket_dir.display(),
            source.port
        ))
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(StoreError::Config(format!(
            "pg_rewind: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    fs::write(target.data_dir.join("standby.signal"), "")?;
    write_conf(target, "on", "")?;
    write_hba(&target.data_dir)?;
    rewrite_primary_conninfo(target, source)?;
    Ok(())
}

fn wait_sync(bin: &PostgresBin, primary: &PgNode, app: &str, timeout: Duration) -> Result<()> {
    let start = Instant::now();
    loop {
        let sql =
            format!("SELECT sync_state FROM pg_stat_replication WHERE application_name = '{app}';");
        if let Ok(state) = primary.psql(bin, &sql) {
            if state.trim() == "sync" {
                return Ok(());
            }
        }
        if start.elapsed() >= timeout {
            return Err(StoreError::Timeout(format!(
                "standby {app} did not reach sync_state=sync"
            )));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn wait_replay(
    bin: &PostgresBin,
    primary: &PgNode,
    standby: &PgNode,
    timeout: Duration,
) -> Result<()> {
    let start = Instant::now();
    loop {
        let primary_lsn = primary.psql(bin, "SELECT pg_current_wal_lsn()::text;")?;
        let replay = standby.psql(bin, "SELECT pg_last_wal_replay_lsn()::text;")?;
        if !replay.is_empty() && replay == primary_lsn {
            return Ok(());
        }
        let caught = standby.psql(
            bin,
            &format!("SELECT pg_last_wal_replay_lsn() >= '{primary_lsn}'::pg_lsn;"),
        );
        if let Ok(v) = caught {
            if v.trim() == "t" {
                return Ok(());
            }
        }
        if start.elapsed() >= timeout {
            return Err(StoreError::Timeout(format!(
                "replay not caught up primary={primary_lsn} standby={replay}"
            )));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

pub const PEM: &str = concat!(
    "-----BEGIN ",
    "OPENSSH PRIVATE KEY-----\n",
    "fake\n",
    "-----END ",
    "OPENSSH PRIVATE KEY-----"
);
