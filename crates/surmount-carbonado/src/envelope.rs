//! SURMOUNT-COBJ1 envelope: per-object carbonado body plus hybrid key wraps.

use chacha20poly1305::{
    ChaCha20Poly1305, Nonce,
    aead::{Aead, KeyInit, Payload},
};
use ed25519_dalek::{Signature, Signer, Verifier, VerifyingKey};
use fips203::ml_kem_768::{self, CT_LEN, DK_LEN, EK_LEN};
use fips203::traits::{Decaps, Encaps, SerDes};
use hkdf::Hkdf;
use sha2::Sha512;
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroize;

use crate::{HostPublic, HostSecret, ObjectKind, StoreError};

/// Live objects use format 15 (zstd + AES-256-CTR + HMAC-SHA-512 + Bao + 4/8 FEC).
pub const FORMAT_C15: u8 = 15;
/// zstd compression level for live objects (Heartwood §3.6).
pub const LIVE_ZSTD_LEVEL: i32 = 3;
/// zstd compression level for backup copies (Heartwood §3.6).
pub const BACKUP_ZSTD_LEVEL: i32 = 20;
/// In-memory encode/decode cap. Larger objects stream (Heartwood T1).
pub const MAX_IN_MEMORY_OBJECT: usize = 16 * 1024 * 1024;

/// Metadata bound into envelope AAD and the signed prefix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectMeta {
    pub namespace: String,
    pub kind: ObjectKind,
    pub writer_host: String,
    pub epoch: u64,
}

/// 14-byte envelope magic.
pub const ENVELOPE_MAGIC: &[u8; 14] = b"SURMOUNT-COBJ1";
/// Envelope format version byte.
pub const ENVELOPE_VERSION: u8 = 1;

const SIG_LEN: usize = 64;
const WRAP_NONCE_LEN: usize = 12;
const CONTENT_KEY_LEN: usize = 32;
const WRAP_CT_LEN: usize = CONTENT_KEY_LEN + 16;
const WRAP_INFO: &[u8] = b"SURMOUNT-COBJ1 wrap ChaCha20-Poly1305";

/// Sealed object bytes plus carbonado content-address fields.
#[derive(Clone, Debug)]
pub struct SealedObject {
    /// Full SURMOUNT-COBJ1 envelope (header, wraps, carbonado body, signature).
    pub bytes: Vec<u8>,
    /// Bao root of the inner carbonado archive.
    pub bao_root: [u8; 32],
    /// BLAKE3 of the inner carbonado archive (content-address).
    pub ciphertext_blake3: [u8; 32],
    /// Carbonado padding length.
    pub padding_len: u32,
    /// Carbonado format bitmask (15 for live objects).
    pub format: u8,
    /// Carbonado chunk length.
    pub chunk_len: u32,
    /// Carbonado output length.
    pub output_len: u32,
    /// Verifiable encoded length.
    pub bytes_verifiable: u32,
    /// Real encode stats from carbonado encode. Repair uses this, never a dummy.
    encode_info: carbonado::structs::EncodeInfo,
    carbonado_start: usize,
    carbonado_end: usize,
}

impl SealedObject {
    /// Byte range of the inner carbonado archive inside [`Self::bytes`].
    pub fn carbonado_body_range(&self) -> std::ops::Range<usize> {
        self.carbonado_start..self.carbonado_end
    }

    /// Mutable view of the inner carbonado archive (FEC nick tests).
    pub fn carbonado_body_mut(&mut self) -> &mut [u8] {
        &mut self.bytes[self.carbonado_start..self.carbonado_end]
    }

    /// Rebuild from durable envelope bytes. Verifies the signature and the
    /// signed carbonado body hash. Repair of nicked in-memory objects uses
    /// [`decode`], not this constructor.
    pub fn from_envelope_bytes(bytes: Vec<u8>) -> Result<Self, StoreError> {
        from_envelope_bytes_inner(bytes, true)
    }
}

