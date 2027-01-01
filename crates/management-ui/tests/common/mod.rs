//! Disposable PostgreSQL 18 for Heartwood 7.3 T7 dest cargo tests.
//! Unix socket only. Never logs DATABASE_URL. Horizon never runs cargo.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

pub const SCHEMA_SQL: &str = include_str!("../../migrations/ui/0001_init.sql");
pub const RATE_LIMIT_UPSERT_SQL: &str = r#"
INSERT INTO ui.rate_limits (scope, key_digest, window_start_unix, count)
VALUES ('auth', 'k', 1000, 1)
ON CONFLICT (scope, key_digest) DO UPDATE SET
  count = CASE
    WHEN ui.rate_limits.window_start_unix = EXCLUDED.window_start_unix
      THEN ui.rate_limits.count + 1
    ELSE 1
  END,
  window_start_unix = CASE
    WHEN ui.rate_limits.window_start_unix = EXCLUDED.window_start_unix
      THEN ui.rate_limits.window_start_unix
    ELSE EXCLUDED.window_start_unix
  END
RETURNING count
"#;

static SEQ: AtomicU64 = AtomicU64::new(0);

pub struct Pg18 {
    pub datadir: PathBuf,
    pub sockdir: PathBuf,
    pub port: u16,
    pub database: String,
    /// initdb superuser is the OS account that ran boot.
    pub user: String,
    pg_ctl: PathBuf,
}

