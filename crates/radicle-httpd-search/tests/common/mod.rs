//! Disposable PostgreSQL 18 cluster. Dest PATH must include initdb and
//! postgres. Never talks to live hosts.

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use postgres::{Client, NoTls};

pub struct PgCluster {
    pub dir: PathBuf,
    pub port: u16,
    pub user: String,
    pub dbname: String,
    child: Option<Child>,
}

impl PgCluster {
    pub fn start(label: &str) -> Self {
        let dir = temp_dir(label);
        let data = dir.join("data");
        let sock = dir.join("sock");
        fs::create_dir_all(&sock).unwrap();
        let user = std::env::var("USER")
            .or_else(|_| std::env::var("LOGNAME"))
            .unwrap_or_else(|_| "nixbuilder".into());
        let initdb = which("initdb").expect("initdb must be on PATH (PostgreSQL 18)");
        let postgres = which("postgres").expect("postgres must be on PATH (PostgreSQL 18)");
        let status = Command::new(&initdb)
            .arg("-D")
            .arg(&data)
            .arg("--auth=trust")
            .arg("--auth-local=trust")
            .arg("--encoding=UTF8")
            .arg("--locale=C")
            .arg("--no-sync")
            .status()
            .unwrap();
        assert!(status.success(), "initdb failed: {status}");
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
        let dbname = "heartwood_search".to_string();
        let cluster = Self {
            dir: dir.clone(),
            port,
            user: user.clone(),
            dbname: dbname.clone(),
            child: Some(child),
        };
        let mut last_err = String::new();
        for _ in 0..120 {
            match cluster.connect_admin() {
                Ok(mut admin) => {
                    admin
                        .batch_execute(&format!("CREATE DATABASE {dbname}"))
                        .unwrap();
                    return cluster;
                }
                Err(e) => {
                    last_err = format!("{e:?}");
                    thread::sleep(Duration::from_millis(50));
                }
            }
        }
        let log_body = fs::read_to_string(&log_path).unwrap_or_default();
        panic!("postgres did not become ready: {last_err}\nlog:\n{log_body}");
    }

    fn connect_admin(&self) -> Result<Client, postgres::Error> {
        let mut cfg = postgres::Config::new();
        cfg.host(self.dir.join("sock").to_str().unwrap());
        cfg.port(self.port);
        cfg.user(&self.user);
        cfg.dbname("template1");
        cfg.connect(NoTls)
    }

    pub fn connect(&self) -> Client {
        let mut cfg = postgres::Config::new();
        cfg.host(self.dir.join("sock").to_str().unwrap());
        cfg.port(self.port);
        cfg.user(&self.user);
        cfg.dbname(&self.dbname);
        cfg.connect(NoTls).expect("connect heartwood_search")
    }
}

impl Drop for PgCluster {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}

pub fn temp_dir(label: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    p.push(format!(
        "httpd-search-{}-{}-{}",
        label,
        std::process::id(),
        n
    ));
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
