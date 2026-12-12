# shellcheck shell=bash
# Live-disk vs live-DB copy rehearsal for one deploy target host.
# Body of nix run .#deploy-copy-rehearsal (nix/deploy-copy-rehearsal.nix,
# writeShellApplication: errexit, nounset, pipefail, shellcheck).
#
#   deploy-copy-rehearsal [--host HOST] [--vendor-store DIR] TOPLEVEL
#
# Lists TOPLEVEL's closure from HOST's vendor store, asks HOST's live
# store about those paths with nix path-info --json --json-format 2, and
# checks which paths are missing on HOST's live disk. jq parses the JSON
# on this machine. Exit 1 when a path is valid in the live DB and
# missing on the live disk. Read-only on HOST: no copy, no switch.
# SSH: IdentityFile SURMOUNT_SSH_KEY or HOME/.ssh/id_ed25519, BatchMode,
# IdentitiesOnly, no agent forwarding. ssh comes from the caller's PATH.

host=surmount-1
vendor_store=/mnt/hdd/projects/server/vendor/nix-store
toplevel=

die() {
  echo "deploy-copy-rehearsal: $*" >&2
  exit 1
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --host)
      [ "$#" -ge 2 ] || die "--host needs a value"
      host=$2
      shift 2
      ;;
    --vendor-store)
      [ "$#" -ge 2 ] || die "--vendor-store needs a value"
      vendor_store=$2
      shift 2
      ;;
    --*)
      die "unknown option: $1"
      ;;
    *)
      [ -z "$toplevel" ] || die "only one TOPLEVEL is allowed"
      toplevel=$1
      shift
      ;;
  esac
done

[ -n "$toplevel" ] || die "usage: deploy-copy-rehearsal [--host HOST] [--vendor-store DIR] TOPLEVEL"
case "$toplevel" in
  /nix/store/*) ;;
  *) die "toplevel must be a /nix/store path" ;;
esac
[[ "$host" =~ ^[A-Za-z0-9][A-Za-z0-9.-]*$ ]] || die "host must be a plain host name: $host"
case "$vendor_store" in
  /*) ;;
  *) die "vendor store must be an absolute path" ;;
esac

ssh_key="${SURMOUNT_SSH_KEY:-$HOME/.ssh/id_ed25519}"
ssh_base=(ssh -o IdentityFile="$ssh_key" -o BatchMode=yes -o IdentitiesOnly=yes "root@$host" --)

# Root's login shell may not be bash. Run each remote step under bash -lc
# with the live system PATH. ssh joins argv with spaces, so quote the
# whole script once with %q.
remote() {
  local script="export PATH=/run/current-system/sw/bin:\$PATH; unset NIX_STORE; $1"
  "${ssh_base[@]}" "bash -lc $(printf '%q' "$script")"
}
remote_nix="ionice -c 3 nice -n 19 nix --extra-experimental-features nix-command"

vendor_list=$(remote "$remote_nix --store $(printf '%q' "$vendor_store") path-info -r $(printf '%q' "$toplevel")") ||
  die "vendor path-info -r failed on $host"
[ -n "$vendor_list" ] || die "vendor path-info -r returned no paths on $host"

# path-info exits 1 when some listed paths are not valid in the live DB
# (they print as null). That is expected. ssh failure (255) or any other
# status is not.
live_status=0
live_json=$(printf '%s\n' "$vendor_list" | remote "$remote_nix path-info --stdin --json --json-format 2") ||
  live_status=$?
case "$live_status" in
  0 | 1) ;;
  *) die "live path-info --stdin exited $live_status on $host" ;;
esac
jq -e '.version == 2 and (.info | type) == "object" and (.storeDir | type) == "string"' \
  <<<"$live_json" >/dev/null ||
  die "live path-info on $host did not print --json-format 2 output"

# Remote loop: \$p expands on HOST, not here.
missing=$(printf '%s\n' "$vendor_list" |
  remote "while IFS= read -r p; do [ -n \"\$p\" ] || continue; [ -e \"\$p\" ] || printf '%s\\n' \"\$p\"; done") ||
  die "live disk check failed on $host"

# Every vendor path must sit under the live storeDir. Missing paths whose
# base name maps to an object in .info are valid in the live DB.
report=$(jq -r --arg vendor "$vendor_list" --arg missing "$missing" '
  def paths($s): $s | split("\n") | map(select(length > 0));
  .storeDir as $dir
  | .info as $info
  | (paths($vendor)) as $all
  | (paths($missing)) as $gone
  | ($all | map(select(startswith($dir + "/") | not))) as $outside
  | if ($outside | length) > 0 then
      error("paths outside \($dir): \($outside | join(" "))")
    else
      ($gone | map(select(($info[ltrimstr($dir + "/")] | type) == "object"))) as $bad
      | "total \($all | length)",
        "missing \($gone | length)",
        ($bad[] | "bad \(.)")
    end
' <<<"$live_json") || die "could not parse live path-info JSON from $host"

total=$(sed -n 's/^total //p' <<<"$report")
would=$(sed -n 's/^missing //p' <<<"$report")
bad=$(sed -n 's/^bad //p' <<<"$report")

printf 'host: %s\nalready-present: %s\nwould-copy: %s\n' "$host" "$((total - would))" "$would"
if [ -n "$bad" ]; then
  printf '%s\n' "$bad" | sed 's/^/live-DB-valid and missing on live disk: /' >&2
  die "$(printf '%s\n' "$bad" | wc -l) path(s) live-DB-valid and missing on live disk on $host"
fi
