//! Binary: `run`, `keys init`, and `promote --fence-proof`.
//!
//! Display never includes private key bytes. Missing config exits 78.

use std::io::{BufRead, BufReader, Write};
use std::net::SocketAddr;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use clap::{Parser, Subcommand};
use tokio::io::{AsyncWriteExt, copy_bidirectional};
use tokio::net::TcpListener;

use surmount_ingress_router::config::IngressConfig;
use surmount_ingress_router::control::{
    ControlContext, bind_control_socket, dispatch, parse_control_line, peer_uid,
};
use surmount_ingress_router::dns::{DnsJournal, RuntimeDnsKind};
use surmount_ingress_router::failover::FailoverController;
use surmount_ingress_router::http::HttpFront;
use surmount_ingress_router::keys::{self, PublicKeyBundle};
use surmount_ingress_router::peer::{PeerLink, PinnedTlsIdentity};
use surmount_ingress_router::router::{self, Router, ServiceListener};
use surmount_ingress_router::tcp::{TcpProtocol, TcpProxy};
use surmount_ingress_router::types::{
    CONTROL_SOCK, ControlCommand, ControlRequest, EX_CONFIG, Event, INTERNODE_TLS_PORT,
    MTLS_IDENTITY_DIR, NodeId, NodeIdExt, QuorumMode, SWITCH_JOURNAL_PATH, SlotColor,
    looks_like_private_key_material, read_fence_proof,
};
use surmount_ingress_router::{ConfigError, DRAIN_SECONDS};

const FENCE_PROOF_DROP: &str = "/run/surmount-ingress/fence-proof";

#[derive(Debug, Parser)]
#[command(
    name = "surmount-ingress-router",
    about = "Surmount public ingress, HA control, and fenced promote"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Load config, bind the control socket, and own public listeners.
    Run {
        #[arg(long, default_value = "/etc/surmount/ingress-router.json")]
        config: PathBuf,
        /// Optional host-local fence-proof loaded into the control context.
        #[arg(long)]
        fence_proof: Option<PathBuf>,
        /// Durable rustls identity dir under `/var/lib/surmount/`. Host secrets never move.
        #[arg(long, default_value = MTLS_IDENTITY_DIR)]
        mtls_identity_dir: PathBuf,
    },
    /// Identity commands. Private keys stay on this host.
    Keys {
        #[command(subcommand)]
        command: KeysCommand,
    },
    /// Operator fenced promote. Proof file is not serialized on the wire.
    Promote {
        #[arg(long, value_name = "FILE")]
        fence_proof: PathBuf,
        #[arg(long, default_value = "surmount-2")]
        target: String,
        #[arg(long, default_value = "operator fence")]
        reason: String,
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        control_sock: Option<PathBuf>,
    },
    /// Read GetStatus from the control socket.
    Status {
        #[arg(long)]
        control_sock: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
enum KeysCommand {
    /// Generate this host's Ed25519 mTLS seed and WireGuard seed. Never copy.
    Init {
        #[arg(long)]
        node: String,
        #[arg(long)]
        secrets_dir: PathBuf,
    },
}

fn main() {
    let code = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt.block_on(async_main()),
        Err(e) => {
            eprintln!("tokio runtime: {e}");
            1
        }
    };
    if code != 0 {
        std::process::exit(code);
    }
}

async fn async_main() -> i32 {
    let cli = Cli::parse();
    match cli.command {
        Commands::Run {
            config,
            fence_proof,
            mtls_identity_dir,
        } => match cmd_run(config, fence_proof, mtls_identity_dir).await {
            Ok(()) => 0,
            Err(code) => code,
        },
        Commands::Keys {
            command: KeysCommand::Init { node, secrets_dir },
        } => cmd_keys_init(&node, &secrets_dir),
        Commands::Promote {
            fence_proof,
            target,
            reason,
            config,
            control_sock,
        } => cmd_promote(
            &fence_proof,
            &target,
            &reason,
            config.as_deref(),
            control_sock.as_deref(),
        ),
        Commands::Status { control_sock } => cmd_status(control_sock.as_deref()),
    }
}

fn cmd_keys_init(node: &str, secrets_dir: &Path) -> i32 {
    let node = match NodeId::parse(node) {
        Ok(n) => n,
        Err(e) => {
            eprintln!("{e}");
            return EX_CONFIG;
        }
    };
    match keys::keys_init(node, secrets_dir) {
        Ok(bundle) => {
            print_public_bundle(&bundle);
            0
        }
        Err(e) => {
            eprintln!("{e}");
            e.exit_code()
        }
    }
}

