//! rustls TLS 1.3 inter-node tunnel. Mutual auth. Host keys stay on this host.

use std::fs;
use std::net::SocketAddr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use rustls::server::WebPkiClientVerifier;
use rustls::{ClientConfig, RootCertStore, ServerConfig};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio_rustls::{TlsAcceptor, TlsConnector};

use crate::error::{Error, Result};

const TLS13: &[&rustls::SupportedProtocolVersion] = &[&rustls::version::TLS13];

/// Load a required host file. Missing path is config (EX_CONFIG). Never print bytes.
fn require_host_file(path: &Path, what: &str) -> Result<()> {
    match path.symlink_metadata() {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            Err(Error::Path(path.to_path_buf(), format!("missing {what}")))
        }
        Err(err) => Err(Error::Path(
            path.to_path_buf(),
            format!("{what} unreadable: {err}"),
        )),
        Ok(meta) if meta.file_type().is_symlink() => Err(Error::Config(format!(
            "refusing symlink {what}: {}",
            path.display()
        ))),
        Ok(_) => Ok(()),
    }
}

fn refuse_world_readable(path: &Path) -> Result<()> {
    let mode = fs::metadata(path)
        .map_err(|err| Error::Path(path.to_path_buf(), format!("stat: {err}")))?
        .permissions()
        .mode();
    if mode & 0o077 != 0 {
        return Err(Error::Config(format!(
            "refusing world-accessible key {}",
            path.display()
        )));
    }
    Ok(())
}

fn load_certs(path: &Path) -> Result<Vec<CertificateDer<'static>>> {
    require_host_file(path, "certificate")?;
    CertificateDer::pem_file_iter(path)
        .map_err(|err| Error::Path(path.to_path_buf(), format!("pem certs: {err}")))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|err| Error::Path(path.to_path_buf(), format!("pem certs: {err}")))
}

fn load_key(path: &Path) -> Result<PrivateKeyDer<'static>> {
    require_host_file(path, "private key")?;
    refuse_world_readable(path)?;
    if let Ok(key) = PrivateKeyDer::from_pem_file(path) {
        return Ok(key);
    }
    let bytes = fs::read(path)
        .map_err(|err| Error::Path(path.to_path_buf(), format!("missing private key: {err}")))?;
    Ok(PrivateKeyDer::Pkcs8(bytes.into()))
}

fn install_aws_lc() -> Result<()> {
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .map_err(|_| Error::Config("rustls aws-lc-rs provider already set".to_string()))
        .or(Ok(()))
}

/// Server requires a client certificate signed/pinned by `peer_cert_path`.
pub fn tls13_server_config(
    cert_path: &Path,
    key_path: &Path,
    peer_cert_path: &Path,
) -> Result<Arc<ServerConfig>> {
    install_aws_lc()?;
    let certs = load_certs(cert_path)?;
    if certs.is_empty() {
        return Err(Error::Path(
            cert_path.to_path_buf(),
            "missing certificate bytes".to_string(),
        ));
    }
    let key = load_key(key_path)?;
    let peer_certs = load_certs(peer_cert_path)?;
    if peer_certs.is_empty() {
        return Err(Error::Path(
            peer_cert_path.to_path_buf(),
            "missing peer certificate".to_string(),
        ));
    }
    let mut roots = RootCertStore::empty();
    for cert in peer_certs {
        roots
            .add(cert)
            .map_err(|err| Error::Config(format!("peer cert: {err}")))?;
    }
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = WebPkiClientVerifier::builder_with_provider(Arc::new(roots), provider.clone())
        .build()
        .map_err(|err| Error::Config(format!("client cert verifier: {err}")))?;
    let config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(TLS13)
        .map_err(|err| Error::Config(format!("TLS 1.3: {err}")))?
        .with_client_cert_verifier(verifier)
        .with_single_cert(certs, key)
        .map_err(|err| Error::Config(format!("server cert: {err}")))?;
    Ok(Arc::new(config))
}

