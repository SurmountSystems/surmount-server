//! Synchronous [`HaStore`] over a real PostgreSQL 18 connection.

use tokio_postgres::Transaction;

use crate::error::{Result, StoreError};
use crate::pool::{PgPool, fence_from_row, map_fence_err, refuse_private_key_text};
use crate::types::{
    Epoch, FenceToken, HaPhase, HaStatusSnapshot, HaStore, ProbeSample, ServiceHaStatus,
    SyncPosition,
};

const GIT_MANIFEST_KEY: &str = "git_manifest_blake3";
const STALE_AFTER_SECS: i64 = 30;

/// PostgreSQL-backed HaStore. Async callers wrap in `spawn_blocking`.
pub struct PgHaStore {
    pub pool: PgPool,
}

impl PgHaStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl HaStore for PgHaStore {
    fn current_fence(&self) -> Result<FenceToken> {
        self.pool.block_on(async {
            let client = self.pool.lock_client().await;
            let row = client
                .query_opt(
                    "SELECT epoch, writer, slot, lease_id FROM ha.fence WHERE id = 1",
                    &[],
                )
                .await?;
            let Some(row) = row else {
                return Err(StoreError::NotFound("ha.fence".to_string()));
            };
            let epoch: i64 = row.get(0);
            let writer: String = row.get(1);
            let slot: String = row.get(2);
            let lease_id: String = row.get(3);
            fence_from_row(epoch, &writer, &slot, lease_id)
        })
    }

    fn install_fence(&self, token: &FenceToken) -> Result<()> {
        refuse_private_key_text(&token.lease_id)?;
        let epoch_i = token.epoch.0 as i64;
        let writer = token.writer.as_str().to_string();
        let slot = token.slot.as_str().to_string();
        let lease = token.lease_id.clone();
        let now = PgPool::now_unix();
        let services = serde_json::to_value(vec![ServiceHaStatus {
            service: "postgresql".to_string(),
            node: token.writer,
            role: "primary".to_string(),
            slot: token.slot,
            epoch: token.epoch,
            phase: HaPhase::StablePrimary,
            replication_lag_bytes: None,
            replication_lag_ms: None,
            uptime_seconds: 0,
            availability_24h_ppm: None,
            healthy: true,
            stale: false,
        }])
        .map_err(|err| StoreError::Config(format!("status json: {err}")))?;
        self.pool.block_on(async move {
            let mut client = self.pool.lock_client().await;
            let tx = client.transaction().await?;
            tx.batch_execute("SET LOCAL synchronous_commit = local")
                .await?;
            let current: i64 = tx
                .query_one(
                    "SELECT epoch FROM ha.cluster_epoch WHERE id = 1 FOR UPDATE",
                    &[],
                )
                .await?
                .get(0);
            if epoch_i <= current {
                return Err(StoreError::StaleEpoch {
                    expected: current as u64,
                    got: epoch_i as u64,
                });
            }
            tx.execute(
                "UPDATE ha.cluster_epoch SET epoch = $1 WHERE id = 1",
                &[&epoch_i],
            )
            .await?;
            tx.execute(
                "UPDATE ha.fence
                 SET epoch = $1, writer = $2, slot = $3, lease_id = $4, installed_at = now()
                 WHERE id = 1",
                &[&epoch_i, &writer, &slot, &lease],
            )
            .await?;
            tx.execute(
                "UPDATE ha.status
                 SET generated_at = $1, active_node = $2, epoch = $3, phase = $4, services = $5
                 WHERE id = 1",
                &[
                    &now,
                    &writer,
                    &epoch_i,
                    &HaPhase::StablePrimary.as_str(),
                    &services,
                ],
            )
            .await?;
            tx.commit().await?;
            Ok(())
        })
    }

    fn sync_position(&self) -> Result<SyncPosition> {
        self.pool.block_on(async {
            let client = self.pool.lock_client().await;
            let row = client
                .query_one(
                    "SELECT timeline_id,
                            CASE WHEN pg_is_in_recovery()
                                 THEN pg_last_wal_replay_lsn()
                                 ELSE pg_current_wal_lsn()
                            END::text,
                            (SELECT epoch FROM ha.cluster_epoch WHERE id = 1)
                     FROM pg_control_checkpoint()",
                    &[],
                )
                .await?;
            let timeline: i32 = row.get(0);
            let lsn: String = row.get(1);
            let epoch: i64 = row.get(2);
            let git = client
                .query_opt(
                    "SELECT v FROM ha.dest_kv WHERE k = $1",
                    &[&GIT_MANIFEST_KEY],
                )
                .await?;
            let git_manifest_blake3 = git.map(|r| r.get(0)).unwrap_or_default();
            Ok(SyncPosition {
                timeline: timeline as u32,
                lsn,
                git_manifest_blake3,
                epoch: Epoch(epoch as u64),
            })
        })
    }

