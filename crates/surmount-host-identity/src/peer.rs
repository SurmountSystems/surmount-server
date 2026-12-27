//! Public export to a peer host. Private keys never leave this machine.

use crate::error::IdentityError;
use crate::identity::HostPrivateStore;
use crate::types::{HostPublicIdentity, PeerPublicBundle, looks_like_private_key_material};

/// Public-only bundle a peer may receive.
pub fn peer_public_bundle(public: &HostPublicIdentity) -> Result<PeerPublicBundle, IdentityError> {
    let bundle = PeerPublicBundle::from_public(public);
    let json = serde_json::to_string(&bundle).map_err(|e| IdentityError::Io {
        path: None,
        detail: format!("peer bundle json: {e}"),
    })?;
    if looks_like_private_key_material(&json) {
        return Err(IdentityError::forbidden(
            "peer bundle JSON would contain private key material",
        ));
    }
    Ok(bundle)
}

/// There is no copy-key-to-peer API. A successful return of private key
/// bytes is a contract failure (`certs_private_keys_never_leave_host`).
pub fn share_with_peer_host(_store: &HostPrivateStore) -> Result<Vec<u8>, IdentityError> {
    Err(IdentityError::forbidden(
        "host private keys never leave this machine; peer export is public certificates and DKIM TXT only",
    ))
}
