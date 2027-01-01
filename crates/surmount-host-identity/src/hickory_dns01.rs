//! CLI generate DNS-01 publisher. Product path is [`HickoryAuthZone`], not
//! [`crate::InMemoryDns01Zone`].
//!
//! Add and remove stay by value so concurrent `_acme-challenge` TXT values
//! coexist. This adapter does not bind UDP (no public :53). It does not call
//! the live Namecheap XML API. It does not sample Let's Encrypt production.

use surmount_ha_dns::{
    DEFAULT_ZONE, DnsRecord, DnsSwitcher, DnsUpdate, Epoch, FenceToken, HickoryAuthZone, SlotColor,
};

use crate::dns01::Dns01TxtPublisher;
use crate::error::IdentityError;
use crate::types::{Dns01TxtRecord, NodeId, looks_like_private_key_material};

/// Dns01TxtPublisher over product [`HickoryAuthZone`].
pub struct HickoryDns01Publisher {
    zone: HickoryAuthZone,
    writer: surmount_ha_dns::NodeId,
    epoch: u64,
}

impl HickoryDns01Publisher {
    pub fn for_node(node: NodeId) -> Self {
        Self {
            zone: HickoryAuthZone::new(),
            writer: ha_node(node),
            epoch: 0,
        }
    }

    pub fn zone(&self) -> &HickoryAuthZone {
        &self.zone
    }

    fn bump_epoch(&mut self) -> Epoch {
        self.epoch = self.epoch.saturating_add(1);
        Epoch(self.epoch)
    }

    fn fence(&mut self) -> FenceToken {
        FenceToken {
            epoch: self.bump_epoch(),
            writer: self.writer,
            slot: SlotColor::Blue,
            lease_id: "host-identity-cli-generate".to_string(),
        }
    }
}

/// CLI generate publisher. Wires [`HickoryAuthZone`], not InMemoryDns01Zone.
pub fn cli_generate_publisher(node: NodeId) -> HickoryDns01Publisher {
    HickoryDns01Publisher::for_node(node)
}

fn ha_node(node: NodeId) -> surmount_ha_dns::NodeId {
    match node {
        NodeId::Surmount1 => surmount_ha_dns::NodeId::Surmount1,
        NodeId::Surmount2 => surmount_ha_dns::NodeId::Surmount2,
        NodeId::Witness => surmount_ha_dns::NodeId::Witness,
    }
}

fn map_dns(err: surmount_ha_dns::DnsError) -> IdentityError {
    IdentityError::Io {
        path: None,
        detail: err.message,
    }
}

fn refuse_private(name: &str, value: &str) -> Result<(), IdentityError> {
    if looks_like_private_key_material(name) || looks_like_private_key_material(value) {
        return Err(IdentityError::forbidden(
            "DNS-01 TXT must not contain private key material",
        ));
    }
    Ok(())
}

impl Dns01TxtPublisher for HickoryDns01Publisher {
    fn add_txt(&mut self, record: &Dns01TxtRecord) -> Result<(), IdentityError> {
        refuse_private(&record.name, &record.value)?;
        let update = DnsUpdate {
            zone: DEFAULT_ZONE.to_string(),
            fence: self.fence(),
            records: vec![DnsRecord::new(
                record.name.clone(),
                "TXT",
                record.value.clone(),
                record.ttl,
            )],
        };
        self.zone.apply(&update).map_err(map_dns)?;
        Ok(())
    }

    fn remove_txt_value(&mut self, name: &str, value: &str) -> Result<(), IdentityError> {
        refuse_private(name, value)?;
        let state = self.zone.read_current().map_err(map_dns)?;
        let records: Vec<DnsRecord> = state
            .records
            .into_iter()
            .filter(|r| !(r.name == name && r.record_type == "TXT" && r.value == value))
            .collect();
        let epoch = self.bump_epoch();
        self.zone
            .commit_snapshot(DEFAULT_ZONE, records, epoch)
            .map_err(map_dns)?;
        Ok(())
    }
}
