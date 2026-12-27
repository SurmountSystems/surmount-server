//! Failover state machine (spec 5.6).
//!
//! Frozen API (spec 9.2): `FailoverController::handle(Event) -> Result<HaPhase, FailoverError>`.
//! `Event` and `FailoverError` are owned by `types.rs`. Required order: preflight,
//! state-sync, monotonic fence, atomic switch, 60s drain, reverse-sync failback.
//!
//! Three consecutive missed probe rounds are a real incrementing counter.
//! Fail over to surmount-2 only after that threshold. Failback to surmount-1
//! waits for reverse-sync complete, not drain-only. An isolated node without
//! quorum never becomes writer.

use crate::fence::{Fence, install_writer_fence};
use crate::quorum::Quorum;
use crate::types::{
    Epoch, Event, FailoverError, FenceToken, HaPhase, HaPhaseExt, NodeId,
    PRIMARY_DOWN_FAILED_ROUNDS, QuorumMode, SlotColor,
};

/// Ingress failover controller. Does not promote without fence and sync.
pub struct FailoverController {
    phase: HaPhase,
    local: NodeId,
    epoch: Epoch,
    lease_valid: bool,
    preflight_ok: bool,
    sync_verified: bool,
    fence: Option<Fence>,
    quorum: Quorum,
    operator_fence_proof: Option<String>,
    previous_stable: HaPhase,
    failback: bool,
    consecutive_missed_rounds: u32,
    reverse_sync_complete: bool,
}

impl FailoverController {
    pub fn new(local: NodeId, mode: QuorumMode) -> Self {
        let quorum = match mode {
            QuorumMode::ManualFenced => Quorum::manual_fenced(local, "operator-key-1"),
            QuorumMode::Witness => Quorum::witness(local),
        };
        Self {
            phase: HaPhase::StablePrimary,
            local,
            epoch: Epoch(1),
            lease_valid: true,
            preflight_ok: false,
            sync_verified: false,
            fence: None,
            quorum,
            operator_fence_proof: None,
            previous_stable: HaPhase::StablePrimary,
            failback: false,
            consecutive_missed_rounds: 0,
            reverse_sync_complete: false,
        }
    }

    /// Production default is `manual-fenced` until a witness host is named.
    pub fn with_default_quorum(local: NodeId) -> Self {
        Self::new(local, QuorumMode::DEFAULT)
    }

    pub fn phase(&self) -> HaPhase {
        self.phase
    }

    pub fn epoch(&self) -> Epoch {
        self.epoch
    }

    pub fn quorum_mode(&self) -> QuorumMode {
        self.quorum.mode()
    }

    pub fn consecutive_missed_rounds(&self) -> u32 {
        self.consecutive_missed_rounds
    }

    /// Spec 5.6: three consecutive failed probe rounds on both paths.
    pub fn primary_is_down(&self) -> bool {
        self.consecutive_missed_rounds >= PRIMARY_DOWN_FAILED_ROUNDS
    }

    pub fn reverse_sync_is_complete(&self) -> bool {
        self.reverse_sync_complete
    }

    /// Increment the consecutive missed-round counter. Failover still goes
    /// through `handle(Event::PrimaryDeclaredDown)` only when the counter
    /// has reached the threshold.
    pub fn record_missed_round(&mut self) -> u32 {
        self.consecutive_missed_rounds = self.consecutive_missed_rounds.saturating_add(1);
        self.consecutive_missed_rounds
    }

    /// A successful probe round resets the consecutive miss counter.
    pub fn record_successful_round(&mut self) {
        self.consecutive_missed_rounds = 0;
    }

    pub fn set_lease_valid(&mut self, valid: bool) {
        self.lease_valid = valid;
    }

    /// Host-local fence-proof text for `manual-fenced` `OperatorPromote`.
    pub fn set_operator_fence_proof(&mut self, proof: String) {
        self.operator_fence_proof = Some(proof);
    }

    fn quorum_ok_at(&mut self, epoch: Epoch, writer: NodeId) -> bool {
        self.quorum.record_node_vote(self.local, epoch, writer);
        self.quorum
            .has_quorum(epoch, writer, self.operator_fence_proof.as_deref())
    }

