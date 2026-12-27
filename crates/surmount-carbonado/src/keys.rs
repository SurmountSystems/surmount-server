use std::fmt;

use ed25519_dalek::{SigningKey, VerifyingKey};
use fips203::ml_kem_768::{self, DK_LEN, EK_LEN};
use fips203::traits::{KeyGen, SerDes};
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::StoreError;

/// ML-KEM-768 encaps key size (FIPS 203).
pub const MLKEM768_EK_LEN: usize = EK_LEN;
/// ML-KEM-768 decaps key size (FIPS 203).
pub const MLKEM768_DK_LEN: usize = DK_LEN;

/// Public wrap/verify material for one replica host. Safe to send.
#[derive(Clone, PartialEq, Eq)]
pub struct HostPublic {
    /// Stable key id: BLAKE3 of the public material.
    pub key_id: [u8; 32],
    /// Operator hostname (surmount-1, surmount-2, recovery).
    pub host: String,
    mlkem_ek: Vec<u8>,
    x25519_pk: [u8; 32],
    ed25519_vk: [u8; 32],
}

impl fmt::Debug for HostPublic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostPublic")
            .field("host", &self.host)
            .field("key_id", &hex_bytes(&self.key_id))
            .finish()
    }
}

impl HostPublic {
    pub(crate) fn new(
        host: String,
        mlkem_ek: Vec<u8>,
        x25519_pk: [u8; 32],
        ed25519_vk: [u8; 32],
    ) -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&mlkem_ek);
        hasher.update(&x25519_pk);
        hasher.update(&ed25519_vk);
        hasher.update(host.as_bytes());
        let key_id = *hasher.finalize().as_bytes();
        Self {
            key_id,
            host,
            mlkem_ek,
            x25519_pk,
            ed25519_vk,
        }
    }

    pub(crate) fn mlkem_ek(&self) -> &[u8] {
        &self.mlkem_ek
    }

    pub(crate) fn x25519_pk(&self) -> &[u8; 32] {
        &self.x25519_pk
    }

    pub(crate) fn ed25519_vk(&self) -> &[u8; 32] {
        &self.ed25519_vk
    }

    /// Public material as `mlkem_ek || x25519_pk || ed25519_vk`. Never includes secrets.
    pub fn encoded(&self) -> Vec<u8> {
        let mut out = self.mlkem_ek.clone();
        out.extend_from_slice(&self.x25519_pk);
        out.extend_from_slice(&self.ed25519_vk);
        out
    }

    /// Parse public material from [`Self::encoded`].
    pub fn from_encoded(host: impl Into<String>, bytes: &[u8]) -> Result<Self, StoreError> {
        let need = MLKEM768_EK_LEN + 32 + 32;
        if bytes.len() != need {
            return Err(StoreError::Crypto(format!(
                "host public encoding length {} != {need}",
                bytes.len()
            )));
        }
        let mlkem_ek = bytes[..MLKEM768_EK_LEN].to_vec();
        let mut x25519_pk = [0u8; 32];
        x25519_pk.copy_from_slice(&bytes[MLKEM768_EK_LEN..MLKEM768_EK_LEN + 32]);
        let mut ed25519_vk = [0u8; 32];
        ed25519_vk.copy_from_slice(&bytes[MLKEM768_EK_LEN + 32..]);
        Ok(Self::new(host.into(), mlkem_ek, x25519_pk, ed25519_vk))
    }

    /// Parse hex of [`Self::encoded`].
    pub fn from_hex(host: impl Into<String>, hex: &str) -> Result<Self, StoreError> {
        let bytes = hex_decode(hex)?;
        Self::from_encoded(host, &bytes)
    }
}

/// Host private keys. Never serialized. Never cloned onto the wire.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct HostSecret {
    mlkem_dk: Vec<u8>,
    x25519_sk: [u8; 32],
    ed25519_sk: [u8; 32],
    #[zeroize(skip)]
    public: HostPublic,
}

impl fmt::Debug for HostSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostSecret")
            .field("host", &self.public.host)
            .field("key_id", &hex_bytes(&self.public.key_id))
            .field("mlkem_dk", &"<redacted>")
            .field("x25519_sk", &"<redacted>")
            .field("ed25519_sk", &"<redacted>")
            .finish()
    }
}

