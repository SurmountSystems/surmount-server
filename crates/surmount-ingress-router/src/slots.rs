//! Blue/green slot table. Switch is atomic; epoch is monotonic.
//!
//! Blue listens on 127.31.<index>.1; green on 127.32.<index>.1 (spec 5.1).
//! Observers load one `Arc<RouteTable>`: complete old or complete new, never mixed.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, RwLock};

use crate::types::{Epoch, NodeId, RouterError, SlotColor, SlotManifest};

/// Complete slot view observed by routing. Fields switch together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotSnapshot {
    pub service: String,
    pub color: SlotColor,
    pub epoch: Epoch,
    pub node: NodeId,
    pub commit: String,
    pub index: u8,
    pub virtual_port: u16,
}

impl SlotSnapshot {
    pub fn from_manifest(
        manifest: SlotManifest,
        epoch: Epoch,
        index: u8,
        virtual_port: u16,
    ) -> Self {
        Self {
            service: manifest.service,
            color: manifest.slot,
            epoch,
            node: manifest.node,
            commit: manifest.commit,
            index,
            virtual_port,
        }
    }

    pub fn backend_addr(&self) -> SocketAddr {
        slot_backend_addr(self.index, self.color, self.virtual_port)
    }
}

/// Whole route table swapped as one Arc (spec 5.5 ArcSwap semantics).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteTable {
    pub epoch: Epoch,
    pub slots: Vec<SlotSnapshot>,
}

