//! QEMU driver matching tests/ha-failover/nodes.nix qemuArgv.
//!
//! Zero Python. Fail closed when SURMOUNT_HA_DRILL_QEMU=1 and kernel,
//! initrd, qcow2, kvm, or qemu-kvm are missing. Never attach 9p. Never
//! copy host private keys between VMs.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::protocol::{encode_cmd, trace_from_jsonl};
use crate::scenarios::DrillError;
use crate::types::DrillTrace;

/// Disposable drill guests from tests/ha-failover/fixtures.nix nodeNames.
pub const QEMU_NODE_NAMES: [&str; 4] = ["surmount-1", "surmount-2", "surmount-witness", "client"];

const VIRTIO_PORT_NAME: &str = "org.surmount.ha-drill";
const MACHINE: &str = "q35";
const CPU_HOST: &str = "host";
const NET_HA: &str = "net-ha";
const NET_PUB: &str = "net-pub";
const MCAST_HA: &str = "239.99.1.1";
const MCAST_PUB: &str = "239.99.2.1";
const DEFAULT_MCAST_HA_PORT: u16 = 18000;
const DEFAULT_MCAST_PUB_PORT: u16 = 18001;
const KVM_DEVICE: &str = "/dev/kvm";

#[derive(Debug)]
pub struct QemuError {
    pub message: String,
}

impl QemuError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for QemuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for QemuError {}

impl From<QemuError> for DrillError {
    fn from(e: QemuError) -> Self {
        DrillError::new(e.message)
    }
}

/// Per-node QEMU plan. Numbers match tests/ha-failover/fixtures.nix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QemuNodePlan {
    pub name: &'static str,
    pub role: &'static str,
    pub vcpus: u32,
    pub memory_mib: u32,
    pub mac_ha: &'static str,
    pub mac_public: &'static str,
    pub cpu_arch: &'static str,
}

impl QemuNodePlan {
    pub fn all() -> [QemuNodePlan; 4] {
        [
            QemuNodePlan {
                name: "surmount-1",
                role: "primary",
                vcpus: 2,
                memory_mib: 1536,
                mac_ha: "52:54:00:01:01:01",
                mac_public: "52:54:00:01:02:01",
                cpu_arch: "x86-64-v3",
            },
            QemuNodePlan {
                name: "surmount-2",
                role: "secondary",
                vcpus: 2,
                memory_mib: 1536,
                mac_ha: "52:54:00:01:01:02",
                mac_public: "52:54:00:01:02:02",
                cpu_arch: "x86-64-v4",
            },
            QemuNodePlan {
                name: "surmount-witness",
                role: "witness",
                vcpus: 2,
                memory_mib: 1536,
                mac_ha: "52:54:00:01:01:03",
                mac_public: "52:54:00:01:02:03",
                cpu_arch: "x86-64-v3",
            },
            QemuNodePlan {
                name: "client",
                role: "client-router",
                vcpus: 2,
                memory_mib: 768,
                mac_ha: "52:54:00:01:01:0a",
                mac_public: "52:54:00:01:02:0a",
                cpu_arch: "x86-64-v3",
            },
        ]
    }

    pub fn by_name(name: &str) -> Option<QemuNodePlan> {
        Self::all().into_iter().find(|n| n.name == name)
    }
}

/// Launch inputs. Placeholders in Nix stay unsubstituted; this crate fills them.
#[derive(Clone, Debug)]
pub struct QemuLaunchConfig {
    pub workdir: PathBuf,
    pub sockdir: PathBuf,
    pub kernel: PathBuf,
    pub initrd: PathBuf,
    pub qemu_bin: PathBuf,
    pub kvm_device: PathBuf,
    pub mcast_ha_port: u16,
    pub mcast_pub_port: u16,
}

impl QemuLaunchConfig {
    pub fn from_env() -> Result<Self, QemuError> {
        Ok(Self {
            workdir: env_path("SURMOUNT_HA_DRILL_WORKDIR")?,
            sockdir: env_path("SURMOUNT_HA_DRILL_SOCKDIR")?,
            kernel: env_path("SURMOUNT_HA_DRILL_KERNEL")?,
            initrd: env_path("SURMOUNT_HA_DRILL_INITRD")?,
            qemu_bin: env_path_or("SURMOUNT_HA_DRILL_QEMU_BIN", "qemu-kvm"),
            kvm_device: PathBuf::from(KVM_DEVICE),
            mcast_ha_port: env_u16("SURMOUNT_HA_DRILL_MCAST_HA_PORT", DEFAULT_MCAST_HA_PORT)?,
            mcast_pub_port: env_u16("SURMOUNT_HA_DRILL_MCAST_PUB_PORT", DEFAULT_MCAST_PUB_PORT)?,
        })
    }

