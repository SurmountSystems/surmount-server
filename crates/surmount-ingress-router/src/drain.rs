//! Connection drain for HTTP and TCP on slot switch or failover.
//!
//! Spec 5.6: 60 seconds, then close. HTTP/2 GOAWAY, WebSocket 1001,
//! SMTP 421 before DATA and 250 after commit, IMAP BYE, ManageSieve BYE.
//! A completely lost host skips drain.

use std::time::{Duration, Instant};

/// Spec 5.6 drainSeconds is exactly 60. Production drain uses this constant.
pub const DRAIN_TIMEOUT_SECS: u64 = 60;

/// Alias of [`DRAIN_TIMEOUT_SECS`] for call sites that still say drainSeconds.
pub const DRAIN_SECONDS: u64 = DRAIN_TIMEOUT_SECS;

/// WebSocket close code 1001 (going away).
pub const WEBSOCKET_CLOSE_GOING_AWAY: u16 = 1001;

/// HTTP/2 GOAWAY frame type.
pub const HTTP2_FRAME_GOAWAY: u8 = 0x07;

/// HTTP/2 NO_ERROR.
pub const HTTP2_NO_ERROR: u32 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrainReason {
    SlotSwitch,
    Failover,
    HostLost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmtpDrainPhase {
    BeforeData,
    AfterCommit,
    DataUncommitted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DrainAction {
    Http2GoAway { last_stream_id: u32 },
    WebSocketClose { code: u16 },
    Smtp { reply: &'static str },
    ImapBye,
    ManageSieveBye,
    Close,
    Skip,
}

pub struct DrainSession {
    reason: DrainReason,
    started: Instant,
    duration: Duration,
}

impl DrainSession {
    pub fn begin(reason: DrainReason, now: Instant) -> Self {
        Self::begin_with_timeout(reason, now, Duration::from_secs(DRAIN_TIMEOUT_SECS))
    }

    /// Tests inject a short timeout here. Production stays [`DRAIN_TIMEOUT_SECS`].
    pub fn begin_with_timeout(reason: DrainReason, now: Instant, duration: Duration) -> Self {
        Self {
            reason,
            started: now,
            duration,
        }
    }

    pub fn reason(&self) -> DrainReason {
        self.reason
    }

    pub fn duration(&self) -> Duration {
        self.duration
    }

    pub fn skipped(&self) -> bool {
        matches!(self.reason, DrainReason::HostLost)
    }

    pub fn is_expired_at(&self, now: Instant) -> bool {
        now.duration_since(self.started) >= self.duration
    }

    fn terminal_at(&self, now: Instant) -> Option<DrainAction> {
        if self.skipped() {
            Some(DrainAction::Skip)
        } else if self.is_expired_at(now) {
            Some(DrainAction::Close)
        } else {
            None
        }
    }

    pub fn action_http2(&self, last_stream_id: u32) -> DrainAction {
        self.action_http2_at(last_stream_id, Instant::now())
    }

    pub fn action_http2_at(&self, last_stream_id: u32, now: Instant) -> DrainAction {
        self.terminal_at(now)
            .unwrap_or(DrainAction::Http2GoAway { last_stream_id })
    }

    pub fn action_websocket(&self) -> DrainAction {
        self.action_websocket_at(Instant::now())
    }

    pub fn action_websocket_at(&self, now: Instant) -> DrainAction {
        self.terminal_at(now)
            .unwrap_or(DrainAction::WebSocketClose {
                code: WEBSOCKET_CLOSE_GOING_AWAY,
            })
    }

    pub fn action_smtp(&self, phase: SmtpDrainPhase) -> DrainAction {
        self.action_smtp_at(phase, Instant::now())
    }

    pub fn action_smtp_at(&self, phase: SmtpDrainPhase, now: Instant) -> DrainAction {
        if self.skipped() {
            return DrainAction::Skip;
        }
        if self.is_expired_at(now) {
            return DrainAction::Close;
        }
        match phase {
            SmtpDrainPhase::DataUncommitted => DrainAction::Close,
            SmtpDrainPhase::BeforeData | SmtpDrainPhase::AfterCommit => DrainAction::Smtp {
                reply: smtp_drain_reply(phase),
            },
        }
    }

    pub fn action_imap(&self) -> DrainAction {
        self.action_imap_at(Instant::now())
    }

    pub fn action_imap_at(&self, now: Instant) -> DrainAction {
        self.terminal_at(now).unwrap_or(DrainAction::ImapBye)
    }

    pub fn action_managesieve(&self) -> DrainAction {
        self.action_managesieve_at(Instant::now())
    }

    pub fn action_managesieve_at(&self, now: Instant) -> DrainAction {
        self.terminal_at(now).unwrap_or(DrainAction::ManageSieveBye)
    }
}

/// HTTP/2 GOAWAY frame (RFC 9113): 9-byte header plus last-stream and error.
pub fn encode_http2_goaway(last_stream_id: u32, error_code: u32) -> Vec<u8> {
    let mut frame = Vec::with_capacity(17);
    frame.extend_from_slice(&[0x00, 0x00, 0x08]);
    frame.push(HTTP2_FRAME_GOAWAY);
    frame.push(0x00);
    frame.extend_from_slice(&0u32.to_be_bytes());
    frame.extend_from_slice(&(last_stream_id & 0x7fff_ffff).to_be_bytes());
    frame.extend_from_slice(&error_code.to_be_bytes());
    frame
}

/// Unmasked WebSocket close frame with a 16-bit code.
pub fn encode_websocket_close(code: u16) -> Vec<u8> {
    let mut frame = Vec::with_capacity(4);
    frame.push(0x88);
    frame.push(0x02);
    frame.extend_from_slice(&code.to_be_bytes());
    frame
}

pub fn smtp_drain_reply(phase: SmtpDrainPhase) -> &'static str {
    match phase {
        SmtpDrainPhase::BeforeData => "421 4.3.2 Service not available\r\n",
        SmtpDrainPhase::AfterCommit => "250 2.0.0 OK\r\n",
        SmtpDrainPhase::DataUncommitted => "451 4.3.0 Transaction aborted\r\n",
    }
}

pub fn imap_bye_line() -> &'static str {
    "* BYE Server closing connection\r\n"
}

pub fn managesieve_bye_line() -> &'static str {
    "BYE \"Server shutting down\"\r\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::HttpFront;
    use crate::router::{Router, ServiceListener, SlotColor, fixture_table};
    use crate::tcp::{TcpProtocol, TcpProxy};

    fn management_listener() -> ServiceListener {
        ServiceListener {
            service: "management-admin".to_owned(),
            index: 12,
            virtual_port: 80,
            hosts: vec!["services.example.test".to_owned()],
            onion: Some("managementadminxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx.onion".to_owned()),
        }
    }

    fn smtp_listener() -> ServiceListener {
        ServiceListener {
            service: "mail-smtp".to_owned(),
            index: 1,
            virtual_port: 25,
            hosts: vec!["mail.example.test".to_owned()],
            onion: None,
        }
    }

    fn imap_listener() -> ServiceListener {
        ServiceListener {
            service: "mail-imap".to_owned(),
            index: 2,
            virtual_port: 143,
            hosts: vec!["mail.example.test".to_owned()],
            onion: None,
        }
    }

    #[test]
    fn ingress_drain_http_and_tcp() {
        assert_eq!(DRAIN_SECONDS, 60, "spec 5.6 drainSeconds is exactly 60");

        let t0 = Instant::now();
        let lost = DrainSession::begin(DrainReason::HostLost, t0);
        assert!(
            lost.skipped(),
            "completely lost host must skip drain and serve from surmount-2"
        );
        assert_eq!(lost.action_http2(1), DrainAction::Skip);

        let drain = DrainSession::begin(DrainReason::SlotSwitch, t0);
        assert!(!drain.skipped());
        assert_eq!(drain.duration(), Duration::from_secs(DRAIN_SECONDS));
        assert!(!drain.is_expired_at(t0 + Duration::from_secs(59)));
        assert!(drain.is_expired_at(t0 + Duration::from_secs(60)));
        assert!(drain.is_expired_at(t0 + Duration::from_secs(61)));

        match drain.action_http2(7) {
            DrainAction::Http2GoAway { last_stream_id } => {
                assert_eq!(last_stream_id, 7);
            }
            other => panic!("HTTP/2 drain must GOAWAY, got {other:?}"),
        }
        let goaway = encode_http2_goaway(7, HTTP2_NO_ERROR);
        assert_eq!(goaway.len(), 17, "9-byte header + 8-byte payload");
        assert_eq!(goaway[3], HTTP2_FRAME_GOAWAY);
        assert_eq!(&goaway[0..3], &[0x00, 0x00, 0x08]);
        let last = u32::from_be_bytes(goaway[9..13].try_into().expect("last stream"));
        assert_eq!(last, 7);

        match drain.action_websocket() {
            DrainAction::WebSocketClose { code } => {
                assert_eq!(code, WEBSOCKET_CLOSE_GOING_AWAY);
            }
            other => panic!("WebSocket drain must close 1001, got {other:?}"),
        }
        let ws = encode_websocket_close(WEBSOCKET_CLOSE_GOING_AWAY);
        assert_eq!(ws[0], 0x88, "FIN + close opcode");
        assert_eq!(u16::from_be_bytes([ws[2], ws[3]]), 1001);

        match drain.action_smtp(SmtpDrainPhase::BeforeData) {
            DrainAction::Smtp { reply } => {
                assert!(
                    reply.starts_with("421"),
                    "before DATA must 421, got {reply}"
                );
            }
            other => panic!("SMTP before DATA must reply, got {other:?}"),
        }
        match drain.action_smtp(SmtpDrainPhase::AfterCommit) {
            DrainAction::Smtp { reply } => {
                assert!(
                    reply.starts_with("250"),
                    "committed mail must 250, got {reply}"
                );
            }
            other => panic!("SMTP after commit must reply, got {other:?}"),
        }
        match drain.action_smtp(SmtpDrainPhase::DataUncommitted) {
            DrainAction::Smtp { reply } => {
                panic!("uncommitted DATA must not 250, got {reply}");
            }
            DrainAction::Close => {}
            other => panic!("uncommitted DATA must close without 250, got {other:?}"),
        }
        assert_eq!(
            smtp_drain_reply(SmtpDrainPhase::BeforeData).as_bytes()[..3],
            *b"421"
        );
        assert_eq!(
            smtp_drain_reply(SmtpDrainPhase::AfterCommit).as_bytes()[..3],
            *b"250"
        );
        assert!(
            !smtp_drain_reply(SmtpDrainPhase::DataUncommitted).starts_with("250"),
            "must not acknowledge uncommitted mail"
        );

        assert_eq!(drain.action_imap(), DrainAction::ImapBye);
        assert!(imap_bye_line().contains("BYE"), "IMAP must send BYE");
        assert_eq!(drain.action_managesieve(), DrainAction::ManageSieveBye);
        assert!(
            managesieve_bye_line().contains("BYE"),
            "ManageSieve must send BYE"
        );
    }

    #[test]
    fn ingress_drain_closes_http2_websocket_smtp_imap() {
        assert_eq!(
            DRAIN_TIMEOUT_SECS, 60,
            "production drain timeout is 60 seconds"
        );
        assert_eq!(DRAIN_SECONDS, DRAIN_TIMEOUT_SECS);

        let t0 = Instant::now();
        let production = DrainSession::begin(DrainReason::SlotSwitch, t0);
        assert_eq!(
            production.duration(),
            Duration::from_secs(DRAIN_TIMEOUT_SECS)
        );
        assert!(!production.is_expired_at(t0 + Duration::from_secs(59)));
        assert!(production.is_expired_at(t0 + Duration::from_secs(60)));

        let injected = Duration::from_millis(5);
        let drain = DrainSession::begin_with_timeout(DrainReason::SlotSwitch, t0, injected);
        assert_eq!(drain.duration(), injected);
        assert_ne!(
            drain.duration(),
            Duration::from_secs(DRAIN_TIMEOUT_SECS),
            "tests inject a short timeout and must not sleep 60s"
        );

        let table = fixture_table(SlotColor::Blue, 1, 7);
        let http = HttpFront::new(Router::new(table.clone()), vec![management_listener()]);
        let smtp = TcpProxy::new(
            Router::new(table.clone()),
            smtp_listener(),
            TcpProtocol::Smtp,
        );
        let imap = TcpProxy::new(Router::new(table), imap_listener(), TcpProtocol::Imap);

        match http.drain_http2_at(&drain, 9, t0) {
            DrainAction::Http2GoAway { last_stream_id } => {
                assert_eq!(last_stream_id, 9);
            }
            other => panic!("HTTP/2 drain must GOAWAY, got {other:?}"),
        }
        let goaway = http
            .http2_drain_frame_at(&drain, 9, t0)
            .expect("HTTP/2 GOAWAY frame");
        assert_eq!(goaway[3], HTTP2_FRAME_GOAWAY);
        assert_eq!(goaway.len(), 17);

        match http.drain_websocket_at(&drain, t0) {
            DrainAction::WebSocketClose { code } => {
                assert_eq!(code, WEBSOCKET_CLOSE_GOING_AWAY);
            }
            other => panic!("WebSocket drain must close 1001, got {other:?}"),
        }
        let ws = http
            .websocket_drain_frame_at(&drain, t0)
            .expect("WebSocket close frame");
        assert_eq!(ws[0], 0x88);
        assert_eq!(u16::from_be_bytes([ws[2], ws[3]]), 1001);

        match smtp.drain_smtp_at(&drain, SmtpDrainPhase::BeforeData, t0) {
            DrainAction::Smtp { reply } => {
                assert!(
                    reply.starts_with("421"),
                    "SMTP drain before DATA must 421, got {reply}"
                );
            }
            other => panic!("SMTP drain must 421, got {other:?}"),
        }
        match imap.drain_at(&drain, t0) {
            DrainAction::ImapBye => {}
            other => panic!("IMAP drain must BYE, got {other:?}"),
        }
        assert!(
            imap.drain_line_at(&drain, t0)
                .expect("IMAP BYE")
                .contains("BYE")
        );

        let expired = t0 + injected;
        assert!(drain.is_expired_at(expired));
        assert_eq!(
            http.drain_http2_at(&drain, 9, expired),
            DrainAction::Close,
            "HTTP/2 must close after the injected drain timeout"
        );
        assert_eq!(http.drain_websocket_at(&drain, expired), DrainAction::Close);
        assert_eq!(
            smtp.drain_smtp_at(&drain, SmtpDrainPhase::AfterCommit, expired),
            DrainAction::Close
        );
        assert_eq!(imap.drain_at(&drain, expired), DrainAction::Close);
        assert!(http.http2_drain_frame_at(&drain, 9, expired).is_none());
        assert!(http.websocket_drain_frame_at(&drain, expired).is_none());
        assert!(imap.drain_line_at(&drain, expired).is_none());

        let lost = DrainSession::begin_with_timeout(DrainReason::HostLost, t0, injected);
        assert_eq!(http.drain_http2_at(&lost, 1, expired), DrainAction::Skip);
        assert_eq!(http.drain_websocket_at(&lost, expired), DrainAction::Skip);
        assert_eq!(
            smtp.drain_smtp_at(&lost, SmtpDrainPhase::BeforeData, expired),
            DrainAction::Skip
        );
        assert_eq!(imap.drain_at(&lost, expired), DrainAction::Skip);
    }
}