fn from_envelope_bytes_inner(
    bytes: Vec<u8>,
    check_body_hash: bool,
) -> Result<SealedObject, StoreError> {
    let parsed = parse_envelope(&bytes)?;
    verify_signature(parsed.signed_prefix, parsed.writer_vk, parsed.signature)?;
    if check_body_hash {
        let got: [u8; 32] = blake3::hash(parsed.carbonado).into();
        if got != parsed.claimed_ciphertext_blake3 {
            return Err(StoreError::Tamper("carbonado body hash".into()));
        }
    }
    let carbonado_start = parsed.carbonado_start;
    let carbonado_end = carbonado_start + parsed.carbonado.len();
    let encode_info = encode_info_from_prefix(
        parsed.padding_len,
        parsed.chunk_len,
        parsed.output_len,
        parsed.bytes_verifiable,
    );
    Ok(SealedObject {
        bao_root: parsed.bao_root,
        ciphertext_blake3: parsed.claimed_ciphertext_blake3,
        padding_len: parsed.padding_len,
        format: parsed.format,
        chunk_len: parsed.chunk_len,
        output_len: parsed.output_len,
        bytes_verifiable: parsed.bytes_verifiable,
        encode_info,
        carbonado_start,
        carbonado_end,
        bytes,
    })
}

/// Encode `payload` as a SURMOUNT-COBJ1 envelope for `recipients` (live zstd 3).
pub fn encode(
    payload: &[u8],
    recipients: &[HostPublic],
    signer: &HostSecret,
    meta: &ObjectMeta,
) -> Result<SealedObject, StoreError> {
    encode_with_level(payload, recipients, signer, meta, LIVE_ZSTD_LEVEL)
}

/// Encode with an explicit zstd level (live 3, backup 20).
pub fn encode_with_level(
    payload: &[u8],
    recipients: &[HostPublic],
    signer: &HostSecret,
    meta: &ObjectMeta,
    zstd_level: i32,
) -> Result<SealedObject, StoreError> {
    if payload.len() > MAX_IN_MEMORY_OBJECT {
        return Err(StoreError::TooLarge(payload.len()));
    }
    if recipients.is_empty() {
        return Err(StoreError::Envelope("empty recipient list".into()));
    }

    let mut content_key = [0u8; CONTENT_KEY_LEN];
    fill_nonzero_key(&mut content_key)?;

    let zstd = carbonado::ZstdEncode::level(zstd_level);
    let (carbonado_body, info) =
        carbonado::file::encode_with_zstd(&content_key, payload, FORMAT_C15, None, &zstd)
            .map_err(|e| StoreError::Carbonado(e.to_string()))?;

    let bao_root = bao_root_from_headered(&carbonado_body)?;
    let ciphertext_blake3: [u8; 32] = blake3::hash(&carbonado_body).into();
    let writer = signer.public();
    let aad_common = wrap_aad(meta);

    let mut wraps = Vec::with_capacity(recipients.len());
    for r in recipients {
        wraps.push(wrap_content_key(&content_key, r, &aad_common)?);
    }
    content_key.zeroize();

    let mut prefix = Vec::new();
    prefix.extend_from_slice(ENVELOPE_MAGIC);
    prefix.push(ENVELOPE_VERSION);
    prefix.push(FORMAT_C15);
    prefix.extend_from_slice(&info.padding_len.to_le_bytes());
    prefix.extend_from_slice(&info.chunk_len.to_le_bytes());
    prefix.extend_from_slice(&info.output_len.to_le_bytes());
    prefix.extend_from_slice(&info.bytes_verifiable.to_le_bytes());
    prefix.extend_from_slice(&(recipients.len() as u16).to_le_bytes());
    prefix.extend_from_slice(&meta.epoch.to_le_bytes());
    prefix.push(meta.kind.as_u8());
    write_len_prefixed(&mut prefix, meta.namespace.as_bytes())?;
    write_len_prefixed(&mut prefix, meta.writer_host.as_bytes())?;
    prefix.extend_from_slice(&writer.key_id);
    prefix.extend_from_slice(writer.ed25519_vk());
    prefix.extend_from_slice(&bao_root);
    prefix.extend_from_slice(&ciphertext_blake3);
    for w in &wraps {
        prefix.extend_from_slice(&w.key_id);
        write_len_prefixed(&mut prefix, w.host.as_bytes())?;
        prefix.extend_from_slice(&w.mlkem_ct);
        prefix.extend_from_slice(&w.x25519_eph);
        prefix.extend_from_slice(&w.nonce);
        prefix.extend_from_slice(&w.wrap_ct);
    }
    prefix.extend_from_slice(&(carbonado_body.len() as u32).to_le_bytes());

    let carbonado_start = prefix.len();
    let sig = signer.signing_key().sign(&prefix);
    let mut bytes = prefix;
    bytes.extend_from_slice(&carbonado_body);
    let carbonado_end = bytes.len();
    bytes.extend_from_slice(&sig.to_bytes());

    Ok(SealedObject {
        bytes,
        bao_root,
        ciphertext_blake3,
        padding_len: info.padding_len,
        format: FORMAT_C15,
        chunk_len: info.chunk_len,
        output_len: info.output_len,
        bytes_verifiable: info.bytes_verifiable,
        encode_info: info,
        carbonado_start,
        carbonado_end,
    })
}

