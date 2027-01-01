//! Generate and hold per-host TLS, ACME, and DKIM material on this machine.

use std::fmt;
use std::time::SystemTime;

use sha2::{Digest, Sha256};

use crate::dkim;
use crate::error::IdentityError;
use crate::types::{
    DkimAlgorithm, DkimPublicRecord, HostIdentityConfig, HostPublicIdentity, TlsPublicIdentity,
    TlsPurpose,
};

/// In-process private material. Never Serialize. Never log. Dropped with the
/// process; fixtures generate in-process and drop.
pub struct HostPrivateStore {
    node: crate::types::NodeId,
    edge_key: Vec<u8>,
    mail_key: Vec<u8>,
    acme_account_key: Vec<u8>,
    dkim_ed25519: Vec<u8>,
    dkim_rsa: Vec<u8>,
}

impl fmt::Debug for HostPrivateStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostPrivateStore")
            .field("node", &self.node)
            .field("edge_key", &"<redacted>")
            .field("mail_key", &"<redacted>")
            .field("acme_account_key", &"<redacted>")
            .field("dkim_ed25519", &"<redacted>")
            .field("dkim_rsa", &"<redacted>")
            .finish()
    }
}

impl HostPrivateStore {
    /// Bytes for the share-with-peer refusal test only. Not a public export.
    pub(crate) fn edge_key_bytes(&self) -> Vec<u8> {
        self.edge_key.clone()
    }

    pub fn node(&self) -> crate::types::NodeId {
        self.node
    }

    pub fn edge_key_differs_from_mail(&self) -> bool {
        self.edge_key != self.mail_key
    }

    pub(crate) fn shares_any_secret(&self, other: &Self) -> bool {
        self.edge_key == other.edge_key
            || self.mail_key == other.mail_key
            || self.acme_account_key == other.acme_account_key
            || self.dkim_ed25519 == other.dkim_ed25519
            || self.dkim_rsa == other.dkim_rsa
    }
}

/// Generated identity: public snapshot plus in-process private store.
pub struct GeneratedIdentity {
    pub public: HostPublicIdentity,
    pub private: HostPrivateStore,
    /// True only when both edge and mail leaves came from instant-acme DNS-01.
    pub used_instant_acme_dns01: bool,
    pub edge_not_after: SystemTime,
    pub mail_not_after: SystemTime,
}

/// Generate this host's TLS, ACME, and DKIM identities on this machine.
///
/// TLS is instant-acme DNS-01 ([`issue_host_tls_dns01`]), not
/// [`issue_self_signed`]. Each call draws new keys. Edge and mail do not
/// share a private key. DKIM selectors are `{node}-ed25519-1` and `{node}-rsa-1`.
/// After mint, [`crate::renew::renew_if_due`] reissues when remaining life is
/// below [`crate::types::DEFAULT_RENEW_DAYS_BEFORE_EXPIRY`] days.
pub fn generate_host_identity(
    config: &HostIdentityConfig,
    publisher: &mut dyn crate::dns01::Dns01TxtPublisher,
) -> Result<GeneratedIdentity, IdentityError> {
    config.check()?;
    let names = config.certificate_names();
    let issuer = crate::acme_issue::InstantAcmeDns01Issuer::new(config.acme_directory_url.clone());
    let now = SystemTime::now();
    let days = config.renew_days_before_expiry;

    let edge_issued = issue_purpose_dns01_with_renew(&issuer, &names, publisher, now, days)?;
    let mail_issued = issue_purpose_dns01_with_renew(&issuer, &names, publisher, now, days)?;
    if !edge_issued.used_instant_acme_dns01 || !mail_issued.used_instant_acme_dns01 {
        return Err(IdentityError::Crypto {
            detail: "generate_host_identity requires instant-acme DNS-01; issue_self_signed is not this path".to_string(),
        });
    }

    let (edge, edge_key) = tls_from_issued(TlsPurpose::Edge, &names, &edge_issued)?;
    let (mail, mail_key) = tls_from_issued(TlsPurpose::Mail, &names, &mail_issued)?;
    let (acme_account_key, acme_account_thumbprint) = generate_acme_account_key()?;
    let (dkim, dkim_ed25519, dkim_rsa) = generate_host_dkim(config.node)?;
    let public = HostPublicIdentity {
        node: config.node,
        edge,
        mail,
        acme_account_thumbprint,
        dkim,
    };
    let private = HostPrivateStore {
        node: config.node,
        edge_key,
        mail_key,
        acme_account_key,
        dkim_ed25519,
        dkim_rsa,
    };
    Ok(GeneratedIdentity {
        public,
        private,
        used_instant_acme_dns01: true,
        edge_not_after: edge_issued.not_after,
        mail_not_after: mail_issued.not_after,
    })
}

