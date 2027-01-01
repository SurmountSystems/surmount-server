//! Activation-time key and secret preflights for `just deploy` and
//! `just deploy-dry-run` on both `surmount-2` and `mail-vps` (`surmount-1`).
//!
//! `switch-to-configuration dry-activate` never runs `<toplevel>/activate`
//! (`system.activationScripts.*`) and never executes systemd unit
//! `ExecStartPre=`, `LoadCredential=`, or mandatory `EnvironmentFile=`
//! loading. These scripts run on the target host against the rooted candidate
//! toplevel (or activatable profile) and fail closed with exact provisioning
//! commands before live activation can fail and roll back.

/// Default host-local bus-relay HMAC signing key (`surmount.busRelay.keyFile`).
pub const BUS_RELAY_WEBHOOK_KEY_PATH: &str =
    "/var/lib/surmount/secrets/surmount-bus-relay.webhook.sec";

/// Default host-local bus-relay Ed25519 seed (`surmount.busRelay.ed25519KeyFile`).
pub const BUS_RELAY_ED25519_KEY_PATH: &str = "/var/lib/surmount/secrets/surmount-bus-relay.ed25519";

/// Largest key file accepted by `surmount-bus-relay check-key-file`.
pub const BUS_RELAY_MAX_KEY_BYTES: u64 = 4_096;

/// Raw Ed25519 seed size required by `surmount-bus-relay serve`.
pub const BUS_RELAY_ED25519_SEED_BYTES: u64 = 32;

/// Quote one word for bash (single quotes).
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Preflight bash for `surmount-bus-relay`: skip if the candidate toplevel
/// (or activatable profile) has no `surmount-bus-relay.service`; otherwise
/// fail closed unless both `webhook-key` ([`BUS_RELAY_WEBHOOK_KEY_PATH`] or
/// the path declared in `LoadCredential=webhook-key:...`) and `ed25519-key`
/// ([`BUS_RELAY_ED25519_KEY_PATH`] or `LoadCredential=ed25519-key:...`) are
/// regular non-symlink files, owned `root:root`, mode `0400`, non-empty
/// (`<= 4096` bytes, and exact 32 raw bytes for Ed25519).
pub fn bus_relay_key_preflight_script(toplevel: &str) -> String {
    bus_relay_key_preflight_script_owned(
        toplevel,
        BUS_RELAY_WEBHOOK_KEY_PATH,
        BUS_RELAY_ED25519_KEY_PATH,
        0,
        0,
    )
}

