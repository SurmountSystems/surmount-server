//! surmount-bus-relay commands:
//! - `serve`: the systemd unit (socket activation, keys from LoadCredential)
//! - `check-key-file`: activation and ExecStartPre gate (root:root 0400)
//! - `init-key`: generate a 32-byte kernel CSPRNG HMAC key (64 lowercase hex)
//! - `init-ed25519`: generate a 32-byte per-host Ed25519 seed (root:root 0400)
//! - `rotate-key`: operator HMAC key install or rotation (new key on stdin)

use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{self, Read};
use std::os::fd::FromRawFd;
use std::path::Path;
use std::process::ExitCode;

use surmount_bus_relay::config::RelayConfig;
use surmount_bus_relay::ed25519::{DEFAULT_ED25519_PATH, HostSigningKey};
use surmount_bus_relay::keyfile;
use surmount_bus_relay::relay::Relay;

const USAGE: &str = "usage:
  surmount-bus-relay serve --config <relay.json> [--listen <socket path>] [--admin-listen <socket path>]
  surmount-bus-relay route add --session-title <title> --url <url> [--secret-stdin] [--admin-socket <path>]
  surmount-bus-relay route add --session-id <id> --url <url> [--secret-stdin] [--admin-socket <path>]
  surmount-bus-relay route set-secret --session-title <title> --secret-stdin [--admin-socket <path>]
  surmount-bus-relay route set-secret --session-id <id> --secret-stdin [--admin-socket <path>]
  surmount-bus-relay route list [--admin-socket <path>]
  surmount-bus-relay route remove --session-title <title> [--admin-socket <path>]
  surmount-bus-relay route remove --session-id <id> [--admin-socket <path>]
  surmount-bus-relay check-key-file --path <key file>
  surmount-bus-relay init-key --path <key file> [--force]   (generate a new HMAC key; run as root)
  surmount-bus-relay init-ed25519 [--path <key file>] [--force]   (default /var/lib/surmount/secrets/surmount-bus-relay.ed25519; run as root)
  surmount-bus-relay rotate-key --path <key file>   (new HMAC key on stdin; run as root)";

/// First fd systemd passes for socket activation (sd_listen_fds).
const SD_LISTEN_FDS_START: i32 = 3;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some((command, rest)) = args.split_first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let result = match command.as_str() {
        "serve" => serve(rest),
        "route" => surmount_bus_relay::route_cli::run(rest),
        "check-key-file" => check_key_file(rest),
        "init-key" => init_key(rest),
        "init-ed25519" => init_ed25519(rest),
        "rotate-key" => rotate_key(rest),
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            Ok(())
        }
        other => Err(format!("unknown command {other}\n{USAGE}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("surmount-bus-relay: {message}");
            ExitCode::from(1)
        }
    }
}

fn parse_flags(rest: &[String], allowed: &[&str]) -> Result<HashMap<String, String>, String> {
    let mut flags = HashMap::new();
    let mut iter = rest.iter();
    while let Some(flag) = iter.next() {
        if !allowed.contains(&flag.as_str()) {
            return Err(format!("unknown argument {flag}\n{USAGE}"));
        }
        // --force is a boolean switch so both `init-key --force --path p`
        // and `init-ed25519 --path p --force` work. Other flags take a value.
        let value = if flag == "--force" {
            String::new()
        } else {
            iter.next()
                .ok_or_else(|| format!("{flag} needs a value"))?
                .clone()
        };
        if flags.insert(flag.clone(), value).is_some() {
            return Err(format!("{flag} given twice"));
        }
    }
    Ok(flags)
}

fn required<'a>(flags: &'a HashMap<String, String>, name: &str) -> Result<&'a str, String> {
    flags
        .get(name)
        .map(String::as_str)
        .ok_or_else(|| format!("missing {name}\n{USAGE}"))
}

fn serve(rest: &[String]) -> Result<(), String> {
    let flags = parse_flags(rest, &["--config", "--listen", "--admin-listen"])?;
    let config_path = required(&flags, "--config")?;
    let text = fs::read_to_string(config_path).map_err(|e| format!("{config_path}: {e}"))?;
    let config = RelayConfig::from_json(&text)?;
    if config.datastore.as_deref() != Some("postgresql") {
        return Err("serve requires datastore postgresql".to_string());
    }
    let listen = flags.get("--listen").cloned();
    let admin_listen = flags.get("--admin-listen").cloned();
    let credentials = env::var_os("CREDENTIALS_DIRECTORY").ok_or_else(|| {
        "CREDENTIALS_DIRECTORY is unset: signing keys come only from systemd LoadCredential"
            .to_string()
    })?;
    let credentials_dir = Path::new(&credentials);
    let key = keyfile::read_credential(credentials_dir, &config.key_credential)
        .map_err(|e| format!("credential {}: {e}", config.key_credential))?;
    let ed25519 = match config.ed25519_credential.as_deref() {
        Some(name) => HostSigningKey::load_credential(credentials_dir, name)
            .map_err(|e| format!("credential {name}: {e}"))?,
        None => {
            return Err(
                "serve requires ed25519_credential (LoadCredential ed25519-key)".to_string(),
            );
        }
    };
    // postgres 0.19 current-thread Runtime panics inside tokio. Open PgStore
    // before this process's runtime.
    let relay =
        Relay::with_host_key(config, key, Some(ed25519)).map_err(|e| format!("relay: {e}"))?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("tokio runtime: {e}"))?;
    runtime.block_on(async move {
        // `--listen` wins over LISTEN_FDS so LISTEN_FDS=1 does not take fd 3.
        let (ingest, admin) = match listen {
            Some(path) => {
                let ingest = tokio::net::UnixListener::bind(&path)
                    .map_err(|e| format!("bind {path}: {e}"))?;
                let admin = match admin_listen {
                    Some(admin_path) => Some(
                        tokio::net::UnixListener::bind(&admin_path)
                            .map_err(|e| format!("bind {admin_path}: {e}"))?,
                    ),
                    None => {
                        eprintln!("surmount-bus-relay: admin socket absent; ingest-only");
                        None
                    }
                };
                (ingest, admin)
            }
            None => systemd_listeners()?,
        };
        eprintln!("surmount-bus-relay: serving");
        relay
            .run(ingest, admin)
            .await
            .map_err(|e| format!("serve: {e}"))
    })
}

