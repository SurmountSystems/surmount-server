# Test and deploy procedure (mail host)

This is the full procedure for this repository. Do not treat a chat
summary as a substitute. Commands below are complete. The **agent**
runs every command in sections 2, 3, and 4 from the laptop clone,
including the deploy dry-run. The **operator** does not run eval,
`just check-remote`, or the dry-run in order to discover failures.
Those failures belong on the agent. The operator runs the real switch
in section 5 after the agent has already reported those gates green,
and keeps Eternal Terminal open so activation cannot strand the box.

**Last updated:** 2026-12-24 (dest `/nix` auto-sync inside
`surmount-deploy-host`; dry-run and deploy share `dest-nix-hdd-cutover
sync-onto --mount /mnt/nix-provision`). Prior 2026-12-22 (dest daemon 80 jobs, dest client
`--option builders '' --option max-jobs 0 --option cores 0`, dest
scram floor 32 GiB, dest-eval is one dest command
`.#checks.x86_64-linux.dest-eval-contracts`, dest Nix clients may
overlap, mail-vps stays 32 jobs and floor 16; bus-relay `init-key` on the host that
holds the file; [bus-relay.md](bus-relay.md). cargo-llvm-cov on
surmount-2 keeps
`doCheck = true` and skips only issue520 and real1). Prior 2026-12-20 (bus-relay on surmount-2: host-local
overlay sets `busRelay.enable = true`; git flake eval stays false;
dry-run key preflight fail-closed; [bus-relay.md](bus-relay.md)).
Prior 2026-12-15 (bus-relay rotate-key is `nix run
.#surmount-bus-relay -- rotate-key`; [bus-relay.md](bus-relay.md)).
Prior 2026-12-13 (host channel nixos-unstable a349d4b3;
`just deploy` and `just deploy-dry-run` share the four-step pipeline;
laptop `nix run .#deploy` is the old miss). Prior 2026-10-23 (this flake
does not take grok-oss or tau inputs). Prior 2026-10-12. Update, audit,
test, and switch is the command block below. `just publish` publishes
static sites. `just deploy` and `just deploy-dry-run` are `nix run
--builders '' .#<recipe>` onto `surmount-deploy-host`. They share one
pipeline. The last-step difference is deploy-rs `--dry-activate` versus
a real switch. `just deploy-host` stays surmount-deploy-host. A green
dry-run is not a successful deploy.

Companions: [OPS.md](OPS.md), [deploy-host-local.md](deploy-host-local.md),
[SECRETS.md](SECRETS.md), [hygiene.md](hygiene.md), [../AGENTS.md](../AGENTS.md),
[bus-relay.md](bus-relay.md).

---

## Update, audit, test, and switch

From the repo root, in this order. One vendor Nix client at a time.
Dest Nix clients may overlap. Dest is not this vendor serialization.
`just deploy` stays the operator's real switch. Agents must not run
`just deploy`. Agents run `just deploy-dry-run`.

```bash
nix run .#update-flakes
nix run .#update-software
just audit-remote
just check-remote
just check-heavy
just deploy-dry-run
just btop
just deploy
```

`just vendor` is not part of that switch. From the repo root it
writes locked flake inputs and fixed-output sources as ordinary
directories under `./vendor` on the disk that holds that checkout.
On horizon that is the laptop checkout. On surmount-1 the checkout
for this dump is `/mnt/hdd/projects/server`, so the trees land on
`/mnt/hdd`. Do not commit `vendor/`.

When testing, transfer only source from horizon to surmount-1. Do not
upload `vendor/`, `target/`, the cargo registry, or a Nix store from
horizon. Vendor and fetch dependencies on surmount-1, in the vendor tree
`/mnt/hdd/projects/server`. The cargo lock write
inside `nix run .#update-software` is the lock step. Builds, audits,
and tests run on surmount-1.
`just check-remote` and `nix build` on horizon are the laptop Nix client. That client copies the closure back and uses horizon's network. Do not run them for this mail-host check. SSH to surmount-1 and run the build there. The SSH channel carries the log, not the store. Dependencies are fetched by surmount-1 onto `/mnt/hdd`.

