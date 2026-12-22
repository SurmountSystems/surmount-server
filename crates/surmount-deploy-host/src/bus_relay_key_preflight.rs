//! Bus-relay webhook key preflight for `just deploy-dry-run surmount-2`.
//!
//! Activation and ExecStartPre already run `surmount-bus-relay check-key-file`.
//! Dry-run never runs those. This script is the same class as the bootloader
//! and unit preflights: on the live host, against the rooted candidate
//! toplevel, fail closed on a missing or bad-mode key when the unit is in
//! that toplevel. No unit means skip (exit 0).

/// Host-local signing key. Same default as `surmount.busRelay.keyFile`.
pub const BUS_RELAY_WEBHOOK_KEY_PATH: &str =
    "/var/lib/surmount/secrets/surmount-bus-relay.webhook.sec";

/// Quote one word for bash (single quotes).
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Preflight bash: skip if the rooted toplevel has no
/// `surmount-bus-relay.service`; otherwise fail closed unless
/// [`BUS_RELAY_WEBHOOK_KEY_PATH`] is a regular file, root:root, mode 0400.
pub fn bus_relay_key_preflight_script(toplevel: &str) -> String {
    bus_relay_key_preflight_script_owned(toplevel, BUS_RELAY_WEBHOOK_KEY_PATH, 0, 0)
}

/// Same gate with an explicit key path and expected owner (tests run
/// unprivileged, so they cannot create uid 0 files).
pub fn bus_relay_key_preflight_script_owned(
    toplevel: &str,
    key_path: &str,
    uid: u32,
    gid: u32,
) -> String {
    format!(
        r#"toplevel={tl}
key={key}
want_uid={uid}
want_gid={gid}
fail() {{ echo "bus-relay-key-preflight: $*" >&2; exit 1; }}
toplevel=$(readlink -f "$toplevel") || fail "cannot resolve toplevel"
unit="$toplevel/etc/systemd/system/surmount-bus-relay.service"
if [ ! -e "$unit" ]; then
  echo "bus-relay-key-preflight: no surmount-bus-relay.service; skip"
  exit 0
fi
[ -e "$key" ] || fail "key file missing: $key"
[ -L "$key" ] && fail "key file is a symlink: $key"
[ -f "$key" ] || fail "key file is not a regular file: $key"
owner=$(stat -c '%u' "$key")
group=$(stat -c '%g' "$key")
mode=$(stat -c '%a' "$key")
if [ "$owner" != "$want_uid" ] || [ "$group" != "$want_gid" ]; then
  fail "key file owner ${{owner}}:${{group}}, want ${{want_uid}}:${{want_gid}}"
fi
[ "$mode" = 400 ] || fail "key file mode $mode, want 400"
echo "bus-relay-key-preflight: $key is ${{want_uid}}:${{want_gid}} 0400"
"#,
        tl = sh_quote(toplevel),
        key = sh_quote(key_path),
        uid = uid,
        gid = gid,
    )
}