fn print_public_bundle(bundle: &PublicKeyBundle) {
    match serde_json::to_string(bundle) {
        Ok(s) => println!("{s}"),
        Err(e) => eprintln!("encode public bundle: {e}"),
    }
}

fn load_config(path: &Path) -> Result<IngressConfig, i32> {
    if looks_like_private_key_material(&path.to_string_lossy()) {
        eprintln!("config path looks like private key material");
        return Err(EX_CONFIG);
    }
    IngressConfig::load(path).map_err(|e| {
        eprintln!("{e}");
        match e {
            ConfigError::Io { .. }
            | ConfigError::Parse { .. }
            | ConfigError::PrimaryMustBeSurmount1 { .. }
            | ConfigError::SecondaryMustBeSurmount2 { .. }
            | ConfigError::DrainSecondsMustBeSixty { .. }
            | ConfigError::WitnessUnnamed
            | ConfigError::PrivateKeyInConfig { .. }
            | ConfigError::KeyInNixStore
            | ConfigError::ServiceIndex { .. } => e.exit_code(),
        }
    })
}

fn router_table_from_config(cfg: &IngressConfig) -> router::RouteTable {
    let src = cfg.initial_route_table();
    let mut routes = std::collections::BTreeMap::new();
    for (name, entry) in src.routes {
        routes.insert(
            name,
            router::RouteEntry {
                service: entry.service,
                active_node: map_node(entry.active_node),
                local_slot: map_slot(entry.local_slot),
                epoch: router::Epoch(entry.epoch.0),
                commit: entry.commit,
            },
        );
    }
    router::RouteTable {
        generation: src.generation,
        epoch: router::Epoch(src.epoch.0),
        active_node: map_node(src.active_node),
        routes,
    }
}

fn map_node(node: NodeId) -> router::NodeId {
    match node {
        NodeId::Surmount1 => router::NodeId::Surmount1,
        NodeId::Surmount2 => router::NodeId::Surmount2,
        NodeId::Witness => router::NodeId::Witness,
    }
}

fn map_slot(slot: surmount_ingress_router::SlotColor) -> router::SlotColor {
    match slot {
        surmount_ingress_router::SlotColor::Blue => router::SlotColor::Blue,
        surmount_ingress_router::SlotColor::Green => router::SlotColor::Green,
    }
}

fn http_listeners(cfg: &IngressConfig) -> Vec<ServiceListener> {
    let mut out = Vec::new();
    for (name, svc) in &cfg.services {
        if !svc.enable {
            continue;
        }
        for lis in &svc.listeners {
            if lis.protocol == "http" || lis.protocol == "https" {
                out.push(ServiceListener {
                    service: name.clone(),
                    index: svc.index,
                    virtual_port: lis.port,
                    hosts: Vec::new(),
                    onion: None,
                });
            }
        }
    }
    out
}

fn tcp_protocol(protocol: &str) -> Option<TcpProtocol> {
    match protocol {
        "smtp" | "smtps" | "submission" => Some(TcpProtocol::Smtp),
        "imap" | "imaps" => Some(TcpProtocol::Imap),
        "managesieve" | "sieve" => Some(TcpProtocol::ManageSieve),
        "heartwood" | "git" => Some(TcpProtocol::Heartwood),
        _ => None,
    }
}

fn bind_public(addr: SocketAddr) -> std::net::SocketAddr {
    addr
}

