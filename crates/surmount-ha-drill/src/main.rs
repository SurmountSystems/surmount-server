//! Operator CLI for the HA failover drill.
//!
//! No Python. Guest agent is for disposable drill VMs only. Never print
//! private key markers.

use std::env;
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::process::ExitCode;

use surmount_ha_drill::{BackendKind, DrillError, named_scenario_names, run_named};

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("guest-agent") => guest_agent(),
        Some("run") => match args.next() {
            Some(name) => run_one(&name),
            None => usage_fail("run requires a scenario name"),
        },
        Some("run-all") | None => run_all(),
        Some("--help") | Some("-h") => {
            usage();
            ExitCode::SUCCESS
        }
        Some(other) => usage_fail(&format!("unknown command {other}")),
    }
}

fn usage() {
    eprintln!(
        "surmount-ha-drill [run <scenario>|run-all|guest-agent]\n\
         In-process by default. Set SURMOUNT_HA_DRILL_QEMU=1 to drive QEMU.\n\
         Missing QEMU kernel, initrd, qcow2, or kvm then fail closed.\n\
         No Python. No NixOS python driver."
    );
}

fn usage_fail(msg: &str) -> ExitCode {
    eprintln!("surmount-ha-drill: {msg}");
    usage();
    ExitCode::from(2)
}

fn run_one(name: &str) -> ExitCode {
    match run_named(name) {
        Ok(trace) => {
            if let Err(e) = print_report(name, true, &trace.backend, trace.acks.len()) {
                eprintln!("surmount-ha-drill: {e}");
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
        Err(err) => fail_drill(name, &err),
    }
}

fn run_all() -> ExitCode {
    let mut failed = 0u8;
    for name in named_scenario_names() {
        match run_named(name) {
            Ok(trace) => {
                if let Err(e) = print_report(name, true, &trace.backend, trace.acks.len()) {
                    eprintln!("surmount-ha-drill: {e}");
                    failed = 1;
                }
            }
            Err(err) => {
                let _ = fail_drill(name, &err);
                failed = 1;
            }
        }
    }
    ExitCode::from(failed)
}

fn fail_drill(name: &str, err: &DrillError) -> ExitCode {
    let text = err.to_string();
    if text.contains("PRIV-") || text.contains("BEGIN PRIVATE") {
        eprintln!("surmount-ha-drill: {name} failed (details omitted; private material)");
    } else {
        eprintln!("surmount-ha-drill: {name} failed: {text}");
    }
    ExitCode::from(1)
}

fn print_report(name: &str, ok: bool, backend: &BackendKind, acks: usize) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(
        out,
        "{{\"ok\":{},\"scenario\":\"{}\",\"backend\":\"{}\",\"acks\":{}}}",
        if ok { "true" } else { "false" },
        name,
        backend.as_str(),
        acks
    )
}

fn guest_agent_fail(err: &str) -> ExitCode {
    if err.contains("PRIV-") || err.contains("BEGIN PRIVATE") || err.contains("AGE-SECRET-KEY") {
        eprintln!("surmount-ha-drill: guest-agent failed (details omitted; private material)");
    } else {
        eprintln!("surmount-ha-drill: guest-agent: {err}");
    }
    ExitCode::from(1)
}

/// Guest agent for disposable drill VMs. Speaks newline JSON on the virtio
/// serial port from tests/ha-failover/fixtures.nix. Never exports PRIV-.
fn guest_agent() -> ExitCode {
    let port = Path::new("/dev/virtio-ports/org.surmount.ha-drill");
    if !port.exists() {
        eprintln!(
            "surmount-ha-drill: guest-agent: missing {port}; fail closed",
            port = port.display()
        );
        return ExitCode::from(1);
    }
    let file = match std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(port)
    {
        Ok(f) => f,
        Err(e) => return guest_agent_fail(&format!("open {}: {e}", port.display())),
    };
    let mut writer = match file.try_clone() {
        Ok(w) => w,
        Err(e) => return guest_agent_fail(&format!("clone {}: {e}", port.display())),
    };
    let mut reader = BufReader::new(file);
    let mut session = match surmount_ha_drill::protocol::GuestSession::from_env() {
        Ok(s) => s,
        Err(e) => return guest_agent_fail(&e),
    };
    if let Err(e) = session.write_hello(&mut writer) {
        return guest_agent_fail(&e);
    }
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => return ExitCode::SUCCESS,
            Ok(_) => match session.handle_line(&line, &mut writer) {
                Ok(true) => {}
                Ok(false) => return ExitCode::SUCCESS,
                Err(e) => return guest_agent_fail(&e),
            },
            Err(e) => return guest_agent_fail(&format!("virtio JSON read: {e}")),
        }
    }
}
