use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::rngs::OsRng;
use rsa::pkcs1v15::{Signature, SigningKey, VerifyingKey};
use rsa::pkcs8::{
    DecodePrivateKey, DecodePublicKey, EncodePrivateKey, EncodePublicKey, LineEnding,
};
use rsa::signature::{SignatureEncoding, Signer, Verifier};
use rsa::{RsaPrivateKey, RsaPublicKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::digest::hex_lower;
use crate::error::{MigrateError, Result};

pub const RSA_PRIVATE_FILE: &str = "rsa_key";
pub const RSA_PUBLIC_FILE: &str = "rsa_key.pub";
pub const RSA_KID_FILE: &str = "rsa_key.kid";
pub const KEYRING_DIR: &str = "token-keyring";

const RSA_BITS: usize = 2048;

#[derive(Debug, Clone)]
pub struct HostTokenKey {
    pub host_id: String,
    pub key_id: String,
    pub data_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct VerifiedToken {
    pub host_id: String,
    pub key_id: String,
    pub subject: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct KeyMeta {
    host_id: String,
    key_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TokenBody {
    host_id: String,
    key_id: String,
    subject: String,
}

pub fn private_key_path(data_dir: &Path) -> PathBuf {
    data_dir.join(RSA_PRIVATE_FILE)
}

pub fn public_key_path(data_dir: &Path) -> PathBuf {
    data_dir.join(RSA_PUBLIC_FILE)
}

/// Copying rsa_key between hosts is forbidden. Always fail closed.
pub fn copy_rsa_key(_from: &Path, _to: &Path) -> Result<()> {
    Err(MigrateError::fail(
        "copying rsa_key between hosts is forbidden",
    ))
}

/// Reusing another host's rsa_key is forbidden. Always fail closed.
pub fn reuse_rsa_key(_from: &Path, _to: &Path) -> Result<()> {
    Err(MigrateError::fail(
        "reusing another host rsa_key is forbidden",
    ))
}

pub fn init_host_token_key(data_dir: &Path, host_id: &str) -> Result<HostTokenKey> {
    let host_id = host_id.trim();
    if host_id.is_empty() {
        return Err(MigrateError::fail("host-id must not be empty"));
    }
    fs::create_dir_all(data_dir)?;
    let priv_path = private_key_path(data_dir);
    if priv_path.exists() {
        return Err(MigrateError::fail(
            "rsa_key already exists; refusing to overwrite a host private key",
        ));
    }
    let mut rng = OsRng;
    let private = RsaPrivateKey::new(&mut rng, RSA_BITS)?;
    let public = RsaPublicKey::from(&private);
    let key_id = public_key_id(&public)?;
    let priv_pem = private.to_pkcs8_pem(LineEnding::LF)?;
    fs::write(&priv_path, priv_pem.as_bytes())?;
    fs::set_permissions(&priv_path, fs::Permissions::from_mode(0o600))?;
    let pub_pem = public.to_public_key_pem(LineEnding::LF)?;
    let pub_path = public_key_path(data_dir);
    fs::write(&pub_path, pub_pem.as_bytes())?;
    fs::set_permissions(&pub_path, fs::Permissions::from_mode(0o644))?;
    let meta = KeyMeta {
        host_id: host_id.to_string(),
        key_id: key_id.clone(),
    };
    fs::write(
        data_dir.join(RSA_KID_FILE),
        serde_json::to_string_pretty(&meta)?,
    )?;
    Ok(HostTokenKey {
        host_id: host_id.to_string(),
        key_id,
        data_dir: data_dir.to_path_buf(),
    })
}

pub fn publish_token_public_key(from_data_dir: &Path, keyring_dir: &Path) -> Result<()> {
    fs::create_dir_all(keyring_dir)?;
    let meta = load_meta(from_data_dir)?;
    let pub_pem = fs::read(public_key_path(from_data_dir))?;
    fs::write(keyring_dir.join(format!("{}.pub", meta.key_id)), pub_pem)?;
    fs::write(
        keyring_dir.join(format!("{}.kid", meta.key_id)),
        serde_json::to_vec_pretty(&meta)?,
    )?;
    Ok(())
}

pub fn sign_host_token(key: &HostTokenKey, subject: &str) -> Result<String> {
    let pem = fs::read_to_string(private_key_path(&key.data_dir))?;
    let private = RsaPrivateKey::from_pkcs8_pem(&pem)?;
    let body = TokenBody {
        host_id: key.host_id.clone(),
        key_id: key.key_id.clone(),
        subject: subject.to_string(),
    };
    let payload = serde_json::to_vec(&body)?;
    let signing_key = SigningKey::<Sha256>::new(private);
    let sig = signing_key.sign(&payload);
    Ok(format!(
        "v1.{}.{}",
        URL_SAFE_NO_PAD.encode(&payload),
        URL_SAFE_NO_PAD.encode(sig.to_bytes())
    ))
}

pub fn verify_host_token(keyring_dir: &Path, token: &str) -> Result<VerifiedToken> {
    let (payload, sig_bytes) = split_token(token)?;
    let body: TokenBody = serde_json::from_slice(&payload)?;
    let pub_path = keyring_dir.join(format!("{}.pub", body.key_id));
    if !pub_path.exists() {
        return Err(MigrateError::fail(format!(
            "keyring has no public key for key_id {}",
            body.key_id
        )));
    }
    let pub_pem = fs::read_to_string(&pub_path)?;
    let public = RsaPublicKey::from_public_key_pem(&pub_pem)?;
    let verifying_key = VerifyingKey::<Sha256>::new(public);
    let signature = Signature::try_from(sig_bytes.as_slice())
        .map_err(|e| MigrateError::fail(format!("rsa signature: {e}")))?;
    verifying_key
        .verify(&payload, &signature)
        .map_err(|e| MigrateError::fail(format!("token signature rejected: {e}")))?;
    let kid_path = keyring_dir.join(format!("{}.kid", body.key_id));
    if kid_path.exists() {
        let meta: KeyMeta = serde_json::from_slice(&fs::read(&kid_path)?)?;
        if meta.host_id != body.host_id || meta.key_id != body.key_id {
            return Err(MigrateError::fail(
                "token host_id/key_id does not match keyring metadata",
            ));
        }
    }
    Ok(VerifiedToken {
        host_id: body.host_id,
        key_id: body.key_id,
        subject: body.subject,
    })
}

fn public_key_id(public: &RsaPublicKey) -> Result<String> {
    let der = public.to_public_key_der()?;
    Ok(hex_lower(&Sha256::digest(der.as_bytes())))
}

fn load_meta(data_dir: &Path) -> Result<KeyMeta> {
    let body = fs::read(data_dir.join(RSA_KID_FILE))?;
    Ok(serde_json::from_slice(&body)?)
}

fn split_token(token: &str) -> Result<(Vec<u8>, Vec<u8>)> {
    let mut parts = token.splitn(3, '.');
    let ver = parts
        .next()
        .ok_or_else(|| MigrateError::fail("token is missing version"))?;
    if ver != "v1" {
        return Err(MigrateError::fail(format!(
            "unsupported token version {ver}"
        )));
    }
    let payload_b64 = parts
        .next()
        .ok_or_else(|| MigrateError::fail("token is missing payload"))?;
    let sig_b64 = parts
        .next()
        .ok_or_else(|| MigrateError::fail("token is missing signature"))?;
    Ok((
        URL_SAFE_NO_PAD.decode(payload_b64.as_bytes())?,
        URL_SAFE_NO_PAD.decode(sig_b64.as_bytes())?,
    ))
}