impl RouteTable {
    pub fn from_slots(slots: Vec<SlotSnapshot>) -> Self {
        let epoch = slots.first().map(|slot| slot.epoch).unwrap_or(Epoch(0));
        Self { epoch, slots }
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
pub fn slot_backend_addr(index: u8, color: SlotColor, virtual_port: u16) -> SocketAddr {
    let second = match color {
        SlotColor::Blue => 31,
        SlotColor::Green => 32,
    };
    SocketAddr::from((
        Ipv4Addr::new(127, second, index, 1),
        mapped_port(virtual_port),
    ))
}

/// Atomic blue/green slot table (spec 5.5 ArcSwap semantics).
///
/// The live value is always `Arc<RouteTable>`. Switch replaces that Arc; the
/// table is never mutated in place. Readers clone one Arc: complete old or
/// complete new, never a half-applied mix of slots.
pub struct SlotTable {
    current: RwLock<Arc<RouteTable>>,
}

impl SlotTable {
    pub fn new(snapshot: SlotSnapshot) -> Self {
        Self::from_table(RouteTable::from_slots(vec![snapshot]))
    }

    pub fn from_table(table: RouteTable) -> Self {
        assert!(
            !table.slots.is_empty(),
            "route table must contain at least one slot"
        );
        Self {
            current: RwLock::new(Arc::new(table)),
        }
    }

    /// Load the complete route table. Concurrent with switch: old Arc or new Arc.
    pub fn load(&self) -> Arc<RouteTable> {
        self.current
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn snapshot(&self) -> Arc<SlotSnapshot> {
        let table = self.load();
        let slot = table
            .slots
            .first()
            .cloned()
            .expect("route table must contain at least one slot");
        Arc::new(slot)
    }

    /// Replace the active slot. `next.epoch` must be strictly greater than the
    /// table epoch, and `expected_epoch` must match the live table.
    pub fn switch(
        &self,
        expected_epoch: Epoch,
        next: SlotSnapshot,
    ) -> Result<Arc<SlotSnapshot>, RouterError> {
        let installed = self.switch_table(
            expected_epoch,
            RouteTable {
                epoch: next.epoch,
                slots: vec![next],
            },
        )?;
        Ok(Arc::new(installed.slots[0].clone()))
    }

    /// Atomically replace the whole route table. Readers never see a half-applied mix.
    pub fn switch_table(
        &self,
        expected_epoch: Epoch,
        next: RouteTable,
    ) -> Result<Arc<RouteTable>, RouterError> {
        assert!(
            !next.slots.is_empty(),
            "blue-green switch replaces a complete non-empty route table"
        );
        let mut guard = self
            .current
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let table_epoch = guard.epoch;
        if table_epoch != expected_epoch || next.epoch <= table_epoch {
            return Err(RouterError::StaleEpoch {
                table_epoch: table_epoch.0,
                next_epoch: next.epoch.0,
            });
        }
        let installed = Arc::new(next);
        *guard = Arc::clone(&installed);
        Ok(installed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::Duration;

    fn old_snapshot() -> SlotSnapshot {
        SlotSnapshot {
            service: "mail-smtp".to_string(),
            color: SlotColor::Blue,
            epoch: Epoch(1),
            node: NodeId::Surmount1,
            commit: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string(),
            index: 1,
            virtual_port: 25,
        }
    }

    fn new_snapshot() -> SlotSnapshot {
        SlotSnapshot {
            service: "mail-smtp".to_string(),
            color: SlotColor::Green,
            epoch: Epoch(2),
            node: NodeId::Surmount1,
            commit: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_string(),
            index: 1,
            virtual_port: 25,
        }
    }

    fn old_imap() -> SlotSnapshot {
        SlotSnapshot {
            service: "mail-imap".to_string(),
            color: SlotColor::Blue,
            epoch: Epoch(1),
            node: NodeId::Surmount1,
            commit: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string(),
            index: 2,
            virtual_port: 143,
        }
    }

    fn new_imap() -> SlotSnapshot {
        SlotSnapshot {
            service: "mail-imap".to_string(),
            color: SlotColor::Green,
            epoch: Epoch(2),
            node: NodeId::Surmount1,
            commit: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_string(),
            index: 2,
            virtual_port: 143,
        }
    }

    fn old_admin() -> SlotSnapshot {
        SlotSnapshot {
            service: "management-admin".to_string(),
            color: SlotColor::Blue,
            epoch: Epoch(1),
            node: NodeId::Surmount1,
            commit: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string(),
            index: 12,
            virtual_port: 80,
        }
    }

    fn new_admin() -> SlotSnapshot {
        SlotSnapshot {
            service: "management-admin".to_string(),
            color: SlotColor::Green,
            epoch: Epoch(2),
            node: NodeId::Surmount1,
            commit: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_string(),
            index: 12,
            virtual_port: 80,
        }
    }

    fn is_complete_old(snap: &SlotSnapshot) -> bool {
        snap.color == SlotColor::Blue
            && snap.epoch == Epoch(1)
            && snap.node == NodeId::Surmount1
            && snap.commit.starts_with("aaaaaaaa")
            && snap.backend_addr()
                == slot_backend_addr(snap.index, SlotColor::Blue, snap.virtual_port)
    }

    fn is_complete_new(snap: &SlotSnapshot) -> bool {
        snap.color == SlotColor::Green
            && snap.epoch == Epoch(2)
            && snap.node == NodeId::Surmount1
            && snap.commit.starts_with("bbbbbbbb")
            && snap.backend_addr()
                == slot_backend_addr(snap.index, SlotColor::Green, snap.virtual_port)
    }

    fn is_complete_old_table(table: &RouteTable) -> bool {
        table.epoch == Epoch(1)
            && !table.slots.is_empty()
            && table.slots.iter().all(is_complete_old)
    }

    fn is_complete_new_table(table: &RouteTable) -> bool {
        table.epoch == Epoch(2)
            && !table.slots.is_empty()
            && table.slots.iter().all(is_complete_new)
    }

    fn table_is_torn(table: &RouteTable) -> bool {
        if table.slots.is_empty() {
            return true;
        }
        if table
            .slots
            .iter()
            .any(|slot| !is_complete_old(slot) && !is_complete_new(slot))
        {
            return true;
        }
        let has_old = table.slots.iter().any(is_complete_old);
        let has_new = table.slots.iter().any(is_complete_new);
        has_old && has_new
    }

    #[test]
    fn slot_switch_is_atomic_and_epoch_monotonic() {
        let table = SlotTable::new(old_snapshot());
        assert!(is_complete_old(&table.snapshot()));

        let mut same_epoch = new_snapshot();
        same_epoch.epoch = Epoch(1);
        let err = table
            .switch(Epoch(1), same_epoch)
            .expect_err("equal epoch is not monotonic");
        assert!(matches!(
            err,
            RouterError::StaleEpoch {
                table_epoch: 1,
                next_epoch: 1
            }
        ));
        assert!(is_complete_old(&table.snapshot()));

        let mut lower = new_snapshot();
        lower.epoch = Epoch(0);
        assert!(table.switch(Epoch(1), lower).is_err());
        assert!(is_complete_old(&table.snapshot()));

        let table = Arc::new(table);
        let stop = Arc::new(AtomicBool::new(false));
        let mixed = Arc::new(AtomicBool::new(false));
        let mut joins = Vec::new();
        for _ in 0..8 {
            let table = Arc::clone(&table);
            let stop = Arc::clone(&stop);
            let mixed = Arc::clone(&mixed);
            joins.push(thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    let snap = table.snapshot();
                    if !is_complete_old(&snap) && !is_complete_new(&snap) {
                        mixed.store(true, Ordering::SeqCst);
                    }
                    thread::yield_now();
                }
            }));
        }

        table
            .switch(Epoch(1), new_snapshot())
            .expect("monotonic switch to epoch 2");
        thread::sleep(Duration::from_millis(20));
        stop.store(true, Ordering::SeqCst);
        for join in joins {
            join.join().expect("observer thread");
        }
        assert!(
            !mixed.load(Ordering::SeqCst),
            "observers saw mixed old/new slot fields"
        );
        let after = table.snapshot();
        assert!(is_complete_new(&after));
        assert_eq!(
            after.backend_addr(),
            slot_backend_addr(1, SlotColor::Green, 25)
        );
    }

    #[test]
    fn ingress_blue_green_switch_is_atomic() {
        let old = RouteTable::from_slots(vec![old_snapshot(), old_imap(), old_admin()]);
        let new = RouteTable::from_slots(vec![new_snapshot(), new_imap(), new_admin()]);
        assert!(is_complete_old_table(&old));
        assert!(is_complete_new_table(&new));

        let table = Arc::new(SlotTable::from_table(old));
        assert!(is_complete_old_table(&table.load()));
        assert_eq!(table.load().slots.len(), 3);

        let stop = Arc::new(AtomicBool::new(false));
        let mixed = Arc::new(AtomicBool::new(false));
        let mut joins = Vec::new();
        for _ in 0..8 {
            let table = Arc::clone(&table);
            let stop = Arc::clone(&stop);
            let mixed = Arc::clone(&mixed);
            joins.push(thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    let snap = table.load();
                    if table_is_torn(&snap) {
                        mixed.store(true, Ordering::SeqCst);
                    }
                    thread::yield_now();
                }
            }));
        }

        table
            .switch_table(Epoch(1), new)
            .expect("atomic whole-table switch to epoch 2");
        thread::sleep(Duration::from_millis(20));
        stop.store(true, Ordering::SeqCst);
        for join in joins {
            join.join().expect("observer thread");
        }
        assert!(
            !mixed.load(Ordering::SeqCst),
            "observers saw a half-applied route table"
        );
        let after = table.load();
        assert!(is_complete_new_table(&after));
        assert_eq!(after.slots.len(), 3);
        assert_eq!(
            after.slots[0].backend_addr(),
            slot_backend_addr(1, SlotColor::Green, 25)
        );
        assert_eq!(
            after.slots[1].backend_addr(),
            slot_backend_addr(2, SlotColor::Green, 143)
        );
        assert_eq!(
            after.slots[2].backend_addr(),
            slot_backend_addr(12, SlotColor::Green, 80)
        );
    }
}