/// Same bus-relay key gate with explicit default paths and expected owner
/// (tests run unprivileged, so they cannot create uid 0 files).
pub fn bus_relay_key_preflight_script_owned(
    toplevel: &str,
    webhook_key_path: &str,
    ed25519_key_path: &str,
    uid: u32,
    gid: u32,
) -> String {
    format!(
        r#"toplevel={tl}
default_webhook={webhook}
default_ed25519={ed25519}
want_uid={uid}
want_gid={gid}
fail_count=0
fail_msg() {{ echo "bus-relay-key-preflight: $*" >&2; fail_count=$((fail_count + 1)); }}
toplevel=$(readlink -f "$toplevel") || {{ echo "bus-relay-key-preflight: cannot resolve toplevel" >&2; exit 1; }}
if [ -L "$toplevel/system" ]; then
  sys_target=$(readlink -f "$toplevel/system") || {{ echo "bus-relay-key-preflight: cannot resolve toplevel/system" >&2; exit 1; }}
  toplevel=$(dirname "$sys_target")
fi
unit="$toplevel/etc/systemd/system/surmount-bus-relay.service"
if [ ! -e "$unit" ]; then
  echo "bus-relay-key-preflight: no surmount-bus-relay.service; skip"
  exit 0
fi
if [ -L "$unit" ] && [ "$(readlink -f "$unit")" = /dev/null ]; then
  echo "bus-relay-key-preflight: surmount-bus-relay.service is masked; skip"
  exit 0
fi
webhook_key="$default_webhook"
ed25519_key="$default_ed25519"
for uf in "$unit" "$toplevel/etc/systemd/system/surmount-bus-relay.service.d"/*.conf; do
  [ -f "$uf" ] || continue
  parsed_webhook=$(sed -n 's/^[[:space:]]*LoadCredential=webhook-key://p' "$uf" | tail -n 1 | tr -d "\"'\r")
  if [ -n "$parsed_webhook" ]; then
    webhook_key="$parsed_webhook"
  fi
  parsed_ed25519=$(sed -n 's/^[[:space:]]*LoadCredential=ed25519-key://p' "$uf" | tail -n 1 | tr -d "\"'\r")
  if [ -n "$parsed_ed25519" ]; then
    ed25519_key="$parsed_ed25519"
  fi
done
check_bus_key() {{
  label="$1"
  key="$2"
  init_subcmd="$3"
  exact_bytes="$4"
  init_cmd="surmount-bus-relay $init_subcmd --path $key"
  case "$key" in
    /*) ;;
    *) fail_msg "$label key path must be absolute: $key"; return ;;
  esac
  case "$key" in
    /nix/store/*) fail_msg "$label key path must never live in /nix/store: $key"; return ;;
  esac
  if [ -L "$key" ]; then
    fail_msg "$label key file is a symlink (symlinks are refused): $key; replace it as root on this host with: $init_cmd --force"
    return
  fi
  if [ ! -e "$key" ]; then
    fail_msg "$label key file missing: $key; provision it as root on this host with: $init_cmd"
    return
  fi
  if [ ! -f "$key" ]; then
    fail_msg "$label key file is not a regular file: $key; replace it as root on this host with: $init_cmd --force"
    return
  fi
  owner=$(stat -c '%u' "$key")
  group=$(stat -c '%g' "$key")
  mode=$(stat -c '%a' "$key")
  size=$(stat -c '%s' "$key")
  if [ "$owner" != "$want_uid" ] || [ "$group" != "$want_gid" ]; then
    fail_msg "$label key file $key owner ${{owner}}:${{group}}, want ${{want_uid}}:${{want_gid}}; fix with: chown ${{want_uid}}:${{want_gid}} $key (or re-init with: $init_cmd --force)"
  fi
  if [ "$mode" != "400" ]; then
    fail_msg "$label key file $key mode $mode, want 0400; fix with: chmod 0400 $key (or re-init with: $init_cmd --force)"
  fi
  if [ "$size" -eq 0 ]; then
    fail_msg "$label key file $key is empty (0 bytes); provision it as root on this host with: $init_cmd --force"
  elif [ "$size" -gt {max_bytes} ]; then
    fail_msg "$label key file $key is $size bytes (max {max_bytes} bytes); re-init as root on this host with: $init_cmd --force"
  elif [ "$exact_bytes" -gt 0 ] && [ "$size" -ne "$exact_bytes" ]; then
    fail_msg "$label key file $key is $size bytes, want $exact_bytes raw bytes; re-init as root on this host with: $init_cmd --force"
  fi
}}
check_bus_key "webhook-key" "$webhook_key" "init-key" 0
check_bus_key "ed25519-key" "$ed25519_key" "init-ed25519" {ed25519_bytes}
if [ "$fail_count" -ne 0 ]; then
  exit 1
fi
echo "bus-relay-key-preflight: webhook-key ($webhook_key) and ed25519-key ($ed25519_key) are ${{want_uid}}:${{want_gid}} 0400"
"#,
        tl = sh_quote(toplevel),
        webhook = sh_quote(webhook_key_path),
        ed25519 = sh_quote(ed25519_key_path),
        max_bytes = BUS_RELAY_MAX_KEY_BYTES,
        ed25519_bytes = BUS_RELAY_ED25519_SEED_BYTES,
    )
}

/// Comprehensive activation-time secret, key, and directory preflight for
/// both `surmount-2` and `mail-vps` (`surmount-1`).
///
/// Inspects the candidate toplevel (or activatable profile) and checks:
/// 1. `system.activationScripts.surmountDeploySecrets` (every `{ path; kind; }`
///    entry in `surmount-check-deploy-secrets` when `requireDeployMaterial` is on);
/// 2. every `check-key-file --path <path>` call in `<toplevel>/activate` and
///    unit `ExecStartPre=` (`surmount-bus-relay`, `surmount-heartwood-ops`, or
///    any future module);
/// 3. `system.activationScripts.surmount-mail-tls-copy` destination directory
///    conflicts when source TLS PEMs exist;
/// 4. mandatory `LoadCredential=` host files on `surmount-*.service` and
///    `stalwart-*.service` (strict `0:0 0400` for bus-relay and uptime-monitor
///    webhook keys; regular non-empty file for others unless skipped by
///    `ConditionPathExists=`);
/// 5. mandatory `EnvironmentFile=` host files (without leading `-` and not
///    guarded by `ConditionPathExists=`) on `surmount-*.service` and
///    `stalwart-*.service`;
/// 6. `sops-install-secrets` key material when active in `<toplevel>/activate`.
pub fn activation_secrets_preflight_script(toplevel: &str) -> String {
    activation_secrets_preflight_script_owned(toplevel, 0, 0)
}

/// Same activation-secrets preflight with an explicit expected owner for
/// unprivileged unit tests.
pub fn activation_secrets_preflight_script_owned(toplevel: &str, uid: u32, gid: u32) -> String {
    format!(
        r#"toplevel={tl}
want_uid={uid}
want_gid={gid}
fail_count=0
checked_count=0
seen_key_checks=" "
fail_msg() {{ echo "activation-secrets-preflight: $*" >&2; fail_count=$((fail_count + 1)); }}
hint_for_path() {{
  case "$1" in
    *surmount-bus-relay.webhook.sec)
      printf 'surmount-bus-relay init-key --path %s' "$1"
      ;;
    *surmount-bus-relay.ed25519)
      printf 'surmount-bus-relay init-ed25519 --path %s' "$1"
      ;;
    */keys/radicle)
      printf 'surmount-heartwood-ops init-key --path %s' "$1"
      ;;
    */secrets/uptime-monitor/*)
      printf 'install root:root 0400 HMAC key at %s (e.g. surmount-bus-relay init-key --path %s; see docs/SECRETS.md)' "$1" "$1"
      ;;
    */secrets/host-keys|*/secrets/host-keys/*)
      printf 'surmount-host-keys ensure --config /etc/surmount/host-keys.json'
      ;;
    */secrets/tls/*|*/secrets/mail/tls/*)
      printf 'just secrets-install-host (or just laptop-renew-cert for TLS PEMs; see docs/SECRETS.md)'
      ;;
    */secrets/arti/*|*/arti/onion-service*)
      printf 'just secrets-install-host (kind=arti-hs-bundle; see docs/SECRETS.md)'
      ;;
    *)
      printf 'just secrets-install-host or provision %s on the target host (never in git; see docs/SECRETS.md)' "$1"
      ;;
  esac
}}
check_strict_0400() {{
  src_label="$1"
  key="$2"
  init_hint="$3"
  exact_bytes="$4"
  case "$key" in
    /*) ;;
    *) fail_msg "$src_label: key path must be absolute: $key"; return ;;
  esac
  case "$key" in
    /nix/store/*) fail_msg "$src_label: key path must never live in /nix/store: $key"; return ;;
  esac
  if [ -L "$key" ]; then
    fail_msg "$src_label: key file is a symlink (symlinks are refused): $key; provision with: $init_hint"
    return
  fi
  if [ ! -e "$key" ]; then
    fail_msg "$src_label: key file missing: $key; provision with: $init_hint"
    return
  fi
  if [ ! -f "$key" ]; then
    fail_msg "$src_label: key file is not a regular file: $key; provision with: $init_hint"
    return
  fi
  owner=$(stat -c '%u' "$key")
  group=$(stat -c '%g' "$key")
  mode=$(stat -c '%a' "$key")
  size=$(stat -c '%s' "$key")
  if [ "$owner" != "$want_uid" ] || [ "$group" != "$want_gid" ]; then
    fail_msg "$src_label: key file $key owner ${{owner}}:${{group}}, want ${{want_uid}}:${{want_gid}}; fix with: chown ${{want_uid}}:${{want_gid}} $key (or provision with: $init_hint)"
  fi
  if [ "$mode" != "400" ]; then
    fail_msg "$src_label: key file $key mode $mode, want 0400; fix with: chmod 0400 $key (or provision with: $init_hint)"
  fi
  if [ "$size" -eq 0 ]; then
    fail_msg "$src_label: key file $key is empty (0 bytes); provision with: $init_hint"
  elif [ "$size" -gt {max_bytes} ]; then
    fail_msg "$src_label: key file $key is $size bytes (max {max_bytes} bytes); provision with: $init_hint"
  elif [ "$exact_bytes" -gt 0 ] && [ "$size" -ne "$exact_bytes" ]; then
    fail_msg "$src_label: key file $key is $size bytes, want $exact_bytes raw bytes; provision with: $init_hint"
  fi
}}
check_heartwood_key() {{
  src_label="$1"
  key="$2"
  init_hint="surmount-heartwood-ops init-key --path $key"
  case "$key" in
    /*) ;;
    *) fail_msg "$src_label: Radicle key path must be absolute: $key"; return ;;
  esac
  case "$key" in
    /nix/store/*) fail_msg "$src_label: Radicle key path must never live in /nix/store: $key"; return ;;
  esac
  if [ -L "$key" ]; then
    fail_msg "$src_label: Radicle key file is a symlink: $key; provision with: $init_hint"
    return
  fi
  if [ ! -e "$key" ]; then
    fail_msg "$src_label: Radicle key file missing: $key; provision with: $init_hint"
    return
  fi
  if [ ! -f "$key" ]; then
    fail_msg "$src_label: Radicle key file is not a regular file: $key; provision with: $init_hint"
    return
  fi
  mode=$(stat -c '%a' "$key")
  size=$(stat -c '%s' "$key")
  if [ "$mode" != "600" ] && [ "$mode" != "400" ]; then
    fail_msg "$src_label: Radicle key file $key mode $mode, want 0600 (or 0400); fix with: chmod 0600 $key"
  fi
  if [ "$size" -eq 0 ]; then
    fail_msg "$src_label: Radicle key file $key is empty (0 bytes); provision with: $init_hint"
  fi
}}
check_generic_key_file() {{
  src_label="$1"
  key="$2"
  init_hint=$(hint_for_path "$key")
  case "$key" in
    /*) ;;
    *) fail_msg "$src_label: key path must be absolute: $key"; return ;;
  esac
  case "$key" in
    /nix/store/*) fail_msg "$src_label: key path must never live in /nix/store: $key"; return ;;
  esac
  if [ -L "$key" ]; then
    fail_msg "$src_label: key file is a symlink: $key; provision with: $init_hint"
    return
  fi
  if [ ! -e "$key" ]; then
    fail_msg "$src_label: key file missing: $key; provision with: $init_hint"
    return
  fi
  if [ ! -f "$key" ]; then
    fail_msg "$src_label: key file is not a regular file: $key; provision with: $init_hint"
    return
  fi
  mode=$(stat -c '%a' "$key")
  size=$(stat -c '%s' "$key")
  if [ "$mode" != "400" ] && [ "$mode" != "600" ]; then
    fail_msg "$src_label: key file $key mode $mode, want 0400 or 0600; fix permissions before deploy"
  fi
  if [ "$size" -eq 0 ]; then
    fail_msg "$src_label: key file $key is empty (0 bytes); provision with: $init_hint"
  fi
}}
dispatch_check_key_line() {{
  src_label="$1"
  line="$2"
  kp=$(printf '%s\n' "$line" | sed -nE 's/.*check-key-file[[:space:]]+--path[[:space:]=]+([^[:space:];]+).*/\1/p' | tr -d "\"'\r")
  if [ -z "$kp" ]; then
    return
  fi
  case "$seen_key_checks" in
    *" $kp "*) return ;;
  esac
  seen_key_checks="${{seen_key_checks}}${{kp}} "
  checked_count=$((checked_count + 1))
  case "$line" in
    *surmount-bus-relay*)
      case "$kp" in
        *.ed25519) check_strict_0400 "$src_label" "$kp" "surmount-bus-relay init-ed25519 --path $kp" {ed25519_bytes} ;;
        *) check_strict_0400 "$src_label" "$kp" "surmount-bus-relay init-key --path $kp" 0 ;;
      esac
      ;;
    *surmount-heartwood-ops*)
      check_heartwood_key "$src_label" "$kp"
      ;;
    *)
      check_generic_key_file "$src_label" "$kp"
      ;;
  esac
}}