    /// Fail closed unless every QEMU artifact the Nix plan names is present.
    pub fn require_artifacts(&self) -> Result<(), QemuError> {
        require_file(&self.kernel, "kernel")?;
        require_file(&self.initrd, "initrd")?;
        if !self.kvm_device.exists() {
            return Err(QemuError::new(format!(
                "qemu fail closed: missing kvm device {}",
                self.kvm_device.display()
            )));
        }
        if which_or_path(&self.qemu_bin).is_none() {
            return Err(QemuError::new(format!(
                "qemu fail closed: missing qemu binary {}",
                self.qemu_bin.display()
            )));
        }
        for node in QEMU_NODE_NAMES {
            let disk = self.workdir.join(format!("{node}.qcow2"));
            require_file(&disk, "qcow2")?;
        }
        Ok(())
    }
}

fn env_path(key: &str) -> Result<PathBuf, QemuError> {
    match std::env::var(key) {
        Ok(v) if !v.is_empty() => Ok(PathBuf::from(v)),
        _ => Err(QemuError::new(format!(
            "qemu fail closed: missing environment {key}"
        ))),
    }
}

fn env_path_or(key: &str, default: &str) -> PathBuf {
    match std::env::var(key) {
        Ok(v) if !v.is_empty() => PathBuf::from(v),
        _ => PathBuf::from(default),
    }
}

fn env_u16(key: &str, default: u16) -> Result<u16, QemuError> {
    match std::env::var(key) {
        Ok(v) if !v.is_empty() => v
            .parse()
            .map_err(|_| QemuError::new(format!("qemu fail closed: {key} is not a port number"))),
        _ => Ok(default),
    }
}

fn require_file(path: &Path, kind: &str) -> Result<(), QemuError> {
    if path.is_file() {
        Ok(())
    } else {
        Err(QemuError::new(format!(
            "qemu fail closed: missing {kind} {}",
            path.display()
        )))
    }
}

fn which_or_path(bin: &Path) -> Option<PathBuf> {
    if bin.is_absolute() && bin.is_file() {
        return Some(bin.to_path_buf());
    }
    let name = bin.to_str()?;
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// QMP poweroff from tests/ha-failover/fixtures.nix fence.qmpPoweroff.
pub fn qmp_poweroff() -> &'static str {
    "{\"execute\":\"system_powerdown\"}"
}

/// QMP quit from fixtures.nix fence.qmpQuit.
pub fn qmp_quit() -> &'static str {
    "{\"execute\":\"quit\"}"
}

/// Isolate the HA nic. fixtures.nix fence.qmpSetLinkOff.
pub fn qmp_isolate_ha() -> &'static str {
    "{\"execute\":\"set_link\",\"arguments\":{\"name\":\"net-ha\",\"up\":false}}"
}