    fn record_transition(
        &self,
        from: HaPhase,
        to: HaPhase,
        token: &FenceToken,
        detail: &str,
    ) -> Result<()> {
        refuse_private_key_text(&token.lease_id)?;
        refuse_private_key_text(detail)?;
        let writer = token.writer.as_str().to_string();
        let slot = token.slot.as_str().to_string();
        let lease = token.lease_id.clone();
        let epoch_i = token.epoch.0 as i64;
        let from_s = from.as_str().to_string();
        let to_s = to.as_str().to_string();
        let detail = detail.to_string();
        let now = PgPool::now_unix();
        self.pool.block_on(async move {
            let mut client = self.pool.lock_client().await;
            let tx = client.transaction().await?;
            require_writer(&tx, &writer, epoch_i).await?;
            tx.execute(
                "INSERT INTO ha.transitions
                 (from_phase, to_phase, epoch, writer, slot, lease_id, detail)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
                &[&from_s, &to_s, &epoch_i, &writer, &slot, &lease, &detail],
            )
            .await?;
            tx.execute(
                "UPDATE ha.status SET generated_at = $1, epoch = $2, phase = $3, active_node = $4
                 WHERE id = 1",
                &[&now, &epoch_i, &to_s, &writer],
            )
            .await?;
            tx.commit().await?;
            Ok(())
        })
    }

    fn write_probe_samples(&self, samples: &[ProbeSample]) -> Result<()> {
        for sample in samples {
            if let Some(detail) = &sample.detail {
                refuse_private_key_text(detail)?;
            }
        }
        let samples = samples.to_vec();
        self.pool.block_on(async move {
            let mut client = self.pool.lock_client().await;
            let tx = client.transaction().await?;
            for sample in &samples {
                let node = sample.node.as_str();
                let epoch = sample.epoch.map(|e| e.0 as i64);
                let slot = sample.slot.map(|s| s.as_str().to_string());
                let latency = i32::try_from(sample.latency_ms).unwrap_or(i32::MAX);
                tx.execute(
                    "INSERT INTO ha.probe_samples
                     (observer, node, service, path, observed_at, ok, latency_ms, epoch, slot, detail)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                    &[
                        &sample.observer,
                        &node,
                        &sample.service,
                        &sample.path,
                        &sample.observed_at,
                        &sample.ok,
                        &latency,
                        &epoch,
                        &slot,
                        &sample.detail,
                    ],
                )
                .await?;
            }
            tx.commit().await?;
            Ok(())
        })
    }

    fn status_snapshot(&self) -> Result<HaStatusSnapshot> {
        self.pool.block_on(async {
            let client = self.pool.lock_client().await;
            let row = client
                .query_opt(
                    "SELECT generated_at, active_node, epoch, phase, services
                     FROM ha.status WHERE id = 1",
                    &[],
                )
                .await?;
            let Some(row) = row else {
                return Err(StoreError::NotFound("ha.status".to_string()));
            };
            let generated_at: i64 = row.get(0);
            let active: String = row.get(1);
            let epoch: i64 = row.get(2);
            let phase: String = row.get(3);
            let services_json: serde_json::Value = row.get(4);
            let mut services: Vec<ServiceHaStatus> =
                serde_json::from_value(services_json).unwrap_or_default();
            let stale = PgPool::now_unix().saturating_sub(generated_at) > STALE_AFTER_SECS;
            for svc in &mut services {
                svc.stale = stale;
            }
            Ok(HaStatusSnapshot {
                generated_at,
                active_node: active.parse()?,
                epoch: Epoch(epoch as u64),
                phase: phase.parse()?,
                services,
            })
        })
    }
}

async fn require_writer(tx: &Transaction<'_>, node: &str, epoch: i64) -> Result<()> {
    tx.execute("SELECT ha.require_writer($1, $2)", &[&node, &epoch])
        .await
        .map_err(map_fence_err)?;
    Ok(())
}
