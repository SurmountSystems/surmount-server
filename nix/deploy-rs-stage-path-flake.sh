# Stage the path: flake that deploy-rs evaluates (nix/deploy-app.nix).
#
# A git+file: flake of the vendor checkout drops gitignored host-local/,
# and a path: flake of the vendor checkout copies vendor/nix-store into
# the Nix store. This script copies the vendor checkout's public tree
# without vendor/, .git, target or result* into a root-owned 0700
# staging directory, then copies host-local from the canonical
# root-owned copy. It never reads the vendor checkout's host-local/.
#
# Usage: bash deploy-rs-stage-path-flake.sh CHECKOUT STAGING HOST_LOCAL EXCLUDES
# Run with bash. Tools come from PATH.
set -euo pipefail

if [ "$#" -ne 4 ]; then
  echo "usage: deploy-rs-stage-path-flake.sh CHECKOUT STAGING HOST_LOCAL EXCLUDES" >&2
  exit 2
fi
checkout=$1
staging=$2
host_local=$3
excludes=$4

if [ ! -d "$checkout" ]; then
  echo "vendor checkout missing or not a directory: $checkout" >&2
  exit 1
fi
if [ ! -r "$excludes" ]; then
  echo "path: flake rsync exclude list unreadable: $excludes" >&2
  exit 1
fi
# Same checks as surmount-deploy-host check_host_local (src/keys.rs).
if [ ! -d "$host_local" ]; then
  echo "host-local dir missing or not a directory: $host_local" >&2
  exit 1
fi
key_re='^[[:space:]]*(ssh-ed25519|ssh-rsa|ecdsa-sha2-nistp256|sk-ssh-ed25519@openssh\.com|sk-ecdsa-sha2-nistp256@openssh\.com)[[:space:]]+[A-Za-z0-9+/=]{40,}'
if [ ! -s "$host_local/authorized_keys" ] || ! grep -Eq "$key_re" "$host_local/authorized_keys"; then
  echo "lockout risk: no usable SSH authorized key in host-local ($host_local/authorized_keys). See docs/deploy-host-local.md" >&2
  exit 1
fi

umask 077
mkdir -p -- "$staging"
chmod 0700 -- "$staging"
# --delete-excluded also removes vendor/, .git, target and result* left
# by an older staging run. Owner and group are not preserved: the staged
# tree is root-owned.
rsync -a --no-owner --no-group --delete --delete-excluded \
  --exclude-from="$excludes" --exclude /host-local/ \
  "$checkout"/ "$staging"/
# rsync -a sets the top directory mode from the checkout. Restore 0700
# before host-local is copied in.
chmod 0700 -- "$staging"
rm -rf -- "$staging/host-local"
cp -a --no-preserve=ownership -- "$host_local" "$staging/host-local"

for p in vendor .git target crates/target; do
  if [ -e "$staging/$p" ] || [ -L "$staging/$p" ]; then
    echo "path: flake staging must not contain $p: $staging/$p" >&2
    exit 1
  fi
done
for p in "$staging"/result*; do
  if [ -e "$p" ] || [ -L "$p" ]; then
    echo "path: flake staging must not contain result*: $p" >&2
    exit 1
  fi
done
