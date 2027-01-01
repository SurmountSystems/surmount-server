//! Per-host DNS-01 completion. Each host keeps its own ACME account key and
//! certificate private key. The DNS payload is public TXT only.
//!
//! Constructor takes a credentials path or a [`CredentialsSource`]. Fixtures
//! never include real Namecheap tokens. This module does not call the live
//! Namecheap API.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use anyhow::{Result, bail};

use crate::cred::{self, Credentials};
use crate::zone::Record;

/// Load Namecheap-shaped credentials without talking to Namecheap.
pub trait CredentialsSource {
    fn credentials(&self) -> Result<Credentials>;
}

/// Credentials from an owner-only KEY=value file (path constructor).
#[derive(Clone, Debug)]
pub struct PathCredentials {
    path: PathBuf,
}

impl PathCredentials {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl CredentialsSource for PathCredentials {
    fn credentials(&self) -> Result<Credentials> {
        cred::load_credentials(&self.path, "host-dns01")
    }
}

impl CredentialsSource for Credentials {
    fn credentials(&self) -> Result<Credentials> {
        Ok(self.clone())
    }
}

/// Shared in-memory zone (fake HTTP). Two hosts upsert concurrent TXT values.
#[derive(Clone, Default)]
pub struct SharedTxtZone {
    inner: Rc<RefCell<Vec<Record>>>,
}

impl SharedTxtZone {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add TXT by value. A second apply of the same name+value is a no-op.
    pub fn upsert_txt(&self, name: &str, value: &str, ttl: u32) -> Result<()> {
        if looks_like_private_key_material(name) || looks_like_private_key_material(value) {
            bail!("DNS-01 TXT must not contain private key material");
        }
        let mut recs = self.inner.borrow_mut();
        if recs
            .iter()
            .any(|r| r.name == name && r.r#type == "TXT" && r.address == value)
        {
            return Ok(());
        }
        recs.push(Record {
            name: name.to_string(),
            r#type: "TXT".into(),
            address: value.to_string(),
            mx_pref: "10".into(),
            ttl: ttl.to_string(),
        });
        Ok(())
    }

    /// Remove only this value. Concurrent challenges at the same name stay.
    pub fn remove_txt_value(&self, name: &str, value: &str) {
        self.inner
            .borrow_mut()
            .retain(|r| !(r.name == name && r.r#type == "TXT" && r.address == value));
    }

    pub fn records(&self) -> Vec<Record> {
        self.inner.borrow().clone()
    }

    pub fn txt_values_at(&self, name: &str) -> Vec<String> {
        self.inner
            .borrow()
            .iter()
            .filter(|r| r.name == name && r.r#type == "TXT")
            .map(|r| r.address.clone())
            .collect()
    }
}

/// Public DNS-01 TXT. There is no private-key field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishedTxt {
    pub name: String,
    pub value: String,
    pub ttl: u32,
}

/// One host's DNS-01 client. Account and cert private keys stay on this host.
pub struct HostDns01<C> {
    host_id: String,
    account_key_path: PathBuf,
    cert_key_path: PathBuf,
    credentials: C,
    zone: SharedTxtZone,
}

impl HostDns01<PathCredentials> {
    /// Construct from a credentials file path. Never logs ApiKey.
    pub fn from_credentials_path(
        host_id: impl Into<String>,
        account_key_path: PathBuf,
        cert_key_path: PathBuf,
        credentials_path: impl AsRef<Path>,
        zone: SharedTxtZone,
    ) -> Result<Self> {
        let credentials = PathCredentials::new(credentials_path.as_ref());
        let _loaded = credentials.credentials()?;
        Self::new(host_id, account_key_path, cert_key_path, credentials, zone)
    }
}

impl<C: CredentialsSource> HostDns01<C> {
    pub fn new(
        host_id: impl Into<String>,
        account_key_path: PathBuf,
        cert_key_path: PathBuf,
        credentials: C,
        zone: SharedTxtZone,
    ) -> Result<Self> {
        let host_id = host_id.into();
        if host_id.is_empty() {
            bail!("host-dns01: host id empty");
        }
        if account_key_path.as_os_str().is_empty() {
            bail!("host-dns01: account key path empty");
        }
        if cert_key_path.as_os_str().is_empty() {
            bail!("host-dns01: cert key path empty");
        }
        if account_key_path == cert_key_path {
            bail!("host-dns01: ACME account key and cert key must be distinct files");
        }
        let _ = credentials.credentials()?;
        Ok(Self {
            host_id,
            account_key_path,
            cert_key_path,
            credentials,
            zone,
        })
    }

    pub fn host_id(&self) -> &str {
        &self.host_id
    }

    pub fn account_key_path(&self) -> &Path {
        &self.account_key_path
    }

    pub fn cert_key_path(&self) -> &Path {
        &self.cert_key_path
    }

    /// Publish this host's public DNS-01 TXT. Does not read or send private keys.
    pub fn complete_dns01(&self, challenge_name: &str, public_txt: &str) -> Result<PublishedTxt> {
        if challenge_name.is_empty() || public_txt.is_empty() {
            bail!("host-dns01: challenge name and public TXT are required");
        }
        if looks_like_private_key_material(challenge_name)
            || looks_like_private_key_material(public_txt)
        {
            bail!("host-dns01: DNS payload must not contain private key material");
        }
        let cred = self.credentials.credentials()?;
        let _ = &cred.api_user;
        self.zone
            .upsert_txt(challenge_name, public_txt, cred.txt_ttl)?;
        Ok(PublishedTxt {
            name: challenge_name.to_string(),
            value: public_txt.to_string(),
            ttl: cred.txt_ttl,
        })
    }

    pub fn zone(&self) -> &SharedTxtZone {
        &self.zone
    }

    /// Remove only this host's public TXT. Concurrent challenges stay.
    pub fn clear_dns01(&self, challenge_name: &str, public_txt: &str) {
        self.zone.remove_txt_value(challenge_name, public_txt);
    }
}

pub fn looks_like_private_key_material(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("begin private")
        || lower.contains("begin rsa private")
        || lower.contains("begin openssh private")
        || lower.contains("begin openssl private")
        || lower.contains("begin ec private")
        || lower.contains("age-secret-key-1")
        || lower.contains("ed25519-expanded@spec.torproject.org")
        || lower.contains("dkim-private")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn scratch() -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!(
            "surmount-acme-host-dns01-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn write_cred(path: &Path, key: &str) {
        fs::write(
            path,
            format!(
                "# synthetic hermetic fixture; not a real Namecheap account\n\
                 ApiUser=surmount-test-apiuser\n\
                 ApiKey={key}\n\
                 UserName=surmount-test-apiuser\n\
                 ClientIp=203.0.113.50\n\
                 SLD=example\n\
                 TLD=test\n\
                 SettleSeconds=0\n\
                 TxtTtl=60\n"
            ),
        )
        .unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }

    fn write_pem(path: &Path, label: &str) {
        fs::write(
            path,
            format!(
                "{}\n{label}\n-----END PRIVATE KEY-----\n",
                concat!("-----BEGIN ", "PRIVATE KEY-----")
            ),
        )
        .unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }

    #[test]
    fn certs_independent_dns01_per_host() {
        let root = scratch();
        let cred_a = root.join("namecheap-a.env");
        let cred_b = root.join("namecheap-b.env");
        write_cred(&cred_a, "surmount-test-apikey-not-real-host-a");
        write_cred(&cred_b, "surmount-test-apikey-not-real-host-b");
        let account_a = root.join("surmount-1-acme-account.pem");
        let cert_a = root.join("surmount-1-edge-key.pem");
        let account_b = root.join("surmount-2-acme-account.pem");
        let cert_b = root.join("surmount-2-edge-key.pem");
        write_pem(&account_a, "HOST-A-ACCOUNT-PRIVATE");
        write_pem(&cert_a, "HOST-A-CERT-PRIVATE");
        write_pem(&account_b, "HOST-B-ACCOUNT-PRIVATE");
        write_pem(&cert_b, "HOST-B-CERT-PRIVATE");

        let zone = SharedTxtZone::new();
        let host_a = HostDns01::from_credentials_path(
            "surmount-1",
            account_a.clone(),
            cert_a.clone(),
            &cred_a,
            zone.clone(),
        )
        .expect("host a");
        let host_b = HostDns01::from_credentials_path(
            "surmount-2",
            account_b.clone(),
            cert_b.clone(),
            &cred_b,
            zone.clone(),
        )
        .expect("host b");

        assert_ne!(host_a.account_key_path(), host_b.account_key_path());
        assert_ne!(host_a.cert_key_path(), host_b.cert_key_path());
        assert_ne!(host_a.host_id(), host_b.host_id());

        let name = "_acme-challenge.mail.example.test";
        let val_a = "dns01-public-token-from-surmount-1";
        let val_b = "dns01-public-token-from-surmount-2";
        let pub_a = host_a.complete_dns01(name, val_a).expect("a dns01");
        let pub_b = host_b.complete_dns01(name, val_b).expect("b dns01");
        assert_eq!(pub_a.value, val_a);
        assert_eq!(pub_b.value, val_b);
        assert_ne!(pub_a.value, pub_b.value);

        host_a
            .complete_dns01(name, val_a)
            .expect("a second apply is idempotent");
        let values = zone.txt_values_at(name);
        assert_eq!(
            values.len(),
            2,
            "two hosts, two distinct public TXT: {values:?}"
        );
        assert!(values.contains(&val_a.to_string()));
        assert!(values.contains(&val_b.to_string()));

        let dump = zone
            .records()
            .iter()
            .map(|r| {
                format!(
                    "{}|{}|{}|{}|{}",
                    r.name, r.r#type, r.address, r.mx_pref, r.ttl
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!looks_like_private_key_material(&dump));
        assert!(!dump.contains("HOST-A-ACCOUNT-PRIVATE"));
        assert!(!dump.contains("HOST-A-CERT-PRIVATE"));
        assert!(!dump.contains("HOST-B-ACCOUNT-PRIVATE"));
        assert!(!dump.contains("HOST-B-CERT-PRIVATE"));
        assert!(!dump.contains("BEGIN PRIVATE"));
        assert!(!dump.contains("surmount-test-apikey-not-real-host-a"));
        assert!(!dump.contains("surmount-test-apikey-not-real-host-b"));

        host_a.clear_dns01(name, val_a);
        let after = zone.txt_values_at(name);
        assert_eq!(after, vec![val_b.to_string()]);
    }
}
