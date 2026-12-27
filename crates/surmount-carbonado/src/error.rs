use std::fmt;

/// Errors for envelope, store, and replication paths.
#[derive(Debug)]
pub enum StoreError {
    /// Stub path used only before the SURMOUNT-COBJ1 implementation lands.
    NotImplemented(&'static str),
    /// Normal-mode put returned without a peer fsync.
    PeerAckRequired,
    /// Writer is not allowed to put into this namespace.
    NamespaceAclDenied {
        namespace: String,
        writer_host: String,
        unix_user: String,
    },
    /// Recipient list is empty or a wrap/unwrap failed.
    Envelope(String),
    /// Carbonado 0.7.2 encode/decode/scrub failed.
    Carbonado(String),
    /// Host key generation or KEM failed.
    Crypto(String),
    /// Tamper, bad magic, or signature failure.
    Tamper(String),
    /// Object is missing from the store.
    NotFound,
    /// Payload exceeded [`crate::MAX_IN_MEMORY_OBJECT`].
    TooLarge(usize),
    /// Durable store I/O (create, write, fsync, rename, or directory fsync).
    Io(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::NotImplemented(s) => write!(f, "not implemented: {s}"),
            StoreError::PeerAckRequired => {
                write!(f, "peer did not fsync before put returned")
            }
            StoreError::NamespaceAclDenied {
                namespace,
                writer_host,
                unix_user,
            } => write!(
                f,
                "namespace {namespace} denied to writer {writer_host} unix_user {unix_user}"
            ),
            StoreError::Envelope(s)
            | StoreError::Carbonado(s)
            | StoreError::Crypto(s)
            | StoreError::Tamper(s) => f.write_str(s),
            StoreError::NotFound => write!(f, "object not found"),
            StoreError::TooLarge(n) => write!(f, "object too large: {n} bytes"),
            StoreError::Io(s) => write!(f, "store io: {s}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<std::io::Error> for StoreError {
    fn from(e: std::io::Error) -> Self {
        StoreError::Io(e.to_string())
    }
}
