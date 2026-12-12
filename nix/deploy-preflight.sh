#!/usr/bin/env bash
# Shared deploy preflight. justfile _deploy-pipeline and
# nix/deploy-dry-run-horizon.nix invoke this after --to daemon and
# before deploy-rs. SSH uses NIX_SSHOPTS / IdentityFile from the caller.
# Do not fail on "would NOT stop". When live vs candidate store paths
# differ for sshd, glibc, pam, nss, openssh, or sshguard, fail closed
# unless sshd.service is in "would restart" and is not in
# "would NOT restart". Never --no-check-sigs. Do not hardcode a home path.
set -euo pipefail

activatable="${1:-${ACTIVATABLE:-}}"
if [ -z "$activatable" ]; then
  echo "usage: deploy-preflight.sh ACTIVATABLE" >&2
  exit 2
fi
case "$activatable" in
  /nix/store/*) ;;
  *)
    echo "deploy-preflight: activatable must be a /nix/store path" >&2
    exit 1
    ;;
esac

ssh_key="${SURMOUNT_SSH_KEY:-${HOME}/.ssh/id_ed25519}"
read -r -a nix_ssh_opts <<< "${NIX_SSHOPTS:-}"
if [ "${#nix_ssh_opts[@]}" -eq 0 ]; then
  nix_ssh_opts=(-o IdentityFile="$ssh_key" -o BatchMode=yes -o IdentitiesOnly=yes)
fi
ssh_base=(ssh "${nix_ssh_opts[@]}")
target=root@surmount-1
rbash() { "${ssh_base[@]}" "$target" -- "bash -lc $(printf '%q' "$1")"; }

quoted=$(printf '%q' "$activatable")
remote=$(cat <<'REMOTE'
set -euo pipefail
export PATH=/run/current-system/sw/bin:$PATH
activatable=@@ACTIVATABLE@@

if [ ! -e "$activatable" ]; then
  echo "deploy-preflight: activatable is not on the live store" >&2
  exit 1
fi
if [ ! -e "$activatable/bin/switch-to-configuration" ]; then
  echo "deploy-preflight: candidate has no bin/switch-to-configuration" >&2
  exit 1
fi

current=/nix/var/nix/profiles/system
if [ ! -e "$current" ]; then
  echo "deploy-preflight: current system profile is missing" >&2
  exit 1
fi
if [ ! -e "$current/bin/deploy-rs-activate" ] && [ ! -e "$current/bin/switch-to-configuration" ]; then
  echo "deploy-preflight: current system profile cannot be reactivated (no deploy-rs-activate and no bin/switch-to-configuration)" >&2
  exit 1
fi

store_of() {
  if [ -e "$1" ] || [ -L "$1" ]; then
    readlink -f "$1" || true
  fi
}

paths_differ=0
compare_pair() {
  local left right
  left=$(store_of "$1")
  right=$(store_of "$2")
  if [ -z "$left" ] && [ -z "$right" ]; then
    return 0
  fi
  if [ "$left" != "$right" ]; then
    paths_differ=1
  fi
}

live=$(readlink -f /run/current-system)
if [ -z "$live" ] || [ ! -e "$live" ]; then
  echo "deploy-preflight: live current-system is missing" >&2
  exit 1
fi
cand=$activatable
compare_pair "$live/sw/bin/sshd" "$cand/sw/bin/sshd"
compare_pair "$live/sw/bin/ssh" "$cand/sw/bin/ssh"
compare_pair "$live/sw/lib/libc.so.6" "$cand/sw/lib/libc.so.6"
compare_pair "$live/sw/lib/libpam.so.0" "$cand/sw/lib/libpam.so.0"
compare_pair "$live/sw/lib/security/pam_unix.so" "$cand/sw/lib/security/pam_unix.so"
compare_pair "$live/sw/lib/libnss_files.so.2" "$cand/sw/lib/libnss_files.so.2"
compare_pair "$live/sw/bin/nscd" "$cand/sw/bin/nscd"
compare_pair "$live/sw/bin/sshguard" "$cand/sw/bin/sshguard"
compare_pair "$live/etc/systemd/system/sshd.service" "$cand/etc/systemd/system/sshd.service"
compare_pair "$live/etc/systemd/system/sshguard.service" "$cand/etc/systemd/system/sshguard.service"
compare_pair "$live/systemd/system/sshd.service" "$cand/systemd/system/sshd.service"
compare_pair "$live/systemd/system/sshguard.service" "$cand/systemd/system/sshguard.service"

dry_ec=0
dry_out=$("$activatable/bin/switch-to-configuration" dry-activate 2>&1) || dry_ec=$?
if [ "$dry_ec" -eq 127 ]; then
  echo "deploy-preflight: switch-to-configuration dry-activate could not run" >&2
  exit 1
fi

section=
restart_units=""
not_restart_units=""
while IFS= read -r line || [ -n "$line" ]; do
  line=${line%$'\r'}
  case "$line" in
    "would NOT restart"*)
      section=not_restart
      not_restart_units=$not_restart_units${line#*:}$'\n'
      ;;
    "would restart"*)
      section=restart
      restart_units=$restart_units${line#*:}$'\n'
      ;;
    "would NOT stop"*)
      section=
      ;;
    would*)
      section=
      ;;
    *)
      case "$section" in
        restart) restart_units=$restart_units${line}$'\n' ;;
        not_restart) not_restart_units=$not_restart_units${line}$'\n' ;;
      esac
      ;;
  esac
done <<< "$dry_out"

unit_listed() {
  local hay=$1
  local needle=$2
  printf '%s\n' "$hay" | tr ', ' '\n' | grep -Fxq -- "$needle"
}

sshd_would_restart=0
sshd_would_not_restart=0
if unit_listed "$restart_units" "sshd.service"; then
  sshd_would_restart=1
fi
if unit_listed "$not_restart_units" "sshd.service"; then
  sshd_would_not_restart=1
fi

if [ "$paths_differ" -eq 1 ]; then
  if [ "$sshd_would_restart" -ne 1 ]; then
    echo "deploy-preflight: SSH-class store paths differ and sshd.service is not in would restart" >&2
    exit 1
  fi
  if [ "$sshd_would_not_restart" -eq 1 ]; then
    echo "deploy-preflight: SSH-class store paths differ and sshd.service is in would NOT restart" >&2
    exit 1
  fi
fi
REMOTE
)
remote=${remote//@@ACTIVATABLE@@/$quoted}
rbash "$remote"
