//! surmount-heartwood-ops:
//! - `init-key`: generate a per-host Radicle key (mode 0600). Never copies.
//! - `check-key-file --path`: ExecStartPre gate for that OpenSSH Ed25519 secret.
//! - `import-sqlite`: one-shot offline SQLite reader (PostgreSQL write is T4).
//! - `rebuild-metadata`: reconstruct refs and COB indexes from storage/<rid>.
//! - `restore --rid --manifest`: recreate a bare Git repo and run git fsck.

use std::process::ExitCode;

use surmount_heartwood_ops::run;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("surmount-heartwood-ops: {err}");
            ExitCode::from(err.exit_code() as u8)
        }
    }
}