`nix run .#update-flakes` walks every `flake.nix`. A branch input
keeps its URL. `nixpkgs` stays `nixos-unstable`. `advisory-db` and
`surmount-site` stay branch URLs. Their locks move when the command
runs `nix flake lock --update-input`. A commit pin is a `github:` URL
whose last path segment is a 40-hex commit. The command leaves that
URL and does not run `--update-input` for it, so nixpkgs-rust stays
on rustc 1.100.1 at
`90fcc98f209dfeaaa598e945beb07f767fb5a383` for non-compiler attrs
(arti, cargo-auditable) instead of floating onto
a default-branch rev whose rustc.version is 1.99.1. Living crate
compilers are official dist rustc 1.101.0 wrapRustcWith. Do not say
nixpkgs-rust rustc is 1.101.0. Commit pins here
include `nixpkgs-rust`, `crane`, `sops-nix`, `nixfmt-rs`, `splora`,
`deploy-rs`, and `determinate-nix`. This flake does not take grok-oss
or tau inputs.

`nix run .#update-software` updates the hand pins under `nix/packages`,
then runs cargo update, then the hermetic cargo-audit check, in that
same pass. Cargo update reads the crates.io index. The menhera
cooldown index was removed on 2026-12-10 (operator); an evidence-based
vendoring and malware-scanning process will replace it later.
`update-software` takes no arguments and refuses any it is given.
`just audit` and `just audit-remote` run the same RustSec check.
`just audit-remote` forces the mail-host builder. Do not update and
skip the audit. Do not audit a lock that was not just updated, unless
a significant amount of time has passed. A few days is not that gap.
The check sets `[yanked] enabled = false` because the Nix sandbox
has no crates.io index. Since menhera was removed (2026-12-10), nothing
refuses a yanked crate during cargo update.
Nix does not warn that the git tree is dirty on these builds. The lock
files are supposed to be uncommitted at this step.

`just check-remote` is the test gate. Fmt runs before clippy. Cargo
fmt and nixfmt both finish before any clippy derivation starts. Then
crate tests, cargo-deny, cargo-audit, and the module, deploy-secrets,
Arti, and Splora contracts. `just check-heavy` is the mail VM test. It
is not inside `just check-remote`.

Open `just btop` and leave it up. Run `just deploy` from another
terminal. Do not start the switch from the btop shell. `just publish`
is only the static sites. It is not this sequence.

---

## Why the operator still types the real switch

The agent can and must run the entire procedure **up to and including**
`just deploy-dry-run`. Named eval, `just check-remote` (fmt and
nixfmt, then clippy), and the dry-run build are how errors show up. Dumping those
commands on the operator is a broken leftover. Standing law:
[../AGENTS.md](../AGENTS.md) *Deploy dry-run is agent work* and *Prove
the operator gate*. The explicit equivalent of the dry-run is
`just deploy-host -- --dry-run` with the target and host-local flags.
`just deploy-host` has no default target.

The operator still runs the **real** `just deploy` (no `--dry-run`)
because:

1. Agents are forbidden from the real switch unless the operator
   overrides that standing rule in writing. Dry-run is required agent
   work. The switch is not.
2. `nixos-rebuild switch` is the live generation: it stops and starts
   `surmount-management-ui`, `surmount-scram`, and related units. A
   failed or hung switch is a live mail-host event, not a CI log.
3. Activation can drop the SSH session that started the switch
   (`reloading user units for root`). The operator already sits in
   Eternal Terminal for that. The agent does not own that TTY.
4. The switch applies private host-local (hardware, keys, Splora
   instance enable, MTA-STS mode). The agent must not treat that as a
   laptop cargo proof.

Secrets custody (cookie files, Namecheap if the agent cannot see env
mode 0600, GPG sign) stays operator-owned for the same prove-the-gate
reason. Eval, remote CI, and dry-run are not secrets custody.

---

## 0. Who does what

| Who | Does | Does not |
|-----|------|----------|
| Agent | **All of sections 2, 3, and 4**, including every named `nix eval` and `just check-remote` and `just deploy-dry-run`. Report pass or fail with the store path or the named error. GitHub issues on plan Approve and on bug reports (screenshots attached). GitHub pull request after the operator has signed and pushed a git-flow feature branch. Laptop Let's Encrypt `--issue` when this laptop already has the Namecheap env files (do not print the env). | Laptop `cargo`, `rustc`, `BUILD_LOCAL=true`. Real `just deploy`, and real `just deploy-host` without `--dry-run`, unless the operator overrides. `just deploy` is `nix run --builders '' .#deploy` onto surmount-deploy-host (four-step pipeline). Laptop `nix run .#deploy` is the old miss. `just deploy-host` without `--dry-run` runs surmount-deploy-host and activates the host. Those are different programs. Both are real switches. Agents must not run either. `just deploy-dry-run` and `just deploy-host -- --dry-run` stay the dry-run. `git commit`, GPG sign, `git push`. Reboot. Invent secrets, cookie bytes, or JSON-RPC addresses. Asking the operator to run eval or `check-remote` so the operator can see the error. |
| Operator | Eternal Terminal window before a switch. Real `just deploy` (no `--dry-run`) after the agent reports dry-run green. GPG-signed commit and `git push` on a git-flow `feature/` or `bugfix/` branch. Place cookie files and other Domain B secrets the agent cannot create. | Run section 2, 3, or 4 in order to discover CI or eval failures. Leave the only SSH session as the one that started `nixos-rebuild switch`. |

