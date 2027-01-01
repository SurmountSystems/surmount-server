//! git-bolt verify / read-only socket server.
//!
//! `surmount-git-bolt-verifier --config PATH`
//! `surmount-git-bolt-verifier --config PATH --read-only`
//!
//! T4 is the verify client. The read API never writes.

use serde_json::Value;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::FromRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use surmount_git_bolt_verifier::peercred::{peer_cred, uid_allowed, uid_for_name, verify_uids};
use surmount_git_bolt_verifier::policy::{EnforceError, enforce_request};
use surmount_git_bolt_verifier::protocol::{
    GIT_BOLT_PIN, PROTOCOL_VERSION, READ_SOCKET_PATH, RECEIPT_KEY_FILE_ENV, VERIFY_SOCKET_PATH,
    VerifyFailure, VerifyReceipt, VerifyRequest, sign_receipt_fields,
};
use surmount_git_bolt_verifier::read_api::{handle_read_request, parse_request_line};
use surmount_git_bolt_verifier::receipt::{
    PostgresReceiptWriter, load_receipt_mac_key_from_file, persist_receipt,
    persist_receipt_both_hosts, read_receipt,
};
use surmount_git_bolt_verifier::{
    CarbonadoReceiptWriter, quarantine_git_dir, walk_introduced_commits,
};

struct Config {
    verify_socket: PathBuf,
    read_socket: PathBuf,
    read_only: bool,
    allowed_uids: Vec<u32>,
    receipt_a: PathBuf,
    receipt_b: PathBuf,
    mac_key: [u8; 32],
    host: String,
    pin: String,
    quarantine_root: PathBuf,
    carbonado: CarbonadoReceiptWriter,
    pg: PostgresReceiptWriter,
    pg_dsn: Option<String>,
}

fn json_str(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(|x| {
        x.as_str()
            .map(str::to_string)
            .or_else(|| x.as_bool().map(|b| b.to_string()))
    })
}

fn load_config(path: &Path, read_only: bool) -> Result<Config, String> {
    let text = fs::read_to_string(path).unwrap_or_else(|_| "{}".into());
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Object(Default::default()));
    let verify_socket = json_str(&v, "verify_socket")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(VERIFY_SOCKET_PATH));
    let read_socket = json_str(&v, "read_socket")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(READ_SOCKET_PATH));
    let receipt_root = json_str(&v, "state_dir")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/var/lib/surmount-git-bolt"));
    let receipt_a = receipt_root.join("receipts/host-a");
    let receipt_b = receipt_root.join("receipts/host-b");
    let quarantine_root = json_str(&v, "quarantine_root")
        .map(PathBuf::from)
        .unwrap_or_else(|| receipt_root.join("quarantine"));
    let carbonado_root = json_str(&v, "carbonado_root")
        .map(PathBuf::from)
        .unwrap_or_else(|| receipt_root.join("carbonado"));
    let pg_dsn = std::env::var("SURMOUNT_GIT_BOLT_PG")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            v.get("postgresql")
                .and_then(|p| p.get("dsn"))
                .and_then(|x| x.as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        });
    let key_path = std::env::var(RECEIPT_KEY_FILE_ENV)
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| json_str(&v, "receipt_key_file"));
    let key_path = key_path.ok_or_else(|| {
        format!("{RECEIPT_KEY_FILE_ENV} is unset and config receipt_key_file is missing")
    })?;
    let mac_key =
        load_receipt_mac_key_from_file(Path::new(&key_path)).map_err(|e| e.to_string())?;
    let host = std::env::var("HOSTNAME").unwrap_or_else(|_| "surmount".into());
    let pin = json_str(&v, "git_bolt_pin").unwrap_or_else(|| GIT_BOLT_PIN.to_string());
    Ok(Config {
        verify_socket,
        read_socket,
        read_only,
        allowed_uids: allowed_uids_from_config(&v),
        receipt_a,
        receipt_b,
        mac_key,
        host,
        pin,
        quarantine_root,
        carbonado: CarbonadoReceiptWriter::gitbolt(carbonado_root),
        pg: PostgresReceiptWriter::gitbolt(),
        pg_dsn,
    })
}

/// Root plus Heartwood plus verifier. Names come from config or the product users.
fn allowed_uids_from_config(v: &Value) -> Vec<u32> {
    let mut heartwood = uid_for_name("surmount-heartwood");
    let mut verifier = uid_for_name("surmount-git-bolt");
    if let Some(arr) = v
        .get("peercred")
        .and_then(|p| p.get("verify_uids"))
        .and_then(|x| x.as_array())
    {
        for item in arr {
            if let Some(n) = item.as_u64() {
                let uid = n as u32;
                if uid == 0 {
                    continue;
                }
                if heartwood.is_none() {
                    heartwood = Some(uid);
                } else if verifier.is_none() {
                    verifier = Some(uid);
                }
            } else if let Some(name) = item.as_str() {
                match name {
                    "root" => {}
                    "surmount-heartwood" => heartwood = uid_for_name(name).or(heartwood),
                    "surmount-git-bolt" => verifier = uid_for_name(name).or(verifier),
                    other => {
                        if let Some(uid) = uid_for_name(other) {
                            if heartwood.is_none() {
                                heartwood = Some(uid);
                            } else if verifier.is_none() {
                                verifier = Some(uid);
                            }
                        }
                    }
                }
            }
        }
    }
    verify_uids(heartwood, verifier)
}

