//! Per-host DNS-01 and DKIM publication for surmount-1 and surmount-2.
//!
//! Private keys stay on the host that generated them. This crate publishes
//! public TXT values only. Neighbor crates (host-identity, dns-zone,
//! acme-namecheap) are not workspace members yet; adapters live here.

mod control;
mod dkim;
mod dns01;
pub mod hickory_auth;
mod identity;
mod orchestrator;
mod switcher;
mod types;

pub use control::{CONTROL_SOCK, bind_control};
pub use dkim::{
    SELECTOR_S1_ED25519, SELECTOR_S1_RSA, SELECTOR_S2_ED25519, SELECTOR_S2_RSA, dkim_public_txt,
    dkim_rr_name, selectors_for_host,
};
pub use dns01::{
    ACME_CHALLENGE_HOST, challenge_values, insert_challenge_txt, remove_challenge_txt,
};
pub use hickory_auth::HickoryAuthZone;
pub use identity::{
    DKIM_KEY_ROOT, DkimKeyPath, LocalHostIdentity, PublicBundle, TLS_KEY_ROOT, TlsKeyPaths,
    contains_private_pem, dkim_key_path, export_public, path_is_under_host, tls_key_paths,
};
pub use orchestrator::{DEFAULT_ZONE, HaDns};
pub use switcher::{DnsSwitcher, InMemorySwitcher};
pub use types::{
    DnsApplyReport, DnsError, DnsRecord, DnsState, DnsUpdate, Epoch, FAILOVER_TTL, FenceToken,
    NodeId, SlotColor,
};

pub const USAGE: &str = "\
surmount-ha-dns [--control-sock PATH] [--udp-bind ADDR]
  Per-host DNS-01 and DKIM publication. Private keys never leave this host.
  Hickory serves UDP answers until the process is stopped.
";