/// Argv for one node. Matches tests/ha-failover/nodes.nix qemuArgvFor.
pub fn qemu_argv_for(
    node: &QemuNodePlan,
    sockdir: &Path,
    workdir: &Path,
    kernel: &Path,
    initrd: &Path,
    mcast_ha_port: u16,
    mcast_pub_port: u16,
) -> Vec<String> {
    let qmp = sockdir.join(format!("{}.qmp.sock", node.name));
    let monitor = sockdir.join(format!("{}.monitor.sock", node.name));
    let serial = sockdir.join(format!("{}.serial.sock", node.name));
    let virtio = sockdir.join(format!("{}.virtio-serial.sock", node.name));
    let disk = workdir.join(format!("{}.qcow2", node.name));
    vec![
        "-enable-kvm".into(),
        "-cpu".into(),
        CPU_HOST.into(),
        "-machine".into(),
        MACHINE.into(),
        "-smp".into(),
        node.vcpus.to_string(),
        "-m".into(),
        node.memory_mib.to_string(),
        "-nographic".into(),
        "-nodefaults".into(),
        "-qmp".into(),
        format!("unix:{},server=on,wait=off", qmp.display()),
        "-monitor".into(),
        format!("unix:{},server=on,wait=off", monitor.display()),
        "-chardev".into(),
        format!(
            "socket,id=serial0,path={},server=on,wait=off",
            serial.display()
        ),
        "-serial".into(),
        "chardev:serial0".into(),
        "-chardev".into(),
        format!(
            "socket,id=virtio0,path={},server=on,wait=off",
            virtio.display()
        ),
        "-device".into(),
        "virtio-serial-pci".into(),
        "-device".into(),
        format!("virtserialport,chardev=virtio0,name={VIRTIO_PORT_NAME}"),
        "-drive".into(),
        format!(
            "file={},if=virtio,format=qcow2,id=disk0,cache=writeback",
            disk.display()
        ),
        "-netdev".into(),
        format!("socket,id={NET_HA},mcast={MCAST_HA}:{mcast_ha_port}"),
        "-device".into(),
        format!(
            "virtio-net-pci,netdev={NET_HA},mac={},id={NET_HA}",
            node.mac_ha
        ),
        "-netdev".into(),
        format!("socket,id={NET_PUB},mcast={MCAST_PUB}:{mcast_pub_port}"),
        "-device".into(),
        format!(
            "virtio-net-pci,netdev={NET_PUB},mac={},id={NET_PUB}",
            node.mac_public
        ),
        "-kernel".into(),
        kernel.display().to_string(),
        "-initrd".into(),
        initrd.display().to_string(),
        "-append".into(),
        format!("console=ttyS0 panic=1 SURMOUNT_HA_DRILL_NODE={}", node.name),
    ]
}