toplevel=$(readlink -f "$toplevel") || {{ echo "activation-secrets-preflight: cannot resolve toplevel" >&2; exit 1; }}
if [ -L "$toplevel/system" ]; then
  sys_target=$(readlink -f "$toplevel/system") || {{ echo "activation-secrets-preflight: cannot resolve toplevel/system" >&2; exit 1; }}
  toplevel=$(dirname "$sys_target")
fi
units="$toplevel/etc/systemd/system"
activate="$toplevel/activate"

# 1. system.activationScripts.surmountDeploySecrets (modules/secrets.nix)
deploy_secrets_script=""
if [ -f "$units/surmount-deploy-secrets-check.service" ]; then
  deploy_secrets_script=$(sed -n 's/^[[:space:]]*ExecStart=//p' "$units/surmount-deploy-secrets-check.service" | tail -n 1 | tr -d "\"'\r" | sed 's/^[+@!:-]*//')
fi
if [ -z "$deploy_secrets_script" ] && [ -r "$activate" ]; then
  deploy_secrets_script=$(grep -oE "/[^[:space:]\"']*-surmount-check-deploy-secrets" "$activate" | tail -n 1 || true)
fi
if [ -n "$deploy_secrets_script" ]; then
  if [ ! -r "$deploy_secrets_script" ]; then
    fail_msg "surmountDeploySecrets: check script is unreadable: $deploy_secrets_script"
  else
    parsed_deploy_entries=0
    while IFS= read -r line || [ -n "$line" ]; do
      case "$line" in
        *"if [ ! -f "*|*"if [ ! -d "*)
          op="-f"
          case "$line" in *"if [ ! -d "*) op="-d" ;; esac
          req_path=$(printf '%s\n' "$line" | sed 's/.*if \[ ! -[fd] //; s/ \]; then.*//' | tr -d "\"'\r")
          if [ -n "$req_path" ]; then
            parsed_deploy_entries=$((parsed_deploy_entries + 1))
            checked_count=$((checked_count + 1))
            if [ "$op" = "-d" ]; then
              if [ ! -d "$req_path" ]; then
                fail_msg "surmountDeploySecrets: required deploy secret directory missing: $req_path; provision with: $(hint_for_path "$req_path")"
              fi
            else
              if [ ! -f "$req_path" ]; then
                fail_msg "surmountDeploySecrets: required deploy secret file missing: $req_path; provision with: $(hint_for_path "$req_path")"
              fi
            fi
          fi
          ;;
      esac
    done < "$deploy_secrets_script"
    if [ "$parsed_deploy_entries" -eq 0 ]; then
      if [ -x "$deploy_secrets_script" ]; then
        checked_count=$((checked_count + 1))
        if ! "$deploy_secrets_script" >/dev/null 2>&1; then
          fail_msg "surmountDeploySecrets: $deploy_secrets_script failed; install deploy material on the host (see docs/SECRETS.md)"
        fi
      else
        fail_msg "surmountDeploySecrets: could not parse or execute $deploy_secrets_script"
      fi
    fi
  fi
