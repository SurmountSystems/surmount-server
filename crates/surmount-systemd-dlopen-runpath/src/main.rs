//! Command line for `surmount-systemd-dlopen-runpath`.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let output = surmount_systemd_dlopen_runpath::run(&args);
    print!("{}", output.stdout);
    eprint!("{}", output.stderr);
    if output.code == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
