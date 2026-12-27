//! Signed operator actions. Unsigned promote never enables async.

use std::fs;
use std::path::Path;

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::node::NodeName;

const ACTION_ACCEPT_ASYNC: &str = "accept-async";
const PAYLOAD_PREFIX: &str = "surmount-pg-ha:accept-async:v1";

/// Ed25519 permit that enables `accept_async`. Host private keys never appear here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedAcceptAsync {
    pub node: NodeName,
    pub epoch: u64,
    pub action: String,
    pub verifying_key_hex: String,
    pub signature_hex: String,
}

impl SignedAcceptAsync {
    pub fn sign(signing_key: &SigningKey, node: NodeName, epoch: u64) -> Self {
        let payload = canonical_payload(node, epoch);
        let signature = signing_key.sign(payload.as_bytes());
        Self {
            node,
            epoch,
            action: ACTION_ACCEPT_ASYNC.to_string(),
            verifying_key_hex: hex_encode(signing_key.verifying_key().as_bytes()),
            signature_hex: hex_encode(&signature.to_bytes()),
        }
    }

    pub fn generate(node: NodeName, epoch: u64) -> Result<(Self, SigningKey)> {
        let mut seed = [0u8; 32];
        getrandom::getrandom(&mut seed)
            .map_err(|_| Error::Config("operator signing entropy unavailable".to_string()))?;
        let signing_key = SigningKey::from_bytes(&seed);
        Ok((Self::sign(&signing_key, node, epoch), signing_key))
    }

    pub fn load(path: &Path) -> Result<Self> {
        let raw = fs::read_to_string(path).map_err(|err| {
            Error::Path(path.to_path_buf(), format!("missing signed action: {err}"))
        })?;
        let permit: Self = serde_json::from_str(&raw)?;
        permit.verify()?;
        Ok(permit)
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        self.verify()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }

    pub fn verify(&self) -> Result<()> {
        if self.action != ACTION_ACCEPT_ASYNC {
            return Err(Error::Config(format!(
                "signed action must be {ACTION_ACCEPT_ASYNC}, got {}",
                self.action
            )));
        }
        let vk_bytes = hex_decode(&self.verifying_key_hex)?;
        let sig_bytes = hex_decode(&self.signature_hex)?;
        let vk_arr: [u8; 32] = vk_bytes.as_slice().try_into().map_err(|_| {
            Error::Config("signed action verifying key must be 32 bytes".to_string())
        })?;
        let sig_arr: [u8; 64] = sig_bytes
            .as_slice()
            .try_into()
            .map_err(|_| Error::Config("signed action signature must be 64 bytes".to_string()))?;
        let verifying_key = VerifyingKey::from_bytes(&vk_arr)
            .map_err(|_| Error::Config("signed action verifying key rejected".to_string()))?;
        let signature = Signature::from_bytes(&sig_arr);
        let payload = canonical_payload(self.node, self.epoch);
        verifying_key
            .verify(payload.as_bytes(), &signature)
            .map_err(|_| Error::Config("signed action signature rejected".to_string()))?;
        Ok(())
    }
}

fn canonical_payload(node: NodeName, epoch: u64) -> String {
    format!("{PAYLOAD_PREFIX}:{node}:{epoch}")
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hex_decode(text: &str) -> Result<Vec<u8>> {
    let trimmed = text.trim();
    if trimmed.len() % 2 != 0 || !trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::Config("signed action hex is invalid".to_string()));
    }
    (0..trimmed.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&trimmed[i..i + 2], 16)
                .map_err(|_| Error::Config("signed action hex is invalid".to_string()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_verify() {
        let (permit, _) = SignedAcceptAsync::generate(NodeName::Surmount1, 3).expect("entropy");
        permit.verify().expect("self signature");
    }

    #[test]
    fn tampered_epoch_rejected() {
        let (mut permit, _) = SignedAcceptAsync::generate(NodeName::Surmount2, 1).expect("entropy");
        permit.epoch = 99;
        assert!(permit.verify().is_err());
    }
}
