//! Bind the HA DNS control socket and serve Hickory authoritative UDP.

use std::ffi::OsString;
use std::path::PathBuf;

use surmount_ha_dns::{CONTROL_SOCK, HaDns, USAGE, bind_control};

fn main() {
    std::process::exit(run(std::env::args_os()));
}

fn run<I>(args: I) -> i32
where
    I: IntoIterator<Item = OsString>,
{
    let args: Vec<OsString> = args.into_iter().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{USAGE}");
        return 0;
    }
    let sock = sock_path(&args);
    let udp_bind = udp_bind(&args);
    let listener = match bind_control(&sock) {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("surmount-ha-dns: {err}");
            return 1;
        }
    };
    eprintln!("surmount-ha-dns: bound {}", sock.display());
    let ha = HaDns::new();
    if let Err(err) = ha.publish_dkim("surmount-1") {
        eprintln!("surmount-ha-dns: publish surmount-1 DKIM: {err}");
        return 1;
    }
    if let Err(err) = ha.publish_dkim("surmount-2") {
        eprintln!("surmount-ha-dns: publish surmount-2 DKIM: {err}");
        return 1;
    }
    match ha.zone().serve_udp(&udp_bind) {
        Ok((addr, handle)) => {
            eprintln!("surmount-ha-dns: hickory serving {addr}");
            let _ = handle.join();
            drop(listener);
            0
        }
        Err(err) => {
            eprintln!("surmount-ha-dns: hickory serve {udp_bind}: {err}");
            1
        }
    }
}

fn sock_path(args: &[OsString]) -> PathBuf {
    args.windows(2)
        .find(|w| w[0] == "--control-sock")
        .map(|w| PathBuf::from(&w[1]))
        .unwrap_or_else(|| PathBuf::from(CONTROL_SOCK))
}

fn udp_bind(args: &[OsString]) -> String {
    args.windows(2)
        .find(|w| w[0] == "--udp-bind")
        .map(|w| w[1].to_string_lossy().into_owned())
        .unwrap_or_else(|| "127.0.0.1:0".to_string())
}