Laptop = this session host. It is not the remote builder.

surmount-1 = mail guest and the allowed remote Nix builder (ssh-ng as
`nixbuilder`). Mail and builder share that guest. Do not nice mail.
Do not publish guest RAM, disk, SKU, or IP in git or chat.

Private overlay on the laptop (never git):

```text
/home/hunter/.local/share/surmount/host-local
```

After a successful switch, the guest copy is `/root/surmount-server/host-local/`.

---

## 1. Open Eternal Terminal first (operator, before the real switch only)

The agent does not need Eternal Terminal to run eval, `just check-remote`,
or the dry-run. Those use the laptop Nix client and ssh-ng as
`nixbuilder`, or a non-interactive deploy dry-run.

Activation can drop the SSH that started the **real** switch. Before
section 5, not before section 2, open one laptop window from the home
justfile (`~/justfile` wrapping this clone) or from this clone:

```bash
just btop
```

That window is enough. It opens remote btop on Eternal Terminal. When
btop exits, including Ctrl-C in btop or quit with q, that same
connection stays up and drops to a shell on the mail host. That shell
is the emergency terminal. You do not need a second idle `just et`
tunnel.

Do not start `nixos-rebuild` or `just deploy` from that shell. The
laptop still starts the switch. `just et` can stay as a shell-only
client when you want a shell and no btop. It is not a second tunnel
you must keep open.

On the guest, for a switch that must survive a dead laptop tunnel:

```bash
tmux new -s switch
```

Run the later switch command inside that tmux session only if you are
already on the guest.

Confirm the builder answers before quality work:

```bash
ssh -o BatchMode=yes -o ConnectTimeout=8 nixbuilder@surmount-1 'echo nixbuilder_ok; hostname'
```

Expected: `nixbuilder_ok` and hostname `surmount-1`.

Do not start a second `just check-remote` while one is live. Do not start
Lake from an agent.

---

## Dest-eval gate (one dest command)

The dest-eval gate is one dest command. Dest client is
`--option builders '' --option max-jobs 0 --option cores 0`. Dest
daemon jobs are 80. mail-vps stays 32 jobs. Dest scram floor is 32
GiB. mail-vps floor stays 16. Dest extra-system-features lists
`gccarch-x86-64-v3` and `gccarch-x86-64-v4`. Dest Nix clients may
overlap.

```bash
nix --option builders '' --option max-jobs 0 --option cores 0 build .#checks.x86_64-linux.dest-eval-contracts
```

The justfile recipe is L2-A. Do not dest-eval `module-eval-contract`
separately. Do not tell agents to run eight sequential
`nix eval --raw --file`. Horizon named evals in the next section stay
horizon.

Dest dest-eval token `deploy-rs-temp-path-ok` asserts `tempPath` is
`/run/deploy-rs`. Cargo pipeline argv includes `--temp-path /run/deploy-rs`,
runs `mkdir -p -- /run/deploy-rs` before deploy-rs, and inspects
profile-root `deploy-rs-activate`.

---

## 2. Named flake eval (agent; no rustc on this laptop)

These are Nix eval contracts. They do not compile the mail UI with
laptop rustc. The **agent** runs all four from the repo root and
reports the store path or the error. The operator does not run them to
find out they failed.

Use this laptop's flake system (`x86_64-linux` on this machine). If
`nix eval --impure --raw --expr 'builtins.currentSystem'` prints
something else, the agent substitutes that string for `x86_64-linux` in
every command in this section.

### 2.1 Module and host-contract eval

```bash
nix eval --raw '.#checks.x86_64-linux.module-eval-contract'
```

Success prints a store path whose name ends in `-module-eval-contract`.
Failure is a Nix assert or a `writeText` error. Fix the named contract
in `tests/module-eval.nix`. Do not skip it.

### 2.2 Deploy-secrets path charset

```bash
nix eval --raw '.#checks.x86_64-linux.deploy-secrets-contract'
```

Success prints a store path ending in `-deploy-secrets-contract`.

### 2.3 Arti module path shape

```bash
nix eval --raw '.#checks.x86_64-linux.arti-module-contract'
```

