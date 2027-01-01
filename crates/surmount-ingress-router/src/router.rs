//! Listener routing and atomic route-table replace.
//!
//! Frozen API (spec 9.2): `Router::new`, `Router::snapshot`, `Router::replace`.
//! `NodeId` is `surmount_ha_contracts::NodeId`. This module does not promote
//! writers; production quorum starts as `surmount.ha.quorum.mode = "manual-fenced"`
//! until a witness host is named.

use std::collections::BTreeMap;
use std::fmt;
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};

pub use surmount_ha_contracts::NodeId;

/// Spec section 3 slot color. Wire strings: `blue`, `green`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SlotColor {
    Blue,
    Green,
}

impl SlotColor {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Blue => "blue",
            Self::Green => "green",
        }
    }

    /// Blue is 127.31.<index>.1; green is 127.32.<index>.1 (spec 5.1).
    pub fn loopback_second_octet(self) -> u8 {
        match self {
            Self::Blue => 31,
            Self::Green => 32,
        }
    }
}

impl fmt::Display for SlotColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Spec section 3 epoch. Replacements with a lower epoch are rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Epoch(pub u64);

impl fmt::Display for Epoch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Spec section 3 route entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteEntry {
    pub service: String,
    pub active_node: NodeId,
    pub local_slot: SlotColor,
    pub epoch: Epoch,
    pub commit: String,
}

/// Spec section 3 route table. `generation` is the ArcSwap compare-and-swap key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteTable {
    pub generation: u64,
    pub epoch: Epoch,
    pub active_node: NodeId,
    pub routes: BTreeMap<String, RouteEntry>,
}

impl RouteTable {
    pub fn route(&self, service: &str) -> Option<&RouteEntry> {
        self.routes.get(service)
    }
}

/// Frozen `RouterError` (owned by 2a-4 in types.rs; fixture here until that lands).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RouterError {
    GenerationMismatch { expected: u64, actual: u64 },
    StaleEpoch { current: Epoch, attempted: Epoch },
}

impl fmt::Display for RouterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::GenerationMismatch { expected, actual } => {
                write!(
                    f,
                    "route generation mismatch: expected {expected}, actual {actual}"
                )
            }
            Self::StaleEpoch { current, attempted } => {
                write!(
                    f,
                    "stale epoch {} cannot replace current epoch {}",
                    attempted.0, current.0
                )
            }
        }
    }
}

impl std::error::Error for RouterError {}

/// Public listener bound to a catalog service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceListener {
    pub service: String,
    pub index: u8,
    pub virtual_port: u16,
    pub hosts: Vec<String>,
    pub onion: Option<String>,
}

/// Backend chosen from SNI, Host, or TCP listener identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectedBackend {
    pub service: String,
    pub node: NodeId,
    pub slot: SlotColor,
    pub addr: SocketAddr,
    pub epoch: Epoch,
}

/// When both backends are healthy, prefer surmount-1. surmount-2 is used only
/// when surmount-1 is not healthy.
pub fn fallback_backend(surmount1_healthy: bool, surmount2_healthy: bool) -> NodeId {
    if surmount1_healthy {
        NodeId::Surmount1
    } else if surmount2_healthy {
        NodeId::Surmount2
    } else {
        NodeId::Surmount1
    }
}

/// Spec 4.1: virtualPort >= 1024 is used as-is; otherwise 10000 + virtualPort.
pub fn mapped_port(virtual_port: u16) -> u16 {
    if virtual_port >= 1024 {
        virtual_port
    } else {
        10000 + virtual_port
    }
}

/// Blue/green slot loopback for catalog `index` (spec 5.1).
pub fn slot_socket_addr(index: u8, slot: SlotColor, virtual_port: u16) -> SocketAddr {
    SocketAddr::from((
        [127, slot.loopback_second_octet(), index, 1],
        mapped_port(virtual_port),
    ))
}

/// Atomic in-memory route table (spec 5.5 ArcSwap).
pub struct Router {
    table: RwLock<Arc<RouteTable>>,
}

impl Router {
    pub fn new(table: RouteTable) -> Self {
        Self {
            table: RwLock::new(Arc::new(table)),
        }
    }

