# T3 Heartwood module integration (this repo)

This file is the T3 registration source for L2-REG for the Surmount
server tree. It does not enroll itself. T13 copies these lines into
`flake.nix`, `modules/default.nix`, and `nix/surmount-2-nixos-modules.nix`.

T3 this-repo files (this land):

1. `modules/heartwood.nix`
2. `nix/packages/heartwood.nix`
3. `tests/heartwood-module.nix`
4. `docs/HEARTWOOD.md`
5. `INTEGRATION.md` (this file)

Heartwood fork (not this land; T3 fork track):

- GitHub: `https://github.com/SurmountSystems/heartwood`
- Revision: `41f44db0fa45ca9971a649fa7c99ed15a4794e51`
- Horizon: `/home/hunter/Projects/surmount/forks/heartwood`
- Dest: `/home/nixbuilder/forks/heartwood`
- Transport: mutual TLS 1.3, ALPN `SURMOUNT-RAD/2`, reject version 1,
  plaintext, and downgrade. That code lives in the fork
  (`crates/radicle-node`, `crates/radicle-protocol`,
  `crates/radicle-crypto`). This module consumes the package. It does
  not patch the fork.

`crates/surmount-heartwood-ops` is a T3 crate in this repo. This land
does not edit it. Place the per-host key with
`surmount-heartwood-ops init-key`. Per-host Radicle keys are never
copied.

## Module consumes the Heartwood package

`surmount.heartwood.package` defaults to `pkgs.surmount-heartwood`
(stand-in until L2-REG enrolls `nix/packages/heartwood.nix`). The
unit ExecStart is `${package}/bin/radicle-node --config
/etc/surmount-heartwood/config.json --listen 127.0.0.1:8776`. Git on
PATH is `surmount.heartwood.git` (`pkgs.surmount-git` after T5 /
L2-REG).

`allowPrivateRepos` default is false. That is required. Fail closed
when false.

## Transport contract (fork), seed contract (this module)

mTLS 1.3 with ALPN `SURMOUNT-RAD/2` is the fork's peer protocol. This
module records that in generated config (`transport.tls`,
`transport.alpn`) and in `docs/HEARTWOOD.md`. It does not implement
rustls.

## T4 storage is not done

T4 owns Heartwood PostgreSQL metadata, the Git Bolt ref gate,
Carbonado Git archive, radicle-httpd, and search. The agreed
constructor is `radicle::surmount_store::open_from_profile()`. T3
`profile.rs` will call that constructor when T4 lands it. This land
does not claim T4 storage is done. Do not treat SQLite node.db as
gone. Do not treat Carbonado restore as shipped.

## Dest paths and file lock

Dest worktree: `/home/nixbuilder/surmount-server-dest-parallel/t3/`
Dest cargo target: `CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t3`
Never `/dev/shm`. Horizon never runs cargo. Dest cargo uses the dest
file lock. Do not start a second dest cargo on this tree without that
file lock. Agents must not run `just deploy`. Live hosts stay
untouched.

## L2-REG leftover (exact imports)

T3 must not edit these files. T13 adds:

1. In `modules/default.nix` `imports`: `./heartwood.nix`
2. In `nix/surmount-2-nixos-modules.nix`: `../modules/heartwood.nix`
3. In `flake.nix` / overlay: `pkgs.surmount-heartwood` from
   `nix/packages/heartwood.nix` (rev
   `41f44db0fa45ca9971a649fa7c99ed15a4794e51`, wrapRustcWith 1.101.0,
   feature `tor`)
4. In `tests/dest-eval-contracts.nix`: import
   `tests/heartwood-module.nix` and require named token
   `heartwood_control_socket_local_only`

Named dest-eval (dest client 0):

```
nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --impure --expr '
  let
    flake = builtins.getFlake "git+file:///home/nixbuilder/surmount-server-dest-parallel";
    pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
    inherit (flake.inputs.nixpkgs) lib;
  in builtins.concatStringsSep "\n"
    ((import /home/nixbuilder/surmount-server-dest-parallel/t3/tests/heartwood-module.nix)
      { inherit pkgs lib; }).ok
'
```
