//! HTTP/1.1, HTTP/2, TLS SNI selection, WebSocket upgrade, and Alt-Svc.
//!
//! Public ingress terminates clearnet TLS and forwards to the active blue or
//! green slot. Onion Alt-Svc advertises only the served port (80), not 443.

use std::time::Instant;

use crate::drain::{
    DrainAction, DrainSession, HTTP2_NO_ERROR, encode_http2_goaway, encode_websocket_close,
};
use crate::router::{Router, SelectedBackend, ServiceListener};

/// Clearnet/onion HTTP front bound to one `Router`.
pub struct HttpFront {
    router: Router,
    listeners: Vec<ServiceListener>,
}

impl HttpFront {
    pub fn new(router: Router, listeners: Vec<ServiceListener>) -> Self {
        Self { router, listeners }
    }

    pub fn router(&self) -> &Router {
        &self.router
    }

    fn listener_for_host(&self, host: &str) -> Option<&ServiceListener> {
        let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
        self.listeners
            .iter()
            .find(|listener| listener.hosts.iter().any(|h| h.eq_ignore_ascii_case(&host)))
    }

    /// SNI (or HTTP Host) selects the active slot for the bound listener.
    pub fn select_by_sni(&self, sni: &str) -> Option<SelectedBackend> {
        let listener = self.listener_for_host(sni)?;
        self.router.select_service(listener).ok()
    }

    /// Onion Alt-Svc advertises only the served port (80).
    pub fn alt_svc_header(&self, onion: &str) -> String {
        format!("h2c=\"{onion}:80\", http/1.1=\"{onion}:80\"")
    }

    /// HTTP/2 GOAWAY while the drain window is open; `Close` after it expires.
    pub fn drain_http2(&self, session: &DrainSession, last_stream_id: u32) -> DrainAction {
        session.action_http2(last_stream_id)
    }

    pub fn drain_http2_at(
        &self,
        session: &DrainSession,
        last_stream_id: u32,
        now: Instant,
    ) -> DrainAction {
        session.action_http2_at(last_stream_id, now)
    }

    /// WebSocket close 1001 while the drain window is open; `Close` after it expires.
    pub fn drain_websocket(&self, session: &DrainSession) -> DrainAction {
        session.action_websocket()
    }

    pub fn drain_websocket_at(&self, session: &DrainSession, now: Instant) -> DrainAction {
        session.action_websocket_at(now)
    }

    pub fn http2_drain_frame_at(
        &self,
        session: &DrainSession,
        last_stream_id: u32,
        now: Instant,
    ) -> Option<Vec<u8>> {
        match self.drain_http2_at(session, last_stream_id, now) {
            DrainAction::Http2GoAway { last_stream_id } => {
                Some(encode_http2_goaway(last_stream_id, HTTP2_NO_ERROR))
            }
            _ => None,
        }
    }

    pub fn websocket_drain_frame_at(
        &self,
        session: &DrainSession,
        now: Instant,
    ) -> Option<Vec<u8>> {
        match self.drain_websocket_at(session, now) {
            DrainAction::WebSocketClose { code } => Some(encode_websocket_close(code)),
            _ => None,
        }
    }
}

/// Extract the first DNS SNI name from a TLS ClientHello record.
pub fn parse_sni_from_client_hello(record: &[u8]) -> Option<String> {
    if record.len() < 5 || record[0] != 0x16 {
        return None;
    }
    let rec_len = u16::from_be_bytes([record[3], record[4]]) as usize;
    let handshake = record.get(5..5 + rec_len)?;
    if handshake.first().copied()? != 0x01 || handshake.len() < 4 {
        return None;
    }
    let hs_len = u32::from_be_bytes([0, handshake[1], handshake[2], handshake[3]]) as usize;
    parse_sni_from_client_hello_body(handshake.get(4..4 + hs_len)?)
}

fn parse_sni_from_client_hello_body(body: &[u8]) -> Option<String> {
    let mut i = 0usize;
    i = i.checked_add(2 + 32)?;
    let sid_len = *body.get(i)? as usize;
    i = i.checked_add(1 + sid_len)?;
    let cs_len = u16::from_be_bytes([*body.get(i)?, *body.get(i + 1)?]) as usize;
    i = i.checked_add(2 + cs_len)?;
    let comp_len = *body.get(i)? as usize;
    i = i.checked_add(1 + comp_len)?;
    let ext_len = u16::from_be_bytes([*body.get(i)?, *body.get(i + 1)?]) as usize;
    i = i.checked_add(2)?;
    let ext_end = i.checked_add(ext_len)?;
    if ext_end > body.len() {
        return None;
    }
    while i + 4 <= ext_end {
        let typ = u16::from_be_bytes([body[i], body[i + 1]]);
        let len = u16::from_be_bytes([body[i + 2], body[i + 3]]) as usize;
        i += 4;
        let data = body.get(i..i + len)?;
        if typ == 0x0000 {
            return parse_sni_extension(data);
        }
        i += len;
    }
    None
}

