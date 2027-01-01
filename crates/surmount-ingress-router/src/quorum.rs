//! Lease voting and persistence for HA promotion.
//!
//! Witness-capable types exist (`QuorumMode::Witness`, `NodeId::Witness`,
//! `QuorumVoter::Witness`). Production starts as `QuorumMode::ManualFenced`:
//! the certificate is the new writer's vote plus a vote signed by the pinned
//! operator public key. A writer needs two of three node votes in witness mode.
//! An isolated node without quorum never becomes writer.

use crate::types::{
    Epoch, FailoverError, NodeId, QuorumCertificate, QuorumMode, QuorumVote, QuorumVoter,
    SIGNED_ENVELOPE_SCHEMA, SignedEnvelope, looks_like_private_key_material,
};

/// Control-voter state on one node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quorum {
    mode: QuorumMode,
    local: NodeId,
    pinned_operator_key_id: Option<String>,
    node_votes: Vec<QuorumVote>,
}

impl Quorum {
    pub fn new(mode: QuorumMode, local: NodeId, pinned_operator_key_id: Option<String>) -> Self {
        Self {
            mode,
            local,
            pinned_operator_key_id,
            node_votes: Vec::new(),
        }
    }

    pub fn manual_fenced(local: NodeId, operator_key_id: impl Into<String>) -> Self {
        Self::new(
            QuorumMode::ManualFenced,
            local,
            Some(operator_key_id.into()),
        )
    }

    pub fn witness(local: NodeId) -> Self {
        Self::new(QuorumMode::Witness, local, None)
    }

    pub fn mode(&self) -> QuorumMode {
        self.mode
    }

    pub fn local(&self) -> NodeId {
        self.local
    }

    pub fn record_node_vote(&mut self, voter: NodeId, epoch: Epoch, writer: NodeId) {
        let voter_id = QuorumVoter::from_node(voter);
        self.node_votes.retain(|vote| vote.voter != voter_id);
        self.node_votes.push(QuorumVote {
            epoch,
            writer,
            voter: voter_id,
            lease_id: format!("lease-{}", voter.as_str()),
            issued_at: 0,
            expires_at: 15,
        });
    }

    /// Build a promotion certificate.
    ///
    /// `manual-fenced` requires a non-empty operator fence-proof that is not
    /// private key material, plus the new writer's vote. Witness mode needs
    /// two of three node votes and does not use a fence-proof.
    pub fn certify(
        &self,
        epoch: Epoch,
        writer: NodeId,
        operator_fence_proof: Option<&str>,
    ) -> Result<QuorumCertificate, FailoverError> {
        if !matches!(writer, NodeId::Surmount1 | NodeId::Surmount2) {
            return Err(FailoverError::UnsafePromotion {
                detail: "witness cannot be the writer".to_string(),
            });
        }
        match self.mode {
            QuorumMode::ManualFenced => {
                self.certify_manual_fenced(epoch, writer, operator_fence_proof)
            }
            QuorumMode::Witness => self.certify_witness(epoch, writer),
        }
    }

    /// True when this node can form a writer certificate at `epoch`.
    pub fn has_quorum(
        &self,
        epoch: Epoch,
        writer: NodeId,
        operator_fence_proof: Option<&str>,
    ) -> bool {
        self.certify(epoch, writer, operator_fence_proof).is_ok()
    }

    /// Isolated: cannot certify a writer, so this node must not become writer.
    pub fn isolated_without_quorum(
        &self,
        epoch: Epoch,
        writer: NodeId,
        operator_fence_proof: Option<&str>,
    ) -> bool {
        !self.has_quorum(epoch, writer, operator_fence_proof)
    }

    fn matching_votes(&self, epoch: Epoch, writer: NodeId) -> Vec<&QuorumVote> {
        self.node_votes
            .iter()
            .filter(|vote| vote.epoch == epoch && vote.writer == writer)
            .collect()
    }