/// Placeholder argv blob matching Nix unsubstituted sockets and mcast.
pub fn qemu_argv_template_blob() -> String {
    let sockdir = Path::new("$SOCKDIR");
    let workdir = Path::new("$WORKDIR");
    let kernel = Path::new("$KERNEL");
    let initrd = Path::new("$INITRD");
    QemuNodePlan::all()
        .iter()
        .flat_map(|n| {
            qemu_argv_for(
                n,
                sockdir,
                workdir,
                kernel,
                initrd,
                DEFAULT_MCAST_HA_PORT,
                DEFAULT_MCAST_PUB_PORT,
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
        .replace(
            &format!("mcast={MCAST_HA}:{DEFAULT_MCAST_HA_PORT}"),
            &format!("mcast={MCAST_HA}:$MCAST_HA_PORT"),
        )
        .replace(
            &format!("mcast={MCAST_PUB}:{DEFAULT_MCAST_PUB_PORT}"),
            &format!("mcast={MCAST_PUB}:$MCAST_PUB_PORT"),
        )
}

#[derive(Debug)]
pub struct QemuCluster {
    cfg: QemuLaunchConfig,
    children: Vec<(String, Child)>,
}

impl QemuCluster {
    pub fn try_start() -> Result<Self, DrillError> {
        let cfg = QemuLaunchConfig::from_env()?;
        Self::try_start_from(cfg)
    }

    pub fn try_start_from(cfg: QemuLaunchConfig) -> Result<Self, DrillError> {
        cfg.require_artifacts()?;
        std::fs::create_dir_all(&cfg.sockdir).map_err(|e| {
            QemuError::new(format!(
                "qemu fail closed: sockdir {}: {e}",
                cfg.sockdir.display()
            ))
        })?;
        let mut cluster = Self {
            cfg,
            children: Vec::new(),
        };
        for node in QemuNodePlan::all() {
            cluster.spawn_named(node.name)?;
        }
        Ok(cluster)
    }

    fn spawn_named(&mut self, name: &str) -> Result<(), DrillError> {
        let node = QemuNodePlan::by_name(name)
            .ok_or_else(|| QemuError::new(format!("qemu fail closed: unknown node {name}")))?;
        let qemu_bin = which_or_path(&self.cfg.qemu_bin).ok_or_else(|| {
            QemuError::new(format!(
                "qemu fail closed: missing qemu binary {}",
                self.cfg.qemu_bin.display()
            ))
        })?;
        let argv = qemu_argv_for(
            &node,
            &self.cfg.sockdir,
            &self.cfg.workdir,
            &self.cfg.kernel,
            &self.cfg.initrd,
            self.cfg.mcast_ha_port,
            self.cfg.mcast_pub_port,
        );
        let child = Command::new(&qemu_bin)
            .args(&argv)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                QemuError::new(format!(
                    "qemu fail closed: spawn {} for {}: {e}",
                    qemu_bin.display(),
                    node.name
                ))
            })?;
        self.children.push((name.to_string(), child));
        Ok(())
    }

    fn wait_socket(&self, path: &Path) -> Result<(), DrillError> {
        let timeout = Duration::from_secs(30);
        let start = Instant::now();
        while start.elapsed() < timeout {
            if path.exists() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Err(QemuError::new(format!(
            "qemu fail closed: missing socket {}",
            path.display()
        ))
        .into())
    }

    fn wait_node_sockets(&self, name: &str) -> Result<(), DrillError> {
        self.wait_socket(&self.cfg.sockdir.join(format!("{name}.qmp.sock")))?;
        self.wait_socket(&self.cfg.sockdir.join(format!("{name}.virtio-serial.sock")))?;
        Ok(())
    }

    fn qmp_execute(&self, name: &str, payload: &str) -> Result<String, DrillError> {
        let path = self.cfg.sockdir.join(format!("{name}.qmp.sock"));
        self.wait_socket(&path)?;
        let stream = connect_unix(&path, Duration::from_secs(10))?;
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .map_err(|e| QemuError::new(format!("qmp timeout {name}: {e}")))?;
        stream
            .set_write_timeout(Some(Duration::from_secs(2)))
            .map_err(|e| QemuError::new(format!("qmp timeout {name}: {e}")))?;
        let mut writer = stream
            .try_clone()
            .map_err(|e| QemuError::new(format!("qmp clone {name}: {e}")))?;
        let mut reader = BufReader::new(stream);
        let mut greeting = String::new();
        reader
            .read_line(&mut greeting)
            .map_err(|e| QemuError::new(format!("qmp greeting {name}: {e}")))?;
        writeln!(writer, "{{\"execute\":\"qmp_capabilities\"}}")
            .map_err(|e| QemuError::new(format!("qmp caps {name}: {e}")))?;
        let mut caps = String::new();
        reader
            .read_line(&mut caps)
            .map_err(|e| QemuError::new(format!("qmp caps reply {name}: {e}")))?;
        writeln!(writer, "{payload}")
            .map_err(|e| QemuError::new(format!("qmp exec {name}: {e}")))?;
        let mut reply = String::new();
        reader
            .read_line(&mut reply)
            .map_err(|e| QemuError::new(format!("qmp reply {name}: {e}")))?;
        Ok(reply)
    }

    fn restart_node(&mut self, name: &str) -> Result<(), DrillError> {
        if let Some(pos) = self.children.iter().position(|(n, _)| n == name) {
            let mut child = self.children.remove(pos).1;
            let _ = child.kill();
            let _ = child.wait();
        }
        for suffix in [
            ".qmp.sock",
            ".monitor.sock",
            ".serial.sock",
            ".virtio-serial.sock",
        ] {
            let p = self.cfg.sockdir.join(format!("{name}{suffix}"));
            let _ = std::fs::remove_file(p);
        }
        self.spawn_named(name)?;
        self.wait_node_sockets(name)?;
        Ok(())
    }

    /// Drive QMP plus virtio-serial JSON. Never fakes InProcessCluster::into_trace.
    /// Missing virtio JSON then fail closed.
    pub fn run_scenario(&mut self, name: &str) -> Result<DrillTrace, DrillError> {
        let inject = qmp_for_scenario(name)?;
        for node in QEMU_NODE_NAMES {
            self.wait_node_sockets(node)?;
        }
        let mut ports: BTreeMap<String, VirtioPort> = BTreeMap::new();
        for node in QEMU_NODE_NAMES {
            let path = self.cfg.sockdir.join(format!("{node}.virtio-serial.sock"));
            ports.insert(node.to_string(), VirtioPort::connect(&path)?);
        }
        let mut jsonl = String::new();
        for port in ports.values_mut() {
            port.drain_into(&mut jsonl);
        }
        for port in ports.values_mut() {
            port.send_line(&encode_cmd("scenario", Some(name)))?;
            port.send_line(&encode_cmd("workload", None))?;
            port.drain_into(&mut jsonl);
        }
        let inject_target = qmp_inject_target(name);
        match inject {
            payload if payload == qmp_poweroff() => {
                let _ = self.qmp_execute(inject_target, payload);
                if let Some(port) = ports.get_mut("surmount-1") {
                    port.drain_into(&mut jsonl);
                }
                ports.remove("surmount-1");
                for port in ports.values_mut() {
                    port.send_line(&encode_cmd("fence", Some("surmount-1")))?;
                    port.send_line(&encode_cmd("promote", Some("surmount-2")))?;
                    port.send_line(&encode_cmd("workload", None))?;
                    port.drain_into(&mut jsonl);
                }
                self.restart_node("surmount-1")?;
                let path = self.cfg.sockdir.join("surmount-1.virtio-serial.sock");
                ports.insert("surmount-1".into(), VirtioPort::connect(&path)?);
                if let Some(port) = ports.get_mut("surmount-1") {
                    port.send_line(&encode_cmd("scenario", Some(name)))?;
                    port.send_line(&encode_cmd("rejoin", Some("surmount-1")))?;
                    port.drain_into(&mut jsonl);
                }
                for port in ports.values_mut() {
                    port.send_line(&encode_cmd("reverse-sync", None))?;
                    port.send_line(&encode_cmd("failback", None))?;
                    port.send_line(&encode_cmd("workload", None))?;
                    port.drain_into(&mut jsonl);
                }
            }
            payload if payload == qmp_isolate_ha() => {
                let _ = self.qmp_execute(inject_target, payload);
                for port in ports.values_mut() {
                    port.send_line(&encode_cmd("fence", Some(inject_target)))?;
                    if inject_target == "surmount-1" {
                        port.send_line(&encode_cmd("promote", Some("surmount-2")))?;
                    }
                    port.send_line(&encode_cmd("workload", None))?;
                    port.drain_into(&mut jsonl);
                }
                if inject_target == "surmount-1" {
                    for port in ports.values_mut() {
                        port.send_line(&encode_cmd("rejoin", Some("surmount-1")))?;
                        port.send_line(&encode_cmd("reverse-sync", None))?;
                        port.send_line(&encode_cmd("failback", None))?;
                        port.drain_into(&mut jsonl);
                    }
                }
            }
            _ => {
                if name == "drill_blue_green_drain" {
                    for port in ports.values_mut() {
                        port.send_line(&encode_cmd("drain", None))?;
                        port.drain_into(&mut jsonl);
                    }
                } else {
                    for port in ports.values_mut() {
                        port.send_line(&encode_cmd("fence", Some("surmount-1")))?;
                        port.send_line(&encode_cmd("promote", Some("surmount-2")))?;
                        port.send_line(&encode_cmd("rejoin", Some("surmount-1")))?;
                        port.send_line(&encode_cmd("reverse-sync", None))?;
                        port.send_line(&encode_cmd("failback", None))?;
                        port.drain_into(&mut jsonl);
                    }
                }
                if inject == qmp_quit() {
                    let _ = self.qmp_execute(inject_target, inject);
                }
            }
        }
        for port in ports.values_mut() {
            let _ = port.send_line(&encode_cmd("quit", None));
            port.drain_into(&mut jsonl);
        }
        for node in QEMU_NODE_NAMES {
            let _ = self.qmp_execute(node, qmp_quit());
        }
        let trace = trace_from_jsonl(&jsonl, name).map_err(DrillError::new)?;
        if trace.acks.is_empty() {
            return Err(DrillError::new(
                "qemu fail closed: virtio JSON produced no acknowledgements",
            ));
        }
        Ok(trace)
    }
}

struct VirtioPort {
    writer: UnixStream,
    reader: BufReader<UnixStream>,
}

impl VirtioPort {
    fn connect(path: &Path) -> Result<Self, DrillError> {
        let stream = connect_unix(path, Duration::from_secs(30))?;
        let writer = stream
            .try_clone()
            .map_err(|e| QemuError::new(format!("virtio clone {}: {e}", path.display())))?;
        Ok(Self {
            writer,
            reader: BufReader::new(stream),
        })
    }

    fn send_line(&mut self, line: &str) -> Result<(), DrillError> {
        writeln!(self.writer, "{line}")
            .map_err(|e| QemuError::new(format!("virtio write: {e}")))?;
        self.writer
            .flush()
            .map_err(|e| QemuError::new(format!("virtio flush: {e}")))?;
        Ok(())
    }

    fn drain_into(&mut self, jsonl: &mut String) {
        loop {
            let mut line = String::new();
            match self.reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    jsonl.push_str(&line);
                    if jsonl.len() > 2_000_000 {
                        break;
                    }
                }
                Err(e)
                    if e.kind() == std::io::ErrorKind::TimedOut
                        || e.kind() == std::io::ErrorKind::WouldBlock =>
                {
                    break;
                }
                Err(_) => break,
            }
        }
    }
}

