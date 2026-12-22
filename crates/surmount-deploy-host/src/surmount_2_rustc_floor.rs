//! Rustc 1.100.1 floor walk for `just deploy surmount-2`.
//!
//! After the toplevel GC root exists, this script SSHes to
//! `root@surmount-2` and walks that rooted toplevel's closure listing
//! on that host with `surmount-rustc-floor-check`. Classified names are
//! rustc, cargo, rustc-wrapper, auditable-cargo, clippy, rustfmt,
//! lzbt-systemd, nanoda_bin, con-ron, and leantar (not rust-analyzer,
//! rustc-demangler, or rustfilt). Fail closed if any classified store
//! path is below 1.100.1. The listing and the closure stay on
//! surmount-2; they are never copied to horizon.
//!
//! Wire-1 must run this via local bash after the toplevel GC root, not
//! wrap it in `Target::bash` (that would nest SSH).

/// SSH target. The walk runs on this host, not on horizon.
pub const RUSTC_FLOOR_SSH_TARGET: &str = "root@surmount-2";

/// Floor crate identity version. Classified paths below this fail closed.
pub const RUSTC_FLOOR_VERSION: &str = "1.100.1";

/// Quote one word for bash (single quotes).
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

fn grep_floor_version() -> String {
    RUSTC_FLOOR_VERSION.replace('.', r"\.")
}

/// Horizon bash: SSH to [`RUSTC_FLOOR_SSH_TARGET`], walk `toplevel` on
/// that host with `surmount-rustc-floor-check`, fail closed below
/// [`RUSTC_FLOOR_VERSION`]. Never scp, rsync, or nix-copy the listing
/// or the closure to horizon.
pub fn rustc_floor_script(toplevel: &str) -> String {
    format!(
        r#"set -euo pipefail
fail() {{ echo "rustc-floor: $*" >&2; exit 1; }}
ssh -T -o BatchMode=yes {target} -- bash -s <<'REMOTE' || fail "ssh {ssh_target} rustc-floor walk failed"
set -euo pipefail
export PATH=/run/current-system/sw/bin:$PATH
fail() {{ echo "rustc-floor: $*" >&2; exit 1; }}
toplevel={tl}
toplevel=$(readlink -f "$toplevel") || fail "cannot resolve toplevel"
[ -e "$toplevel" ] || fail "rooted toplevel is missing: $toplevel"
listing=$(mktemp)
allowed=$(mktemp)
trap 'rm -f -- "$listing" "$allowed"' EXIT
nix --extra-experimental-features nix-command path-info --recursive "$toplevel" > "$listing" \
  || fail "nix path-info --recursive failed for $toplevel"
# Longest prefixes first so rustc-wrapper is not rustc.
class_re='/nix/store/[0-9a-z]{{32}}-(auditable-cargo-bootstrap|rustc-bootstrap-wrapper|auditable-cargo|rustc-bootstrap|cargo-bootstrap|rustc-wrapper|lzbt-systemd|nanoda_bin|leantar|con-ron|rustfmt|clippy|rustc|cargo)-[0-9][^[:space:]]*'
classified=$(grep -E "$class_re" "$listing" || true)
if [ -n "$classified" ]; then
  below=$(printf '%s\n' "$classified" | grep -vE -- '-{ver_re}(\.drv)?$' || true)
  if [ -n "$below" ]; then
    fail "classified Rust binary below {ver} in $toplevel: $below"
  fi
  printf '%s\n' "$classified" | grep -E -- '-{ver_re}(\.drv)?$' > "$allowed" || true
else
  : > "$allowed"
fi
check=$(command -v surmount-rustc-floor-check || true)
if [ -z "$check" ] && [ -x "$toplevel/sw/bin/surmount-rustc-floor-check" ]; then
  check="$toplevel/sw/bin/surmount-rustc-floor-check"
fi
if [ -z "$check" ] && [ -x "$toplevel/bin/surmount-rustc-floor-check" ]; then
  check="$toplevel/bin/surmount-rustc-floor-check"
fi
[ -n "$check" ] && [ -x "$check" ] || fail "surmount-rustc-floor-check is missing on surmount-2"
"$check" --listing "$listing" --allowed "$allowed" \
  || fail "surmount-rustc-floor-check failed closed for $toplevel"
echo "rustc-floor: $toplevel classified rustc cargo clippy rustfmt lzbt-systemd nanoda_bin con-ron leantar at {ver}"
REMOTE
"#,
        target = sh_quote(RUSTC_FLOOR_SSH_TARGET),
        ssh_target = RUSTC_FLOOR_SSH_TARGET,
        tl = sh_quote(toplevel),
        ver = RUSTC_FLOOR_VERSION,
        ver_re = grep_floor_version(),
    )
}
