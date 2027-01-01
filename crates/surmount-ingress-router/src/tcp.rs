//! TCP proxy for SMTP, IMAP, ManageSieve, and Heartwood.
//!
//! Backends are the active blue/green slot. PROXY protocol carries the
//! original client address. Timeouts are per protocol.

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use crate::drain::{
    DrainAction, DrainSession, SmtpDrainPhase, imap_bye_line, managesieve_bye_line,
};
use crate::router::{Router, SelectedBackend, ServiceListener};

/// PROXY protocol version 2 signature (HAProxy spec 2.1).
pub const PROXY_V2_SIGNATURE: [u8; 12] = [
    0x0d, 0x0a, 0x0d, 0x0a, 0x00, 0x0d, 0x0a, 0x51, 0x55, 0x49, 0x54, 0x0a,
];

/// Backend connect timeout shared by mail and Heartwood TCP.
pub const TCP_CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// RFC 5321 recommended SMTP command timeout.
pub const SMTP_COMMAND_TIMEOUT: Duration = Duration::from_secs(300);

/// IMAP command/idle timeout.
pub const IMAP_COMMAND_TIMEOUT: Duration = Duration::from_secs(1800);

/// ManageSieve command timeout.
pub const MANAGESIEVE_COMMAND_TIMEOUT: Duration = Duration::from_secs(180);

/// Heartwood git/bolt command timeout.
pub const HEARTWOOD_COMMAND_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TcpProtocol {
    Smtp,
    Imap,
    ManageSieve,
    Heartwood,
}