async fn cmd_run(
    config_path: PathBuf,
    fence_proof: Option<PathBuf>,
    mtls_identity_dir: PathBuf,
) -> Result<(), i32> {
    let cfg = load_config(&config_path)?;
    if cfg.drain_seconds != DRAIN_SECONDS {
        eprintln!("drain_seconds must be {DRAIN_SECONDS}");
        return Err(EX_CONFIG);
    }
    if let Some(parent) = cfg.control_sock.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut ctx = ControlContext::new(cfg.node, cfg.quorum.mode);
    if let Some(path) = fence_proof.as_deref() {
        match read_fence_proof(path) {
            Ok(proof) => ctx.fence_proof = Some(proof),
            Err(e) => {
                eprintln!("{e}");
                return Err(EX_CONFIG);
            }
        }
    }

    let table = router_table_from_config(&cfg);
    let http = Arc::new(HttpFront::new(
        Router::new(table.clone()),
        http_listeners(&cfg),
    ));
    let mut mail_proxies: Vec<(u16, Arc<TcpProxy>)> = Vec::new();
    for (name, svc) in &cfg.services {
        if !svc.enable {
            continue;
        }
        for lis in &svc.listeners {
            let Some(proto) = tcp_protocol(&lis.protocol) else {
                continue;
            };
            let listener = ServiceListener {
                service: name.clone(),
                index: svc.index,
                virtual_port: lis.port,
                hosts: Vec::new(),
                onion: None,
            };
            mail_proxies.push((
                lis.port,
                Arc::new(TcpProxy::new(Router::new(table.clone()), listener, proto)),
            ));
        }
    }
    let mut peer = PeerLink::new(cfg.node, cfg.epoch);
    for qpeer in cfg.quorum.peers.values() {
        if !qpeer.ed25519_public.is_empty() {
            if let Err(e) = peer.pin_public(qpeer.node, &qpeer.ed25519_public) {
                eprintln!("pin peer {}: {e}", qpeer.node);
            }
        }
        if let Err(e) = peer.pin_peer_certificate_hex(qpeer.node, &qpeer.mtls_cert) {
            eprintln!("pin peer cert {}: {e}", qpeer.node);
        }
    }
    let identity_dir = durable_mtls_identity_dir(&mtls_identity_dir)?;
    match PinnedTlsIdentity::load_or_create(cfg.node, &identity_dir) {
        Ok(identity) => {
            peer.set_local_tls_identity(identity);
        }
        Err(e) => {
            eprintln!("peer mtls identity: {e}");
            return Err(EX_CONFIG);
        }
    }
    let mut dns = match DnsJournal::open_or_new(Path::new(SWITCH_JOURNAL_PATH), cfg.epoch) {
        Ok(journal) => journal,
        Err(e) => {
            eprintln!("dns journal: {e}");
            return Err(EX_CONFIG);
        }
    };
    if let Err(e) = dns.submit_runtime(RuntimeDnsKind::Recover) {
        eprintln!("dns recover: {e}");
        return Err(EX_CONFIG);
    }
    let dns_epoch = dns.current_epoch();
    let dns_persist = dns
        .persist_path()
        .map(Path::display)
        .map(|p| p.to_string())
        .unwrap_or_default();
    let published = dns.last_published().cloned().or_else(|| {
        dns.persist_path()
            .and_then(|p| DnsJournal::read_published(DnsJournal::published_path(p)).ok())
    });
    let dns = Arc::new(Mutex::new(dns));
    match published {
        Some(p) => eprintln!(
            "surmount-ingress-router node={} epoch={} dns_epoch={} dns_persist={} dns_published_applied={} dns_active={} peer_local={} control={}",
            cfg.node,
            cfg.epoch,
            dns_epoch,
            dns_persist,
            p.applied,
            p.active_node,
            peer.local(),
            cfg.control_sock.display()
        ),
        None => eprintln!(
            "surmount-ingress-router node={} epoch={} dns_epoch={} dns_persist={} peer_local={} control={}",
            cfg.node,
            cfg.epoch,
            dns_epoch,
            dns_persist,
            peer.local(),
            cfg.control_sock.display()
        ),
    }

    let listener = bind_control_socket(&cfg.control_sock).map_err(|e| {
        eprintln!("control socket {}: {e}", cfg.control_sock.display());
        EX_CONFIG
    })?;
    let sock_path = cfg.control_sock.clone();
    let dns_ctl = dns.clone();
    let active_slot = cfg.active_slot;
    std::thread::spawn(move || control_accept_loop(listener, ctx, sock_path, dns_ctl, active_slot));

    let mut binds: Vec<tokio::task::JoinHandle<()>> = Vec::new();
    for port in http_public_ports(&cfg) {
        let front = http.clone();
        let addr = bind_public(SocketAddr::from(([0, 0, 0, 0], port)));
        binds.push(tokio::spawn(async move {
            if let Err(e) = serve_http(front, addr).await {
                eprintln!("http bind {addr}: {e}");
            }
        }));
    }
    for (port, proxy) in mail_proxies {
        let addr = bind_public(SocketAddr::from(([0, 0, 0, 0], port)));
        binds.push(tokio::spawn(async move {
            if let Err(e) = serve_tcp(proxy, addr).await {
                eprintln!("tcp bind {addr}: {e}");
            }
        }));
    }
    if cfg.link.enable {
        let peer_accept = peer.clone();
        let addr = SocketAddr::from(([0, 0, 0, 0], INTERNODE_TLS_PORT));
        binds.push(tokio::spawn(async move {
            match TcpListener::bind(addr).await {
                Ok(listener) => loop {
                    match peer_accept.accept_mtls(&listener).await {
                        Ok(_) => {}
                        Err(e) => eprintln!("peer mtls accept: {e}"),
                    }
                },
                Err(e) => eprintln!("peer mtls bind {addr}: {e}"),
            }
        }));
    }

    tokio::signal::ctrl_c().await.map_err(|e| {
        eprintln!("signal: {e}");
        1
    })?;
    for h in binds {
        h.abort();
    }
    Ok(())
}