/// Client presents this host's cert and trusts the peer cert.
pub fn tls13_client_config(
    cert_path: &Path,
    key_path: &Path,
    peer_cert_path: &Path,
) -> Result<Arc<ClientConfig>> {
    install_aws_lc()?;
    let certs = load_certs(cert_path)?;
    if certs.is_empty() {
        return Err(Error::Path(
            cert_path.to_path_buf(),
            "missing certificate bytes".to_string(),
        ));
    }
    let key = load_key(key_path)?;
    let peer_certs = load_certs(peer_cert_path)?;
    if peer_certs.is_empty() {
        return Err(Error::Path(
            peer_cert_path.to_path_buf(),
            "missing peer certificate".to_string(),
        ));
    }
    let mut roots = RootCertStore::empty();
    for cert in &peer_certs {
        roots
            .add(cert.clone())
            .map_err(|err| Error::Config(format!("peer cert: {err}")))?;
    }
    let provider = rustls::crypto::aws_lc_rs::default_provider();
    let config = ClientConfig::builder_with_provider(provider.into())
        .with_protocol_versions(TLS13)
        .map_err(|err| Error::Config(format!("TLS 1.3: {err}")))?
        .with_root_certificates(roots)
        .with_client_auth_cert(certs, key)
        .map_err(|err| Error::Config(format!("client cert: {err}")))?;
    Ok(Arc::new(config))
}

#[derive(Clone, Debug)]
pub struct InterlinkRuntime {
    pub cert: PathBuf,
    pub key: PathBuf,
    pub peer_cert: PathBuf,
    pub listen_port: u16,
    pub peer_address: Option<String>,
}

