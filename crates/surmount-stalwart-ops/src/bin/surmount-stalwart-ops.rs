//! Packaged operator CLI for Heartwood spec 7.2 PostgreSQL plus Keep work.
//! Never migrates live Stalwart. Never opens `/var/lib/stalwart-mail/db`.

use std::env;
use std::process::ExitCode;

use surmount_stalwart_ops::{run_blob_copy, run_pg_migrate};

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let cmd = args.next();
    let result = match cmd.as_deref() {
        Some("pg-migrate") => run_pg_migrate(args),
        Some("blob-copy") => run_blob_copy(args),
        Some("-h" | "--help") | None => {
            print!(
                "\
Usage:
  surmount-stalwart-ops pg-migrate sanitize --from DIR --to DIR
  surmount-stalwart-ops blob-copy --from DIR --to DIR

Never migrate live Stalwart. Never point a second engine at
/var/lib/stalwart-mail/db. Unset CONFIG_PATH before export or import.
"
            );
            Ok(())
        }
        Some(other) => Err(surmount_stalwart_ops::ToolError::blocked(format!(
            "unknown command {other}"
        ))),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(u8::try_from(e.exit_code).unwrap_or(1))
        }
    }
}
