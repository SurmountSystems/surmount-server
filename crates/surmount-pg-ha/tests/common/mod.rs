//! Dest test cluster: two real PostgreSQL 18 instances on Unix sockets.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU16, Ordering};
use std::thread;
use std::time::Duration;

use surmount_pg_ha::config::{HaConfig, HaTimings};
use surmount_pg_ha::error::{Error, Result};
use surmount_pg_ha::node::NodeName;
use surmount_pg_ha::postgres_bin::PostgresBin;
use surmount_pg_ha::postgres_ctl::PgNode;
use surmount_pg_ha::replication;
use surmount_pg_ha::state::ClusterState;
use tempfile::TempDir;

static NEXT_PORT: AtomicU16 = AtomicU16::new(26_000);

#[allow(dead_code)]
pub struct TestCluster {
    pub _workdir: TempDir,
    pub bin: PostgresBin,
    pub primary: PgNode,
    pub standby: PgNode,
    pub primary_state: PathBuf,
    pub standby_state: PathBuf,
    pub primary_config: PathBuf,
    pub standby_config: PathBuf,
    pub timings: HaTimings,
    controller: Option<Child>,
    standby_controller: Option<Child>,
    watchdog: Option<Child>,
}

#[allow(dead_code)]
impl TestCluster {
    pub fn bootstrap() -> Result<Self> {
        let bin = PostgresBin::discover()?;
        let workdir = tempfile::Builder::new()
            .prefix("pgha")
            .tempdir_in("/tmp")
            .map_err(Error::from)?;
        let timings = HaTimings::dest_test();
        let primary_port = NEXT_PORT.fetch_add(1, Ordering::Relaxed);
        let standby_port = NEXT_PORT.fetch_add(1, Ordering::Relaxed);
        let root = workdir.path();
        let primary = PgNode {
            name: NodeName::Surmount1,
            data_dir: root.join("p1/data"),
            socket_dir: root.join("p1/sock"),
            port: primary_port,
            log_path: root.join("p1/pg.log"),
        };
        let standby = PgNode {
            name: NodeName::Surmount2,
            data_dir: root.join("p2/data"),
            socket_dir: root.join("p2/sock"),
            port: standby_port,
            log_path: root.join("p2/pg.log"),
        };
        replication::bootstrap_pair(&bin, &primary, &standby)?;
        let primary_state = root.join("p1/state.json");
        let standby_state = root.join("p2/state.json");
        let mut pstate = ClusterState::boot_fenced(NodeName::Surmount1);
        pstate.fenced = false;
        pstate.role = surmount_pg_ha::Role::Primary;
        pstate.epoch = 1;
        pstate.primary = NodeName::Surmount1;
        pstate.store(&primary_state)?;
        let mut sstate = ClusterState::boot_fenced(NodeName::Surmount1);
        sstate.fenced = false;
        sstate.role = surmount_pg_ha::Role::Standby;
        sstate.epoch = 1;
        sstate.primary = NodeName::Surmount1;
        sstate.store(&standby_state)?;
        let primary_config = root.join("p1/ha.json");
        let standby_config = root.join("p2/ha.json");
        write_node_config(
            &primary_config,
            NodeName::Surmount1,
            &primary,
            primary_state.clone(),
            root.join("lease/p1.sock"),
            root.join("lease/p2.sock"),
            &bin,
            timings,
        )?;
        write_node_config(
            &standby_config,
            NodeName::Surmount2,
            &standby,
            standby_state.clone(),
            root.join("lease/p2.sock"),
            root.join("lease/p1.sock"),
            &bin,
            timings,
        )?;
        Ok(Self {
            _workdir: workdir,
            bin,
            primary,
            standby,
            primary_state,
            standby_state,
            primary_config,
            standby_config,
            timings,
            controller: None,
            standby_controller: None,
            watchdog: None,
        })
    }

    pub fn crate_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    pub fn ha_bin() -> PathBuf {
        PathBuf::from(env!("CARGO_BIN_EXE_surmount-pg-ha"))
    }

    pub fn write_kv_on_primary(&self, epoch: u64, k: &str, v: &str) -> Result<()> {
        replication::write_with_epoch(&self.bin, &self.primary, epoch, k, v)
    }

    pub fn read_kv(&self, node: &PgNode, k: &str) -> Result<String> {
        replication::read_kv(&self.bin, node, k)
    }

    pub fn writable_count(&self) -> Result<usize> {
        replication::writable_primary_count(&self.bin, &self.primary, &self.standby)
    }

    pub fn spawn_controller_and_watchdog(&mut self) -> Result<()> {
        // Standby binds its lease socket first so the primary's first send
        // does not ENOENT and start the self-fence timer.
        let standby_child = Command::new(Self::ha_bin())
            .arg("run")
            .arg("--config")
            .arg(&self.standby_config)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()?;
        thread::sleep(Duration::from_millis(80));
        let child = Command::new(Self::ha_bin())
            .arg("run")
            .arg("--config")
            .arg(&self.primary_config)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()?;
        let pid = child.id();
        let watchdog = Command::new(Self::ha_bin())
            .arg("watchdog")
            .arg("--controller-pid")
            .arg(pid.to_string())
            .arg("--data-dir")
            .arg(&self.primary.data_dir)
            .arg("--state")
            .arg(&self.primary_state)
            .arg("--postgres-bin-dir")
            .arg(&self.bin.bindir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()?;
        self.standby_controller = Some(standby_child);
        self.controller = Some(child);
        self.watchdog = Some(watchdog);
        thread::sleep(Duration::from_millis(250));
        Ok(())
    }

    pub fn kill_controller(&mut self) -> Result<()> {
        if let Some(mut child) = self.controller.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        Ok(())
    }

    fn kill_standby_controller(&mut self) {
        if let Some(mut child) = self.standby_controller.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn cut_lease_sockets(&self) -> Result<()> {
        let cfg = HaConfig::load(&self.primary_config)?;
        let _ = std::fs::remove_file(&cfg.lease_socket);
        let _ = std::fs::remove_file(&cfg.peer_lease_socket);
        Ok(())
    }

    pub fn sleep_promote_window(&self) {
        // promote_after plus pg_ctl promote and epoch bump.
        thread::sleep(self.timings.promote_after() + Duration::from_secs(8));
    }

    pub fn sleep_fence_window(&self) {
        thread::sleep(self.timings.self_fence_after() + Duration::from_millis(150));
    }
}

impl Drop for TestCluster {
    fn drop(&mut self) {
        let _ = self.kill_controller();
        self.kill_standby_controller();
        if let Some(mut w) = self.watchdog.take() {
            let _ = w.kill();
            let _ = w.wait();
        }
        let _ = self.standby.stop_fast(&self.bin);
        let _ = self.primary.stop_fast(&self.bin);
    }
}

fn write_node_config(
    path: &Path,
    node_name: NodeName,
    node: &PgNode,
    state_path: PathBuf,
    lease_socket: PathBuf,
    peer_lease_socket: PathBuf,
    bin: &PostgresBin,
    timings: HaTimings,
) -> Result<()> {
    let cfg = HaConfig {
        node_name,
        preferred_primary: NodeName::Surmount1,
        peer: node_name.peer(),
        data_dir: node.data_dir.clone(),
        state_path,
        postgres_bin_dir: bin.bindir.clone(),
        port: node.port,
        socket_dir: node.socket_dir.clone(),
        lease_socket,
        peer_lease_socket,
        timings,
        synchronous_commit: replication::SYNCHRONOUS_COMMIT.to_string(),
    };
    cfg.write(path)
}
