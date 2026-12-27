//! Local key generation. Private bytes stay in this process until persist.

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
use ed25519_dalek::SigningKey;
use fips203::ml_kem_768;
use fips203::traits::{KeyGen, SerDes as MlKemSerDes};
use fips205::slh_dsa_sha2_128s;
use fips205::traits::{KeyGen as SlhKeyGen, SerDes as SlhSerDes};
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::{Zeroize, Zeroizing};

use crate::error::HostKeysError;
use crate::types::Algorithm;

/// Fresh key pair. Debug redacts the private bytes.
pub struct GeneratedKey {
    pub private: Zeroizing<Vec<u8>>,
    pub public: Vec<u8>,
}

impl std::fmt::Debug for GeneratedKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeneratedKey")
            .field("private", &"<redacted>")
            .field("public_len", &self.public.len())
            .finish()
    }
}

/// Generate one key pair for `algorithm` using the OS CSPRNG.
pub fn generate_key(algorithm: Algorithm) -> Result<GeneratedKey, HostKeysError> {
    match algorithm {
        Algorithm::Ed25519 => generate_ed25519(),
        Algorithm::X25519 => generate_x25519(),
        Algorithm::MlKem768 => generate_mlkem768(),
        Algorithm::SlhDsaSha2_128s => generate_slh_dsa(),
        Algorithm::TlsP256 => generate_tls_p256(),
    }
}

fn fill_random(buf: &mut [u8]) -> Result<(), HostKeysError> {
    getrandom::getrandom(buf).map_err(|_| HostKeysError::Entropy)
}

fn generate_ed25519() -> Result<GeneratedKey, HostKeysError> {
    let mut seed = [0u8; 32];
    fill_random(&mut seed)?;
    let signing = SigningKey::from_bytes(&seed);
    let public = signing.verifying_key().to_bytes().to_vec();
    let private = Zeroizing::new(seed.to_vec());
    seed.zeroize();
    Ok(GeneratedKey { private, public })
}

fn generate_x25519() -> Result<GeneratedKey, HostKeysError> {
    let mut seed = [0u8; 32];
    fill_random(&mut seed)?;
    let secret = StaticSecret::from(seed);
    let public = PublicKey::from(&secret).to_bytes().to_vec();
    let private = Zeroizing::new(seed.to_vec());
    seed.zeroize();
    Ok(GeneratedKey { private, public })
}

fn generate_mlkem768() -> Result<GeneratedKey, HostKeysError> {
    let (ek, dk) = ml_kem_768::KG::try_keygen().map_err(|_| HostKeysError::Entropy)?;
    Ok(GeneratedKey {
        private: Zeroizing::new(dk.into_bytes().to_vec()),
        public: ek.into_bytes().to_vec(),
    })
}

fn generate_slh_dsa() -> Result<GeneratedKey, HostKeysError> {
    let (pk, sk) = slh_dsa_sha2_128s::KG::try_keygen().map_err(|_| HostKeysError::Entropy)?;
    Ok(GeneratedKey {
        private: Zeroizing::new(sk.into_bytes().to_vec()),
        public: pk.into_bytes().to_vec(),
    })
}

fn generate_tls_p256() -> Result<GeneratedKey, HostKeysError> {
    let rng = SystemRandom::new();
    let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng)
        .map_err(|_| HostKeysError::crypto("tls-p256 generate"))?;
    let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref())
        .map_err(|_| HostKeysError::crypto("tls-p256 public"))?;
    Ok(GeneratedKey {
        private: Zeroizing::new(pkcs8.as_ref().to_vec()),
        public: pair.public_key().as_ref().to_vec(),
    })
}