impl Pg18 {
    pub fn boot() -> Self {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let root = std::env::temp_dir().join(format!("t7pg{pid}-{n}"));
        let datadir = root.join("data");
        let sockdir = root.join("s");
        fs::create_dir_all(&datadir).expect("pg datadir");
        fs::create_dir_all(&sockdir).expect("pg sockdir");
        let bindir = pg18_bindir();
        let initdb = bindir.join("initdb");
        let postgres = bindir.join("postgres");
        let pg_ctl = bindir.join("pg_ctl");
        let createdb = bindir.join("createdb");
        let psql = bindir.join("psql");
        for bin in [&initdb, &postgres, &pg_ctl, &createdb, &psql] {
            assert!(
                bin.is_file(),
                "Real PostgreSQL 18 required; missing {}",
                bin.display()
            );
        }
        let ver = Command::new(&postgres)
            .arg("--version")
            .output()
            .expect("postgres --version");
        let ver_s = String::from_utf8_lossy(&ver.stdout);
        assert!(
            ver_s.contains(" 18.") || ver_s.contains(" 18 "),
            "Real PostgreSQL 18 required; got {ver_s:?}"
        );
        let port = 20000 + ((pid as u16) % 20000).saturating_add(n as u16 % 100);
        let status = Command::new(&initdb)
            .args([
                "-D",
                datadir.to_str().expect("datadir utf8"),
                "--auth=trust",
                "--auth-host=reject",
                "--data-checksums",
                "--locale=C",
                "--encoding=UTF8",
                "--no-instructions",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .status()
            .expect("initdb spawn");
        assert!(status.success(), "initdb failed");
        let log = root.join("pg.log");
        let sock_s = sockdir.to_str().expect("sockdir utf8");
        let start = Command::new(&pg_ctl)
            .args([
                "-D",
                datadir.to_str().expect("datadir utf8"),
                "-l",
                log.to_str().expect("log utf8"),
                "-w",
                "-t",
                "20",
                "-o",
            ])
            .arg(format!(
                "-k {sock_s} -p {port} -c listen_addresses= -c unix_socket_directories={sock_s}"
            ))
            .arg("start")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .status()
            .expect("pg_ctl start spawn");
        if !start.success() {
            let tail = fs::read_to_string(&log).unwrap_or_default();
            panic!("pg_ctl start failed; log tail: {tail}");
        }
        wait_ready(&psql, &sockdir, port);
        let db = format!("t7ui{pid}{n}");
        let mk = Command::new(&createdb)
            .args(["-h", sock_s, "-p", &port.to_string(), &db])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .status()
            .expect("createdb spawn");
        assert!(mk.success(), "createdb failed");
        let user = std::env::var("USER")
            .or_else(|_| std::env::var("LOGNAME"))
            .expect("USER or LOGNAME (initdb superuser is the OS account)");
        let pg = Self {
            datadir,
            sockdir,
            port,
            database: db,
            user,
            pg_ctl,
        };
        pg.psql_file_str("schema", SCHEMA_SQL);
        pg
    }

    pub fn psql(&self, sql: &str) -> String {
        self.psql_args(&["-v", "ON_ERROR_STOP=1", "-t", "-A", "-q", "-c", sql])
    }

    pub fn psql_file_str(&self, tag: &str, sql: &str) {
        let path = self.sockdir.join(format!("{tag}.sql"));
        fs::write(&path, sql).expect("write sql");
        let _ = self.psql_args(&[
            "-v",
            "ON_ERROR_STOP=1",
            "-f",
            path.to_str().expect("sql path"),
        ]);
    }

    pub fn pg_dump(&self) -> String {
        let dump = pg18_bindir().join("pg_dump");
        if !dump.is_file() {
            return String::new();
        }
        let out = Command::new(&dump)
            .args([
                "-h",
                self.sockdir.to_str().expect("sock"),
                "-p",
                &self.port.to_string(),
                "--schema=ui",
                "--inserts",
                &self.database,
            ])
            .stdin(Stdio::null())
            .output()
            .expect("pg_dump");
        assert!(out.status.success(), "pg_dump failed");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn psql_args(&self, extra: &[&str]) -> String {
        let psql = pg18_bindir().join("psql");
        let mut cmd = Command::new(&psql);
        cmd.args([
            "-h",
            self.sockdir.to_str().expect("sock"),
            "-p",
            &self.port.to_string(),
            "-d",
            &self.database,
        ]);
        cmd.args(extra);
        cmd.stdin(Stdio::null());
        let out = cmd.output().expect("psql");
        if !out.status.success() {
            panic!(
                "psql failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }
}

impl Drop for Pg18 {
    fn drop(&mut self) {
        let _ = Command::new(&self.pg_ctl)
            .args([
                "-D",
                self.datadir.to_str().unwrap_or("."),
                "-m",
                "immediate",
                "stop",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if let Some(root) = self.datadir.parent() {
            let _ = fs::remove_dir_all(root);
        }
    }
}

fn wait_ready(psql: &Path, sockdir: &Path, port: u16) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let ok = Command::new(psql)
            .args([
                "-h",
                sockdir.to_str().expect("sock"),
                "-p",
                &port.to_string(),
                "-d",
                "postgres",
                "-c",
                "SELECT 1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            return;
        }
        if Instant::now() > deadline {
            panic!("PostgreSQL 18 did not become ready on unix socket");
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn pg18_bindir() -> PathBuf {
    if let Ok(dir) = std::env::var("SURMOUNT_PG_BIN") {
        let p = PathBuf::from(dir);
        if p.join("postgres").is_file() {
            return p;
        }
    }
    if let Some(cfg) = which("pg_config") {
        if let Ok(out) = Command::new(cfg).arg("--bindir").output() {
            let dir = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
            if dir.join("postgres").is_file() {
                return dir;
            }
        }
    }
    if let Some(postgres) = which("postgres") {
        if let Some(dir) = postgres.parent() {
            return dir.to_path_buf();
        }
    }
    for dir in [
        "/usr/lib/postgresql/18/bin",
        "/usr/pgsql-18/bin",
        "/usr/local/pgsql/bin",
    ] {
        let p = Path::new(dir);
        if p.join("postgres").is_file() {
            return p.to_path_buf();
        }
    }
    panic!(
        "Real PostgreSQL 18 required on dest (initdb/postgres/pg_ctl/psql). Set SURMOUNT_PG_BIN to the PostgreSQL 18 bin directory."
    );
}

fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}
