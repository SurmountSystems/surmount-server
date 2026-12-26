# Compaction pin (reload after context loss)

**Single reload file** for humans and agents after chat compaction.
Read this first, then follow links into child docs. Do not invent product
scope from memory alone.

**Last updated:** 2026-12-25 (official dist rustc 1.101.0 wrapRustcWith; FLOOR_VERSION and RUSTC_FLOOR_VERSION are 1.101.0; workspace rust-version is 1.101.0; dest PATH `/run/current-system/sw/bin` is still cargo 1.100.1 / rustc 1.100.1 until host switch; a green dest cargo is not a successful deploy; agents must not run `just deploy`; nixpkgs-rust `90fcc98f209dfeaaa598e945beb07f767fb5a383` stays for non-compiler attrs; Lean 4.37.1 stays). Prior 2026-12-24 (deploy-rs tempPath is `/run/deploy-rs`; magic-rollback canary must not live under `/tmp`). Prior 2026-12-24 (dest 4x1.5T SSD layout: sda dest /nix, sde dest /mnt/hdd, sdc unused home+srv pool, sdd unused var+tmp pool; sdf dest root stays; sdb dest spare never format; public dest without overlay does not mount /mnt/surmount-home, /home bind, /mnt/surmount-var, or /var bind; Hunter formats unused sdc/sdd with dest-nix-hdd-cutover then writes UUIDs into host-local hardware; do not add live fileSystems for unformatted disks; dest-eval token `surmount-2-ssd-layout-ok`; do not dual-pin AGENTS.md). Prior 2026-12-24 (dest per-machine Nix store signing: dest nix-daemon may set `secret-key-files` to `/var/lib/surmount/secrets/surmount-builder-2.sec`; generate on dest; never copy to horizon or surmount-1; never git or `/nix/store`; horizon wrap and surmount-1 nix-daemon still never `secret-key-files`; do not weaken wrap dest-contract `never secret-key-files` in `tests/dry-run-reveals-deploy.nix`; bus-relay still has no oneshot that writes the webhook HMAC). Prior 2026-12-22 (dest daemon 80 jobs, dest client `--option builders '' --option max-jobs 0 --option cores 0`, dest scram floor 32 GiB, dest extra-system-features gccarch-x86-64-v3 and gccarch-x86-64-v4, dest-eval is one dest command `nix --option builders '' --option max-jobs 0 --option cores 0 build .#checks.x86_64-linux.dest-eval-contracts`, dest Nix clients may overlap, mail-vps stays 32 jobs and floor 16; bus-relay `init-key`: `surmount-bus-relay init-key --path <path> [--force]` mints 32 CSPRNG bytes as 64 lowercase hex through `install_key`; `rotate-key` stays stdin-only; no systemd oneshot writes a key on enable; rustc-floor provenance lives with the HB-1 rustc-floor crate work (L2-B) and is recorded here so that slice does not edit this file; btop 1.4.8 overlay appends aristocratos/btop commit 66f4335e so a paused terminal does not count toward the 30s runner stall; cargo-llvm-cov overlay keeps `doCheck = true` and skips only issue520 and real1; rustc 1.100.1 / 90fcc98f stays; dest host `hosts/surmount-2/configuration.nix` sets dest daemon 80 jobs and dest scram floor 32). Prior 2026-12-20 (bus relay on surmount-2: host-local overlay sets `busRelay.enable = true`; git flake eval stays false; option exists after Wire-2 imports the module list; Grok OSS `sessionTitle`-only slot; dry-run key preflight fail-closed; dual-pin standing rule plus section 2 reload table; [bus-relay.md](bus-relay.md)). Prior 2026-12-16 (`just setup-git-hook`; flake app `.#setup-git-hook`; `nix profile add` not `install`; [hygiene.md](hygiene.md)). Prior 2026-12-15 (Grok OSS session bus living doc: [bus-relay.md](bus-relay.md)). Prior 2026-12-14 (host channel nixos-unstable-small f56b7191; sqlite overlay doCheck=true with walsetlk excluded; rustc 1.100.1 stays nixpkgs-rust 90fcc98f). Prior 2026-12-14 (Pre-commit private-data scan: PATH `surmount-private-data --git-hook` only; no system loader retry; no `crates/target` walk. See also `AGENTS.md`). Prior 2026-12-13 (Horizon is not a remote builder; do not restart just check-remote on horizon; SSH to surmount-1 for checks, vendor, audit, and dry-run builds). Prior 2026-12-13 (horizon is this host, not a remote builder; surmount-1 is the only allowed remote Nix builder). Prior 2026-12-13 (host channel nixos-unstable a349d4b3; rustc 1.99.1 vs 1.100.1; qemu-ga 11.1.2; meson hook in Rust; Stalwart 1.2.4 live). Prior 2026-12-12 (Python-free systemd FDO `.note.dlopen` RUNPATH walker `surmount-systemd-dlopen-runpath`; n_type `0x407c0c0a`; PAM require on full systemd only; kmod on systemd, systemdMinimal, and systemdLibs; initrd uses `config.systemd.package`; 48 MB initrd dry-run gate; fallback `boot.initrd.systemd.package = pkgs.systemdMinimal`). Prior 2026-12-12 (deploy pipeline is Rust: `just deploy`, `just deploy-dry-run` and `just deploy-copy-rehearsal` are one-line `nix run --builders '' .#<recipe>` recipes onto surmount-deploy-host `run_pipeline`/`copy_rehearsal`; deploy and dry run differ only in `--dry-activate`; the old deploy .nix/.sh helpers are deleted; local clean-tree check runs before any remote step. See also `AGENTS.md` *Deploy pipeline is Rust (operator 2026-12-12)*). Prior 2026-12-11 (four-step `just deploy` pipeline: vendor build, horizon sign over ssh-ng, `--to daemon` import, then horizon deploy-rs `--skip-checks --remote-build`. See also `AGENTS.md`). Prior 2026-12-11 (unified `just deploy` and `just deploy-dry-run` share one pipeline. See also `AGENTS.md`). Prior 2026-12-11 (bound child Nix uses vendor `state=<vendor>/nix/var/nix`. See also `AGENTS.md`). Prior 2026-12-09 (issue 48 leftover step 0 is current HEAD plus the trust line; Stalwart living pin 0.16.27 in-place swap; deploy-rs `--checksigs`; sshguard default single-address. See also `AGENTS.md`). Prior 2026-12-09 (vendor sqlite-3.54.1 `doCheck = false`; do not run serial `testrunner.tcl mdevtest`. See also `AGENTS.md`). Prior 2026-12-09 (vendor helper is justfile thin SSH plus vendor `nix --store` `run .#deploy-rs-switch`. Not grok-scratch. Not naive `script/vendor-deploy.sh`. See also `AGENTS.md`). Prior 2026-12-08 (`just deploy` and `just deploy-dry-run` are the same vendor client. See also `AGENTS.md`). Prior 2026-12-08 (Dry-run must fail deploy-rs horizon-copy unsigned-cargo class. See also `AGENTS.md`). Prior 2026-12-08 (Operator-pasted warnings are the job. See also `AGENTS.md`). Prior 2026-12-07 (Pre-commit private-data INTERP: a Nix-linked
`surmount-private-data` whose ELF interpreter was garbage-collected is still
scanned via the live system loader. See also `AGENTS.md`). Prior 2026-12-06 (Unique remaining is a land signal.
See also `AGENTS.md`). Prior 2026-12-06 (Vendor tree, NVMe stays the live store.
See also `AGENTS.md`). Prior 2026-12-06 (Todo the blocked slice, keep going.
See also `AGENTS.md`). Prior 2026-11-30 (update pass this session: menhera off,
current pins, dry-run after implement. See also `AGENTS.md`). Prior
2026-11-23 (readable commands only. Do not base64,
hex, or otherwise encode a command, script, or argument. Process lists,
logs, and terminals show the readable command. A remote shell that
mangles quotes is not a reason to encode. If it cannot be sent as
readable text, do not send it. See also `AGENTS.md`). Prior 2026-11-06 (this repo builds with Rust or C. GHC,
Haskell, and Python are forbidden, including transitive dependencies.
An eval that reaches them fails. The firewall-tool check was the
remaining Haskell edge and is now a non-Haskell script. nftables and
the firewall stay enabled). Prior 2026-11-04 (`surmount-deploy-host` bootstraps
gccarch-x86-64-v3 on the target before the system build when the
running nix-daemon omits that feature. The tool writes
`/run/surmount-nix.conf`, bind-mounts it over the store nix.conf, and
restarts nix-daemon only when the feature was missing. The `/run` bind
does not survive reboot. A successful switch is what puts the feature
in the generation's nix.conf. An operator or an agent does not SSH a
bind before `just deploy`. The evaluated mail-vps config still
requests the feature for the next generation). Prior 2026-11-04
(surmount-1 nix-daemon must list gccarch-x86-64-v3 before `just
deploy` can build the x86-64-v3 stdenv; the evaluated mail-vps config
already requests it, and a `/run` bind of nix.conf does not survive
reboot). Prior 2026-11-03
(number every parallel list in operator
chat; horizon is this laptop; surmount-1 is the mail host and the
remote Nix builder; the private overlay directory is not a machine).
Prior 2026-10-05 (`just publish` is the static-site command.
That day's recipe said `just deploy` execs laptop `nix run .#deploy`.
That laptop path is the old miss, not current recipe law. See
*Four-step just deploy pipeline (operator 2026-12-11)*. `just deploy-host` without `--dry-run`
runs surmount-deploy-host and activates the host. That is a different
real switch. Agents must not run either. `just deploy-host` has no
default target). Prior 2026-09-20 (full test-and-deploy:
[TEST-AND-DEPLOY.md](TEST-AND-DEPLOY.md); agent through dry-run). Prior 2026-09-11 (each public HTTP Host gets its own v3 onion;
Onion-Location is `http://{that-host-onion}{path}`; mail Hosts stay
unmapped). Prior 2026-09-08 (GitHub tracking: plan Approve opens a
repo issue with the plan text; operator bug reports open a repo issue
with screenshots; agents never GPG-sign or push; after the operator
signs and pushes the feature branch the agent opens the PR; git-flow
`feature/` and `bugfix/` branches when collaborating. See also:
`AGENTS.md`. Live Let's Encrypt certificate this host presents is
**20** names including cryptoquick and exophiles apex/www). Prior 2026-09-07 (intended production leaf is **20**
certificate hostnames on one Let's Encrypt PEM (`with_single_cert`): the
live 18 plus `cryptoquick.com` and `www.cryptoquick.com`. Live leaf
still has **18** names (CT). Validating A for cryptoquick apex/www
succeeds (AD true). Leftover parent DS key tag 2368 is gone. HTTPS
failure on those two names is certificate hostname mismatch, not
SERVFAIL. The old wait-for-SERVFAIL gate is closed as a live A-lookup
gate. SHA-1 parent DS digest type 1 remains standing DNSSEC quality debt
in operator-facts Monday leftover; it is not the HTTPS cause. `/domains`
is a config union of primary names, `static_vhosts`, and extra mail
hostnames; `source` stays `config`. Do not invent leftover Namecheap
clicks. Do not MX-flip Baxter. Esplora Hosts stay off this leaf.) Prior 2026-09-02 (before asking the operator to deploy or
switch, agents run local Nix eval that does not rustc on this laptop,
then `just deploy-host -- --dry-run`, and report those results; the
real switch stays operator-owned unless they override). Prior 2026-08-27 (Axum TLS key is **0600** owner-only `surmount-ui`;
Stalwart mail-plane TLS uses copies under `secrets/mail/tls`. Living mailbox
map stays in operator-facts; operator bins are `nix run .#...`.) Prior 2026-08-25 (living mailbox map stays in operator-facts; operator bins are `nix run .#...`.) Prior 2026-08-22 (living mailbox map:
`~/.agents/surmount-server/operator-facts.md`. Prior 2026-08-20 (mail domains get primary-class DNSSEC, not
leftover-unsigned. Leftover unmatched parent DS is sequencing: clear
then sign with Namecheap hosted **DNSSEC Status ON**, same as
`surmount.systems`. ECDSA P-256 SHA-256 algorithm 13 acceptable for now.
**Live measure 2026-08-20:** `surmount.systems` operator already clicked
ON; public still waiting for DS+DNSKEY (Insecure, not SERVFAIL).
`cryptoquick.com` leftover parent DS key tag **2368** alg 13 digest type
1 SHA-1 **still present**; no apex DNSKEY; validating SERVFAIL. Operator
click **ON** now. Do **not** re-add 2368. SERVFAIL can persist until
stale DS drops. Prove Secure after wait. HTTPS names on the leaf for
cryptoquick **after** validating lookups succeed, not that turn while
SERVFAIL. That A-lookup gate is **closed** as of 2026-09-07. `list` surfaces EmailType; `--live set-mx` fails closed while
EmailType is FWD; that is not a public MX flip while Email Forwarding
is on. Extra static vhost HTTPS **live** for six Namecheap zones
apex+www; that day's production leaf was 17 certificate hostnames). Prior same
day: operator asked primary MX to `mail.surmount.systems`; laptop
`list` worked; FWD still published eforward. Prior same day: dual onion
discovery on every public HTTP
Host this edge serves, including extra static vhosts and MTA-STS;
per-site v3 onions (2026-09-11); mail unmapped. Prior same day: mail records
on every mailbox domain, not primary-only; leftover parent DS is a
SERVFAIL class to clear then sign. Prior same day: Administrator attach
npub on `/mail` Grant console login; session CSRF; map write without
directory listing.
Prior 2026-08-19 (apex/www serve packaged SurmountSystems/site
tip `1c84696`; COMING SOON leftover closed; services console unchanged).
Prior 2026-08-18 (first packaged GitHub site on apex/www). Prior 2026-08-17
(Onion-Location + Alt-Svc on Axum edge; live Arti unit active; per-site v3
for apex/www/services; Tor Browser verify and operator HS backup still
residual; B3 not fully closed). Prior 2026-08-12
(earn-trust live Tracks 0/A/B/C: UNDER CONSTRUCTION, dual DKIM register,
mta-sts on LE leaf, MTA-STS testing live, durable recovery.env; B4 Nostr;
Q-AUTH-1 open)
**Status:** living direction pin (operator direction + tree facts). Not every
line is eternal law. Prefer **operator direction YYYY-MM-DD**, **proposed**,
**scaffold default**, **research finding**, or **open** labels. Do not say
"we decided" or "locked" without explicit operator approval of that item.

**Companions (always):**
[operator-direction.md](operator-direction.md),
[hygiene.md](hygiene.md),
[principles.md](principles.md),
[STACK.md](STACK.md),
[open-choices.md](open-choices.md),
[../AGENTS.md](../AGENTS.md).

## Numbered lists and machine names (operator 2026-11-03)

1. Number every parallel list in operator-facing chat, reports, and
   leftover lists. A bare stack of services is a miss.
2. **horizon** is this laptop. **surmount-1** is the mail host and the
   allowed remote Nix builder. Do not say "host-local" as a hostname.
   Operator 2026-12-13, always remember: horizon is this host. It is
   not a remote builder. Never call horizon remote. Never treat
   horizon as ssh-ng, as a Nix builder, or as the vendor-store host.
3. The private overlay is a directory. On horizon it is
   `~/.local/share/surmount/host-local/` (`default.nix`). `just deploy`
   passes it as `--host-local` with target `root@surmount-1`. On
   surmount-1 the copy is `/root/surmount-server/host-local/`. Name the
   machine and the path in the same sentence. The flag name stays.

See also [../AGENTS.md](../AGENTS.md) section *Number parallel items,
and name the machine*.

---

## Horizon is not a remote builder (operator 2026-12-13)

Operator 2026-12-13, always remember.

**horizon** is this laptop: the machine this session is running on. It
is not a remote builder. Never call horizon remote. Never treat horizon
as ssh-ng, as a Nix builder, or as the vendor-store host.

**surmount-1** is the mail host and the only allowed remote Nix builder.

Do not run `just vendor`, `just check-remote`, `just audit-remote`,
`nix build`, or cargo/rustc on horizon. Horizon Nix is `--option
builders ''` pure eval only. Vendor `--store` is
`/mnt/hdd/projects/server/vendor/nix-store` on surmount-1. Horizon has
no `vendor/` tree in this checkout and must not grow one.

A horizon `just check-remote` was killed. Do not restart it on horizon.
SSH to surmount-1 for checks, vendor, audit, and dry-run builds.

This restates and does not weaken *Numbered lists and machine names
(operator 2026-11-03)* and *Measure hardware before Nix job knobs*.

See also [../AGENTS.md](../AGENTS.md) section *Horizon is not a remote
builder (operator 2026-12-13)*.

---

## Bus relay on surmount-2 (2026-12-20)

1. The private overlay on horizon sets `surmount.busRelay.enable =
   true` for surmount-2. Git flake eval of
   `nixosConfigurations.surmount-2` has `busRelay.enable == false`.
   The option exists after Wire-2 imports the module list. The
   overlay turns it on. Do not paste host-local contents into this
   tree.
2. The Server route is `sessionTitle`-only. The Grok OSS slot is
   `sessionTitle`-only. Do not invent a URL for the Grok OSS slot.
   Do not set `sessionId` on that Grok OSS route. When Surmount
   supplies the webhook URL, the private overlay comment is
   `{ sessionTitle = "Grok OSS"; url = "https://..."; }` only. That
   placeholder is not a real URL.
3. The webhook key file is `root:root` mode `0400` at
   `/var/lib/surmount/secrets/surmount-bus-relay.webhook.sec`. A
   missing file, a wrong owner, or a mode that is not `0400` fails
   closed (named tests include mode `0644`). An absent
   `surmount-bus-relay.service` skips. That dry-run gate is
   `bus_relay_key_preflight` on `just deploy-dry-run surmount-2`,
   the same class as the bootloader and unit preflights. Agents do
   not run that recipe. It is operator residual.
4. `services.surmount-bus-relay` is enabled when
   `config.surmount.busRelay.enable` is true (`enabled =
   relay.enable`). The relay can enable with `surmount.enable =
   false`.
5. The private overlay keeps
   `users.users.nixbuilder.openssh.authorizedKeys.keyFiles = [ ./nixbuilder.pub ];`.

Living doc: [bus-relay.md](bus-relay.md). Secrets:
[SECRETS.md](SECRETS.md). Deploy:
[TEST-AND-DEPLOY.md](TEST-AND-DEPLOY.md). Ops: [OPS.md](OPS.md).

---

## Bus relay init-key (2026-12-22)

1. Root command `surmount-bus-relay init-key --path <path> [--force]`
   mints 32 CSPRNG bytes as 64 lowercase hex through `install_key`.
   `rotate-key` stays stdin-only. There is no systemd oneshot that
   writes a key on enable. `check-key-file` stays fail-closed until
   the file exists as a regular file, `root:root` mode `0400`.
2. HMAC-SHA256 is [RFC 2104](https://www.rfc-editor.org/rfc/rfc2104)
   (accessed: 2026-12-22) with SHA-256 vectors in
   [RFC 4231](https://www.rfc-editor.org/rfc/rfc4231) (accessed:
   2026-12-22) over `"<unix>.<raw_body>"` in `X-Grok-Oss-Signature`.
   Outbound HTTPS is reqwest -> tokio-rustls -> rustls -> aws-lc-rs.
3. Directory modes: `/var/lib/surmount` `0755`,
   `/var/lib/surmount/secrets` `0700`. The key is `root:root` `0400`,
   a regular file, no symlinks. The unit reads it only through systemd
   `LoadCredential=webhook-key:<path>`.
4. Entropy is the Linux kernel ChaCha20 CSPRNG via `getrandom(2)`,
   seeded by hardware TPM RNG `tpm-rng-0` on surmount-2.
5. Libraries: hmac, sha2, getrandom, reqwest, rustls, aws-lc-rs.

Living doc: [bus-relay.md](bus-relay.md).

## rustc-floor provenance (2026-12-22)

FLOOR_VERSION and RUSTC_FLOOR_VERSION are 1.101.0. Compilers are
official dist rustc 1.101.0 wrapRustcWith (2026-12-24): wrap.version=1.101.0,
wrap.name=rustc-wrapper-1.101.0, rustc 1.101.0 (4fe83d837 2026-12-22).
Host nixpkgs has wrapRustcWith (the function), not a rustc-wrapper attr.
Workspace rust-version is "1.101.0" and `[profile.release] trim-paths =
"object"`. nixpkgs-rust lock `90fcc98f209dfeaaa598e945beb07f767fb5a383`
stays for non-compiler attrs (arti, cargo-auditable). rustPlatform for
just/mail-host crate builds stays nixpkgs-rust. Lean 4.37.1 stays. Dest
PATH `/run/current-system/sw/bin` is still cargo 1.100.1 / rustc 1.100.1
until host switch. A green dest cargo is not a successful deploy. Agents
must not run `just deploy`. 1.99.1 remains below-floor throw. Historical
hydra unsigned `cargo-1.100.1` quotes stay as past unsigned-copy evidence.

---

## Dest daemon 80 jobs, dest client 0, dest floor 32 (operator 2026-12-22)

Operator 2026-12-22, always remember.

Dest is **surmount-2**. Dest daemon jobs are 80
(`nix.settings.max-jobs` and `nix.settings.cores` on dest).
`types.ints.positive` rejects 0. Dest uses 80, not option-type 0.
Dest client is `--option builders '' --option max-jobs 0 --option
cores 0`.

mail-vps stays 32 jobs.

Dest scram floor is 32 GiB (`availFloorGiB` 32). mail-vps floor stays
16.

Dest extra-system-features lists `gccarch-x86-64-v3` and
`gccarch-x86-64-v4` (L2-C owns gccarch product).

The dest-eval gate is one dest command:

```
nix --option builders '' --option max-jobs 0 --option cores 0 build .#checks.x86_64-linux.dest-eval-contracts
```

The justfile recipe is L2-A. Do not dest-eval `module-eval-contract`
separately. Do not tell agents to run eight sequential
`nix eval --raw --file`.

The vendor "Keep one vendor Nix client" rule stays. Dest Nix clients
may overlap. Do not serialize dest Nix clients as if dest were the
vendor store.

See also [../AGENTS.md](../AGENTS.md) section *Dest daemon 80 jobs,
dest client 0, dest floor 32 (operator 2026-12-22)* and
*Dest per-machine Nix store signing (operator 2026-12-24)*.

---

## Dest per-machine Nix store signing (operator 2026-12-24)

Operator 2026-12-24, always remember.

Dest is **surmount-2**. Dest nix-daemon may set `secret-key-files` to
the dest host path `/var/lib/surmount/secrets/surmount-builder-2.sec`.
That file is a per-machine Nix store signing key. Generate it on dest.
Never copy it to horizon. Never copy it to surmount-1. Never put it in
git or `/nix/store`.

Horizon deploy wrap still never sets `secret-key-files`. surmount-1
nix-daemon still never sets `secret-key-files`. Horizon still signs
with `~/.ssh/surmount-builder-1.nix-signing.sec` via `nix store sign`.
Do not tell agents to copy the dest secret to horizon. Do not tell
agents to set `secret-key-files` on mail-vps.

Do not weaken wrap dest-contract `never secret-key-files` in
`tests/dry-run-reveals-deploy.nix`. That wrap dest-contract still
forbids `secret-key-files` on the horizon wrap.

Bus-relay still has no systemd oneshot that writes the webhook HMAC.

This pin is dest-only signing law. It is not operator-accepted product
law beyond dest nix-daemon `secret-key-files` for that dest host path.

See also [../AGENTS.md](../AGENTS.md) section
*Dest per-machine Nix store signing (operator 2026-12-24)*.

---

## Dest 4x1.5T SSD layout (2026-12-24)

Dest is surmount-2. Four 1.5T SSDs:

1. sda is dest /nix.
2. sde is dest /mnt/hdd.
3. sdc is the unused home+srv pool (label surmount-home).
4. sdd is the unused var+tmp pool (label surmount-var).

sdf is dest root and stays. sdb is dest spare and is never formatted.

Public dest without overlay does not mount /mnt/surmount-home, /home
bind, /mnt/surmount-var, or /var bind. Hunter formats unused sdc/sdd
with dest-nix-hdd-cutover, then writes UUIDs into host-local hardware.
Do not add live fileSystems for unformatted disks.

CLI subcommands: inspect, format-blank, sync-onto, sync-trees --pool
home|var, cutover-direct, cleanup-hdd-nix, cleanup-shadowed-root.
Dest-eval token is `surmount-2-ssd-layout-ok`. Do not dual-pin
AGENTS.md.

---

## 1. What this project is

**Surmount Server** is a hermetic **NixOS** mail + web stack that replaces an
offline **Synology DiskStation (MailPlus + static sites)** with a rebuildable
flake-owned host.

| Piece | Role |
|-------|------|
| Primary domain | `surmount.systems` |
| Management UI host | `services.surmount.systems` |
| Systems dashboard host | `status.surmount.systems` (Axum, not nginx) |
| Mail host / MX | `mail.surmount.systems` |
| Form factor | **Single operator-chosen VPS** until the operator says otherwise |
| Public awareness | Treat the tree as **public-domain / public**. Zero secrets in git. |

### Naming (Facta Non Verba)

| Name | Meaning |
|------|---------|
| **Facta Non Verba** | "Deeds, not words." Cultural root of Fix names. |
| **Fix** | Surmount take / fork lineage of **upstream Nix** |
| **FixOS** | Surmount take / fork lineage of **upstream NixOS** |
| **upstream nixpkgs** | Community package set (flake input) |
| **Surmount package overlay** | Packages we own in *this* repo (`nix/packages/`) |
| **future fixpkgs channel** | Later shared Surmount package set (not shipping yet) |

Ladder detail: [fix-and-fixos.md](fix-and-fixos.md).
**FOD** = Nix **Fixed-Output Derivation** only ([glossary.md](glossary.md)).

---

## 2. Absolute hygiene (do not soften)

| Rule | Detail |
|------|--------|
| **NEVER secrets in git** | No plaintext, no ciphertext of production secrets, no age/sops private keys, no LUKS unlock material, no `.env`. **Never suggest** "encrypted in git." Host / operator channels only. [hygiene.md](hygiene.md), [SECRETS.md](SECRETS.md). |
| **Pre-commit private-data scan** | `script/git-hooks/pre-commit` execs PATH `surmount-private-data --git-hook` with the hook basename. Stamp matching lives in the crate. A mismatch is `stale-scanner-binary`. Missing PATH binary names `docs/hygiene.md`. The hook does not skip the scan, does not search `crates/target`, does not start a Nix build, and does not retry a missing ELF interpreter via a system loader. There is no handwritten `source-stamp.txt`. `script/git-hooks/pre-push` is a symlink to that file and selects `--git-hook pre-push` (stdin refs; new-branch 40-zero remote sha is scanned; delete is not). Do not cargo-install that binary on horizon. Contributor setup is `just setup-git-hook` (flake app `.#setup-git-hook`; profile add, Git 2.54 config-based hooks; never cargo-install, never `--global`, never `core.hooksPath`). Package: `nix run .#surmount-private-data` / `just check-private-data` (the scan). See *just setup-git-hook (contributor scanner and hooks)*. See also `AGENTS.md`. |
| **Stack language** | **NixOS + Nix + Rust**. **No Python** product/ops (fail2ban transitional-at-most). **No NPM**. Gaps filled in-house. [principles.md](principles.md) section 5b. |
| **No GHC, Haskell, or Python** | Operator 2026-11-06: this repo builds with Rust or C. GHC, Haskell, and Python are forbidden, including transitive dependencies. An eval that reaches them fails. The firewall-tool check was the remaining Haskell edge after nixfmt-rs and is now a non-Haskell `writeShellScriptBin` script. nftables and the firewall stay enabled. Do not construct upstream `nixos-firewall-tool`. Mail-host eval throws on `ghc`, `haskellPackages`, `haskell.compiler`, `hadrian`, ShellCheck, `python`, `python3`, and `pythonPackages`. The mail-host closure walk is `t73-no-haskell-mail-host-closure` in `tests/module-eval.nix`. It rejects shellcheck, ShellCheck, ghc, hadrian, haskell, and a name or pname containing python (python3, pythonPackages, dbus-python, pandas, pip, json-schema-for-humans). An empty walk does not pass. Git keeps `pythonSupport` false. See also `AGENTS.md`. |
| **Hiding Python is not removal** | Hiding Python is not removal. A colon no-op of a Python path is concealment, not removal. A shell script that execs a Python store path is concealment, not removal. An empty directory substituted for a Python program, while the mail host still builds or installs that program, is concealment, not removal. Delete the attribute or the call. Do not leave the Python derivation in the mail-host build closure. Do not replace that program with handwritten C, a Meson program body, or a new Python program. See also `AGENTS.md` section *Hiding Python is not removal*. |
| **End a broken nested agent** | Operator 2026-11-07: if an L2 or L3 is broken, end it and start a replacement when the work is still owed. Do not spend the turn weighing that choice. Broken includes an early exit with no land report, an L2 that is still reading or editing after it should have spawned an L3, an L2 started with the wrong instructions, and an L3 still on turn 1 with no file save after about 15 minutes. A healthy agent that is already doing the assigned work stays up. See also `AGENTS.md` section *How agents work here*. |
| **Finish every named task (operator 2026-12-16)** | Operator 2026-12-16, always remember. Execute on every named remaining task. An L2 must not complete while a named land artifact is still owed (matcher, dest-test, quoted gate exits, report append). Writing "the implementer is reading" or "I will spawn GATES after that report" and then completing is an early exit with no land report. End that L2 and start a replacement, or resume it, until `test -f` is true for each owed report and the named gates have quoted exits. A live L3 cargo or clippy process is work in flight: do not spawn a second suite, and do not treat the coordinator as finished. See also `AGENTS.md` section *Finish every named task (operator 2026-12-16)*. |
| **Existing Rust first, and every dry-run root together** | Operator 2026-11-07: replace a Python step with an existing Rust project. Prefer Rust over C. An existing C project is only the fallback when no Rust project does that job. Do not write a new C program from scratch. The homemade C files this session added under `nix/packages/` are not that replacement. Jinja templates have existing Rust renderers. MiniJinja is one (https://github.com/mitsuhiko/minijinja, accessed: 2026-11-07). Do not reject a Rust renderer because it is not a line-for-line copy of the Python script, and do not write a C renderer in its place. One `just deploy-dry-run` transcript is the full failure list (`--keep-going` is already on the build line). Fix every builder-failed root from that transcript before the next dry-run. Do not fix one root and rerun while other roots from the same transcript remain. Dependents of a failed root are not extra roots. Later the same day, handwritten C is forbidden. See the next row. See also `AGENTS.md` section *Existing Rust or C, and every dry-run root together*. |
| **Handwritten C is forbidden** | Operator 2026-11-07, always remember. Handwritten C is forbidden in this repo. That includes a `.c` or `.h` file, and C embedded in Nix, bash, a patch, or any other file that emits a C program at build time. The operator cannot audit that code. Removing Python is to shrink the attack surface. Handwritten C is the same class of unauditable code. Upstream projects that are written in C may remain as dependencies. Do not replace removed C with new C. Remove every `.c` and `.h` file we added. See also `AGENTS.md` section *Handwritten C is forbidden*. |
| **No Python script and no C program inside Nix** | Operator 2026-11-08, always remember. Do not inline a Python script in a Nix file. Do not inline a C program in a Nix file. A build-phase string must not carry a Python program body or a C program body. Renaming a `.py` file, hiding that text in `printf` or `cat`, or stuffing the same text into a patch is the same violation. Use an existing Rust tool, or change the build so the missing program is not invoked. Do not add a package whose name contains python. A Nix file we own must not carry a Meson program body. That includes meson.build text, a muon rewrite, a dependency() method sentence, an install_headers rewrite, or a PKG_CONFIG_PATH prepend whose purpose is to patch a Meson lookup. Hiding that text by rename, printf, cat, or a patch is the same forbid. Upstream packages may still be built by their own upstream build system. Our Nix files do not contain that program text. Operator 2026-11-08 stopped the Meson-in-Nix and C-in-Nix patching line. See also `AGENTS.md` section *No Python script and no C program inside Nix (operator 2026-11-08)*. |
| **systemd meson.build may drop python3 (operator 2026-11-20)** | Operator direction 2026-11-20 allows a change to systemd's meson.build on this mail host. The change exists only to remove the required python3 plus jinja2 find_installation and to call minijinja for the templates that script rendered. This is not permission to rebind python3, to disable systemd or logind, or to paste a Meson program body for any other package. Top-level python3, python, and python3Minimal stay throws. Do not rebind them. Do not restore systemdMesonPython. python3 stays refused. glibc's python3Minimal in `nix/glibc-header-gen-overlay.nix` stays. The glibc 2.44 Makerules recipes that ran python3 on scripts/gen-as-const.py now call the Rust program surmount-glibc-gen-as-const. The crate is crates/surmount-glibc-gen-as-const. The overlay edit is nix/glibc-header-gen-overlay.nix. The 32 tests in that crate have not been executed, because horizon must not run cargo test and surmount-1 was building Determinate Nix. python3Minimal stays on the glibc native build inputs because configure.ac and locale/gen-translit.py still need an interpreter. Top-level python3Minimal stays a throw. This is not a claim that the mail host has no Python left. logind stays enabled. Do not disable systemd, networking, sshd, journald, PAM, or nix-daemon. Every other package still must not carry a Meson program body in a Nix file we own. The row above still forbids that. This row does not weaken that forbid. See also `AGENTS.md` section *systemd meson.build may drop python3 (operator 2026-11-20)*. |
| **Python-free systemd FDO `.note.dlopen` RUNPATH walker** | Stock auto-patchelf is a Python script and stays off (`dontAutoPatchelf = true`). `surmount-systemd-dlopen-runpath` walks FDO `.note.dlopen` notes (`n_type` `0x407c0c0a`, name `FDO`) and writes `DT_RUNPATH` so `dlopen` sonames resolve. `--require-soname libpam.so.0` is only for full systemd (`pname` `systemd`). `--require-soname libkmod.so.2` stays on systemd, systemdMinimal, and systemdLibs. `boot.initrd.systemd.package` is unset, so the initrd uses `config.systemd.package` (full systemd). Dry-run fails if the built initrd image is larger than 48 MB (baseline 23.9 MB). If that gate trips, the fallback is `boot.initrd.systemd.package = pkgs.systemdMinimal` (or tighter initrd copy rules). Changing systemdMinimal notes alone would not shrink an initrd built from full systemd. See also [packages-and-forks.md](packages-and-forks.md). |
| **glibc Makerules call surmount-glibc-gen-as-const** | The glibc 2.44 Makerules recipes that ran python3 on scripts/gen-as-const.py now call the Rust program surmount-glibc-gen-as-const. The crate is crates/surmount-glibc-gen-as-const. The overlay edit is nix/glibc-header-gen-overlay.nix. The 32 tests in that crate have not been executed, because horizon must not run cargo test and surmount-1 was building Determinate Nix. python3Minimal stays on the glibc native build inputs because configure.ac and locale/gen-translit.py still need an interpreter. Top-level python3Minimal stays a throw. This is not a claim that the mail host has no Python left. See also `AGENTS.md` section *systemd meson.build may drop python3 (operator 2026-11-20)* and section *Parallel dry-run, niceness stays (operator 2026-11-25)*. |
| **No nginx product edge** | In-tree nginx is **transitional-to-delete**. Target **first-party Axum** HTTPS edge. [EDGE_AND_TLS.md](EDGE_AND_TLS.md). |
| **No Cloudflare products** | Direct-to-VPS path required. CF Research blog posts may be **cited for learning** only. No orange-cloud, Workers, Tunnel, CF WAF, CF Access as critical path. |
| **Git index: stage a new file only** | The index is how the operator tracks agent work. `git add -- <path>` is allowed only for a path git does not track yet. If several new files are required, stage each new path and nothing else. Do not `git add .`. Do not stage modifications of files that are already tracked. Do not unstage, restore, or reset (`git restore --staged`, `git reset`, `git rm --cached`). Do not commit. Do not push. Do not "clean up" the index. Finding a staged tree is not a reason to unstage. Operator 2026-08-28 stop-touching-Git does not cancel the 2026-11-18 new-file carve-out. See also `AGENTS.md` section *New file git add, and the builder is back (operator 2026-11-18)* and host `~/.grok/AGENTS.md`. |
| **Test and deploy procedure** | 2026-10-12: the update, audit, test, and switch command block is [TEST-AND-DEPLOY.md](TEST-AND-DEPLOY.md) section *Update, audit, test, and switch*. `nix flake update`, then `cargo update`, then `just audit-remote`, `just check-remote`, `just check-heavy`, `just deploy-dry-run`, `just btop`, `just deploy`. No `just` recipe for the first two. 2026-10-05: `just publish` is the static-site command. 2026-12-11: Standing `just deploy` law is the four-step pipeline under *Unified just deploy and just deploy-dry-run (operator 2026-12-11)* and *Four-step just deploy pipeline (operator 2026-12-11)*. Laptop `nix run .#deploy` is the old miss, not current recipe law. Agents must not run `just deploy`. Agents may run `just deploy-dry-run` with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1. `just deploy-host` without `--dry-run` runs surmount-deploy-host and activates the host. That is a different real switch. Agents must not run either. `just deploy-host` has no default target. 2026-09-20: [TEST-AND-DEPLOY.md](TEST-AND-DEPLOY.md). Agent runs named eval, `just check-remote`, and the dry-run. Operator does not run those to find errors. Operator runs a real switch with Eternal Terminal open. See also `AGENTS.md` Deploy dry-run is agent work. |
| **Do not stop before a passing dry-run (operator 2026-11-09)** | Never stop until just deploy-dry-run exits 0. The operator will not run just deploy until that dry-run passes. Stopping to ask the operator to deploy, or ending the task before a green dry-run, wastes the operator's time. The agent runs the dry-run. Agents must not run `just deploy`. Agents may run `just deploy-dry-run` with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1. Standing `just deploy` law is the four-step pipeline under *Unified just deploy and just deploy-dry-run (operator 2026-12-11)* and *Four-step just deploy pipeline (operator 2026-12-11)*. Laptop `nix run .#deploy` is the old miss, not current recipe law. `just deploy-host` without `--dry-run` runs surmount-deploy-host and activates the host. That is a different real switch. Agents must not run either. `just deploy-host -- --dry-run` stays the dry-run. See *A green dry-run is not a successful deploy (operator 2026-11-25)*. See also `AGENTS.md` section *Do not stop before a passing dry-run (operator 2026-11-09)*. |
| **A green dry-run is not a successful deploy (operator 2026-11-25)** | Operator direction 2026-11-25. A green `just deploy-dry-run` is not evidence that `just deploy` will succeed. They are different programs. `just deploy-dry-run` builds the closure and does not switch. `just deploy` copies with deploy-rs and activates. Activation can stop network units, drop SSH, and leave a generation that fails the next boot. Agents do not run `just deploy` to discover those failures. The 2026-11-25 override that said to keep running `just deploy` until it worked is withdrawn. If a real deploy fails, the operator rolls it back and the dry-run was incomplete. The next work is to make the dry-run fail on that same class of problem. Do not resume a deploy-until-green loop. The row *Do not stop before a passing dry-run (operator 2026-11-09)* stays. This row does not weaken it. See also `AGENTS.md` section *A green dry-run is not a successful deploy (operator 2026-11-25)*. |
| **Dry-runs expose flaws and compile in parallel (operator 2026-11-25)** | Operator 2026-11-25, always remember. A dry-run has to expose real flaws in the software. A green `just deploy-dry-run` is still not a successful `just deploy`. The dry-run must not be slow. Compilation has to run in parallel. A job cap is not a parallel build. `nix.conf`, `--max-jobs`, `--cores`, `MAKEFLAGS`, `NIX_BUILD_CORES`, and `CARGO_BUILD_JOBS` are settings. The proof is a live process list on surmount-1 with several compilers running at the same time (`rustc`, `cc1`, `cc1plus`, or ninja workers) and a busy-CPU count from that same turn. The maximum is 32. Do not go above 32. scram stays. Do not add naive shell scripts for this work. Use idiomatic Nix flakes and Rust tooling. No Python program. No handwritten C. No Meson program body in a Nix file we own. The existing systemd meson exception stays only for systemd. Audit every dependency and every transitive dependency for CVEs. Supply-chain attacks are in scope. A test-only crate is in scope. Do not add an ignore to silence an advisory, except the single operator exception RUSTSEC-2024-0436 (paste via leptos; 2026-12-15 15:10; https://github.com/leptos-rs/leptos/issues/3685). `cargo update` and `cargo audit` stay one pair. The audit command remains `just audit-remote` on surmount-1. Menhera was removed on 2026-12-10 (operator); cargo reads the crates.io index, which is adversarial, until an evidence-based vendoring and malware-scanning process replaces it. See the heading *Dry-runs expose flaws and compile in parallel (operator 2026-11-25)*. See also `AGENTS.md` section *Dry-runs expose flaws and compile in parallel (operator 2026-11-25)*. |
| **Parallel dry-run, niceness stays (operator 2026-11-25)** | Operator 2026-11-25. surmount-1 builds stay maximally nice: `nice -n 19` and idle ionice. Removing niceness does not make a one-core build faster. Niceness stays so mail stays ahead when the build is actually wide. The width is 32. surmount-1 has 64 cores. 32 is the cap. scram stays. A flag, a `nix.conf` line, or `eval-cores` is not a parallel build. The proof is a process list during the compile with more than one of rustc, cc1, cc1plus, or ninja, and a busy-CPU count from that same sample. Horizon `just deploy-dry-run` follows the four-step pipeline under *Unified just deploy and just deploy-dry-run (operator 2026-12-11)* and *Four-step just deploy pipeline (operator 2026-12-11)*. It is not laptop `nix run .#deploy-dry-run`. It must not lead with a second `nix-instantiate` of the mail-host config. The checks in `tests/dry-run-reveals-deploy.nix` fail that build from inside the Nix graph. A green dry-run is not a successful `just deploy`. The dry-run Nix is pinned Determinate Nix 3.11.1 or later. `eval-cores` is 32, not 0. Their parallel-eval page lists search, flake check, flake show, and `nix eval --json`. It does not claim `nix build` of one NixOS configuration is parallel. Quote `nix --version` and the busy-CPU count during eval. See [Determinate Nix parallel eval](https://docs.determinate.systems/determinate-nix/parallel-eval) (accessed: 2026-11-25). No new shell scripts are added for this work. The work uses Rust and Nix. No new handwritten C is added. Every Python use is replaced with Rust or an existing maintained C tool. If neither exists, stop and name the program. The glibc 2.44 Makerules recipes that ran python3 on scripts/gen-as-const.py now call the Rust program surmount-glibc-gen-as-const. The crate is crates/surmount-glibc-gen-as-const. The overlay edit is nix/glibc-header-gen-overlay.nix. The 32 tests in that crate have not been executed, because horizon must not run cargo test and surmount-1 was building Determinate Nix. python3Minimal stays on the glibc native build inputs because configure.ac and locale/gen-translit.py still need an interpreter. Top-level python3Minimal stays a throw. This is not a claim that the mail host has no Python left. The only cargo-audit ignore is RUSTSEC-2024-0436 (paste via leptos; operator 2026-12-15 15:10; https://github.com/leptos-rs/leptos/issues/3685). Heapless IDs are not ignored. Transitive crates count. `just audit-remote` is the command. `--deny warnings` stays. See the heading *Parallel dry-run, niceness stays (operator 2026-11-25)*. See also `AGENTS.md` section *Parallel dry-run, niceness stays (operator 2026-11-25)*. |
| **Rebuilds must hit the cache (operator 2026-11-09)** | A later dry-run must not recompile a derivation that a previous dry-run already built, unless an input that derivation depends on actually changed. If the same package builds again with no input change, the cache is broken and that is a bug to fix. Do not treat a full rebuild of an unchanged package as normal. See also `AGENTS.md` section *Rebuilds must hit the cache (operator 2026-11-09)*. |
| **Trim dependencies to this host (operator 2026-11-09)** | Drop dependencies the mail host configuration does not need. The machine is surmount-1. Keep what that configuration uses. Do not add a package only because nixpkgs pulls it by default. See also `AGENTS.md` section *Trim dependencies to this host (operator 2026-11-09)*. |
| **GitHub tracking and git-flow (operator 2026-09-08)** | Same-turn GitHub issue on plan Approve (plan text, no secrets). Same-turn GitHub issue on operator bug reports, with screenshots attached. Agents never GPG-sign and never push. After the operator signs and pushes the feature branch, the agent opens the PR describing the work. Collaborating git uses git-flow `feature/<slug>` and `bugfix/<slug>` branches, not a pile on `main`. See also `AGENTS.md` and host `~/.grok/AGENTS.md`. |
| **Leftovers: complete sentences, none already done** | Operator 2026-08-28: every numbered leftover is a complete sentence. Do not re-list work the screenshot or live host already shows is done. See also host `~/.grok/AGENTS.md`. |
| **Prove the operator gate** | Operator 2026-09-02: do not list a step as operator residual without evidence the agent cannot do it (secrets, standing forbid of the real `just deploy` switch, hypervisor, Namecheap hosted DNSSEC Status click). Agents may run one `just check-remote` at a time. The real switch `just deploy` is operator-owned. Agents must not run `just deploy`. Agents may run `just deploy-dry-run` with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1. Standing `just deploy` law is the four-step pipeline under *Unified just deploy and just deploy-dry-run (operator 2026-12-11)* and *Four-step just deploy pipeline (operator 2026-12-11)*. Laptop `nix run .#deploy` is the old miss, not current recipe law. `just deploy-host` without `--dry-run` runs surmount-deploy-host and activates the host. That is a different real switch. Agents must not run either. `just deploy-dry-run` follows that four-step pipeline. `just deploy-host -- --dry-run` stays the dry-run. `just deploy-host` has no default target. Host-local enable is agent work. Using the TUI is the product, not leftover. Operator 2026-09-07: if horizon already has Namecheap env files, `just laptop-renew-cert` is agent work for a DNS-01 issue from horizon. That recipe is not required for the certificate to keep renewing. surmount-1 renews the Let's Encrypt production certificate with HTTP-01. horizon does not have to stay online for that renewal. See also `AGENTS.md`. |
| **Operator-facing chat is CATE** | Operator 2026-09-07: Concise American Technical English ([0005_CATE.md](https://github.com/SurmountSystems/specs/blob/main/0005_CATE.md), accessed: 2026-09-07). Do **not** say **production leaf**. Say the Let's Encrypt certificate this host presents, and the names on that certificate. See also `AGENTS.md`. |
| **Eval then deploy dry-run before asking to switch** | Operator 2026-09-02: before any sentence that asks the operator to deploy or switch, agents must have run (a) local Nix eval that does **not** rustc on this laptop (`tests/module-eval.nix` / named flake eval) and (b) `just deploy-dry-run` (explicit equivalent `just deploy-host -- --dry-run`), and must report those results. Narrows 2026-08-25: dry-run is required agent work. Agents must not run `just deploy`. Agents may run `just deploy-dry-run` with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1. Standing `just deploy` law is the four-step pipeline under *Unified just deploy and just deploy-dry-run (operator 2026-12-11)* and *Four-step just deploy pipeline (operator 2026-12-11)*. Laptop `nix run .#deploy` is the old miss, not current recipe law. `just deploy-host` without `--dry-run` runs surmount-deploy-host and activates the host. That is a different real switch. Agents must not run either. `just deploy-dry-run` follows that four-step pipeline. `just deploy-host -- --dry-run` stays the dry-run. `just deploy-host` has no default target. Laptop cargo and `BUILD_LOCAL` stay forbidden. See also `AGENTS.md`. |
| **"Always remember" = reference** | Operator 2026-08-27: when they say **always remember**, write it in **AGENTS.md and this table in the same turn**. Chat-only does not survive compaction. One file does not survive attention dilution. |
| **Finish check-remote then dry-run then switch** | Operator 2026-08-27: after a guest reboot or RAM scare, do **not** tell the operator to wait. Leftover stays `just check-remote`, then `just deploy-dry-run`, then the real `just deploy` switch unless they said stop. Agents never reboot. Agents may run one `just check-remote` at a time, plus eval and the dry-run (2026-09-02). Agents must not run `just deploy`. Agents may run `just deploy-dry-run` with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1. Standing `just deploy` law is the four-step pipeline under *Unified just deploy and just deploy-dry-run (operator 2026-12-11)* and *Four-step just deploy pipeline (operator 2026-12-11)*. Laptop `nix run .#deploy` is the old miss, not current recipe law. `just deploy-host` without `--dry-run` runs surmount-deploy-host and activates the host. That is a different real switch. Agents must not run either. `just deploy-dry-run` follows that four-step pipeline. `just deploy-host -- --dry-run` stays the dry-run. `just deploy-host` has no default target. |
| **Forks** | Agents never touch `SurmountSystems/*` fork git unless the operator **explicitly** orders that work. Stalwart fork consume: flake input. PQConnect Nix work on sibling repo stays **unstaged for human** commit. |
| **Cargo update and cargo audit are one pair** | Operator 2026-10-10: do not run `cargo update` without an audit of that new lock. Do not run `cargo audit` / `just audit-remote` on a lock that was not just updated, unless a significant amount of time has passed since the last pair. Do not invent a day count. A few days is not that gap. Menhera was removed on 2026-12-10; cargo reads the crates.io index until an evidence-based vendoring and malware-scanning process replaces it. The laptop-cargo forbid still covers tests, clippy, and rustc. It does not split this pair or hand `cargo update` back. See also `AGENTS.md`. |
| **Horizon is not a remote builder (operator 2026-12-13)** | Operator 2026-12-13, always remember. **horizon** is this laptop: the machine this session is running on. It is not a remote builder. Never call horizon remote. Never treat horizon as ssh-ng, as a Nix builder, or as the vendor-store host. **surmount-1** is the mail host and the only allowed remote Nix builder. Do not run `just vendor`, `just check-remote`, `just audit-remote`, `nix build`, or cargo/rustc on horizon. Horizon Nix is `--option builders ''` pure eval only. Vendor `--store` is `/mnt/hdd/projects/server/vendor/nix-store` on surmount-1. Horizon has no `vendor/` tree in this checkout and must not grow one. A horizon `just check-remote` was killed. Do not restart it on horizon. SSH to surmount-1 for checks, vendor, audit, and dry-run builds. See also `AGENTS.md` section *Horizon is not a remote builder (operator 2026-12-13)*. |
| **Bus relay on surmount-2 (2026-12-20)** | Host-local overlay on horizon sets `busRelay.enable = true` for surmount-2. Git flake eval of `nixosConfigurations.surmount-2` has `busRelay.enable == false`. The option exists after Wire-2 imports the module list. Overlay turns it on. Server route and Grok OSS slot are `sessionTitle`-only. Comment shape `{ sessionTitle = "Grok OSS"; url = "https://..."; }`. Do not invent a URL. Do not set `sessionId` on that Grok OSS route. Key file is `root:root` mode `0400`. Missing file, wrong owner, or mode not `0400` fail closed. Named tests include mode `0644`. Absent unit skips. Same class as bootloader and unit preflights. Dry-run fail-closed via `bus_relay_key_preflight`. `services.surmount-bus-relay` is enabled when `config.surmount.busRelay.enable` is true (`enabled = relay.enable`). The relay can enable with `surmount.enable = false`. Overlay keeps `users.users.nixbuilder.openssh.authorizedKeys.keyFiles = [ ./nixbuilder.pub ];`. `just deploy-dry-run surmount-2` is operator residual, not agent-run. Living doc: [bus-relay.md](bus-relay.md). |
| **Bus relay init-key (2026-12-22)** | Root command `surmount-bus-relay init-key --path <path> [--force]` mints 32 CSPRNG bytes as 64 lowercase hex through `install_key`. `rotate-key` stays stdin-only. No systemd oneshot writes a key on enable. `check-key-file` stays fail-closed until the file exists as a regular file, `root:root` mode `0400`. HMAC-SHA256 is RFC 2104 / RFC 4231 over `"<unix>.<raw_body>"` in `X-Grok-Oss-Signature`. Outbound HTTPS is reqwest -> tokio-rustls -> rustls -> aws-lc-rs. Directory modes: `/var/lib/surmount` `0755`, `/var/lib/surmount/secrets` `0700`. Unit reads the key only through systemd `LoadCredential=webhook-key:<path>`. Entropy is Linux kernel ChaCha20 CSPRNG via `getrandom(2)`, seeded by hardware TPM RNG `tpm-rng-0` on surmount-2. Libraries: hmac, sha2, getrandom, reqwest, rustls, aws-lc-rs. Living doc: [bus-relay.md](bus-relay.md). |
| **rustc-floor provenance (2026-12-22)** | FLOOR_VERSION and RUSTC_FLOOR_VERSION are 1.101.0. Compilers are official dist rustc 1.101.0 wrapRustcWith. Host nixpkgs has wrapRustcWith (the function), not a rustc-wrapper attr. Workspace rust-version is 1.101.0. dest PATH `/run/current-system/sw/bin` is still cargo 1.100.1 / rustc 1.100.1 until host switch. A green dest cargo is not a successful deploy. Agents must not run `just deploy`. nixpkgs-rust `90fcc98f209dfeaaa598e945beb07f767fb5a383` stays for non-compiler attrs. Lean 4.37.1 stays. See the heading *rustc-floor provenance (2026-12-22)*. |
| **Dest daemon 80 jobs, dest client 0, dest floor 32 (operator 2026-12-22)** | Dest is surmount-2. Dest daemon jobs are 80. `types.ints.positive` rejects 0. Dest uses 80, not option-type 0. Dest client is `--option builders '' --option max-jobs 0 --option cores 0`. mail-vps stays 32 jobs. Dest scram floor is 32 GiB (`availFloorGiB` 32). mail-vps floor stays 16. Dest extra-system-features lists `gccarch-x86-64-v3` and `gccarch-x86-64-v4` (L2-C owns gccarch product). Dest-eval gate is one dest command: `nix --option builders '' --option max-jobs 0 --option cores 0 build .#checks.x86_64-linux.dest-eval-contracts`. The justfile recipe is L2-A. Do not dest-eval `module-eval-contract` separately. Do not tell agents to run eight sequential `nix eval --raw --file`. Vendor "Keep one vendor Nix client" stays. Dest Nix clients may overlap. See also `AGENTS.md` section *Dest daemon 80 jobs, dest client 0, dest floor 32 (operator 2026-12-22)* and *Dest per-machine Nix store signing (operator 2026-12-24)*. |
| **Dest per-machine Nix store signing (operator 2026-12-24)** | Dest is surmount-2. Dest nix-daemon may set `secret-key-files` to the dest host path `/var/lib/surmount/secrets/surmount-builder-2.sec`. That file is a per-machine Nix store signing key. Generate it on dest. Never copy it to horizon. Never copy it to surmount-1. Never put it in git or `/nix/store`. Horizon deploy wrap still never sets `secret-key-files`. surmount-1 nix-daemon still never sets `secret-key-files`. Horizon still signs with `~/.ssh/surmount-builder-1.nix-signing.sec` via `nix store sign`. Do not tell agents to copy the dest secret to horizon. Do not tell agents to set `secret-key-files` on mail-vps. Do not weaken wrap dest-contract `never secret-key-files` in `tests/dry-run-reveals-deploy.nix`. Bus-relay still has no systemd oneshot that writes the webhook HMAC. This pin is dest-only signing law. See also `AGENTS.md` section *Dest per-machine Nix store signing (operator 2026-12-24)*. |
| **Dest 4x1.5T SSD layout (2026-12-24)** | Dest is surmount-2. Four 1.5T SSDs: sda dest /nix, sde dest /mnt/hdd, sdc unused home+srv pool, sdd unused var+tmp pool. sdf dest root stays. sdb dest spare never format. Public dest without overlay does not mount /mnt/surmount-home, /home bind, /mnt/surmount-var, or /var bind. Do not add live fileSystems for unformatted disks. Dest-eval token `surmount-2-ssd-layout-ok`. Do not dual-pin AGENTS.md. See the heading *Dest 4x1.5T SSD layout (2026-12-24)*. |
| **Source-only transfer, fetch in the vendor tree (operator 2026-11-16)** | When testing, transfer only source from horizon to surmount-1. Vendor and fetch dependencies only in the vendor tree, checkout `/mnt/hdd/projects/server`. Do not upload `vendor/`, `target/`, the cargo registry, or a Nix store from horizon. The builder's network fetches dependencies onto that disk. Horizon `cargo update` writes the lock only. Builds, audits, and tests run on surmount-1. `just check-remote` and `nix build` on horizon are the laptop Nix client. That client copies the closure back and uses horizon's network. Do not run them for this mail-host check. SSH to surmount-1 and run the build there. The SSH channel carries the log, not the store. Dependencies are fetched by surmount-1 onto `/mnt/hdd`. See also `AGENTS.md` section *Source-only transfer, fetch in the vendor tree (operator 2026-11-16)*. |
| **Vendored builds in the vendor tree, and 32 jobs (operator 2026-11-16)** | Builds for this repo run on surmount-1 from the vendor tree. The checkout is `/mnt/hdd/projects/server`. The Nix store for those builds is `/mnt/hdd/projects/server/vendor/nix-store`. Flake inputs are `/mnt/hdd/projects/server/vendor/inputs`. Fixed-output sources are `/mnt/hdd/projects/server/vendor/sources`. Do not download a NixOS channel tarball for this work. Do not run `just check-remote` or `nix build` on horizon. Horizon copies source only. surmount-1 has 64 cores. The Nix invocation is `--max-jobs 32 --cores 32`. That cap is safe while the scram service protects the guest from running out of memory. Do not drop below 32 for this build. Do not raise it above 32. scram stays. Do not weaken scram to buy more jobs. Watch for a step that is running one job when the tool accepts a job count. Raise that step to 32. That applies to this repo's build on surmount-1. The main session is L1. L1 spawns an L2. The L2 spawns an L3 for the reads, the remote checks, and the edits. L1 does not do that work. Carry out the operator's instruction. Do not debate it in chat. See also `AGENTS.md` section *Vendored builds in the vendor tree, and 32 jobs (operator 2026-11-16)*. |
| **make, ninja, and cargo job counts are 32 (operator 2026-11-16)** | make, ninja, and cargo job counts for this repo's builds on surmount-1 are 32. Set MAKEFLAGS, NIX_BUILD_CORES, and CARGO_BUILD_JOBS to 32. 32 is the parallel setting for every tool on surmount-1 that accepts a job count. It is not only the Nix flags --max-jobs 32 and --cores 32. A build that is running one compile at a time is the miss. Raise that step to 32. Do not raise any of them above 32. See the heading *Vendored builds in the vendor tree, and 32 jobs (operator 2026-11-16)*. See also `AGENTS.md` section *Vendored builds in the vendor tree, and 32 jobs (operator 2026-11-16)*. |
| **Measure busy CPUs before saying 32 cores are in use (operator 2026-11-17)** | The nix.conf cap is not utilization. The measurement rule is under *Vendored builds in the vendor tree, and 32 jobs (operator 2026-11-16)* in this file. See also `AGENTS.md` section *Vendored builds in the vendor tree, and 32 jobs (operator 2026-11-16)*. |
| **Vendor tree, NVMe stays the live store (operator 2026-12-06)** | Operator 2026-12-06, always remember. Vendor, fetch, audit, and dry-run work uses `/mnt/hdd/projects/server/vendor/nix-store`. The default `/nix/store` on surmount-1 is NVMe. Filling that live store during this pass is a bug. `just vendor`, `just audit-remote`, and `just deploy-dry-run` on surmount-1 for this pass pass the vendor `--store`, or the recipe equivalent. Leaving `NIX_STORE` unset is a miss. The flake ref `path:/mnt/hdd/projects/server` is forbidden, because that copy lands `vendor/nix-store` onto NVMe. WIDTH_EVAL copies the vendor `vendor/nix-store` onto NVMe when that flake ref is used. Do not use `path:/mnt/hdd/projects/server`. As versions update, run the Nix pin check (inner 2.36.0, official dist rustc 1.101.0 wrapRustcWith, and rustc 1.100.1 at nixpkgs-rust `90fcc98f209dfeaaa598e945beb07f767fb5a383` for non-compiler attrs), then the cargo update plus `just audit-remote` pair, then vendor. Build or run the vendor-store helper before starting that Nix client. Do not print guest disk capacity, SKU, RAM, or IPs. Use% of `/` versus `/mnt/hdd` is allowed as evidence. This subsection does not license real `just deploy`. This subsection does not license a second vendor Nix client. This subsection is additive. The sections *Source-only transfer, fetch in the vendor tree (operator 2026-11-16)* and *Vendored builds in the vendor tree, and 32 jobs (operator 2026-11-16)* stay. See the heading *Vendor tree, NVMe stays the live store (operator 2026-12-06)*. See also `AGENTS.md`. |
| **Laptop dry-run must not copy unsigned vendor store (operator 2026-12-07)** | Operator 2026-12-07 unique remaining: `cannot add path '/nix/store/4w7i8bjhf4kmfbf54ll9ch42gzyjw962-cargo-1.100.1' because it lacks a signature by a trusted key`. `just deploy-dry-run` / `nix run .#deploy-dry-run` on horizon must not realize crane-built `surmount-deploy-host` / `surmount-just-recipe-apps` in a way that copies vendor or ssh-ng unsigned cargo onto laptop `/nix/store`. Vendor `--store` on surmount-1 is the product path. Do not set `require-sigs` false. Do not weaken substituter trust. A green vendor dry-run is not a successful `just deploy`. See also `AGENTS.md` section *Laptop dry-run must not copy unsigned vendor store (operator 2026-12-07)*. |
| **Dry-run must fail deploy-rs horizon-copy unsigned-cargo class (operator 2026-12-08)** | Operator 2026-12-08 unique remaining of the old laptop recipe `just deploy` (`nix run .#deploy`) after a green vendor `surmount-deploy-host --dry-run`. That laptop path is the old miss, not current recipe law: `cannot add path '/nix/store/4w7i8bjhf4kmfbf54ll9ch42gzyjw962-cargo-1.100.1' because it lacks a signature by a trusted key` then `Cannot build '/nix/store/ndh915n4qfqpj12fbk3a2s2lxqgisd9j-auditable-cargo-1.100.1.drv'. Reason: builder failed with exit code 1`. That class includes laptop realize of deploy-rs against rustc 1.85.0 / glibc 2.40-66, fetching from the binary cache onto horizon `/nix/store` (python3-minimal-3.12.9 / python3.14), then copying bootstrap `.drv` paths to `ssh-ng://nixbuilder@surmount-1`. Horizon `apps.deploy` and `apps.deploy-dry-run` must not realize deploy-rs as a laptop Nix client. Vendor-only `apps.deploy-rs-switch` is `nix/deploy-app.nix`. Standing `just deploy` and `just deploy-dry-run` follow the four-step pipeline under *Unified just deploy and just deploy-dry-run (operator 2026-12-11)* and *Four-step just deploy pipeline (operator 2026-12-11)*. Agents must not run `just deploy`. A green vendor `surmount-deploy-host --dry-run` is not proof `just deploy` will succeed. The dry-run must fail this deploy-rs / horizon-copy / unsigned-cargo class. Do not set `require-sigs` false. See also `AGENTS.md` section *Dry-run must fail deploy-rs horizon-copy unsigned-cargo class (operator 2026-12-08)*. |
| **just deploy and just deploy-dry-run are the same vendor client (operator 2026-12-08)** | Vendor dry-run of a different client is not evidence that `just deploy` is safe. `just deploy` and `just deploy-dry-run` share the four-step pipeline under *Unified just deploy and just deploy-dry-run (operator 2026-12-11)* and *Four-step just deploy pipeline (operator 2026-12-11)*. The last-step difference is deploy-rs `--dry-activate` versus a real switch. Agents must not run `just deploy`. Agents may run `just deploy-dry-run` with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1. Horizon justfile recipes must not be laptop `nix run .#deploy` or `nix run .#deploy-dry-run`. See also `AGENTS.md` section *just deploy and just deploy-dry-run are the same vendor client (operator 2026-12-08)*. |
| **Vendor helper is justfile thin SSH plus vendor nix --store run .#deploy-rs-switch (operator 2026-12-09)** | Realize for `apps.deploy-rs-switch` belongs in `nix/deploy-app.nix`. It is not `.grok-scratch`. It is not naive `script/vendor-deploy.sh`. Standing `just deploy` and `just deploy-dry-run` follow the four-step pipeline under *Unified just deploy and just deploy-dry-run (operator 2026-12-11)* and *Four-step just deploy pipeline (operator 2026-12-11)*. They are not thin SSH to vendor `nix run .#deploy-rs-switch`. 32 jobs, nice 19, idle ionice. Forbidden `path:/mnt/hdd/projects/server`. Do not nest `run .#deploy-dry-run`. Do not set `require-sigs` false. Agents must not run `just deploy`. Agents may run `just deploy-dry-run` with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1. See also `AGENTS.md` section *Vendor helper is justfile thin SSH plus vendor nix --store run .#deploy-rs-switch (operator 2026-12-09)*. |
| **Bound child Nix uses vendor state (operator 2026-12-11)** | When `nix run --store <vendor> .#deploy-rs-switch` has already bound vendor files over `/nix/store`, child Nix must pass `--store local?store=/nix/store&state=<vendor>/nix/var/nix` so the vendor DB at `<vendor>/nix/var/nix/db/db.sqlite` is used. Nested `--store <vendor>` stays skipped when bound (chown recapture 2026-12-08). When unbound, keep `--store "$extra"`. The same `store_args` from `nix/deploy-app.nix` is used at store sign, child nix, and nix-instantiate. Do not talk to the live daemon. Vendor store path: `/mnt/hdd/projects/server/vendor/nix-store`. See also `AGENTS.md` section *Bound child Nix uses vendor state (operator 2026-12-11)*. |
| **Unified just deploy and just deploy-dry-run (operator 2026-12-11)** | `just deploy` and `just deploy-dry-run` share one pipeline. The only last-step difference is deploy-rs `--dry-activate` versus a real switch. They are not thin SSH to vendor `nix run .#deploy-rs-switch`. Standing law is *Four-step just deploy pipeline (operator 2026-12-11)* and `AGENTS.md` section *Unified just deploy and just deploy-dry-run (operator 2026-12-11)*. See also `AGENTS.md` section *Unified just deploy and just deploy-dry-run (operator 2026-12-11)*. |
| **Four-step just deploy pipeline (operator 2026-12-11)** | The vendor store on surmount-1 is the build store for `deploy.nodes.mail-vps.profiles.system.path`. That path is the activatable profile, not the toplevel. Horizon signs with `~/.ssh/surmount-builder-1.nix-signing.sec` (optional override `SURMOUNT_BUILDER_SECRET_KEY_FILE`) via `nix store sign --store ssh-ng://root@surmount-1?remote-store=<vendor>`. That command uses `NIX_SSHOPTS` and does not use ForwardAgent. The private key never lives on surmount-1. `--to daemon` on surmount-1 imports the signed closure. `extra-trusted-public-keys` adds `surmount-builder-1` only when live `nix config show trusted-public-keys` lacks that key. `require-sigs` stays true. Then horizon runs deploy-rs from the flake input with `--skip-checks --remote-build`. The pipeline asserts that the evaluated profile path equals the built activatable path. `just deploy-copy-rehearsal` runs before `--to daemon`. Dry-run writes live `/nix/store` and does not switch `/nix/var/nix/profiles/system`, `/run/current-system`, or services. Horizon exact-syncs `~/.local/share/surmount/host-local` onto `/root/surmount-server/host-local`. That copy must not leave stray files. That destination is never `/mnt/hdd/projects/server/host-local`. Agents must not run `just deploy`. Agents may run `just deploy-dry-run` with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1. Do not hardcode `/home/hunter`. Keep one vendor Nix client. Say vendor. See also `AGENTS.md` section *Unified just deploy and just deploy-dry-run (operator 2026-12-11)*. |
| **sqlite checkPhase runs; walsetlk is excluded (operator 2026-12-14)** | Operator 2026-12-14 supersedes the 2026-12-09 `doCheck = false` switch in this worktree. sqlite 3.54.1 keeps `doCheck = true`. The rest of `testrunner.tcl mdevtest` runs. Only `walsetlk` is excluded. Overlay `nix/sqlite-walsetlk-check-overlay.nix` sets `doCheck = true`, `TSTRNNR_OPTS=~walsetlk`, `NJOB=32`, and a postPatch early `finish_test; return` so `do_test 3.7` cannot hang. NIX_BUILD_CORES stays 32. Do not skip the whole suite. Do not wait 4.5 hours. See also `AGENTS.md` section *sqlite checkPhase runs; walsetlk is excluded (operator 2026-12-14)*. |
| **cargo-llvm-cov checkPhase skips only issue520 and real1 (2026-12-22)** | cargo-llvm-cov stays on surmount-2. Official dist rustc 1.101.0 wrapRustcWith is the crate compiler. nixpkgs-rust `90fcc98f209dfeaaa598e945beb07f767fb5a383` stays for non-compiler attrs (that channel's rustc is still 1.100.1). Overlay `nix/cargo-llvm-cov-check-overlay.nix` keeps `doCheck = true` and appends `--skip=issue520` and `--skip=real1` onto `(old.checkFlags or [])`. Those two tests are fixture-only on rustc 1.101.0 / Cargo v2. Do not skip the whole suite. Do not edit `hosts/surmount-2/configuration.nix`. |
| **btop 1.4.8 paused-terminal overlay (2026-12-22)** | `pkgs.btop` stays 1.4.8. Overlay `nix/btop-paused-terminal-overlay.nix` appends `nix/patches/btop-paused-terminal-stall.patch` (aristocratos/btop commit 66f4335e). A paused terminal does not count toward the 30s runner stall. `modules/btop.nix` stays `pkgs.btop`. |
| **Remote argv stays quoted (operator 2026-12-09)** | The dummy `just-deploy` leak was local `sh` stripping quotes and OpenSSH joining remote argv with spaces. That class hits any remote shell. Keep justfile lines 75 through 82 argv shape. See also `AGENTS.md` section *Remote argv stays quoted (operator 2026-12-09)*. |
| **Stalwart 0.16.27 is an in-place binary swap (operator 2026-12-09)** | Stalwart 0.16.26 to 0.16.27 is an in-place binary swap (`nix/packages/stalwart-mail.nix` version 0.16.27). No store migrate this switch. Stalwart 1.x is a separate future plan. Do not delete, replace, or reimport the live Stalwart data directory. See also `AGENTS.md` section *Stalwart 0.16.27 is an in-place binary swap (operator 2026-12-09)*. |
| **Remaining tracker is GitHub issue 48 (operator 2026-12-09)** | Remaining tracker is GitHub issue 48. Do not mint a second issue. See also `AGENTS.md` section *Remaining tracker is GitHub issue 48 (operator 2026-12-09)*. |
| **sshguard stays default single-address (operator 2026-12-09)** | sshguard stays default single-address. The Operator changes source address. Do not set `IPV4_SUBNET` or `IPV6_SUBNET`. fail2ban stays off. Port 22 stays open. Do not name a VPN product. See also `AGENTS.md` section *sshguard stays default single-address (operator 2026-12-09)*. |
| **deploy-rs --checksigs and wrap fail-closed test -r (operator 2026-12-09)** | deploy-rs `--skip-checks` without `--checksigs` was the unsigned copy path. After the signed `--to daemon` import, horizon deploy-rs from the flake input uses `--skip-checks --remote-build`. That is the standing pipeline under *Unified just deploy and just deploy-dry-run (operator 2026-12-11)* and *Four-step just deploy pipeline (operator 2026-12-11)*. Never wrap-authored `--no-check-sigs`. Never `require-sigs` false. Signing is on horizon with the key at `~/.ssh/surmount-builder-1.nix-signing.sec` (optional override `SURMOUNT_BUILDER_SECRET_KEY_FILE`). The secret key never lives on surmount-1. Path string only. Never a Nix path literal of that file. Never `secret-key-files`. Agents never read the secret. Wrap fail-closed `test -r` of that horizon file before any copy. Horizon wrap and surmount-1 nix-daemon still never `secret-key-files`. Do not weaken wrap dest-contract `never secret-key-files` in `tests/dry-run-reveals-deploy.nix`. Dest nix-daemon is dest-only under *Dest per-machine Nix store signing (operator 2026-12-24)*. Dest-contract must not put `/root/keys` or `SURMOUNT_BUILDER_SECRET_KEY_FILE` on the SSH payload. Throwaway key in a nixbuilder temp dir is for dest-contract only. Vendor bind replaces only `/nix/store`. See also `AGENTS.md` section *deploy-rs --checksigs and wrap fail-closed test -r (operator 2026-12-09)* and *Unified just deploy and just deploy-dry-run (operator 2026-12-11)* and *Dest per-machine Nix store signing (operator 2026-12-24)*. |
| **Secrets are host files; host-local is not secrets (operator 2026-12-09)** | Secrets are host files on surmount-1 referenced by path, never git or `/nix/store` (`modules/secrets.nix`). host-local is private config (hostname, addressing, public SSH keys, one hashed password), not secrets. This plan must not add host-local to horizon's store. Dest signing key custody is dest-only under *Dest per-machine Nix store signing (operator 2026-12-24)*. See also `AGENTS.md` section *Secrets are host files; host-local is not secrets (operator 2026-12-09)*. |
| **Current HEAD is the deploy source (operator 2026-12-13)** | Deploys are `just deploy-dry-run` then real `just deploy` under the four-step pipeline in *Unified just deploy and just deploy-dry-run (operator 2026-12-11)*. Agents must not run `just deploy`. Agents may run `just deploy-dry-run` with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1. A green dry-run is not a successful deploy. Never `path:/mnt/hdd/projects/server`. Remaining tracker is GitHub issue 48. See also `AGENTS.md` section *Current HEAD is the deploy source (operator 2026-12-13)*. |
| **Vendor re-sync ownership gate (operator 2026-12-09)** | Vendor ownership is every path under `/mnt/hdd/projects/server` except pruned `vendor/` and `host-local/`, owned by nixbuilder, so nixbuilder runs git there with no dubious-ownership warning and no `safe.directory`. The Operator never `chown`s `/mnt/hdd/projects` (sibling projects live there). Agents never `chown` or `sudo`. Prune `vendor/` and `host-local/`. Never `chown` either. Never touch either. Agents never touch `vendor/` (the whole tree, not only `vendor/nix-store`). Agents never touch `host-local/`. Do not list host-local names or mtimes. Do not paste host-local contents. Operator-decided deviation from the earlier approved plan: `vendor/` (all of it, not only `vendor/nix-store`) was left root-owned and untouched. `host-local/` was left root-owned and untouched. `target`, `target-deploy-host-tdd`, `.grok-scratch`, and `tmp-argv-rsync` were deleted first. Before any find, the Operator runs `id nixbuilder` and confirms a nixbuilder group exists. List find: `find /mnt/hdd/projects/server \( -path /mnt/hdd/projects/server/vendor -o -path /mnt/hdd/projects/server/host-local \) -prune -o ! -user nixbuilder -print`. Symlink list: `find /mnt/hdd/projects/server \( -path /mnt/hdd/projects/server/vendor -o -path /mnt/hdd/projects/server/host-local \) -prune -o -type l ! -user nixbuilder -printf '%p -> %l\n'`. Hard-link list: `find /mnt/hdd/projects/server \( -path /mnt/hdd/projects/server/vendor -o -path /mnt/hdd/projects/server/host-local \) -prune -o ! -user nixbuilder ! -type d -links +1 -printf '%n %i %p\n'`. Stop and re-plan if anything is outside this checkout's tracked, untracked, or `.git` files; any symlink target outside `/mnt/hdd/projects/server`; the hard-link list prints anything (`chown` would also re-own the same file at a sibling repo's `.git/objects` or the vendor store); or the name list shows `host-local/`, `keys`, `*.sec`, `*.key`, `*.pem`, age or sops key files, or anything copied from `/root`. `hosts.txt` is expected and allowed. Fix find (no follow): `find /mnt/hdd/projects/server \( -path /mnt/hdd/projects/server/vendor -o -path /mnt/hdd/projects/server/host-local \) -prune -o ! -user nixbuilder \( -type l -exec chown -h nixbuilder:nixbuilder {} + \) -o ! -user nixbuilder ! -type l -exec chown nixbuilder:nixbuilder {} + -exec chmod u+rwX {} +`. Directories need user execute: `chmod u+rwX` (capital X). Agent verification as nixbuilder: the list find exits 0 with empty stdout AND empty stderr (both quoted). Quote `stat -c '%n %U:%G %a'` for the repo dir, `.git`, `Cargo.lock`, `Cargo.toml`, and `hosts.txt`. `git -C /mnt/hdd/projects/server status` with no dubious-ownership warning and no `safe.directory`. Vendor re-sync is a horizon `git bundle` of HEAD, vendor `git fetch`, then `git checkout --force --detach` to that HEAD. Before that checkout, save any uncommitted tracked diff under `/home/hunter/.agents/reports/` first and quote that path. Quote untracked names after `git checkout --force --detach`. On the f29be35 re-sync those names are seven named scratch paths plus one dest-contract file that becomes tracked at f29be35 (`crates/surmount-deploy-host/tests/vendor_non_dry_wrap_must_exec_frozen_ssh_and_checksigs.rs`). That dest-contract file never gets `rm`'d. If it is untracked after checkout, stop and re-plan. If any untracked name after checkout is not one of the seven named scratch paths, stop and re-plan. The seven named scratch paths are `target-deploy-host-tdd/`, `.cargo/.global-cache`, `.cargo/.package-cache`, `.cargo/.package-cache-mutate`, `.cargo/git/`, `.cargo/registry/`, and `home/`. Never `rm` `.cargo/` itself. `.cargo/audit.toml` is tracked. After removing the five cache paths, quote `git ls-files .cargo` still showing `.cargo/audit.toml`. `home/` is a stray mirror. Nested `secrets/` and `host-local/` under `home/hunter/Projects/surmount/surmount-server/` are not the real vendor `host-local/`. Before `rm -rf home/`, quote `find home -type f -not -path '*/.git/*' | wc -l` equals 0, and `find home/hunter/Projects/surmount/surmount-server/secrets home/hunter/Projects/surmount/surmount-server/host-local -mindepth 1 | wc -l` equals 0. If either count is not 0, stop and re-plan. Never touch top-level `vendor/` or `host-local/`. Never `git clean`. Never `git clean -x`. Never `chown` or `sudo`. Proofs after re-sync: vendor `git rev-parse HEAD` equals horizon HEAD; `git status --short | wc -l` equals 0; `grep -c '"surmount-builder-1:' hosts/mail-vps/configuration.nix` equals 1 when that line is on HEAD. Never `path:/mnt/hdd/projects/server`. Vendor `--store` stays `/mnt/hdd/projects/server/vendor/nix-store`. Those two meanings stay distinct: never `chown` the whole `vendor/` tree; Nix still uses `vendor/nix-store` as `--store`. One vendor Nix client. Do not start vendor Nix from this reference work. See also `AGENTS.md` section *Vendor re-sync ownership gate (operator 2026-12-09)*. |
| **New file git add, and the builder is back (operator 2026-11-18)** | Operator 2026-11-18, always remember. `git add -- <path>` is allowed for a path git does not track yet. If several new files are required, stage each new path and nothing else. Do not `git add .`. Do not stage modifications of files that are already tracked. Do not unstage, restore, or reset. Do not commit. Do not push. Nix and this repo omit untracked files, and appending a new module to an existing file makes that file grow without bound. Prefer a new file over a bigger file. A finished provider maintenance window is not a reason to avoid the remote builder. The 2026-11-17 SHC window ended 2026-11-18 09:00 UTC. surmount-1 is the builder again. One `just check-remote` at a time. `just deploy` stays operator-owned. Do not invent a new "stay off the guest" order from that old window. See also `AGENTS.md` section *New file git add, and the builder is back (operator 2026-11-18)*. |
| **Fmt runs before clippy** | Operator 2026-10-12: cargo fmt and nixfmt finish before clippy. `just check` is `fmt`, then `clippy`, then `test`. In `checks.*.ci`, each clippy derivation depends on `management-ui-fmt` and `nix-fmt-check`. Do not list clippy before fmt. See also `AGENTS.md`. |
| **Always validate versions** | Re-check upstream latest when touching pins. Docs lag. [research/version-audit.md](research/version-audit.md). |
| **Prove assumptions** | No "unsafe" / scare copy without evidence (failed build, broken import, measured issue). |
| **Question ids** | Unique global **Q-*** (or per-file Q1, Q2...). Never collide with section numbers. |
| **Hierarchical subagents** | Multi-file research/impl: coordinator thin; workers own greps/edits; write short **reports** under `~/.agents/reports/` (host home; never recreate repo `.agents/reports` or `.grok/joins` as a live home). |
| **Additive "also"** | New ask stacks; do **not** kill healthy in-flight agents on the prior goal. |
| **No ADR jargon** | Plain American English: open choices, proposed, scaffold default, research finding. |
| **ASCII docs** | No em dashes in docs we own. |
| **No assumed acceptance** | Scaffold and research are not operator lock-in. |
| **This update pass (operator direction, this session)** | Operator direction this session. 1. Menhera was removed on 2026-12-10 (operator). Cargo reads the crates.io index, which is adversarial. An evidence-based vendoring and malware-scanning process will replace menhera later. `just audit-remote` follows a lock update. The only cargo-audit ignore is RUSTSEC-2024-0436 (paste via leptos; operator 2026-12-15 15:10; https://github.com/leptos-rs/leptos/issues/3685). A test-only crate counts. A warning counts. 2. Running old software is the greater risk. A pin is re-checked against current upstream. Breakage from an update is fixed. An update that would destroy the live Stalwart store is quoted and stopped. The store is not deleted, replaced, or reimported. 3. No deploy dry-run until every implementation in the update pass has finished. The dry-run still shows real deploy failures. It is not stubbed. It does not pass `--no-write-lock-file`. A failing build still exits non-zero. A green dry-run is not a deploy. 4. The Nix binary this host builds with is 2.36. The host channel is nixos-unstable-small (locked f56b7191, default rustc 1.99.1). Crate compilers are official dist rustc 1.101.0 wrapRustcWith. nixpkgs-rust 90fcc98f stays for non-compiler attrs (arti, cargo-auditable). Do not say nixpkgs-rust rustc is 1.101.0. Do not unify those inputs. Channel Nix 2.35.6 does not replace the 2.36.0 pin. The 1.100.0 ceiling does not stay. Do not apply nix/glibc-2.44-overlay.nix. Small glibc is 2.44-79. See the heading *This update pass (operator direction, this session)*. See also `AGENTS.md`. |
| **Todo the blocked slice, keep going (operator 2026-12-06)** | Operator 2026-12-06, always remember. When a slice is blocked, write that leftover on the session goal board as a named todo the same turn. Keep doing every unblocked slice up to that gate. Do not idle until the blocked slice unblocks. Do not drop the blocked slice from the board. This does not license a second vendor Nix client. This does not license real `just deploy`. See the heading *Todo the blocked slice, keep going (operator 2026-12-06)*. See also `AGENTS.md`. |
| **Unique remaining is a land signal (operator 2026-12-06)** | Operator 2026-12-06. A "how much longer" question is answered first with measured START and END arithmetic from a log or occupancy sample, or with the words not sampled. A list of remaining roots is not that answer. When `--keep-going` prints a unique remaining builder-failed root, horizon product land for that root starts the same turn. Horizon does not wait for that dry-run's EXIT line. Occupancy is one SSH sample. An L2 that sits on host initializing for about 15 minutes with zero tools is ended and replaced. After HTTP 401, replace on written facts. Do not resume the dead session. See the heading *Unique remaining is a land signal (operator 2026-12-06)*. See also `AGENTS.md`. |

---

## just setup-git-hook (contributor scanner and hooks)

Contributor setup is `just setup-git-hook` (flake app `.#setup-git-hook`).
That recipe adds `.#surmount-private-data` with `nix profile add` on a
first install. If that entry already matches this checkout (stamp ok),
setup leaves it alone and prints `nix profile: current`. If it is stale,
setup upgrades it to this checkout (`nix profile remove surmount-private-data`, then
`nix profile add .#surmount-private-data`) before the stamp check.
Never `nix profile install`, never `nix profile remove --all`, never
cargo-install. `--dry-run` prints `would upgrade` for a stale entry and invokes no nix.
Contributors run `just setup-git-hook` from the repo, not raw
`nix profile add`. It requires
Git 2.54 or later on the
contributor's first PATH `git`, and replace-sets repo-local
`hook.surmount-private-data-pre-commit` and
`hook.surmount-private-data-pre-push` (command plus event). Two names
because the shim picks its mode from its own basename (`pre-commit`
versus `pre-push`). See
[git-hook](https://git-scm.com/docs/git-hook/2.54.0) (accessed:
2026-12-15). Configured hooks and `core.hooksPath` hooks both run.
Leave `hook.<name>.enabled` at the Git default. The recipe never runs
`git config --global` and never sets `core.hooksPath`. A global
`core.hooksPath` setup keeps working. On horizon, `~/.git-hooks` has
`pre-commit` and `post-commit` only. There is no `pre-push` there, so
with `core.hooksPath=~/.git-hooks` the repo's strict pre-push never
runs until setup wires `hook.surmount-private-data-pre-push` (command
`<repo>/script/git-hooks/pre-push`). Do not add a `pre-push` under
`~/.git-hooks`. `post-commit` is unrelated and stays untouched.
Horizon's `~/.git-hooks/pre-commit` already runs
`script/git-hooks/pre-commit`, so when the hooks directory's `pre-commit`
runs that shim on a non-comment line, setup leaves
`hook.surmount-private-data-pre-commit` unset and unsets an existing one
(`--dry-run` prints "would unset"). The scanner runs exactly once per
commit; the pre-push entry is always set.
`just check-private-data` remains the scan. PATH: a stale winner under `$HOME`
is renamed aside by default to a `.stale-<utc>` sibling and never deleted.
`--rename-stale` is a no-op. `--dry-run` prints "would rename" and writes nothing.
Unwritable files, and files outside `$HOME`, fail closed naming the file.
If the profile binary exists but is not on PATH, setup prints the shell cause
(fish does not read `/etc/profile.d/nix-daemon.fish`) and does not edit dotfiles. If a
global `pre-commit` already chains `$repo/script/git-hooks/pre-commit`,
setup prints that file and the matching line. Hunter may edit his own
`~/.git-hooks`. Agents never edit `~/.git-hooks`. Detail:
[hygiene.md](hygiene.md). Dual-pin: `AGENTS.md` private-data pre-commit
bullet.

---

## Dry-runs expose flaws and compile in parallel (operator 2026-11-25)

Operator 2026-11-25, always remember. A dry-run has to expose real
flaws in the software. A green `just deploy-dry-run` is still not a
successful `just deploy`. The dry-run must not be slow. Compilation
has to run in parallel.

A job cap is not a parallel build. `nix.conf`, `--max-jobs`,
`--cores`, `MAKEFLAGS`, `NIX_BUILD_CORES`, and `CARGO_BUILD_JOBS` are
settings. The proof is a live process list on surmount-1 with several
compilers running at the same time (`rustc`, `cc1`, `cc1plus`, or
ninja workers) and a busy-CPU count from that same turn. The maximum
is 32. Do not go above 32. scram stays.

Do not add naive shell scripts for this work. Use idiomatic Nix flakes
and Rust tooling. No Python program. No handwritten C. No Meson
program body in a Nix file we own. The existing systemd meson
exception stays only for systemd.

Audit every dependency and every transitive dependency for CVEs.
Supply-chain attacks are in scope. A test-only crate is in scope. Do
not add an ignore to silence an advisory, except the single operator
exception RUSTSEC-2024-0436 (paste via leptos; 2026-12-15 15:10;
https://github.com/leptos-rs/leptos/issues/3685). `cargo update` and `cargo
audit` stay one pair. The audit command remains `just audit-remote` on
surmount-1. Menhera was removed on 2026-12-10 (operator). Cargo reads
the crates.io index, which is adversarial. An evidence-based vendoring
and malware-scanning process will replace menhera later.

See also [../AGENTS.md](../AGENTS.md) section *Dry-runs expose flaws
and compile in parallel (operator 2026-11-25)*.

---

## Parallel dry-run, niceness stays (operator 2026-11-25)

surmount-1 builds stay maximally nice: `nice -n 19` and idle ionice.
Removing niceness does not make a one-core build faster. Niceness
stays so mail stays ahead when the build is actually wide.

The width is 32. surmount-1 has 64 cores. 32 is the cap. scram stays.
A flag, a `nix.conf` line, or `eval-cores` is not a parallel build.
The proof is a process list during the compile with more than one of
rustc, cc1, cc1plus, or ninja, and a busy-CPU count from that same
sample.

Horizon `just deploy-dry-run` follows the four-step pipeline under
*Unified just deploy and just deploy-dry-run (operator 2026-12-11)* and
*Four-step just deploy pipeline (operator 2026-12-11)*. It is not laptop
`nix run .#deploy-dry-run`. It must not
lead with a second `nix-instantiate` of the mail-host config. The
checks in `tests/dry-run-reveals-deploy.nix` fail that build from
inside the Nix graph. A green dry-run is not a successful `just
deploy`.

The dry-run Nix is pinned Determinate Nix 3.11.1 or later.
`eval-cores` is 32, not 0. Their parallel-eval page lists search,
flake check, flake show, and `nix eval --json`. It does not claim
`nix build` of one NixOS configuration is parallel. Quote
`nix --version` and the busy-CPU count during eval. See
[Determinate Nix parallel eval](https://docs.determinate.systems/determinate-nix/parallel-eval)
(accessed: 2026-11-25).

No new shell scripts are added for this work. The work uses Rust and
Nix. No new handwritten C is added. Every Python use is replaced with
Rust or an existing maintained C tool. If neither exists, stop and
name the program. The glibc 2.44 Makerules recipes that ran python3
on scripts/gen-as-const.py now call the Rust program
surmount-glibc-gen-as-const. The crate is
crates/surmount-glibc-gen-as-const. The overlay edit is
nix/glibc-header-gen-overlay.nix. The 32 tests in that crate have
not been executed, because horizon must not run cargo test and
surmount-1 was building Determinate Nix. python3Minimal stays on the
glibc native build inputs because configure.ac and
locale/gen-translit.py still need an interpreter. Top-level
python3Minimal stays a throw. This is not a claim that the mail host
has no Python left.

Transitive crates count. `just audit-remote` is the command.
Operator decision 2026-12-15 15:10: one cargo-audit ignore, RUSTSEC-2024-0436
only (paste 1.0.15 via leptos; maintainer gbj keeps paste,
https://github.com/leptos-rs/leptos/issues/3685). Heapless IDs are not
ignored. `--deny warnings` stays, so any other advisory fails. Same ignore
in deny.toml and in flake.nix checks.*.cargo-audit. deny.toml also has
per-crate license exceptions: CDLA-Permissive-2.0 for webpki-root-certs
and BSL-1.0 for xxhash-rust.

See also [../AGENTS.md](../AGENTS.md) section *Parallel dry-run,
niceness stays (operator 2026-11-25)*.

---

## Vendored builds in the vendor tree, and 32 jobs (operator 2026-11-16)

Builds for this repo run on surmount-1 from the vendor tree. The checkout is `/mnt/hdd/projects/server`. The Nix store for those builds is `/mnt/hdd/projects/server/vendor/nix-store`. Flake inputs are `/mnt/hdd/projects/server/vendor/inputs`. Fixed-output sources are `/mnt/hdd/projects/server/vendor/sources`.

Do not download a NixOS channel tarball for this work. Do not run `just check-remote` or `nix build` on horizon. Horizon copies source only.

32 is the parallel setting for every tool on surmount-1 that accepts a job count. It is not only the Nix flags `--max-jobs 32` and `--cores 32`.

make, ninja, cargo, and any other job count used for this repo's builds on surmount-1 are 32. Set `MAKEFLAGS`, `NIX_BUILD_CORES`, and `CARGO_BUILD_JOBS` to 32 for those builds.

A build that is running one compile at a time is the miss. Raise that step to 32. Do not raise any of them above 32.

surmount-1 has 64 cores. 32 is the cap while scram protects the guest from running out of memory. Do not weaken scram. The Nix invocation stays `--max-jobs 32` and `--cores 32`. Do not drop below 32 for this build. scram stays.

Operator 2026-11-17: always evaluate assumptions before you report them. Before you say 32 cores are in use, quote a live measurement of busy CPUs from that machine, taken in that turn. The nix.conf values `cores = 32` and `max-jobs = 32` are the cap. They are not utilization. An idle machine with that cap is not a 32-core build. A previous report is not that measurement. Evaluate the assumption against the measurement that would falsify it.

Builds still use the vendored store `/mnt/hdd/projects/server/vendor/nix-store`. Do not run nix on horizon.

The main session is L1. L1 spawns an L2. The L2 spawns an L3 for the reads, the remote checks, and the edits. L1 does not do that work. Carry out the operator's instruction. Do not debate it in chat.

---

## Vendor tree, NVMe stays the live store (operator 2026-12-06)

Operator 2026-12-06, always remember.

Vendor, fetch, audit, and dry-run work uses `/mnt/hdd/projects/server/vendor/nix-store`.

The default `/nix/store` on surmount-1 is NVMe. Filling that live store during this pass is a bug.

`just vendor`, `just audit-remote`, and `just deploy-dry-run` on surmount-1 for this pass pass the vendor `--store`, or the recipe equivalent. Leaving `NIX_STORE` unset is a miss.

The flake ref `path:/mnt/hdd/projects/server` is forbidden, because that copy lands `vendor/nix-store` onto NVMe. WIDTH_EVAL copies the vendor `vendor/nix-store` onto NVMe when that flake ref is used. Do not use `path:/mnt/hdd/projects/server`.

As versions update, run the Nix pin check (inner 2.36.0, official dist rustc 1.101.0 wrapRustcWith, and rustc 1.100.1 at nixpkgs-rust `90fcc98f209dfeaaa598e945beb07f767fb5a383` for non-compiler attrs), then the cargo update plus `just audit-remote` pair, then vendor. Build or run the vendor-store helper before starting that Nix client.

Do not print guest disk capacity, SKU, RAM, or IPs. Use% of `/` versus `/mnt/hdd` is allowed as evidence.

This subsection does not license real `just deploy`. This subsection does not license a second vendor Nix client.

This subsection is additive. The sections *Source-only transfer, fetch in the vendor tree (operator 2026-11-16)* and *Vendored builds in the vendor tree, and 32 jobs (operator 2026-11-16)* stay.

See also [../AGENTS.md](../AGENTS.md) section *Vendor tree, NVMe stays the live store (operator 2026-12-06)*.

---

## Laptop dry-run must not copy unsigned vendor store (operator 2026-12-07)

Operator 2026-12-07 unique remaining: `cannot add path '/nix/store/4w7i8bjhf4kmfbf54ll9ch42gzyjw962-cargo-1.100.1' because it lacks a signature by a trusted key`.

`just deploy-dry-run` / `nix run .#deploy-dry-run` on horizon must not realize crane-built `surmount-deploy-host` / `surmount-just-recipe-apps` in a way that copies vendor or ssh-ng unsigned cargo onto laptop `/nix/store`. Vendor `--store` on surmount-1 is the product path. Do not set `require-sigs` false. Do not weaken substituter trust. A green vendor dry-run is not a successful `just deploy`. See also [../AGENTS.md](../AGENTS.md) section *Laptop dry-run must not copy unsigned vendor store (operator 2026-12-07)*.

---

## Operator-pasted warnings are the job (operator 2026-12-08)

Operator-pasted warnings are the job. Do not expand to other warnings in the same transcript. Do not delete `[patch.crates-io]` git sources to silence a Nix `fetchGit` HEAD-ref warning. Operator 2026-12-10: the rustls, ctutils, rustls-webpki and webpki-root-certs git `[patch.crates-io]` lines are dropped. The workspace now uses the crates.io releases rustls 0.23.48, ctutils 0.4.9, rustls-webpki 0.103.17 and webpki-root-certs 1.0.12. Each release is at or above its advisory floor (RUSTSEC-2026-0385, RUSTSEC-2026-0382, RUSTSEC-2026-0383). rustls main and webpki main had moved to 0.24.0-dev and 0.104.0-alpha, so cargo no longer applied those branch patches. The reason is that superseding releases exist, not a warning. If a git patch comes back, give it `branch=`. See also [../AGENTS.md](../AGENTS.md) section *Operator-pasted warnings are the job (operator 2026-12-08)*.

---

## Dry-run must fail deploy-rs horizon-copy unsigned-cargo class (operator 2026-12-08)

Operator 2026-12-08 unique remaining of the old laptop recipe `just deploy` (`nix run .#deploy`) after a green vendor `surmount-deploy-host --dry-run`. That laptop path is the old miss, not current recipe law:

```
cannot add path '/nix/store/4w7i8bjhf4kmfbf54ll9ch42gzyjw962-cargo-1.100.1' because it lacks a signature by a trusted key
Cannot build '/nix/store/ndh915n4qfqpj12fbk3a2s2lxqgisd9j-auditable-cargo-1.100.1.drv'. Reason: builder failed with exit code 1
```

That class includes laptop realize of deploy-rs against rustc 1.85.0 / glibc 2.40-66, fetching from the binary cache onto horizon `/nix/store` (python3-minimal-3.12.9 / python3.14), then copying bootstrap `.drv` paths to `ssh-ng://nixbuilder@surmount-1`.

Horizon `apps.deploy` and `apps.deploy-dry-run` must not realize deploy-rs as a laptop Nix client. Vendor-only `apps.deploy-rs-switch` is `nix/deploy-app.nix`. Standing `just deploy` and `just deploy-dry-run` follow the four-step pipeline under *Unified just deploy and just deploy-dry-run (operator 2026-12-11)* and *Four-step just deploy pipeline (operator 2026-12-11)*. Agents must not run `just deploy`.

A green vendor `surmount-deploy-host --dry-run` is not proof `just deploy` will succeed. The dry-run must fail this deploy-rs / horizon-copy / unsigned-cargo class. Do not set `require-sigs` false. See also [../AGENTS.md](../AGENTS.md) section *Dry-run must fail deploy-rs horizon-copy unsigned-cargo class (operator 2026-12-08)*.

---

## just deploy and just deploy-dry-run are the same vendor client (operator 2026-12-08)

Vendor dry-run of a different client is not evidence that `just deploy` is safe. `just deploy` and `just deploy-dry-run` share the four-step pipeline under *Unified just deploy and just deploy-dry-run (operator 2026-12-11)* and *Four-step just deploy pipeline (operator 2026-12-11)*. The last-step difference is deploy-rs `--dry-activate` versus a real switch. Agents must not run `just deploy`. Agents may run `just deploy-dry-run` with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1. Horizon justfile recipes must not be laptop `nix run .#deploy` or `nix run .#deploy-dry-run`. See also [../AGENTS.md](../AGENTS.md) section *just deploy and just deploy-dry-run are the same vendor client (operator 2026-12-08)*.

---

## Vendor helper is justfile thin SSH plus vendor nix --store run .#deploy-rs-switch (operator 2026-12-09)

Realize for `apps.deploy-rs-switch` belongs in `nix/deploy-app.nix`. It is not `.grok-scratch`. It is not naive `script/vendor-deploy.sh`. Standing `just deploy` and `just deploy-dry-run` follow the four-step pipeline under *Unified just deploy and just deploy-dry-run (operator 2026-12-11)* and *Four-step just deploy pipeline (operator 2026-12-11)*. They are not thin SSH to vendor `nix run .#deploy-rs-switch`. 32 jobs, nice 19, idle ionice. Forbidden `path:/mnt/hdd/projects/server`. Do not nest `run .#deploy-dry-run`. Do not set `require-sigs` false. Agents must not run `just deploy`. Agents may run `just deploy-dry-run` with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1. See also [../AGENTS.md](../AGENTS.md) section *Vendor helper is justfile thin SSH plus vendor nix --store run .#deploy-rs-switch (operator 2026-12-09)*.

## Bound child Nix uses vendor state (operator 2026-12-11)

When `nix run --store <vendor> .#deploy-rs-switch` has already bound vendor files over `/nix/store`, child Nix must pass `--store local?store=/nix/store&state=<vendor>/nix/var/nix` so the vendor DB at `<vendor>/nix/var/nix/db/db.sqlite` is used. Nested `--store <vendor>` stays skipped when bound (chown recapture 2026-12-08). When unbound, keep `--store "$extra"`. The same `store_args` from `nix/deploy-app.nix` is used at store sign, child nix, and nix-instantiate. Do not talk to the live daemon. Vendor store path: `/mnt/hdd/projects/server/vendor/nix-store`. See also [../AGENTS.md](../AGENTS.md) section *Bound child Nix uses vendor state (operator 2026-12-11)*.

## Unified just deploy and just deploy-dry-run (operator 2026-12-11)

`just deploy` and `just deploy-dry-run` share one pipeline. The only last-step difference is deploy-rs `--dry-activate` versus a real switch. They are not thin SSH to vendor `nix run .#deploy-rs-switch`. Standing law is *Four-step just deploy pipeline (operator 2026-12-11)* and `AGENTS.md` section *Unified just deploy and just deploy-dry-run (operator 2026-12-11)*. See also [../AGENTS.md](../AGENTS.md) section *Unified just deploy and just deploy-dry-run (operator 2026-12-11)*.

## Four-step just deploy pipeline (operator 2026-12-11)

The vendor store on surmount-1 is the build store for
`deploy.nodes.mail-vps.profiles.system.path`. That path is the
activatable profile, not the toplevel. Horizon signs with `~/.ssh/surmount-builder-1.nix-signing.sec` (optional override `SURMOUNT_BUILDER_SECRET_KEY_FILE`) via
`nix store sign --store ssh-ng://root@surmount-1?remote-store=<vendor>`.
That command uses `NIX_SSHOPTS` and does not use ForwardAgent. The
private key never lives on surmount-1. `--to daemon` on surmount-1
imports the signed closure. `extra-trusted-public-keys` adds
`surmount-builder-1` only when live `nix config show trusted-public-keys`
lacks that key. `require-sigs` stays true. Then horizon runs deploy-rs
from the flake input with `--skip-checks --remote-build`. The pipeline
asserts that the evaluated profile path equals the built activatable
path. `just deploy-copy-rehearsal` runs before `--to daemon`. Dry-run
writes live `/nix/store` and does not switch
`/nix/var/nix/profiles/system`, `/run/current-system`, or services.
Horizon exact-syncs `~/.local/share/surmount/host-local` onto
`/root/surmount-server/host-local`. That copy must not leave stray
files. That destination is never `/mnt/hdd/projects/server/host-local`.
Agents must not run `just deploy`. Agents may run `just deploy-dry-run`
with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1. Do not
hardcode `/home/hunter`. Keep one vendor Nix client. Say vendor.
Dest Nix clients may overlap. Dest is not this vendor serialization.
See *Dest per-machine Nix store signing (operator 2026-12-24)*.

See also [../AGENTS.md](../AGENTS.md) section *Unified just deploy and just deploy-dry-run (operator 2026-12-11)* and *Dest per-machine Nix store signing (operator 2026-12-24)*.

## sqlite checkPhase runs; walsetlk is excluded (operator 2026-12-14)

Operator 2026-12-14 supersedes the 2026-12-09 `doCheck = false` switch
in this worktree. sqlite 3.54.1 keeps `doCheck = true`. The rest of
`testrunner.tcl mdevtest` runs. Only `walsetlk` is excluded.

Quoted FAIL: START=`2026-12-08T22:00:03Z` END=`2026-12-08T22:16:39Z`
EXIT=1 unique remaining `FAILED: All-O0 test/walsetlk.test`. Quoted
hang: SAMPLE=`2026-12-09T03:08:12Z` mpstat idle 99.39 percent for about
4.5 hours. Root cause: `test/walsetlk.test` `do_test 3.7` sets
`db2 timeout 0x7FFFFFFF` plus `testfixture_nb` in the Nix sandbox.
`nix/sqlite-walsetlk-check-overlay.nix` sets `doCheck = true`,
`TSTRNNR_OPTS=~walsetlk`, `NJOB=32`, and a postPatch early
`finish_test; return`. NIX_BUILD_CORES stays 32. Do not skip the
whole suite. Do not wait 4.5 hours. Do not weaken substituter
trust. See also:
[../AGENTS.md](../AGENTS.md) section *sqlite checkPhase runs; walsetlk
is excluded (operator 2026-12-14)*.

## cargo-llvm-cov checkPhase skips only issue520 and real1 (2026-12-22)

cargo-llvm-cov stays on surmount-2. Official dist rustc 1.101.0 wrapRustcWith
is the crate compiler. nixpkgs-rust
`90fcc98f209dfeaaa598e945beb07f767fb5a383` stays for non-compiler attrs
(that channel's rustc is still 1.100.1). Overlay
`nix/cargo-llvm-cov-check-overlay.nix` keeps `doCheck = true` and
appends `--skip=issue520` and `--skip=real1` onto
`(old.checkFlags or [])`. Those two tests are fixture-only on rustc
1.101.0 / Cargo v2 (issue520 looks for a Cargo v2 `run/` unit that is
not there; real1 golden JSON races under parallel cargo test). The
overlay does not bind dest overlay `final.llvmPackages_23.llvm` 23.1.6.
That dest overlay llvm-tblgen configure needs Python3, which is
forbidden on dest and the mail host. The overlay imports
`nix/mail-host-rust.nix` (nixpkgs-rust `90fcc98f`) and binds that
`llvmPackages_23.llvm` 23.1.5 `bin/llvm-cov` and `bin/llvm-profdata`
(`LLVM_COV` and `LLVM_PROFDATA`). Those binaries are already realized
on dest. Dest rustc wrap 1.101.0 still does not expose `llvm-cov` or
`llvm-profdata`. rustc reports LLVM 23.1.8. Coverage tools are
nixpkgs-rust llvm-23.1.5. Do not say LLVM already matches 23.1.5 as if
rustc matched. Do not claim wrap llvm-tools exist. Binding LLVM 21 is
the quoted fail (profile version 11 vs 10). Dest dest-eval token
`cargo-llvm-cov-check-overlay-ok` still requires `LLVM_COV` and
`LLVM_PROFDATA` in overlay text pointing at LLVM 23 / rustc 1.101.0
llvm-tools (`hasInfix llvmPackages_23`). `tests/dest-eval-contracts.nix`
enrolls that dest-eval as required `toToken`. It is never
`optionalToken`. Dest dest-eval is dest-client 0. Dest realize of dest
`pkgs.cargo-llvm-cov` is dest daemon 80. Never dest-client 0 for that
realize. Never max-jobs 32 for that realize. Do not skip the whole
suite. Do not set `doCheck = false`. Do not edit
`hosts/surmount-2/configuration.nix`.

## btop 1.4.8 paused-terminal overlay (2026-12-22)

`pkgs.btop` stays 1.4.8. Overlay `nix/btop-paused-terminal-overlay.nix`
appends `nix/patches/btop-paused-terminal-stall.patch` (aristocratos/btop
commit 66f4335e, pull request 1863). A paused terminal blocks the runner
`cout` flush. `wait_idle` excludes that blocked time from the 30s stall
budget. `modules/btop.nix` stays `pkgs.btop`. Do not instantiate the drv
on horizon. Dest-contract:
`nix --option builders '' --option max-jobs 0 eval --raw --file tests/btop-paused-terminal-overlay.nix`.

## Remote argv stays quoted (operator 2026-12-09)

The dummy `just-deploy` leak was local `sh` stripping quotes and OpenSSH
joining remote argv with spaces. That class hits any remote shell. Keep
justfile lines 75 through 82 argv shape. See also:
[../AGENTS.md](../AGENTS.md) section *Remote argv stays quoted
(operator 2026-12-09)*.

## Stalwart 1.2.4 is live (operator 2026-12-13)

Live Stalwart is 1.2.4. The repository pin moved to 1.3.2 on 2026-12-22
because upstream withdrew v1.2.4, and upgrading the live server is a
separate decision. `surmount.stalwartStoreMigrate.cutover` stays true.
Do not delete, replace, reimport, or migrate the live Stalwart data
directory. See also: [../AGENTS.md](../AGENTS.md) section *Stalwart 1.2.4
is live (operator 2026-12-13)*.

## sshguard stays default single-address (operator 2026-12-09)

sshguard stays default single-address. The Operator changes source
address. Do not set `IPV4_SUBNET` or `IPV6_SUBNET`. fail2ban stays off.
Port 22 stays open. Do not name a VPN product. See also:
[../AGENTS.md](../AGENTS.md) section *sshguard stays default
single-address (operator 2026-12-09)*.

## deploy-rs --checksigs and wrap fail-closed test -r (operator 2026-12-09)

deploy-rs `--skip-checks` without `--checksigs` was the unsigned copy
path. After the signed `--to daemon` import, horizon deploy-rs from the
flake input uses `--skip-checks --remote-build`. That is the standing
pipeline under *Unified just deploy and just deploy-dry-run (operator
2026-12-11)* and *Four-step just deploy pipeline (operator 2026-12-11)*.
Never wrap-authored `--no-check-sigs`. Never `require-sigs` false.

Signing is on horizon with the key at `~/.ssh/surmount-builder-1.nix-signing.sec` (optional override `SURMOUNT_BUILDER_SECRET_KEY_FILE`). The secret
key never lives on surmount-1. Path string only. Never a Nix path
literal of that file. Never `secret-key-files`. Agents never read the
secret. Wrap fail-closed `test -r` of that horizon file before any copy.
Horizon wrap and surmount-1 nix-daemon still never `secret-key-files`.
Do not weaken wrap dest-contract `never secret-key-files` in
`tests/dry-run-reveals-deploy.nix`. Dest nix-daemon is dest-only under
*Dest per-machine Nix store signing (operator 2026-12-24)*.

Dest-contract must not put `/root/keys` or `SURMOUNT_BUILDER_SECRET_KEY_FILE`
on the SSH payload. Throwaway key in a nixbuilder temp dir is for
dest-contract only. Vendor bind replaces only `/nix/store`. See also
[../AGENTS.md](../AGENTS.md) section *deploy-rs --checksigs and wrap
fail-closed test -r (operator 2026-12-09)* and *Unified just deploy and
just deploy-dry-run (operator 2026-12-11)* and
*Dest per-machine Nix store signing (operator 2026-12-24)*.

## Secrets are host files; host-local is not secrets (operator 2026-12-09)

Secrets are host files on surmount-1 referenced by path, never git or
`/nix/store` (`modules/secrets.nix`). host-local is private config
(hostname, addressing, public SSH keys, one hashed password), not secrets.
This plan must not add host-local to horizon's store. Dest signing key
custody is dest-only under *Dest per-machine Nix store signing
(operator 2026-12-24)*. See also:
[../AGENTS.md](../AGENTS.md) section *Secrets are host files; host-local
is not secrets (operator 2026-12-09)*.

## Current HEAD is the deploy source (operator 2026-12-13)

Deploys are `just deploy-dry-run` then real `just deploy` under the
four-step pipeline in *Unified just deploy and just deploy-dry-run
(operator 2026-12-11)* and *Four-step just deploy pipeline
(operator 2026-12-11)*. Agents must not run `just deploy`. Agents may
run `just deploy-dry-run` with the signing key at
`~/.ssh/surmount-builder-1.nix-signing.sec` on horizon
(`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and
`/root/keys/surmount-builder-1.sec` absent from surmount-1. A green
dry-run is not a successful deploy. Never
`path:/mnt/hdd/projects/server`. See also [../AGENTS.md](../AGENTS.md)
section *Current HEAD is the deploy source (operator 2026-12-13)*.

## Vendor re-sync ownership gate (operator 2026-12-09)

Vendor ownership is every path under `/mnt/hdd/projects/server` except
pruned `vendor/` and `host-local/`, owned by nixbuilder, so nixbuilder runs
git there with no dubious-ownership warning and no `safe.directory`.

Prune `vendor/` and `host-local/`. Never `chown` either. Never touch either.
The Operator never `chown`s `/mnt/hdd/projects` (sibling projects live
there). Agents never `chown` or `sudo`. Agents never touch `vendor/` (the
whole tree, not only `vendor/nix-store`). Agents never touch `host-local/`.
Do not list host-local names or mtimes. Do not paste host-local contents.

Operator-decided deviation from the earlier approved plan: `vendor/` (all of
it, not only `vendor/nix-store`) was left root-owned and untouched.
`host-local/` was left root-owned and untouched. `target`,
`target-deploy-host-tdd`, `.grok-scratch`, and `tmp-argv-rsync` were deleted
first.

Before any find, the Operator runs `id nixbuilder` and confirms a
nixbuilder group exists, so `chown nixbuilder:nixbuilder` cannot fail
halfway.

List find:

`find /mnt/hdd/projects/server \( -path /mnt/hdd/projects/server/vendor -o -path /mnt/hdd/projects/server/host-local \) -prune -o ! -user nixbuilder -print`

Symlink list:

`find /mnt/hdd/projects/server \( -path /mnt/hdd/projects/server/vendor -o -path /mnt/hdd/projects/server/host-local \) -prune -o -type l ! -user nixbuilder -printf '%p -> %l\n'`

Hard-link list:

`find /mnt/hdd/projects/server \( -path /mnt/hdd/projects/server/vendor -o -path /mnt/hdd/projects/server/host-local \) -prune -o ! -user nixbuilder ! -type d -links +1 -printf '%n %i %p\n'`

Stop and re-plan if anything is outside this checkout's tracked, untracked,
or `.git` files. Stop and re-plan if any symlink target points outside
`/mnt/hdd/projects/server`. Stop and re-plan if the hard-link list prints
anything (`chown` would also re-own the same file at a sibling repo's
`.git/objects` or the vendor store). Stop and re-plan if the name list
shows `host-local/`, `keys`, `*.sec`, `*.key`, `*.pem`, age or sops key
files, or anything copied from `/root`. `hosts.txt` is expected and
allowed.

Fix find (no follow):

`find /mnt/hdd/projects/server \( -path /mnt/hdd/projects/server/vendor -o -path /mnt/hdd/projects/server/host-local \) -prune -o ! -user nixbuilder \( -type l -exec chown -h nixbuilder:nixbuilder {} + \) -o ! -user nixbuilder ! -type l -exec chown nixbuilder:nixbuilder {} + -exec chmod u+rwX {} +`

Directories need user execute: `chmod u+rwX` (capital X).

Agent verification as nixbuilder: the list find exits 0 with empty stdout
AND empty stderr (both quoted). Quote `stat -c '%n %U:%G %a'` for the repo
dir, `.git`, `Cargo.lock`, `Cargo.toml`, and `hosts.txt`. Run
`git -C /mnt/hdd/projects/server status` with no dubious-ownership warning
and no `safe.directory`.

Vendor re-sync is a horizon `git bundle` of HEAD, vendor `git
fetch`, then `git checkout --force --detach` to that HEAD. Before that
checkout, save any uncommitted tracked diff under
`/home/hunter/.agents/reports/` first and quote that path.

Quote untracked names after `git checkout --force --detach`. On the
f29be35 re-sync those names are seven named scratch paths plus one
dest-contract file that becomes tracked at f29be35
(`crates/surmount-deploy-host/tests/vendor_non_dry_wrap_must_exec_frozen_ssh_and_checksigs.rs`).
That dest-contract file never gets `rm`'d. If it is untracked after
checkout, stop and re-plan. If any untracked name after checkout is not
one of the seven named scratch paths, stop and re-plan.

The seven named scratch paths are `target-deploy-host-tdd/`,
`.cargo/.global-cache`, `.cargo/.package-cache`,
`.cargo/.package-cache-mutate`, `.cargo/git/`, `.cargo/registry/`, and
`home/`.

Never `rm` `.cargo/` itself. `.cargo/audit.toml` is tracked. After
removing the five cache paths, quote `git ls-files .cargo` still showing
`.cargo/audit.toml`.

`home/` is a stray mirror. Nested `secrets/` and `host-local/` under
`home/hunter/Projects/surmount/surmount-server/` are not the real
vendor `host-local/`. Before `rm -rf home/`, quote
`find home -type f -not -path '*/.git/*' | wc -l` equals 0, and
`find home/hunter/Projects/surmount/surmount-server/secrets home/hunter/Projects/surmount/surmount-server/host-local -mindepth 1 | wc -l`
equals 0. If either count is not 0, stop and re-plan.

Never touch top-level `vendor/` or `host-local/`. Never `git clean`.
Never `git clean -x`. Never `chown` or `sudo`.

Proofs after re-sync: vendor `git rev-parse HEAD` equals horizon
HEAD; `git status --short | wc -l` equals 0;
`grep -c '"surmount-builder-1:' hosts/mail-vps/configuration.nix`
equals 1 when that line is on HEAD.

Never `path:/mnt/hdd/projects/server`. Vendor `--store` stays
`/mnt/hdd/projects/server/vendor/nix-store`. Those two meanings stay
distinct: never `chown` the whole `vendor/` tree; Nix still uses
`vendor/nix-store` as `--store`. One vendor Nix client. Do
not start vendor Nix from this reference work. See also:
[../AGENTS.md](../AGENTS.md) section *Vendor re-sync ownership gate
(operator 2026-12-09)*.

---

## This update pass (operator direction, this session)

1. Menhera was removed on 2026-12-10 (operator). Cargo reads the crates.io index, which is adversarial. An evidence-based vendoring and malware-scanning process will replace menhera later. just audit-remote follows a lock update. The only cargo-audit ignore is RUSTSEC-2024-0436 (paste via leptos; operator 2026-12-15 15:10; https://github.com/leptos-rs/leptos/issues/3685). A test-only crate counts. A warning counts.
2. Running old software is the greater risk. A pin is re-checked against current upstream. Breakage from an update is fixed. An update that would destroy the live Stalwart store is quoted and stopped. The store is not deleted, replaced, or reimported.
3. No deploy dry-run until every implementation in the update pass has finished. The dry-run still shows real deploy failures. It is not stubbed. It does not pass --no-write-lock-file. A failing build still exits non-zero. A green dry-run is not a deploy.
4. The Nix binary this host builds with is 2.36. The host channel is nixos-unstable-small (locked f56b7191, default rustc 1.99.1). Crate compilers are official dist rustc 1.101.0 wrapRustcWith. nixpkgs-rust 90fcc98f stays for non-compiler attrs (arti, cargo-auditable). Do not say nixpkgs-rust rustc is 1.101.0. Do not unify those inputs. Channel Nix 2.35.6 does not replace the 2.36.0 pin. The 1.100.0 ceiling does not stay. Do not apply nix/glibc-2.44-overlay.nix. Small glibc is 2.44-79.
5. Overlay keep/drop quoted on f56b7191: drop glibc-2.44 overlay from the mail-host list; keep header-gen, nix-boehmgc-install, sqlite doCheck=true with walsetlk excluded, llvmPackages_21, muon plus the Rust meson-setup-hook, qemu.ga 11.1.2 wrap. Stock meson 1.12.1 is still python3.pkgs.buildPythonApplication. Stock qemu.ga nativeBuildInputs still include python3.

See also [../AGENTS.md](../AGENTS.md) section *This update pass
(operator direction, this session)*.

---

## Todo the blocked slice, keep going (operator 2026-12-06)

When a slice is blocked (exclusive vendor Nix client still live,
operator-owned `just deploy`, secrets, a D-state process that will not
die yet), write that leftover on the session goal board as a named todo
the same turn.

Keep doing every unblocked slice up to that gate. Horizon source edits,
lock pins, docs, and references do not wait on vendor I/O.

Do not idle until the blocked slice unblocks. Do not drop the blocked
slice from the board.

This does not license a second vendor Nix client. This does not
license real `just deploy`.

See also [../AGENTS.md](../AGENTS.md) section *Todo the blocked slice,
keep going (operator 2026-12-06)*.

---

## Unique remaining is a land signal (operator 2026-12-06)

A "how much longer" question is answered first with measured START and
END arithmetic from a log or occupancy sample, or with the words not
sampled. A list of remaining roots is not that answer.

When `--keep-going` prints a unique remaining builder-failed root,
horizon product land for that root starts the same turn. Horizon does
not wait for that dry-run's EXIT line.

Occupancy is one SSH sample. An L2 that sits on host initializing for
about 15 minutes with zero tools is ended and replaced. After HTTP 401,
replace on written facts. Do not resume the dead session.

See also [../AGENTS.md](../AGENTS.md) section *Unique remaining is a land
signal (operator 2026-12-06)*.

---

## 3. Versions (last audit 2026-07-31; FOD and toolchain rows re-checked 2026-10-17; Stalwart server and WebUI re-checked 2026-11-16; nixpkgs-rust re-checked 2026-11-16; Stalwart server living pin 0.16.27 2026-12-09)

Source of truth for FODs: `nix/packages/*.nix`. Audit:
[research/version-audit.md](research/version-audit.md).

| Pin | Tree (as of audit) | Notes |
|-----|--------------------|-------|
| Stalwart server | **1.2.4** live | Living pin 2026-12-13. cutover stays true. Do not delete, replace, or reimport the live Stalwart data directory. Not nixpkgs stalwart. The repository pin for `stalwart-mail-v1` moved to 1.3.2 on 2026-12-22 because upstream withdrew v1.2.4, and upgrading the live server is a separate decision. |
| Live engine on surmount-1 | **1.2.4** | After the 2026-12-12 cutover. |
| Repository pin stalwart-mail-v1 | **1.3.2** | As of 2026-12-22. Upstream withdrew v1.2.4. Upgrading the live server is a separate decision. Not live. |
| stalwart-cli | **2.0.1** | Tree pin in `nix/packages/stalwart-cli.nix`. Maildir import is still Vandelay. |
| vandelay | **1.0.14** | Latest tag on 2026-11-03 (`v1.0.14`, published 2026-11-01T16:43:01Z). Official Maildir++ / JMAP import |
| Stalwart WebUI | **2.2.0** | Tree pin in `nix/packages/stalwart-webui.nix`, checked 2026-12-10. Asset name is still `webui.zip`. |
| spam-filter rules | **3.0.4** | Latest tag on 2026-11-03 (`v3.0.4`, published 2026-11-01T15:50:40Z). Release asset is `spam-filter-rules.json.gz` only. v3.0.2 was the last tag that also published `spam-filter.toml` |
| Arti (HS package) | Surmount-owned source **2.9.0** (`arti-onion-service.nix`, GitLab `arti-v2.9.0`) + `onion-service-service` | Host stock `pkgs.arti.version` is **2.9.0** with `buildFeatures` `["full"]` only, not `onion-service-service` and `hs-pow-full`. Keep our package. The arti package is a nixpkgs-rust non-compiler attr (lock `90fcc98f209dfeaaa598e945beb07f767fb5a383`; that channel's rustc is still 1.100.1). Living crate compilers are official dist rustc 1.101.0 wrapRustcWith. Do not say nixpkgs-rust rustc is 1.101.0. Live Tor verify still residual |
| Nix package | Inner **2.36.0** binary FOD via `nix/overlays.nix`. Do not take channel `pkgs.nix` as the deploy wrapper. Determinate Nix lock is **3.25.0** (`c767ae7a4446ed6ab469bd44b3850ea11bb91bb2`). | Host channel is **nixos-unstable-small** lock `f56b7191d809249788d7f197f635b2526b860bca`. |
| management-ui rustc (crane) | official dist rustc **1.101.0** wrapRustcWith (`nix/rust-toolchain.nix`) | nixpkgs-rust lock `90fcc98f209dfeaaa598e945beb07f767fb5a383` stays for non-compiler attrs (arti, cargo-auditable); that channel's rustc is still 1.100.1. Do not say nixpkgs-rust rustc is 1.101.0. Host channel nixos-unstable-small f56b7191 `pkgs.rustc.version` is **1.99.1**. Small `rust_1_100` is **1.100.0**. Do not unify those inputs. Leptos MSRV is >=1.88 |
| Host nixpkgs channel | **nixos-unstable-small** lock `f56b7191d809249788d7f197f635b2526b860bca` | Engine is **not** from channel; channel lag is separate. Default rust is **1.99.1**. |
| Lean (builder login) | **4.37.1** official linux x86_64 release (`nix/packages/lean4.nix`, tag `v4.37.1`, published 2026-12-17) | Operator directed official Lean 4.37.1. Not nixpkgs `pkgs.lean4` 4.29.1. Not an elan pin. The live login PATH is unchanged until a switch. Agents did not run `just deploy`. |
| Stock Stalwart modules | dual `disabledModules` | `stalwart-mail.nix` + `stalwart.nix`; Surmount option `services.stalwart` (not stock TOML body) |
| PQConnect upstream | **1.2.x** Python (tree saw **1.2.3**) | Sibling path packaging; not Rust |
| PQConnect Nix flake | Sibling `feat/nix-flake`, **uncommitted** (human owns commit) | [research/pqconnect-local-packaging.md](research/pqconnect-local-packaging.md) |
| SurmountSystems/stalwart | Fork for patches; flake input pattern | [packages-and-forks.md](packages-and-forks.md) |
| SurmountSystems/pqconnect | Fork / packaging mirror | Path input after human commit |
| Binary FOD RocksDB | Embedded in Stalwart release binary | System `pkgs.rocksdb` is **design goal** on source build |

Live Stalwart is **1.2.4**. The repository pin moved to 1.3.2 on 2026-12-22 because upstream withdrew v1.2.4, and upgrading the live server is a separate decision. `surmount.stalwartStoreMigrate.cutover` stays true. Do not delete, replace, or reimport the live Stalwart data directory. Never point a second engine at `/var/lib/stalwart-mail/db`. 0.16.27 remains in tree as the default package argument. nixpkgs lag is not a reason to stay old on engines we own.

---

## 4. Host

| Item | Direction |
|------|-----------|
| Size / plan | **Open (Q-HOST-1).** Do not invent or publish RAM, disk, core counts, or provider SKUs as product law. |
| Provider | **Operator-chosen VPS**. **Do not invent a provider name.** Assume NixOS allowed; operator confirms NixOS + LUKS2 with provider. |
| Topology | **Single VPS** until operator says otherwise. No invented scale-out triggers. |
| Disk | **LUKS2** first-class. Unlock: passphrase / initrd SSH / TPM. |
| sops vs LUKS | **sops-nix does NOT unlock LUKS.** Activation is after root is up. Unlock material **never in git**. [research/luks2-and-deploy-secrets.md](research/luks2-and-deploy-secrets.md). |
| Provider choice | Still open (**Q-HOST-1**, **Q-HOST-2**). |

---

## 5. Mail and data

| Item | Direction |
|------|-----------|
| Engine | **Stalwart** (SMTP, submission, IMAP, ManageSieve, JMAP, spam path, message store) |
| Stores | **RocksDB all-roles fine for now** (data + blob + FTS + in-memory/lookup co-located) |
| Search now | Stalwart **internal FTS** good enough; JMAP `Email/query` |
| Search later | Surmount builds **own search product**; do not add ES/Meilisearch for convenience |
| Migration | **MailPlus Maildir**, operator-run only ([MIGRATION.md](MIGRATION.md)); never silent activation import |
| Extra-domain mailboxes | Same local-part on another domain is **not** an alias. Distinct MailPlus accounts are separate User mailboxes. Living map: `~/.agents/surmount-server/operator-facts.md`. Password on services `/mail`, not SSH `update AccountPassword`. |
| Spam | **First-class** detection, greylist, lock-down, integrity |
| DNS legitimacy | **Earn trust on every mailbox domain** this host sends or receives through (primary `surmount.systems`, extra local domains such as `cryptoquick.com` and `baxterartworks.com`, later mailbox domains): SPF, dual DKIM TXT (Ed25519 + RSA-4096), DMARC (live mailbox policy is `p=quarantine`; do not use `p=reject`; `_dmarc.baxterartworks.com` intended is `p=quarantine`; public `_dmarc` may stay NXDOMAIN while EmailType is FWD), PTR/rDNS, MTA-STS, TLS-RPT, CAA, **and primary-class DNSSEC** (Namecheap hosted **DNSSEC Status ON**; ECDSA P-256 SHA-256 algorithm 13 acceptable for now). Working Namecheap hosted DNS when we are the registrar. No leftover parent DS without matching DNSKEY (that SERVFAILs validating resolvers; cryptoquick.com was this class). That leftover is a SERVFAIL **bug to clear then sign**, not a reason to leave the zone unsigned. We asked cryptoquick OFF only because leftover DS 2368 (alg 13, digest type 1 SHA-1) had no DNSKEY. **Live 2026-09-07:** leftover parent DS key tag 2368 is **gone**. Validating A for cryptoquick apex/www succeeds (AD true). Do **not** keep "wait for SERVFAIL to clear before adding cryptoquick web names" as the live A-lookup gate. SHA-1 parent DS digest type 1 remains standing DNSSEC quality debt in operator-facts Monday leftover; it is not the HTTPS cause. Do **not** re-add 2368 by hand. Do **not** invent leftover Namecheap clicks. Do **not** MX-flip Baxter. Intended production leaf is **20** certificate hostnames on one PEM (`with_single_cert`). Live leaf still has **18** names (CT) and still omits `cryptoquick.com` / `www.cryptoquick.com`. That mismatch is why cryptoquick HTTPS fails verify. Esplora Hosts stay off this leaf. Operator wants hosted ON same as `surmount.systems`. DS digest type 1 (SHA-1) must FAIL even if a DNSKEY exists. Path: [DNS.md](DNS.md) *Best DNSSEC we can actually run*. Do **not** harden only the primary. Static-site-only extra vhosts are **not** automatically mail domains. Operator asked the primary public MX flip 2026-08-20 (dual-sign + PTR already green). `--live set-mx` is **not** a public MX flip while Email Forwarding is on; EmailType FWD fails closed. Baxter leftover is Namecheap UI **Custom MX** only if the operator asks, then re-run live `set-mx`. `list` prints EmailType. Laptop Namecheap ClientIp = laptop egress. [DNS.md](DNS.md). |
| Blob tiering / clever RPO-RTO | **Not now** |

**Stalwart data is not disposable (operator 2026-11-20).** The live data
directory on surmount-1 stays. Do not delete it, replace it, reimport
over it, migrate into it, or point the service at a new empty store.
Stopping the unit is allowed. `cargo update` in this repo does not
upgrade the Stalwart tarball and does not open that directory. The
living pin is 1.2.4. The repository pin moved to 1.3.2 on 2026-12-22
because upstream withdrew v1.2.4, and upgrading the live server is a
separate decision. cutover stays true. Do not delete, replace, or
reimport the live Stalwart data directory. Do not migrate the live store
this pass. See also `AGENTS.md`.

Depth: [DATASTORES.md](DATASTORES.md),
[research/stalwart-0.16.15-stores-evidence.md](research/stalwart-0.16.15-stores-evidence.md).

---

## 6. Edge and security

| Item | Direction |
|------|-----------|
| Clearnet HTTPS | **Axum-first** edge (management-ui rustls on public **:80/:443**). Stalwart is **not** product clearnet HTTPS (P1). Free engine first-boot :443 via `nix/stalwart/free-public-443-for-axum-edge.ndjson`. nginx delete path. |
| :80 | Redirect/upgrade to :443. **Production (operator 2026-08-02):** port 80 is **free** for product **redirect-only** bind. HTTP-01 on surmount-1 is the Let's Encrypt production renew path: the product port 80 listener serves the challenge, and systemd timer `surmount-cert-renew` refreshes the PEM paths that host already presents. horizon does not have to stay online for that renewal. Namecheap API credentials stay off surmount-1. Public module `acme.enable` stays false. The private overlay on horizon turns host renewal on for surmount-1. Dual-run nginx may still use :80 for ACME while escape is on. |
| TLS | No SSLv3/1.0/1.1; **prefer TLS 1.3**; hybrid **PQ KEX** on rustls/aws-lc-rs (e.g. X25519MLKEM768) **first-class** (`prefer-post-quantum` + hermetic unit proof of default provider groups; **not** live host hybrid negotiation until `nix run .#surmount-tls-hybrid` after B1) |
| Deploy automation | `just deploy-host` without `--dry-run` runs surmount-deploy-host (`nix run .#surmount-deploy-host`) and activates the host. It has no default target. Standing `just deploy` law is the four-step pipeline under *Unified just deploy and just deploy-dry-run (operator 2026-12-11)* and *Four-step just deploy pipeline (operator 2026-12-11)*. Laptop `nix run .#deploy` is the old miss, not current recipe law. Those are different programs. Both are real switches. Agents must not run either. `just publish` publishes static sites. `just deploy-dry-run` follows that four-step pipeline. Host-local contract [deploy-host-local.md](deploy-host-local.md); hermetic crate tests in `checks.*.ci` (not a remote switch). Security ladder B0-B7 host-gated. |
| PQConnect | **Separate** path-layer PQ between supporting peers; evaluate/plan; not a substitute for TLS hybrid alone |
| Local IPC | Prefer **Unix domain sockets**. Stalwart HTTP today is IP:port (UDS gap; loopback scaffold). |
| Access control | **Merciless ban** + **whitelist** (never banned) + **last-used**; edge rate limits; first path in UI + optional nft sets + **helper scaffold** (`nftHelper`, UI no CAP_NET_ADMIN); long-term **Rust + nftables**, not Python fail2ban as identity; Q-ACL-* open |
| No CF products | See absolute hygiene |
| **Arti hidden services** | **REQUIRED** (see section 7) |

Detail: [EDGE_AND_TLS.md](EDGE_AND_TLS.md),
[SECURITY.md](SECURITY.md),
[research/access-control-fail2ban.md](research/access-control-fail2ban.md),
[research/pqconnect-and-pqc.md](research/pqconnect-and-pqc.md),
[research/rust-edge-and-uds.md](research/rust-edge-and-uds.md).

---

## 7. Arti hidden services (REQUIRED)

**Operator direction (2026-07-30 correction):** Surmount Server services must
be reachable via **Arti onion / hidden services**. That reachability is
**NOT optional.**

| Fact | Meaning |
|------|---------|
| **What** | **Arti** = Tor Project **Rust** Tor implementation ([upstream](https://gitlab.torproject.org/tpo/core/arti/)) |
| **Product surface** | First-class reachability via **onion/hidden services**, **alongside** clearnet where clearnet applies |
| **Not** | Not a replacement for the Axum clearnet HTTPS edge; not a CDN; not Cloudflare |
| **Still true** | Own stack; direct clearnet to VPS; no required CF hop |
| **Secrets** | HS identity keys and startup material = **deploy secrets** on host (**never in git**). Human inventory (onion address notes, recovery checklist) = **Vaultwarden**. Note: Vaultwarden does **not** implement Bitwarden **Secrets Manager** API today. |
| **Relay / egress** | Separate open choices (ToS, bandwidth). Required bar is **service reachability via onion HS**, not "must run a public exit relay." |
| **Code today** | **Management-publish module:** `modules/arti-hidden-service.nix` generates real `arti.toml` (`[onion_services]` + `proxy_ports`; backend derives from managementUi when unset; `state_dir` = host HS identity path). `startDaemon` default false; complete lean path does not need `acceptIncompleteOnionConfig` (no effect). **Surmount package:** `pkgs.artiOnionService` / `packages.*.arti-onion-service` is a **Surmount-owned source build of Arti 2.9.0** (GitLab `arti-v2.9.0`) with `onion-service-service`. `cargoHash` is set to sha256-grgIqU1gw1UqeGgR4aR7cAOxBW91F12bHMgOj4pgLcY= rather than reuse nixpkgs-rust Arti 2.7.0 `cargoDeps` (distinct from stock `pkgs.arti` 1.4.2 client-default; often channel-lagged); rustc from flake input `nixpkgs-rust` for MSRV 1.91+. Module prefers it when `package` is null and treats `passthru.surmountOnionServiceCapable` as the capable claim. Stock path still fail-closed. **Local cleartext full API shipped** for https+Arti: `SURMOUNT_LOCAL_CLEARTEXT_LISTEN` / auto loopback when UI is https and Arti enable (onion rproxy targets cleartext HTTP or UDS; no TLS-on-onion). **Onion-Location + Alt-Svc shipped (2026-08-17; every public Host 2026-08-20)** on mapped HTTPS 2xx/3xx (apex, www, services, extra static Hosts, MTA-STS; one v3 per public HTTP Host; Onion-Location is that Host's onion root plus path; process-start load; no hot-reload; optional `SURMOUNT_ONION_*` enable/disable/map env; dump on `GET /api/v1/system` `onion_discovery`). **Live host (2026-08-17):** unit `surmount-arti-hidden-service` active; durable HS dir; hostname file present; headers proven on HTTPS 307/200. **unit active != onion published** without live Tor Browser / onion-fetch verify. No private keys in tree. Residual: live Tor verify, operator offline HS backup, public-module HOME/`port_info`, Q-ARTI-* (do not invent answers). Do **not** claim B3 fully closed. Validation SoT: `just e2e` / `just check` / `checks.*.ci`. |

Research (update status to required):
[research/arti-and-secrets-manager.md](research/arti-and-secrets-manager.md).

Remaining shape questions (not "whether onion at all"): **Q-ARTI-2** ...
**Q-ARTI-4** in [open-choices.md](open-choices.md).

---

## 8. Identity and secrets

### Three custody domains (operator direction 2026-08-09; S0-S3 offline)

| Domain | Where | Job |
|--------|-------|-----|
| **A. Operator workstation** | OS secret store on laptop/admin machine. **Candidate:** GNOME Secret Service (libsecret / gnome-keyring). Operator uses `secret-tool` / Seahorse; **no** Surmount libsecret Rust crate. | Age admin keys, deploy-material values + labels, operator SSH. **Not** VPS boot/activation SoT. |
| **B. Host deploy secrets** | Files / systemd credentials / sops-nix (or Q-DEP-1 alt) on host at activation (e.g. `/run/surmount-secrets/...`) | Product consumes **env + file paths only**. Services start from host material. |
| **C. Human vault** | **Vaultwarden** (S7a offline; S7b enable path scripted; V4 human-store runbook) | Day-to-day passwords/TOTP; never feeds nixos-rebuild at activation |

**Bridge (S3-S4 offline):** A does **not** replace B.
`nix run .#secrets-install-host` materializes B paths from a **staging dir**
(primary) or optional `secret-tool` lookup. Opt-in S4:
`nix run .#surmount-deploy-host -- --install-secrets` may invoke the bridge before rebuild
(default off). Hermetic crate tests only in CI (`checks.*.ci`).
Never live keyring/host as green CI. S5 Rust helper parked; S6 host-gated
`requireDeployMaterial`; S7a domain C module offline shipped (sample enable=false;
**do not rebuild**); S7b enable path scripted by A0 host-cutover after token
(live unit host-gated). **V4 offline:** what to store in VW vs A/B
([SECRETS.md](SECRETS.md) section 5.1); optional
`nix run .#secrets-export-bw-to-staging` (C -> A staging only; never
activation; hermetic fixture/mock test). Not Bitwarden Secrets Manager.
Secrets **never** in project git.
Schema + inventory + runbook: [SECRETS.md](SECRETS.md) section 1 and 5.

### Two product buckets + disk (do not mash)

| Bucket / layer | Tool | Job |
|----------------|------|-----|
| **1. Deploy secrets** | sops-nix scaffold today (need real; tool can change) | Material on host at activation; **never in public git** (domain B) |
| **2. Humans** | **Vaultwarden** (S7a module offline done; S7b driver after token) | Passwords, TOTP, notes, mail cred inventory UX (password manager API) (domain C) |
| **Disk** | **LUKS2** | Offline FDE; not bucket 1 or 2; unlock never in git |
| Product auth | **Nostr** keys | Keys via host OS / other Surmount tools; not a password farm for users |
| Mail creds | Stalwart directory | Engine holds protocol auth; humans track via VW |
| Bitwarden Secrets Manager | Separate cloud SM product | **Do not** claim VW speaks SM API (`bws` / SM SDK) without new evidence |

Full: [SECRETS.md](SECRETS.md) (section 1 three domains), [SECURITY.md](SECURITY.md),
[operator-direction.md](operator-direction.md) section 11.

---

## 9. Product UI

| Item | Direction |
|------|-----------|
| Stack | **Axum + Leptos SSR** (invested); multi-page admin console (`/`, `/domains`, `/accounts`, `/system`, `/mail`) SSR-only; `/domains` is a config union of primary names (including derived www and mta-sts when first-class), `static_vhosts` keys, and extra mail hostnames (`source` stays `config`; not Namecheap API; not Stalwart directory); hydrate/webmail residual |
| Phase order | **Admin console first**, then **real webmail in v1** via JMAP |
| Legacy sites | **Static files only**, no exceptions (no PHP/Node for old Synology apps) |
| Longer-term clients | Desktop / local-first preference noted as complementary; does not cancel v1 webmail |
| Stalwart `/admin` | Bootstrap fallback (local / tunnel); not long-term public primary |

[SEARCH_AND_UI.md](SEARCH_AND_UI.md).

---

## 10. Packages and forks

| Item | Direction |
|------|-----------|
| Overlay | **Surmount package overlay** L1 in this repo |
| Stalwart | Prefer current via FODs; **SurmountSystems/stalwart** when patches needed; **flake input** consume |
| PQConnect | Sibling path flake after **human** commit; not wired into surmount-server yet. Rebuild on **nixos-26.05** before readiness. Keys host-only / never git. Do not mash with D1 hybrid TLS. |
| RocksDB | System ABI goal on **source** build; binary FOD bridge today |
| Agents | Never commit/push forks unless explicitly ordered; leave uncommitted packaging for human |

[packages-and-forks.md](packages-and-forks.md).

---

## 11. Doc index (major paths)

### Living law / maps

| Path | One-line purpose |
|------|------------------|
| [COMPACTION-PIN.md](COMPACTION-PIN.md) | **This file** - reload after compaction |
| [operator-direction.md](operator-direction.md) | Dated operator direction dump + follow-ups |
| [principles.md](principles.md) | Engineering principles (hermetic, versions, security, stack language) |
| [hygiene.md](hygiene.md) | Standing operational rules; top rule never secrets in git |
| [glossary.md](glossary.md) | FOD, Day-1/Day-2, Fix, deploy secrets, Arti, ... |
| [STACK.md](STACK.md) | Living architecture map |
| [open-choices.md](open-choices.md) | Still open / proposed; Q-* catalog |
| [packages-and-forks.md](packages-and-forks.md) | Overlay, FODs, fork consume, agent git rules |
| [fix-and-fixos.md](fix-and-fixos.md) | Fix / FixOS / fixpkgs ladder |
| [EDGE_AND_TLS.md](EDGE_AND_TLS.md) | Edge, TLS, rate limits, Axum-first, Arti HS, no CF |
| [SECURITY.md](SECURITY.md) | Threat model, Nostr, LUKS, posture |
| [SECRETS.md](SECRETS.md) | Three custody domains; two buckets + LUKS; VW vs Secrets Manager |
| [DATASTORES.md](DATASTORES.md) | Durable store inventory + Stalwart storage |
| [bus-relay.md](bus-relay.md) | Grok OSS session bus: ingest, HMAC key, LoadCredential, init-key; host-local enable on surmount-2; git flake eval stays false; option exists after Wire-2 imports the module list |
| [SEARCH_AND_UI.md](SEARCH_AND_UI.md) | Search split; admin then webmail phases |
| [DNS.md](DNS.md) | Earn-trust mail DNS checklist |
| [MIGRATION.md](MIGRATION.md) | MailPlus Maildir import runbook |
| [OPS.md](OPS.md) | Logs, health, scripts, self-ops |
| [deploy-host-local.md](deploy-host-local.md) | Host-local overlay contract + deploy driver + B0-B7 ladder |
| [architecture-review.md](architecture-review.md) | Peer review of tree facts (partially superseded) |
| [../AGENTS.md](../AGENTS.md) | Agent standing law for this repo |
| [../README.md](../README.md) | Entry + apply flake |
| [../secrets/README.md](../secrets/README.md) | Deploy-secrets bootstrap docs (no real secrets) |

### Research (depth; not living law alone)

| Path | One-line purpose |
|------|------------------|
| [research/arti-and-secrets-manager.md](research/arti-and-secrets-manager.md) | Arti HS required + VW vs Bitwarden SM |
| [research/pqconnect-and-pqc.md](research/pqconnect-and-pqc.md) | TLS hybrid PQ + PQConnect; CF Research cites |
| [research/pqconnect-local-packaging.md](research/pqconnect-local-packaging.md) | Sibling PQConnect Nix flake status |
| [research/luks2-and-deploy-secrets.md](research/luks2-and-deploy-secrets.md) | LUKS unlock vs sops; never unlock in git |
| [research/access-control-fail2ban.md](research/access-control-fail2ban.md) | Merciless ban + whitelist design |
| [research/rust-edge-and-uds.md](research/rust-edge-and-uds.md) | Axum edge candidates; Stalwart UDS gap |
| [research/tls-trust-and-acme.md](research/tls-trust-and-acme.md) | Cert trust paths; not ACME-only locked |
| [research/stalwart-0.16.15-stores-evidence.md](research/stalwart-0.16.15-stores-evidence.md) | Current engine store evidence |
| [research/stalwart-stores-evidence-2026-07-30.md](research/stalwart-stores-evidence-2026-07-30.md) | Historical 0.11.8 only |
| [research/version-audit.md](research/version-audit.md) | Pin vs latest audit (re-verify) |
| [research/fix-fixos-ladder.md](research/fix-fixos-ladder.md) | Deep Fix/FixOS notes |
| [research/scaffold-assumptions-inventory.md](research/scaffold-assumptions-inventory.md) | Scaffold assumption list |

Reports (session handoffs, not law): `~/.agents/reports/` on this machine.
Call those handoffs **reports**, never "joins". Do not write new handoffs
under repo `.agents/` or `.grok/joins/`. Do not recreate repo
`.agents/plans`, `.agents/reports`, or `.agents/joins`. Do not create
project-root `.grok/` for reports, plans, or scratch. Product scripts and
tests must not mkdir those leftover homes; use `mktemp` / `$TMPDIR`, or
host `~/.agents/reports/` for notes. Leftover repo
`.grok/joins/` reports were moved 2026-08-18 to `~/.agents/reports/`.

---

## 12. Open questions (do not invent answers)

Full context: [open-choices.md](open-choices.md),
[operator-direction.md](operator-direction.md) section 10.

| Id | Topic |
|----|-------|
| **Q-HOST-1** | Exact VPS provider and plan SKU (do not invent names) |
| **Q-HOST-2** | LUKS2 from day one vs interim plain disk |
| **Q-LUKS-1** ... **Q-LUKS-4** | Unlock pattern; initrd story; keyfile weakness; full root vs data-only |
| **Q-TLS-1** ... | Cert trust path browser HTTPS vs mail TLS; DANE timing |
| **Q-CA-1** / **Q-CA-2** | Primary public CA; multi-CA failover on one VPS |
| **Q-PQC-1** ... **Q-PQC-4** | PQConnect Day-1 vs Day-2; client audience; mail PQ path; package timing |
| **Q-ARTI-2** | Which surfaces first over onion (private HTTP, mail, etc.) |
| **Q-ARTI-3** | Onion exposure of Stalwart admin/JMAP? Default lean: no public onion mail admin without explicit yes |
| **Q-ARTI-4** | Provider ToS / abuse if non-exit relay shares MX IP |
| **Q-SEC-SM-1** / **Q-SEC-SM-2** | True Secrets Manager API need vs deploy secrets + VW PM; if SM required, wait VW / commercial / Surmount Rust service |
| **Q-ACL-1** ... **Q-ACL-6** | Unauthorized definition; whitelist store; ban duration; Rust guard timing; IPv6; mail AUTH vs global ban |
| **Q-EDGE-1** / **Q-EDGE-2** | Shared cert files vs in-process; UDS path layout |
| **Q-AUTH-1** | Session store, first-operator bootstrap allowlist, key-loss recovery |
| **Q-DEP-1** | Keep sops-nix long-term vs other deploy-secrets tool (need stays; git storage stays forbidden) |

**Answered direction (do not re-open without operator):** Axum-first edge; no
nginx product; RocksDB OK now; internal FTS OK now; Nostr product auth;
Vaultwarden for humans; deploy secrets at activation; never secrets in git;
no Python/NPM product; no CF products; **Arti HS required**; single VPS until
operator says; SurmountSystems/stalwart flake-input pattern; poolWorkers leave
default on directed box.

---

## 13. Explicit non-claims (not implemented yet)

Honest gaps. Do not claim these are shipping code:

| Gap | Reality today |
|-----|----------------|
| **Arti live Tor publish** | Module generates **management-publish** `arti.toml` (onion + rproxy, no keys in tree); Surmount `artiOnionService` is owned **2.9.0** source + `onion-service-service` (`cargoHash` is set to sha256-hlB0N4mU5xeIcYjAuScgXMlQ283sr7nLUvmgWBM8Ji0=, not stock pkgs.arti `["full"]`); stock path fail-closed. **Local cleartext full API for https+Arti auto-path shipped** (loopback `SURMOUNT_LOCAL_CLEARTEXT_LISTEN` + Arti backend target; lean onion backend is cleartext HTTP or UDS). **Onion status product-real (2026-08-10):** Arti enable derives hostname file + HS state dir env; structured `configured` / `hostname_missing` / `not_provisioned` on SSR + `GET /api/v1/system`; residual names `surmount.artiHiddenService` (not local demo). Lab `SURMOUNT_ONION_URL` only. **Onion-Location + Alt-Svc shipped (2026-08-17; every public Host 2026-08-20)** on mapped HTTPS 2xx/3xx (apex, www, services, extra static Hosts, MTA-STS; one v3 per public HTTP Host; Onion-Location is that Host's onion root plus path; process-start load; no hot-reload; optional `SURMOUNT_ONION_LOCATION_ENABLED` / `SURMOUNT_ONION_ALT_SVC_ENABLED` / `SURMOUNT_ONION_*_DISABLED_HOSTS` / `SURMOUNT_ONION_MAP_FILE`; dump on `GET /api/v1/system` `onion_discovery`). **Live host (2026-08-17, private host-local):** unit `surmount-arti-hidden-service` active; durable HS dir (not `/run`); hostname file present (v3 onion; do not paste the address in this public tree); headers proven on HTTPS 307/200. Host-local `HOME=/var/lib/surmount/arti`; `surmount-ui` in group `surmount-arti`; keystore 0700. Still residual: **live Tor Browser / onion-fetch verify**, operator offline backup of HS identity, public-module HOME/`port_info`. Do **not** claim onion published from unit active or header presence alone; local temp-key green != operator backup. Do **not** claim B3 fully closed. Do not invent Q-ARTI-2/3 answers |
| **Axum HTTPS public cutover / nginx delete** | In-process rustls TLS 1.3 acceptor wired (host PEMs, fail-closed key mode). **`surmount.web.enable` default false** (nginx not product edge). Dual-run escape: `web.enable = true`. Module/nginx code still in tree. **:80 redirect-only bind wired** when `redirectHttpToHttps` + listen (dual-run mutex at eval; no cleartext API on :80). **Operator 2026-08-02:** production port 80 is **free** for that redirect-only path. **HTTP-01 on surmount-1** renews the Let's Encrypt production certificate that host presents (timer `surmount-cert-renew`). horizon does not have to stay online for that renewal. Public module `acme.enable` stays false. **In-process ACME scaffold (2026-08-10; A1/A2):** `instant-acme` + DNS-01 inside management-ui, **default off**; static PEMs still first-class; hermetic `mock` + **external-hook** DNS-01 challenge adapter (operator-owned executable; not a commercial DNS brand); early-renew default 30 days. **Live host (2026-08-11 free-443; 2026-08-12 mta-sts + policy):** public :443 is **surmount-manage** not Stalwart; `https://services.surmount.systems/health` **200** without `-k`. Cert is **Let's Encrypt production** (issuer YE1; browser-trusted). Intended production leaf is **20** certificate hostnames on one PEM (`with_single_cert`). Live leaf as of **2026-09-07** (CT, YE2) is still **18** names: six extra static zones apex+www (`baxterartworks.com`, `btcfur.com`, `exophiles.org`, `iantuckerstudios.com`, `nostrfurs.com`, `yiffa.app`) plus `surmount.systems`, `www.surmount.systems`, `mail.surmount.systems`, `services.surmount.systems`, `mta-sts.surmount.systems`, plus `mail.cryptoquick.com`. Missing: `cryptoquick.com` and `www.cryptoquick.com`. That hostname mismatch is why cryptoquick HTTPS fails verify. Extra-vhost HTTPS for those six is **live**. Validating A for cryptoquick apex/www succeeds (AD true). Leftover parent DS key tag 2368 is gone. The old wait-for-SERVFAIL gate is closed as a live A-lookup gate. SHA-1 parent DS digest type 1 remains standing DNSSEC quality debt in operator-facts Monday leftover; it is not the HTTPS cause. After the tree lists the two missing names, laptop `--issue` is operator-gated (Namecheap custody). `--live` does **not** detect missing certificate hostnames. Esplora Hosts stay off this leaf. Mail **is** on the production leaf (IMAP/SMTPS 993/465 YE1). Issued by **laptop DNS-01** (Namecheap; ClientIp = laptop egress; SettleSeconds=120). Host ACME stays **off**. Durable PEMs under `/var/lib/surmount/secrets/tls/`. Named renew: `just laptop-renew-cert` (`--directory` required; do **not** re-issue just to add a name already on the leaf). Apex/www public page is packaged **SurmountSystems/site** (live 2026-08-19 tip `1c84696`; not UNDER CONSTRUCTION). Private host-local `mtaStsMode=testing`; public `https://mta-sts.<apex>/.well-known/mta-sts.txt` **200** `mode: testing` (stay testing while DNS MX is eforward; do not enforce). Reports: `../.agents/reports/impl-live-le-production-laptop.md`, `../.agents/reports/impl-earn-trust-wave.md`. **Post-reboot proof PASS (2026-08-13).** Later 2026-08-18 hard cycle: health/apex **200**, IMAP Let's Encrypt including **mail**. Agents never reboot. Residual: firewall across switch, MemoryDenyWriteExecute host proof (`just e2e-host`). Day-one order: [OPS.md](OPS.md). Do **not** claim live onion or "nginx deleted from repo" without further host proof. Do **not** invent MX / DMARC / VW. Agent language: say **certificate hostnames**, not bare **SAN** (collides with storage SAN). Dual-run unused checklist: [OPS.md](OPS.md); **do not delete `modules/web.nix` without operator OK** |
| **Merciless ban + whitelist** | First path + helper scaffold: Rust ban decide + memory/file; optional kernel firewall sync via **socket-activated** `surmount-nft-ban-helper@` (Unix socket `SURMOUNT_BAN_NFT_HELPER_SOCK`; CAP_NET_ADMIN on helper unit only) or unsupported direct `nftExec`; UI keeps NNP and **no** CAP_NET_ADMIN (child setcap spawn is not the product path). DryRun does not mutate sets; Enforce apply-then-durable. Hermetic mock/tests under `just e2e`. **`remove_ban` / lab unban shipped** (helper `remove_ban` / CLI `remove-ban`; delete-element; absent element = ok). **Auth-failure BanCandidate + matrix shipped** (`decide_ban_signal` / `BanGuard::signal_unauthorized` + request-context hook; whitelist immune; Off/DryRun/Enforce). Session exchange fail and bad presented NIP-98 may signal once; missing cookie does not; 404/501 still do not auto-ban. Table: [SECURITY.md](SECURITY.md). **Not** live host bans / full Q-ACL-1..6 surface answers. Live drop: `just e2e-host` + sets `surmount-ban4`/`surmount-ban6`. fail2ban sshd still transitional sketch |
| **Leptos SSR admin/webmail** | **Multi-page console + UI depth (2026-08-01; directory live 2026-08-07):** SSR `/`, `/domains`, `/accounts`, `/system`, `/mail`, `/login` (DOGE only; no skeleton). Inventory cards, onion chip, system definition table, mail probe card. Accounts honest empty by default; `/domains` config union (primary names including derived www and mta-sts when first-class, `static_vhosts` keys, extra mail hostnames; `source` stays `config`; not Namecheap API; not Stalwart directory). **Directory trait + hermetic mock + live Stalwart client shipped** (`AppState.directory`; `unavailable` default; labeled `mock` never default-on; `stalwart` = management JMAP `x:Account/query`+`get` via Bearer token, explicit `SURMOUNT_DIRECTORY=stalwart` + host token only; list fail-closed empty). **JMAP thin 501 boundary locked (2026-08-07):** `POST /api/v1/jmap` honest 501 (`jmap_proxy_not_implemented`); mail SSR residual copy; no `/webmail` product route; hermetic anchors. Directory research: [research/stalwart-directory-api.md](research/stalwart-directory-api.md). **Account create/update API mutations shipped (2026-08-07)** (`POST/PATCH /api/v1/accounts`; auth gate + CSRF; mock + `x:Account/set` wire-mock). **Create mailbox form shipped (2026-08-14)** on `/mail` (Administrator; optional npub; User vs Administrator; map at `/var/lib/surmount/console/accounts.json` or `SURMOUNT_CONSOLE_ACCOUNTS`). **Attach npub shipped (2026-08-20):** Administrator `/mail` Grant console login pastes bech32 `npub1...`, session-bound CSRF, binds an existing mailbox so that person can log into the services portal (AuthMode nostr). Garbage/nsec refused. Directory listing not required. `/accounts` still has no create form. **Structured request logging shipped.** Still residual: hydrate islands only if clear SSR gap (parked), full Q-AUTH-1, JMAP proxy + webmail **beyond** 501, **MX still parked**, **host cutover**. Living crane rustc **1.99.0** from `nixpkgs-rust` (not host `rustPackages_1_95`); Leptos MSRV floor is >=1.88 |
| **Nostr auth end-to-end** | **Foundation shipped (2026-08-01; polish 2026-08-02):** rust-nostr NIP-98 + HMAC session cookie scaffold; `SURMOUNT_AUTH_MODE` off/nostr; env allowlist + optional allowlist file (env wins; empty fail-closed); challenge/session/me/logout + login page. **Not JS NDK.** UI honesty (auth-mode banners, `/login` when nostr). Hermetic e2e anchors list off/gate/NIP-98 session + surface audit + ban matrix (and onion unset residual). CSRF on account mutations + structured request logging shipped (2026-08-07). **Account mutation e2e hermetic anchors shipped (2026-08-07):** auth-off fail-closed, cookie CSRF (incl. PATCH), lab escape mock, unavailable 503. **Live B4 (2026-08-12):** public services console is Nostr-gated (anon `/` login, `/api/v1/domains` 401, `/health` 200); apex/www packaged **SurmountSystems/site** (2026-08-19 tip `1c84696`). Report: `../.agents/reports/impl-auth-live-b4-switch.md`. Q-AUTH-1 residual: key-loss, durable session store, first-operator bootstrap UX (do not invent). nsec never on server. |
| **Vaultwarden module** | **S7a shipped offline:** `modules/vaultwarden.nix`, management console URL/chip/Open vault, pure eval tests. Sample host enable=false. **Do not rebuild S7a.** **S7b** A0 scripts install kind + private enable fragment + smoke; live unit after operator token + target. **V4 offline:** human-store runbook + optional `secrets-export-bw-to-staging` (not activation). **Phase B offline (2026-08-11):** Axum `/vault/` reverse-proxy in management-ui (`vaultwardenProxyEnable` default off; hermetic green); not live host VW; not public HTTPS. Not SM API |
| **Operator OS secret store + deploy bridge** | Direction 2026-08-09; **S0-S4 + A0 cutover pack shipped offline:** living contract + runbook + `nix run .#secrets-install-host` + opt-in `nix run .#surmount-deploy-host -- --install-secrets` + `nix run .#surmount-host-cutover` compose (inventory, lab DNS hook, fragments) + hermetic crate tests. **Not** shipped: libsecret Rust crate, live keyring CI, S5 Rust helper, S6 live requireDeployMaterial with real values, live S7b unit / Q-SEC-SM-*. Host still needs B0+ files on box |
| **LUKS install on live VPS** | Posture docs; provider + install path open |
| **Stalwart flake input to fork** | Pattern documented; binary FOD path still primary |
| **PQConnect in surmount-server flake** | Sibling packaging uncommitted (human owns commit); path input not wired by default; 26.05 rebuild before readiness; keys never in git |
| **System rocksdb link** | Design goal; binary embeds RocksDB |
| **UDS to Stalwart HTTP** | Engine listener model IP:port on pin; loopback scaffold |
| **Production MailPlus import** | Living uid-to-person map, aliases, and import counts: `~/.agents/surmount-server/operator-facts.md`. Primary hunter mailbox imported from DS1513 (Vandelay; `.All Mail` excluded). Extra people from DS3018xs are ordinary **User** only (no console Administrator). Extra-domain same-local-part mailboxes are **not** aliases. Extra public MX not flipped. Do not alias `admin@surmount.systems` onto a person mailbox. Do not serve unowned domains. Copy helper `--host` matches IPv4 GVFS via laptop-private hint; `gio list` even when libc `[[ -d cur ]]` fails on AFP. Password on services `/mail`, not SSH `AccountPassword`. |
| **Own search product** | Future; internal FTS only now |
| **Multi-host** | Deferred |

Tree that **does** exist: flake, Surmount Stalwart FODs + service module,
transitional nginx web module (default off; dual-run escape), management-ui
Axum edge (rustls HTTPS acceptor + TLS path config, rate limit, ban decide
layer default off, **local cleartext full API** for https+Arti, redirect
helpers + optional redirect-only :80 bind; HTTP-01 renew on surmount-1
(public `acme.enable` stays false; horizon does not have to stay online);
in-process ACME DNS-01 scaffold default-off (`instant-acme`, external-hook + early-renew);
**Leptos SSR
multi-page management console** (`/`, `/domains`, `/accounts`, `/system`,
`/mail`); **nft ban helper scaffold** UDS + socket-activated oneshot with
`add_ban` / `remove_ban` / `ping`), Arti HS management-publish module
(config + optional daemon; auto cleartext backend when UI https),
deploy-secrets fail-loud options, hardening/networking + optional
accessControl nft sets, docs, scripts, local/host end-to-end harnesses
(`nix run .#e2e` / `nix run .#e2e-host`, thin `just e2e` / `just e2e-host`),
VM and pure contract checks. Crane management-ui and grok-oss use
official dist rustc 1.101.0 wrapRustcWith (`nix/rust-toolchain.nix`).
nixpkgs-rust lock `90fcc98f209dfeaaa598e945beb07f767fb5a383` stays for
non-compiler attrs (arti, cargo-auditable); that channel's rustc is still
1.100.1. Do not say nixpkgs-rust rustc is 1.101.0. Not host-channel rustc 1.99.1
on nixos-unstable-small f56b7191. Do not unify those inputs.
E2E SoT is flake apps + Rust `crates/surmount-e2e`
(not free-floating bash). Host e2e is never in `checks.*.ci`. Tor deep row is
optional on local `just e2e` only (not CI). Full hermetic anchors live outside
the aggregate today; folding **hermetic-only** into a flake check is a product
choice (cost vs safety), not required by physics. Never treat green CI as host
cutover or live onion. Validation SoT: [RESIDUAL.md](../RESIDUAL.md).

---

## 14. How to use this file after compaction

1. Read **this pin** top to bottom if context was lost.
2. For the task at hand, open **one** child doc (do not reload the whole tree
   into the parent chat).
3. Multi-file work: spawn subagents; write short reports under
   `~/.agents/reports/`.
4. Same-turn disk update when direction changes; chat is not the system of
   record.
5. Re-verify version pins before packaging claims.
6. Never invent secrets examples with real values. Never commit secrets.

---

## Related reports

Older session reports that used to live under repo `.grok/joins/` now live
on this machine under `~/.agents/reports/` (`arti-required-compaction-pin.md`
and same-day notes such as `arti-pqc-mail-docs.md`,
`hygiene-no-git-secrets.md`, `security-pqc-access.md`, `pqconnect-nix.md`).
Those notes may predate the **Arti required** correction. **This file and
living docs win** over older report prose that said Arti was optional.
