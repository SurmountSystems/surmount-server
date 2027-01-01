//! Probe kinds, endpoints, and samples for mutual and external checks.
//!
//! Mutual probes this host's published clearnet and onion. External probes a
//! peer's clearnet and onion. Direct timeout is 3 seconds. Onion timeout is 8
//! seconds. Interval scheduling is outside this module.

use std::time::{Duration, SystemTime};

/// Direct (clearnet) probe timeout from the HA spec.
pub const DIRECT_TIMEOUT: Duration = Duration::from_secs(3);

/// Onion probe timeout from the HA spec.
pub const ONION_TIMEOUT: Duration = Duration::from_secs(8);

/// Which publication path a probe uses.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ProbePath {
    Clearnet,
    Onion,
}

/// Whose endpoints are under test.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ProbeRole {
    /// This host's own published clearnet and onion.
    Mutual,
    /// A peer's published clearnet and onion.
    External,
}

/// Combined probe kind used in samples and by later store/alert slices.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ProbeKind {
    MutualClearnet,
    MutualOnion,
    ExternalClearnet,
    ExternalOnion,
}

impl ProbeKind {
    pub fn role(self) -> ProbeRole {
        match self {
            Self::MutualClearnet | Self::MutualOnion => ProbeRole::Mutual,
            Self::ExternalClearnet | Self::ExternalOnion => ProbeRole::External,
        }
    }

    pub fn path(self) -> ProbePath {
        match self {
            Self::MutualClearnet | Self::ExternalClearnet => ProbePath::Clearnet,
            Self::MutualOnion | Self::ExternalOnion => ProbePath::Onion,
        }
    }

    pub fn timeout(self) -> Duration {
        match self.path() {
            ProbePath::Clearnet => DIRECT_TIMEOUT,
            ProbePath::Onion => ONION_TIMEOUT,
        }
    }
}

/// One probe target. `target` is a URL or host:port the transport understands.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProbeEndpoint {
    pub kind: ProbeKind,
    pub target: String,
}

/// One observed probe result. Timestamp is wall-clock; success is the transport verdict.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProbeSample {
    pub kind: ProbeKind,
    pub timestamp: SystemTime,
    pub success: bool,
}

/// Injected check so dest tests do not contact live hosts.
pub trait ProbeTransport {
    fn check(&self, endpoint: &ProbeEndpoint) -> bool;
}

/// Ordered set of endpoints for one mutual or external round.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProbeSet {
    endpoints: Vec<ProbeEndpoint>,
}

impl ProbeSet {
    /// This host's clearnet and onion publications.
    pub fn mutual(clearnet: impl Into<String>, onion: impl Into<String>) -> Self {
        Self {
            endpoints: vec![
                ProbeEndpoint {
                    kind: ProbeKind::MutualClearnet,
                    target: clearnet.into(),
                },
                ProbeEndpoint {
                    kind: ProbeKind::MutualOnion,
                    target: onion.into(),
                },
            ],
        }
    }

    /// Peer's clearnet and onion publications (witness or peer monitor).
    pub fn external(peer_clearnet: impl Into<String>, peer_onion: impl Into<String>) -> Self {
        Self {
            endpoints: vec![
                ProbeEndpoint {
                    kind: ProbeKind::ExternalClearnet,
                    target: peer_clearnet.into(),
                },
                ProbeEndpoint {
                    kind: ProbeKind::ExternalOnion,
                    target: peer_onion.into(),
                },
            ],
        }
    }

    pub fn endpoints(&self) -> &[ProbeEndpoint] {
        &self.endpoints
    }

    /// Run each endpoint once. Overlap skipping belongs to the scheduler.
    #[must_use]
    pub fn run<T: ProbeTransport + ?Sized>(&self, transport: &T) -> Vec<ProbeSample> {
        self.endpoints
            .iter()
            .map(|endpoint| ProbeSample {
                kind: endpoint.kind,
                timestamp: SystemTime::now(),
                success: transport.check(endpoint),
            })
            .collect()
    }
}