/// Accept TLS clients and optionally connect to the peer. Does not return until stop.
pub async fn run_accept_connect_loop(
    cfg: InterlinkRuntime,
    mut stop: watch::Receiver<bool>,
) -> Result<()> {
    let server = tls13_server_config(&cfg.cert, &cfg.key, &cfg.peer_cert)?;
    let client = tls13_client_config(&cfg.cert, &cfg.key, &cfg.peer_cert)?;
    let listen: SocketAddr = SocketAddr::from(([0, 0, 0, 0], cfg.listen_port));
    let listener = TcpListener::bind(listen).await?;
    let acceptor = TlsAcceptor::from(server);
    let connector = TlsConnector::from(client);

    if let Some(peer) = cfg.peer_address.clone() {
        let connector = connector.clone();
        tokio::spawn(async move {
            let _ = outbound_connect_loop(connector, peer, cfg.listen_port).await;
        });
    }

    loop {
        tokio::select! {
            _ = stop.changed() => {
                if *stop.borrow() {
                    return Ok(());
                }
            }
            accepted = listener.accept() => {
                match accepted {
                    Ok((tcp, _)) => {
                        let acceptor = acceptor.clone();
                        tokio::spawn(async move {
                            let _ = serve_one(acceptor, tcp).await;
                        });
                    }
                    Err(_) => {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                }
            }
        }
    }
}

async fn serve_one(acceptor: TlsAcceptor, tcp: TcpStream) -> Result<()> {
    let mut tls = acceptor
        .accept(tcp)
        .await
        .map_err(|err| Error::Config(format!("tls accept: {err}")))?;
    let mut buf = [0u8; 512];
    match tls.read(&mut buf).await {
        Ok(0) => Ok(()),
        Ok(n) => {
            let _ = tls.write_all(&buf[..n]).await;
            Ok(())
        }
        Err(err) => Err(Error::from(err)),
    }
}

async fn outbound_connect_loop(connector: TlsConnector, peer: String, port: u16) -> Result<()> {
    let addr = if peer.contains(':') {
        peer
    } else {
        format!("{peer}:{port}")
    };
    loop {
        match TcpStream::connect(&addr).await {
            Ok(tcp) => {
                let name = ServerName::try_from("localhost")
                    .map_err(|_| Error::Config("server name".to_string()))?
                    .to_owned();
                match connector.connect(name, tcp).await {
                    Ok(mut tls) => {
                        let _ = tls.write_all(b"interlink").await;
                        let mut buf = [0u8; 32];
                        let _ = tls.read(&mut buf).await;
                    }
                    Err(_) => tokio::time::sleep(Duration::from_secs(1)).await,
                }
            }
            Err(_) => tokio::time::sleep(Duration::from_secs(1)).await,
        }
    }
}

/// Blocking entry used by `surmount-interlink`.
pub fn run_blocking(cfg: InterlinkRuntime) -> Result<()> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    rt.block_on(async move {
        let (tx, rx) = watch::channel(false);
        tokio::spawn(async move {
            let _ = tokio::signal::ctrl_c().await;
            let _ = tx.send(true);
        });
        run_accept_connect_loop(cfg, rx).await
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;

    use rustls::pki_types::pem::PemObject;
    use tempfile::TempDir;

    fn write_mode(path: &Path, data: &[u8], mode: u32) {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(mode)
            .open(path)
            .unwrap();
        f.write_all(data).unwrap();
    }

    fn pair_pems(dir: &Path, a: &str, b: &str) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
        let ka = rcgen::KeyPair::generate().unwrap();
        let kb = rcgen::KeyPair::generate().unwrap();
        let mut pa = rcgen::CertificateParams::new(vec!["localhost".into()]).unwrap();
        pa.distinguished_name.push(rcgen::DnType::CommonName, a);
        pa.extended_key_usages = vec![
            rcgen::ExtendedKeyUsagePurpose::ServerAuth,
            rcgen::ExtendedKeyUsagePurpose::ClientAuth,
        ];
        let mut pb = rcgen::CertificateParams::new(vec!["localhost".into()]).unwrap();
        pb.distinguished_name.push(rcgen::DnType::CommonName, b);
        pb.extended_key_usages = vec![
            rcgen::ExtendedKeyUsagePurpose::ServerAuth,
            rcgen::ExtendedKeyUsagePurpose::ClientAuth,
        ];
        let ca = pa.self_signed(&ka).unwrap();
        let cb = pb.self_signed(&kb).unwrap();
        let cert_a = dir.join("a.pem");
        let key_a = dir.join("a.key");
        let cert_b = dir.join("b.pem");
        let key_b = dir.join("b.key");
        write_mode(&cert_a, ca.pem().as_bytes(), 0o644);
        write_mode(&key_a, ka.serialize_pem().as_bytes(), 0o400);
        write_mode(&cert_b, cb.pem().as_bytes(), 0o644);
        write_mode(&key_b, kb.serialize_pem().as_bytes(), 0o400);
        (cert_a, key_a, cert_b, key_b)
    }

    #[test]
    fn missing_cert_is_missing_path() {
        let err = tls13_server_config(
            Path::new("/tmp/surmount-missing-interlink-cert.pem"),
            Path::new("/tmp/surmount-missing-interlink-key.pem"),
            Path::new("/tmp/surmount-missing-interlink-peer.pem"),
        )
        .unwrap_err();
        assert!(err.is_missing_path());
    }

    #[test]
    fn mtls_handshake_requires_client_cert() {
        let dir = TempDir::new().unwrap();
        let (cert_a, key_a, cert_b, key_b) = pair_pems(dir.path(), "node-a", "node-b");
        let server = tls13_server_config(&cert_a, &key_a, &cert_b).expect("server mTLS");
        let client = tls13_client_config(&cert_b, &key_b, &cert_a).expect("client mTLS");
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let acceptor = TlsAcceptor::from(server);
            let connector = TlsConnector::from(client);
            let server_task = tokio::spawn(async move {
                let (tcp, _) = listener.accept().await.unwrap();
                let mut tls = acceptor.accept(tcp).await.expect("client cert required");
                let mut buf = [0u8; 8];
                let n = tls.read(&mut buf).await.unwrap();
                tls.write_all(&buf[..n]).await.unwrap();
            });
            let tcp = TcpStream::connect(addr).await.unwrap();
            let name = ServerName::try_from("localhost").unwrap().to_owned();
            let mut tls = connector.connect(name, tcp).await.expect("mTLS connect");
            tls.write_all(b"hello-ha").await.unwrap();
            let mut buf = [0u8; 8];
            tls.read_exact(&mut buf).await.unwrap();
            assert_eq!(&buf, b"hello-ha");
            server_task.await.unwrap();
        });
    }

    #[test]
    fn handshake_without_client_cert_fails() {
        let dir = TempDir::new().unwrap();
        let (cert_a, key_a, cert_b, _key_b) = pair_pems(dir.path(), "node-a", "node-b");
        let server = tls13_server_config(&cert_a, &key_a, &cert_b).expect("server mTLS");
        let mut roots = RootCertStore::empty();
        for cert in CertificateDer::pem_file_iter(&cert_a).unwrap() {
            roots.add(cert.unwrap()).unwrap();
        }
        let provider = rustls::crypto::aws_lc_rs::default_provider();
        let anon = ClientConfig::builder_with_provider(provider.into())
            .with_protocol_versions(TLS13)
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let acceptor = TlsAcceptor::from(server);
            let server_task = tokio::spawn(async move {
                let (tcp, _) = listener.accept().await.unwrap();
                acceptor.accept(tcp).await
            });
            let tcp = TcpStream::connect(addr).await.unwrap();
            let connector = TlsConnector::from(Arc::new(anon));
            let name = ServerName::try_from("localhost").unwrap().to_owned();
            let client_res = connector.connect(name, tcp).await;
            let server_res = server_task.await.unwrap();
            assert!(client_res.is_err() || server_res.is_err());
        });
    }
}
