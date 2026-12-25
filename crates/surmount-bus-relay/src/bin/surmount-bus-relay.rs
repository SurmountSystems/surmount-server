//! surmount-bus-relay commands:
//! - `serve`: the systemd unit (socket activation, key from LoadCredential)
//! - `check-key-file`: activation and ExecStartPre gate (root:root 0400)
//! - `init-key`: generate a 32-byte kernel CSPRNG key (64 lowercase hex)
//! - `rotate-key`: operator key install or rotation (new key on stdin)

use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{self, Read};
use std::os::fd::FromRawFd;
use std::path::Path;
use std::process::ExitCode;

use surmount_bus_relay::config::RelayConfig;
use surmount_bus_relay::keyfile;
use surmount_bus_relay::relay::Relay;

const USAGE: &str = "usage:
  surmount-bus-relay serve --config <relay.json> [--listen <socket path>]
  surmount-bus-relay check-key-file --path <key file>
  surmount-bus-relay init-key --path <key file> [--force]   (generate a new key; run as root)
  surmount-bus-relay rotate-key --path <key file>   (new key on stdin; run as root)";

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
        "check-key-file" => check_key_file(rest),
        "init-key" => init_key(rest),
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
        // and `init-key --path p --force` work. Other flags take a value.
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
    let flags = parse_flags(rest, &["--config", "--listen"])?;
    let config_path = required(&flags, "--config")?;
    let text = fs::read_to_string(config_path).map_err(|e| format!("{config_path}: {e}"))?;
    let config = RelayConfig::from_json(&text)?;
    let credentials = env::var_os("CREDENTIALS_DIRECTORY").ok_or_else(|| {
        "CREDENTIALS_DIRECTORY is unset: the signing key comes only from systemd LoadCredential"
            .to_string()
    })?;
    let key = keyfile::read_credential(Path::new(&credentials), &config.key_credential)
        .map_err(|e| format!("credential {}: {e}", config.key_credential))?;
    let listen = flags.get("--listen").cloned();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("tokio runtime: {e}"))?;
    runtime.block_on(async move {
        let listener = match listen {
            Some(path) => {
                tokio::net::UnixListener::bind(&path).map_err(|e| format!("bind {path}: {e}"))?
            }
            None => systemd_listener()?,
        };
        let relay = Relay::new(config, key).map_err(|e| format!("relay: {e}"))?;
        eprintln!("surmount-bus-relay: serving");
        relay.run(listener).await.map_err(|e| format!("serve: {e}"))
    })
}

fn systemd_listener() -> Result<tokio::net::UnixListener, String> {
    let ours = env::var("LISTEN_PID")
        .ok()
        .and_then(|pid| pid.parse::<u32>().ok())
        == Some(std::process::id());
    let count = env::var("LISTEN_FDS")
        .ok()
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(0);
    if !ours || count != 1 {
        return Err(format!(
            "expected one socket from surmount-bus-relay.socket (LISTEN_FDS={count}); or pass --listen <path>"
        ));
    }
    // SAFETY: LISTEN_PID names this process and LISTEN_FDS is 1, so systemd
    // passed exactly one listening socket at SD_LISTEN_FDS_START and nothing
    // else in this process owns that fd.
    let listener = unsafe { std::os::unix::net::UnixListener::from_raw_fd(SD_LISTEN_FDS_START) };
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("socket fd {SD_LISTEN_FDS_START}: {e}"))?;
    tokio::net::UnixListener::from_std(listener)
        .map_err(|e| format!("socket fd {SD_LISTEN_FDS_START}: {e}"))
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
