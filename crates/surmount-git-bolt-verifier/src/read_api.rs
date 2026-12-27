//! Read socket HTTP/1.1: GET and HEAD only. Never verifies, fetches, or writes.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadResponse {
    pub status: u16,
    pub reason: &'static str,
    pub body: String,
    pub wrote: bool,
}

impl ReadResponse {
    pub fn to_http(&self, head: bool) -> String {
        let mut out = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            self.status,
            self.reason,
            self.body.len()
        );
        if !head {
            out.push_str(&self.body);
        }
        out
    }
}

pub fn method_allowed(method: &str) -> bool {
    matches!(method, "GET" | "HEAD")
}

/// Dispatch a read-API request. `load` is the only I/O; it must be a read.
pub fn handle_read_request(
    method: &str,
    target: &str,
    load: impl FnOnce(&str) -> Option<String>,
) -> ReadResponse {
    if !method_allowed(method) {
        return ReadResponse {
            status: 405,
            reason: "Method Not Allowed",
            body: "{\"error\":\"method not allowed\"}\n".into(),
            wrote: false,
        };
    }
    let path = target.split('?').next().unwrap_or(target);
    let body = match load(path) {
        Some(body) => body,
        None => {
            return ReadResponse {
                status: 404,
                reason: "Not Found",
                body: "{\"error\":\"not found\"}\n".into(),
                wrote: false,
            };
        }
    };
    ReadResponse {
        status: 200,
        reason: "OK",
        body,
        wrote: false,
    }
}

pub fn parse_request_line(line: &str) -> Option<(String, String)> {
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_ascii_uppercase();
    let target = parts.next()?.to_string();
    Some((method, target))
}
