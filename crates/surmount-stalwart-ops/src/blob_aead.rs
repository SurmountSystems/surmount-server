//! HMAC-SHA256 authenticated SHA-256 counter-mode blob encryption.
//!
//! SHA-256 follows FIPS 180-4 in this file. No extra crates.io deps.

const SHA256_BLOCK: usize = 64;
const SHA256_LEN: usize = 32;
const TAG_LEN: usize = SHA256_LEN;

const SHA256_H0: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

const ENC_LABEL: &[u8] = b"surmount-blob-enc";
const MAC_LABEL: &[u8] = b"surmount-blob-mac";

/// Algorithm name written into Carbonado blobStore JSON (lock-safe HMAC-SHA256 CTR).
pub const BLOB_AEAD_ALGORITHM: &str = "hmac-sha256-ctr";

/// Test-only blob key (lock-safe, not a live host secret).
/// Production never falls back to this. Tests set [`BLOB_KEY_ENV`] or pass
/// this key to [`encrypt`] / [`decrypt`] explicitly.
pub const TEST_BLOB_KEY: &[u8; 32] = b"surmount-test-blob-key-32-bytes!";

/// Env var that supplies the live blob key (hex or raw). Unset or empty
/// fails closed. Tests that need a key set this or pass [`TEST_BLOB_KEY`].
pub const BLOB_KEY_ENV: &str = "SURMOUNT_STALWART_BLOB_KEY";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobAeadError {
    kind: BlobAeadErrorKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlobAeadErrorKind {
    EmptyKey,
    MissingKey,
    EmptyNonce,
    CiphertextTooShort,
    TagMismatch,
}

impl BlobAeadError {
    fn empty_key() -> Self {
        Self {
            kind: BlobAeadErrorKind::EmptyKey,
        }
    }

    fn missing_key() -> Self {
        Self {
            kind: BlobAeadErrorKind::MissingKey,
        }
    }

    fn empty_nonce() -> Self {
        Self {
            kind: BlobAeadErrorKind::EmptyNonce,
        }
    }

    fn ciphertext_too_short() -> Self {
        Self {
            kind: BlobAeadErrorKind::CiphertextTooShort,
        }
    }

    fn tag_mismatch() -> Self {
        Self {
            kind: BlobAeadErrorKind::TagMismatch,
        }
    }

    pub fn is_tag_mismatch(&self) -> bool {
        self.kind == BlobAeadErrorKind::TagMismatch
    }

    pub fn is_missing_key(&self) -> bool {
        self.kind == BlobAeadErrorKind::MissingKey
    }
}

impl std::fmt::Display for BlobAeadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.kind {
            BlobAeadErrorKind::EmptyKey => write!(f, "blob aead key must not be empty"),
            BlobAeadErrorKind::MissingKey => write!(
                f,
                "{BLOB_KEY_ENV} is unset or empty (blob encrypt/decrypt fail closed)"
            ),
            BlobAeadErrorKind::EmptyNonce => write!(f, "blob aead nonce must not be empty"),
            BlobAeadErrorKind::CiphertextTooShort => {
                write!(f, "sealed blob shorter than HMAC-SHA256 tag")
            }
            BlobAeadErrorKind::TagMismatch => write!(f, "blob aead tag mismatch"),
        }
    }
}

impl std::error::Error for BlobAeadError {}

fn rotr(x: u32, n: u32) -> u32 {
    x.rotate_right(n)
}

fn ch(x: u32, y: u32, z: u32) -> u32 {
    (x & y) ^ (!x & z)
}

fn maj(x: u32, y: u32, z: u32) -> u32 {
    (x & y) ^ (x & z) ^ (y & z)
}

fn bsig0(x: u32) -> u32 {
    rotr(x, 2) ^ rotr(x, 13) ^ rotr(x, 22)
}

fn bsig1(x: u32) -> u32 {
    rotr(x, 6) ^ rotr(x, 11) ^ rotr(x, 25)
}

fn ssig0(x: u32) -> u32 {
    rotr(x, 7) ^ rotr(x, 18) ^ (x >> 3)
}

fn ssig1(x: u32) -> u32 {
    rotr(x, 17) ^ rotr(x, 19) ^ (x >> 10)
}

