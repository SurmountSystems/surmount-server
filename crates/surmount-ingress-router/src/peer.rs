//! Pinned inter-node rustls mutual TLS plus signed envelopes.
//!
//! Unknown peer certificates fail. Replayed frames fail. Tests generate
//! rustls identities in memory and never load host private keys.

use std::collections::HashMap;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::net::SocketAddr;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{
    ClientConfig, DigitallySignedStruct, DistinguishedName, Error as RustlsError, ServerConfig,
    SignatureScheme,
};
use serde::{Deserialize, Serialize};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::{TlsAcceptor, TlsConnector};

use crate::keys::{
    KeyError, PublicKeyBundle, hex_decode, hex_encode, sign_envelope, verify_envelope,
};
use crate::types::{
    Epoch, INTERNODE_ALPN, INTERNODE_MAX_FRAME_BYTES, NodeId, SIGNED_ENVELOPE_SCHEMA,
    SignedEnvelope,
};
use ed25519_dalek::SigningKey;

/// Inter-node ALPN. Same wire value as [`INTERNODE_ALPN`].
pub const PEER_ALPN: &str = INTERNODE_ALPN;

/// Replay window for nonces (seconds).
const REPLAY_WINDOW_SECONDS: i64 = 120;

/// Allowed clock skew for peer timestamps (seconds).
const TIMESTAMP_SKEW_SECONDS: i64 = 30;

/// Incoming hop_count must be 0. Forwarding sets hop_count to 1 and stops.
const MAX_HOP_COUNT: u8 = 1;

/// In-memory rustls identity. Private key bytes stay in this process.
#[derive(Clone)]
pub struct PinnedTlsIdentity {
    node: NodeId,
    cert_der: Vec<u8>,
    key_der: Vec<u8>,
}

impl fmt::Debug for PinnedTlsIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PinnedTlsIdentity")
            .field("node", &self.node)
            .field("cert_len", &self.cert_der.len())
            .finish_non_exhaustive()
    }
}

impl PinnedTlsIdentity {
    pub const CERT_FILE: &'static str = "cert.der";
    pub const KEY_FILE: &'static str = "key.der";

    pub fn from_der(node: NodeId, cert_der: Vec<u8>, key_der: Vec<u8>) -> Self {
        Self {
            node,
            cert_der,
            key_der,
        }
    }

    pub fn node(&self) -> NodeId {
        self.node
    }

    pub fn cert_der(&self) -> &[u8] {
        &self.cert_der
    }

