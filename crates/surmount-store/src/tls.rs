//! rustls TLS 1.3 for TCP PostgreSQL. Unix sockets use NoTls in the pool.

use std::fs::File;
use std::future::Future;
use std::io::{self, BufReader};
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Once};
use std::task::{Context, Poll};

use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use rustls::{ClientConfig, RootCertStore};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio_postgres::tls::{ChannelBinding, MakeTlsConnect, TlsConnect, TlsStream};
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream as RustlsClientStream;

use crate::error::{Result, StoreError};
use crate::types::StoreConfig;

static INSTALL_PROVIDER: Once = Once::new();

pub fn install_aws_lc() {
    INSTALL_PROVIDER.call_once(|| {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    });
}

pub fn is_unix_host(host: &str) -> bool {
    host.starts_with('/')
}

pub fn make_tls(config: &StoreConfig) -> Result<MakeRustlsConnect> {
    install_aws_lc();
    let cert_path = config.tls_cert_path.as_deref().ok_or_else(|| {
        StoreError::Config("TCP PostgreSQL requires rustls client certificate paths".to_string())
    })?;
    let key_path = config.tls_key_path.as_deref().ok_or_else(|| {
        StoreError::Config("TCP PostgreSQL requires rustls client key path".to_string())
    })?;
    let certs = load_certs(cert_path)?;
    let key = load_key(key_path)?;
    let mut roots = RootCertStore::empty();
    for cert in &certs {
        roots
            .add(cert.clone())
            .map_err(|err| StoreError::Config(format!("rustls root: {err}")))?;
    }
    let provider = rustls::crypto::aws_lc_rs::default_provider();
    let rustls_config = ClientConfig::builder_with_provider(provider.into())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|err| StoreError::Config(format!("rustls TLS 1.3 client: {err}")))?
        .with_root_certificates(roots)
        .with_client_auth_cert(certs, key)
        .map_err(|err| StoreError::Config(format!("rustls client auth: {err}")))?;
    Ok(MakeRustlsConnect {
        connector: TlsConnector::from(Arc::new(rustls_config)),
    })
}

fn load_certs(path: &Path) -> Result<Vec<CertificateDer<'static>>> {
    let file =
        File::open(path).map_err(|err| StoreError::Path(path.to_path_buf(), err.to_string()))?;
    let mut reader = BufReader::new(file);
    rustls_pemfile::certs(&mut reader)
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|err| StoreError::Path(path.to_path_buf(), format!("pem certs: {err}")))
}

fn load_key(path: &Path) -> Result<PrivateKeyDer<'static>> {
    let file =
        File::open(path).map_err(|err| StoreError::Path(path.to_path_buf(), err.to_string()))?;
    let mut reader = BufReader::new(file);
    let key = rustls_pemfile::private_key(&mut reader)
        .map_err(|err| StoreError::Path(path.to_path_buf(), format!("pem key: {err}")))?;
    key.ok_or_else(|| StoreError::Path(path.to_path_buf(), "no private key in pem".to_string()))
}

#[derive(Clone)]
pub struct MakeRustlsConnect {
    connector: TlsConnector,
}

pub struct RustlsConnect {
    connector: TlsConnector,
    domain: ServerName<'static>,
}

pub struct RustlsStream<S>(RustlsClientStream<S>);

impl<S> MakeTlsConnect<S> for MakeRustlsConnect
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    type Stream = RustlsStream<S>;
    type TlsConnect = RustlsConnect;
    type Error = rustls::pki_types::InvalidDnsNameError;

    fn make_tls_connect(
        &mut self,
        domain: &str,
    ) -> std::result::Result<RustlsConnect, Self::Error> {
        let domain = ServerName::try_from(domain.to_string())?;
        Ok(RustlsConnect {
            connector: self.connector.clone(),
            domain,
        })
    }
}

impl<S> TlsConnect<S> for RustlsConnect
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    type Stream = RustlsStream<S>;
    type Error = io::Error;
    type Future =
        Pin<Box<dyn Future<Output = std::result::Result<RustlsStream<S>, io::Error>> + Send>>;

    fn connect(self, stream: S) -> Self::Future {
        let RustlsConnect { connector, domain } = self;
        Box::pin(async move {
            let s = connector.connect(domain, stream).await?;
            Ok(RustlsStream(s))
        })
    }
}

impl<S> TlsStream for RustlsStream<S>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    fn channel_binding(&self) -> ChannelBinding {
        ChannelBinding::none()
    }
}

impl<S> AsyncRead for RustlsStream<S>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_read(cx, buf)
    }
}

impl<S> AsyncWrite for RustlsStream<S>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(cx)
    }
}
