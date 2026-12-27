//! Protocol-level probe transport.
//!
//! SMTP 25 / submission 465 and 587, IMAP 993, ManageSieve 4190, JMAP HTTPS,
//! Heartwood HTTPS, Git Bolt digest, Splora HTTP tip (never JSON-RPC),
//! restricted admin health, and replication lag/epoch. Onion targets do not
//! hang dest: they fail closed without a Tor SOCKS hop. Tests inject
//! `ProbeTransport` instead of this live client.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::{Arc, Once};
use std::time::Duration;

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, StreamOwned};
use rustls_platform_verifier::ConfigVerifierExt;

use crate::probes::{DIRECT_TIMEOUT, ONION_TIMEOUT, ProbeEndpoint, ProbeKind, ProbeTransport};
use crate::store::sha256_hex;

/// Fixture body whose digest Git Bolt probes compare against.
pub const GIT_BOLT_FIXTURE: &[u8] = b"surmount-git-bolt-fixture\n";

/// Live TCP/TLS client. Dest tests keep injected transports; this type is for
/// the daemon and for closed-port / policy unit tests on 127.0.0.1.
pub struct LiveTransport {
    pub connect_timeout: Duration,
    pub never_splora_rpc: bool,
    pub restricted_by_default: bool,
    pub restricted_authorized: bool,
}

impl Default for LiveTransport {
    fn default() -> Self {
        Self {
            connect_timeout: DIRECT_TIMEOUT,
            never_splora_rpc: true,
            restricted_by_default: true,
            restricted_authorized: false,
        }
    }
}

impl LiveTransport {
    /// Short timeout for dest unit tests that hit a closed local port.
    pub fn for_tests() -> Self {
        Self {
            connect_timeout: Duration::from_millis(80),
            ..Self::default()
        }
    }

    pub fn git_bolt_fixture_digest() -> String {
        sha256_hex(GIT_BOLT_FIXTURE)
    }
}

impl ProbeTransport for LiveTransport {
    fn check(&self, endpoint: &ProbeEndpoint) -> bool {
        let spec = ProtocolSpec::from_target(&endpoint.target);
        if spec.is_onion {
            return false;
        }
        if spec.is_splora_rpc && self.never_splora_rpc {
            return false;
        }
        if spec.is_restricted_admin && self.restricted_by_default && !self.restricted_authorized {
            return false;
        }
        let timeout = timeout_for(endpoint.kind, self.connect_timeout);
        match spec.kind {
            ProtocolKind::Smtp { starttls } => smtp_probe(&spec, timeout, starttls),
            ProtocolKind::Imaps => imaps_probe(&spec, timeout),
            ProtocolKind::ManageSieve => sieve_probe(&spec, timeout),
            ProtocolKind::Jmap => http_probe(&spec, timeout, spec.tls, b"sessionResource"),
            ProtocolKind::Heartwood => http_probe(&spec, timeout, spec.tls, b""),
            ProtocolKind::GitBolt => git_bolt_probe(&spec, timeout),
            ProtocolKind::SploraTip => splora_tip_probe(&spec, timeout),
            ProtocolKind::AdminHealth => http_probe(&spec, timeout, spec.tls, b""),
            ProtocolKind::ReplicationLag => http_probe(&spec, timeout, spec.tls, b"epoch"),
            ProtocolKind::TcpHealth => tcp_connect(&spec, timeout).is_ok(),
        }
    }
}

