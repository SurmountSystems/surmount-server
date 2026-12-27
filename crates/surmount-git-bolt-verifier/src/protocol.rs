use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;
pub const VERIFY_SOCKET_PATH: &str = "/run/surmount-git-bolt/verify.sock";
pub const READ_SOCKET_PATH: &str = "/run/surmount-git-bolt/read.sock";
pub const GIT_BOLT_PIN: &str = "a0e48ca07e2f36365f30993f47318be90508fc1b";
pub const GIT_MIN_MAJOR: u32 = 2;
pub const GIT_MIN_MINOR: u32 = 54;
pub const ZERO_OID: &str = "0000000000000000000000000000000000000000";
pub const CARBONADO_NAMESPACE: &str = "gitbolt";
pub const PG_SCHEMA: &str = "gitbolt";
pub const RECEIPT_MAC_CONTEXT: &[u8] = b"surmount-git-bolt-receipt-v1";
pub const RECEIPT_KEY_FILE_ENV: &str = "SURMOUNT_GIT_BOLT_RECEIPT_KEY_FILE";
/// Leftover-deprecated. Unused in production Config load.
pub const RECEIPT_KEY_ENV_DEPRECATED: &str = "SURMOUNT_GIT_BOLT_RECEIPT_KEY";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifyRequest {
    pub version: u32,
    pub rid: String,
    pub quarantine_id: String,
    pub ref_name: String,
    pub old_oid: String,
    pub new_oid: String,
}

impl VerifyRequest {
    pub fn to_json_line(&self) -> Result<String, serde_json::Error> {
        let mut line = serde_json::to_string(self)?;
        line.push('\n');
        Ok(line)
    }

    pub fn is_protocol_ok(&self) -> bool {
        self.version == PROTOCOL_VERSION
            && !self.rid.is_empty()
            && !self.quarantine_id.is_empty()
            && !self.ref_name.is_empty()
            && is_oid(&self.old_oid)
            && is_oid(&self.new_oid)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifyReceipt {
    pub version: u32,
    pub ok: bool,
    pub receipt_id: String,
    pub rid: String,
    pub ref_name: String,
    pub old_oid: String,
    pub new_oid: String,
    pub canonical_digest: String,
    pub epoch: u64,
    pub host: String,
    pub signature: String,
}

impl VerifyReceipt {
    pub fn matches_request(&self, req: &VerifyRequest) -> bool {
        self.version == PROTOCOL_VERSION
            && self.version == req.version
            && self.ok
            && self.rid == req.rid
            && self.ref_name == req.ref_name
            && self.old_oid == req.old_oid
            && self.new_oid == req.new_oid
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifyFailure {
    pub version: u32,
    pub ok: bool,
    pub error: String,
}

impl VerifyFailure {
    pub fn new(error: impl Into<String>) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            ok: false,
            error: error.into(),
        }
    }

    pub fn to_json_line(&self) -> Result<String, serde_json::Error> {
        let mut line = serde_json::to_string(self)?;
        line.push('\n');
        Ok(line)
    }
}

pub fn is_oid(text: &str) -> bool {
    (text.len() == 40 || text.len() == 64) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn parse_git_version(text: &str) -> Option<(u32, u32, u32)> {
    let trimmed = text.trim();
    let rest = trimmed
        .strip_prefix("git version ")
        .or_else(|| trimmed.strip_prefix("git "))
        .unwrap_or(trimmed);
    let mut nums = rest
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty());
    let major = nums.next()?.parse().ok()?;
    let minor = nums.next()?.parse().ok()?;
    let patch = nums.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    Some((major, minor, patch))
}

pub fn git_closure_meets_min(version_text: &str) -> bool {
    match parse_git_version(version_text) {
        Some((maj, min, _)) => {
            maj > GIT_MIN_MAJOR || (maj == GIT_MIN_MAJOR && min >= GIT_MIN_MINOR)
        }
        None => false,
    }
}

pub fn receipt_mac_key_from_bytes(bytes: &[u8]) -> [u8; 32] {
    *blake3::hash(bytes).as_bytes()
}

pub fn sign_receipt_fields(
    key: &[u8; 32],
    rid: &str,
    ref_name: &str,
    old_oid: &str,
    new_oid: &str,
    receipt_id: &str,
    canonical_digest: &str,
    epoch: u64,
    host: &str,
) -> String {
    let mut hasher = blake3::Hasher::new_keyed(key);
    hasher.update(RECEIPT_MAC_CONTEXT);
    hasher.update(rid.as_bytes());
    hasher.update(&[0]);
    hasher.update(ref_name.as_bytes());
    hasher.update(&[0]);
    hasher.update(old_oid.as_bytes());
    hasher.update(&[0]);
    hasher.update(new_oid.as_bytes());
    hasher.update(&[0]);
    hasher.update(receipt_id.as_bytes());
    hasher.update(&[0]);
    hasher.update(canonical_digest.as_bytes());
    hasher.update(&[0]);
    hasher.update(&epoch.to_le_bytes());
    hasher.update(&[0]);
    hasher.update(host.as_bytes());
    hasher.finalize().to_hex().to_string()
}

pub fn receipt_signature_ok(receipt: &VerifyReceipt, key: &[u8; 32]) -> bool {
    let expected = sign_receipt_fields(
        key,
        &receipt.rid,
        &receipt.ref_name,
        &receipt.old_oid,
        &receipt.new_oid,
        &receipt.receipt_id,
        &receipt.canonical_digest,
        receipt.epoch,
        &receipt.host,
    );
    expected == receipt.signature
}
