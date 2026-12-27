//! `ha.cluster_epoch` write fencing used by dest tests and later by surmount-store.

use crate::error::Result;
use crate::postgres_bin::PostgresBin;
use crate::postgres_ctl::PgNode;
use crate::replication;

pub fn current(bin: &PostgresBin, node: &PgNode) -> Result<u64> {
    replication::read_cluster_epoch(bin, node)
}

pub fn bump(bin: &PostgresBin, node: &PgNode) -> Result<u64> {
    replication::bump_cluster_epoch(bin, node)
}

pub fn write_kv(bin: &PostgresBin, node: &PgNode, epoch: u64, k: &str, v: &str) -> Result<()> {
    replication::write_with_epoch(bin, node, epoch, k, v)
}
