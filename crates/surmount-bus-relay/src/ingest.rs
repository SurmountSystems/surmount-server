//! surmount-bus-ingest: stdin lines in, exactly one answer line out per
//! input line. Valid lines go to the relay socket; the relay's answer is
//! printed as is. Schema errors are answered locally. This side never sees
//! the signing key.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use crate::event::{self, MAX_LINE_BYTES};
use crate::time::unix_now_secs;

/// Bytes read per input line before it is refused: the line, CR, LF.
const LINE_READ_LIMIT: u64 = MAX_LINE_BYTES as u64 + 2;
const RELAY_REPLY_LIMIT: u64 = 1_024;
const RELAY_REPLY_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IngestStatus {
    /// Every line got ok, dup, or a schema err.
    AllAnswered,
    /// At least one valid line could not be queued (relay socket down or
    /// queue write failed). Its answer was `err relay-unavailable` or
    /// `err queue-io`, and the caller should resend it.
    RelayUnavailable,
}

struct RelayConn {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
}

/// Answer every line of `input` on `out`, one line each, flushing per line.
pub fn run<R: BufRead, W: Write>(
    mut input: R,
    mut out: W,
    socket: &Path,
) -> io::Result<IngestStatus> {
    let mut conn: Option<RelayConn> = None;
    let mut relay_down = false;
    let mut not_queued = false;
    let mut line = Vec::with_capacity(1_024);
    loop {
        line.clear();
        let read = input
            .by_ref()
            .take(LINE_READ_LIMIT)
            .read_until(b'\n', &mut line)?;
        if read == 0 {
            break;
        }
        let too_long = line.last() != Some(&b'\n') && line.len() as u64 >= LINE_READ_LIMIT;
        let reply = if too_long {
            skip_rest_of_line(&mut input)?;
            "err too-long".to_string()
        } else {
            match event::validate_bytes(&line, unix_now_secs()) {
                Err(reject) => format!("err {}", reject.reason()),
                Ok(_) if relay_down => "err relay-unavailable".to_string(),
                Ok(valid) => match forward(&mut conn, socket, &valid.raw) {
                    Ok(reply) => reply,
                    Err(e) => {
                        eprintln!(
                            "surmount-bus-ingest: relay socket {}: {e}",
                            socket.display()
                        );
                        relay_down = true;
                        conn = None;
                        "err relay-unavailable".to_string()
                    }
                },
            }
        };
        if reply == "err relay-unavailable" || reply == "err queue-io" {
            not_queued = true;
        }
        writeln!(out, "{reply}")?;
        out.flush()?;
    }
    Ok(if not_queued {
        IngestStatus::RelayUnavailable
    } else {
        IngestStatus::AllAnswered
    })
}

fn forward(conn: &mut Option<RelayConn>, socket: &Path, raw: &str) -> io::Result<String> {
    if conn.is_none() {
        let stream = UnixStream::connect(socket)?;
        stream.set_read_timeout(Some(RELAY_REPLY_TIMEOUT))?;
        let reader = BufReader::new(stream.try_clone()?);
        *conn = Some(RelayConn {
            reader,
            writer: stream,
        });
    }
    let Some(relay) = conn.as_mut() else {
        return Err(io::Error::other("relay connection missing"));
    };
    relay.writer.write_all(raw.as_bytes())?;
    relay.writer.write_all(b"\n")?;
    relay.writer.flush()?;
    let mut reply = String::new();
    let read = relay
        .reader
        .by_ref()
        .take(RELAY_REPLY_LIMIT)
        .read_line(&mut reply)?;
    if read == 0 {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "relay closed the connection",
        ));
    }
    let reply = reply.trim_end_matches(['\n', '\r']).to_string();
    if reply.starts_with("ok ") || reply.starts_with("dup ") || reply.starts_with("err ") {
        Ok(reply)
    } else {
        Err(io::Error::other("relay sent a malformed reply"))
    }
}

fn skip_rest_of_line<R: BufRead>(input: &mut R) -> io::Result<()> {
    loop {
        let buffer = input.fill_buf()?;
        if buffer.is_empty() {
            return Ok(());
        }
        if let Some(position) = buffer.iter().position(|&b| b == b'\n') {
            input.consume(position + 1);
            return Ok(());
        }
        let length = buffer.len();
        input.consume(length);
    }
}
