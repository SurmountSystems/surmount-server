//! Control socket. Product path is `/run/surmount-ha-dns/control.sock`.

use std::io;
use std::os::unix::net::UnixListener;
use std::path::Path;

pub const CONTROL_SOCK: &str = "/run/surmount-ha-dns/control.sock";

pub fn bind_control(path: &Path) -> io::Result<UnixListener> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    UnixListener::bind(path)
}
