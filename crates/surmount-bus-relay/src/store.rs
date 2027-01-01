//! File-directory layout used to import into PostgreSQL 18 (`crate::pg`).
//!
//! Product durable state is `bus.seen`, `bus.events`, `bus.dead`, and
//! `bus.dynamic_routes`. These directories remain the import source:
//!
//! - `queue/<sha256(dedupe_key)>.json`: pending delivery (QueuedRecord)
//! - `seen/<sha256(dedupe_key)>`: first-seen Unix ms, then the dedupe key
//! - `dead/<sha256(dedupe_key)>.json`: gave up after the retry window
//!
//! File writes stay temp file, fsync, rename, then directory fsync so a
//! crash during import still has a consistent source tree.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::event::{DEDUPE_WINDOW_SECS, Event};
use crate::signature::to_lower_hex;

const QUEUE_DIR: &str = "queue";
const SEEN_DIR: &str = "seen";
const DEAD_DIR: &str = "dead";
const DEDUPE_WINDOW_MS: i64 = DEDUPE_WINDOW_SECS * 1_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueuedRecord {
    pub dedupe_key: String,
    pub session_id: String,
    pub session_title: String,
    /// The raw event line: the exact webhook body.
    pub body: String,
    pub first_seen_unix_ms: i64,
    pub attempts: u32,
    pub next_attempt_unix_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Admission {
    Queued(QueuedRecord),
    Duplicate,
}

/// File name stem for a dedupe key (keys may hold any token bytes).
pub fn key_digest(dedupe_key: &str) -> String {
    to_lower_hex(Sha256::digest(dedupe_key.as_bytes()).as_slice())
}

pub struct Store {
    root: PathBuf,
    admission: Mutex<()>,
    tmp_seq: AtomicU64,
}

impl Store {
    pub fn open(root: &Path) -> io::Result<Self> {
        for sub in [QUEUE_DIR, SEEN_DIR, DEAD_DIR] {
            let dir = root.join(sub);
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&dir)?;
            remove_stale_tmp(&dir)?;
        }
        Ok(Self {
            root: root.to_path_buf(),
            admission: Mutex::new(()),
            tmp_seq: AtomicU64::new(0),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn queue_path(&self, dedupe_key: &str) -> PathBuf {
        self.root
            .join(QUEUE_DIR)
            .join(format!("{}.json", key_digest(dedupe_key)))
    }

    pub fn seen_path(&self, dedupe_key: &str) -> PathBuf {
        self.root.join(SEEN_DIR).join(key_digest(dedupe_key))
    }

    pub fn dead_path(&self, dedupe_key: &str) -> PathBuf {
        self.root
            .join(DEAD_DIR)
            .join(format!("{}.json", key_digest(dedupe_key)))
    }

    /// Queue an event unless its dedupe key was seen inside the window, is
    /// still queued, or is dead. Returns only after the queue record and the
    /// dedupe marker are both durable.
    pub fn admit(&self, event: &Event, now_ms: i64) -> io::Result<Admission> {
        let _guard = self
            .admission
            .lock()
            .map_err(|_| io::Error::other("admission lock poisoned"))?;
        let key = event.dedupe_key.as_str();
        if self.seen_within_window(key, now_ms)?
            || self.queue_path(key).try_exists()?
            || self.dead_path(key).try_exists()?
        {
            return Ok(Admission::Duplicate);
        }
        let record = QueuedRecord {
            dedupe_key: event.dedupe_key.clone(),
            session_id: event.session_id.clone(),
            session_title: event.session_title.clone(),
            body: event.raw.clone(),
            first_seen_unix_ms: now_ms,
            attempts: 0,
            next_attempt_unix_ms: now_ms,
        };
        self.write_record(&self.queue_path(key), &record)?;
        self.write_durable(
            &self.seen_path(key),
            format!("{now_ms}\n{key}\n").as_bytes(),
        )?;
        Ok(Admission::Queued(record))
    }

    fn seen_within_window(&self, dedupe_key: &str, now_ms: i64) -> io::Result<bool> {
        match fs::read_to_string(self.seen_path(dedupe_key)) {
            // An unreadable marker counts as seen: waking an elephant twice
            // is worse than refusing one replay. First line is the timestamp;
            // a second line (the key) is ignored here.
            Ok(text) => Ok(match parse_seen_first_ms(&text) {
                Some(first_ms) => now_ms.saturating_sub(first_ms) < DEDUPE_WINDOW_MS,
                None => true,
            }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Persist attempts and the next attempt time.
    ///
    /// Skip if the record is already dead or no longer queued, so a second
    /// delivery task cannot recreate the queue file after dead-letter.
    pub fn update(&self, record: &QueuedRecord) -> io::Result<()> {
        let _guard = self
            .admission
            .lock()
            .map_err(|_| io::Error::other("admission lock poisoned"))?;
        let key = record.dedupe_key.as_str();
        if self.dead_path(key).try_exists()? {
            return Ok(());
        }
        let queue = self.queue_path(key);
        if !queue.try_exists()? {
            return Ok(());
        }
        self.write_record(&queue, record)
    }

    /// Delivered or dropped: remove the queue record. The seen marker stays.
    pub fn complete(&self, dedupe_key: &str) -> io::Result<()> {
        let _guard = self
            .admission
            .lock()
            .map_err(|_| io::Error::other("admission lock poisoned"))?;
        remove_durable(&self.queue_path(dedupe_key))
    }

    /// Retry window spent: move the record to dead/.
    ///
    /// Write the updated record into the queue file, then rename it onto
    /// dead/. The dead file cannot appear while the queue file still exists.
    pub fn mark_dead(&self, record: &QueuedRecord) -> io::Result<()> {
        let _guard = self
            .admission
            .lock()
            .map_err(|_| io::Error::other("admission lock poisoned"))?;
        let queue = self.queue_path(&record.dedupe_key);
        let dead = self.dead_path(&record.dedupe_key);
        let dead_dir = dead
            .parent()
            .ok_or_else(|| io::Error::other("store path has no parent"))?;
        let queue_dir = queue
            .parent()
            .ok_or_else(|| io::Error::other("store path has no parent"))?;
        self.write_record(&queue, record)?;
        fs::rename(&queue, &dead)?;
        sync_dir(dead_dir)?;
        sync_dir(queue_dir)?;
        Ok(())
    }

    /// Every queued record, oldest first (relay start resumes these).
    pub fn load_pending(&self) -> io::Result<Vec<QueuedRecord>> {
        let mut records = Vec::new();
        for entry in fs::read_dir(self.root.join(QUEUE_DIR))? {
            let entry = entry?;
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                continue;
            };
            if name.starts_with('.') || !name.ends_with(".json") {
                continue;
            }
            let text = fs::read_to_string(entry.path())?;
            match serde_json::from_str::<QueuedRecord>(&text) {
                Ok(record) => records.push(record),
                Err(e) => eprintln!("surmount-bus-relay: skip unreadable queue record {name}: {e}"),
            }
        }
        records.sort_by_key(|record| record.first_seen_unix_ms);
        Ok(records)
    }

    /// Remove dedupe markers older than the window. Returns how many.
    pub fn prune_seen(&self, now_ms: i64) -> io::Result<usize> {
        let _guard = self
            .admission
            .lock()
            .map_err(|_| io::Error::other("admission lock poisoned"))?;
        let mut removed = 0;
        for entry in fs::read_dir(self.root.join(SEEN_DIR))? {
            let entry = entry?;
            if entry
                .file_name()
                .to_str()
                .is_none_or(|name| name.starts_with('.'))
            {
                continue;
            }
            let expired = match fs::read_to_string(entry.path()) {
                Ok(text) => match parse_seen_first_ms(&text) {
                    Some(first_ms) => now_ms.saturating_sub(first_ms) >= DEDUPE_WINDOW_MS,
                    None => true,
                },
                Err(e) if e.kind() == io::ErrorKind::NotFound => false,
                Err(e) => return Err(e),
            };
            if expired {
                remove_durable(&entry.path())?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    fn write_record(&self, dest: &Path, record: &QueuedRecord) -> io::Result<()> {
        let bytes = serde_json::to_vec(record).map_err(io::Error::other)?;
        self.write_durable(dest, &bytes)
    }

    fn write_durable(&self, dest: &Path, bytes: &[u8]) -> io::Result<()> {
        let dir = dest
            .parent()
            .ok_or_else(|| io::Error::other("store path has no parent"))?;
        let name = dest
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| io::Error::other("store path has no file name"))?;
        let seq = self.tmp_seq.fetch_add(1, Ordering::Relaxed);
        let tmp = dir.join(format!(".{name}.{}.{seq}.tmp", std::process::id()));
        if let Err(e) = write_then_rename(&tmp, dest, bytes) {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        sync_dir(dir)
    }
}

fn parse_seen_first_ms(text: &str) -> Option<i64> {
    text.lines().next()?.trim().parse().ok()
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

fn sync_dir(dir: &Path) -> io::Result<()> {
    File::open(dir)?.sync_all()
}

fn remove_durable(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    }
    match path.parent() {
        Some(dir) => sync_dir(dir),
        None => Ok(()),
    }
}

fn remove_stale_tmp(dir: &Path) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let stale = entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with('.') && name.ends_with(".tmp"));
        if stale {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}