fn http_public_ports(cfg: &IngressConfig) -> Vec<u16> {
    let mut ports: Vec<u16> = cfg
        .services
        .values()
        .filter(|s| s.enable)
        .flat_map(|s| {
            s.listeners.iter().filter_map(|l| {
                if l.protocol == "http" || l.protocol == "https" {
                    Some(l.port)
                } else {
                    None
                }
            })
        })
        .collect();
    if ports.is_empty() && cfg.enable {
        ports.extend([80, 443]);
    }
    ports.sort_unstable();
    ports.dedup();
    ports
}

fn durable_mtls_identity_dir(configured: &Path) -> Result<PathBuf, i32> {
    let s = configured.to_string_lossy();
    if s.contains("/nix/store/") || s.contains("/secrets/") {
        eprintln!("mtls identity dir must not use host secrets or /nix/store");
        return Err(EX_CONFIG);
    }
    if !s.starts_with("/var/lib/surmount/") {
        eprintln!("mtls identity dir must be under /var/lib/surmount/");
        return Err(EX_CONFIG);
    }
    Ok(configured.to_path_buf())
}

fn control_accept_loop(
    listener: UnixListener,
    mut ctx: ControlContext,
    sock_path: PathBuf,
    dns: Arc<Mutex<DnsJournal>>,
    active_slot: SlotColor,
) {
    let drop_path = PathBuf::from(FENCE_PROOF_DROP);
    for incoming in listener.incoming() {
        if let Ok(proof) = read_fence_proof(&drop_path) {
            ctx.fence_proof = Some(proof);
        }
        match incoming {
            Ok(stream) => {
                if let Err(e) = handle_control_with_dns(stream, &mut ctx, &dns, active_slot) {
                    eprintln!("control {}: {e}", sock_path.display());
                }
            }
            Err(e) => eprintln!("control accept {}: {e}", sock_path.display()),
        }
    }
}