/// Decode a SURMOUNT-COBJ1 envelope for `recipient`.
pub fn decode(sealed: &SealedObject, recipient: &HostSecret) -> Result<Vec<u8>, StoreError> {
    decode_with_encode_info(&sealed.bytes, recipient, Some(&sealed.encode_info))
}

/// Decode raw envelope bytes for `recipient`.
pub fn decode_bytes(bytes: &[u8], recipient: &HostSecret) -> Result<Vec<u8>, StoreError> {
    decode_with_encode_info(bytes, recipient, None)
}

fn decode_with_encode_info(
    bytes: &[u8],
    recipient: &HostSecret,
    encode_info: Option<&carbonado::structs::EncodeInfo>,
) -> Result<Vec<u8>, StoreError> {
    let parsed = parse_envelope(bytes)?;
    verify_signature(parsed.signed_prefix, parsed.writer_vk, parsed.signature)?;

    // Raw envelope bytes (CLI/disk): body must match the signed BLAKE3.
    // In-memory decode with encode_info is the FEC repair path and may nick the body.
    if encode_info.is_none() {
        let got: [u8; 32] = blake3::hash(parsed.carbonado).into();
        if got != parsed.claimed_ciphertext_blake3 {
            return Err(StoreError::Tamper("carbonado body hash".into()));
        }
    }

    let wrap = parsed
        .wraps
        .iter()
        .find(|w| w.key_id == recipient.public().key_id)
        .ok_or_else(|| StoreError::Envelope("recipient has no wrap".into()))?;

    let aad = wrap_aad(&parsed.meta);
    let mut content_key = unwrap_content_key(wrap, recipient, &aad)?;
    if content_key.iter().all(|&b| b == 0) {
        content_key.zeroize();
        return Err(StoreError::Envelope("all-zero content key refused".into()));
    }

    // Repair sizes come from carbonado encode, stored on SealedObject, or from
    // the signed envelope prefix written at encode time. Never dummy lengths.
    let owned_info;
    let info = match encode_info {
        Some(info) => info,
        None => {
            owned_info = encode_info_from_prefix(
                parsed.padding_len,
                parsed.chunk_len,
                parsed.output_len,
                parsed.bytes_verifiable,
            );
            &owned_info
        }
    };
    let plain = decode_carbonado_payload(
        &content_key,
        parsed.carbonado,
        &parsed.bao_root,
        parsed.format,
        info,
    );
    content_key.zeroize();
    plain
}

/// Verify envelope magic, signature, and signed carbonado body hash. No decrypt.
pub fn verify_envelope(bytes: &[u8]) -> Result<[u8; 32], StoreError> {
    let sealed = SealedObject::from_envelope_bytes(bytes.to_vec())?;
    Ok(sealed.ciphertext_blake3)
}

/// Scrub the inner carbonado archive. Pristine objects are Ok.
pub fn scrub_envelope(bytes: &[u8]) -> Result<(), StoreError> {
    let sealed = from_envelope_bytes_inner(bytes.to_vec(), false)?;
    let body = &sealed.bytes[sealed.carbonado_start..sealed.carbonado_end];
    let header_len = carbonado::file::Header::LEN;
    if body.len() < header_len {
        return Err(StoreError::Carbonado("carbonado body too short".into()));
    }
    let inboard = &body[header_len..];
    match carbonado::scrub(
        inboard,
        &sealed.bao_root,
        &sealed.encode_info,
        sealed.format,
    ) {
        Ok(_) => Ok(()),
        Err(carbonado::error::CarbonadoError::UnnecessaryScrub) => Ok(()),
        Err(e) => Err(StoreError::Carbonado(format!("scrub: {e}"))),
    }
}

/// Decode a headered carbonado 0.7.2 v2 archive (G9 golden path).
pub fn decode_existing_v2(master_key: &[u8], encoded: &[u8]) -> Result<Vec<u8>, StoreError> {
    carbonado::file::decode(master_key, encoded)
        .map(|(_, pt)| pt)
        .map_err(|e| StoreError::Carbonado(e.to_string()))
}