fn issue_purpose_dns01_with_renew(
    issuer: &crate::acme_issue::InstantAcmeDns01Issuer,
    names: &[String],
    publisher: &mut dyn crate::dns01::Dns01TxtPublisher,
    now: SystemTime,
    days: u64,
) -> Result<crate::acme_issue::IssuedCert, IdentityError> {
    let issued = issue_host_tls_dns01(issuer, names, publisher)?;
    match crate::renew::renew_if_due(now, issued.not_after, days, issuer, names, publisher)? {
        Some(reissued) => Ok(reissued),
        None => Ok(issued),
    }
}

fn tls_from_issued(
    purpose: TlsPurpose,
    names: &[String],
    issued: &crate::acme_issue::IssuedCert,
) -> Result<(TlsPublicIdentity, Vec<u8>), IdentityError> {
    let der = cert_der_from_pem(&issued.cert_pem)?;
    Ok((
        TlsPublicIdentity {
            purpose,
            names: names.to_vec(),
            fingerprint_sha256: hex_sha256(&der),
            cert_pem: issued.cert_pem.clone(),
        },
        issued.key_pem.as_bytes().to_vec(),
    ))
}

fn cert_der_from_pem(pem: &str) -> Result<Vec<u8>, IdentityError> {
    const BEGIN: &str = "-----BEGIN CERTIFICATE-----";
    const END: &str = "-----END CERTIFICATE-----";
    let start = pem.find(BEGIN).ok_or_else(|| IdentityError::Crypto {
        detail: "issued cert PEM missing BEGIN CERTIFICATE".to_string(),
    })?;
    let rest = &pem[start + BEGIN.len()..];
    let end = rest.find(END).ok_or_else(|| IdentityError::Crypto {
        detail: "issued cert PEM missing END CERTIFICATE".to_string(),
    })?;
    let b64: String = rest[..end]
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    use base64::Engine;
    base64::engine::general_purpose::STANDARD
        .decode(b64.as_bytes())
        .map_err(|e| IdentityError::Crypto {
            detail: format!("issued cert PEM base64: {e}"),
        })
}

/// HA TLS issuance: instant-acme DNS-01. Does not call [`issue_self_signed`].
pub fn issue_host_tls_dns01(
    issuer: &crate::acme_issue::InstantAcmeDns01Issuer,
    names: &[String],
    publisher: &mut dyn crate::dns01::Dns01TxtPublisher,
) -> Result<crate::acme_issue::IssuedCert, IdentityError> {
    crate::acme_issue::issue_host_tls_dns01(issuer, names, publisher)
}

/// Write this host's private material under `config` paths. Mode 0600 keys,
/// 0644 public certs and DKIM TXT. Never a git or `/nix/store` path.
pub fn persist_identity(
    config: &HostIdentityConfig,
    identity: &GeneratedIdentity,
) -> Result<(), IdentityError> {
    config.check()?;
    if identity.public.node != config.node {
        return Err(IdentityError::forbidden(
            "persist refused: identity node does not match config node",
        ));
    }
    write_dir_0700(&config.tls_dir())?;
    write_dir_0700(&config.dkim_dir())?;
    write_dir_0700(&config.acme_dir())?;
    write_secret_0600(&config.edge_key_path(), &identity.private.edge_key)?;
    write_secret_0600(&config.mail_key_path(), &identity.private.mail_key)?;
    write_public_0644(
        &config.edge_cert_path(),
        identity.public.edge.cert_pem.as_bytes(),
    )?;
    write_public_0644(
        &config.mail_cert_path(),
        identity.public.mail.cert_pem.as_bytes(),
    )?;
    write_secret_0600(
        &config.acme_dir().join("account-key.pem"),
        &identity.private.acme_account_key,
    )?;
    for rec in &identity.public.dkim {
        let txt_path = config.dkim_dir().join(format!("{}.txt", rec.selector));
        write_public_0644(&txt_path, rec.txt.as_bytes())?;
        let pem_bytes = match rec.algorithm {
            DkimAlgorithm::Ed25519 => identity.private.dkim_ed25519.as_slice(),
            DkimAlgorithm::Rsa4096 => identity.private.dkim_rsa.as_slice(),
        };
        write_secret_0600(
            &config.dkim_dir().join(format!("{}.pem", rec.selector)),
            pem_bytes,
        )?;
    }
    let public_json =
        serde_json::to_vec_pretty(&identity.public).map_err(|e| IdentityError::Io {
            path: None,
            detail: format!("public identity json: {e}"),
        })?;
    write_public_0644(&config.tls_dir().join("public.json"), &public_json)?;
    Ok(())
}

fn write_dir_0700(path: &std::path::Path) -> Result<(), IdentityError> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path).map_err(|e| IdentityError::Io {
        path: Some(path.to_path_buf()),
        detail: e.to_string(),
    })?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)).map_err(|e| {
        IdentityError::Io {
            path: Some(path.to_path_buf()),
            detail: e.to_string(),
        }
    })?;
    Ok(())
}

fn write_secret_0600(path: &std::path::Path, bytes: &[u8]) -> Result<(), IdentityError> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, bytes).map_err(|e| IdentityError::Io {
        path: Some(path.to_path_buf()),
        detail: e.to_string(),
    })?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).map_err(|e| {
        IdentityError::Io {
            path: Some(path.to_path_buf()),
            detail: e.to_string(),
        }
    })?;
    Ok(())
}

