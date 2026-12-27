//! Live and backup Carbonado daemon. Host private keys are never written.

use std::os::fd::FromRawFd;
use std::os::unix::net::UnixListener as StdUnixListener;
use std::path::Path;
use std::process;

use surmount_carbonado::{
    DurableStore, GeneratedConfig, HostPublic, HostSecret, ObjectKind, ObjectMeta, ObjectRef,
    PutObject, check_namespace_acl, encode_with_level, hex_decode_32, hex_encode, load_host_secret,
};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("{e}");
        process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("usage: surmount-carbonadod <start|scrub> --config PATH [--role backup]");
        process::exit(2);
    }
    let cmd = args.remove(0);
    let mut config_path = None;
    let mut backup = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--config" => {
                i += 1;
                config_path = Some(
                    args.get(i)
                        .cloned()
                        .ok_or_else(|| "--config needs a path".to_string())?,
                );
            }
            "--role" => {
                i += 1;
                let role = args
                    .get(i)
                    .map(String::as_str)
                    .ok_or_else(|| "--role needs a value".to_string())?;
                backup = role == "backup";
                if role != "backup" && role != "live" {
                    return Err(format!("unknown --role {role}"));
                }
            }
            other => return Err(format!("unknown flag {other}")),
        }
        i += 1;
    }
    let config_path = config_path.ok_or_else(|| "missing --config".to_string())?;
    let cfg = GeneratedConfig::load_path(&config_path).map_err(|e| e.to_string())?;
    match cmd.as_str() {
        "start" => cmd_start(cfg, backup).await,
        "scrub" => cmd_scrub(cfg).await,
        other => {
            eprintln!("unknown subcommand {other}");
            process::exit(2);
        }
    }
}

fn local_host() -> String {
    std::env::var("SURMOUNT_HOST").unwrap_or_else(|_| "surmount-1".into())
}

async fn cmd_start(cfg: GeneratedConfig, backup: bool) -> Result<(), String> {
    let host = local_host();
    let writer = load_host_secret(&host).map_err(|e| e.to_string())?;
    let mut recipients = cfg.recipients().map_err(|e| e.to_string())?;
    if recipients.is_empty() {
        recipients.push(writer.public());
    }
    let data_dir = cfg.data_dir(backup);
    let sock = cfg.listen_socket(backup);
    let zstd = cfg.zstd_level(backup);
    let store = DurableStore::open(&data_dir).map_err(|e| e.to_string())?;
    let listener = bind_or_activate(&sock)?;
    eprintln!(
        "surmount-carbonadod listening {} role={} store={}",
        sock.display(),
        if backup { "backup" } else { "live" },
        data_dir.display()
    );
    loop {
        let (stream, _) = listener.accept().await.map_err(|e| e.to_string())?;
        if let Err(e) = handle_conn(stream, &store, &writer, &recipients, zstd, &host).await {
            eprintln!("connection: {e}");
        }
    }
}

async fn cmd_scrub(cfg: GeneratedConfig) -> Result<(), String> {
    let store = DurableStore::open(cfg.data_dir(false)).map_err(|e| e.to_string())?;
    let n = store.scrub_all().await.map_err(|e| e.to_string())?;
    println!("scrubbed {n} objects");
    Ok(())
}