Success prints a store path ending in `-arti-module-contract`.

### 2.4 Splora package pass-through (no RocksDB build)

```bash
nix eval --raw '.#checks.x86_64-linux.splora-package-contract'
```

Success prints a store path ending in `-splora-package-contract`.
This does not build `pkgs.splora` or `splora-deps`. It only checks the
flake-input package attrs and Menhera cargo config on the input tree.

Run 2.4 every time `flake.lock` input `splora` moved. Run 2.1 through
2.3 every time modules, management-ui Nix env, or tests/module-eval.nix
changed. When in doubt, run all four.

Do not use `BUILD_LOCAL=true` on these commands.

---

## 3. Remote quality bar (`just check-remote`) (agent)

This is the CI aggregate this repo actually gates on. It is not grok-oss
`just test-remote`. This repo has no `just test-remote` recipe. The
**agent** runs it. A clippy or nixfmt failure is an agent fix, not an
operator homework list.

From the repo root, one live run at a time:

```bash
just check-remote
```

What that does:

- Refuses `BUILD_LOCAL` (exit 2). That would rustc on the laptop.
- Prints that it is building `.#checks.<system>.ci` with `--option max-jobs 0`.
- Flake eval can sit for several minutes with no rustc. That is expected.
- Then Nix builds on nixbuilder (ssh-ng). `-L` streams remote logs.
- On success it prints `just check-remote: ok` and a store path for
  `surmount-ci`.

The aggregate `checks.<system>.ci` constituents are:

- `management-ui-fmt` and `nix-fmt-check` first
- `management-ui-clippy`, `e2e-clippy`, and each landed wave1 `*-clippy` (`-D warnings`) only after those two pass
- `packages.management-ui` (the UI binary)
- `management-ui-test`
- `e2e-pure-test`
- `rustcFloor.destTests` (A1 1.99.1 listings fail store-path identity)
- `rustc-floor-identity` and `rustc-floor-identity-a1` (horizon dest-eval of store-path identity; a1 must throw)
- `rustc-floor-mail-vps` (the mail-vps nixosConfiguration toplevel, deployed to host surmount-1, via `pkgs.closureInfo` store-paths against pinned official dist rustc/cargo/rustc-wrapper 1.101.0 wrapRustcWith; the ELF is the builder)
- `module-eval-contract`
- `mail-host-ripgrep`
- `crane-cargo-cli-execute`
- `deploy-secrets-contract`
- `just-recipe-bodies-contract`
- `arti-module-contract`
- `arti-onion-package-contract`
- `public-site-package-contract`
- `splora-package-contract`
- `cargo-deny-bans`
- `cargo-audit`
- each landed wave1 package and that crate's test

Not in `ci` (do not treat these as the quality bar):

- `just e2e-host` (needs `SURMOUNT_E2E_HOST=1` and `SURMOUNT_E2E_BASE_URL`)
- mail-vm / Stalwart FOD
- starting Splora indexers
- the real `nixos-rebuild switch`

If `just check-remote` fails, the log names a derivation (`nixfmt
failed: PATH`, clippy file:line, a failed test). Fix that contract. Do
not `#[allow]` to shrink the list. Do not fit tests to code. Re-run
`just check-remote` until it prints `ok` and a `surmount-ci` store path.

Optional same remote path for audit only:

```bash
just audit-remote
```

Laptop `just check` / `just ci` without `check-remote` would rustc here.
Do not use those as the mail-host quality bar.

---

## 4. Deploy dry-run (agent; required before any real switch)

The **agent** runs this. Agents must have already run section 2 and
section 3, then this dry-run, before asking the operator to switch.
The dry-run does not switch. A dry-run failure (bad host-local, missing
keys, rsync refuse, or a failed `nixos-rebuild build`) is an agent
problem until it is green.

From the repo root:

```bash
just deploy-dry-run
```

That places `--dry-run` before `--target root@surmount-1` and
`--host-local /home/hunter/.local/share/surmount/host-local`. Extra
arguments append after those flags. Do not pass `--install-secrets`
unless that deploy should copy secrets.

Explicit equivalent (`just deploy-host` has no default target):

```bash
just deploy-host -- --dry-run --target root@surmount-1 --host-local /home/hunter/.local/share/surmount/host-local
```

Equivalent without just:

```bash
nix run .#surmount-deploy-host -- --dry-run --target root@surmount-1 --host-local /home/hunter/.local/share/surmount/host-local
```

The extra `--` after `just deploy-host` stops just from eating flags.
`just deploy-dry-run` already includes those flags.

What the dry-run does (it must not switch the guest):