fi

# 2. Any check-key-file --path invocation inside <toplevel>/activate
if [ -r "$activate" ]; then
  while IFS= read -r line || [ -n "$line" ]; do
    case "$line" in
      \#*|[[:space:]]*\#*) continue ;;
      *check-key-file*--path*)
        dispatch_check_key_line "activate" "$line"
        ;;
    esac
  done < "$activate"
fi

# 3. system.activationScripts.surmount-mail-tls-copy destination conflict check
if [ -r "$activate" ] && grep -q 'surmount-mail-tls-copy' "$activate"; then
  src_cert=$(sed -nE 's/^[[:space:]]*srcCert="([^"]+)".*/\1/p' "$activate" | tail -n 1)
  src_key=$(sed -nE 's/^[[:space:]]*srcKey="([^"]+)".*/\1/p' "$activate" | tail -n 1)
  mail_dst=$(sed -nE 's/^[[:space:]]*dst="([^"]+)".*/\1/p' "$activate" | tail -n 1)
  if [ -z "$src_cert" ]; then src_cert="/var/lib/surmount/secrets/tls/cert.pem"; fi
  if [ -z "$src_key" ]; then src_key="/var/lib/surmount/secrets/tls/key.pem"; fi
  if [ -z "$mail_dst" ]; then mail_dst="/var/lib/surmount/secrets/mail/tls"; fi
  if [ -f "$src_cert" ] && [ -f "$src_key" ]; then
    checked_count=$((checked_count + 1))
    if [ -e "$mail_dst" ] && [ ! -d "$mail_dst" ]; then
      fail_msg "surmount-mail-tls-copy: destination $mail_dst exists and is not a directory (activation mkdir -p will fail)"
    fi
    if [ -d "$mail_dst/cert.pem" ] || [ -d "$mail_dst/key.pem" ]; then
      fail_msg "surmount-mail-tls-copy: destination cert.pem or key.pem under $mail_dst is a directory (activation install will fail)"
    fi
  fi
