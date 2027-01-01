# Git Bolt verifier

Independent Git Bolt verification service on each Surmount host. The
bin is `surmount-git-bolt-verifier`. The systemd unit, runtime user,
and `RuntimeDirectory` are `surmount-git-bolt`. T4 calls this socket
`/run/surmount-git-bolt/verify.sock` before accepting a Heartwood ref.
If the verifier is unavailable, T4 and this module fail closed: no
ref change and nothing is announced.

**Module:** [`modules/git-bolt.nix`](../modules/git-bolt.nix).
**Package pins:** [`nix/packages/git-bolt.nix`](../nix/packages/git-bolt.nix).
**Eval tests:** [`tests/git-bolt-module.nix`](../tests/git-bolt-module.nix).
**Crate:** `crates/surmount-git-bolt-verifier` (L3-verifier owns that
tree; this module does not edit it).
**Fork:** `SurmountSystems/git-bolt`.

Default off. Git flake eval stays disabled until L2-REG enrolls the
module and a private host-local overlay sets
`surmount.gitBolt.enable = true`.

Do not enroll a crate or bin named `surmount-git-bolt`. The unit and
user keep that name. The process is `surmount-git-bolt-verifier`.

---

## 1. Pins

| Crate | Version | Fork | Revision | Ref | Tag |
|---|---|---|---|---|---|
| git-bolt | 6.1.0+b3-0sw1zek7hkaekwrbybmd0cvm8nggrhe80b2zr7ydnhdmsw64njbh | https://github.com/SurmountSystems/git-bolt | `a0e48ca07e2f36365f30993f47318be90508fc1b` | none | `v6.1.0+b3-3enznhvxfgcv3zge9jq2406sm8p9wrs0bkar4pyzad6hxxywatzh` |

Product version v6.1.0. Annotated tag object
`b76a49838fa9c507eab2104b5e0753c5197225b7`. Forbidden base
`ccc7db559bfaa14c9f854a3fcf67cab2f95d270c` (`6.1.0+dev`). License MIT
OR Apache-2.0; keep both license texts.

Rust 1.101.0 wrapRustcWith. L2-REG enrolls
`pkgs.surmount-git-bolt-verifier` and `pkgs.surmount-git` from
`nix/packages/git-bolt.nix`. T5 does not edit `flake.nix`.

Horizon checkout: `/home/hunter/Projects/surmount/forks/git-bolt`.
Dest checkout: `/home/nixbuilder/forks/git-bolt`. Those paths are
build sources.

`pkgs.surmount-git` is pinned nixpkgs Git with
`lib.versionAtLeast git.version "2.54"`. Evaluation fails for Git
2.53 (`git_closure_at_least_2_54`). If the pinned Git is older, T5
source-builds Git 2.54+ in `nix/packages/git-bolt.nix` and T13
registers it. Heartwood, `radicle-httpd`, the verifier, and backup
checks use that same Git package. Upstream `tools/` is not invoked.

---

## 2. Machines

**horizon** is this laptop. It is not a Git Bolt host.

**surmount-1** (mail-vps) and **surmount-2** (dest) each run the
verifier when a private overlay sets `surmount.gitBolt.enable = true`.
Do not copy per-host secrets between horizon, surmount-1, and
surmount-2. Never put them in git or `/nix/store`.

---

## 3. Nix options

```nix
surmount.gitBolt = {
  enable = true;
  package = pkgs.surmount-git-bolt-verifier;
  git = pkgs.surmount-git;
  stateDir = "/var/lib/surmount-git-bolt";
  unavailablePolicy = "fail-closed";
};
```

`unavailablePolicy` is the enum `fail-closed` only. `skip` and `open`
fail evaluation. The module is independent of `surmount.enable`:
`surmount.gitBolt.enable` starts the units even when the rest of the
mail stack is off.

`verifySocket` and `readSocket` are read-only product paths.

---

## 4. Units, users, and paths

| Unit | User | Paths |
|---|---|---|
| `surmount-git-bolt.service` plus `surmount-git-bolt.socket` | `surmount-git-bolt` | verify socket `/run/surmount-git-bolt/verify.sock`, state `/var/lib/surmount-git-bolt` |
| `surmount-git-bolt-read.service` plus `surmount-git-bolt-read.socket` | `surmount-git-bolt` | read socket `/run/surmount-git-bolt/read.sock` |

