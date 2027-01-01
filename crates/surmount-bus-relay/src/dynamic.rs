//! Durable dynamic webhook table under `state_dir/routes/`.
//!
//! JSON never holds secrets. Per-route keys live as 0600 files under
//! `routes/secrets/<sha256 hex of kind NUL key>`. Missing JSON is an empty
//! table. Unreadable or non-v1 JSON is write-blocked on the filesystem
//! store: static Nix routes still resolve, and admin writes return
//! `corrupt-state`. When PostgreSQL is open, `bus.dynamic_routes` is the
//! live store; leftover JSON is imported once then unlinked.

use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::MAX_DYNAMIC_ROUTES;
use crate::config::{RelayConfig, ResolvedRoute, check_url};
use crate::keyfile::{MAX_KEY_FILE_BYTES, MIN_ROTATED_KEY_BYTES};
use crate::pg::PgStore;
use crate::signature::{SigningKey, to_lower_hex};

const ROUTES_DIR: &str = "routes";
const SECRETS_DIR: &str = "secrets";
const DYNAMIC_JSON: &str = "dynamic-routes.json";

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DynamicErr {
    Schema,
    Allowlist,
    Url,
    Full,
    CorruptState,
    Io,
    NotFound,
}

impl DynamicErr {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            DynamicErr::Schema => "schema",
            DynamicErr::Allowlist => "allowlist",
            DynamicErr::Url => "url",
            DynamicErr::Full => "full",
            DynamicErr::CorruptState => "corrupt-state",
            DynamicErr::Io => "io",
            DynamicErr::NotFound => "not-found",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteKey {
    SessionId(String),
    SessionTitle(String),
}

impl RouteKey {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            RouteKey::SessionId(_) => "session_id",
            RouteKey::SessionTitle(_) => "session_title",
        }
    }

    pub(crate) fn key(&self) -> &str {
        match self {
            RouteKey::SessionId(v) | RouteKey::SessionTitle(v) => v,
        }
    }

    pub(crate) fn label(&self) -> String {
        format!("dynamic:{}:{}", self.kind(), self.key())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileRoute {
    session_id: Option<String>,
    session_title: Option<String>,
    url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DynamicFile {
    version: u32,
    routes: Vec<FileRoute>,
}

#[derive(Debug, Clone)]
struct DynamicRoute {
    key: RouteKey,
    url: String,
    signing_key: Option<SigningKey>,
}

/// In-memory dynamic table plus the write-blocked flag for corrupt JSON.
#[derive(Debug, Clone)]
pub struct DynamicTable {
    state_dir: PathBuf,
    routes: Vec<DynamicRoute>,
    write_blocked: bool,
    /// When set, persist writes `bus.dynamic_routes` and does not write JSON.
    pg_conninfo: Option<String>,
}

impl DynamicTable {
    pub fn load(state_dir: &Path) -> io::Result<Self> {
        Ok(Self::load_inner(state_dir))
    }

    /// Import leftover JSON with upsert, then load `bus.dynamic_routes`.
    /// postgres 0.19 must not run on a tokio thread; the caller uses a worker.
    pub fn load_postgres(state_dir: &Path, store: &mut PgStore) -> io::Result<Self> {
        import_json_into_pg(state_dir, store)?;
        let rows = store.load_dynamic_routes()?;
        let mut routes = Vec::with_capacity(rows.len());
        for (kind, key, url) in rows {
            let Some(route_key) = route_key_from_parts(&kind, &key) else {
                continue;
            };
            let signing_key = load_secret(state_dir, &route_key);
            routes.push(DynamicRoute {
                key: route_key,
                url,
                signing_key,
            });
        }
        Ok(Self {
            state_dir: state_dir.to_path_buf(),
            routes,
            write_blocked: false,
            pg_conninfo: Some(store.conninfo().to_string()),
        })
    }

    fn empty(state_dir: &Path) -> Self {
        Self {
            state_dir: state_dir.to_path_buf(),
            routes: Vec::new(),
            write_blocked: false,
            pg_conninfo: None,
        }
    }

    fn blocked(state_dir: &Path) -> Self {
        Self {
            state_dir: state_dir.to_path_buf(),
            routes: Vec::new(),
            write_blocked: true,
            pg_conninfo: None,
        }
    }

    fn load_inner(state_dir: &Path) -> Self {
        let path = dynamic_json_path(state_dir);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Self::empty(state_dir),
            Err(_) => {
                eprintln!("surmount-bus-relay: dynamic routes unreadable; writes blocked");
                return Self::blocked(state_dir);
            }
        };
        let parsed: DynamicFile = match serde_json::from_slice::<DynamicFile>(&bytes) {
            Ok(parsed) => parsed,
            Err(_) => {
                eprintln!("surmount-bus-relay: dynamic routes corrupt; writes blocked");
                return Self::blocked(state_dir);
            }
        };
        if parsed.version != 1 {
            eprintln!(
                "surmount-bus-relay: dynamic routes version={} not 1; writes blocked",
                parsed.version
            );
            return Self::blocked(state_dir);
        }
        let mut routes = Vec::with_capacity(parsed.routes.len());
        for route in parsed.routes {
            let Some(key) = exclusive_file_key(&route.session_id, &route.session_title) else {
                eprintln!("surmount-bus-relay: dynamic routes corrupt; writes blocked");
                return Self::blocked(state_dir);
            };
            let signing_key = load_secret(state_dir, &key);
            routes.push(DynamicRoute {
                key,
                url: route.url,
                signing_key,
            });
        }
        Self {
            state_dir: state_dir.to_path_buf(),
            routes,
            write_blocked: false,
            pg_conninfo: None,
        }
    }

    pub(crate) fn write_blocked(&self) -> bool {
        self.write_blocked
    }

    pub(crate) fn list_entries(&self) -> Vec<ListEntry> {
        self.routes
            .iter()
            .map(|route| ListEntry {
                kind: route.key.kind(),
                key: route.key.key().to_string(),
                url: route.url.clone(),
                has_secret: secret_path(&self.state_dir, &route.key).is_file(),
            })
            .collect()
    }

    pub fn add(
        &mut self,
        key: RouteKey,
        url: String,
        secret: Option<&[u8]>,
        clear_secret: bool,
        prefixes: &[String],
    ) -> Result<String, DynamicErr> {
        if self.write_blocked {
            return Err(DynamicErr::CorruptState);
        }
        check_dynamic_url(&url, prefixes)?;
        if let Some(raw) = secret {
            validate_secret(raw)?;
        }
        let existing = self.routes.iter().position(|route| route.key == key);
        if existing.is_none() && self.routes.len() >= MAX_DYNAMIC_ROUTES {
            return Err(DynamicErr::Full);
        }
        let signing_key = if clear_secret {
            None
        } else if let Some(raw) = secret {
            Some(SigningKey::from_secret_bytes(raw))
        } else if let Some(index) = existing {
            self.routes[index].signing_key.clone()
        } else {
            None
        };
        let label = key.label();
        let entry = DynamicRoute {
            key,
            url,
            signing_key,
        };
        match existing {
            Some(index) => self.routes[index] = entry,
            None => self.routes.push(entry),
        }
        self.persist().map_err(|_| DynamicErr::Io)?;
        Ok(label)
    }

    pub(crate) fn remove(&mut self, key: &RouteKey) -> Result<String, DynamicErr> {
        if self.write_blocked {
            return Err(DynamicErr::CorruptState);
        }
        let Some(index) = self.routes.iter().position(|route| route.key == *key) else {
            return Err(DynamicErr::NotFound);
        };
        let label = self.routes[index].key.label();
        self.routes.remove(index);
        self.persist().map_err(|_| DynamicErr::Io)?;
        Ok(label)
    }

    pub(crate) fn set_secret(
        &mut self,
        key: RouteKey,
        secret: &[u8],
    ) -> Result<String, DynamicErr> {
        if self.write_blocked {
            return Err(DynamicErr::CorruptState);
        }
        validate_secret(secret)?;
        let Some(index) = self.routes.iter().position(|route| route.key == key) else {
            return Err(DynamicErr::NotFound);
        };
        self.routes[index].signing_key = Some(SigningKey::from_secret_bytes(secret));
        let label = self.routes[index].key.label();
        self.persist().map_err(|_| DynamicErr::Io)?;
        Ok(label)
    }

    fn persist(&self) -> io::Result<()> {
        let routes_dir = self.state_dir.join(ROUTES_DIR);
        let secrets_dir = routes_dir.join(SECRETS_DIR);
        mkdir_0700(&routes_dir)?;
        mkdir_0700(&secrets_dir)?;
        if let Some(conninfo) = &self.pg_conninfo {
            self.persist_pg(conninfo)?;
        } else {
            self.persist_json()?;
        }
        self.persist_secrets(&secrets_dir)
    }

    fn persist_json(&self) -> io::Result<()> {
        let file = DynamicFile {
            version: 1,
            routes: self
                .routes
                .iter()
                .map(|route| match &route.key {
                    RouteKey::SessionId(id) => FileRoute {
                        session_id: Some(id.clone()),
                        session_title: None,
                        url: route.url.clone(),
                    },
                    RouteKey::SessionTitle(title) => FileRoute {
                        session_id: None,
                        session_title: Some(title.clone()),
                        url: route.url.clone(),
                    },
                })
                .collect(),
        };
        let bytes = serde_json::to_vec(&file).map_err(io::Error::other)?;
        write_durable(&dynamic_json_path(&self.state_dir), &bytes)
    }

    fn persist_pg(&self, conninfo: &str) -> io::Result<()> {
        let conninfo = conninfo.to_string();
        let rows: Vec<(String, String, String)> = self
            .routes
            .iter()
            .map(|route| {
                (
                    route.key.kind().to_string(),
                    route.key.key().to_string(),
                    route.url.clone(),
                )
            })
            .collect();
        thread::spawn(move || {
            let mut store = PgStore::connect(&conninfo)?;
            let existing = store.list_routes()?;
            for (kind, key, url) in &rows {
                store.upsert_dynamic_route(kind, key, url)?;
            }
            for (kind, key, _) in existing {
                if !rows.iter().any(|(k, ke, _)| *k == kind && *ke == key) {
                    store.delete_dynamic_route(&kind, &key)?;
                }
            }
            Ok(())
        })
        .join()
        .unwrap_or_else(|_| Err(io::Error::other("postgres dynamic-routes thread panicked")))
    }

    fn persist_secrets(&self, secrets_dir: &Path) -> io::Result<()> {
        let live: Vec<String> = self
            .routes
            .iter()
            .map(|route| secret_digest(&route.key))
            .collect();
        if secrets_dir.is_dir() {
            for entry in fs::read_dir(secrets_dir)? {
                let entry = entry?;
                let name = entry.file_name();
                let Some(name) = name.to_str() else {
                    continue;
                };
                if name.starts_with('.') {
                    continue;
                }
                if !live.iter().any(|digest| digest == name) {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        for route in &self.routes {
            let path = secret_path(&self.state_dir, &route.key);
            match &route.signing_key {
                Some(key) => write_durable(&path, key.as_bytes())?,
                None => match fs::remove_file(&path) {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e),
                },
            }
        }
        Ok(())
    }

    fn by_session_id(&self, session_id: &str) -> Option<&DynamicRoute> {
        self.routes.iter().find(|route| match &route.key {
            RouteKey::SessionId(id) => id == session_id,
            RouteKey::SessionTitle(_) => false,
        })
    }

    fn by_session_title(&self, session_title: &str) -> Option<&DynamicRoute> {
        self.routes.iter().find(|route| match &route.key {
            RouteKey::SessionTitle(title) => title == session_title,
            RouteKey::SessionId(_) => false,
        })
    }
}

pub(crate) struct ListEntry {
    pub kind: &'static str,
    pub key: String,
    pub url: String,
    pub has_secret: bool,
}

/// Dynamic session_id, static session_id, dynamic session_title, static
/// session_title, then Nix fallback_url. Dynamic title beats static title.
pub fn resolve_merged(
    static_config: &RelayConfig,
    dynamic: &DynamicTable,
    session_id: &str,
    session_title: &str,
) -> Option<ResolvedRoute> {
    if !dynamic.write_blocked
        && let Some(route) = dynamic.by_session_id(session_id)
    {
        return Some(resolved_dynamic(route));
    }
    if let Some(route) = static_by_id(static_config, session_id) {
        return Some(route);
    }
    if !dynamic.write_blocked
        && let Some(route) = dynamic.by_session_title(session_title)
    {
        return Some(resolved_dynamic(route));
    }
    if let Some(route) = static_by_title(static_config, session_title) {
        return Some(route);
    }
    static_config
        .fallback_url
        .as_ref()
        .map(|url| ResolvedRoute {
            label: "fallback".to_string(),
            url: url.clone(),
            signing_key: None,
        })
}

fn resolved_dynamic(route: &DynamicRoute) -> ResolvedRoute {
    ResolvedRoute {
        label: route.key.label(),
        url: route.url.clone(),
        signing_key: route.signing_key.clone(),
    }
}

fn static_by_id(config: &RelayConfig, session_id: &str) -> Option<ResolvedRoute> {
    let (index, route) = config
        .routes
        .iter()
        .enumerate()
        .find(|(_, route)| route.session_id.as_deref() == Some(session_id))?;
    Some(ResolvedRoute {
        label: format!("session_id#{index}"),
        url: route.url.clone(),
        signing_key: None,
    })
}

fn static_by_title(config: &RelayConfig, session_title: &str) -> Option<ResolvedRoute> {
    let (index, route) = config
        .routes
        .iter()
        .enumerate()
        .find(|(_, route)| route.session_title.as_deref() == Some(session_title))?;
    Some(ResolvedRoute {
        label: format!("session_title#{index}"),
        url: route.url.clone(),
        signing_key: None,
    })
}

pub(crate) fn exclusive_key(
    session_id: Option<&str>,
    session_title: Option<&str>,
) -> Result<RouteKey, DynamicErr> {
    exclusive_file_key(
        &session_id.map(str::to_string),
        &session_title.map(str::to_string),
    )
    .ok_or(DynamicErr::Schema)
}

fn exclusive_file_key(
    session_id: &Option<String>,
    session_title: &Option<String>,
) -> Option<RouteKey> {
    let id = nonempty(session_id);
    let title = nonempty(session_title);
    match (id, title) {
        (Some(id), None) => Some(RouteKey::SessionId(id.to_string())),
        (None, Some(title)) => Some(RouteKey::SessionTitle(title.to_string())),
        _ => None,
    }
}

fn nonempty(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

fn check_dynamic_url(url: &str, prefixes: &[String]) -> Result<(), DynamicErr> {
    if prefixes.is_empty() || !prefixes.iter().any(|prefix| url.starts_with(prefix)) {
        return Err(DynamicErr::Allowlist);
    }
    check_url(url).map_err(|_| DynamicErr::Url)
}

fn validate_secret(raw: &[u8]) -> Result<(), DynamicErr> {
    let trimmed = raw.trim_ascii_end();
    if trimmed.len() < MIN_ROTATED_KEY_BYTES {
        return Err(DynamicErr::Schema);
    }
    if u64::try_from(trimmed.len()).unwrap_or(u64::MAX) > MAX_KEY_FILE_BYTES {
        return Err(DynamicErr::Schema);
    }
    if trimmed.iter().any(u8::is_ascii_control) {
        return Err(DynamicErr::Schema);
    }
    Ok(())
}

fn dynamic_json_path(state_dir: &Path) -> PathBuf {
    state_dir.join(ROUTES_DIR).join(DYNAMIC_JSON)
}

fn import_json_into_pg(state_dir: &Path, store: &mut PgStore) -> io::Result<()> {
    let path = dynamic_json_path(state_dir);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(_) => {
            eprintln!(
                "surmount-bus-relay: skip unreadable dynamic routes {}; using PostgreSQL",
                path.display()
            );
            return Ok(());
        }
    };
    let parsed: DynamicFile = match serde_json::from_slice::<DynamicFile>(&bytes) {
        Ok(parsed) if parsed.version == 1 => parsed,
        _ => {
            eprintln!(
                "surmount-bus-relay: skip corrupt dynamic routes {}; using PostgreSQL",
                path.display()
            );
            return Ok(());
        }
    };
    for route in parsed.routes {
        let Some(key) = exclusive_file_key(&route.session_id, &route.session_title) else {
            continue;
        };
        store.upsert_dynamic_route(key.kind(), key.key(), &route.url)?;
    }
    match fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    Ok(())
}

fn route_key_from_parts(kind: &str, key: &str) -> Option<RouteKey> {
    let key = key.trim();
    if key.is_empty() {
        return None;
    }
    match kind {
        "session_id" => Some(RouteKey::SessionId(key.to_string())),
        "session_title" => Some(RouteKey::SessionTitle(key.to_string())),
        _ => None,
    }
}

fn secret_digest(key: &RouteKey) -> String {
    let mut hasher = Sha256::new();
    hasher.update(key.kind().as_bytes());
    hasher.update([0]);
    hasher.update(key.key().as_bytes());
    to_lower_hex(hasher.finalize().as_slice())
}

fn secret_path(state_dir: &Path, key: &RouteKey) -> PathBuf {
    state_dir
        .join(ROUTES_DIR)
        .join(SECRETS_DIR)
        .join(secret_digest(key))
}

fn load_secret(state_dir: &Path, key: &RouteKey) -> Option<SigningKey> {
    let bytes = fs::read(secret_path(state_dir, key)).ok()?;
    validate_secret(&bytes).ok()?;
    Some(SigningKey::from_secret_bytes(&bytes))
}

fn mkdir_0700(path: &Path) -> io::Result<()> {
    match fs::DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    fs::set_permissions(path, Permissions::from_mode(0o700))
}

fn write_durable(dest: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = dest
        .parent()
        .ok_or_else(|| io::Error::other("dynamic path has no parent"))?;
    let name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| io::Error::other("dynamic path has no file name"))?;
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".{name}.{}.{seq}.tmp", std::process::id()));
    if let Err(e) = write_then_rename(&tmp, dest, bytes) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    fs::set_permissions(dest, Permissions::from_mode(0o600))?;
    File::open(dir)?.sync_all()
}

fn write_then_rename(tmp: &Path, dest: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(tmp, dest)
}