    /// Frozen API. Required order: preflight, state-sync, monotonic fence,
    /// atomic switch. Safety failures before fencing return to the previous
    /// stable phase when the lease is valid, otherwise Fenced. After fencing
    /// they Blocked.
    pub fn handle(&mut self, event: Event) -> Result<HaPhase, FailoverError> {
        match event {
            Event::OperatorPromote { target, reason } => {
                self.handle_operator_promote(target, reason)
            }
            Event::SafetyCheckFailed { detail: _ } => Ok(self.apply_safety_failure()),
            event => self.handle_ordered(event),
        }
    }

    fn handle_operator_promote(
        &mut self,
        target: NodeId,
        reason: String,
    ) -> Result<HaPhase, FailoverError> {
        if self.quorum.mode() == QuorumMode::ManualFenced {
            match self.operator_fence_proof.as_deref().map(str::trim) {
                None | Some("") => return Err(FailoverError::FenceProofRequired),
                Some(_) => {}
            }
        }
        if !matches!(target, NodeId::Surmount1 | NodeId::Surmount2) {
            return Err(FailoverError::UnsafePromotion {
                detail: "witness cannot be the writer".to_string(),
            });
        }
        if self.phase == HaPhase::Blocked {
            return Err(FailoverError::InvalidTransition {
                from: HaPhase::Blocked,
                event: Event::OperatorPromote { target, reason },
            });
        }
        if self.quorum.mode() == QuorumMode::ManualFenced {
            let next_epoch = Epoch(self.epoch.0.saturating_add(1));
            self.quorum.record_node_vote(self.local, next_epoch, target);
            self.quorum
                .certify(next_epoch, target, self.operator_fence_proof.as_deref())?;
        }
        let _ = reason;
        self.enter_preflight();
        self.phase = HaPhase::Preflight;
        Ok(self.phase)
    }

    fn apply_safety_failure(&mut self) -> HaPhase {
        let after_fence = self.fence.is_some()
            || matches!(
                self.phase,
                HaPhase::Switching | HaPhase::Draining | HaPhase::Blocked
            );
        self.phase = if after_fence {
            HaPhase::Blocked
        } else if self.lease_valid {
            self.previous_stable
        } else {
            HaPhase::Fenced
        };
        self.phase
    }

    fn enter_preflight(&mut self) {
        if matches!(
            self.phase,
            HaPhase::StablePrimary | HaPhase::StableSecondary
        ) {
            self.previous_stable = self.phase;
        }
        self.preflight_ok = false;
        self.sync_verified = false;
    }

    fn next_token(&self) -> FenceToken {
        FenceToken {
            epoch: Epoch(self.epoch.0.saturating_add(1)),
            writer: self.local,
            slot: SlotColor::Blue,
            lease_id: "lease-1".to_string(),
        }
    }