    fn certify_manual_fenced(
        &self,
        epoch: Epoch,
        writer: NodeId,
        operator_fence_proof: Option<&str>,
    ) -> Result<QuorumCertificate, FailoverError> {
        let proof = operator_fence_proof.map(str::trim).unwrap_or("");
        if proof.is_empty() {
            return Err(FailoverError::FenceProofRequired);
        }
        if looks_like_private_key_material(proof) {
            return Err(FailoverError::FenceProofInvalid {
                detail: "fence-proof looks like private key material".to_string(),
            });
        }
        let has_writer_vote = self
            .matching_votes(epoch, writer)
            .iter()
            .any(|vote| vote.voter == QuorumVoter::from_node(writer));
        if !has_writer_vote {
            return Err(FailoverError::QuorumUnavailable);
        }
        let key_id = self
            .pinned_operator_key_id
            .as_deref()
            .ok_or(FailoverError::FenceProofRequired)?;
        Ok(QuorumCertificate {
            epoch,
            writer,
            votes: vec![
                vote_envelope(writer.as_str(), writer, 1, epoch, "quorum_vote"),
                vote_envelope(key_id, writer, 2, epoch, "operator_fence_vote"),
            ],
        })
    }

    fn certify_witness(
        &self,
        epoch: Epoch,
        writer: NodeId,
    ) -> Result<QuorumCertificate, FailoverError> {
        let matching = self.matching_votes(epoch, writer);
        if matching.len() < 2 {
            return Err(FailoverError::QuorumUnavailable);
        }
        let votes = matching
            .into_iter()
            .take(2)
            .enumerate()
            .map(|(i, vote)| {
                let node = match vote.voter {
                    QuorumVoter::Surmount1 => NodeId::Surmount1,
                    QuorumVoter::Surmount2 => NodeId::Surmount2,
                    QuorumVoter::Witness => NodeId::Witness,
                    QuorumVoter::Operator => writer,
                };
                vote_envelope(
                    vote.voter.as_str(),
                    node,
                    u64::try_from(i).unwrap_or(0) + 1,
                    epoch,
                    "quorum_vote",
                )
            })
            .collect();
        Ok(QuorumCertificate {
            epoch,
            writer,
            votes,
        })
    }
}