fn handle_control_with_dns(
    stream: UnixStream,
    ctx: &mut ControlContext,
    dns: &Arc<Mutex<DnsJournal>>,
    active_slot: SlotColor,
) -> Result<(), String> {
    let uid = peer_uid(&stream).map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    let mut writer = stream;
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = reader
            .read_until(b'\n', &mut line)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        while line.last() == Some(&b'\n') || line.last() == Some(&b'\r') {
            line.pop();
        }
        let request = parse_control_line(&line).map_err(|e| e.to_string())?;
        let command = request.command.clone();
        let response = dispatch(uid, request, ctx);
        if response.ok {
            submit_runtime_dns(&command, ctx, dns, active_slot);
        }
        let mut encoded = serde_json::to_vec(&response).map_err(|e| e.to_string())?;
        encoded.push(b'\n');
        writer.write_all(&encoded).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn submit_runtime_dns(
    command: &ControlCommand,
    ctx: &ControlContext,
    dns: &Arc<Mutex<DnsJournal>>,
    active_slot: SlotColor,
) {
    let kind = match command {
        ControlCommand::GetStatus => return,
        ControlCommand::ActivateSlot {
            service,
            slot,
            expected_epoch,
        } => RuntimeDnsKind::BlueGreen {
            service: service.clone(),
            slot: *slot,
            epoch: *expected_epoch,
            writer: ctx.local,
        },
        ControlCommand::Failback => RuntimeDnsKind::Failback {
            epoch: ctx.failover.epoch(),
            writer: NodeId::PRIMARY,
            slot: active_slot,
        },
        _ => RuntimeDnsKind::Recover,
    };
    match dns.lock() {
        Ok(mut journal) => {
            if let Err(e) = journal.submit_runtime(kind) {
                eprintln!("dns submit: {e}");
            }
            if let Some(published) = journal.last_published() {
                eprintln!(
                    "dns submitted applied={} active={} epoch={}",
                    published.applied, published.active_node, published.epoch.0
                );
            }
        }
        Err(e) => eprintln!("dns journal lock: {e}"),
    }
}

async fn serve_http(front: Arc<HttpFront>, addr: SocketAddr) -> std::io::Result<()> {
    let listener = TcpListener::bind(addr).await?;
    loop {
        let (mut inbound, _) = listener.accept().await?;
        let front = front.clone();
        tokio::spawn(async move {
            let mut peek = [0u8; 2048];
            let n = match inbound.peek(&mut peek).await {
                Ok(n) => n,
                Err(_) => return,
            };
            let sni = surmount_ingress_router::http::parse_sni_from_client_hello(&peek[..n]);
            let selected = match sni {
                Some(name) => front.select_by_sni(&name),
                None => None,
            };
            let Some(sel) = selected else {
                return;
            };
            let Ok(mut outbound) = tokio::net::TcpStream::connect(sel.addr).await else {
                return;
            };
            let _ = copy_bidirectional(&mut inbound, &mut outbound).await;
        });
    }
}

async fn serve_tcp(proxy: Arc<TcpProxy>, addr: SocketAddr) -> std::io::Result<()> {
    let listener = TcpListener::bind(addr).await?;
    loop {
        let (mut inbound, client) = listener.accept().await?;
        let proxy = proxy.clone();
        tokio::spawn(async move {
            let Some(sel) = proxy.select_backend() else {
                return;
            };
            let Ok(local) = inbound.local_addr() else {
                return;
            };
            let header = proxy.proxy_v2_header(client, local);
            let Ok(mut outbound) = tokio::time::timeout(
                Duration::from_secs(30),
                tokio::net::TcpStream::connect(sel.addr),
            )
            .await
            else {
                return;
            };
            let Ok(mut outbound) = outbound else {
                return;
            };
            if outbound.write_all(&header).await.is_err() {
                return;
            }
            let _ = copy_bidirectional(&mut inbound, &mut outbound).await;
        });
    }
}

fn cmd_promote(
    fence_proof: &Path,
    target: &str,
    reason: &str,
    config: Option<&Path>,
    control_sock: Option<&Path>,
) -> i32 {
    let proof = match read_fence_proof(fence_proof) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return EX_CONFIG;
        }
    };
    let target = match NodeId::parse(target) {
        Ok(n) => n,
        Err(e) => {
            eprintln!("{e}");
            return EX_CONFIG;
        }
    };
    let (local, mode) = match config {
        Some(path) => match load_config(path) {
            Ok(cfg) => (cfg.node, cfg.quorum.mode),
            Err(code) => return code,
        },
        None => (NodeId::PRIMARY, QuorumMode::ManualFenced),
    };

    let drop_path = Path::new(FENCE_PROOF_DROP);
    if let Some(parent) = drop_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::write(drop_path, proof.as_bytes()).is_err() {
        eprintln!("could not drop fence-proof next to the control socket");
    }

    let mut controller = FailoverController::new(local, mode);
    controller.set_operator_fence_proof(proof.clone());
    match controller.handle(Event::OperatorPromote {
        target,
        reason: reason.to_string(),
    }) {
        Ok(phase) => eprintln!("local promote phase={phase}"),
        Err(e) => eprintln!("local promote: {e}"),
    }

    let sock = control_sock
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(CONTROL_SOCK));
    if sock.exists() {
        let req = ControlRequest {
            request_id: "promote-cli".to_string(),
            command: ControlCommand::Promote {
                target,
                reason: reason.to_string(),
            },
        };
        match send_control(&sock, &req) {
            Ok(body) => {
                println!("{body}");
                0
            }
            Err(e) => {
                eprintln!("control promote: {e}");
                1
            }
        }
    } else {
        let mut ctx = ControlContext::new(local, mode);
        ctx.fence_proof = Some(proof);
        let req = ControlRequest {
            request_id: "promote-cli".to_string(),
            command: ControlCommand::Promote {
                target,
                reason: reason.to_string(),
            },
        };
        let resp = dispatch(0, req, &mut ctx);
        match serde_json::to_string(&resp) {
            Ok(s) => {
                println!("{s}");
                if resp.ok { 0 } else { 1 }
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        }
    }
}

