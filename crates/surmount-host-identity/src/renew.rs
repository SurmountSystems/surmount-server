//! Automatic reissue when remaining leaf lifetime is below the renew window.

use std::time::{Duration, SystemTime};

use crate::acme_issue::{InstantAcmeDns01Issuer, IssuedCert, issue_host_tls_dns01};
use crate::dns01::Dns01TxtPublisher;
use crate::error::IdentityError;
use crate::types::DEFAULT_RENEW_DAYS_BEFORE_EXPIRY;

/// True when remaining lifetime is strictly below `days_before` days.
///
/// HA callers pass [`DEFAULT_RENEW_DAYS_BEFORE_EXPIRY`] (30). Already-expired
/// `not_after` always needs renew. Injected `now` is the clock.
pub fn needs_renew(now: SystemTime, not_after: SystemTime, days_before: u64) -> bool {
    let window_days = if days_before == 0 {
        DEFAULT_RENEW_DAYS_BEFORE_EXPIRY
    } else {
        days_before
    };
    let window = Duration::from_secs(window_days.saturating_mul(86_400));
    match not_after.duration_since(now) {
        Ok(remaining) => remaining < window,
        Err(_) => true,
    }
}

/// Calls [`issue_host_tls_dns01`] when [`needs_renew`] is true. `None` means not due.
pub fn renew_if_due(
    now: SystemTime,
    not_after: SystemTime,
    days_before: u64,
    issuer: &InstantAcmeDns01Issuer,
    names: &[String],
    publisher: &mut dyn Dns01TxtPublisher,
) -> Result<Option<IssuedCert>, IdentityError> {
    let days = if days_before == 0 {
        DEFAULT_RENEW_DAYS_BEFORE_EXPIRY
    } else {
        days_before
    };
    if !needs_renew(now, not_after, days) {
        return Ok(None);
    }
    Ok(Some(issue_host_tls_dns01(issuer, names, publisher)?))
}