    fn rustls_cert(&self) -> CertificateDer<'static> {
        CertificateDer::from(self.cert_der.clone())
    }

    fn rustls_key(&self) -> PrivateKeyDer<'static> {
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key_der.clone()))
    }

    /// Process-local rustls identity. Never reads `/var/lib/surmount/secrets`.
    pub fn generate_in_memory(node: NodeId) -> Result<Self, PeerError> {
        use rcgen::{CertificateParams, DnType, KeyPair};
        let name = node.as_str().to_string();
        let key_pair = KeyPair::generate().map_err(|e| PeerError::Tls {
            detail: e.to_string(),
        })?;
        let mut params =
            CertificateParams::new(vec![name.clone()]).map_err(|e| PeerError::Tls {
                detail: e.to_string(),
            })?;
        params.distinguished_name.push(DnType::CommonName, name);
        let cert = params.self_signed(&key_pair).map_err(|e| PeerError::Tls {
            detail: e.to_string(),
        })?;
        Ok(Self::from_der(
            node,
            cert.der().as_ref().to_vec(),
            key_pair.serialize_der(),
        ))
    }

    /// Load durable rustls identity from `dir` (`cert.der` + `key.der`).
    /// Creates the pair if missing. Host private keys under `secrets/` never move.
    pub fn load_or_create(node: NodeId, dir: impl AsRef<Path>) -> Result<Self, PeerError> {
        let dir = dir.as_ref();
        refuse_host_secret_path(dir)?;
        let cert_path = dir.join(Self::CERT_FILE);
        let key_path = dir.join(Self::KEY_FILE);
        match (cert_path.exists(), key_path.exists()) {
            (true, true) => Self::load_from_der_files(node, &cert_path, &key_path),
            (false, false) => {
                let identity = Self::generate_in_memory(node)?;
                identity.persist_under(dir)?;
                Ok(identity)
            }
            _ => Err(PeerError::Tls {
                detail: "durable mtls identity is incomplete (need cert.der and key.der)"
                    .to_string(),
            }),
        }
    }

    fn load_from_der_files(
        node: NodeId,
        cert_path: &Path,
        key_path: &Path,
    ) -> Result<Self, PeerError> {
        refuse_host_secret_path(cert_path)?;
        refuse_host_secret_path(key_path)?;
        let cert_der = fs::read(cert_path).map_err(|e| PeerError::Tls {
            detail: e.to_string(),
        })?;
        let key_der = fs::read(key_path).map_err(|e| PeerError::Tls {
            detail: e.to_string(),
        })?;
        if cert_der.is_empty() || key_der.is_empty() {
            return Err(PeerError::Tls {
                detail: "durable mtls identity is empty".to_string(),
            });
        }
        Ok(Self::from_der(node, cert_der, key_der))
    }

    fn persist_under(&self, dir: &Path) -> Result<(), PeerError> {
        refuse_host_secret_path(dir)?;
        let mut builder = fs::DirBuilder::new();
        builder.mode(0o750);
        builder.recursive(true);
        builder.create(dir).map_err(|e| PeerError::Tls {
            detail: e.to_string(),
        })?;
        let cert_path = dir.join(Self::CERT_FILE);
        let key_path = dir.join(Self::KEY_FILE);
        fs::write(&cert_path, &self.cert_der).map_err(|e| PeerError::Tls {
            detail: e.to_string(),
        })?;
        let mut opts = OpenOptions::new();
        opts.write(true).create(true).truncate(true).mode(0o600);
        let mut key = opts.open(&key_path).map_err(|e| PeerError::Tls {
            detail: e.to_string(),
        })?;
        key.write_all(&self.key_der).map_err(|e| PeerError::Tls {
            detail: e.to_string(),
        })?;
        Ok(())
    }
}

fn refuse_host_secret_path(path: &Path) -> Result<(), PeerError> {
    let s = path.to_string_lossy();
    if s.contains("/nix/store/") {
        return Err(PeerError::Tls {
            detail: "mtls identity must not be under /nix/store".to_string(),
        });
    }
    if s.contains("/secrets/") {
        return Err(PeerError::Tls {
            detail: "host private keys never move".to_string(),
        });
    }
    Ok(())
}

/// JSON payload inside a signed peer envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeerFrame {
    pub sender: NodeId,
    pub recipient: NodeId,
    pub epoch: Epoch,
    pub nonce: String,
    pub timestamp: i64,
    pub hop_count: u8,
    pub payload_type: String,
    pub payload: String,
}

/// Pinned-peer acceptor on one host. Holds public keys and pinned certs only.
#[derive(Clone)]
pub struct PeerLink {
    local: NodeId,
    current_epoch: Epoch,
    pinned: HashMap<NodeId, [u8; 32]>,
    pinned_certs: HashMap<NodeId, Vec<u8>>,
    local_tls: Option<PinnedTlsIdentity>,
    seen_nonces: HashMap<[u8; 16], i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeerError {
    Unsigned,
    BadSignature,
    UnknownPeer { node: NodeId },
    UnknownPeerCertificate,
    StaleEpoch { current: u64, attempted: u64 },
    Replay,
    ClockSkew { timestamp: i64, now: i64 },
    OneHopLimit { hop_count: u8 },
    WrongRecipient { expected: NodeId, got: NodeId },
    FrameTooLarge { len: usize },
    Decode { detail: String },
    Tls { detail: String },
}

impl fmt::Display for PeerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsigned => f.write_str("peer frame is unsigned"),
            Self::BadSignature => f.write_str("peer frame signature is invalid"),
            Self::UnknownPeer { node } => write!(f, "peer {node} is not pinned"),
            Self::UnknownPeerCertificate => f.write_str("peer certificate is not in the pin set"),
            Self::StaleEpoch { current, attempted } => {
                write!(f, "stale peer epoch {attempted} (have {current})")
            }
            Self::Replay => f.write_str("peer nonce replayed inside the 120 second window"),
            Self::ClockSkew { timestamp, now } => {
                write!(f, "peer timestamp {timestamp} skewed from {now}")
            }
            Self::OneHopLimit { hop_count } => {
                write!(f, "peer hop_count {hop_count} exceeds the one-hop limit")
            }
            Self::WrongRecipient { expected, got } => {
                write!(f, "peer recipient {got} is not local {expected}")
            }
            Self::FrameTooLarge { len } => write!(f, "peer frame {len} exceeds 16 MiB"),
            Self::Decode { detail } => write!(f, "peer frame decode: {detail}"),
            Self::Tls { detail } => write!(f, "peer tls: {detail}"),
        }
    }
}