`RuntimeDirectory` is `surmount-git-bolt` (`/run/surmount-git-bolt`).
Verify socket group `surmount-heartwood`, mode `0660`. Callers are
authenticated with `SO_PEERCRED`. Only `surmount-heartwood`, the
verifier, and root may submit verification requests.

T4 calls this socket. The Heartwood ref gate sends RID, ref name,
expected old OID, new OID, and a quarantine object location. Objects
stay in quarantine until verification succeeds. The verifier returns
a signed receipt. Heartwood checks the receipt and applies the ref
with compare-and-swap against the old OID.

Fail closed if the verifier is unavailable: socket path missing,
connect fails, incomplete JSON line, parse error, `ok` is false,
receipt fields do not match, signature check fails, or timeout. There
is no fallback to skip verification, SQLite, local JSON, plaintext
transport, or asynchronous commits.

The read socket is GET/HEAD only. POST, PUT, PATCH, and DELETE return
405. T12 may publish `read.sock` on its own Arti onion. T4 must not
use `read.sock` for the gate. The read API never triggers
verification, fetches, or writes.

Import mode is a separate operator command and is disabled on the
normal service.

Verified blobs and evidence go in Carbonado namespace `gitbolt`. Keep
Git OID, Git Bolt canonical commit digest, and Carbonado ciphertext
BLAKE3/Bao root distinct.

---

## 5. Operator commands

The package bin is `surmount-git-bolt-verifier`. Place Git 2.54+ on
PATH through `surmount.gitBolt.git`. Do not run `just deploy` from
this track.

Dest-eval (surmount-2, dest client 0). Dest copy
`/home/nixbuilder/surmount-server-dest-parallel/t5/`. Dest cargo
target is `CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t5`, never
`/dev/shm`. Use the dest file lock `/tmp/grok-oss-builder.lock`
around dest cargo or dest-eval. Horizon never runs cargo.

```
nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --impure --expr '
  let
    flake = builtins.getFlake "git+file:///home/nixbuilder/surmount-server-dest-parallel";
    pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
    inherit (flake.inputs.nixpkgs) lib;
  in builtins.concatStringsSep "\n"
    ((import /home/nixbuilder/surmount-server-dest-parallel/t5/tests/git-bolt-module.nix)
      { inherit pkgs lib; }).ok
'
```

Named dest-eval tokens: `git_closure_at_least_2_54`,
`bolt_verify_socket_path`, `bolt_fail_closed_if_verifier_unavailable`.
Crate tokens `bolt_strict_requires_complete_stamp`,
`bolt_tag_move_rejected`, `bolt_pin_mismatch_rejected`,
`bolt_receipt_persisted_both_hosts`, `bolt_read_api_is_read_only`,
`bolt_upstream_vectors`, `bolt_carbonado_blob_integrity` belong to
L3-verifier.

Zero Python at runtime. No handwritten C.

---

## 6. L2-REG leftover (do not edit these files from T5)

T13 enrolls this module. Until that enrollment:

1. `modules/default.nix` does not import `./git-bolt.nix`.
2. `nix/surmount-2-nixos-modules.nix` does not import `../modules/git-bolt.nix`.
3. `flake.nix` does not expose `pkgs.surmount-git-bolt-verifier` or `pkgs.surmount-git`.
4. `tests/dest-eval-contracts.nix` does not yet run `git_closure_at_least_2_54`.
5. Root `Cargo.toml` does not list `crates/surmount-git-bolt-verifier`.

Required import snippets (L2-REG only):

```nix
# modules/default.nix
./git-bolt.nix

# nix/surmount-2-nixos-modules.nix
../modules/git-bolt.nix

# flake.nix inputs
git-bolt = {
  url = "github:SurmountSystems/git-bolt/a0e48ca07e2f36365f30993f47318be90508fc1b";
  flake = false;
};

# flake.nix packages
surmount-git-bolt-verifier = pkgs.callPackage ./nix/packages/git-bolt.nix {
  inherit craneLib pkgsRust;
};
```

```
# Cargo.toml [workspace.members]
"crates/surmount-git-bolt-verifier",
```

Agents must not run `just deploy`. Live hosts stay untouched.
A green dest-eval is not a successful deploy.
