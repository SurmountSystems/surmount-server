# Heartwood seed

Independent Radicle seed on each Surmount host. Peer transport is mutual
TLS 1.3 with ALPN `SURMOUNT-RAD/2`. SOCKS is Arti on loopback. The
control socket stays local.

**Module:** [`modules/heartwood.nix`](../modules/heartwood.nix).
**Package pins:** [`nix/packages/heartwood.nix`](../nix/packages/heartwood.nix).
**Eval tests:** [`tests/heartwood-module.nix`](../tests/heartwood-module.nix).
**Ops crate:** `crates/surmount-heartwood-ops` (this module does not edit it).
**Fork:** `SurmountSystems/heartwood` (T3 owns transport; T4 owns storage).

Default off. Git flake eval stays disabled until L2-REG enrolls the
module and a private host-local overlay sets
`surmount.heartwood.enable = true` after that host has generated its
own Radicle key.

T4 storage is not done. The agreed constructor is
`radicle::surmount_store::open_from_profile()`. T4 lands that
constructor. This seed still uses the Heartwood package pin.

---

## 1. Pins

| Crate | Version | Fork | Revision | Ref | Tag |
|---|---|---|---|---|---|
| heartwood | 1.11.0+surmount | https://github.com/SurmountSystems/heartwood | `41f44db0fa45ca9971a649fa7c99ed15a4794e51` | none | none (1.11.0 tag `1435ed3eec72417d918ddfd92bd9ab01ee4d4623` is a reference only) |

Rust 1.101.0 wrapRustcWith. Build with the upstream `tor` feature.
L2-REG enrolls `pkgs.surmount-heartwood` from
`nix/packages/heartwood.nix`. T3 does not edit `flake.nix`.

Horizon checkout: `/home/hunter/Projects/surmount/forks/heartwood`.
Dest checkout: `/home/nixbuilder/forks/heartwood`. Those paths are
build sources. They are not a claim that T4 PostgreSQL metadata or
Carbonado Git archive is done.

---

## 2. Machines and keys

**horizon** is this laptop. It is not a Heartwood seed. It never holds
surmount-1 or surmount-2 Radicle private keys.

**surmount-1** (mail-vps) and **surmount-2** (dest) each generate their
own Radicle identity on that machine:

```
surmount-heartwood-ops init-key --path /var/lib/surmount-heartwood/keys/radicle
```

Mode is 0600. User and group are `surmount-heartwood`. No systemd
oneshot writes the key. Do not copy that file between hosts. Do not
put it in git or `/nix/store`. Two distinct Node IDs mean each seed
signs its own refs. Register public Node IDs as delegates or allowed
peers per repository identity policy.

`RAD_HOME` is `/var/lib/surmount-heartwood`. Home mode is 0700.

---

## 3. Nix options

```nix
surmount.heartwood = {
  enable = true;
  package = pkgs.surmount-heartwood;
  home = "/var/lib/surmount-heartwood";
  listenAddress = "127.0.0.1";
  peerPort = 8776;
  socksProxy = "127.0.0.1:9150";
  defaultSeedingPolicy = "block";
  allowPrivateRepos = false; # DEFAULT FALSE, required
  peers = [ ];
  git = pkgs.surmount-git;
};
```

`allowPrivateRepos` defaults to false. That is required. T13 may set
it true only when the Heartwood package carries the passing
transport-test marker. The daemon still refuses private seeding unless
it is built with the secure protocol.

The module is independent of `surmount.enable`:
`surmount.heartwood.enable` starts the units even when the rest of the
mail stack is off.

---

## 4. config.json

The module renders `/etc/surmount-heartwood/config.json` from Nix
(camelCase, matching `crates/radicle/src/node/config.rs`):

- `listen = [ "127.0.0.1:8776" ]`
- `proxy = "127.0.0.1:9150"`
- `onion = { mode = "proxy"; address = "127.0.0.1:9150"; }` (`AddressConfig::Proxy`)
- `seedingPolicy.default = "block"`
- `peers.type = "static"`
- `connect` from `surmount.heartwood.peers` (Node ID plus onion, public data only)
- `allowPrivateRepos = false`
- `directOutboundFallback = false`

systemd `IPAddressAllow` is loopback only. `IPAddressDeny` is `any`.
`RestrictAddressFamilies` is `AF_UNIX`, `AF_INET`, `AF_INET6`. Direct
outbound fallback is off.

---

## 5. Units, users, and paths

| Unit | User | Paths |
|---|---|---|
| `surmount-heartwood.service` | `surmount-heartwood` | `RAD_HOME=/var/lib/surmount-heartwood` (0700), listen `127.0.0.1:8776` |
| `surmount-heartwood-control.socket` | `surmount-heartwood` | `/var/lib/surmount-heartwood/node/control.sock` mode `0600` |

Named eval contract `heartwood_control_socket_local_only`: evaluation
rejects any onion mapping to `control.sock` or to the Heartwood home
tree. Socket mode is 0600. T12 publishes virtual port **8776** to
`127.0.0.1:8776`. Web onion is a separate Arti daemon and keystore
publishing port 80 to `/run/surmount-radicle-httpd/http.sock` (T4 /
T12). This module does not map an onion onto `control.sock`.

`radicle-httpd` is T4. Do not grant that user `keys/` or `node/`.

---

## 6. Transport (T3 fork, not this module)

Radicle's [September 23, 2026
disclosure](https://radicle.dev/2026/09/23/disclosure-of-vulnerability-in-network-protocol.html)
describes unencrypted, unauthenticated node traffic. Tor does not
prevent impersonation. The Surmount fork replaces that transport with
mutual TLS 1.3 (rustls), ALPN `SURMOUNT-RAD/2`, client authentication
on every connection, and no version-1 or plaintext downgrade. Crate
tests for that transport live in the fork. This module only deploys
the seed and refuses to publish `control.sock`.

---

## 7. L2-REG leftover (do not edit these files from T3)

T13 enrolls this module. Until that enrollment:

1. `modules/default.nix` does not import `./heartwood.nix`.
2. `nix/surmount-2-nixos-modules.nix` does not import `../modules/heartwood.nix`.
3. `flake.nix` does not expose `pkgs.surmount-heartwood`.
4. `tests/dest-eval-contracts.nix` does not yet run
   `heartwood_control_socket_local_only`.

Eval this file on dest (surmount-2, dest client 0) from
`/home/nixbuilder/surmount-server-dest-parallel/t3/`. Dest cargo
target is `CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t3`, never
`/dev/shm`. Use the dest file lock around dest cargo. Horizon never
runs cargo. Agents must not run `just deploy`. Live hosts stay
untouched. Never copy per-host Radicle keys.

The dest-eval names this check `heartwood_control_socket_local_only`.
Zero Python at runtime. No handwritten C.
