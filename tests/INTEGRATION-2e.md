# L2-2E dest-eval: ha-service-backends

Standalone dest-eval for `tests/ha-service-backends.nix`. L2-REG enrolls this
file. Do not wait on `flake.nix` or `tests/module-eval.nix` in this track.
Those files are not in the L2-2E write set.

## Named tokens

1. `backends_blue_green_units_exist`
2. `backends_inactive_slot_receives_no_ingress`
3. `web_legacy_unit_disabled_when_ha_enabled`
4. `backends_ha_enable_without_packages_fails_eval`
5. `backends_host_surmount_1_eval`
6. `backends_host_surmount_2_eval`

Product under test: `modules/ha-service-backends.nix` and `modules/web.nix`.
This dest-eval also imports `modules/ha-ingress.nix` (read-only) so both
hosts eval with public 80/443 owned by the ingress router.

Spec unit names: `surmount-management-admin-blue.service` and
`surmount-management-admin-green.service` (catalog index 12). Blue binds
`127.31.12.1:10080`. Green binds `127.32.12.1:10080`. The bind is
`SURMOUNT_LISTEN` on the process Environment. There is no systemd socket
unit ListenStream on that same address. Inactive (green) still listens on
`127.32.12.1:10080` in process so readiness can hit it, is not in nginx
`proxyPass`, has no public listen on 80/443, and has no ingress
accepted-path. When `surmount.ha.enable` is true, the legacy nginx unit
from `modules/web.nix` is disabled. When HA is enabled and an enabled
catalog service lacks `bluePackage` or `greenPackage`, eval fails. The
assertion names the service key and says HA enable requires both slot
packages (no coreutils true placeholder). ExecStart is `lib.getExe` of
the slot package. Dummy dest-eval packages may `exec true` inside the
script; the unit ExecStart path is the dummy bin, not coreutils `true`.

Mail TCP slots set `SURMOUNT_LISTEN` from `primaryTcpBind` (mapped ports).
Splora slots set `SURMOUNT_LISTEN` to `/run/surmount-slots/<name>-<color>.sock`.
management-admin keeps `SURMOUNT_LISTEN_MODE=http` and
`SURMOUNT_LOCAL_CLEARTEXT_LISTEN`.

## Dest host and copy

Host: surmount-2.
Copy: `/home/nixbuilder/surmount-server-dest-parallel/2e/`
Never `/dev/shm`. Never `/home/nixbuilder/surmount-server`.

SSH:

```
ssh -o BatchMode=yes -o IdentitiesOnly=yes -i /home/hunter/.ssh/surmount-nixbuilder nixbuilder@surmount-2
```

Rsync horizon tree to that dest path. Exclude `target/`, `vendor/`, `result`.
No `--delete` of the dest-parallel root.

On dest copy only, `git add -N tests/ha-service-backends.nix` so
`git+file:` getFlake can see the untracked dest-eval.

## Dest command (file lock)

File lock: exclusive lock on `/tmp/grok-oss-builder.lock` around dest-eval.
Dest client flags only. `nice -n 19`. Dest daemon jobs are 80. Dest client
is 0.

```
cd /home/nixbuilder/surmount-server-dest-parallel/2e
flock /tmp/grok-oss-builder.lock nice -n 19 nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/ha-service-backends.nix
```

(`flock` here is the file lock command.)

Do not eval `tests/dest-eval-contracts.nix` from this track.

## Green stdout

Six lines, exit 0:

```
backends_blue_green_units_exist
backends_inactive_slot_receives_no_ingress
web_legacy_unit_disabled_when_ha_enabled
backends_ha_enable_without_packages_fails_eval
backends_host_surmount_1_eval
backends_host_surmount_2_eval
```

## Red

A named `throw` whose message starts with one of the six tokens. Missing
file, compiler error, or unavailable remote builder is not a valid red.

## L2-REG enrollment

Add `tests/ha-service-backends.nix` as a required `toToken` load in
`tests/dest-eval-contracts.nix`. Do not optionalToken-swallow. The six
names above are the dest dest-eval tokens. `tests/dest-eval-contracts.nix`
comment rows that still list only the first three tokens are leftover
outside this write set.