fn connect_unix(path: &Path, timeout: Duration) -> Result<UnixStream, QemuError> {
    let start = Instant::now();
    loop {
        match UnixStream::connect(path) {
            Ok(stream) => {
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .map_err(|e| QemuError::new(format!("unix timeout {}: {e}", path.display())))?;
                stream
                    .set_write_timeout(Some(Duration::from_secs(2)))
                    .map_err(|e| QemuError::new(format!("unix timeout {}: {e}", path.display())))?;
                return Ok(stream);
            }
            Err(err) => {
                if start.elapsed() >= timeout {
                    return Err(QemuError::new(format!(
                        "qemu fail closed: connect {}: {err}",
                        path.display()
                    )));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

impl Drop for QemuCluster {
    fn drop(&mut self) {
        for (_name, child) in &mut self.children {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn qmp_inject_target(name: &str) -> &'static str {
    match name {
        "drill_partition_secondary" => "surmount-2",
        _ => "surmount-1",
    }
}

fn qmp_for_scenario(name: &str) -> Result<&'static str, DrillError> {
    match name {
        "drill_primary_crash" | "drill_host_loss" => Ok(qmp_poweroff()),
        "drill_partition_minority" | "drill_fence_before_promote" | "drill_zero_dual_writers" => {
            Ok(qmp_isolate_ha())
        }
        "drill_partition_secondary" => Ok(qmp_isolate_ha()),
        "drill_process_kill"
        | "drill_replication_lag"
        | "drill_health_failure"
        | "drill_blue_green_drain"
        | "drill_zero_lost_acknowledged_writes"
        | "drill_keys_never_copied_between_vms"
        | "drill_splora_rpc_unreachable_on_onion" => Ok(qmp_quit()),
        other => Err(DrillError::new(format!("unknown qemu scenario {other}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qemu_argv_matches_nix_needles() {
        let blob = qemu_argv_template_blob();
        for needle in [
            "-qmp",
            "-monitor",
            "serial0",
            "virtio-serial",
            ".qcow2",
            "mcast=",
            "net-ha",
            "net-pub",
            "-enable-kvm",
            "org.surmount.ha-drill",
            "$SOCKDIR",
            "$WORKDIR",
            "$KERNEL",
            "$INITRD",
            "$MCAST_HA_PORT",
            "$MCAST_PUB_PORT",
        ] {
            assert!(blob.contains(needle), "qemu argv missing {needle}: {blob}");
        }
        assert!(
            !blob.contains("9p"),
            "qemu argv must not share a 9p filesystem: {blob}"
        );
        assert!(
            !blob.contains("fsdev"),
            "qemu argv must not attach fsdev: {blob}"
        );
        assert_eq!(QEMU_NODE_NAMES.len(), 4);
        assert_eq!(QEMU_NODE_NAMES[0], "surmount-1");
        assert_eq!(QEMU_NODE_NAMES[3], "client");
    }

    #[test]
    fn qemu_qmp_matches_fixtures() {
        assert_eq!(qmp_poweroff(), "{\"execute\":\"system_powerdown\"}");
        assert_eq!(qmp_quit(), "{\"execute\":\"quit\"}");
        assert_eq!(
            qmp_isolate_ha(),
            "{\"execute\":\"set_link\",\"arguments\":{\"name\":\"net-ha\",\"up\":false}}"
        );
    }

    #[test]
    fn qemu_missing_artifacts_fail_closed() {
        let cfg = QemuLaunchConfig {
            workdir: PathBuf::from("/no/such/ha-drill-workdir"),
            sockdir: PathBuf::from("/no/such/ha-drill-sockdir"),
            kernel: PathBuf::from("/no/such/kernel"),
            initrd: PathBuf::from("/no/such/initrd"),
            qemu_bin: PathBuf::from("/no/such/qemu-kvm"),
            kvm_device: PathBuf::from("/no/such/kvm"),
            mcast_ha_port: DEFAULT_MCAST_HA_PORT,
            mcast_pub_port: DEFAULT_MCAST_PUB_PORT,
        };
        let err = cfg.require_artifacts().expect_err("missing artifacts");
        assert!(
            err.message.contains("fail closed"),
            "expected fail closed, got {}",
            err.message
        );
    }
}