/// XOR one Reed-Solomon data leaf in the inboard body. Returns the nicked byte index.
pub fn nick_one_fec_data_leaf(sealed: &mut SealedObject) -> Result<usize, StoreError> {
    let header_len = carbonado::file::Header::LEN;
    let range = sealed.carbonado_body_range();
    if range.len() < header_len + 8 {
        return Err(StoreError::Carbonado(
            "carbonado body too short to nick a FEC leaf".into(),
        ));
    }
    let inboard_off = range.start + header_len;
    let inboard_len = range.end - inboard_off;
    let inboard = sealed.bytes[inboard_off..range.end].to_vec();
    let leaves = carbonado::stream::inboard_leaf_data_ranges(&inboard)
        .map_err(|e| StoreError::Carbonado(e.to_string()))?;
    for (i, leaf) in leaves.iter().enumerate() {
        if leaf.is_empty() {
            continue;
        }
        let (_, symbol) = carbonado::stream::leaf_index_to_stripe_symbol(i as u32);
        if (symbol as usize) < carbonado::constants::FEC_K {
            let abs = inboard_off + leaf.start;
            let end = inboard_off + leaf.end;
            if end > sealed.bytes.len() || abs >= end {
                continue;
            }
            for b in &mut sealed.bytes[abs..end] {
                *b ^= 0xff;
            }
            let _ = inboard_len;
            return Ok(abs);
        }
    }
    Err(StoreError::Carbonado(
        "no FEC data leaf found to nick".into(),
    ))
}

struct RecipientWrap {
    key_id: [u8; 32],
    host: String,
    mlkem_ct: [u8; CT_LEN],
    x25519_eph: [u8; 32],
    nonce: [u8; WRAP_NONCE_LEN],
    wrap_ct: Vec<u8>,
}

struct ParsedWrap<'a> {
    key_id: [u8; 32],
    mlkem_ct: &'a [u8],
    x25519_eph: [u8; 32],
    nonce: [u8; WRAP_NONCE_LEN],
    wrap_ct: &'a [u8],
}

struct ParsedEnvelope<'a> {
    format: u8,
    padding_len: u32,
    chunk_len: u32,
    output_len: u32,
    bytes_verifiable: u32,
    meta: ObjectMeta,
    writer_vk: &'a [u8; 32],
    bao_root: [u8; 32],
    claimed_ciphertext_blake3: [u8; 32],
    wraps: Vec<ParsedWrap<'a>>,
    carbonado: &'a [u8],
    carbonado_start: usize,
    signed_prefix: &'a [u8],
    signature: &'a [u8; SIG_LEN],
}

fn parse_envelope(bytes: &[u8]) -> Result<ParsedEnvelope<'_>, StoreError> {
    if bytes.len() < ENVELOPE_MAGIC.len() + 1 + SIG_LEN {
        return Err(StoreError::Tamper("envelope truncated".into()));
    }
    if !bytes.starts_with(ENVELOPE_MAGIC) {
        return Err(StoreError::Tamper("bad envelope magic".into()));
    }
    let sig_off = bytes.len() - SIG_LEN;
    let signature: &[u8; SIG_LEN] = bytes[sig_off..]
        .try_into()
        .map_err(|_| StoreError::Tamper("signature".into()))?;
    let mut cur = &bytes[..sig_off];
    let _magic = take(&mut cur, ENVELOPE_MAGIC.len())?;
    let version = take_u8(&mut cur)?;
    if version != ENVELOPE_VERSION {
        return Err(StoreError::Tamper(format!(
            "unsupported envelope version {version}"
        )));
    }
    let format = take_u8(&mut cur)?;
    let padding_len = take_u32(&mut cur)?;
    let chunk_len = take_u32(&mut cur)?;
    let output_len = take_u32(&mut cur)?;
    let bytes_verifiable = take_u32(&mut cur)?;
    let n_recipients = take_u16(&mut cur)? as usize;
    if n_recipients == 0 || n_recipients > 64 {
        return Err(StoreError::Tamper("invalid recipient count".into()));
    }
    let epoch = take_u64(&mut cur)?;
    let kind = ObjectKind::from_u8(take_u8(&mut cur)?)
        .map_err(|_| StoreError::Tamper("unknown object kind".into()))?;
    let namespace = take_len_prefixed_str(&mut cur)?;
    let writer_host = take_len_prefixed_str(&mut cur)?;
    let writer_key_id = take_array::<32>(&mut cur)?;
    let writer_vk = take_array_ref::<32>(&mut cur)?;
    let bao_root = take_array::<32>(&mut cur)?;
    let claimed_ciphertext_blake3 = take_array::<32>(&mut cur)?;
    let _ = writer_key_id;

    let mut wraps = Vec::with_capacity(n_recipients);
    for _ in 0..n_recipients {
        let key_id = take_array::<32>(&mut cur)?;
        let _host = take_len_prefixed_str(&mut cur)?;
        let mlkem_ct = take(&mut cur, CT_LEN)?;
        let x25519_eph = take_array::<32>(&mut cur)?;
        let nonce = take_array::<WRAP_NONCE_LEN>(&mut cur)?;
        let wrap_ct = take(&mut cur, WRAP_CT_LEN)?;
        wraps.push(ParsedWrap {
            key_id,
            mlkem_ct,
            x25519_eph,
            nonce,
            wrap_ct,
        });
    }
    let carbonado_len = take_u32(&mut cur)? as usize;
    let carbonado_start = sig_off - cur.len();
    if cur.len() != carbonado_len {
        return Err(StoreError::Tamper("carbonado length mismatch".into()));
    }
    let carbonado = cur;
    let signed_prefix = &bytes[..carbonado_start];
    Ok(ParsedEnvelope {
        format,
        padding_len,
        chunk_len,
        output_len,
        bytes_verifiable,
        meta: ObjectMeta {
            namespace: namespace.to_owned(),
            kind,
            writer_host: writer_host.to_owned(),
            epoch,
        },
        writer_vk,
        bao_root,
        claimed_ciphertext_blake3,
        wraps,
        carbonado,
        carbonado_start,
        signed_prefix,
        signature,
    })
}