impl TcpProtocol {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Smtp => "smtp",
            Self::Imap => "imap",
            Self::ManageSieve => "managesieve",
            Self::Heartwood => "heartwood",
        }
    }

    pub fn command_timeout(self) -> Duration {
        match self {
            Self::Smtp => SMTP_COMMAND_TIMEOUT,
            Self::Imap => IMAP_COMMAND_TIMEOUT,
            Self::ManageSieve => MANAGESIEVE_COMMAND_TIMEOUT,
            Self::Heartwood => HEARTWOOD_COMMAND_TIMEOUT,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TcpTimeouts {
    pub connect: Duration,
    pub command: Duration,
}

impl TcpTimeouts {
    pub fn for_protocol(protocol: TcpProtocol) -> Self {
        Self {
            connect: TCP_CONNECT_TIMEOUT,
            command: protocol.command_timeout(),
        }
    }
}

pub struct TcpProxy {
    router: Router,
    listener: ServiceListener,
    protocol: TcpProtocol,
}

impl TcpProxy {
    pub fn new(router: Router, listener: ServiceListener, protocol: TcpProtocol) -> Self {
        Self {
            router,
            listener,
            protocol,
        }
    }

    pub fn timeouts(&self) -> TcpTimeouts {
        TcpTimeouts::for_protocol(self.protocol)
    }

    pub fn protocol(&self) -> TcpProtocol {
        self.protocol
    }

    pub fn select_backend(&self) -> Option<SelectedBackend> {
        self.router.select_service(&self.listener).ok()
    }

    /// PROXY v2 header carrying the original client address.
    pub fn proxy_v2_header(&self, client: SocketAddr, local: SocketAddr) -> Vec<u8> {
        encode_proxy_v2(client, local)
    }

    /// Protocol drain at `Instant::now()`. SMTP defaults to before DATA (421).
    pub fn drain(&self, session: &DrainSession) -> DrainAction {
        self.drain_at(session, Instant::now())
    }

    pub fn drain_at(&self, session: &DrainSession, now: Instant) -> DrainAction {
        match self.protocol {
            TcpProtocol::Smtp => session.action_smtp_at(SmtpDrainPhase::BeforeData, now),
            TcpProtocol::Imap => session.action_imap_at(now),
            TcpProtocol::ManageSieve => session.action_managesieve_at(now),
            TcpProtocol::Heartwood => {
                if session.skipped() {
                    DrainAction::Skip
                } else {
                    DrainAction::Close
                }
            }
        }
    }

    pub fn drain_smtp_at(
        &self,
        session: &DrainSession,
        phase: SmtpDrainPhase,
        now: Instant,
    ) -> DrainAction {
        session.action_smtp_at(phase, now)
    }

    pub fn drain_line_at(&self, session: &DrainSession, now: Instant) -> Option<&'static str> {
        match self.drain_at(session, now) {
            DrainAction::Smtp { reply } => Some(reply),
            DrainAction::ImapBye => Some(imap_bye_line()),
            DrainAction::ManageSieveBye => Some(managesieve_bye_line()),
            _ => None,
        }
    }
}

/// Encode PROXY v2 TCP4 or TCP6 (HAProxy spec 2.1).
fn encode_proxy_v2(client: SocketAddr, local: SocketAddr) -> Vec<u8> {
    let mut header = Vec::from(PROXY_V2_SIGNATURE);
    match (client, local) {
        (SocketAddr::V4(src), SocketAddr::V4(dst)) => {
            header.push(0x21);
            header.push(0x11);
            header.extend_from_slice(&12u16.to_be_bytes());
            header.extend_from_slice(&src.ip().octets());
            header.extend_from_slice(&dst.ip().octets());
            header.extend_from_slice(&src.port().to_be_bytes());
            header.extend_from_slice(&dst.port().to_be_bytes());
        }
        (SocketAddr::V6(src), SocketAddr::V6(dst)) => {
            header.push(0x21);
            header.push(0x21);
            header.extend_from_slice(&36u16.to_be_bytes());
            header.extend_from_slice(&src.ip().octets());
            header.extend_from_slice(&dst.ip().octets());
            header.extend_from_slice(&src.port().to_be_bytes());
            header.extend_from_slice(&dst.port().to_be_bytes());
        }
        _ => {
            header.push(0x20);
            header.push(0x00);
            header.extend_from_slice(&0u16.to_be_bytes());
        }
    }
    header
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::router::{NodeId, Router, SlotColor, fixture_table, mapped_port, slot_socket_addr};
    use std::net::{IpAddr, Ipv4Addr};

    fn smtp_listener() -> ServiceListener {
        ServiceListener {
            service: "mail-smtp".to_owned(),
            index: 1,
            virtual_port: 25,
            hosts: vec!["mail.example.test".to_owned()],
            onion: None,
        }
    }

    fn heartwood_listener() -> ServiceListener {
        ServiceListener {
            service: "heartwood-peer".to_owned(),
            index: 10,
            virtual_port: 9418,
            hosts: vec![],
            onion: None,
        }
    }

    #[test]
    fn ingress_tcp_proxy_protocol_and_timeouts() {
        let table = fixture_table(SlotColor::Blue, 1, 3);
        let smtp = TcpProxy::new(
            Router::new(table.clone()),
            smtp_listener(),
            TcpProtocol::Smtp,
        );
        let timeouts = smtp.timeouts();
        assert_eq!(timeouts.connect, TCP_CONNECT_TIMEOUT);
        assert_eq!(timeouts.command, SMTP_COMMAND_TIMEOUT);
        assert_eq!(
            TcpTimeouts::for_protocol(TcpProtocol::Imap).command,
            IMAP_COMMAND_TIMEOUT
        );
        assert_eq!(
            TcpTimeouts::for_protocol(TcpProtocol::ManageSieve).command,
            MANAGESIEVE_COMMAND_TIMEOUT
        );
        assert_eq!(
            TcpTimeouts::for_protocol(TcpProtocol::Heartwood).command,
            HEARTWOOD_COMMAND_TIMEOUT
        );

        let backend = smtp.select_backend().expect("smtp route");
        assert_eq!(backend.node, NodeId::Surmount1);
        assert_eq!(backend.slot, SlotColor::Blue);
        assert_eq!(backend.addr, slot_socket_addr(1, SlotColor::Blue, 25));
        assert_eq!(backend.addr.port(), mapped_port(25));
        assert_eq!(backend.addr.port(), 10025);

        let client = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(198, 51, 100, 10)), 54321);
        let local = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 25)), 25);
        let header = smtp.proxy_v2_header(client, local);
        assert!(
            header.starts_with(&PROXY_V2_SIGNATURE),
            "PROXY v2 signature missing, len={}",
            header.len()
        );
        assert_eq!(header[12], 0x21, "v2 PROXY command");
        assert_eq!(header[13], 0x11, "TCP over IPv4");
        let len = u16::from_be_bytes([header[14], header[15]]);
        assert_eq!(len, 12);
        assert_eq!(&header[16..20], &[198, 51, 100, 10]);
        assert_eq!(&header[20..24], &[192, 0, 2, 25]);
        assert_eq!(&header[24..26], &54321u16.to_be_bytes());
        assert_eq!(&header[26..28], &25u16.to_be_bytes());

        let heartwood = TcpProxy::new(
            Router::new(table),
            heartwood_listener(),
            TcpProtocol::Heartwood,
        );
        let hw = heartwood.select_backend().expect("heartwood route");
        assert_eq!(hw.addr, slot_socket_addr(10, SlotColor::Blue, 9418));
        assert_eq!(hw.addr.port(), 9418, "virtualPort >= 1024 is unmapped");
        assert_eq!(heartwood.timeouts().command, HEARTWOOD_COMMAND_TIMEOUT);
    }
}
