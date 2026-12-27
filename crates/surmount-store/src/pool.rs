//! Tokio PostgreSQL 18 pool. Unix sockets use NoTls. TCP uses rustls.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::runtime::Runtime;
use tokio::sync::Mutex;
use tokio_postgres::{Client, Config, NoTls, Transaction};

use crate::error::{Result, StoreError};
use crate::tls::{is_unix_host, make_tls};
use crate::types::{FenceToken, NodeId, StoreConfig};

/// Shared tokio-postgres client on a dedicated runtime.
pub struct PgPool {
    rt: Runtime,
    client: Mutex<Client>,
    pub config: StoreConfig,
    /// Client-side bound; PostgreSQL COMMIT wait for a missing sync replica
    /// is inside a critical section, so `SET statement_timeout` does not abort it.
    statement_timeout_ms: AtomicU32,
}

impl PgPool {
    pub fn connect(config: &StoreConfig) -> Result<Self> {
        crate::tls::install_aws_lc();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(2)
            .thread_name("surmount-store")
            .build()
            .map_err(|err| StoreError::Config(format!("tokio runtime: {err}")))?;
        let client = rt.block_on(connect_client(config))?;
        let pool = Self {
            rt,
            client: Mutex::new(client),
            config: config.clone(),
            statement_timeout_ms: AtomicU32::new(0),
        };
        let version = pool.server_version_num()?;
        if !(180000..190000).contains(&version) {
            return Err(StoreError::Config(format!(
                "PostgreSQL 18 required; server_version_num={version}"
            )));
        }
        Ok(pool)
    }

    pub fn block_on<F, T>(&self, fut: F) -> T
    where
        F: std::future::Future<Output = T>,
    {
        self.rt.block_on(fut)
    }

    pub fn server_version_num(&self) -> Result<i32> {
        self.block_on(async {
            let client = self.client.lock().await;
            let row = client
                .query_one("SELECT current_setting('server_version_num')", &[])
                .await?;
            let raw: String = row.get(0);
            raw.trim()
                .parse::<i32>()
                .map_err(|_| StoreError::postgres("version", format!("{raw:?} is not an integer")))
        })
    }

    pub fn write_kv(&self, epoch: u64, k: &str, v: &str) -> Result<()> {
        refuse_private_key_text(v)?;
        let node = self.config.node.as_str().to_string();
        let k = k.to_string();
        let v = v.to_string();
        let timeout_ms = self.statement_timeout_ms.load(Ordering::Relaxed);
        self.block_on(async move {
            let mut client = self.client.lock().await;
            let cancel = client.cancel_token();
            let work = async {
                let tx = client.transaction().await?;
                epoch_write_begin(&tx, &node, epoch).await?;
                tx.execute(
                    "INSERT INTO ha.dest_kv (k, v) VALUES ($1, $2)
                     ON CONFLICT (k) DO UPDATE SET v = EXCLUDED.v",
                    &[&k, &v],
                )
                .await?;
                tx.commit().await?;
                Ok::<(), StoreError>(())
            };
            if timeout_ms == 0 {
                return work.await;
            }
            tokio::select! {
                r = work => r,
                () = tokio::time::sleep(Duration::from_millis(u64::from(timeout_ms))) => {
                    let _ = cancel.cancel_query(NoTls).await;
                    Err(StoreError::Timeout(format!(
                        "write_kv statement_timeout {timeout_ms}ms"
                    )))
                }
            }
        })
    }

    pub fn read_kv(&self, k: &str) -> Result<Option<String>> {
        let k = k.to_string();
        self.block_on(async move {
            let client = self.client.lock().await;
            let row = client
                .query_opt("SELECT v FROM ha.dest_kv WHERE k = $1", &[&k])
                .await?;
            Ok(row.map(|r| r.get(0)))
        })
    }

    pub fn set_statement_timeout_ms(&self, ms: u32) -> Result<()> {
        self.statement_timeout_ms.store(ms, Ordering::Relaxed);
        let sql = format!("SET statement_timeout = '{ms}ms'");
        self.block_on(async move {
            let client = self.client.lock().await;
            client.batch_execute(&sql).await?;
            Ok(())
        })
    }