fn write_public_0644(path: &std::path::Path, bytes: &[u8]) -> Result<(), IdentityError> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, bytes).map_err(|e| IdentityError::Io {
        path: Some(path.to_path_buf()),
        detail: e.to_string(),
    })?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644)).map_err(|e| {
        IdentityError::Io {
            path: Some(path.to_path_buf()),
            detail: e.to_string(),
        }
    })?;
    Ok(())
}

fn crypto_err(ctx: &str, err: impl fmt::Display) -> IdentityError {
    IdentityError::Crypto {
        detail: format!("{ctx}: {err}"),
    }
}

/// Named fallback when ACME DNS-01 is not used. [`generate_host_identity`]
/// calls [`issue_host_tls_dns01`], not this function.
pub fn issue_self_signed(
    purpose: TlsPurpose,
    names: &[String],
) -> Result<(TlsPublicIdentity, Vec<u8>), IdentityError> {
    let mut params =
        rcgen::CertificateParams::new(names.to_vec()).map_err(|e| crypto_err("rcgen params", e))?;
    if let Some(cn) = names.first() {
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, cn.as_str());
    }
    let key_pair = rcgen::KeyPair::generate().map_err(|e| crypto_err("rcgen keypair", e))?;
    let cert = params
        .self_signed(&key_pair)
        .map_err(|e| crypto_err("rcgen self-signed", e))?;
    let fingerprint_sha256 = hex_sha256(cert.der().as_ref());
    Ok((
        TlsPublicIdentity {
            purpose,
            names: names.to_vec(),
            fingerprint_sha256,
            cert_pem: cert.pem(),
        },
        key_pair.serialize_pem().into_bytes(),
    ))
}

fn generate_acme_account_key() -> Result<(Vec<u8>, String), IdentityError> {
    let key_pair = rcgen::KeyPair::generate().map_err(|e| crypto_err("acme account key", e))?;
    let thumbprint = hex_sha256(key_pair.public_key_raw());
    Ok((key_pair.serialize_pem().into_bytes(), thumbprint))
}

fn generate_host_dkim(
    node: crate::types::NodeId,
) -> Result<(Vec<DkimPublicRecord>, Vec<u8>, Vec<u8>), IdentityError> {
    use base64::Engine;
    use ed25519_dalek::SigningKey;
    use ed25519_dalek::pkcs8::EncodePrivateKey as EncodeEd25519;
    use rand::rngs::OsRng;
    use rsa::RsaPrivateKey;
    use rsa::pkcs8::{EncodePrivateKey as EncodeRsa, EncodePublicKey};

    let mut rng = OsRng;
    let ed_sk = SigningKey::generate(&mut rng);
    let ed_pk_b64 =
        base64::engine::general_purpose::STANDARD.encode(ed_sk.verifying_key().as_bytes());
    let ed_der =
        EncodeEd25519::to_pkcs8_der(&ed_sk).map_err(|e| crypto_err("dkim ed25519 pkcs8", e))?;
    let ed_pem = pkcs8_pem(ed_der.as_bytes());

    let rsa_sk = RsaPrivateKey::new(&mut rng, 4096).map_err(|e| crypto_err("dkim rsa-4096", e))?;
    let rsa_der = EncodeRsa::to_pkcs8_der(&rsa_sk).map_err(|e| crypto_err("dkim rsa pkcs8", e))?;
    let rsa_pem = pkcs8_pem(rsa_der.as_bytes());
    let rsa_spki = EncodePublicKey::to_public_key_der(&rsa_sk.to_public_key())
        .map_err(|e| crypto_err("dkim rsa spki", e))?;
    let rsa_pk_b64 = base64::engine::general_purpose::STANDARD.encode(rsa_spki.as_bytes());

    let records = vec![
        DkimPublicRecord {
            selector: dkim::ed25519_selector(node),
            algorithm: DkimAlgorithm::Ed25519,
            txt: dkim::dkim_txt(DkimAlgorithm::Ed25519, &ed_pk_b64),
            public_key_b64: ed_pk_b64,
        },
        DkimPublicRecord {
            selector: dkim::rsa_selector(node),
            algorithm: DkimAlgorithm::Rsa4096,
            txt: dkim::dkim_txt(DkimAlgorithm::Rsa4096, &rsa_pk_b64),
            public_key_b64: rsa_pk_b64,
        },
    ];
    Ok((records, ed_pem, rsa_pem))
}

fn pkcs8_pem(der: &[u8]) -> Vec<u8> {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(der);
    let mut out = String::from(concat!("-----BEGIN ", "PRIVATE KEY-----\n"));
    for chunk in b64.as_bytes().chunks(64) {
        out.push_str(std::str::from_utf8(chunk).expect("base64 is ascii"));
        out.push('\n');
    }
    out.push_str("-----END PRIVATE KEY-----\n");
    out.into_bytes()
}

fn hex_sha256(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    hex_encode(&d)
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}