fn cmd_status(control_sock: Option<&Path>) -> i32 {
    let sock = control_sock
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(CONTROL_SOCK));
    let req = ControlRequest {
        request_id: "status-cli".to_string(),
        command: ControlCommand::GetStatus,
    };
    match send_control(&sock, &req) {
        Ok(body) => {
            println!("{body}");
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

fn send_control(sock: &Path, req: &ControlRequest) -> Result<String, String> {
    let mut stream = UnixStream::connect(sock).map_err(|e| format!("connect: {e}"))?;
    let mut encoded = serde_json::to_vec(req).map_err(|e| e.to_string())?;
    encoded.push(b'\n');
    stream
        .write_all(&encoded)
        .map_err(|e| format!("write: {e}"))?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|e| format!("read: {e}"))?;
    if looks_like_private_key_material(&line) {
        return Err("control response looked like private key material".to_string());
    }
    Ok(line.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durable_mtls_identity_dir_stays_under_var_lib_surmount() {
        assert!(durable_mtls_identity_dir(Path::new("/var/lib/surmount/ingress/mtls")).is_ok());
        assert!(durable_mtls_identity_dir(Path::new("/var/lib/surmount/secrets/ha")).is_err());
        assert!(durable_mtls_identity_dir(Path::new("/nix/store/foo")).is_err());
        assert!(durable_mtls_identity_dir(Path::new("/tmp/mtls")).is_err());
    }

    #[test]
    fn clap_run_defaults_mtls_identity_dir() {
        let cli = Cli::try_parse_from([
            "surmount-ingress-router",
            "run",
            "--config",
            "/etc/surmount/ingress-router.json",
        ])
        .expect("parse run");
        match cli.command {
            Commands::Run {
                mtls_identity_dir, ..
            } => {
                assert_eq!(
                    mtls_identity_dir,
                    PathBuf::from("/var/lib/surmount/ingress/mtls")
                );
            }
            _ => panic!("expected run"),
        }
    }

    #[test]
    fn clap_keys_init_parses() {
        let cli = Cli::try_parse_from([
            "surmount-ingress-router",
            "keys",
            "init",
            "--node",
            "surmount-1",
            "--secrets-dir",
            "/var/lib/surmount/secrets/ha",
        ])
        .expect("parse keys init");
        match cli.command {
            Commands::Keys {
                command: KeysCommand::Init { node, secrets_dir },
            } => {
                assert_eq!(node, "surmount-1");
                assert_eq!(secrets_dir, PathBuf::from("/var/lib/surmount/secrets/ha"));
            }
            _ => panic!("expected keys init"),
        }
    }

    #[test]
    fn clap_promote_requires_fence_proof() {
        let err = Cli::try_parse_from([
            "surmount-ingress-router",
            "promote",
            "--target",
            "surmount-2",
        ])
        .expect_err("fence-proof is required");
        let text = err.to_string();
        assert!(
            text.contains("fence-proof") || text.contains("required"),
            "{text}"
        );
    }

    #[test]
    fn router_table_prefers_surmount_1() {
        let json = r#"{
            "enable": true,
            "node": "surmount-1",
            "primary_node": "surmount-1",
            "secondary_node": "surmount-2",
            "drain_seconds": 60,
            "quorum": { "mode": "manual-fenced", "peers": {}, "operator_public_key": null },
            "services": {
                "management-admin": {
                    "enable": true,
                    "index": 1,
                    "kind": "stateless",
                    "commit": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                    "listeners": [{ "port": 443, "protocol": "https" }],
                    "health_path": "/healthz"
                }
            },
            "link": {
                "enable": false,
                "interface": "smha0",
                "listen_port": 51871,
                "overlay_address": "",
                "private_key_file": "",
                "mtls_key_file": "",
                "peers": {}
            },
            "control_sock": "/run/surmount-ingress/control.sock",
            "active_slot": "blue",
            "epoch": 0
        }"#;
        let cfg = IngressConfig::from_json_slice(json.as_bytes()).unwrap();
        let table = router_table_from_config(&cfg);
        assert_eq!(table.active_node, router::NodeId::Surmount1);
        assert_eq!(
            table.routes["management-admin"].active_node,
            router::NodeId::Surmount1
        );
        assert_eq!(cfg.quorum.mode, QuorumMode::ManualFenced);
    }
}
