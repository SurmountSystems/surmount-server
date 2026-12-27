//! Admin Unix socket: SO_PEERCRED (or a test uid override), ingest-group
//! membership, one JSON object per line. No HTTP. No Authorization header
//! as auth. `err=peer` is only for a uid that failed `peer_allowed`.

use std::fs;
use std::io;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};

use crate::MAX_ADMIN_LINE_BYTES;
use crate::dynamic::{DynamicErr, exclusive_key};
use crate::relay::Relay;

/// Bytes read per admin line before it is `too-long`: the line, CR, LF.
const ADMIN_LINE_LIMIT: u64 = MAX_ADMIN_LINE_BYTES as u64 + 2;
const INGEST_GROUP: &str = "surmount-bus-ingest";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AdminRequest {
    op: String,
    #[serde(default)]
    session_id: Option<String>,
    #[serde(default)]
    session_title: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    secret: Option<String>,
    #[serde(default)]
    clear_secret: bool,
}

/// True when `uid` is root, the relay euid, or an ingest-group member.
pub fn peer_allowed(uid: u32, euid: u32, ingest_member_uids: &[u32]) -> bool {
    uid == 0 || uid == euid || ingest_member_uids.contains(&uid)
}

/// UIDs in `group_name`: `gr_mem` names plus users whose primary gid matches.
pub fn ingest_group_member_uids(
    group_name: &str,
    group_file: &Path,
    passwd_file: &Path,
) -> io::Result<Vec<u32>> {
    let group_text = fs::read_to_string(group_file)?;
    let mut gid = None;
    let mut member_names: Vec<String> = Vec::new();
    for line in group_text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(4, ':');
        let name = parts.next().unwrap_or("");
        let _passwd = parts.next();
        let Some(gid_s) = parts.next() else {
            continue;
        };
        let members = parts.next().unwrap_or("");
        if name != group_name {
            continue;
        }
        let parsed = gid_s
            .parse::<u32>()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        gid = Some(parsed);
        member_names.extend(
            members
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        );
        break;
    }
    let Some(gid) = gid else {
        return Ok(Vec::new());
    };
    let passwd_text = fs::read_to_string(passwd_file)?;
    let mut uids = Vec::new();
    for line in passwd_text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(7, ':');
        let name = parts.next().unwrap_or("");
        let _passwd = parts.next();
        let Some(uid_s) = parts.next() else {
            continue;
        };
        let Some(gid_s) = parts.next() else {
            continue;
        };
        let uid: u32 = uid_s
            .parse()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let primary: u32 = gid_s
            .parse()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        if (primary == gid || member_names.iter().any(|n| n == name)) && !uids.contains(&uid) {
            uids.push(uid);
        }
    }
    Ok(uids)
}

impl Relay {
    pub fn set_admin_peer_uid_override(&self, uid: Option<u32>) {
        *self
            .admin_peer_uid
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = uid;
    }

    pub fn set_ingest_nss_paths(&self, group_file: &Path, passwd_file: &Path) {
        *self.nss_paths.lock().unwrap_or_else(|p| p.into_inner()) =
            Some((group_file.to_path_buf(), passwd_file.to_path_buf()));
    }

