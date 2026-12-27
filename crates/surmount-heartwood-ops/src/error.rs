//! Fail-closed errors. Display never includes private key bytes.

use std::fmt;
use std::io;
use std::path::PathBuf;

#[derive(Debug)]
pub enum OpsError {
    PlaintextRejected,
    LegacyProtocolRejected,
    ImpersonatedNodeId,
    HandshakeFailed(String),
    PrivateReposDisabled,
    Unauthenticated,
    NotOnAllowlist,
    ControlSocketMustStayLocal,
    ControlSocketMode { path: PathBuf, mode: u32 },
    SocksUnavailable { detail: String },
    DirectOutboundForbidden,
    NeverCopyPerHostKeys,
    KeyPath(String),
    Io(io::Error),
    ImportSourceMissing,
    RestoreRequiresCarbonado,
    RebuildRequiresMetadataStore,
    Identity(String),
    Binding(String),
    Config(String),
    Python(String),
}

impl OpsError {
    pub fn is_impersonation(&self) -> bool {
        matches!(self, Self::ImpersonatedNodeId)
    }

    pub fn is_handshake_failed(&self) -> bool {
        matches!(self, Self::HandshakeFailed(_))
    }

    pub fn is_socks(&self) -> bool {
        matches!(self, Self::SocksUnavailable { .. })
    }

    pub fn exit_code(&self) -> i32 {
        match self {
            Self::KeyPath(_) | Self::Config(_) | Self::ControlSocketMode { .. } => 78,
            _ => 1,
        }
    }
}

impl fmt::Display for OpsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PlaintextRejected => write!(f, "plaintext Heartwood transport is rejected"),
            Self::LegacyProtocolRejected => {
                write!(f, "legacy protocol version 1 and downgrade are rejected")
            }
            Self::ImpersonatedNodeId => {
                write!(
                    f,
                    "peer claimed a Node ID without the matching identity key"
                )
            }
            Self::HandshakeFailed(msg) => write!(f, "handshake failed: {msg}"),
            Self::PrivateReposDisabled => {
                write!(
                    f,
                    "allowPrivateRepos is false; private inventory is withheld"
                )
            }
            Self::Unauthenticated => write!(f, "peer is not authenticated"),
            Self::NotOnAllowlist => {
                write!(f, "authenticated peer is not on the private-repo allowlist")
            }
            Self::ControlSocketMustStayLocal => {
                write!(
                    f,
                    "onion mapping to control.sock or Heartwood home is rejected"
                )
            }
            Self::ControlSocketMode { path, mode } => {
                write!(f, "{} mode {mode:04o}, want 0600", path.display())
            }
            Self::SocksUnavailable { detail } => {
                write!(f, "SOCKS proxy unavailable; no direct fallback ({detail})")
            }
            Self::DirectOutboundForbidden => {
                write!(f, "direct outbound fallback is forbidden")
            }
            Self::NeverCopyPerHostKeys => {
                write!(f, "per-host Radicle keys are never copied between machines")
            }
            Self::KeyPath(msg) => write!(f, "key path: {msg}"),
            Self::Io(err) => write!(f, "io: {err}"),
            Self::ImportSourceMissing => write!(f, "import-sqlite source directory is missing"),
            Self::RestoreRequiresCarbonado => {
                write!(f, "restore requires a durable Carbonado manifest (T4)")
            }
            Self::RebuildRequiresMetadataStore => {
                write!(
                    f,
                    "rebuild-metadata requires the T4 PostgreSQL metadata store"
                )
            }
            Self::Identity(msg) => write!(f, "identity: {msg}"),
            Self::Binding(msg) => write!(f, "binding: {msg}"),
            Self::Config(msg) => write!(f, "config: {msg}"),
            Self::Python(msg) => write!(f, "python forbidden: {msg}"),
        }
    }
}

impl std::error::Error for OpsError {}

impl From<io::Error> for OpsError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}