fi

# 4. sops-nix setupSecrets key check when sops-install-secrets is active
if [ -r "$activate" ] && grep -q 'sops-install-secrets' "$activate"; then
  checked_count=$((checked_count + 1))
  sops_ok=0
  sops_manifest=$(grep -oE "/[^[:space:]\"']*sops-install-secrets[[:space:]]+[^[:space:]\"';]+" "$activate" | tail -n 1 | sed -E 's/^[^[:space:]]+[[:space:]]+//' | tr -d "\"'\r" || true)
  sops_candidates="/var/lib/sops-nix/key.txt /etc/ssh/ssh_host_ed25519_key"
  if [ -n "$sops_manifest" ] && [ -r "$sops_manifest" ]; then
    manifest_key=$(sed -nE 's/.*"keyFile"[[:space:]]*:[[:space:]]*"([^"]+)".*/\1/p' "$sops_manifest" | tail -n 1)
    if [ -n "$manifest_key" ]; then
      sops_candidates="$manifest_key $sops_candidates"
    fi
  fi
  for sk in $sops_candidates; do
    if [ -f "$sk" ] && [ -s "$sk" ]; then
      sops_ok=1
      break
    fi
  done
  if [ "$sops_ok" -eq 0 ]; then
    fail_msg "setupSecrets: sops-install-secrets is active in $activate but no age or SSH host decryption key exists ($sops_candidates); install key material before deploy (see docs/SECRETS.md)"
  fi
