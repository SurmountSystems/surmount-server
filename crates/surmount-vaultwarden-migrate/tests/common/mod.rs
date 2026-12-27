//! Disposable PostgreSQL 18 cluster and SQLite fixtures. Dest PATH must
//! include initdb and postgres. Never talks to live Vaultwarden.
#![allow(dead_code)]

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use postgres::{Client, NoTls};
use rusqlite::Connection;

static SOCK_SEQ: AtomicU32 = AtomicU32::new(0);

pub struct PgCluster {
    pub dir: PathBuf,
    sock: PathBuf,
    pub port: u16,
    pub user: String,
    pub dbname: String,
    child: Option<Child>,
}

impl PgCluster {
    pub fn start(label: &str) -> Self {
        let dir = temp_dir(label);
        let data = dir.join("data");
        // Unix socket path must stay under sun_path (108). Keep it on /tmp.
        let sock = short_sock_dir();
        let user = std::env::var("USER")
            .or_else(|_| std::env::var("LOGNAME"))
            .unwrap_or_else(|_| "nixbuilder".into());
        let initdb = which("initdb").expect("initdb must be on PATH (PostgreSQL 18)");
        let postgres = which("postgres").expect("postgres must be on PATH (PostgreSQL 18)");
        let initdb_log_path = dir.join("initdb.log");
        let initdb_log = fs::File::create(&initdb_log_path).unwrap();
        let status = Command::new(&initdb)
            .arg("-D")
            .arg(&data)
            .arg("--auth=trust")
            .arg("--auth-local=trust")
            .arg("--encoding=UTF8")
            .arg("--locale=C")
            .arg("--no-sync")
            .stdout(Stdio::from(initdb_log.try_clone().unwrap()))
            .stderr(Stdio::from(initdb_log))
            .status()
            .unwrap();
        if !status.success() {
            let body = fs::read_to_string(&initdb_log_path).unwrap_or_default();
            panic!("initdb failed: {status}\nlog:\n{body}");
        }
        let port = free_port();
        let log_path = dir.join("postgres.log");
        let log = fs::File::create(&log_path).unwrap();
        let child = Command::new(&postgres)
            .arg("-D")
            .arg(&data)
            .arg("-k")
            .arg(&sock)
            .arg("-p")
            .arg(port.to_string())
            .arg("-c")
            .arg("listen_addresses=")
            .arg("-c")
            .arg("fsync=off")
            .arg("-c")
            .arg("synchronous_commit=off")
            .arg("-c")
            .arg("full_page_writes=off")
            .arg("-c")
            .arg("max_connections=20")
            .arg("-c")
            .arg("shared_buffers=16MB")
            .stdout(Stdio::null())
            .stderr(Stdio::from(log))
            .spawn()
            .expect("spawn postgres");
        let dbname = "vw_migrate".to_string();
        let cluster = Self {
            dir: dir.clone(),
            sock,
            port,
            user: user.clone(),
            dbname: dbname.clone(),
            child: Some(child),
        };
        let mut last_err = String::new();
        for _ in 0..200 {
            match cluster.connect_admin() {
                Ok(mut admin) => {
                    admin
                        .batch_execute(&format!("CREATE DATABASE {dbname}"))
                        .unwrap();
                    return cluster;
                }
                Err(e) => {
                    last_err = format!("{e:?}");
                    thread::sleep(Duration::from_millis(100));
                }
            }
        }
        let log_body = fs::read_to_string(&log_path).unwrap_or_default();
        panic!("postgres did not become ready: {last_err}\nlog:\n{log_body}");
    }

    fn connect_admin(&self) -> std::result::Result<Client, postgres::Error> {
        let mut cfg = postgres::Config::new();
        cfg.host(self.sock.to_str().unwrap());
        cfg.port(self.port);
        cfg.user(&self.user);
        cfg.dbname("template1");
        cfg.connect(NoTls)
    }

    pub fn connect(&self) -> Client {
        let mut cfg = postgres::Config::new();
        cfg.host(self.sock.to_str().unwrap());
        cfg.port(self.port);
        cfg.user(&self.user);
        cfg.dbname(&self.dbname);
        cfg.connect(NoTls).expect("connect vw_migrate")
    }

    pub fn database_url(&self) -> String {
        format!(
            "postgresql://{}@/{}?host={}&port={}",
            self.user,
            self.dbname,
            self.sock.display(),
            self.port
        )
    }

    pub fn write_url_file(&self) -> PathBuf {
        let path = self.dir.join("database.url");
        fs::write(&path, format!("DATABASE_URL={}\n", self.database_url())).unwrap();
        path
    }
}

impl Drop for PgCluster {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = fs::remove_dir_all(&self.dir);
        let _ = fs::remove_dir_all(&self.sock);
    }
}

pub fn temp_dir(label: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    p.push(format!("vw-{}-{}-{}", label, std::process::id(), n));
    fs::create_dir_all(&p).unwrap();
    p
}

fn short_sock_dir() -> PathBuf {
    let n = SOCK_SEQ.fetch_add(1, Ordering::Relaxed);
    let p = PathBuf::from(format!("/tmp/v{}s{}", std::process::id(), n));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn which(bin: &str) -> Option<PathBuf> {
    if let Ok(path) = std::env::var("PATH") {
        for dir in path.split(':') {
            let p = Path::new(dir).join(bin);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

pub fn write_sqlite_type_fixture(path: &Path) {
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         CREATE TABLE users (
           uuid TEXT PRIMARY KEY,
           enabled INTEGER NOT NULL,
           created_at TEXT NOT NULL,
           password_hash BLOB NOT NULL
         );
         CREATE TABLE seq_items (
           id INTEGER PRIMARY KEY AUTOINCREMENT,
           user_uuid TEXT NOT NULL REFERENCES users(uuid),
           payload BLOB NOT NULL
         );
         INSERT INTO users (uuid, enabled, created_at, password_hash)
           VALUES ('u1', 1, '2026-01-02 03:04:05', x'deadbeef');
         INSERT INTO seq_items (user_uuid, payload) VALUES ('u1', x'00ff');
         INSERT INTO seq_items (user_uuid, payload) VALUES ('u1', x'aabb');",
    )
    .unwrap();
}

pub fn create_postgres_type_schema(client: &mut Client) {
    client
        .batch_execute(
            "CREATE TABLE users (
               uuid TEXT PRIMARY KEY,
               enabled BOOLEAN NOT NULL,
               created_at TIMESTAMP NOT NULL,
               password_hash BYTEA NOT NULL
             );
             CREATE TABLE seq_items (
               id INTEGER PRIMARY KEY GENERATED BY DEFAULT AS IDENTITY,
               user_uuid TEXT NOT NULL REFERENCES users(uuid),
               payload BYTEA NOT NULL
             );",
        )
        .unwrap();
}