impl std::error::Error for PeerError {}

impl From<KeyError> for PeerError {
    fn from(err: KeyError) -> Self {
        match err {
            KeyError::BadSignature => Self::Unsigned,
            KeyError::UnknownKey { node } => Self::UnknownPeer { node },
            KeyError::StaleEpoch { current, attempted } => Self::StaleEpoch { current, attempted },
            other => Self::Decode {
                detail: other.to_string(),
            },
        }
    }
}

impl PeerLink {
    pub fn new(local: NodeId, current_epoch: Epoch) -> Self {
        Self {
            local,
            current_epoch,
            pinned: HashMap::new(),
            pinned_certs: HashMap::new(),
            local_tls: None,
            seen_nonces: HashMap::new(),
        }
    }

    pub fn local(&self) -> NodeId {
        self.local
    }

    pub fn current_epoch(&self) -> Epoch {
        self.current_epoch
    }

    pub fn set_epoch(&mut self, epoch: Epoch) {
        self.current_epoch = epoch;
    }

    /// In-memory rustls identity for this node. Never a host key file.
    pub fn set_local_tls_identity(&mut self, identity: PinnedTlsIdentity) {
        self.local_tls = Some(identity);
    }

    pub fn pin_peer_certificate(&mut self, node: NodeId, cert_der: &[u8]) {
        self.pinned_certs.insert(node, cert_der.to_vec());
    }

    /// Pin a peer rustls certificate from config (DER hex). Empty is a no-op.
    pub fn pin_peer_certificate_hex(
        &mut self,
        node: NodeId,
        der_hex: &str,
    ) -> Result<(), PeerError> {
        if der_hex.trim().is_empty() {
            return Ok(());
        }
        let der = hex_decode(der_hex).map_err(|e| PeerError::Decode {
            detail: e.to_string(),
        })?;
        self.pin_peer_certificate(node, &der);
        Ok(())
    }

    pub fn pin_public(&mut self, node: NodeId, ed25519_public_hex: &str) -> Result<(), PeerError> {
        let bytes = hex_decode(ed25519_public_hex).map_err(|e| PeerError::Decode {
            detail: e.to_string(),
        })?;
        if bytes.len() != 32 {
            return Err(PeerError::Decode {
                detail: "ed25519 public key must be 32 bytes".to_string(),
            });
        }
        let mut key = [0u8; 32];
        key.copy_from_slice(&bytes);
        self.pinned.insert(node, key);
        Ok(())
    }

    pub fn pin_bundle(&mut self, bundle: &PublicKeyBundle) -> Result<(), PeerError> {
        self.pin_public(bundle.node, &bundle.ed25519_public)
    }

    /// Encode a length-prefixed inter-node frame.
    pub fn encode_frame(payload: &[u8]) -> Result<Vec<u8>, PeerError> {
        if payload.len() > INTERNODE_MAX_FRAME_BYTES {
            return Err(PeerError::FrameTooLarge { len: payload.len() });
        }
        let len = u32::try_from(payload.len())
            .map_err(|_| PeerError::FrameTooLarge { len: payload.len() })?;
        let mut out = Vec::with_capacity(4 + payload.len());
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(payload);
        Ok(out)
    }

