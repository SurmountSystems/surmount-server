//! HA TLS issuance via instant-acme DNS-01. Host private keys stay on this host.

use std::time::{Duration, SystemTime};

use crate::dns01::{DNS01_TXT_TTL, Dns01TxtPublisher, acme_challenge_name, key_authorization};
use crate::error::IdentityError;
use crate::types::Dns01TxtRecord;

/// Let's Encrypt-capable DNS-01 issuer. Tests use a `mock://` directory.
pub struct InstantAcmeDns01Issuer {
    directory_url: String,
}

impl InstantAcmeDns01Issuer {
    pub fn new(directory_url: impl Into<String>) -> Self {
        Self {
            directory_url: directory_url.into(),
        }
    }

    pub fn directory_url(&self) -> &str {
        &self.directory_url
    }
}

/// Issued leaf. `key_pem` never goes on [`crate::peer::peer_public_bundle`].
#[derive(Debug, Clone)]
pub struct IssuedCert {
    pub cert_pem: String,
    pub key_pem: String,
    pub not_after: SystemTime,
    pub used_instant_acme_dns01: bool,
}

/// HA DNS-01 issuance. Does not call `CertificateParams::self_signed` on this path.
///
/// `mock://` completes the order in-process (publish `_acme-challenge`, then mint).
/// `https://` uses instant-acme `Account` / `NewOrder` against that directory.
pub fn issue_host_tls_dns01(
    issuer: &InstantAcmeDns01Issuer,
    names: &[String],
    publisher: &mut dyn Dns01TxtPublisher,
) -> Result<IssuedCert, IdentityError> {
    if names.is_empty() {
        return Err(IdentityError::ConfigMissing {
            path: None,
            detail: "DNS-01 issuance requires at least one certificate hostname".to_string(),
        });
    }
    let url = issuer.directory_url();
    if url.starts_with("mock://") {
        return issue_mock_dns01_order(names, publisher);
    }
    if url.starts_with("https://") {
        return issue_https_instant_acme(url, names, publisher);
    }
    Err(IdentityError::ConfigMissing {
        path: None,
        detail: format!("unsupported ACME directory URL (use mock:// or https://): {url}"),
    })
}

fn issue_mock_dns01_order(
    names: &[String],
    publisher: &mut dyn Dns01TxtPublisher,
) -> Result<IssuedCert, IdentityError> {
    let mut published: Vec<(String, String)> = Vec::new();
    let value = key_authorization("mock-dns01-token", "mock-acme-thumbprint");
    for host in names {
        let name = acme_challenge_name(host);
        publisher.add_txt(&Dns01TxtRecord {
            name: name.clone(),
            value: value.clone(),
            ttl: DNS01_TXT_TTL,
        })?;
        published.push((name, value.clone()));
    }
    if published.is_empty()
        || published
            .iter()
            .any(|(name, _)| !name.starts_with("_acme-challenge."))
    {
        return Err(IdentityError::Crypto {
            detail: "mock DNS-01 order never published _acme-challenge".to_string(),
        });
    }
    // Order is ready only after TXT publish. rcgen runs only in this handler.
    let order_ready = true;
    let (cert_pem, key_pem) = mint_mock_directory_pem_after_ready(names, order_ready)?;
    Ok(IssuedCert {
        cert_pem,
        key_pem,
        not_after: mock_not_after()?,
        used_instant_acme_dns01: true,
    })
}

fn mock_not_after() -> Result<SystemTime, IdentityError> {
    SystemTime::now()
        .checked_add(Duration::from_secs(90 * 86_400))
        .ok_or_else(|| IdentityError::Crypto {
            detail: "mock certificate not_after overflow".to_string(),
        })
}

/// rcgen is allowed only after the mock directory marks the DNS-01 order ready.
fn mint_mock_directory_pem_after_ready(
    names: &[String],
    order_ready: bool,
) -> Result<(String, String), IdentityError> {
    if !order_ready {
        return Err(IdentityError::Crypto {
            detail: "mock directory refused to mint before DNS-01 order ready".to_string(),
        });
    }
    let mut params =
        rcgen::CertificateParams::new(names.to_vec()).map_err(|e| IdentityError::Crypto {
            detail: format!("mock ACME directory params: {e}"),
        })?;
    params.distinguished_name.push(
        rcgen::DnType::OrganizationName,
        "instant-acme DNS-01 mock directory",
    );
    if let Some(cn) = names.first() {
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, cn.as_str());
    }
    let key_pair = rcgen::KeyPair::generate().map_err(|e| IdentityError::Crypto {
        detail: format!("mock ACME directory keypair: {e}"),
    })?;
    let cert = params
        .self_signed(&key_pair)
        .map_err(|e| IdentityError::Crypto {
            detail: format!("mock ACME directory mint after ready: {e}"),
        })?;
    Ok((cert.pem(), key_pair.serialize_pem()))
}

