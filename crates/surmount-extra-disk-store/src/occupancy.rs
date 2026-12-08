//! Occupancy COUNT over argv text for extra-disk `--store` Nix clients.
//!
//! Live extra-disk nix uses `--store local:///mnt/hdd/projects/server/vendor/nix-store`.
//! A COUNT that requires `--store /mnt/hdd/projects/server/vendor/nix-store` as a
//! substring is 0 while that client is running.

use crate::extra_disk_store_ok;

/// True when argv is a nix extra-disk `--store` client (path or `local://` URI).
/// Occupancy of the probe itself is false.
pub fn argv_is_extra_disk_store_client(argv: &str) -> bool {
    if !nix_store_client_program(argv) {
        return false;
    }
    extra_disk_store_flag_in_argv(argv)
}

/// COUNT extra-disk `--store` Nix clients in argv text (one line or pgrep -a dump).
///
/// Matches `--store /mnt/hdd/projects/server/vendor/nix-store` and
/// `--store local:///mnt/hdd/projects/server/vendor/nix-store`. COUNT is 0 for
/// occupancy of the probe itself, for `path:/mnt/hdd/projects/server` without
/// extra-disk `--store`, and for NVMe `/nix/store` only.
pub fn extra_disk_store_occupancy_count(argv_text: &str) -> usize {
    argv_text
        .lines()
        .filter(|line| argv_is_extra_disk_store_client(line))
        .count()
}

fn argv_after_optional_pid(argv: &str) -> &str {
    let trimmed = argv.trim();
    let Some((first, rest)) = trimmed.split_once(char::is_whitespace) else {
        return trimmed;
    };
    if !first.is_empty() && first.bytes().all(|b| b.is_ascii_digit()) {
        rest.trim_start()
    } else {
        trimmed
    }
}

fn argv_program_basename(argv: &str) -> &str {
    let cmd = argv_after_optional_pid(argv);
    let token = cmd.split_whitespace().next().unwrap_or("");
    token.rsplit('/').next().unwrap_or(token)
}

fn nix_store_client_program(argv: &str) -> bool {
    let program = argv_program_basename(argv);
    program == "nix" || program == "nix-store"
}

fn extra_disk_store_flag_in_argv(argv: &str) -> bool {
    let mut tokens = argv.split_whitespace();
    while let Some(token) = tokens.next() {
        if let Some(value) = token.strip_prefix("--store=") {
            if extra_disk_store_ok(value).is_ok() {
                return true;
            }
        } else if token == "--store" {
            if let Some(value) = tokens.next() {
                if extra_disk_store_ok(value).is_ok() {
                    return true;
                }
            }
        }
    }
    false
}
