//! Monotonic epoch fencing for the ingress writer.
//!
//! Spec 5.6: persist epoch+1, fence the old writer, then switch. Types come
//! from `types.rs` (Frozen APIs). A lower epoch must not write. An isolated
//! node without quorum never becomes writer.

use crate::types::{Epoch, FailoverError, FenceToken, NodeId};

/// Installed exclusive fence. Only `token.writer` at `token.epoch` may write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fence {
    token: FenceToken,
}

impl Fence {
    pub fn token(&self) -> &FenceToken {
        &self.token
    }

    /// True when this node holds the exclusive writer fence at `epoch`.
    pub fn writer_allowed(&self, node: NodeId, epoch: Epoch) -> bool {
        self.token.writer == node && self.token.epoch == epoch
    }

    /// Isolated / no-quorum nodes never write, even if a token names them.
    pub fn writer_allowed_with_quorum(&self, node: NodeId, epoch: Epoch, has_quorum: bool) -> bool {
        has_quorum && self.writer_allowed(node, epoch)
    }
}

/// Isolated node without quorum never becomes writer.
pub fn isolated_without_quorum_must_not_write(has_quorum: bool) -> Result<(), FailoverError> {
    if has_quorum {
        Ok(())
    } else {
        Err(FailoverError::QuorumUnavailable)
    }
}

/// Persist `next` as the exclusive fence. Next epoch must be current+1.
pub fn install_fence(
    current: Option<&FenceToken>,
    next: FenceToken,
) -> Result<Fence, FailoverError> {
    if !matches!(next.writer, NodeId::Surmount1 | NodeId::Surmount2) {
        return Err(FailoverError::UnsafePromotion {
            detail: "witness cannot hold the writer fence".to_string(),
        });
    }
    if let Some(cur) = current {
        let expected = Epoch(cur.epoch.0.saturating_add(1));
        if next.epoch != expected {
            return Err(FailoverError::StaleEpoch {
                current: cur.epoch.0,
                attempted: next.epoch.0,
            });
        }
    }
    Ok(Fence { token: next })
}

/// Install a writer fence only when quorum exists. Isolated nodes stay out.
pub fn install_writer_fence(
    current: Option<&FenceToken>,
    next: FenceToken,
    has_quorum: bool,
) -> Result<Fence, FailoverError> {
    isolated_without_quorum_must_not_write(has_quorum)?;
    install_fence(current, next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::SlotColor;

    #[test]
    fn ingress_partition_without_quorum_never_promotes() {
        let token = FenceToken {
            epoch: Epoch(2),
            writer: NodeId::Surmount2,
            slot: SlotColor::Blue,
            lease_id: "lease-1".to_string(),
        };
        let err = install_writer_fence(None, token.clone(), false)
            .expect_err("isolated node without quorum must not install a writer fence");
        assert_eq!(err, FailoverError::QuorumUnavailable);
        assert_eq!(
            isolated_without_quorum_must_not_write(false),
            Err(FailoverError::QuorumUnavailable)
        );
        let fence = install_writer_fence(None, token, true).expect("quorum may install");
        assert!(!fence.writer_allowed_with_quorum(NodeId::Surmount2, Epoch(2), false));
        assert!(fence.writer_allowed_with_quorum(NodeId::Surmount2, Epoch(2), true));
        assert!(!fence.writer_allowed(NodeId::Surmount1, Epoch(2)));
    }
}