fn verify_signature(
    prefix: &[u8],
    writer_vk: &[u8; 32],
    signature: &[u8; SIG_LEN],
) -> Result<(), StoreError> {
    let vk = VerifyingKey::from_bytes(writer_vk)
        .map_err(|_| StoreError::Tamper("bad writer verifying key".into()))?;
    let sig = Signature::from_bytes(signature);
    vk.verify(prefix, &sig)
        .map_err(|_| StoreError::Tamper("envelope signature".into()))
}

fn encode_info_from_prefix(
    padding_len: u32,
    chunk_len: u32,
    output_len: u32,
    bytes_verifiable: u32,
) -> carbonado::structs::EncodeInfo {
    carbonado::structs::EncodeInfo {
        input_len: 0,
        output_len,
        bytes_compressed: 0,
        compression_factor: 0.0,
        bytes_encrypted: 0,
        bytes_ecc: 0,
        bytes_verifiable,
        amplification_factor: 0.0,
        padding_len,
        chunk_len,
        verifiable_slice_count: 0,
        chunk_slice_count: 0,
    }
}

fn encoded_size_cap() -> usize {
    // FEC 4/8 plus Bao is about 2x. Cap so a nicked u64 cannot request ~1e17 bytes.
    MAX_IN_MEMORY_OBJECT.saturating_mul(4)
}

fn too_large_u64(n: u64) -> StoreError {
    StoreError::TooLarge(usize::try_from(n).unwrap_or(usize::MAX))
}

fn inboard_prefix_content_len(inboard: &[u8]) -> Result<u64, StoreError> {
    if inboard.len() < 8 {
        return Err(StoreError::Carbonado("inboard too short".into()));
    }
    Ok(u64::from_le_bytes(inboard[0..8].try_into().map_err(
        |_| StoreError::Carbonado("inboard content_len".into()),
    )?))
}

/// Trusted Bao `content_len` for the inboard prefix. Prefer encode-time
/// `bytes_ecc` (FEC body that Bao hashes). Never use a nicked inboard u64.
fn trusted_bao_content_len(
    info: &carbonado::structs::EncodeInfo,
    inboard_len: usize,
) -> Result<u64, StoreError> {
    let cap = encoded_size_cap() as u64;
    if info.bytes_ecc > 0 {
        let n = u64::from(info.bytes_ecc);
        if n > cap {
            return Err(too_large_u64(n));
        }
        return Ok(n);
    }
    if info.bytes_verifiable > 0 {
        let n = u64::from(info.bytes_verifiable);
        if n > cap {
            return Err(too_large_u64(n));
        }
        return Ok(n);
    }
    if info.output_len > 0 {
        let n = u64::from(info.output_len);
        if n > cap {
            return Err(too_large_u64(n));
        }
        return Ok(n);
    }
    let n = inboard_len as u64;
    if n > cap {
        return Err(StoreError::TooLarge(inboard_len));
    }
    Ok(n)
}

