//! `surmount-uptime-monitor` daemon: `--config`, Tokio loop, dual-channel alerts.

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use surmount_uptime_monitor::alerts::AlertEngine;
use surmount_uptime_monitor::config::MonitorConfig;
use surmount_uptime_monitor::ingest::IngestServer;
use surmount_uptime_monitor::postgres;
use surmount_uptime_monitor::schedule::{Scheduler, to_store_sample};
use surmount_uptime_monitor::store::SampleStore;
use surmount_uptime_monitor::transport::LiveTransport;

fn main() {
    if let Err(e) = run() {
        eprintln!("surmount-uptime-monitor: {e:#}");
        std::process::exit(2);
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    match MonitorConfig::path_from_args(&args) {
        Ok(path) => {
            let cfg = MonitorConfig::load_path(&path)
                .with_context(|| format!("load {}", path.display()))?;
            run_daemon(cfg)
        }
        Err(surmount_uptime_monitor::config::ConfigError::Help) => {
            println!("usage: surmount-uptime-monitor --config PATH");
            Ok(())
        }
        Err(e) => Err(anyhow::anyhow!("{e}")),
    }
}

fn run_daemon(cfg: MonitorConfig) -> Result<()> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("tokio runtime")?;

    let mut store = SampleStore::with_spool(std::path::Path::new(&cfg.spool_path))
        .or_else(|_| Ok::<_, anyhow::Error>(SampleStore::memory()))?;
    postgres::attach_from_config(&mut store, cfg.postgres_config());
    postgres::mark_unavailable_if_socket_missing(&mut store);
    if store.database_available() {
        match rt.block_on(postgres::ping(&cfg.postgres_config())) {
            Ok(()) => store.set_database_available(true),
            Err(_) => store.set_database_available(false),
        }
    }

    let store = Arc::new(Mutex::new(store));
    let alerts = Arc::new(Mutex::new(AlertEngine::new()));
    {
        let mut engine = alerts.lock().expect("alert engine");
        engine.set_database_available(
            store
                .lock()
                .map(|s| s.database_available())
                .unwrap_or(false),
        );
    }

    spawn_ingest(&cfg, Arc::clone(&store));

    let interval = cfg.interval().context("interval")?;
    let mut scheduler = Scheduler::new(cfg.probe_set(), interval, cfg.skip_overlapping);
    let transport = LiveTransport {
        never_splora_rpc: cfg.probes.never_splora_rpc,
        restricted_by_default: cfg.probes.restricted_by_default,
        ..LiveTransport::default()
    };
    let observer = cfg.node.as_deref().unwrap_or("surmount-1").to_string();
    let node = cfg.node_id();
    let epoch = cfg.epoch();
    let slot = cfg.slot();

    loop {
        let endpoints: Vec<_> = scheduler.endpoints().to_vec();
        let ticks = scheduler.tick(&transport);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        for (tick, endpoint) in ticks.iter().zip(endpoints.iter()) {
            let timeout = !tick.success
                && scheduler.skip_overlapping()
                && tick
                    .timestamp
                    .elapsed()
                    .map(|d| d < Duration::from_millis(5))
                    .unwrap_or(false);
            let sample = to_store_sample(tick, endpoint, &observer, node, epoch, slot, timeout);
            if let Ok(mut store) = store.lock() {
                let _ = store.record(sample.clone());
            }
            if let Ok(mut engine) = alerts.lock() {
                let _ = engine.observe(&sample, now);
            }
        }
        thread::sleep(interval.duration());
    }
}

fn spawn_ingest(cfg: &MonitorConfig, store: Arc<Mutex<SampleStore>>) {
    let listen = cfg.ingest.listen.clone();
    let path = cfg.ingest.path.clone();
    let mtls = cfg.ingest.mtls;
    let cert = cfg.ingest.cert_path.clone();
    let key = cfg.ingest.key_path.clone();
    let ca = cfg.ingest.client_ca_path.clone();
    thread::spawn(move || {
        let listener = match std::net::TcpListener::bind(&listen) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("surmount-uptime-monitor ingest bind {listen}: {e}");
                return;
            }
        };
        let mut server = IngestServer::new(path, mtls, store);
        if mtls && !cert.is_empty() && !key.is_empty() && !ca.is_empty() {
            if let Err(e) = server.load_mtls(
                std::path::Path::new(&cert),
                std::path::Path::new(&key),
                std::path::Path::new(&ca),
            ) {
                eprintln!("surmount-uptime-monitor ingest mTLS: {e}");
                return;
            }
            loop {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = server.handle_mtls(stream);
                    }
                    Err(e) => {
                        eprintln!("surmount-uptime-monitor ingest accept: {e}");
                    }
                }
            }
        } else {
            // Certs are not in the Nix JSON yet. Serve only when tests skip
            // certs; production mTLS without PEMs stays closed.
            let _ = (server, listener);
        }
    });
}