- rsync of the public tree to `root@surmount-1:/root/surmount-server/`
  (excludes `.git/`, `host-local/`, the workspace `target/` cargo cache,
  `crates/target/`, secrets patterns)
- rsync of private host-local to
  `root@surmount-1:/root/surmount-server/host-local/`
- on the guest, bootstraps `gccarch-x86-64-v3` when the daemon's
  system-features omit it, the same way `just deploy` does, then runs
  `nixos-rebuild build --flake path:/root/surmount-server#mail-vps`
  with `--option max-jobs 32 --option cores 32`
- does not run `nixos-rebuild switch`
- does not change `/nix/var/nix/profiles/system`
- does not run post-switch smoke
- does not install secrets (that plan stays print-only)

Success is a finished build and exit 0. The running generation was not
switched. A later `just deploy` of the same tree reuses the store paths
this build produced.

Host-local never comes from public git. The flake on the guest is
`path:` so untracked host-local is visible to Nix.

`just deploy` and `just deploy-dry-run` (vendor `--store` `run
.#deploy-rs-switch`, `nix/deploy-app.nix`) follow the same rule. Before
each deploy-rs exec, `nix/deploy-rs-stage-path-flake.sh` rebuilds the
root-owned 0700 staging directory `/root/surmount-path-flake`: rsync
`--delete --delete-excluded` of the vendor checkout with the shared
exclude list `nix/path-flake-rsync-excludes.txt` (no `vendor/`, `.git`,
`target` or `result*`), then `cp -a` of host-local from
`SURMOUNT_HOST_LOCAL_DIR` (default `/root/surmount-server/host-local`).
The vendor checkout's own `host-local/` is never read. The script fails
if that host-local directory is missing or `authorized_keys` has no
usable key. deploy-rs then evaluates
`path:/root/surmount-path-flake#mail-vps` with `--checksigs`. A
`git+file:` flake of the vendor checkout drops gitignored host-local,
and a `path:` flake of the vendor checkout copies `vendor/nix-store`
into the Nix store.

Opt-in secrets install before rebuild (default off):

```bash
just deploy-host -- --dry-run --target root@surmount-1 \
  --host-local /home/hunter/.local/share/surmount/host-local \
  --install-secrets --secrets-staging /path/to/private-staging \
  --secrets-host-id YOUR_LOGICAL_HOST \
  --secrets-require-kind tls-cert --secrets-require-kind tls-key
```

On a dry-run, `--install-secrets` only prints the install plan and does
not copy secrets. A real deploy with that flag does copy them. Schema:
[SECRETS.md](SECRETS.md).

### 4.1 Bus-relay key preflight on surmount-2

This subsection is not agent work. Agents do not run `just
deploy-dry-run surmount-2`. That recipe is operator residual. The
mail-host dry-run in section 4 stays agent work.

Living doc: [bus-relay.md](bus-relay.md). Git flake eval of
`nixosConfigurations.surmount-2` has `surmount.busRelay.enable ==
false`. The option exists after Wire-2 imports the module list. The
private overlay on horizon sets `busRelay.enable = true` for
surmount-2. That overlay is not in git.
That overlay keeps
`users.users.nixbuilder.openssh.authorizedKeys.keyFiles = [ ./nixbuilder.pub ];`.

The Server route is `sessionTitle`-only. The Grok OSS slot is
`sessionTitle`-only. Do not invent a URL for the Grok OSS slot. Do
not set `sessionId` on that Grok OSS route. When Surmount supplies
the webhook URL, the private overlay comment is
`{ sessionTitle = "Grok OSS"; url = "https://..."; }` only.

`just deploy-dry-run surmount-2` runs `bus_relay_key_preflight` in
the same class as the bootloader and unit preflights. If the rooted
toplevel has no `surmount-bus-relay.service`, that preflight prints
a skip line and exits 0. If the unit is present, the preflight fails
closed when the key file is missing, the owner is not root, or the
mode is not `0400` (the named tests include mode `0644`). The
required live mode is `0400` (`root:root`). Dry-run does not run
activation or `ExecStartPre`.

`services.surmount-bus-relay` is enabled when
`config.surmount.busRelay.enable` is true (`enabled = relay.enable`).
The relay can enable with `surmount.enable = false`.

### 4.2 cargo-llvm-cov check overlay on surmount-2