/// Rewrite a nicked Bao `content_len` prefix from encode-time `EncodeInfo`.
/// Refuse oversized nicked lengths instead of allocating.
fn sanitize_inboard_content_len(
    inboard: &[u8],
    info: &carbonado::structs::EncodeInfo,
) -> Result<Vec<u8>, StoreError> {
    let cap = encoded_size_cap();
    if inboard.len() > cap {
        return Err(StoreError::TooLarge(inboard.len()));
    }
    let nicked = inboard_prefix_content_len(inboard)?;
    if nicked > cap as u64 && info.bytes_ecc == 0 && info.bytes_verifiable == 0 {
        return Err(too_large_u64(nicked));
    }
    let expected = trusted_bao_content_len(info, inboard.len())?;
    if expected > cap as u64 {
        return Err(too_large_u64(expected));
    }
    let mut out = inboard.to_vec();
    if nicked != expected {
        out[0..8].copy_from_slice(&expected.to_le_bytes());
    }
    Ok(out)
}

fn decode_carbonado_payload(
    content_key: &[u8],
    body: &[u8],
    bao_root: &[u8; 32],
    format: u8,
    info: &carbonado::structs::EncodeInfo,
) -> Result<Vec<u8>, StoreError> {
    let encoded_cap = encoded_size_cap();
    let encoded_claim = (info.output_len as usize)
        .max(info.bytes_verifiable as usize)
        .max(info.bytes_ecc as usize)
        .max(body.len());
    if encoded_claim > encoded_cap {
        return Err(StoreError::TooLarge(encoded_claim));
    }
    if (info.padding_len as usize) > encoded_cap || (info.chunk_len as usize) > encoded_cap {
        return Err(StoreError::TooLarge(
            (info.padding_len as usize).max(info.chunk_len as usize),
        ));
    }
    let header_len = carbonado::file::Header::LEN;
    if body.len() < header_len {
        return Err(StoreError::Carbonado("carbonado body too short".into()));
    }
    // Never file::decode a nicked inboard: Bao content_len is a u64 prefix, and
    // XOR of a data leaf can make FecInboardWriteAt allocate ~1e17 bytes.
    // Rewrite the prefix from encode-time EncodeInfo, scrub, then decode.
    let header = &body[..header_len];
    let inboard = sanitize_inboard_content_len(&body[header_len..], info)?;
    let inboard_for_decode = match carbonado::scrub(&inboard, bao_root, info, format) {
        Ok(s) => s,
        Err(carbonado::error::CarbonadoError::UnnecessaryScrub) => inboard,
        Err(e) => {
            return Err(StoreError::Carbonado(format!("scrub: {e}")));
        }
    };
    if inboard_for_decode.len() > encoded_cap {
        return Err(StoreError::TooLarge(inboard_for_decode.len()));
    }
    let repaired_claim = inboard_prefix_content_len(&inboard_for_decode)?;
    if repaired_claim > encoded_cap as u64 {
        return Err(too_large_u64(repaired_claim));
    }
    if header_len.saturating_add(inboard_for_decode.len()) > encoded_cap {
        return Err(StoreError::TooLarge(header_len + inboard_for_decode.len()));
    }
    let mut archive = Vec::with_capacity(header_len + inboard_for_decode.len());
    archive.extend_from_slice(header);
    archive.extend_from_slice(&inboard_for_decode);
    carbonado::file::decode(content_key, &archive)
        .map_err(|e| StoreError::Carbonado(e.to_string()))
        .and_then(|(_, pt)| cap_plaintext(pt))
}

fn cap_plaintext(pt: Vec<u8>) -> Result<Vec<u8>, StoreError> {
    if pt.len() > MAX_IN_MEMORY_OBJECT {
        Err(StoreError::TooLarge(pt.len()))
    } else {
        Ok(pt)
    }
}