impl HostSecret {
    /// Generate a fresh host key set. Private bytes stay in this process.
    pub fn generate(host: impl Into<String>) -> Result<Self, StoreError> {
        let host = host.into();
        let (ek, dk) = ml_kem_768::KG::try_keygen()
            .map_err(|e| StoreError::Crypto(format!("ml-kem-768 keygen: {e}")))?;
        let x_sk = StaticSecret::random();
        let x_pk = PublicKey::from(&x_sk);
        let mut ed_seed = [0u8; 32];
        getrandom::getrandom(&mut ed_seed)
            .map_err(|e| StoreError::Crypto(format!("ed25519 seed: {e}")))?;
        let signing = SigningKey::from_bytes(&ed_seed);
        let verifying = signing.verifying_key();
        let public = HostPublic::new(
            host,
            ek.into_bytes().to_vec(),
            *x_pk.as_bytes(),
            verifying.to_bytes(),
        );
        Ok(Self {
            mlkem_dk: dk.into_bytes().to_vec(),
            x25519_sk: *x_sk.as_bytes(),
            ed25519_sk: ed_seed,
            public,
        })
    }

    /// Public wrap/verify material. This is the only key material that may leave the host.
    pub fn public(&self) -> HostPublic {
        self.public.clone()
    }

    pub(crate) fn mlkem_dk(&self) -> &[u8] {
        &self.mlkem_dk
    }

    pub(crate) fn x25519_sk(&self) -> &[u8; 32] {
        &self.x25519_sk
    }

    pub(crate) fn ed25519_sk(&self) -> &[u8; 32] {
        &self.ed25519_sk
    }

    pub(crate) fn signing_key(&self) -> SigningKey {
        SigningKey::from_bytes(&self.ed25519_sk)
    }

    pub(crate) fn verifying_key(public: &HostPublic) -> Result<VerifyingKey, StoreError> {
        VerifyingKey::from_bytes(public.ed25519_vk())
            .map_err(|e| StoreError::Crypto(format!("ed25519 verify key: {e}")))
    }

    /// Load a host secret from credential bytes. Never writes. Expected layout is
    /// `mlkem_ek || mlkem_dk || x25519_sk || ed25519_sk`.
    pub fn from_credential_bytes(
        host: impl Into<String>,
        bytes: &[u8],
    ) -> Result<Self, StoreError> {
        let need = MLKEM768_EK_LEN + MLKEM768_DK_LEN + 32 + 32;
        if bytes.len() != need {
            return Err(StoreError::Crypto(format!(
                "host credential length {} != {need}",
                bytes.len()
            )));
        }
        let host = host.into();
        let mlkem_ek = bytes[..MLKEM768_EK_LEN].to_vec();
        let mlkem_dk = bytes[MLKEM768_EK_LEN..MLKEM768_EK_LEN + MLKEM768_DK_LEN].to_vec();
        let mut x25519_sk = [0u8; 32];
        x25519_sk.copy_from_slice(
            &bytes[MLKEM768_EK_LEN + MLKEM768_DK_LEN..MLKEM768_EK_LEN + MLKEM768_DK_LEN + 32],
        );
        let mut ed25519_sk = [0u8; 32];
        ed25519_sk.copy_from_slice(&bytes[need - 32..]);
        let x_sk = StaticSecret::from(x25519_sk);
        let x_pk = PublicKey::from(&x_sk);
        let signing = SigningKey::from_bytes(&ed25519_sk);
        let verifying = signing.verifying_key();
        let public = HostPublic::new(host, mlkem_ek, *x_pk.as_bytes(), verifying.to_bytes());
        Ok(Self {
            mlkem_dk,
            x25519_sk,
            ed25519_sk,
            public,
        })
    }
}

/// Hex encode. Used for object ids and public-key config strings.
pub fn hex_encode(bytes: &[u8]) -> String {
    hex_bytes(bytes)
}

/// Hex decode. Rejects odd length and non-hex digits.
pub fn hex_decode(s: &str) -> Result<Vec<u8>, StoreError> {
    let raw = s.trim().as_bytes();
    if raw.len() % 2 != 0 {
        return Err(StoreError::Envelope("odd hex length".into()));
    }
    let mut out = Vec::with_capacity(raw.len() / 2);
    for i in (0..raw.len()).step_by(2) {
        let hi = hex_digit(raw[i])?;
        let lo = hex_digit(raw[i + 1])?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

/// 32-byte hex id (ciphertext BLAKE3).
pub fn hex_decode_32(s: &str) -> Result<[u8; 32], StoreError> {
    let v = hex_decode(s)?;
    let arr: [u8; 32] = v
        .try_into()
        .map_err(|_| StoreError::Envelope("expected 32-byte hex".into()))?;
    Ok(arr)
}

fn hex_digit(b: u8) -> Result<u8, StoreError> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(StoreError::Envelope("non-hex digit".into())),
    }
}

pub(crate) fn hex_bytes(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(HEX[(b >> 4) as usize]);
        s.push(HEX[(b & 0x0f) as usize]);
    }
    s
}

const HEX: [char; 16] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'a', 'b', 'c', 'd', 'e', 'f',
];