cargo-llvm-cov stays on surmount-2 with official dist rustc 1.101.0
wrapRustcWith, `doCheck = true`, and checkFlags skip only issue520 and
real1 because those two tests are upstream fixtures (issue520 looks for
a Cargo v2 `run/` unit that is not there; real1 golden JSON races under
parallel cargo test). Overlay `nix/cargo-llvm-cov-check-overlay.nix`
does not bind dest overlay `final.llvmPackages_23.llvm` 23.1.6. That
dest overlay llvm-tblgen configure needs Python3, which is forbidden on
dest and the mail host. The overlay imports `nix/mail-host-rust.nix`
(nixpkgs-rust `90fcc98f`) and binds that `llvmPackages_23.llvm` 23.1.5
`bin/llvm-cov` and `bin/llvm-profdata` (`LLVM_COV` and
`LLVM_PROFDATA`). Those binaries are already realized on dest. Dest
rustc wrap 1.101.0 still does not expose `llvm-cov` or `llvm-profdata`.
rustc reports LLVM 23.1.8. Coverage tools are nixpkgs-rust llvm-23.1.5.
Do not say LLVM already matches 23.1.5 as if rustc matched. Do not
claim wrap llvm-tools exist. Binding LLVM 21 is the quoted fail
(profile version 11 vs 10). Dest dest-eval token
`cargo-llvm-cov-check-overlay-ok` still requires `LLVM_COV` and
`LLVM_PROFDATA` in overlay text pointing at LLVM 23 / rustc 1.101.0
llvm-tools (`hasInfix llvmPackages_23`). `tests/dest-eval-contracts.nix`
enrolls that dest-eval as required `toToken`. It is never
`optionalToken`. Dest dest-eval is dest-client 0. Dest realize of dest
`pkgs.cargo-llvm-cov` is dest daemon 80. Never dest-client 0 for that
realize. Never max-jobs 32 for that realize. Do not skip the whole
suite. Do not set `doCheck = false`. Do not edit
`hosts/surmount-2/configuration.nix`.

### 4.3 dest `/nix` auto-sync on surmount-2

`just deploy-dry-run surmount-2` and `just deploy surmount-2` auto-run
`dest-nix-hdd-cutover sync-onto` when live `/nix` SOURCE differs from
the rooted toplevel `fileSystems."/nix".device`. The operator does not
run `dest-nix-hdd-cutover` by hand. The call is inside
`surmount-deploy-host` (`auto_sync_dest_nix`). Dry-run and deploy share
it. There is no `DeployMode` branch.

The driver realizes dest `packages.x86_64-linux.surmount-nix-hdd-cutover`
from the already staged dest path flake
`path:/root/surmount-2-path-flake`, mounts the target UUID at
`/mnt/nix-provision` if that mount is not already mounted, and runs
`dest-nix-hdd-cutover sync-onto --mount /mnt/nix-provision` with
`--require-path` for the dest activatable and toplevel store paths.
After that auto-sync, `nix_mount_preflight` must Pass. Bind alias of
`/mnt/hdd/nix` still refuses and does not sync onto `/mnt/hdd/nix`.
Horizon never copies dest closures.

---

## 5. Real switch (operator only)

This is the first command in this procedure that the operator must type
for the generation to go live. Eternal Terminal from section 1 must
already be open. The agent has already reported section 2, 3, and 4
green, including the exact dry-run command and exit 0.

```bash
just deploy
```

`just deploy` is `nix run --builders '' .#deploy` onto surmount-deploy-host (four-step pipeline). Laptop `nix run .#deploy` is the old miss. The next command is a different program. `just deploy-host` without `--dry-run` runs surmount-deploy-host and activates the host. Both are real switches. Agents must not run either. `just deploy-dry-run` and `just deploy-host -- --dry-run` stay the dry-run. `just deploy-host` has no default target:

```bash
just deploy-host -- --target root@surmount-1 --host-local /home/hunter/.local/share/surmount/host-local
```

That rsyncs, then on the guest bootstraps `gccarch-x86-64-v3` when
`nix config show` system-features omits it, then runs `nixos-rebuild
switch`. The bootstrap reads the nix.conf the daemon is using, writes
`/run/surmount-nix.conf` (it does not write the store file in place),
bind-mounts that file over the store path, and restarts nix-daemon
only when the feature was missing. If the feature is still absent, the
tool stops and does not start the system build. If the daemon already
advertises the feature, it does not rewrite the conf and does not
restart the daemon. The `/run` bind does not survive reboot. A
successful switch is what puts the feature in the generation's
nix.conf. Do not SSH a separate bind before `just deploy`. A generation
that compiles Splora can sit on one `building ...drv` line for a long
time. Check guest rustc before killing it.