    pub fn current_epoch(&self) -> Result<u64> {
        self.block_on(async {
            let client = self.client.lock().await;
            let row = client
                .query_one("SELECT epoch FROM ha.cluster_epoch WHERE id = 1", &[])
                .await?;
            let epoch: i64 = row.get(0);
            Ok(epoch as u64)
        })
    }

    pub fn bump_epoch_local(&self) -> Result<u64> {
        self.block_on(async {
            let mut client = self.client.lock().await;
            let tx = client.transaction().await?;
            tx.batch_execute("SET LOCAL synchronous_commit = local")
                .await?;
            let row = tx
                .query_one(
                    "UPDATE ha.cluster_epoch SET epoch = epoch + 1 WHERE id = 1 RETURNING epoch",
                    &[],
                )
                .await?;
            let epoch: i64 = row.get(0);
            tx.commit().await?;
            Ok(epoch as u64)
        })
    }

    pub fn with_client<F, T>(&self, f: F) -> Result<T>
    where
        F: for<'a> FnOnce(
                &'a Client,
            ) -> std::pin::Pin<
                Box<dyn std::future::Future<Output = Result<T>> + Send + 'a>,
            > + Send,
        T: Send,
    {
        self.block_on(async {
            let client = self.client.lock().await;
            f(&client).await
        })
    }

    pub async fn lock_client(&self) -> tokio::sync::MutexGuard<'_, Client> {
        self.client.lock().await
    }

    pub fn now_unix() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }
}

pub async fn epoch_write_begin(tx: &Transaction<'_>, node: &str, epoch: u64) -> Result<()> {
    let epoch_i = epoch as i64;
    tx.execute("SELECT ha.require_writer($1, $2)", &[&node, &epoch_i])
        .await
        .map_err(map_fence_err)?;
    Ok(())
}

pub fn map_fence_err(err: tokio_postgres::Error) -> StoreError {
    StoreError::from(err)
}

pub fn refuse_private_key_text(text: &str) -> Result<()> {
    let upper = text.to_ascii_uppercase();
    for needle in [
        "BEGIN OPENSSH PRIVATE KEY",
        "BEGIN RSA PRIVATE KEY",
        "BEGIN PRIVATE KEY",
        "BEGIN EC PRIVATE KEY",
        "BEGIN ENCRYPTED PRIVATE KEY",
    ] {
        if upper.contains(needle) {
            return Err(StoreError::PrivateKey(
                "refusing to store host private key material".to_string(),
            ));
        }
    }
    Ok(())
}

async fn connect_client(config: &StoreConfig) -> Result<Client> {
    let mut pg = Config::new();
    pg.host(&config.socket_or_host);
    pg.port(config.port);
    pg.user(&config.user);
    pg.dbname(&config.database);
    pg.application_name("surmount-store");
    if is_unix_host(&config.socket_or_host) {
        let (client, conn) = pg.connect(NoTls).await?;
        tokio::spawn(async move {
            let _ = conn.await;
        });
        return Ok(client);
    }
    let tls = make_tls(config)?;
    let (client, conn) = pg.connect(tls).await?;
    tokio::spawn(async move {
        let _ = conn.await;
    });
    Ok(client)
}

/// Connect and return an [`Arc`] [`crate::types::HaStore`].
pub fn connect(config: &StoreConfig) -> Result<Arc<dyn crate::types::HaStore>> {
    let pool = PgPool::connect(config)?;
    Ok(Arc::new(crate::ha_store::PgHaStore::new(pool)))
}

pub fn default_user() -> String {
    std::env::var("USER").unwrap_or_else(|_| "nixbuilder".to_string())
}

pub fn node_from_config(config: &StoreConfig) -> NodeId {
    config.node
}

pub fn fence_from_row(
    epoch: i64,
    writer: &str,
    slot: &str,
    lease_id: String,
) -> Result<FenceToken> {
    Ok(FenceToken {
        epoch: crate::types::Epoch(epoch as u64),
        writer: writer.parse()?,
        slot: slot.parse()?,
        lease_id,
    })
}