fn wrap_content_key(
    content_key: &[u8; CONTENT_KEY_LEN],
    recipient: &HostPublic,
    aad_common: &[u8],
) -> Result<RecipientWrap, StoreError> {
    let ek_bytes: [u8; EK_LEN] = recipient
        .mlkem_ek()
        .try_into()
        .map_err(|_| StoreError::Crypto("ml-kem-768 encaps key length".into()))?;
    let ek = ml_kem_768::EncapsKey::try_from_bytes(ek_bytes)
        .map_err(|e| StoreError::Crypto(format!("ml-kem-768 encaps key: {e}")))?;
    let (mlkem_ss, mlkem_ct) = ek
        .try_encaps()
        .map_err(|e| StoreError::Crypto(format!("ml-kem-768 encaps: {e}")))?;
    let mlkem_ss_bytes = mlkem_ss.into_bytes();
    let mlkem_ct_bytes = mlkem_ct.into_bytes();

    let mut eph_sk_bytes = [0u8; 32];
    getrandom::getrandom(&mut eph_sk_bytes)
        .map_err(|e| StoreError::Crypto(format!("x25519 ephemeral: {e}")))?;
    let eph_sk = StaticSecret::from(eph_sk_bytes);
    eph_sk_bytes.zeroize();
    let eph_pk = PublicKey::from(&eph_sk);
    let their_pk = PublicKey::from(*recipient.x25519_pk());
    let x25519_ss = eph_sk.diffie_hellman(&their_pk);

    let mut wrap_key = derive_wrap_key(&mlkem_ss_bytes, x25519_ss.as_bytes(), &recipient.key_id)?;
    let mut nonce = [0u8; WRAP_NONCE_LEN];
    getrandom::getrandom(&mut nonce).map_err(|e| StoreError::Crypto(format!("wrap nonce: {e}")))?;

    let mut aad = aad_common.to_vec();
    aad.extend_from_slice(&recipient.key_id);
    let cipher = ChaCha20Poly1305::new_from_slice(&wrap_key)
        .map_err(|e| StoreError::Crypto(format!("chacha20poly1305 key: {e}")))?;
    wrap_key.zeroize();
    let wrap_ct = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: content_key,
                aad: &aad,
            },
        )
        .map_err(|_| StoreError::Envelope("wrap encrypt failed".into()))?;
    if wrap_ct.len() != WRAP_CT_LEN {
        return Err(StoreError::Envelope("wrap ciphertext length".into()));
    }

    Ok(RecipientWrap {
        key_id: recipient.key_id,
        host: recipient.host.clone(),
        mlkem_ct: mlkem_ct_bytes,
        x25519_eph: eph_pk.to_bytes(),
        nonce,
        wrap_ct,
    })
}

fn unwrap_content_key(
    wrap: &ParsedWrap<'_>,
    recipient: &HostSecret,
    aad_common: &[u8],
) -> Result<[u8; CONTENT_KEY_LEN], StoreError> {
    let dk_bytes: [u8; DK_LEN] = recipient
        .mlkem_dk()
        .try_into()
        .map_err(|_| StoreError::Crypto("ml-kem-768 decaps key length".into()))?;
    let dk = ml_kem_768::DecapsKey::try_from_bytes(dk_bytes)
        .map_err(|e| StoreError::Crypto(format!("ml-kem-768 decaps key: {e}")))?;
    let ct_bytes: [u8; CT_LEN] = wrap
        .mlkem_ct
        .try_into()
        .map_err(|_| StoreError::Envelope("ml-kem-768 ciphertext length".into()))?;
    let ct = ml_kem_768::CipherText::try_from_bytes(ct_bytes)
        .map_err(|e| StoreError::Envelope(format!("ml-kem-768 ciphertext: {e}")))?;
    let mlkem_ss = dk
        .try_decaps(&ct)
        .map_err(|e| StoreError::Envelope(format!("ml-kem-768 decaps: {e}")))?;
    let mlkem_ss_bytes = mlkem_ss.into_bytes();

    let sk = StaticSecret::from(*recipient.x25519_sk());
    let eph_pk = PublicKey::from(wrap.x25519_eph);
    let x25519_ss = sk.diffie_hellman(&eph_pk);

    let mut wrap_key = derive_wrap_key(
        &mlkem_ss_bytes,
        x25519_ss.as_bytes(),
        &recipient.public().key_id,
    )?;
    let mut aad = aad_common.to_vec();
    aad.extend_from_slice(&recipient.public().key_id);
    let cipher = ChaCha20Poly1305::new_from_slice(&wrap_key)
        .map_err(|e| StoreError::Crypto(format!("chacha20poly1305 key: {e}")))?;
    wrap_key.zeroize();
    let pt = cipher
        .decrypt(
            Nonce::from_slice(&wrap.nonce),
            Payload {
                msg: wrap.wrap_ct,
                aad: &aad,
            },
        )
        .map_err(|_| StoreError::Envelope("content-key unwrap failed".into()))?;
    if pt.len() != CONTENT_KEY_LEN {
        return Err(StoreError::Envelope("unwrapped content key length".into()));
    }
    let mut key = [0u8; CONTENT_KEY_LEN];
    key.copy_from_slice(&pt);
    Ok(key)
}

