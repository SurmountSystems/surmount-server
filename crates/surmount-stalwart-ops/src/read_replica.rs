//! Read routing for eligible IMAP, JMAP, and search reads. No Enterprise
//! license flag. Authentication, quota, submission, and read-after-write stay
//! on the primary. Replica lag over 5 seconds falls back to the primary.

/// Query class from Heartwood spec 7.2.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QueryClass {
    EligibleRead,
    Auth,
    Quota,
    Submission,
    ReadAfterWrite,
}

/// PostgreSQL target after routing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PgTarget {
    Primary,
    Replica,
}

/// Replica lag ceiling in seconds (Heartwood spec 7.2).
pub const MAX_REPLICA_LAG_SECONDS: u32 = 5;

/// Route one query. Track each client's last write LSN and stay on the
/// primary until the replica has replayed it.
pub fn route_query(
    class: QueryClass,
    client_last_write_lsn: u64,
    replica_replayed_lsn: u64,
    replica_lag_seconds: u32,
) -> PgTarget {
    if replica_lag_seconds > MAX_REPLICA_LAG_SECONDS {
        return PgTarget::Primary;
    }
    match class {
        QueryClass::EligibleRead => {
            if client_last_write_lsn > replica_replayed_lsn {
                PgTarget::Primary
            } else {
                PgTarget::Replica
            }
        }
        QueryClass::Auth
        | QueryClass::Quota
        | QueryClass::Submission
        | QueryClass::ReadAfterWrite => PgTarget::Primary,
    }
}

/// Surmount read replicas do not require an Enterprise license.
pub fn requires_enterprise_license() -> bool {
    false
}
