//! Operator CLI for the admin socket: add, list, remove, set-secret.
//! Talks JSON over the Unix socket. Secrets come from `--secret-stdin`,
//! never argv. List prints the server JSON (no secret field). `set-secret`
//! replaces the HMAC key for an existing route and does not take `--url`.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;

use serde_json::{Value, json};

use crate::DEFAULT_ADMIN_SOCKET;
use crate::keyfile::MAX_KEY_FILE_BYTES;

const USAGE: &str = "usage:
  surmount-bus-relay route add --session-title <title> --url <url> [--secret-stdin] [--admin-socket <path>]
  surmount-bus-relay route add --session-id <id> --url <url> [--secret-stdin] [--admin-socket <path>]
  surmount-bus-relay route set-secret --session-title <title> --secret-stdin [--admin-socket <path>]
  surmount-bus-relay route set-secret --session-id <id> --secret-stdin [--admin-socket <path>]
  surmount-bus-relay route list [--admin-socket <path>]
  surmount-bus-relay route remove --session-title <title> [--admin-socket <path>]
  surmount-bus-relay route remove --session-id <id> [--admin-socket <path>]";

pub fn run(args: &[String]) -> Result<(), String> {
    let Some((sub, rest)) = args.split_first() else {
        return Err(format!("missing route subcommand\n{USAGE}"));
    };
    match sub.as_str() {
        "add" => add(rest),
        "set-secret" => set_secret(rest),
        "list" => list(rest),
        "remove" => remove(rest),
        other => Err(format!("unknown route subcommand {other}\n{USAGE}")),
    }
}

fn add(rest: &[String]) -> Result<(), String> {
    let flags = parse_route_flags(
        rest,
        &[
            "--session-title",
            "--session-id",
            "--url",
            "--secret-stdin",
            "--admin-socket",
        ],
    )?;
    let (session_id, session_title) = exclusive_session(&flags)?;
    let url = flags
        .get("--url")
        .ok_or_else(|| format!("missing --url\n{USAGE}"))?;
    let mut req = json!({
        "op": "add",
        "session_id": session_id,
        "session_title": session_title,
        "url": url,
    });
    if flags.contains_key("--secret-stdin") {
        req["secret"] = Value::String(read_secret_stdin()?);
    }
    let reply = rpc(admin_socket(&flags), &req)?;
    print_reply(&reply)?;
    Ok(())
}

fn set_secret(rest: &[String]) -> Result<(), String> {
    let flags = parse_route_flags(
        rest,
        &[
            "--session-title",
            "--session-id",
            "--secret-stdin",
            "--admin-socket",
        ],
    )?;
    let (session_id, session_title) = exclusive_session(&flags)?;
    if !flags.contains_key("--secret-stdin") {
        return Err(format!("missing --secret-stdin\n{USAGE}"));
    }
    let secret = read_secret_stdin()?;
    let reply = rpc(
        admin_socket(&flags),
        &json!({
            "op": "set-secret",
            "session_id": session_id,
            "session_title": session_title,
            "secret": secret,
        }),
    )?;
    print_reply(&reply)?;
    Ok(())
}

fn list(rest: &[String]) -> Result<(), String> {
    let flags = parse_route_flags(rest, &["--admin-socket"])?;
    let reply = rpc(admin_socket(&flags), &json!({"op": "list"}))?;
    print_reply(&reply)?;
    Ok(())
}

fn remove(rest: &[String]) -> Result<(), String> {
    let flags = parse_route_flags(rest, &["--session-title", "--session-id", "--admin-socket"])?;
    let (session_id, session_title) = exclusive_session(&flags)?;
    let reply = rpc(
        admin_socket(&flags),
        &json!({
            "op": "remove",
            "session_id": session_id,
            "session_title": session_title,
        }),
    )?;
    print_reply(&reply)?;
    Ok(())
}

fn exclusive_session(
    flags: &std::collections::HashMap<String, String>,
) -> Result<(Value, Value), String> {
    let id = flags.get("--session-id");
    let title = flags.get("--session-title");
    match (id, title) {
        (Some(id), None) => Ok((Value::String(id.clone()), Value::Null)),
        (None, Some(title)) => Ok((Value::Null, Value::String(title.clone()))),
        _ => Err(format!(
            "exactly one of --session-id or --session-title is required\n{USAGE}"
        )),
    }
}

fn admin_socket(flags: &std::collections::HashMap<String, String>) -> &str {
    flags
        .get("--admin-socket")
        .map(String::as_str)
        .unwrap_or(DEFAULT_ADMIN_SOCKET)
}

fn read_secret_stdin() -> Result<String, String> {
    let mut bytes = Vec::new();
    io::stdin()
        .take(MAX_KEY_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("read --secret-stdin: {e}"))?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_KEY_FILE_BYTES {
        return Err(format!(
            "--secret-stdin: larger than {MAX_KEY_FILE_BYTES} bytes"
        ));
    }
    String::from_utf8(bytes).map_err(|_| "--secret-stdin: not UTF-8".to_string())
}

fn rpc(socket: &str, request: &Value) -> Result<Value, String> {
    let mut stream = UnixStream::connect(socket).map_err(|e| format!("connect {socket}: {e}"))?;
    let payload = request.to_string();
    stream
        .write_all(payload.as_bytes())
        .and_then(|_| stream.write_all(b"\n"))
        .map_err(|e| format!("write {socket}: {e}"))?;
    stream
        .shutdown(std::net::Shutdown::Write)
        .map_err(|e| format!("shutdown {socket}: {e}"))?;
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .map_err(|e| format!("read {socket}: {e}"))?;
    if line.trim().is_empty() {
        return Err(format!("{socket}: empty reply"));
    }
    serde_json::from_str(line.trim()).map_err(|e| format!("{socket}: {e}"))
}

fn print_reply(reply: &Value) -> Result<(), String> {
    if reply.get("ok") == Some(&Value::Bool(false)) {
        let err = reply
            .get("err")
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        return Err(err.to_string());
    }
    println!("{reply}");
    Ok(())
}

fn parse_route_flags(
    rest: &[String],
    allowed: &[&str],
) -> Result<std::collections::HashMap<String, String>, String> {
    let mut flags = std::collections::HashMap::new();
    let mut iter = rest.iter();
    while let Some(flag) = iter.next() {
        if !allowed.contains(&flag.as_str()) {
            return Err(format!("unknown argument {flag}\n{USAGE}"));
        }
        // --secret-stdin is a boolean switch so both
        // `route add --secret-stdin --url u --session-title t`
        // and `route add --url u --session-title t --secret-stdin` work.
        // `route set-secret` uses the same switch and never takes `--url`.
        let value = if flag == "--secret-stdin" {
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