    /// Decode a length-prefixed inter-node frame.
    pub fn decode_frame(bytes: &[u8]) -> Result<&[u8], PeerError> {
        if bytes.len() < 4 {
            return Err(PeerError::Decode {
                detail: "truncated length prefix".to_string(),
            });
        }
        let len = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        if len > INTERNODE_MAX_FRAME_BYTES {
            return Err(PeerError::FrameTooLarge { len });
        }
        if bytes.len() != 4 + len {
            return Err(PeerError::Decode {
                detail: "length prefix does not match buffer".to_string(),
            });
        }
        Ok(&bytes[4..])
    }

    /// rustls server config: mandatory client cert, pin set only.
    pub fn rustls_server_config(&self) -> Result<Arc<ServerConfig>, PeerError> {
        let local = self.local_tls.as_ref().ok_or(PeerError::Tls {
            detail: "local tls identity is missing".to_string(),
        })?;
        let provider = crypto_provider();
        let verifier = Arc::new(PinnedCertVerifier::from_pins(&self.pinned_certs));
        let mut config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| PeerError::Tls {
                detail: e.to_string(),
            })?
            .with_client_cert_verifier(verifier)
            .with_single_cert(vec![local.rustls_cert()], local.rustls_key())
            .map_err(|e| PeerError::Tls {
                detail: e.to_string(),
            })?;
        config.alpn_protocols = vec![PEER_ALPN.as_bytes().to_vec()];
        Ok(Arc::new(config))
    }

    /// rustls client config: send our cert, pin the peer cert.
    pub fn rustls_client_config(&self) -> Result<Arc<ClientConfig>, PeerError> {
        let local = self.local_tls.as_ref().ok_or(PeerError::Tls {
            detail: "local tls identity is missing".to_string(),
        })?;
        let provider = crypto_provider();
        let verifier = Arc::new(PinnedCertVerifier::from_pins(&self.pinned_certs));
        let mut config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| PeerError::Tls {
                detail: e.to_string(),
            })?
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_client_auth_cert(vec![local.rustls_cert()], local.rustls_key())
            .map_err(|e| PeerError::Tls {
                detail: e.to_string(),
            })?;
        config.alpn_protocols = vec![PEER_ALPN.as_bytes().to_vec()];
        Ok(Arc::new(config))
    }

    /// In-memory rustls handshake. Unknown peer certificates fail.
    pub fn complete_pinned_handshake(
        client_link: &Self,
        server_link: &Self,
        server_node: NodeId,
    ) -> Result<(), PeerError> {
        let client_cfg = client_link.rustls_client_config()?;
        let server_cfg = server_link.rustls_server_config()?;
        let server_name =
            ServerName::try_from(server_node.as_str().to_string()).map_err(|_| PeerError::Tls {
                detail: "invalid tls server name".to_string(),
            })?;
        let mut client =
            rustls::ClientConnection::new(client_cfg, server_name).map_err(|e| PeerError::Tls {
                detail: e.to_string(),
            })?;
        let mut server = rustls::ServerConnection::new(server_cfg).map_err(|e| PeerError::Tls {
            detail: e.to_string(),
        })?;
        pump_handshake(&mut client, &mut server)?;
        if client.alpn_protocol() != Some(PEER_ALPN.as_bytes())
            || server.alpn_protocol() != Some(PEER_ALPN.as_bytes())
        {
            return Err(PeerError::Tls {
                detail: "alpn is not surmount-ha/1".to_string(),
            });
        }
        Ok(())
    }

    /// Accept one pinned mTLS connection. Unknown peer certificates fail.
    pub async fn accept_mtls(
        &self,
        listener: &TcpListener,
    ) -> Result<(tokio_rustls::server::TlsStream<TcpStream>, SocketAddr), PeerError> {
        let (tcp, addr) = listener.accept().await.map_err(|e| PeerError::Tls {
            detail: e.to_string(),
        })?;
        let acceptor = TlsAcceptor::from(self.rustls_server_config()?);
        let tls = acceptor.accept(tcp).await.map_err(map_io_tls)?;
        Ok((tls, addr))
    }

    /// Connect with pinned mTLS. Unknown peer certificates fail.
    pub async fn connect_mtls(
        &self,
        addr: SocketAddr,
        server_node: NodeId,
    ) -> Result<tokio_rustls::client::TlsStream<TcpStream>, PeerError> {
        let connector = TlsConnector::from(self.rustls_client_config()?);
        let tcp = TcpStream::connect(addr).await.map_err(|e| PeerError::Tls {
            detail: e.to_string(),
        })?;
        let server_name =
            ServerName::try_from(server_node.as_str().to_string()).map_err(|_| PeerError::Tls {
                detail: "invalid tls server name".to_string(),
            })?;
        connector
            .connect(server_name, tcp)
            .await
            .map_err(map_io_tls)
    }

    /// Sign a peer frame with a host-local key. The private key is not copied.
    pub fn sign_frame(
        &self,
        key: &SigningKey,
        frame: &PeerFrame,
    ) -> Result<SignedEnvelope, PeerError> {
        let payload = serde_json::to_string(frame).map_err(|e| PeerError::Decode {
            detail: e.to_string(),
        })?;
        if payload.len() > INTERNODE_MAX_FRAME_BYTES {
            return Err(PeerError::FrameTooLarge { len: payload.len() });
        }
        let mut envelope = SignedEnvelope {
            schema: SIGNED_ENVELOPE_SCHEMA,
            key_id: String::new(),
            node: frame.sender,
            sequence: 1,
            epoch: frame.epoch,
            issued_at: frame.timestamp,
            expires_at: frame.timestamp.saturating_add(180),
            payload_type: "peer_frame".to_string(),
            payload,
            signature: String::new(),
        };
        sign_envelope(key, &mut envelope)?;
        Ok(envelope)
    }

    /// Accept a signed peer envelope. Unsigned, stale, replayed, skewed, and
    /// extra-hop frames fail closed.
    pub fn accept_envelope(
        &mut self,
        envelope: &SignedEnvelope,
        now: i64,
    ) -> Result<PeerFrame, PeerError> {
        if envelope.signature.trim().is_empty() {
            return Err(PeerError::Unsigned);
        }
        match verify_envelope(&self.pinned, envelope, now, self.current_epoch) {
            Ok(()) => {}
            Err(KeyError::BadSignature) => return Err(PeerError::BadSignature),
            Err(KeyError::FutureIssued) => {
                return Err(PeerError::ClockSkew {
                    timestamp: envelope.issued_at,
                    now,
                });
            }
            Err(other) => return Err(PeerError::from(other)),
        }
        let frame: PeerFrame =
            serde_json::from_str(&envelope.payload).map_err(|e| PeerError::Decode {
                detail: e.to_string(),
            })?;
        self.accept_frame(&frame, now)?;
        Ok(frame)
    }

    fn accept_frame(&mut self, frame: &PeerFrame, now: i64) -> Result<(), PeerError> {
        if frame.recipient != self.local {
            return Err(PeerError::WrongRecipient {
                expected: self.local,
                got: frame.recipient,
            });
        }
        if !self.pinned.contains_key(&frame.sender) {
            return Err(PeerError::UnknownPeer { node: frame.sender });
        }
        if frame.hop_count >= MAX_HOP_COUNT {
            return Err(PeerError::OneHopLimit {
                hop_count: frame.hop_count,
            });
        }
        if frame.epoch < self.current_epoch {
            return Err(PeerError::StaleEpoch {
                current: self.current_epoch.0,
                attempted: frame.epoch.0,
            });
        }
        let skew = (frame.timestamp - now).abs();
        if skew > TIMESTAMP_SKEW_SECONDS {
            return Err(PeerError::ClockSkew {
                timestamp: frame.timestamp,
                now,
            });
        }
        let nonce = parse_nonce(&frame.nonce)?;
        self.prune_nonces(now);
        if let Some(seen_at) = self.seen_nonces.get(&nonce) {
            if now.saturating_sub(*seen_at) <= REPLAY_WINDOW_SECONDS {
                return Err(PeerError::Replay);
            }
        }
        self.seen_nonces.insert(nonce, now);
        Ok(())
    }

    fn prune_nonces(&mut self, now: i64) {
        self.seen_nonces
            .retain(|_, seen_at| now.saturating_sub(*seen_at) <= REPLAY_WINDOW_SECONDS);
    }
}