fn take_unix_listener(fd: i32) -> Result<tokio::net::UnixListener, String> {
    // SAFETY: caller verified LISTEN_PID and that `fd` is a systemd listen fd
    // this process has not already taken.
    let listener = unsafe { std::os::unix::net::UnixListener::from_raw_fd(fd) };
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("socket fd {fd}: {e}"))?;
    tokio::net::UnixListener::from_std(listener).map_err(|e| format!("socket fd {fd}: {e}"))
}

fn systemd_listeners()
-> Result<(tokio::net::UnixListener, Option<tokio::net::UnixListener>), String> {
    let ours = env::var("LISTEN_PID")
        .ok()
        .and_then(|pid| pid.parse::<u32>().ok())
        == Some(std::process::id());
    let count = env::var("LISTEN_FDS")
        .ok()
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(0);
    if !ours || count == 0 {
        return Err(format!(
            "expected sockets from surmount-bus-relay.socket (LISTEN_FDS={count}); or pass --listen <path>"
        ));
    }
    let names = env::var("LISTEN_FDNAMES").unwrap_or_default();
    if names.is_empty() {
        if count != 1 {
            return Err(format!(
                "LISTEN_FDS={count} without LISTEN_FDNAMES; pass named ingest/admin fds or a single ingest fd"
            ));
        }
        eprintln!("surmount-bus-relay: admin socket absent; ingest-only");
        return Ok((take_unix_listener(SD_LISTEN_FDS_START)?, None));
    }
    let name_list: Vec<&str> = names.split(':').collect();
    if name_list.len() != count as usize {
        return Err(format!(
            "LISTEN_FDNAMES has {} names but LISTEN_FDS={count}",
            name_list.len()
        ));
    }
    let mut ingest = None;
    let mut admin = None;
    for (i, name) in name_list.iter().enumerate() {
        let fd = SD_LISTEN_FDS_START + i as i32;
        match *name {
            "ingest" => ingest = Some(take_unix_listener(fd)?),
            "admin" => admin = Some(take_unix_listener(fd)?),
            other => return Err(format!("unknown LISTEN_FDNAMES {other}")),
        }
    }
    let ingest =
        ingest.ok_or_else(|| "missing ingest socket (FileDescriptorName=ingest)".to_string())?;
    if admin.is_none() {
        eprintln!("surmount-bus-relay: admin socket absent; ingest-only");
    }
    Ok((ingest, admin))
}

fn check_key_file(rest: &[String]) -> Result<(), String> {
    let flags = parse_flags(rest, &["--path"])?;
    let path = required(&flags, "--path")?;
    keyfile::check_key_file(Path::new(path))?;
    eprintln!("surmount-bus-relay: key file {path} is root:root 0400");
    Ok(())
}

fn init_key(rest: &[String]) -> Result<(), String> {
    let flags = parse_flags(rest, &["--path", "--force"])?;
    let path = Path::new(required(&flags, "--path")?);
    let force = flags.contains_key("--force");
    keyfile::init_key(path, force, Some((0, 0))).map_err(|e| format!("{}: {e}", path.display()))?;
    keyfile::check_key_file(path)?;
    eprintln!(
        "surmount-bus-relay: initialized {} (root:root 0400). Restart surmount-bus-relay.service so LoadCredential picks it up.",
        path.display()
    );
    Ok(())
}

fn init_ed25519(rest: &[String]) -> Result<(), String> {
    let flags = parse_flags(rest, &["--path", "--force"])?;
    let path = flags
        .get("--path")
        .map(Path::new)
        .unwrap_or(Path::new(DEFAULT_ED25519_PATH));
    let force = flags.contains_key("--force");
    HostSigningKey::init_at(path, force, Some((0, 0)))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    keyfile::check_key_file(path)?;
    eprintln!(
        "surmount-bus-relay: initialized Ed25519 {} (root:root 0400). Restart surmount-bus-relay.service so LoadCredential picks it up.",
        path.display()
    );
    Ok(())
}

fn rotate_key(rest: &[String]) -> Result<(), String> {
    let flags = parse_flags(rest, &["--path"])?;
    let path = Path::new(required(&flags, "--path")?);
    let mut key = Vec::new();
    io::stdin()
        .take(keyfile::MAX_KEY_FILE_BYTES + 1)
        .read_to_end(&mut key)
        .map_err(|e| format!("read new key from stdin: {e}"))?;
    keyfile::install_key(path, &key, Some((0, 0)))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    keyfile::check_key_file(path)?;
    eprintln!(
        "surmount-bus-relay: installed {} (root:root 0400). Restart surmount-bus-relay.service so LoadCredential picks it up.",
        path.display()
    );
    Ok(())
}