    pub(crate) async fn serve_admin(self: Arc<Self>, listener: UnixListener) -> io::Result<()> {
        loop {
            match listener.accept().await {
                Ok((stream, _addr)) => {
                    let relay = Arc::clone(&self);
                    tokio::spawn(async move {
                        if let Err(e) = relay.handle_admin(stream).await {
                            eprintln!("surmount-bus-relay: admin connection error: {e}");
                        }
                    });
                }
                Err(e) => {
                    eprintln!("surmount-bus-relay: admin accept failed: {e}");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
        }
    }

    async fn handle_admin(self: Arc<Self>, stream: UnixStream) -> io::Result<()> {
        let uid = match *self
            .admin_peer_uid
            .lock()
            .unwrap_or_else(|p| p.into_inner())
        {
            Some(uid) => uid,
            None => match so_peercred_uid(&stream) {
                Ok(uid) => uid,
                Err(_) => return Ok(()),
            },
        };
        let (group_file, passwd_file) = self
            .nss_paths
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
            .unwrap_or_else(|| (PathBuf::from("/etc/group"), PathBuf::from("/etc/passwd")));
        let members = match ingest_group_member_uids(INGEST_GROUP, &group_file, &passwd_file) {
            Ok(members) => members,
            Err(e) => {
                eprintln!("surmount-bus-relay: ingest group lookup failed: {e}");
                Vec::new()
            }
        };
        // SAFETY: geteuid is a POSIX query of this process; no pointer args.
        let euid = unsafe { libc::geteuid() as u32 };
        let (read_half, mut write_half) = stream.into_split();
        if !peer_allowed(uid, euid, &members) {
            write_json(&mut write_half, &err_json("peer")).await?;
            return Ok(());
        }
        let mut reader = BufReader::new(read_half);
        let mut line = Vec::with_capacity(1_024);
        loop {
            line.clear();
            let mut limited = (&mut reader).take(ADMIN_LINE_LIMIT);
            let read = limited.read_until(b'\n', &mut line).await?;
            if read == 0 {
                return Ok(());
            }
            let too_long = line.last() != Some(&b'\n') && line.len() as u64 >= ADMIN_LINE_LIMIT;
            let reply = if too_long {
                err_json("too-long")
            } else {
                self.admin_line(&line).await
            };
            write_json(&mut write_half, &reply).await?;
            if too_long {
                return Ok(());
            }
        }
    }

    async fn admin_line(&self, line: &[u8]) -> Value {
        let trimmed = trim_line(line);
        if trimmed.is_empty() {
            return err_json("schema");
        }
        let request: AdminRequest = match serde_json::from_slice(trimmed) {
            Ok(request) => request,
            Err(_) => return err_json("schema"),
        };
        match request.op.as_str() {
            "add" => self.admin_add(request).await,
            "remove" => self.admin_remove(request).await,
            "list" => self.admin_list().await,
            "set-secret" => self.admin_set_secret(request).await,
            _ => err_json("schema"),
        }
    }

    async fn admin_add(&self, request: AdminRequest) -> Value {
        let key = match exclusive_key(
            request.session_id.as_deref(),
            request.session_title.as_deref(),
        ) {
            Ok(key) => key,
            Err(e) => return err_json(e.as_str()),
        };
        let Some(url) = request
            .url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return err_json("schema");
        };
        if request.clear_secret && request.secret.is_some() {
            return err_json("schema");
        }
        let secret = request.secret.as_deref().map(str::as_bytes);
        let mut table = self.dynamic.write().await;
        match table.add(
            key,
            url.to_string(),
            secret,
            request.clear_secret,
            &self.config.dynamic_url_prefixes,
        ) {
            Ok(label) => {
                eprintln!("surmount-bus-relay: admin op=add label={label}");
                json!({"ok": true, "op": "add", "label": label})
            }
            Err(e) => err_json(e.as_str()),
        }
    }

    async fn admin_remove(&self, request: AdminRequest) -> Value {
        let key = match exclusive_key(
            request.session_id.as_deref(),
            request.session_title.as_deref(),
        ) {
            Ok(key) => key,
            Err(e) => return err_json(e.as_str()),
        };
        let mut table = self.dynamic.write().await;
        match table.remove(&key) {
            Ok(label) => {
                eprintln!("surmount-bus-relay: admin op=remove label={label}");
                json!({"ok": true, "op": "remove", "label": label})
            }
            Err(e) => err_json(e.as_str()),
        }
    }

    async fn admin_set_secret(&self, request: AdminRequest) -> Value {
        let key = match exclusive_key(
            request.session_id.as_deref(),
            request.session_title.as_deref(),
        ) {
            Ok(key) => key,
            Err(e) => return err_json(e.as_str()),
        };
        if request.clear_secret
            || request
                .url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .is_some()
        {
            return err_json("schema");
        }
        let Some(secret) = request.secret.as_deref().filter(|s| !s.is_empty()) else {
            return err_json("schema");
        };
        let mut table = self.dynamic.write().await;
        match table.set_secret(key, secret.as_bytes()) {
            Ok(label) => {
                eprintln!("surmount-bus-relay: admin op=set-secret label={label}");
                json!({"ok": true, "op": "set-secret", "label": label})
            }
            Err(e) => err_json(e.as_str()),
        }
    }

    async fn admin_list(&self) -> Value {
        let table = self.dynamic.read().await;
        if table.write_blocked() {
            return err_json(DynamicErr::CorruptState.as_str());
        }
        let routes: Vec<Value> = table
            .list_entries()
            .into_iter()
            .map(|entry| {
                json!({
                    "kind": entry.kind,
                    "key": entry.key,
                    "url": entry.url,
                    "has_secret": entry.has_secret,
                })
            })
            .collect();
        json!({"ok": true, "op": "list", "routes": routes})
    }
}

fn so_peercred_uid(stream: &UnixStream) -> io::Result<u32> {
    let fd = stream.as_raw_fd();
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: `fd` is a connected Unix socket; SO_PEERCRED writes a `ucred`.
    // gid is read and ignored: membership is NSS, not the peer's gid.
    let rc = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            std::ptr::addr_of_mut!(cred).cast(),
            &mut len,
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(cred.uid)
}

fn trim_line(line: &[u8]) -> &[u8] {
    let mut s = line;
    if s.last() == Some(&b'\n') {
        s = &s[..s.len() - 1];
    }
    if s.last() == Some(&b'\r') {
        s = &s[..s.len() - 1];
    }
    let start = s
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(s.len());
    let end = s
        .iter()
        .rposition(|b| !b.is_ascii_whitespace())
        .map_or(start, |i| i + 1);
    &s[start..end]
}

fn err_json(code: &str) -> Value {
    json!({"ok": false, "err": code})
}

async fn write_json<W: AsyncWriteExt + Unpin>(write: &mut W, value: &Value) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    bytes.push(b'\n');
    write.write_all(&bytes).await?;
    write.flush().await
}
