//! TCP byte forwarding to the current primary or local replica.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use crate::error::Result;

/// Listen endpoints. Selection only; copy is [`copy_bidirectional`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForwardEndpoints {
    pub primary_sock: PathBuf,
    pub replica_sock: PathBuf,
    pub primary_tcp: u16,
    pub replica_tcp: u16,
}

impl Default for ForwardEndpoints {
    fn default() -> Self {
        Self {
            primary_sock: PathBuf::from("/run/surmount-pg/primary.sock"),
            replica_sock: PathBuf::from("/run/surmount-pg/replica.sock"),
            primary_tcp: 15_432,
            replica_tcp: 15_433,
        }
    }
}

impl ForwardEndpoints {
    pub fn primary_tcp_addr(&self) -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], self.primary_tcp))
    }

    pub fn replica_tcp_addr(&self) -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], self.replica_tcp))
    }
}

/// Copy until EOF or error on either side.
pub fn copy_bidirectional(left: &mut TcpStream, right: &mut TcpStream) -> io::Result<(u64, u64)> {
    left.set_nodelay(true)?;
    right.set_nodelay(true)?;
    let mut left_read = left.try_clone()?;
    let mut right_write = right.try_clone()?;
    let mut right_read = right.try_clone()?;
    let mut left_write = left.try_clone()?;
    let t = thread::spawn(move || io::copy(&mut left_read, &mut right_write));
    let right_to_left = io::copy(&mut right_read, &mut left_write)?;
    let left_to_right = t
        .join()
        .map_err(|_| io::Error::other("forward copy thread panicked"))??;
    Ok((left_to_right, right_to_left))
}

/// Accept one client, connect to `target`, copy both directions.
pub fn accept_and_forward(listener: &TcpListener, target: SocketAddr) -> Result<()> {
    let (mut client, _) = listener.accept()?;
    let mut upstream = TcpStream::connect(target)?;
    copy_bidirectional(&mut client, &mut upstream)?;
    Ok(())
}

/// Bind, accept, connect to the chosen endpoint, copy until `stop`.
pub fn listen_and_forward(
    listen: SocketAddr,
    target: SocketAddr,
    stop: Arc<AtomicBool>,
) -> Result<SocketAddr> {
    let listener = TcpListener::bind(listen)?;
    let bound = listener.local_addr()?;
    listener.set_nonblocking(true)?;
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((mut client, _)) => {
                thread::spawn(move || {
                    let _ = client.set_nonblocking(false);
                    match TcpStream::connect(target) {
                        Ok(mut upstream) => {
                            let _ = copy_bidirectional(&mut client, &mut upstream);
                        }
                        Err(_) => {}
                    }
                });
            }
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(10));
            }
            Err(err) => return Err(err.into()),
        }
    }
    Ok(bound)
}

/// Echo helper for dest tests: one connection, write back the same bytes.
pub fn echo_once(listener: &TcpListener) -> io::Result<()> {
    let (mut stream, _) = listener.accept()?;
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf)?;
    stream.write_all(&buf[..n])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn forward_copies_bytes_both_directions() {
        let echo = TcpListener::bind("127.0.0.1:0").expect("echo bind");
        let echo_addr = echo.local_addr().expect("echo addr");
        thread::spawn(move || {
            let _ = echo_once(&echo);
        });

        let fwd = TcpListener::bind("127.0.0.1:0").expect("fwd bind");
        let fwd_addr = fwd.local_addr().expect("fwd addr");
        thread::spawn(move || {
            let _ = accept_and_forward(&fwd, echo_addr);
        });

        thread::sleep(Duration::from_millis(40));
        let mut client = TcpStream::connect(fwd_addr).expect("connect forward");
        client.write_all(b"ping").expect("write");
        let mut buf = [0u8; 4];
        client.read_exact(&mut buf).expect("read echo");
        assert_eq!(&buf, b"ping");
    }

    #[test]
    fn listen_loop_stops() {
        let echo = TcpListener::bind("127.0.0.1:0").expect("echo bind");
        let echo_addr = echo.local_addr().expect("echo addr");
        thread::spawn(move || {
            let _ = echo_once(&echo);
        });
        let stop = Arc::new(AtomicBool::new(false));
        let stop_t = stop.clone();
        let handle = thread::spawn(move || {
            listen_and_forward("127.0.0.1:0".parse().unwrap(), echo_addr, stop_t)
        });
        thread::sleep(Duration::from_millis(30));
        stop.store(true, Ordering::SeqCst);
        let bound = handle.join().expect("thread").expect("listen");
        assert_ne!(bound.port(), 0);
    }
}