fn parse_sni_extension(data: &[u8]) -> Option<String> {
    if data.len() < 2 {
        return None;
    }
    let list_len = u16::from_be_bytes([data[0], data[1]]) as usize;
    let list = data.get(2..2 + list_len)?;
    let mut i = 0usize;
    while i + 3 <= list.len() {
        let name_type = list[i];
        let name_len = u16::from_be_bytes([list[i + 1], list[i + 2]]) as usize;
        i += 3;
        let name = list.get(i..i + name_len)?;
        if name_type == 0x00 {
            return String::from_utf8(name.to_vec()).ok();
        }
        i += name_len;
    }
    None
}

/// Minimal TLS 1.2 ClientHello carrying one DNS SNI name (test helper).
pub fn encode_client_hello_with_sni(hostname: &str) -> Vec<u8> {
    let host = hostname.as_bytes();
    // RFC 6066 server_name: ServerNameList is the extension_data.
    // ServerName = name_type (1) + host_name length (2) + host_name.
    let server_name_len = 1 + 2 + host.len();
    let server_name_list_len = 2 + server_name_len;
    let mut extensions = Vec::new();
    extensions.extend_from_slice(&0x0000u16.to_be_bytes());
    extensions.extend_from_slice(&(server_name_list_len as u16).to_be_bytes());
    extensions.extend_from_slice(&(server_name_len as u16).to_be_bytes());
    extensions.push(0x00);
    extensions.extend_from_slice(&(host.len() as u16).to_be_bytes());
    extensions.extend_from_slice(host);

    let mut body = Vec::new();
    body.extend_from_slice(&[0x03, 0x03]);
    body.extend_from_slice(&[0u8; 32]);
    body.push(0);
    body.extend_from_slice(&2u16.to_be_bytes());
    body.extend_from_slice(&[0x00, 0x2f]);
    body.push(1);
    body.push(0);
    body.extend_from_slice(&(extensions.len() as u16).to_be_bytes());
    body.extend_from_slice(&extensions);

    let mut handshake = Vec::new();
    handshake.push(0x01);
    let hl = body.len();
    handshake.push(((hl >> 16) & 0xff) as u8);
    handshake.push(((hl >> 8) & 0xff) as u8);
    handshake.push((hl & 0xff) as u8);
    handshake.extend_from_slice(&body);

    let mut record = Vec::new();
    record.push(0x16);
    record.extend_from_slice(&[0x03, 0x03]);
    record.extend_from_slice(&(handshake.len() as u16).to_be_bytes());
    record.extend_from_slice(&handshake);
    record
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::router::{
        Epoch, NodeId, Router, RouterError, SlotColor, fixture_table, mapped_port, slot_socket_addr,
    };

    fn management_listener() -> ServiceListener {
        ServiceListener {
            service: "management-admin".to_owned(),
            index: 12,
            virtual_port: 80,
            hosts: vec!["services.example.test".to_owned()],
            onion: Some("managementadminxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx.onion".to_owned()),
        }
    }

    #[test]
    fn ingress_http_sni_and_alt_svc_select_active_slot() {
        let table = fixture_table(SlotColor::Blue, 1, 7);
        let front = HttpFront::new(Router::new(table), vec![management_listener()]);
        let hello = encode_client_hello_with_sni("services.example.test");
        let sni = parse_sni_from_client_hello(&hello);
        assert_eq!(
            sni.as_deref(),
            Some("services.example.test"),
            "ClientHello SNI must select the bound host"
        );

        let selected = front
            .select_by_sni(sni.as_deref().expect("sni"))
            .expect("bound host");
        assert_eq!(selected.slot, SlotColor::Blue);
        assert_eq!(selected.node, NodeId::Surmount1);
        assert_eq!(selected.epoch, Epoch(7));
        assert_eq!(
            selected.addr,
            slot_socket_addr(12, SlotColor::Blue, 80),
            "blue slot is 127.31.<index>.1 with mapped port {}",
            mapped_port(80)
        );
        assert_eq!(selected.addr.port(), 10080);

        let onion = management_listener().onion.expect("onion fixture");
        let alt = front.alt_svc_header(&onion);
        assert!(
            alt.contains(":80"),
            "Alt-Svc must advertise served port 80, got {alt}"
        );
        assert!(
            !alt.contains(":443"),
            "Alt-Svc must not advertise 443, got {alt}"
        );
        assert!(
            alt.contains(&onion),
            "Alt-Svc must name the onion, got {alt}"
        );

        let next = fixture_table(SlotColor::Green, 2, 7);
        front.router().replace(1, next).expect("generation 1 CAS");
        let after = front.router().snapshot();
        assert_eq!(after.generation, 2, "replace must install the new table");
        let switched = front
            .select_by_sni("services.example.test")
            .expect("bound host after switch");
        assert_eq!(switched.slot, SlotColor::Green);
        assert_eq!(switched.addr, slot_socket_addr(12, SlotColor::Green, 80));

        let stale = fixture_table(SlotColor::Blue, 3, 6);
        let err = front
            .router()
            .replace(2, stale)
            .expect_err("lower epoch must be fenced");
        assert!(
            matches!(err, RouterError::StaleEpoch { .. }),
            "stale epoch fence, got {err:?}"
        );
    }
}