fn timeout_for(kind: ProbeKind, cap: Duration) -> Duration {
    let kind_timeout = match kind.path() {
        crate::probes::ProbePath::Clearnet => DIRECT_TIMEOUT,
        crate::probes::ProbePath::Onion => ONION_TIMEOUT,
    };
    if cap < kind_timeout {
        cap
    } else {
        kind_timeout
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ProtocolKind {
    Smtp { starttls: bool },
    Imaps,
    ManageSieve,
    Jmap,
    Heartwood,
    GitBolt,
    SploraTip,
    AdminHealth,
    ReplicationLag,
    TcpHealth,
}

struct ProtocolSpec {
    kind: ProtocolKind,
    host: String,
    port: u16,
    path: String,
    tls: bool,
    is_onion: bool,
    is_splora_rpc: bool,
    is_restricted_admin: bool,
}

impl ProtocolSpec {
    fn from_target(target: &str) -> Self {
        let lower = target.to_ascii_lowercase();
        let is_onion = lower.contains(".onion");
        let is_splora_rpc = lower.contains("jsonrpc")
            || lower.contains("/rpc")
            || lower.contains(":8332")
            || lower.contains("json-rpc");
        let is_restricted_admin = lower.contains("/admin") || lower.contains("restricted");
        let tls = lower.starts_with("https://")
            || lower.contains(":993")
            || lower.contains(":465")
            || lower.contains("imaps");
        let (host, port, path) = parse_host_port_path(target);
        let kind = if lower.contains("smtp") || port == 25 || port == 465 || port == 587 {
            ProtocolKind::Smtp {
                starttls: port == 587 || lower.contains("starttls"),
            }
        } else if lower.contains("imap") || port == 993 {
            ProtocolKind::Imaps
        } else if lower.contains("sieve") || port == 4190 {
            ProtocolKind::ManageSieve
        } else if lower.contains("jmap") {
            ProtocolKind::Jmap
        } else if lower.contains("heartwood") || port == 8776 {
            ProtocolKind::Heartwood
        } else if lower.contains("bolt") || lower.contains("git-bolt") {
            ProtocolKind::GitBolt
        } else if lower.contains("splora") || lower.contains("/tip") {
            ProtocolKind::SploraTip
        } else if is_restricted_admin {
            ProtocolKind::AdminHealth
        } else if lower.contains("replication") || lower.contains("/lag") || lower.contains("epoch")
        {
            ProtocolKind::ReplicationLag
        } else {
            ProtocolKind::TcpHealth
        };
        Self {
            kind,
            host,
            port,
            path,
            tls,
            is_onion,
            is_splora_rpc,
            is_restricted_admin,
        }
    }

    fn socket_addr(&self, timeout: Duration) -> io::Result<SocketAddr> {
        let _ = timeout;
        let mut addrs = (self.host.as_str(), self.port).to_socket_addrs()?;
        addrs
            .next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no address"))
    }
}

fn parse_host_port_path(target: &str) -> (String, u16, String) {
    let rest = target
        .split("://")
        .nth(1)
        .unwrap_or(target)
        .trim_start_matches('/');
    let (hostport, path) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{p}")),
        None => (rest, "/".to_string()),
    };
    let hostport = hostport.split('@').next_back().unwrap_or(hostport);
    if let Some(stripped) = hostport.strip_prefix('[') {
        if let Some((host, rest)) = stripped.split_once(']') {
            let port = rest
                .strip_prefix(':')
                .and_then(|p| p.parse().ok())
                .unwrap_or(default_port(target));
            return (host.to_string(), port, path);
        }
    }
    if let Some((host, port)) = hostport.rsplit_once(':') {
        if let Ok(port) = port.parse::<u16>() {
            return (host.to_string(), port, path);
        }
    }
    (hostport.to_string(), default_port(target), path)
}

fn default_port(target: &str) -> u16 {
    let lower = target.to_ascii_lowercase();
    if lower.contains("smtp") && lower.contains("465") {
        465
    } else if lower.contains("smtp") && (lower.contains("587") || lower.contains("submission")) {
        587
    } else if lower.contains("smtp") {
        25
    } else if lower.contains("imap") {
        993
    } else if lower.contains("sieve") {
        4190
    } else if lower.contains("heartwood") {
        8776
    } else if lower.starts_with("https://") {
        443
    } else if lower.starts_with("http://") {
        80
    } else {
        443
    }
}

fn tcp_connect(spec: &ProtocolSpec, timeout: Duration) -> io::Result<TcpStream> {
    let addr = spec.socket_addr(timeout)?;
    let stream = TcpStream::connect_timeout(&addr, timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    stream.set_nodelay(true)?;
    Ok(stream)
}

fn smtp_probe(spec: &ProtocolSpec, timeout: Duration, starttls: bool) -> bool {
    let mut stream = match tcp_connect(spec, timeout) {
        Ok(s) => s,
        Err(_) => return false,
    };
    if !read_smtp_code(&mut stream, b"220") {
        return false;
    }
    if stream
        .write_all(b"EHLO surmount-uptime-monitor\r\n")
        .is_err()
    {
        return false;
    }
    if !read_smtp_code(&mut stream, b"250") {
        return false;
    }
    if starttls {
        if stream.write_all(b"STARTTLS\r\n").is_err() {
            return false;
        }
        if !read_smtp_code(&mut stream, b"220") {
            return false;
        }
        return tls_wrap(stream, &spec.host).is_ok();
    }
    let _ = stream.write_all(b"QUIT\r\n");
    true
}

fn read_smtp_code(stream: &mut TcpStream, code: &[u8]) -> bool {
    let mut reader = BufReader::new(stream);
    let mut line = Vec::new();
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line).ok().unwrap_or(0) == 0 {
            return false;
        }
        if line.starts_with(code) {
            if line.len() > 3 && line[3] == b' ' {
                return true;
            }
            if line.len() > 3 && line[3] == b'-' {
                continue;
            }
            return true;
        }
        return false;
    }
}

fn imaps_probe(spec: &ProtocolSpec, timeout: Duration) -> bool {
    let stream = match tcp_connect(spec, timeout) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let mut tls = match tls_wrap(stream, &spec.host) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let mut buf = [0u8; 256];
    match tls.read(&mut buf) {
        Ok(n) => buf[..n].windows(3).any(|w| w == b"OK "),
        Err(_) => false,
    }
}