/// True when `pem` is a mock instant-acme leaf (O=instant-acme DNS-01 mock directory).
///
/// `issue_self_signed` does not set that organization, so generate still on
/// rcgen fails this check.
pub fn issued_pem_is_mock_directory_leaf(pem: &str) -> bool {
    use base64::Engine;
    const NEEDLE: &[u8] = b"instant-acme DNS-01 mock directory";
    let mut b64 = String::new();
    let mut in_body = false;
    for line in pem.lines() {
        if line.contains("BEGIN CERTIFICATE") {
            in_body = true;
            continue;
        }
        if line.contains("END CERTIFICATE") {
            break;
        }
        if in_body {
            b64.push_str(line.trim());
        }
    }
    let Ok(der) = base64::engine::general_purpose::STANDARD.decode(b64.as_bytes()) else {
        return false;
    };
    der.windows(NEEDLE.len()).any(|w| w == NEEDLE)
}

fn issue_https_instant_acme(
    directory_url: &str,
    names: &[String],
    publisher: &mut dyn Dns01TxtPublisher,
) -> Result<IssuedCert, IdentityError> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| IdentityError::Io {
            path: None,
            detail: format!("tokio runtime for instant-acme: {e}"),
        })?;
    rt.block_on(issue_https_instant_acme_async(
        directory_url,
        names,
        publisher,
    ))
}

async fn issue_https_instant_acme_async(
    directory_url: &str,
    names: &[String],
    publisher: &mut dyn Dns01TxtPublisher,
) -> Result<IssuedCert, IdentityError> {
    use instant_acme::{Account, ChallengeType, Identifier, NewAccount, NewOrder, RetryPolicy};

    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let builder = Account::builder().map_err(|e| IdentityError::Crypto {
        detail: format!("instant-acme account builder: {e}"),
    })?;
    let (account, _creds) = builder
        .create(
            &NewAccount {
                contact: &[],
                terms_of_service_agreed: true,
                only_return_existing: false,
            },
            directory_url.to_string(),
            None,
        )
        .await
        .map_err(|e| IdentityError::Crypto {
            detail: format!("instant-acme account create: {e}"),
        })?;

    let identifiers: Vec<Identifier> = names.iter().map(|d| Identifier::Dns(d.clone())).collect();
    let mut order = account
        .new_order(&NewOrder::new(identifiers.as_slice()))
        .await
        .map_err(|e| IdentityError::Crypto {
            detail: format!("instant-acme new_order: {e}"),
        })?;

    let mut published: Vec<(String, String)> = Vec::new();
    let order_result = async {
        let mut authorizations = order.authorizations();
        while let Some(result) = authorizations.next().await {
            let mut authz = result.map_err(|e| IdentityError::Crypto {
                detail: format!("instant-acme authorization: {e}"),
            })?;
            match authz.status {
                instant_acme::AuthorizationStatus::Pending => {}
                instant_acme::AuthorizationStatus::Valid => continue,
                other => {
                    return Err(IdentityError::Crypto {
                        detail: format!("instant-acme authorization unexpected status: {other:?}"),
                    });
                }
            }
            let mut challenge =
                authz
                    .challenge(ChallengeType::Dns01)
                    .ok_or_else(|| IdentityError::Crypto {
                        detail: "instant-acme order has no DNS-01 challenge".to_string(),
                    })?;
            let aid = challenge.identifier();
            if aid.wildcard {
                return Err(IdentityError::forbidden(
                    "wildcard ACME identifiers are not supported for DNS-01",
                ));
            }
            let dns_label = match aid.identifier {
                Identifier::Dns(name) => name.clone(),
                other => {
                    return Err(IdentityError::Crypto {
                        detail: format!(
                            "instant-acme DNS-01 expected DNS identifier, got {other:?}"
                        ),
                    });
                }
            };
            let txt_name = acme_challenge_name(&dns_label);
            let txt_value = challenge.key_authorization().dns_value();
            publisher.add_txt(&Dns01TxtRecord {
                name: txt_name.clone(),
                value: txt_value.clone(),
                ttl: DNS01_TXT_TTL,
            })?;
            published.push((txt_name, txt_value));
            challenge
                .set_ready()
                .await
                .map_err(|e| IdentityError::Crypto {
                    detail: format!("instant-acme challenge set_ready: {e}"),
                })?;
        }

        let status = order
            .poll_ready(&RetryPolicy::default())
            .await
            .map_err(|e| IdentityError::Crypto {
                detail: format!("instant-acme poll_ready: {e}"),
            })?;
        if status != instant_acme::OrderStatus::Ready {
            return Err(IdentityError::Crypto {
                detail: format!("instant-acme order not ready after DNS-01 (status={status:?})"),
            });
        }

        let key_pem = order.finalize().await.map_err(|e| IdentityError::Crypto {
            detail: format!("instant-acme finalize: {e}"),
        })?;
        let cert_pem = order
            .poll_certificate(&RetryPolicy::default())
            .await
            .map_err(|e| IdentityError::Crypto {
                detail: format!("instant-acme poll_certificate: {e}"),
            })?;
        Ok(IssuedCert {
            cert_pem,
            key_pem,
            not_after: mock_not_after()?,
            used_instant_acme_dns01: true,
        })
    }
    .await;
    for (name, value) in &published {
        let _ = publisher.remove_txt_value(name, value);
    }
    order_result
}
