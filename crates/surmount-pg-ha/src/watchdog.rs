//! Sibling watchdog process. If the controller pid vanishes, fence PostgreSQL
//! before the standby promote window.

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use crate::error::Result;
use crate::node::Role;
use crate::postgres_bin::PostgresBin;
use crate::postgres_ctl::pg_ctl_status;
use crate::state::ClusterState;

pub fn pid_exists(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    // SAFETY: kill(pid, 0) is a POSIX existence probe.
    let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
    rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// Wait until the controller pid is gone, then stop postgres and persist fenced.
pub fn run_watchdog_until_controller_exits(
    controller_pid: u32,
    data_dir: &Path,
    state_path: &Path,
    postgres_bin_dir: &Path,
) -> Result<()> {
    while pid_exists(controller_pid) {
        thread::sleep(Duration::from_millis(50));
    }
    fence_postgres_for_watchdog(postgres_bin_dir, data_dir)?;
    if let Ok(mut state) = ClusterState::load(state_path) {
        state.fenced = true;
        state.role = Role::Fenced;
        let _ = state.store(state_path);
    }
    Ok(())
}

pub fn spawn_watchdog_process(
    bin_path: &PathBuf,
    controller_pid: u32,
    data_dir: &PathBuf,
    state_path: &PathBuf,
    postgres_bin_dir: &PathBuf,
) -> Result<std::process::Child> {
    let mut cmd = Command::new(bin_path);
    cmd.arg("watchdog")
        .arg("--controller-pid")
        .arg(controller_pid.to_string())
        .arg("--data-dir")
        .arg(data_dir)
        .arg("--state")
        .arg(state_path)
        .arg("--postgres-bin-dir")
        .arg(postgres_bin_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit());
    // SAFETY: setsid so SIGKILL of the controller does not take the watchdog.
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(cmd.spawn()?)
}

pub fn fence_postgres_for_watchdog(postgres_bin_dir: &Path, data_dir: &Path) -> Result<()> {
    let bin = PostgresBin::from_bindir(postgres_bin_dir)?;
    if !pg_ctl_status(&bin, data_dir) {
        return Ok(());
    }
    let _ = Command::new(bin.tool("pg_ctl"))
        .arg("-D")
        .arg(data_dir)
        .arg("-m")
        .arg("immediate")
        .arg("-w")
        .arg("-t")
        .arg("10")
        .arg("stop")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    Ok(())
}