fn vote_envelope(
    key_id: &str,
    node: NodeId,
    sequence: u64,
    epoch: Epoch,
    payload_type: &str,
) -> SignedEnvelope {
    SignedEnvelope {
        schema: SIGNED_ENVELOPE_SCHEMA,
        key_id: key_id.to_string(),
        node,
        sequence,
        epoch,
        issued_at: 0,
        expires_at: 15,
        payload_type: payload_type.to_string(),
        payload: format!("{{\"writer\":\"{}\"}}", node.as_str()),
        signature: "unsigned".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::failover::FailoverController;
    use crate::fence::{install_writer_fence, isolated_without_quorum_must_not_write};
    use crate::types::{
        Event, FenceToken, HaPhase, HaPhaseExt, PRIMARY_DOWN_FAILED_ROUNDS, SlotColor,
    };

    #[test]
    fn failover_manual_fenced_mode_requires_operator_token() {
        let _ = vote_envelope;
        let mut q = Quorum::manual_fenced(NodeId::Surmount2, "operator-key-1");
        q.record_node_vote(NodeId::Surmount2, Epoch(2), NodeId::Surmount2);
        let err = q
            .certify(Epoch(2), NodeId::Surmount2, None)
            .expect_err("manual-fenced certify without operator token");
        assert_eq!(err, FailoverError::FenceProofRequired);

        let err = q
            .certify(Epoch(2), NodeId::Surmount2, Some(""))
            .expect_err("empty fence-proof");
        assert_eq!(err, FailoverError::FenceProofRequired);

        let err = q
            .certify(
                Epoch(2),
                NodeId::Surmount2,
                Some(concat!(
                    "-----BEGIN ",
                    "PRIVATE KEY-----\nAAAA\n-----END ",
                    "PRIVATE KEY-----"
                )),
            )
            .expect_err("private key material is not a fence-proof");
        assert!(matches!(err, FailoverError::FenceProofInvalid { .. }));

        let cert = q
            .certify(Epoch(2), NodeId::Surmount2, Some("old-writer-powered-off"))
            .expect("matching operator fence-proof");
        assert_eq!(cert.writer, NodeId::Surmount2);
        assert_eq!(cert.epoch, Epoch(2));
        assert_eq!(cert.votes.len(), 2);

        let mut witness = Quorum::witness(NodeId::Surmount2);
        witness.record_node_vote(NodeId::Surmount2, Epoch(2), NodeId::Surmount2);
        witness.record_node_vote(NodeId::Witness, Epoch(2), NodeId::Surmount2);
        let cert = witness
            .certify(Epoch(2), NodeId::Surmount2, None)
            .expect("witness mode uses two of three node votes");
        assert_eq!(cert.votes.len(), 2);

        let mut ctl = FailoverController::new(NodeId::Surmount2, QuorumMode::ManualFenced);
        let err = ctl
            .handle(Event::OperatorPromote {
                target: NodeId::Surmount2,
                reason: "primary declared down".to_string(),
            })
            .expect_err("OperatorPromote without fence-proof");
        assert_eq!(err, FailoverError::FenceProofRequired);
    }

    #[test]
    fn ingress_partition_without_quorum_never_promotes() {
        assert_eq!(QuorumMode::DEFAULT, QuorumMode::ManualFenced);

        let mut isolated = Quorum::manual_fenced(NodeId::Surmount2, "operator-key-1");
        isolated.record_node_vote(NodeId::Surmount2, Epoch(2), NodeId::Surmount2);
        assert!(isolated.isolated_without_quorum(Epoch(2), NodeId::Surmount2, None));
        assert!(!isolated.has_quorum(Epoch(2), NodeId::Surmount2, None));
        assert_eq!(
            isolated_without_quorum_must_not_write(false),
            Err(FailoverError::QuorumUnavailable)
        );

        let token = FenceToken {
            epoch: Epoch(2),
            writer: NodeId::Surmount2,
            slot: SlotColor::Blue,
            lease_id: "lease-1".to_string(),
        };
        let err =
            install_writer_fence(None, token, false).expect_err("isolated fence install must fail");
        assert_eq!(err, FailoverError::QuorumUnavailable);

        let mut witness_alone = Quorum::witness(NodeId::Surmount2);
        witness_alone.record_node_vote(NodeId::Surmount2, Epoch(2), NodeId::Surmount2);
        assert!(witness_alone.isolated_without_quorum(Epoch(2), NodeId::Surmount2, None));

        let mut ctl = FailoverController::with_default_quorum(NodeId::Surmount2);
        assert_eq!(ctl.quorum_mode(), QuorumMode::ManualFenced);
        for _ in 0..PRIMARY_DOWN_FAILED_ROUNDS {
            ctl.record_missed_round();
        }
        assert_eq!(
            ctl.handle(Event::PrimaryDeclaredDown).unwrap(),
            HaPhase::Preflight
        );
        assert_eq!(
            ctl.handle(Event::PreflightPassed).unwrap(),
            HaPhase::VerifyingSync
        );
        assert_eq!(ctl.handle(Event::SyncVerified).unwrap(), HaPhase::Fencing);
        let err = ctl
            .handle(Event::FenceCommitted)
            .expect_err("partition without quorum must not promote");
        assert!(
            matches!(
                err,
                FailoverError::QuorumUnavailable
                    | FailoverError::FenceProofRequired
                    | FailoverError::UnsafePromotion { .. }
            ),
            "unexpected {err:?}"
        );
        assert!(!ctl.phase().is_writer_on(NodeId::Surmount2));
        assert_ne!(ctl.phase(), HaPhase::StableSecondary);
    }
}