    pub fn snapshot(&self) -> Arc<RouteTable> {
        self.table
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Compare-and-swap on `generation`. A lower epoch is fenced.
    pub fn replace(&self, expected_generation: u64, next: RouteTable) -> Result<(), RouterError> {
        let mut guard = self
            .table
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let current = guard.as_ref();
        if current.generation != expected_generation {
            return Err(RouterError::GenerationMismatch {
                expected: expected_generation,
                actual: current.generation,
            });
        }
        if next.epoch < current.epoch {
            return Err(RouterError::StaleEpoch {
                current: current.epoch,
                attempted: next.epoch,
            });
        }
        *guard = Arc::new(next);
        Ok(())
    }

    pub fn select_service(
        &self,
        listener: &ServiceListener,
    ) -> Result<SelectedBackend, RouterError> {
        let snap = self.snapshot();
        let entry = snap.route(&listener.service);
        match entry {
            Some(entry) => Ok(SelectedBackend {
                service: listener.service.clone(),
                node: entry.active_node,
                slot: entry.local_slot,
                addr: slot_socket_addr(listener.index, entry.local_slot, listener.virtual_port),
                epoch: entry.epoch,
            }),
            None => {
                let node = fallback_backend(true, true);
                let slot = SlotColor::Blue;
                Ok(SelectedBackend {
                    service: listener.service.clone(),
                    node,
                    slot,
                    addr: slot_socket_addr(listener.index, slot, listener.virtual_port),
                    epoch: Epoch(0),
                })
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn fixture_table(slot: SlotColor, generation: u64, epoch: u64) -> RouteTable {
    let mut routes = BTreeMap::new();
    routes.insert(
        "management-admin".to_owned(),
        RouteEntry {
            service: "management-admin".to_owned(),
            active_node: NodeId::Surmount1,
            local_slot: slot,
            epoch: Epoch(epoch),
            commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
        },
    );
    routes.insert(
        "mail-smtp".to_owned(),
        RouteEntry {
            service: "mail-smtp".to_owned(),
            active_node: NodeId::Surmount1,
            local_slot: slot,
            epoch: Epoch(epoch),
            commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
        },
    );
    routes.insert(
        "heartwood-peer".to_owned(),
        RouteEntry {
            service: "heartwood-peer".to_owned(),
            active_node: NodeId::Surmount1,
            local_slot: slot,
            epoch: Epoch(epoch),
            commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
        },
    );
    RouteTable {
        generation,
        epoch: Epoch(epoch),
        active_node: NodeId::Surmount1,
        routes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn admin_listener() -> ServiceListener {
        ServiceListener {
            service: "management-admin".to_owned(),
            index: 12,
            virtual_port: 80,
            hosts: vec!["services.example.test".to_owned()],
            onion: None,
        }
    }

    fn unknown_listener() -> ServiceListener {
        ServiceListener {
            service: "unknown-service".to_owned(),
            index: 1,
            virtual_port: 25,
            hosts: vec![],
            onion: None,
        }
    }

    #[test]
    fn ingress_prefers_surmount_1_when_healthy() {
        assert_eq!(
            fallback_backend(true, true),
            NodeId::Surmount1,
            "both healthy backends must prefer surmount-1"
        );
        let table = fixture_table(SlotColor::Blue, 1, 7);
        assert_eq!(table.active_node, NodeId::Surmount1);
        let router = Router::new(table);
        let selected = router.select_service(&admin_listener()).expect("routed");
        assert_eq!(selected.node, NodeId::Surmount1);
        let fallback = router
            .select_service(&unknown_listener())
            .expect("healthy fallback");
        assert_eq!(fallback.node, NodeId::Surmount1);
        assert_eq!(fallback.slot, SlotColor::Blue);
    }

    #[test]
    fn ingress_rejects_stale_epoch_writes() {
        let table = fixture_table(SlotColor::Blue, 1, 7);
        let router = Router::new(table);
        let mut stale = fixture_table(SlotColor::Green, 1, 6);
        stale.active_node = NodeId::Surmount2;
        let err = router.replace(1, stale).expect_err("stale epoch");
        assert_eq!(
            err,
            RouterError::StaleEpoch {
                current: Epoch(7),
                attempted: Epoch(6),
            }
        );
        let snap = router.snapshot();
        assert_eq!(snap.epoch, Epoch(7));
        assert_eq!(snap.active_node, NodeId::Surmount1);
        let selected = router
            .select_service(&admin_listener())
            .expect("current epoch still delivers");
        assert_eq!(selected.epoch, Epoch(7));
        assert_eq!(selected.node, NodeId::Surmount1);
    }
}