fi

# 5. Surmount and Stalwart systemd units: ExecStartPre check-key-file,
#    mandatory LoadCredential=, and un-conditioned mandatory EnvironmentFile=
if [ -d "$units" ]; then
  for u in "$units"/surmount-*.service "$units"/stalwart-*.service "$units"/vaultwarden.service; do
    [ -e "$u" ] || continue
    uname=${{u##*/}}
    case "$uname" in *@.*) continue ;; esac
    if [ -L "$u" ] && [ "$(readlink -f "$u")" = /dev/null ]; then continue; fi

    cond_paths=" "
    for uf in "$u" "$units/$uname.d"/*.conf; do
      [ -f "$uf" ] || continue
      while IFS= read -r line || [ -n "$line" ]; do
        case "$line" in
          \#*|[[:space:]]*\#*) continue ;;
          *ConditionPathExists=*)
            cp=$(printf '%s\n' "$line" | sed -nE 's/^[[:space:]]*ConditionPathExists=\|?(\/.*)/\1/p' | tr -d "\"'\r")
            if [ -n "$cp" ]; then
              cond_paths="${{cond_paths}}${{cp}} "
            fi
            ;;
        esac
      done < "$uf"
    done

    for uf in "$u" "$units/$uname.d"/*.conf; do
      [ -f "$uf" ] || continue
      while IFS= read -r line || [ -n "$line" ]; do
        case "$line" in
          \#*|[[:space:]]*\#*) continue ;;
        esac

        case "$line" in
          *ExecStartPre=*check-key-file*--path*)
            dispatch_check_key_line "$uname ExecStartPre" "$line"
            ;;
        esac

        case "$line" in
          *LoadCredential=*:/*)
            cred_rhs=$(printf '%s\n' "$line" | sed -nE 's/^[[:space:]]*LoadCredential=([^[:space:]]+).*/\1/p' | tr -d "\"'\r")
            cred_id=${{cred_rhs%%:*}}
            cred_path=${{cred_rhs#*:}}
            case "$cred_path" in
              /nix/store/*|"") continue ;;
              /*) ;;
              *) continue ;;
            esac
            case "$cond_paths" in
              *" $cred_path "*) continue ;;
            esac
            case "$seen_key_checks" in
              *" $cred_path "*) continue ;;
            esac
            seen_key_checks="${{seen_key_checks}}${{cred_path}} "
            checked_count=$((checked_count + 1))
            if [ "$uname" = "surmount-bus-relay.service" ]; then
              if [ "$cred_id" = "ed25519-key" ]; then
                check_strict_0400 "$uname LoadCredential=$cred_id" "$cred_path" "surmount-bus-relay init-ed25519 --path $cred_path" {ed25519_bytes}
              else
                check_strict_0400 "$uname LoadCredential=$cred_id" "$cred_path" "surmount-bus-relay init-key --path $cred_path" 0
              fi
            elif [ "$uname" = "surmount-uptime-monitor.service" ] && [ "$cred_id" = "webhook-key" ]; then
              check_strict_0400 "$uname LoadCredential=$cred_id" "$cred_path" "$(hint_for_path "$cred_path")" 0
            else
              if [ ! -e "$cred_path" ]; then
                fail_msg "$uname: LoadCredential=$cred_id file missing: $cred_path; provision with: $(hint_for_path "$cred_path")"
              elif [ ! -f "$cred_path" ]; then
                fail_msg "$uname: LoadCredential=$cred_id path is not a regular file: $cred_path; provision with: $(hint_for_path "$cred_path")"
              elif [ ! -s "$cred_path" ]; then
                fail_msg "$uname: LoadCredential=$cred_id file is empty: $cred_path; provision with: $(hint_for_path "$cred_path")"
              fi
            fi
            ;;
        esac

        case "$line" in
          *EnvironmentFile=-*|*EnvironmentFile=\"-*|*EnvironmentFile=\'-*) ;;
          *EnvironmentFile=*)
            env_path=$(printf '%s\n' "$line" | sed -nE 's/^[[:space:]]*EnvironmentFile=([^[:space:]]+).*/\1/p' | tr -d "\"'\r")
            case "$env_path" in
              /nix/store/*|"") continue ;;
              /*) ;;
              *) continue ;;
            esac
            case "$cond_paths" in
              *" $env_path "*) continue ;;
            esac
            checked_count=$((checked_count + 1))
            if [ ! -e "$env_path" ]; then
              fail_msg "$uname: mandatory EnvironmentFile missing: $env_path; provision with: $(hint_for_path "$env_path")"
            elif [ ! -f "$env_path" ]; then
              fail_msg "$uname: mandatory EnvironmentFile is not a regular file: $env_path; provision with: $(hint_for_path "$env_path")"
            elif [ ! -r "$env_path" ]; then
              fail_msg "$uname: mandatory EnvironmentFile is unreadable: $env_path"
            fi
            ;;
        esac
      done < "$uf"
    done
  done
fi

if [ "$fail_count" -ne 0 ]; then
  exit 1
fi
echo "activation-secrets-preflight: $checked_count activation/unit secret check(s) passed"
"#,
        tl = sh_quote(toplevel),
        max_bytes = BUS_RELAY_MAX_KEY_BYTES,
        ed25519_bytes = BUS_RELAY_ED25519_SEED_BYTES,
    )
}