fn sieve_probe(spec: &ProtocolSpec, timeout: Duration) -> bool {
    let mut stream = match tcp_connect(spec, timeout) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let mut buf = [0u8; 512];
    let n = match stream.read(&mut buf) {
        Ok(n) => n,
        Err(_) => return false,
    };
    let greeting = &buf[..n];
    if !greeting.windows(2).any(|w| w.eq_ignore_ascii_case(b"OK")) {
        return false;
    }
    if greeting
        .windows(8)
        .any(|w| w.eq_ignore_ascii_case(b"STARTTLS"))
    {
        if stream.write_all(b"STARTTLS\r\n").is_err() {
            return false;
        }
        return tls_wrap(stream, &spec.host).is_ok();
    }
    true
}

fn http_probe(spec: &ProtocolSpec, timeout: Duration, tls: bool, needle: &[u8]) -> bool {
    match http_get(spec, timeout, tls) {
        Ok((status, body)) if (200..400).contains(&status) => {
            needle.is_empty() || body.windows(needle.len()).any(|w| w == needle)
        }
        _ => false,
    }
}

fn git_bolt_probe(spec: &ProtocolSpec, timeout: Duration) -> bool {
    let Ok((_status, body)) = http_get(spec, timeout, spec.tls) else {
        return false;
    };
    let digest = sha256_hex(&body);
    digest == sha256_hex(GIT_BOLT_FIXTURE) || body.windows(64).any(|w| w == digest.as_bytes())
}

fn splora_tip_probe(spec: &ProtocolSpec, timeout: Duration) -> bool {
    if spec.is_splora_rpc {
        return false;
    }
    http_get(spec, timeout, spec.tls)
        .map(|(status, _)| (200..400).contains(&status))
        .unwrap_or(false)
}

fn http_get(spec: &ProtocolSpec, timeout: Duration, tls: bool) -> io::Result<(u16, Vec<u8>)> {
    let stream = tcp_connect(spec, timeout)?;
    let req = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nUser-Agent: surmount-uptime-monitor\r\n\r\n",
        spec.path, spec.host
    );
    if tls {
        let mut tls = tls_wrap(stream, &spec.host)
            .map_err(|e| io::Error::new(io::ErrorKind::ConnectionAborted, e))?;
        tls.write_all(req.as_bytes())?;
        read_http_response(&mut tls)
    } else {
        let mut stream = stream;
        stream.write_all(req.as_bytes())?;
        read_http_response(&mut stream)
    }
}

fn read_http_response<R: Read>(reader: &mut R) -> io::Result<(u16, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    while buf.len() < 65_536 {
        match reader.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
            Err(e)
                if e.kind() == io::ErrorKind::WouldBlock || e.kind() == io::ErrorKind::TimedOut =>
            {
                break;
            }
            Err(e) => return Err(e),
        }
        if buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() > 16 {
            break;
        }
    }
    let header_end = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| i + 4)
        .unwrap_or(buf.len());
    let headers = std::str::from_utf8(&buf[..header_end.min(buf.len())]).unwrap_or("");
    let status = headers
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let body = buf[header_end.min(buf.len())..].to_vec();
    Ok((status, body))
}

fn install_crypto() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    });
}

fn tls_wrap(
    stream: TcpStream,
    host: &str,
) -> Result<StreamOwned<ClientConnection, TcpStream>, rustls::Error> {
    install_crypto();
    let config = ClientConfig::with_platform_verifier()?;
    let name = ServerName::try_from(host.to_string())
        .map_err(|_| rustls::Error::General("invalid server name".into()))?;
    let conn = ClientConnection::new(Arc::new(config), name)?;
    Ok(StreamOwned::new(conn, stream))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probes::ProbeKind;

    #[test]
    fn refuses_splora_json_rpc() {
        let t = LiveTransport::for_tests();
        let ep = ProbeEndpoint {
            kind: ProbeKind::MutualClearnet,
            target: "http://127.0.0.1:8332/rpc".to_string(),
        };
        assert!(!t.check(&ep), "Splora JSON-RPC must never be probed");
    }

    #[test]
    fn onion_fails_closed_without_socks() {
        let t = LiveTransport::for_tests();
        let ep = ProbeEndpoint {
            kind: ProbeKind::MutualOnion,
            target: "http://thishostaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion/health".to_string(),
        };
        assert!(!t.check(&ep));
    }

    #[test]
    fn restricted_admin_requires_authorization() {
        let t = LiveTransport::for_tests();
        let ep = ProbeEndpoint {
            kind: ProbeKind::MutualClearnet,
            target: "https://127.0.0.1/admin/health".to_string(),
        };
        assert!(!t.check(&ep));
    }

    #[test]
    fn closed_local_port_is_false() {
        let t = LiveTransport::for_tests();
        let ep = ProbeEndpoint {
            kind: ProbeKind::MutualClearnet,
            target: "127.0.0.1:1".to_string(),
        };
        assert!(!t.check(&ep));
    }

    #[test]
    fn git_bolt_fixture_digest_is_stable() {
        let digest = LiveTransport::git_bolt_fixture_digest();
        assert_eq!(digest.len(), 64);
        assert_eq!(digest, sha256_hex(GIT_BOLT_FIXTURE));
    }
}