fn sha256_compress(state: &mut [u32; 8], block: &[u8; SHA256_BLOCK]) {
    let mut w = [0u32; 64];
    for (i, chunk) in block.chunks_exact(4).enumerate().take(16) {
        w[i] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }
    for i in 16..64 {
        w[i] = ssig1(w[i - 2])
            .wrapping_add(w[i - 7])
            .wrapping_add(ssig0(w[i - 15]))
            .wrapping_add(w[i - 16]);
    }

    let mut a = state[0];
    let mut b = state[1];
    let mut c = state[2];
    let mut d = state[3];
    let mut e = state[4];
    let mut f = state[5];
    let mut g = state[6];
    let mut h = state[7];

    for i in 0..64 {
        let t1 = h
            .wrapping_add(bsig1(e))
            .wrapping_add(ch(e, f, g))
            .wrapping_add(SHA256_K[i])
            .wrapping_add(w[i]);
        let t2 = bsig0(a).wrapping_add(maj(a, b, c));
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }

    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
    state[5] = state[5].wrapping_add(f);
    state[6] = state[6].wrapping_add(g);
    state[7] = state[7].wrapping_add(h);
}

/// FIPS 180-4 SHA-256.
pub fn sha256(msg: &[u8]) -> [u8; SHA256_LEN] {
    let mut state = SHA256_H0;
    let bit_len = (msg.len() as u64).saturating_mul(8);
    let mut offset = 0usize;
    while offset + SHA256_BLOCK <= msg.len() {
        let mut block = [0u8; SHA256_BLOCK];
        block.copy_from_slice(&msg[offset..offset + SHA256_BLOCK]);
        sha256_compress(&mut state, &block);
        offset += SHA256_BLOCK;
    }

    let mut last = [0u8; SHA256_BLOCK];
    let rem = msg.len() - offset;
    last[..rem].copy_from_slice(&msg[offset..]);
    last[rem] = 0x80;
    if rem >= 56 {
        sha256_compress(&mut state, &last);
        last = [0u8; SHA256_BLOCK];
    }
    last[56..].copy_from_slice(&bit_len.to_be_bytes());
    sha256_compress(&mut state, &last);

    let mut out = [0u8; SHA256_LEN];
    for (i, word) in state.iter().enumerate() {
        let bytes = word.to_be_bytes();
        out[i * 4..i * 4 + 4].copy_from_slice(&bytes);
    }
    out
}