fn crypto_provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::aws_lc_rs::default_provider())
}

fn map_rustls_error(err: RustlsError) -> PeerError {
    match err {
        RustlsError::InvalidCertificate(_) | RustlsError::NoCertificatesPresented => {
            PeerError::UnknownPeerCertificate
        }
        other => {
            let detail = other.to_string();
            if detail.to_ascii_lowercase().contains("certificate") {
                PeerError::UnknownPeerCertificate
            } else {
                PeerError::Tls { detail }
            }
        }
    }
}

fn map_io_tls(err: io::Error) -> PeerError {
    let detail = err.to_string();
    if detail.to_ascii_lowercase().contains("certificate") {
        PeerError::UnknownPeerCertificate
    } else {
        PeerError::Tls { detail }
    }
}

fn pump_handshake(
    client: &mut rustls::ClientConnection,
    server: &mut rustls::ServerConnection,
) -> Result<(), PeerError> {
    for _ in 0..64 {
        if !client.is_handshaking() && !server.is_handshaking() {
            return Ok(());
        }
        if client.wants_write() {
            let mut out = Vec::new();
            client.write_tls(&mut out).map_err(|e| PeerError::Tls {
                detail: e.to_string(),
            })?;
            feed_tls(&mut out.as_slice(), |cur| server.read_tls(cur))?;
            if let Err(err) = server.process_new_packets() {
                return Err(map_rustls_error(err));
            }
        }
        if server.wants_write() {
            let mut out = Vec::new();
            server.write_tls(&mut out).map_err(|e| PeerError::Tls {
                detail: e.to_string(),
            })?;
            feed_tls(&mut out.as_slice(), |cur| client.read_tls(cur))?;
            if let Err(err) = client.process_new_packets() {
                return Err(map_rustls_error(err));
            }
        }
    }
    Err(PeerError::Tls {
        detail: "pinned mTLS handshake did not complete".to_string(),
    })
}