fn listen(path: &Path) -> UnixListener {
    if let Ok(fds) = std::env::var("LISTEN_FDS") {
        if fds == "1" {
            // SAFETY: systemd socket activation fd 3.
            return unsafe { UnixListener::from_raw_fd(3) };
        }
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::remove_file(path);
    UnixListener::bind(path).unwrap_or_else(|e| {
        eprintln!("bind {}: {e}", path.display());
        std::process::exit(1);
    })
}

fn refuse(stream: &mut UnixStream, error: &str) {
    if let Ok(line) = VerifyFailure::new(error).to_json_line() {
        let _ = stream.write_all(line.as_bytes());
        let _ = stream.flush();
    }
}

fn handle_verify(mut stream: UnixStream, cfg: &Config) {
    match peer_cred(&stream) {
        Ok(cred) if uid_allowed(cred.uid, &cfg.allowed_uids) => {}
        Ok(_) | Err(_) => {
            refuse(&mut stream, "peercred");
            return;
        }
    }
    let mut reader = match stream.try_clone() {
        Ok(s) => BufReader::new(s),
        Err(_) => return,
    };
    let mut line = String::new();
    if reader.read_line(&mut line).unwrap_or(0) == 0 {
        refuse(&mut stream, "empty");
        return;
    }
    let req: VerifyRequest = match serde_json::from_str(line.trim_end()) {
        Ok(r) => r,
        Err(_) => {
            refuse(&mut stream, "json");
            return;
        }
    };
    if !req.is_protocol_ok() {
        refuse(&mut stream, "protocol");
        return;
    }
    match enforce_request(&req, &cfg.pin) {
        Ok(()) => {}
        Err(EnforceError::TagMove) => {
            refuse(&mut stream, "tag-move");
            return;
        }
        Err(EnforceError::PinMismatch) => {
            refuse(&mut stream, "pin");
            return;
        }
    }
    let quarantine = match quarantine_git_dir(&cfg.quarantine_root, &req.quarantine_id) {
        Ok(p) => p,
        Err(e) => {
            refuse(&mut stream, &e);
            return;
        }
    };
    let walk = match walk_introduced_commits(&quarantine, &req.old_oid, &req.new_oid, &cfg.pin) {
        Ok(w) => w,
        Err(e) => {
            refuse(&mut stream, &e);
            return;
        }
    };
    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let receipt_id = blake3::hash(format!("{}:{}:{}", req.rid, req.new_oid, epoch).as_bytes())
        .to_hex()
        .to_string();
    let git_oid = if walk.new_oid.is_empty() {
        req.new_oid.clone()
    } else {
        walk.new_oid.clone()
    };
    let canonical_digest = if walk.canonical_digest.is_empty() {
        let digest = blake3::hash(req.new_oid.as_bytes());
        format!(
            "b3:{}",
            surmount_git_bolt_verifier::base32::encode(digest.as_bytes(), 1)
        )
    } else {
        walk.canonical_digest.clone()
    };
    let signature = sign_receipt_fields(
        &cfg.mac_key,
        &req.rid,
        &req.ref_name,
        &req.old_oid,
        &req.new_oid,
        &receipt_id,
        &canonical_digest,
        epoch,
        &cfg.host,
    );
    let receipt = VerifyReceipt {
        version: PROTOCOL_VERSION,
        ok: true,
        receipt_id,
        rid: req.rid,
        ref_name: req.ref_name,
        old_oid: req.old_oid,
        new_oid: req.new_oid,
        canonical_digest: canonical_digest.clone(),
        epoch,
        host: cfg.host.clone(),
        signature,
    };
    if let Err(e) = persist_receipt(
        &cfg.carbonado,
        &cfg.pg,
        cfg.pg_dsn.as_deref(),
        &receipt,
        &git_oid,
        &canonical_digest,
    ) {
        refuse(&mut stream, &e.to_string());
        return;
    }
    let _ = persist_receipt_both_hosts(&cfg.receipt_a, &cfg.receipt_b, &receipt);
    if let Ok(mut out) = serde_json::to_string(&receipt) {
        out.push('\n');
        let _ = stream.write_all(out.as_bytes());
        let _ = stream.flush();
    }
}

fn handle_read(mut stream: UnixStream, cfg: &Config) {
    let mut reader = match stream.try_clone() {
        Ok(s) => BufReader::new(s),
        Err(_) => return,
    };
    let mut line = String::new();
    if reader.read_line(&mut line).unwrap_or(0) == 0 {
        return;
    }
    let Some((method, target)) = parse_request_line(line.trim_end()) else {
        return;
    };
    let receipts_a = cfg.receipt_a.clone();
    let resp = handle_read_request(&method, &target, |path| {
        let id = path.trim_start_matches("/receipts/").trim_end_matches('/');
        if id.is_empty() || id.contains('/') {
            return None;
        }
        let file = receipts_a.join(format!("{id}.jsonl"));
        read_receipt(&file)
            .ok()
            .and_then(|r| serde_json::to_string(&r).ok())
    });
    let _ = stream.write_all(resp.to_http(method == "HEAD").as_bytes());
    let _ = stream.flush();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut config_path = PathBuf::from("/etc/surmount-git-bolt/config.json");
    let mut read_only = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--config" => {
                i += 1;
                if i < args.len() {
                    config_path = PathBuf::from(&args[i]);
                }
            }
            "--read-only" => read_only = true,
            other => {
                eprintln!("unknown arg {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }
    let cfg = load_config(&config_path, read_only).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2);
    });
    if cfg.read_only {
        let listener = listen(&cfg.read_socket);
        for conn in listener.incoming() {
            if let Ok(stream) = conn {
                handle_read(stream, &cfg);
            }
        }
    } else {
        let listener = listen(&cfg.verify_socket);
        for conn in listener.incoming() {
            if let Ok(stream) = conn {
                handle_verify(stream, &cfg);
            }
        }
    }
}