fn bind_or_activate(path: &Path) -> Result<UnixListener, String> {
    if let Ok(n) = std::env::var("LISTEN_FDS") {
        if n.parse::<u32>().unwrap_or(0) >= 1 {
            let listen_pid_ok = std::env::var("LISTEN_PID")
                .ok()
                .and_then(|p| p.parse::<u32>().ok())
                .map(|p| p == process::id())
                .unwrap_or(true);
            if listen_pid_ok {
                // systemd socket activation: first LISTEN_FDS fd is 3.
                let std_l = unsafe { StdUnixListener::from_raw_fd(3) };
                std_l.set_nonblocking(true).map_err(|e| e.to_string())?;
                return UnixListener::from_std(std_l).map_err(|e| e.to_string());
            }
        }
    }
    if path.exists() {
        std::fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    UnixListener::bind(path).map_err(|e| e.to_string())
}

async fn handle_conn(
    stream: UnixStream,
    store: &DurableStore,
    writer: &HostSecret,
    recipients: &[HostPublic],
    zstd: i32,
    writer_host: &str,
) -> Result<(), String> {
    let mut stream = BufReader::new(stream);
    let mut line = String::new();
    stream
        .read_line(&mut line)
        .await
        .map_err(|e| e.to_string())?;
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.is_empty() {
        return Ok(());
    }
    match parts[0] {
        "PING" => {
            stream
                .get_mut()
                .write_all(b"PONG\n")
                .await
                .map_err(|e| e.to_string())?;
        }
        "VERIFY" => match store.verify_all().await {
            Ok(n) => reply(stream.get_mut(), &format!("OK {n}\n")).await?,
            Err(e) => reply(stream.get_mut(), &format!("ERR {e}\n")).await?,
        },
        "SCRUB" => match store.scrub_all().await {
            Ok(n) => reply(stream.get_mut(), &format!("OK {n}\n")).await?,
            Err(e) => reply(stream.get_mut(), &format!("ERR {e}\n")).await?,
        },
        "GET" => {
            if parts.len() < 3 {
                reply(stream.get_mut(), "ERR GET needs namespace and id\n").await?;
                return Ok(());
            }
            let hash = hex_decode_32(parts[2]).map_err(|e| e.to_string())?;
            let obj = ObjectRef {
                namespace: parts[1].to_string(),
                ciphertext_blake3: hash,
                bao_root: [0u8; 32],
                manifest_blake3: [0u8; 32],
                len: 0,
            };
            match store.get(&obj, writer).await {
                Ok(plain) => {
                    let hdr = format!("OK {}\n", plain.len());
                    reply(stream.get_mut(), &hdr).await?;
                    stream
                        .get_mut()
                        .write_all(&plain)
                        .await
                        .map_err(|e| e.to_string())?;
                }
                Err(e) => reply(stream.get_mut(), &format!("ERR {e}\n")).await?,
            }
        }
        "PUT" => {
            if parts.len() < 4 {
                reply(stream.get_mut(), "ERR PUT needs namespace kind len\n").await?;
                return Ok(());
            }
            let namespace = parts[1].to_string();
            let kind = ObjectKind::from_name(parts[2]).map_err(|e| e.to_string())?;
            let len: usize = parts[3].parse().map_err(|e| format!("PUT len: {e}"))?;
            let mut payload = vec![0u8; len];
            stream
                .read_exact(&mut payload)
                .await
                .map_err(|e| e.to_string())?;
            let req = PutObject {
                namespace: namespace.clone(),
                kind,
                payload,
                writer_host: writer_host.to_string(),
                epoch: 1,
                unix_user: "root".into(),
            };
            if let Err(e) = check_namespace_acl(&req) {
                reply(stream.get_mut(), &format!("ERR {e}\n")).await?;
                return Ok(());
            }
            let meta = ObjectMeta {
                namespace: req.namespace.clone(),
                kind: req.kind,
                writer_host: req.writer_host.clone(),
                epoch: req.epoch,
            };
            match encode_with_level(&req.payload, recipients, writer, &meta, zstd) {
                Ok(sealed) => match store.put_sealed(sealed, namespace).await {
                    Ok(obj) => {
                        let hex = hex_encode(&obj.ciphertext_blake3);
                        reply(stream.get_mut(), &format!("OK {hex}\n")).await?;
                    }
                    Err(e) => reply(stream.get_mut(), &format!("ERR {e}\n")).await?,
                },
                Err(e) => reply(stream.get_mut(), &format!("ERR {e}\n")).await?,
            }
        }
        other => {
            reply(stream.get_mut(), &format!("ERR unknown {other}\n")).await?;
        }
    }
    let _ = stream.get_mut().flush().await;
    Ok(())
}

async fn reply(stream: &mut UnixStream, msg: &str) -> Result<(), String> {
    stream
        .write_all(msg.as_bytes())
        .await
        .map_err(|e| e.to_string())
}