    fn handle_ordered(&mut self, event: Event) -> Result<HaPhase, FailoverError> {
        if self.phase == HaPhase::Blocked {
            return Err(FailoverError::InvalidTransition {
                from: HaPhase::Blocked,
                event,
            });
        }

        let next = match (self.phase, &event) {
            (HaPhase::StablePrimary, Event::PrimaryDeclaredDown)
            | (HaPhase::StableSecondary, Event::PrimaryDeclaredDown)
            | (HaPhase::Fenced, Event::PrimaryDeclaredDown) => {
                if !self.primary_is_down() {
                    return Err(FailoverError::UnsafePromotion {
                        detail: format!(
                            "primary down requires {PRIMARY_DOWN_FAILED_ROUNDS} consecutive missed rounds (have {})",
                            self.consecutive_missed_rounds
                        ),
                    });
                }
                self.enter_preflight();
                HaPhase::Preflight
            }
            (HaPhase::StablePrimary, Event::LocalBlueGreenDeploy)
            | (HaPhase::StableSecondary, Event::LocalBlueGreenDeploy) => self.phase,
            (HaPhase::Preflight, Event::PreflightPassed) => {
                self.preflight_ok = true;
                HaPhase::VerifyingSync
            }
            (HaPhase::Preflight, Event::SwitchCommitted)
            | (HaPhase::VerifyingSync, Event::SwitchCommitted)
            | (HaPhase::Fencing, Event::SwitchCommitted) => {
                return Err(FailoverError::UnsafePromotion {
                    detail: "switch requires committed fence and verified sync".to_string(),
                });
            }
            (HaPhase::Preflight, Event::FenceCommitted)
            | (HaPhase::VerifyingSync, Event::FenceCommitted) => {
                return Err(FailoverError::UnsafePromotion {
                    detail: "fence requires verified sync".to_string(),
                });
            }
            (HaPhase::VerifyingSync, Event::SyncVerified) => {
                self.sync_verified = true;
                HaPhase::Fencing
            }
            (HaPhase::Fencing, Event::FenceCommitted) => {
                if !self.preflight_ok || !self.sync_verified {
                    return Err(FailoverError::UnsafePromotion {
                        detail: "fence requires verified sync".to_string(),
                    });
                }
                let token = self.next_token();
                let has_quorum = self.quorum_ok_at(token.epoch, token.writer);
                let current = self.fence.as_ref().map(|fence| fence.token().clone());
                let installed = install_writer_fence(current.as_ref(), token, has_quorum)?;
                self.epoch = installed.token().epoch;
                self.fence = Some(installed);
                HaPhase::Switching
            }
            (HaPhase::Switching, Event::SwitchCommitted) => {
                let has_quorum = self.quorum_ok_at(self.epoch, self.local);
                let allowed = self.fence.as_ref().is_some_and(|fence| {
                    fence.writer_allowed_with_quorum(self.local, self.epoch, has_quorum)
                });
                if !allowed || !self.sync_verified {
                    return Err(FailoverError::UnsafePromotion {
                        detail: "switch requires exclusive fence, quorum, and verified sync"
                            .to_string(),
                    });
                }
                HaPhase::Draining
            }
            (HaPhase::Draining, Event::DrainComplete) => {
                if self.failback {
                    if !self.reverse_sync_complete {
                        return Err(FailoverError::UnsafePromotion {
                            detail: "failback requires reverse-sync complete, not drain-only"
                                .to_string(),
                        });
                    }
                    self.failback = false;
                    self.previous_stable = HaPhase::StablePrimary;
                    HaPhase::StablePrimary
                } else {
                    self.previous_stable = HaPhase::StableSecondary;
                    HaPhase::StableSecondary
                }
            }
            (HaPhase::StableSecondary, Event::PrimaryHealthyForFailback) => HaPhase::ReverseSync,
            (HaPhase::ReverseSync, Event::DrainComplete)
            | (HaPhase::Failback, Event::DrainComplete) => {
                return Err(FailoverError::UnsafePromotion {
                    detail: "failback requires reverse-sync complete, not drain-only".to_string(),
                });
            }
            (HaPhase::ReverseSync, Event::ReverseSyncComplete) => {
                self.reverse_sync_complete = true;
                HaPhase::Failback
            }
            (HaPhase::Failback, Event::FailbackComplete) => {
                if !self.reverse_sync_complete {
                    return Err(FailoverError::UnsafePromotion {
                        detail: "failback requires reverse-sync complete, not drain-only"
                            .to_string(),
                    });
                }
                self.failback = true;
                self.enter_preflight();
                HaPhase::Preflight
            }
            (from, _) => {
                return Err(FailoverError::InvalidTransition { from, event });
            }
        };
        self.phase = next;
        Ok(self.phase)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next_fence_token() -> FenceToken {
        FenceToken {
            epoch: Epoch(2),
            writer: NodeId::Surmount2,
            slot: SlotColor::Blue,
            lease_id: "lease-1".to_string(),
        }
    }

    fn arm_primary_down(ctl: &mut FailoverController) {
        ctl.set_operator_fence_proof("old-writer-powered-off".into());
        for _ in 0..PRIMARY_DOWN_FAILED_ROUNDS {
            ctl.record_missed_round();
        }
    }

    fn drive_through_sync(ctl: &mut FailoverController) {
        arm_primary_down(ctl);
        assert_eq!(
            ctl.handle(Event::PrimaryDeclaredDown).unwrap(),
            HaPhase::Preflight
        );
        assert_eq!(
            ctl.handle(Event::PreflightPassed).unwrap(),
            HaPhase::VerifyingSync
        );
        assert_eq!(ctl.handle(Event::SyncVerified).unwrap(), HaPhase::Fencing);
    }

    fn drive_to_stable_secondary(ctl: &mut FailoverController) {
        drive_through_sync(ctl);
        assert_eq!(
            ctl.handle(Event::FenceCommitted).unwrap(),
            HaPhase::Switching
        );
        assert_eq!(
            ctl.handle(Event::SwitchCommitted).unwrap(),
            HaPhase::Draining
        );
        assert_eq!(
            ctl.handle(Event::DrainComplete).unwrap(),
            HaPhase::StableSecondary
        );
    }

    #[test]
    fn failover_requires_fence_and_sync() {
        let mut ctl = FailoverController::new(NodeId::Surmount2, QuorumMode::ManualFenced);
        assert_eq!(ctl.phase(), HaPhase::StablePrimary);
        assert_eq!(ctl.quorum_mode(), QuorumMode::ManualFenced);

        arm_primary_down(&mut ctl);
        assert_eq!(
            ctl.handle(Event::PrimaryDeclaredDown).unwrap(),
            HaPhase::Preflight
        );

        let err = ctl
            .handle(Event::SwitchCommitted)
            .expect_err("switch before fence and sync");
        assert!(
            matches!(
                err,
                FailoverError::UnsafePromotion { .. } | FailoverError::InvalidTransition { .. }
            ),
            "unexpected {err:?}"
        );

        assert_eq!(
            ctl.handle(Event::PreflightPassed).unwrap(),
            HaPhase::VerifyingSync
        );

        let err = ctl
            .handle(Event::FenceCommitted)
            .expect_err("fence before sync");
        assert!(
            matches!(err, FailoverError::UnsafePromotion { .. }),
            "unexpected {err:?}"
        );

        assert_eq!(ctl.handle(Event::SyncVerified).unwrap(), HaPhase::Fencing);

        let err = ctl
            .handle(Event::SwitchCommitted)
            .expect_err("switch before fence");
        assert!(
            matches!(err, FailoverError::UnsafePromotion { .. }),
            "unexpected {err:?}"
        );

        let _ = next_fence_token;
        assert_eq!(
            ctl.handle(Event::FenceCommitted).unwrap(),
            HaPhase::Switching
        );
        assert_eq!(
            ctl.handle(Event::SwitchCommitted).unwrap(),
            HaPhase::Draining
        );
    }

    #[test]
    fn failover_blocked_when_safety_fails() {
        let mut ctl = FailoverController::new(NodeId::Surmount2, QuorumMode::ManualFenced);
        arm_primary_down(&mut ctl);
        assert_eq!(
            ctl.handle(Event::PrimaryDeclaredDown).unwrap(),
            HaPhase::Preflight
        );
        assert_eq!(
            ctl.handle(Event::PreflightPassed).unwrap(),
            HaPhase::VerifyingSync
        );
        assert_eq!(
            ctl.handle(Event::SafetyCheckFailed {
                detail: "preflight disk".to_string()
            })
            .unwrap(),
            HaPhase::StablePrimary
        );

        let mut ctl = FailoverController::new(NodeId::Surmount2, QuorumMode::ManualFenced);
        ctl.set_lease_valid(false);
        arm_primary_down(&mut ctl);
        assert_eq!(
            ctl.handle(Event::PrimaryDeclaredDown).unwrap(),
            HaPhase::Preflight
        );
        assert_eq!(
            ctl.handle(Event::SafetyCheckFailed {
                detail: "lease expired".to_string()
            })
            .unwrap(),
            HaPhase::Fenced
        );

        let mut ctl = FailoverController::new(NodeId::Surmount2, QuorumMode::ManualFenced);
        drive_through_sync(&mut ctl);
        assert_eq!(
            ctl.handle(Event::FenceCommitted).unwrap(),
            HaPhase::Switching
        );
        assert_eq!(
            ctl.handle(Event::SafetyCheckFailed {
                detail: "post-fence health".to_string()
            })
            .unwrap(),
            HaPhase::Blocked
        );
        let err = ctl
            .handle(Event::SwitchCommitted)
            .expect_err("blocked controller must not switch");
        assert!(
            matches!(
                err,
                FailoverError::InvalidTransition {
                    from: HaPhase::Blocked,
                    ..
                } | FailoverError::UnsafePromotion { .. }
            ),
            "unexpected {err:?}"
        );
    }

    #[test]
    fn ingress_fails_over_to_surmount_2_only_when_primary_down() {
        let mut ctl = FailoverController::with_default_quorum(NodeId::Surmount2);
        assert_eq!(ctl.quorum_mode(), QuorumMode::ManualFenced);
        assert_eq!(ctl.quorum_mode(), QuorumMode::DEFAULT);
        ctl.set_operator_fence_proof("old-writer-powered-off".into());

        assert_eq!(ctl.phase(), HaPhase::StablePrimary);
        assert!(ctl.phase().is_writer_on(NodeId::Surmount1));
        assert!(!ctl.phase().is_writer_on(NodeId::Surmount2));
        assert_eq!(ctl.consecutive_missed_rounds(), 0);
        assert!(!ctl.primary_is_down());

        let err = ctl
            .handle(Event::PrimaryDeclaredDown)
            .expect_err("zero missed rounds must not fail over");
        assert!(
            matches!(err, FailoverError::UnsafePromotion { .. }),
            "unexpected {err:?}"
        );
        assert_eq!(ctl.phase(), HaPhase::StablePrimary);
        assert!(ctl.phase().is_writer_on(NodeId::Surmount1));

        assert_eq!(ctl.record_missed_round(), 1);
        assert_eq!(ctl.consecutive_missed_rounds(), 1);
        assert!(!ctl.primary_is_down());
        let err = ctl
            .handle(Event::PrimaryDeclaredDown)
            .expect_err("one missed round must not fail over");
        assert!(matches!(err, FailoverError::UnsafePromotion { .. }));
        assert_eq!(ctl.phase(), HaPhase::StablePrimary);
        assert!(!ctl.phase().is_writer_on(NodeId::Surmount2));

        assert_eq!(ctl.record_missed_round(), 2);
        assert_eq!(ctl.consecutive_missed_rounds(), 2);
        assert!(!ctl.primary_is_down());
        let err = ctl
            .handle(Event::PrimaryDeclaredDown)
            .expect_err("two missed rounds must not fail over");
        assert!(matches!(err, FailoverError::UnsafePromotion { .. }));
        assert_eq!(ctl.phase(), HaPhase::StablePrimary);
        assert!(ctl.phase().is_writer_on(NodeId::Surmount1));

        ctl.record_successful_round();
        assert_eq!(ctl.consecutive_missed_rounds(), 0);
        assert_eq!(ctl.record_missed_round(), 1);
        assert_eq!(ctl.record_missed_round(), 2);
        let err = ctl
            .handle(Event::PrimaryDeclaredDown)
            .expect_err("counter reset must require three new misses");
        assert!(matches!(err, FailoverError::UnsafePromotion { .. }));

        assert_eq!(ctl.record_missed_round(), PRIMARY_DOWN_FAILED_ROUNDS);
        assert_eq!(ctl.consecutive_missed_rounds(), PRIMARY_DOWN_FAILED_ROUNDS);
        assert!(ctl.primary_is_down());
        assert_eq!(
            ctl.handle(Event::PrimaryDeclaredDown).unwrap(),
            HaPhase::Preflight
        );
        assert_eq!(
            ctl.handle(Event::PreflightPassed).unwrap(),
            HaPhase::VerifyingSync
        );
        assert_eq!(ctl.handle(Event::SyncVerified).unwrap(), HaPhase::Fencing);
        assert_eq!(
            ctl.handle(Event::FenceCommitted).unwrap(),
            HaPhase::Switching
        );
        assert_eq!(
            ctl.handle(Event::SwitchCommitted).unwrap(),
            HaPhase::Draining
        );
        assert_eq!(
            ctl.handle(Event::DrainComplete).unwrap(),
            HaPhase::StableSecondary
        );
        assert!(ctl.phase().is_writer_on(NodeId::Surmount2));
        assert!(!ctl.phase().is_writer_on(NodeId::Surmount1));
    }

    #[test]
    fn ingress_failback_waits_for_reverse_sync() {
        let mut ctl = FailoverController::with_default_quorum(NodeId::Surmount2);
        drive_to_stable_secondary(&mut ctl);
        assert_eq!(ctl.phase(), HaPhase::StableSecondary);
        assert!(ctl.phase().is_writer_on(NodeId::Surmount2));
        assert!(!ctl.reverse_sync_is_complete());

        let err = ctl
            .handle(Event::DrainComplete)
            .expect_err("drain-only from stable secondary must not fail back");
        assert!(
            matches!(
                err,
                FailoverError::InvalidTransition { .. } | FailoverError::UnsafePromotion { .. }
            ),
            "unexpected {err:?}"
        );
        assert_eq!(ctl.phase(), HaPhase::StableSecondary);
        assert!(ctl.phase().is_writer_on(NodeId::Surmount2));

        assert_eq!(
            ctl.handle(Event::PrimaryHealthyForFailback).unwrap(),
            HaPhase::ReverseSync
        );
        let err = ctl
            .handle(Event::DrainComplete)
            .expect_err("drain-only during reverse-sync must not fail back");
        assert!(
            matches!(err, FailoverError::UnsafePromotion { .. }),
            "unexpected {err:?}"
        );
        assert_eq!(ctl.phase(), HaPhase::ReverseSync);
        assert!(!ctl.reverse_sync_is_complete());
        assert!(!ctl.phase().is_writer_on(NodeId::Surmount2));
        assert_ne!(ctl.phase(), HaPhase::StablePrimary);

        let err = ctl
            .handle(Event::FailbackComplete)
            .expect_err("failback complete before reverse-sync");
        assert!(
            matches!(
                err,
                FailoverError::InvalidTransition { .. } | FailoverError::UnsafePromotion { .. }
            ),
            "unexpected {err:?}"
        );
        assert_ne!(ctl.phase(), HaPhase::StablePrimary);

        assert_eq!(
            ctl.handle(Event::ReverseSyncComplete).unwrap(),
            HaPhase::Failback
        );
        assert!(ctl.reverse_sync_is_complete());
        let err = ctl
            .handle(Event::DrainComplete)
            .expect_err("drain-only in failback phase must not skip the failback commit");
        assert!(matches!(err, FailoverError::UnsafePromotion { .. }));
        assert_eq!(ctl.phase(), HaPhase::Failback);

        assert_eq!(
            ctl.handle(Event::FailbackComplete).unwrap(),
            HaPhase::Preflight
        );
        assert_eq!(
            ctl.handle(Event::PreflightPassed).unwrap(),
            HaPhase::VerifyingSync
        );
        assert_eq!(ctl.handle(Event::SyncVerified).unwrap(), HaPhase::Fencing);
        assert_eq!(
            ctl.handle(Event::FenceCommitted).unwrap(),
            HaPhase::Switching
        );
        assert_eq!(
            ctl.handle(Event::SwitchCommitted).unwrap(),
            HaPhase::Draining
        );
        assert_eq!(
            ctl.handle(Event::DrainComplete).unwrap(),
            HaPhase::StablePrimary
        );
        assert!(ctl.phase().is_writer_on(NodeId::Surmount1));
        assert!(!ctl.phase().is_writer_on(NodeId::Surmount2));
    }

    #[test]
    fn ingress_partition_without_quorum_never_promotes() {
        let mut ctl = FailoverController::with_default_quorum(NodeId::Surmount2);
        assert_eq!(ctl.quorum_mode(), QuorumMode::ManualFenced);
        for _ in 0..PRIMARY_DOWN_FAILED_ROUNDS {
            ctl.record_missed_round();
        }
        assert!(ctl.primary_is_down());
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
            .expect_err("isolated node without quorum must not take the fence");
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
        let err = ctl
            .handle(Event::SwitchCommitted)
            .expect_err("isolated node without quorum must not switch as writer");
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