After rebuild, the driver always runs
`surmount-deploy-host-post-switch-smoke` on the guest, even if rebuild
exit is non-zero. The deploy-host process exits 0 only when the switch
step exits 0 and that smoke exits 0. A switch exit of 4, including
`stalwart-mail.service` failed during switch-to-configuration, fails
the process even when the later smoke exits 0.

Smoke must pass all of:

- current NixOS generation store path
- `sshd`, `stalwart-mail`, and `surmount-management-ui` each stay active for the sample window. `failed` and `inactive` fail on the first read. A unit that stays `activating` is polled. A unit that becomes `active` passes only if it stays `active` for `SURMOUNT_SMOKE_UNIT_WAIT_MS` (default 30000) with the same main PID and the same NRestarts. Any non-zero main-process exit status, a failed or unparsed `systemctl show`, an `NRestarts` value that does not parse, or a higher `NRestarts`, fails the smoke. One `active` sample is not a pass. Smoke may start `surmount-management-ui` if it is inactive, then that unit must stay active for the same window.
- loopback `https://127.0.0.1:443/health`
- TLS cert and key paths exist; key mode 600
- listen proof for :443 and :80 (`ss`)

Re-run smoke only:

```bash
ssh -- root@surmount-1 surmount-deploy-host-post-switch-smoke
```

If the switch SSH dies during `reloading user units for root`, use the
Eternal Terminal window. Then:

```bash
just status
just logs
just host-logs -- --status
```

Do not reboot. Agents never reboot.

---

## 6. After the generation is live

### 6.1 Units and logs

```bash
just status
just logs
just host-logs
just host-logs -- --status
```

Guest `/root/justfile` is a symlink to `/etc/surmount/root-justfile`
after a switch (`just status`, `just logs`, `just btop`, `just scram`).

### 6.2 Optional public HTTPS end-to-end (not CI)

```bash
SURMOUNT_E2E_HOST=1 SURMOUNT_E2E_BASE_URL=https://services.surmount.systems just e2e-host
```

This is never a flake check. It needs a live host and
`SURMOUNT_E2E_BASE_URL`. Ban tests need `LAB_IP` unless `SKIP_BAN=1`.

Local hermetic e2e (not cutover):

```bash
just e2e
```

### 6.3 Static sites only (not a NixOS generation)

```bash
just publish
```

That publishes apex/www from locked `github:SurmountSystems/site` plus
extra vhosts. It does not run `nixos-rebuild`. Do not treat `just publish`
as a NixOS generation. `just deploy` is the host switch.

### 6.4 Splora indexers (host-local)

Host-local `host-local-splora.nix` owns instance `enable`. Mainnet
indexer is off. testnet3, testnet4, mutinynet, and liquid are on in that
file. They do not index until cookie files exist:

```text
/run/surmount-secrets/splora/testnet3.cookie
/run/surmount-secrets/splora/testnet4.cookie
/run/surmount-secrets/splora/mutinynet.cookie
/run/surmount-secrets/splora/liquid.cookie
```

Path only. Never cookie bytes in git. JSON-RPC is loopback on Splora
default ports unless `daemonRpcAddr` in that same host-local file points
at a real node. Do not invent that peer in public docs.

### 6.5 MTA-STS

Host-local `mtaStsMode` may already be `enforce`. Live
`https://mta-sts.surmount.systems/.well-known/mta-sts.txt` stays
`testing` until a real switch. After switch, confirm that file shows
`mode: enforce`. The DNS TXT `_mta-sts.surmount.systems` id should
change when the policy changes so senders refetch. `surmount-dns-zone --live` without
`SURMOUNT_DNS_ZONE_NAMECHEAP_MOCK_DIR` calls live Namecheap getHosts
then setHosts from the laptop (ClientIp required). Default without
`--live` is dry-run (getHosts plan, no setHosts). Tests override the
API base to a local HTTP listener. Never live Namecheap as CI green.

### 6.6 Certificate hostnames

When names on the Let's Encrypt certificate this host presents must
change:

```bash
just laptop-renew-cert -- --issue --directory production \
  --host-profile /home/hunter/.local/share/surmount/host-profile.toml \
  --namecheap-env /home/hunter/.local/share/surmount/issue-le-prod/namecheap.env \
  --install --restart-ui --target root@surmount-1 \
  --timeout-secs 3600
```

Pass `--hook` so extra-zone TXT uses `acme-dns-hook-namecheap-dispatch`.
`--live` does not add missing names. Namecheap ClientIp is laptop
egress. Do not mint a second certificate.

### 6.7 Bus relay webhook key (init-key)