/// RFC 2104 HMAC-SHA256.
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; SHA256_LEN] {
    let mut k_pad = [0u8; SHA256_BLOCK];
    if key.len() > SHA256_BLOCK {
        let hashed = sha256(key);
        k_pad[..SHA256_LEN].copy_from_slice(&hashed);
    } else {
        k_pad[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0u8; SHA256_BLOCK];
    let mut opad = [0u8; SHA256_BLOCK];
    for i in 0..SHA256_BLOCK {
        ipad[i] = k_pad[i] ^ 0x36;
        opad[i] = k_pad[i] ^ 0x5c;
    }

    let mut inner = Vec::with_capacity(SHA256_BLOCK + data.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(data);
    let inner_hash = sha256(&inner);

    let mut outer = [0u8; SHA256_BLOCK + SHA256_LEN];
    outer[..SHA256_BLOCK].copy_from_slice(&opad);
    outer[SHA256_BLOCK..].copy_from_slice(&inner_hash);
    sha256(&outer)
}

fn derive_enc_key(key: &[u8]) -> [u8; SHA256_LEN] {
    hmac_sha256(key, ENC_LABEL)
}

fn derive_mac_key(key: &[u8]) -> [u8; SHA256_LEN] {
    hmac_sha256(key, MAC_LABEL)
}

fn xor_keystream(enc_key: &[u8; SHA256_LEN], nonce: &[u8], buf: &mut [u8]) {
    let mut counter: u64 = 0;
    let mut offset = 0usize;
    while offset < buf.len() {
        let mut ctr_msg = Vec::with_capacity(nonce.len() + 8);
        ctr_msg.extend_from_slice(nonce);
        ctr_msg.extend_from_slice(&counter.to_be_bytes());
        let block = hmac_sha256(enc_key, &ctr_msg);
        let n = (buf.len() - offset).min(SHA256_LEN);
        for i in 0..n {
            buf[offset + i] ^= block[i];
        }
        offset += n;
        counter = counter.wrapping_add(1);
    }
}

fn mac_input(nonce: &[u8], ciphertext: &[u8]) -> Vec<u8> {
    let mut mac = Vec::with_capacity(nonce.len() + ciphertext.len());
    mac.extend_from_slice(nonce);
    mac.extend_from_slice(ciphertext);
    mac
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut acc = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        acc |= x ^ y;
    }
    acc == 0
}

/// Encrypt `plaintext` under HMAC-SHA256 CTR. Returns `ciphertext || tag`.
/// Ciphertext bytes differ from plaintext when either is non-empty.
pub fn encrypt(key: &[u8], nonce: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, BlobAeadError> {
    if key.is_empty() {
        return Err(BlobAeadError::empty_key());
    }
    if nonce.is_empty() {
        return Err(BlobAeadError::empty_nonce());
    }
    let enc_key = derive_enc_key(key);
    let mac_key = derive_mac_key(key);
    let mut ciphertext = plaintext.to_vec();
    xor_keystream(&enc_key, nonce, &mut ciphertext);
    let tag = hmac_sha256(&mac_key, &mac_input(nonce, &ciphertext));
    let mut sealed = ciphertext;
    sealed.extend_from_slice(&tag);
    Ok(sealed)
}

/// Decrypt `ciphertext || tag`. Fails closed on a bad tag.
pub fn decrypt(key: &[u8], nonce: &[u8], sealed: &[u8]) -> Result<Vec<u8>, BlobAeadError> {
    if key.is_empty() {
        return Err(BlobAeadError::empty_key());
    }
    if nonce.is_empty() {
        return Err(BlobAeadError::empty_nonce());
    }
    if sealed.len() < TAG_LEN {
        return Err(BlobAeadError::ciphertext_too_short());
    }
    let (ciphertext, tag) = sealed.split_at(sealed.len() - TAG_LEN);
    let enc_key = derive_enc_key(key);
    let mac_key = derive_mac_key(key);
    let expected = hmac_sha256(&mac_key, &mac_input(nonce, ciphertext));
    if !ct_eq(tag, &expected) {
        return Err(BlobAeadError::tag_mismatch());
    }
    let mut plaintext = ciphertext.to_vec();
    xor_keystream(&enc_key, nonce, &mut plaintext);
    Ok(plaintext)
}

/// Resolve the blob key from `SURMOUNT_STALWART_BLOB_KEY`.
/// Fails closed when unset or empty. Never falls back to [`TEST_BLOB_KEY`].
pub fn blob_key_from_env() -> Result<Vec<u8>, BlobAeadError> {
    match std::env::var(BLOB_KEY_ENV) {
        Ok(value) if !value.is_empty() => {
            let key = decode_blob_key(&value);
            if key.is_empty() {
                Err(BlobAeadError::missing_key())
            } else {
                Ok(key)
            }
        }
        _ => Err(BlobAeadError::missing_key()),
    }
}

fn decode_blob_key(value: &str) -> Vec<u8> {
    let trimmed = value.trim();
    if trimmed.len() % 2 == 0 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        let mut out = Vec::with_capacity(trimmed.len() / 2);
        let bytes = trimmed.as_bytes();
        let mut i = 0;
        while i + 1 < bytes.len() {
            let hi = hex_nibble(bytes[i]);
            let lo = hex_nibble(bytes[i + 1]);
            out.push((hi << 4) | lo);
            i += 2;
        }
        if !out.is_empty() {
            return out;
        }
    }
    trimmed.as_bytes().to_vec()
}

fn hex_nibble(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static BLOB_KEY_ENV_LOCK: Mutex<()> = Mutex::new(());

    struct BlobKeyEnvGuard {
        prev: Option<String>,
    }

    impl BlobKeyEnvGuard {
        fn lock() -> std::sync::MutexGuard<'static, ()> {
            BLOB_KEY_ENV_LOCK
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
        }

        fn unset() -> (std::sync::MutexGuard<'static, ()>, Self) {
            let lock = Self::lock();
            let prev = std::env::var(BLOB_KEY_ENV).ok();
            // SAFETY: BLOB_KEY_ENV_LOCK is held for this process-global env key.
            unsafe {
                std::env::remove_var(BLOB_KEY_ENV);
            }
            (lock, Self { prev })
        }

        fn empty() -> (std::sync::MutexGuard<'static, ()>, Self) {
            let lock = Self::lock();
            let prev = std::env::var(BLOB_KEY_ENV).ok();
            // SAFETY: BLOB_KEY_ENV_LOCK is held for this process-global env key.
            unsafe {
                std::env::set_var(BLOB_KEY_ENV, "");
            }
            (lock, Self { prev })
        }
    }

    impl Drop for BlobKeyEnvGuard {
        fn drop(&mut self) {
            // SAFETY: BLOB_KEY_ENV_LOCK is held by the caller that constructed this guard.
            unsafe {
                match self.prev.take() {
                    Some(value) => std::env::set_var(BLOB_KEY_ENV, value),
                    None => std::env::remove_var(BLOB_KEY_ENV),
                }
            }
        }
    }

    #[test]
    fn sha256_empty_fips_vector() {
        let digest = sha256(b"");
        let expected = [
            0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14, 0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f,
            0xb9, 0x24, 0x27, 0xae, 0x41, 0xe4, 0x64, 0x9b, 0x93, 0x4c, 0xa4, 0x95, 0x99, 0x1b,
            0x78, 0x52, 0xb8, 0x55,
        ];
        assert_eq!(digest, expected);
    }

    #[test]
    fn sha256_abc_fips_vector() {
        let digest = sha256(b"abc");
        let expected = [
            0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
            0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
            0xf2, 0x00, 0x15, 0xad,
        ];
        assert_eq!(digest, expected);
    }

    #[test]
    fn hmac_sha256_rfc4231_case_1() {
        let key = [0x0b; 20];
        let data = b"Hi There";
        let mac = hmac_sha256(&key, data);
        let expected = [
            0xb0, 0x34, 0x4c, 0x61, 0xd8, 0xdb, 0x38, 0x53, 0x5c, 0xa8, 0xaf, 0xce, 0xaf, 0x0b,
            0xf1, 0x2b, 0x88, 0x1d, 0xc2, 0x00, 0xc9, 0x83, 0x3d, 0xa7, 0x26, 0xe9, 0x37, 0x6c,
            0x2e, 0x32, 0xcf, 0xf7,
        ];
        assert_eq!(mac, expected);
    }

    #[test]
    fn known_vector_roundtrip_and_wrong_key_fails() {
        let key = TEST_BLOB_KEY;
        let nonce = b"known-vector-nonce-16";
        let plaintext = b"body-id1-bytes";
        let sealed = encrypt(key, nonce, plaintext).expect("encrypt");
        assert_ne!(&sealed[..plaintext.len()], plaintext.as_slice());
        let restored = decrypt(key, nonce, &sealed).expect("decrypt");
        assert_eq!(restored, plaintext);

        let wrong = b"wrong-test-blob-key-32-bytes!!!";
        let err = decrypt(wrong, nonce, &sealed).expect_err("wrong key");
        assert!(err.is_tag_mismatch());
    }

    #[test]
    fn empty_plaintext_still_carries_tag() {
        let sealed = encrypt(TEST_BLOB_KEY, b"n", b"").expect("encrypt empty");
        assert_eq!(sealed.len(), TAG_LEN);
        let restored = decrypt(TEST_BLOB_KEY, b"n", &sealed).expect("decrypt empty");
        assert!(restored.is_empty());
    }

    #[test]
    fn blob_key_from_env_unset_fails_closed() {
        let (_lock, _env) = BlobKeyEnvGuard::unset();
        let err = blob_key_from_env().expect_err(
            "blob_key_from_env must fail closed when SURMOUNT_STALWART_BLOB_KEY is unset",
        );
        assert!(err.is_missing_key());
        assert!(
            err.to_string().contains(BLOB_KEY_ENV),
            "fail-closed error must name {BLOB_KEY_ENV}: {err}"
        );
        assert!(
            !err.to_string()
                .contains(std::str::from_utf8(TEST_BLOB_KEY).expect("TEST_BLOB_KEY is UTF-8")),
            "fail-closed error must not mention TEST_BLOB_KEY"
        );
    }

    #[test]
    fn blob_key_from_env_empty_fails_closed() {
        let (_lock, _env) = BlobKeyEnvGuard::empty();
        let err = blob_key_from_env().expect_err(
            "blob_key_from_env must fail closed when SURMOUNT_STALWART_BLOB_KEY is empty",
        );
        assert!(err.is_missing_key());
        assert!(
            err.to_string().contains(BLOB_KEY_ENV),
            "fail-closed error must name {BLOB_KEY_ENV}: {err}"
        );
    }
}