fn feed_tls(
    cursor: &mut &[u8],
    mut read_tls: impl FnMut(&mut &[u8]) -> io::Result<usize>,
) -> Result<(), PeerError> {
    while !cursor.is_empty() {
        match read_tls(cursor) {
            Ok(0) => break,
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
            Err(err) => {
                return Err(PeerError::Tls {
                    detail: err.to_string(),
                });
            }
        }
    }
    Ok(())
}

/// DER pin set. Unknown certificates fail. Used as both client and server verifier.
#[derive(Debug)]
struct PinnedCertVerifier {
    pinned_ders: Vec<Vec<u8>>,
    subjects: Vec<DistinguishedName>,
}

impl PinnedCertVerifier {
    fn from_pins(pins: &HashMap<NodeId, Vec<u8>>) -> Self {
        Self {
            pinned_ders: pins.values().cloned().collect(),
            subjects: Vec::new(),
        }
    }

    fn pin_matches(&self, end_entity: &CertificateDer<'_>) -> bool {
        self.pinned_ders
            .iter()
            .any(|pinned| pinned.as_slice() == end_entity.as_ref())
    }

    fn verify_schemes() -> Vec<SignatureScheme> {
        vec![
            SignatureScheme::ECDSA_NISTP256_SHA256,
            SignatureScheme::ECDSA_NISTP384_SHA384,
            SignatureScheme::ED25519,
            SignatureScheme::RSA_PSS_SHA256,
            SignatureScheme::RSA_PKCS1_SHA256,
        ]
    }
}