Living doc: [bus-relay.md](bus-relay.md). There is no just recipe. Run
as root on the host that holds the file. Horizon holds no webhook key.
Mint with `init-key` (32 CSPRNG bytes as 64 lowercase hex through
`install_key`):

```bash
surmount-bus-relay init-key --path /var/lib/surmount/secrets/surmount-bus-relay.webhook.sec
```

`rotate-key` stays stdin-only. There is no systemd oneshot that writes
a key on enable. `check-key-file` stays fail-closed until the file
exists `root:root` mode `0400`. A missing file, a wrong owner, or a
mode that is not `0400` fails closed (the named tests include mode
`0644`). An absent unit skips. That gate is `bus_relay_key_preflight`
on `just deploy-dry-run surmount-2`, the same class as the bootloader
and unit preflights. Agents do not run that recipe.

---

## 7. Git with a collaborating peer

- Work on git-flow `feature/<slug>` or `bugfix/<slug>`, not a pile on
  `main`.
- Agents never `git add`, never `git commit`, never GPG-sign, never
  `git push`.
- Operator signs on a real TTY and pushes.
- After that push, the agent opens the GitHub pull request for that
  branch. Base is `develop` if it exists, otherwise `main`. For
  `SurmountSystems/splora` the default branch is `surmount`; a push
  there is already on the default branch, so there is no pull request
  from that branch onto itself.
- Plan Approve: GitHub issue with the plan text (no secrets).
- Operator bug report: GitHub issue the same turn, screenshots attached.

---

## 8. Forbidden

- `BUILD_LOCAL=true` on `just check-remote` or as a way to rustc this
  laptop for product proof.
- Laptop `cargo test`, `cargo clippy`, `cargo build` for this repo's
  quality bar.
- Two live `just check-remote` processes.
- Agents must not run real `just deploy` unless the operator overrides. `just deploy` is `nix run --builders '' .#deploy` onto surmount-deploy-host (four-step pipeline). Laptop `nix run .#deploy` is the old miss. `just deploy-host` without `--dry-run` runs surmount-deploy-host and activates the host. Those are different programs. Both are real switches. Agents must not run either. `just deploy-dry-run` and `just deploy-host -- --dry-run` stay the dry-run.
- Secrets, PEMs, cookie bytes, tokens, provisioned IPs in git, issues,
  or chat.
- Reboot.
- Starting Lake from an agent.
- Nice on `stalwart`, `management-ui`, `sshd`, `arti`, or networking.
- Treating `just publish` (static sites) as a NixOS generation.
- Treating grok-oss `just test-remote` as this repo's gate. This repo's
  gate is `just check-remote`.

---

## 9. One-page command list

### Update, audit, test, and switch

The block in [Update, audit, test, and switch](#update-audit-test-and-switch)
is the sequence. One-page copy:

```bash
nix run .#update-flakes
nix run .#update-software
just audit-remote
just check-remote
just check-heavy
just deploy-dry-run
just btop
just deploy
```

### Agent (through dry-run; operator does not run these to find errors)

```bash
ssh -o BatchMode=yes -o ConnectTimeout=8 nixbuilder@surmount-1 'echo nixbuilder_ok; hostname'

nix eval --raw '.#checks.x86_64-linux.module-eval-contract'
nix eval --raw '.#checks.x86_64-linux.deploy-secrets-contract'
nix eval --raw '.#checks.x86_64-linux.arti-module-contract'
nix eval --raw '.#checks.x86_64-linux.splora-package-contract'

just check-remote

just deploy-dry-run
```

Explicit equivalent of that dry-run:

```bash
just deploy-host -- --dry-run --target root@surmount-1 --host-local /home/hunter/.local/share/surmount/host-local
```

The agent reports each store path or the named failure, then the dry-run
exit 0, then asks for the switch.

### Operator (after the agent reports dry-run green)

The `just btop` window from section 1 is already the emergency
terminal. Do not open a second idle `just et`. From the laptop, not
from the shell inside that btop session:

```bash
just deploy
just status
```

`just deploy` above execs deploy-rs (`nix run .#deploy`, `--skip-checks`, node mail-vps). The command below is a different program. `just deploy-host` without `--dry-run` runs surmount-deploy-host and activates the host. Both are real switches. Agents must not run either. `just deploy-dry-run` and `just deploy-host -- --dry-run` stay the dry-run. `just deploy-host` has no default target:

```bash
just deploy-host -- --target root@surmount-1 --host-local /home/hunter/.local/share/surmount/host-local
```

Smoke already runs inside the deploy driver. Re-run only if the switch
SSH died:

```bash
ssh -- root@surmount-1 surmount-deploy-host-post-switch-smoke
```