fn derive_wrap_key(
    mlkem_ss: &[u8],
    x25519_ss: &[u8],
    recipient_key_id: &[u8; 32],
) -> Result<[u8; CONTENT_KEY_LEN], StoreError> {
    let mut ikm = [0u8; 64];
    if mlkem_ss.len() != 32 || x25519_ss.len() != 32 {
        return Err(StoreError::Crypto("hybrid shared-secret length".into()));
    }
    ikm[..32].copy_from_slice(mlkem_ss);
    ikm[32..].copy_from_slice(x25519_ss);
    let hk = Hkdf::<Sha512>::new(Some(recipient_key_id.as_slice()), &ikm);
    ikm.zeroize();
    let mut okm = [0u8; CONTENT_KEY_LEN];
    hk.expand(WRAP_INFO, &mut okm)
        .map_err(|_| StoreError::Crypto("hkdf-sha-512 expand".into()))?;
    Ok(okm)
}

fn wrap_aad(meta: &ObjectMeta) -> Vec<u8> {
    let mut aad = Vec::new();
    aad.extend_from_slice(ENVELOPE_MAGIC);
    aad.push(ENVELOPE_VERSION);
    aad.push(meta.kind.as_u8());
    aad.extend_from_slice(&meta.epoch.to_le_bytes());
    aad.extend_from_slice(meta.namespace.as_bytes());
    aad.push(0);
    aad.extend_from_slice(meta.writer_host.as_bytes());
    aad
}

fn fill_nonzero_key(key: &mut [u8; CONTENT_KEY_LEN]) -> Result<(), StoreError> {
    for _ in 0..8 {
        getrandom::getrandom(key).map_err(|e| StoreError::Crypto(format!("content key: {e}")))?;
        if key.iter().any(|&b| b != 0) {
            return Ok(());
        }
    }
    Err(StoreError::Crypto("refused all-zero content key".into()))
}

fn bao_root_from_headered(encoded: &[u8]) -> Result<[u8; 32], StoreError> {
    if encoded.len() < carbonado::file::Header::LEN {
        return Err(StoreError::Carbonado("headered carbonado too short".into()));
    }
    encoded[92..124]
        .try_into()
        .map_err(|_| StoreError::Carbonado("bao root".into()))
}

fn write_len_prefixed(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), StoreError> {
    let n = u16::try_from(bytes.len())
        .map_err(|_| StoreError::Envelope("length prefix overflows u16".into()))?;
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}

fn take<'a>(buf: &mut &'a [u8], n: usize) -> Result<&'a [u8], StoreError> {
    if buf.len() < n {
        return Err(StoreError::Tamper("envelope truncated".into()));
    }
    let (head, rest) = buf.split_at(n);
    *buf = rest;
    Ok(head)
}

fn take_u8(buf: &mut &[u8]) -> Result<u8, StoreError> {
    Ok(take(buf, 1)?[0])
}

fn take_u16(buf: &mut &[u8]) -> Result<u16, StoreError> {
    let b = take(buf, 2)?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}

fn take_u32(buf: &mut &[u8]) -> Result<u32, StoreError> {
    let b = take(buf, 4)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn take_u64(buf: &mut &[u8]) -> Result<u64, StoreError> {
    let b = take(buf, 8)?;
    Ok(u64::from_le_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ]))
}

fn take_array<const N: usize>(buf: &mut &[u8]) -> Result<[u8; N], StoreError> {
    let b = take(buf, N)?;
    b.try_into()
        .map_err(|_| StoreError::Tamper("fixed field".into()))
}

fn take_array_ref<'a, const N: usize>(buf: &mut &'a [u8]) -> Result<&'a [u8; N], StoreError> {
    let b = take(buf, N)?;
    b.try_into()
        .map_err(|_| StoreError::Tamper("fixed field".into()))
}

fn take_len_prefixed_str<'a>(buf: &mut &'a [u8]) -> Result<&'a str, StoreError> {
    let n = take_u16(buf)? as usize;
    let bytes = take(buf, n)?;
    std::str::from_utf8(bytes).map_err(|_| StoreError::Tamper("non-utf8 field".into()))
}
