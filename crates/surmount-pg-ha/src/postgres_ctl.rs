//! Start, stop, and query a PostgreSQL 18 instance via `pg_ctl` / `psql`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::config::HaConfig;
use crate::error::{Error, Result};
use crate::node::NodeName;
use crate::postgres_bin::PostgresBin;

/// One PostgreSQL 18 data directory plus unix socket.
#[derive(Clone, Debug)]
pub struct PgNode {
    pub name: NodeName,
    pub data_dir: PathBuf,
    pub socket_dir: PathBuf,
    pub port: u16,
    pub log_path: PathBuf,
}

impl PgNode {
    pub fn from_config(config: &HaConfig) -> Self {
        let log_path = config
            .data_dir
            .parent()
            .map(|parent| parent.join("pg.log"))
            .unwrap_or_else(|| config.data_dir.join("pg.log"));
        Self {
            name: config.node_name,
            data_dir: config.data_dir.clone(),
            socket_dir: config.socket_dir.clone(),
            port: config.port,
            log_path,
        }
    }

    pub fn is_in_recovery(&self, bin: &PostgresBin) -> Result<bool> {
        let out = self.psql(bin, "SELECT pg_is_in_recovery();")?;
        Ok(out.trim().eq_ignore_ascii_case("t") || out.trim() == "true")
    }

    pub fn transaction_read_only(&self, bin: &PostgresBin) -> Result<bool> {
        let out = self.psql(bin, "SHOW transaction_read_only;")?;
        Ok(out.trim().eq_ignore_ascii_case("on"))
    }

    pub fn is_writable(&self, bin: &PostgresBin) -> Result<bool> {
        if !self.is_running(bin) {
            return Ok(false);
        }
        if self.is_in_recovery(bin)? {
            return Ok(false);
        }
        Ok(!self.transaction_read_only(bin)?)
    }

    pub fn is_running(&self, bin: &PostgresBin) -> bool {
        pg_ctl_status(bin, &self.data_dir)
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
            return Err(Error::CommandFailed {
                program: "pg_ctl start".to_string(),
                status: status.status,
                stderr: format!("{}\n{}", String::from_utf8_lossy(&status.stderr), log),
            });
        }
        wait_ready(self, bin, Duration::from_secs(30))
    }

    pub fn stop_fast(&self, bin: &PostgresBin) -> Result<()> {
        self.stop_mode(bin, "fast", "30")
    }

    /// Fence path: SIGQUIT, no checkpoint wait.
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
            return Err(Error::CommandFailed {
                program: format!("pg_ctl stop -m {mode}"),
                status: status.status,
                stderr: String::from_utf8_lossy(&status.stderr).into_owned(),
            });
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
            return Err(Error::CommandFailed {
                program: "pg_ctl promote".to_string(),
                status: status.status,
                stderr: String::from_utf8_lossy(&status.stderr).into_owned(),
            });
        }
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if !self.is_in_recovery(bin)? {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(Error::Timeout(format!(
                    "{} still in recovery after pg_ctl promote",
                    self.name
                )));
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    pub fn psql(&self, bin: &PostgresBin, sql: &str) -> Result<String> {
        let output = psql_output(bin, self, sql)?;
        if !output.status.success() {
            return Err(Error::CommandFailed {
                program: "psql".to_string(),
                status: output.status,
                stderr: format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&output.stderr),
                    String::from_utf8_lossy(&output.stdout)
                ),
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }
}

pub fn pg_ctl_status(bin: &PostgresBin, data_dir: &Path) -> bool {
    Command::new(bin.tool("pg_ctl"))
        .arg("-D")
        .arg(data_dir)
        .arg("status")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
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
            return Err(Error::Timeout(format!(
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
