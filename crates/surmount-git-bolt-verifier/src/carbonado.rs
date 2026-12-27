use crate::protocol::CARBONADO_NAMESPACE;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// 14-byte envelope magic. Full hybrid wraps live in `surmount-carbonado`.
pub const ENVELOPE_MAGIC: &[u8; 14] = b"SURMOUNT-COBJ1";
pub const ENVELOPE_VERSION: u8 = 1;

/// Git OID, git-bolt canonical digest, and Carbonado ciphertext BLAKE3 stay distinct.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoltBlobIds {
    pub git_oid: String,
    pub canonical_digest: String,
    pub ciphertext_blake3: String,
    pub namespace: String,
}

impl BoltBlobIds {
    pub fn distinct(&self) -> bool {
        !self.git_oid.is_empty()
            && !self.canonical_digest.is_empty()
            && !self.ciphertext_blake3.is_empty()
            && self.git_oid != self.canonical_digest
            && self.git_oid != self.ciphertext_blake3
            && self.canonical_digest != self.ciphertext_blake3
            && self.namespace == CARBONADO_NAMESPACE
    }
}

pub fn ciphertext_blake3_hex(ciphertext: &[u8]) -> String {
    blake3::hash(ciphertext).to_hex().to_string()
}

pub fn carbonado_blob_integrity(ciphertext: &[u8], claimed_hex: &str) -> bool {
    ciphertext_blake3_hex(ciphertext) == claimed_hex
}

pub fn envelope_magic_ok(bytes: &[u8]) -> bool {
    bytes.starts_with(ENVELOPE_MAGIC)
}

/// SURMOUNT-COBJ1 envelope: magic, version, namespace, git oid, canonical
/// digest, then payload. Ciphertext BLAKE3 is of this envelope.
pub fn encode_cobj1_envelope(
    namespace: &str,
    git_oid: &str,
    canonical_digest: &str,
    payload: &[u8],
) -> Vec<u8> {
    let mut out = Vec::from(ENVELOPE_MAGIC.as_slice());
    out.push(ENVELOPE_VERSION);
    write_u16(&mut out, namespace.len());
    out.extend_from_slice(namespace.as_bytes());
    write_u16(&mut out, git_oid.len());
    out.extend_from_slice(git_oid.as_bytes());
    write_u16(&mut out, canonical_digest.len());
    out.extend_from_slice(canonical_digest.as_bytes());
    write_u32(&mut out, payload.len());
    out.extend_from_slice(payload);
    out
}

fn write_u16(out: &mut Vec<u8>, n: usize) {
    let n = u16::try_from(n).unwrap_or(u16::MAX);
    out.extend_from_slice(&n.to_le_bytes());
}

fn write_u32(out: &mut Vec<u8>, n: usize) {
    let n = u32::try_from(n).unwrap_or(u32::MAX);
    out.extend_from_slice(&n.to_le_bytes());
}

pub fn plan_blob_ids(git_oid: &str, canonical_digest: &str, envelope: &[u8]) -> BoltBlobIds {
    BoltBlobIds {
        git_oid: git_oid.to_string(),
        canonical_digest: canonical_digest.to_string(),
        ciphertext_blake3: ciphertext_blake3_hex(envelope),
        namespace: CARBONADO_NAMESPACE.to_string(),
    }
}

/// Writes SURMOUNT-COBJ1 envelopes under Carbonado namespace `gitbolt`.
#[derive(Debug, Clone)]
pub struct CarbonadoReceiptWriter {
    pub namespace: String,
    pub root: PathBuf,
}

impl CarbonadoReceiptWriter {
    pub fn gitbolt(root: impl Into<PathBuf>) -> Self {
        Self {
            namespace: CARBONADO_NAMESPACE.to_string(),
            root: root.into(),
        }
    }

    pub fn put(&self, ids: &BoltBlobIds, envelope: &[u8]) -> io::Result<PathBuf> {
        if self.namespace != CARBONADO_NAMESPACE {
            return Err(io::Error::other("carbonado namespace must be gitbolt"));
        }
        if !envelope_magic_ok(envelope) {
            return Err(io::Error::other("envelope must start with SURMOUNT-COBJ1"));
        }
        if !carbonado_blob_integrity(envelope, &ids.ciphertext_blake3) {
            return Err(io::Error::other("ciphertext BLAKE3 mismatch"));
        }
        if !ids.distinct() {
            return Err(io::Error::other(
                "git oid, canonical digest, and ciphertext BLAKE3 must be distinct",
            ));
        }
        let dir = self.root.join(&self.namespace);
        fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}.cobj", ids.ciphertext_blake3));
        let tmp = path.with_extension("cobj.tmp");
        fs::write(&tmp, envelope)?;
        fs::rename(&tmp, &path)?;
        Ok(path)
    }

    pub fn get(&self, ciphertext_blake3: &str) -> io::Result<Vec<u8>> {
        fs::read(
            self.root
                .join(&self.namespace)
                .join(format!("{ciphertext_blake3}.cobj")),
        )
    }
}

pub fn carbonado_namespace_dir(root: &Path) -> PathBuf {
    root.join(CARBONADO_NAMESPACE)
}
