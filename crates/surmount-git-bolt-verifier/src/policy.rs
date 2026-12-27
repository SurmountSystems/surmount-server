use crate::protocol::{GIT_BOLT_PIN, VerifyRequest, ZERO_OID};
use git_bolt::chain::Stamp;

/// git-bolt stamp coverage (`git_bolt::chain::Stamp`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoltStamp {
    None,
    Copied,
    Partial,
    Verified,
}

impl From<Stamp> for BoltStamp {
    fn from(stamp: Stamp) -> Self {
        match stamp {
            Stamp::None => Self::None,
            Stamp::Copied => Self::Copied,
            Stamp::Partial => Self::Partial,
            Stamp::Verified => Self::Verified,
        }
    }
}

impl BoltStamp {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Copied => "copied",
            Self::Partial => "partial",
            Self::Verified => "verified",
        }
    }

    pub fn is_complete(self) -> bool {
        matches!(self, Self::Verified)
    }
}

/// Strict mode: every newly introduced commit must carry a complete valid stamp.
pub fn bolt_strict_allows(stamp: BoltStamp) -> bool {
    stamp.is_complete()
}

pub fn is_tag_ref(ref_name: &str) -> bool {
    ref_name.starts_with("refs/tags/")
}

/// Tag create (old OID zero) is allowed. Tag moves and retargets are rejected.
pub fn bolt_tag_move_rejected(ref_name: &str, old_oid: &str, new_oid: &str) -> bool {
    if !is_tag_ref(ref_name) {
        return false;
    }
    if old_oid.eq_ignore_ascii_case(ZERO_OID) {
        return false;
    }
    !old_oid.eq_ignore_ascii_case(new_oid)
}

pub fn bolt_pin_matches(actual_pin: &str, expected_pin: &str) -> bool {
    actual_pin == expected_pin && expected_pin == GIT_BOLT_PIN
}

#[derive(Debug, Clone)]
pub struct UpstreamVector {
    pub name: &'static str,
    pub ref_name: &'static str,
    pub old_oid: &'static str,
    pub new_oid: &'static str,
    pub stamp: BoltStamp,
    pub pin: &'static str,
    pub expect_ok: bool,
}

pub fn bolt_policy_vectors() -> &'static [UpstreamVector] {
    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const PIN: &str = GIT_BOLT_PIN;
    &[
        UpstreamVector {
            name: "branch-ff-complete-stamp",
            ref_name: "refs/heads/main",
            old_oid: A,
            new_oid: B,
            stamp: BoltStamp::Verified,
            pin: PIN,
            expect_ok: true,
        },
        UpstreamVector {
            name: "branch-copied-stamp",
            ref_name: "refs/heads/main",
            old_oid: A,
            new_oid: B,
            stamp: BoltStamp::Copied,
            pin: PIN,
            expect_ok: false,
        },
        UpstreamVector {
            name: "branch-partial-stamp",
            ref_name: "refs/heads/main",
            old_oid: A,
            new_oid: B,
            stamp: BoltStamp::Partial,
            pin: PIN,
            expect_ok: false,
        },
        UpstreamVector {
            name: "branch-no-stamp",
            ref_name: "refs/heads/main",
            old_oid: A,
            new_oid: B,
            stamp: BoltStamp::None,
            pin: PIN,
            expect_ok: false,
        },
        UpstreamVector {
            name: "tag-create",
            ref_name: "refs/tags/v1.0.0",
            old_oid: ZERO_OID,
            new_oid: A,
            stamp: BoltStamp::Verified,
            pin: PIN,
            expect_ok: true,
        },
        UpstreamVector {
            name: "tag-move",
            ref_name: "refs/tags/v1.0.0",
            old_oid: A,
            new_oid: B,
            stamp: BoltStamp::Verified,
            pin: PIN,
            expect_ok: false,
        },
        UpstreamVector {
            name: "pin-mismatch",
            ref_name: "refs/heads/main",
            old_oid: A,
            new_oid: B,
            stamp: BoltStamp::Verified,
            pin: "deadbeefdeadbeefdeadbeefdeadbeefdeadbeef",
            expect_ok: false,
        },
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnforceError {
    TagMove,
    PinMismatch,
}

/// Pin and tag-move gate. Stamp coverage comes from the git-bolt walk, not
/// from `SURMOUNT_GIT_BOLT_STAMP` (that env must not default to Verified).
pub fn enforce_request(req: &VerifyRequest, pin: &str) -> Result<(), EnforceError> {
    if bolt_tag_move_rejected(&req.ref_name, &req.old_oid, &req.new_oid) {
        return Err(EnforceError::TagMove);
    }
    if !bolt_pin_matches(pin, GIT_BOLT_PIN) {
        return Err(EnforceError::PinMismatch);
    }
    Ok(())
}

pub fn evaluate_update(
    ref_name: &str,
    old_oid: &str,
    new_oid: &str,
    stamp: BoltStamp,
    pin: &str,
) -> bool {
    if !bolt_strict_allows(stamp) {
        return false;
    }
    if bolt_tag_move_rejected(ref_name, old_oid, new_oid) {
        return false;
    }
    if !bolt_pin_matches(pin, GIT_BOLT_PIN) {
        return false;
    }
    true
}

pub fn evaluate_vector(v: &UpstreamVector) -> bool {
    evaluate_update(v.ref_name, v.old_oid, v.new_oid, v.stamp, v.pin)
}