impl ServerCertVerifier for PinnedCertVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, RustlsError> {
        if self.pin_matches(end_entity) {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(RustlsError::InvalidCertificate(
                rustls::CertificateError::UnknownIssuer,
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &rustls::crypto::aws_lc_rs::default_provider().signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &rustls::crypto::aws_lc_rs::default_provider().signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        Self::verify_schemes()
    }
}

impl ClientCertVerifier for PinnedCertVerifier {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &self.subjects
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, RustlsError> {
        if self.pin_matches(end_entity) {
            Ok(ClientCertVerified::assertion())
        } else {
            Err(RustlsError::InvalidCertificate(
                rustls::CertificateError::UnknownIssuer,
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &rustls::crypto::aws_lc_rs::default_provider().signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &rustls::crypto::aws_lc_rs::default_provider().signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        Self::verify_schemes()
    }

    fn offer_client_auth(&self) -> bool {
        true
    }

    fn client_auth_mandatory(&self) -> bool {
        true
    }
}

fn parse_nonce(text: &str) -> Result<[u8; 16], PeerError> {
    let bytes = hex_decode(text).map_err(|e| PeerError::Decode {
        detail: e.to_string(),
    })?;
    if bytes.len() != 16 {
        return Err(PeerError::Decode {
            detail: "nonce must be 16 bytes".to_string(),
        });
    }
    let mut nonce = [0u8; 16];
    nonce.copy_from_slice(&bytes);
    Ok(nonce)
}

/// Fresh 128-bit nonce as lowercase hex. Uses getrandom; fails if entropy is gone.
pub fn random_nonce_hex() -> Result<String, PeerError> {
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).map_err(|_| PeerError::Decode {
        detail: "getrandom entropy is unavailable".to_string(),
    })?;
    Ok(hex_encode(&nonce))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::HostSigningKeys;

    const NOW: i64 = 1_700_000_000;

    fn nonce(n: u8) -> String {
        hex_encode(&[n; 16])
    }

    fn signed_frame(
        keys: &HostSigningKeys,
        link: &PeerLink,
        epoch: Epoch,
        nonce: &str,
        timestamp: i64,
        hop_count: u8,
    ) -> SignedEnvelope {
        let frame = PeerFrame {
            sender: keys.node,
            recipient: link.local(),
            epoch,
            nonce: nonce.to_string(),
            timestamp,
            hop_count,
            payload_type: "probe".to_string(),
            payload: "{}".to_string(),
        };
        link.sign_frame(keys.signing_key(), &frame)
            .expect("sign peer frame")
    }

    #[test]
    fn ingress_peer_link_requires_pinned_mutual_tls() {
        let primary_tls =
            PinnedTlsIdentity::generate_in_memory(NodeId::Surmount1).expect("in-memory cert");
        let secondary_tls =
            PinnedTlsIdentity::generate_in_memory(NodeId::Surmount2).expect("in-memory cert");
        let stranger_tls =
            PinnedTlsIdentity::generate_in_memory(NodeId::Witness).expect("in-memory cert");

        let mut server = PeerLink::new(NodeId::Surmount2, Epoch(1));
        server.set_local_tls_identity(secondary_tls.clone());
        server.pin_peer_certificate(NodeId::Surmount1, primary_tls.cert_der());

        let mut client = PeerLink::new(NodeId::Surmount1, Epoch(1));
        client.set_local_tls_identity(primary_tls.clone());
        client.pin_peer_certificate(NodeId::Surmount2, secondary_tls.cert_der());

        PeerLink::complete_pinned_handshake(&client, &server, NodeId::Surmount2)
            .expect("pinned mutual TLS");

        let mut unknown = PeerLink::new(NodeId::Witness, Epoch(1));
        unknown.set_local_tls_identity(stranger_tls);
        unknown.pin_peer_certificate(NodeId::Surmount2, secondary_tls.cert_der());
        let err = PeerLink::complete_pinned_handshake(&unknown, &server, NodeId::Surmount2)
            .expect_err("unknown peer certificates fail");
        assert_eq!(err, PeerError::UnknownPeerCertificate);

        let primary = HostSigningKeys::generate(NodeId::Surmount1).expect("keys");
        server
            .pin_public(NodeId::Surmount1, &primary.public_bundle().ed25519_public)
            .expect("pin");
        let frame = signed_frame(&primary, &server, Epoch(1), &nonce(9), NOW, 0);
        server
            .accept_envelope(&frame, NOW)
            .expect("fresh frame after tls");
        let err = server
            .accept_envelope(&frame, NOW)
            .expect_err("replayed frames fail");
        assert_eq!(err, PeerError::Replay);
    }

    #[test]
    fn peer_rejects_unsigned_and_stale_messages() {
        let primary = HostSigningKeys::generate(NodeId::Surmount1).expect("keys");
        let secondary = HostSigningKeys::generate(NodeId::Surmount2).expect("keys");
        let mut link = PeerLink::new(NodeId::Surmount2, Epoch(5));
        link.pin_public(NodeId::Surmount1, &primary.public_bundle().ed25519_public)
            .expect("pin");

        let mut unsigned = signed_frame(&primary, &link, Epoch(5), &nonce(1), NOW, 0);
        unsigned.signature.clear();
        let err = link
            .accept_envelope(&unsigned, NOW)
            .expect_err("unsigned must fail");
        assert_eq!(err, PeerError::Unsigned);

        let mut garbage = signed_frame(&primary, &link, Epoch(5), &nonce(2), NOW, 0);
        garbage.signature = crate::keys::b64_encode(&[0u8; 64]);
        let err = link
            .accept_envelope(&garbage, NOW)
            .expect_err("bad signature must fail");
        assert_eq!(err, PeerError::BadSignature);

        let stale = signed_frame(&primary, &link, Epoch(4), &nonce(3), NOW, 0);
        let err = link
            .accept_envelope(&stale, NOW)
            .expect_err("stale epoch must fail");
        assert_eq!(
            err,
            PeerError::StaleEpoch {
                current: 5,
                attempted: 4
            }
        );

        let valid = signed_frame(&primary, &link, Epoch(5), &nonce(4), NOW, 0);
        let accepted = link
            .accept_envelope(&valid, NOW)
            .expect("fresh signed frame");
        assert_eq!(accepted.sender, NodeId::Surmount1);
        assert_eq!(accepted.recipient, NodeId::Surmount2);
        assert_eq!(accepted.epoch, Epoch(5));
        assert_eq!(accepted.hop_count, 0);

        let replay = signed_frame(&primary, &link, Epoch(5), &nonce(4), NOW, 0);
        let err = link
            .accept_envelope(&replay, NOW)
            .expect_err("replayed nonce must fail");
        assert_eq!(err, PeerError::Replay);

        let skewed = signed_frame(
            &primary,
            &link,
            Epoch(5),
            &nonce(5),
            NOW + TIMESTAMP_SKEW_SECONDS + 1,
            0,
        );
        let err = link
            .accept_envelope(&skewed, NOW)
            .expect_err("clock skew must fail");
        assert!(matches!(err, PeerError::ClockSkew { .. }));

        let extra_hop = signed_frame(&primary, &link, Epoch(5), &nonce(6), NOW, 1);
        let err = link
            .accept_envelope(&extra_hop, NOW)
            .expect_err("one-hop limit");
        assert_eq!(err, PeerError::OneHopLimit { hop_count: 1 });

        let mut unpinned = PeerLink::new(NodeId::Surmount2, Epoch(5));
        unpinned
            .pin_public(NodeId::Surmount1, &primary.public_bundle().ed25519_public)
            .expect("pin");
        let stranger = signed_frame(&secondary, &unpinned, Epoch(5), &nonce(7), NOW, 0);
        let err = unpinned
            .accept_envelope(&stranger, NOW)
            .expect_err("unknown peer");
        assert_eq!(
            err,
            PeerError::UnknownPeer {
                node: NodeId::Surmount2
            }
        );

        let _ = secondary;
    }

    #[test]
    fn durable_identity_persists_and_refuses_host_secrets() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("surmount-ingress-mtls-{nanos}"));
        let first =
            PinnedTlsIdentity::load_or_create(NodeId::Surmount1, &dir).expect("create identity");
        let second =
            PinnedTlsIdentity::load_or_create(NodeId::Surmount1, &dir).expect("reload identity");
        assert_eq!(first.cert_der(), second.cert_der());
        let err =
            PinnedTlsIdentity::load_or_create(NodeId::Surmount1, "/var/lib/surmount/secrets/ha")
                .expect_err("host private keys never move");
        assert!(matches!(err, PeerError::Tls { .. }));
        let _ = fs::remove_dir_all(&dir);
    }
}
