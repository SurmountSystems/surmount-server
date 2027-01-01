# Security posture

Defense-in-depth notes for the Surmount mail VPS. Design notes:
[open-choices.md](open-choices.md). Secrets detail: [SECRETS.md](SECRETS.md).
Data plane: [DATASTORES.md](DATASTORES.md). Ops: [OPS.md](OPS.md).

**Last updated:** 2026-12-10 (the rustls, ctutils, rustls-webpki and
webpki-root-certs git `[patch.crates-io]` lines are gone; the lock takes
crates.io rustls 0.23.48, ctutils 0.4.9, rustls-webpki 0.103.17 and
webpki-root-certs 1.0.12, each at or above its advisory floor; menhera is
off for this update pass per AGENTS.md *This update pass*). Prior
2026-10-24 (Cargo.lock git patches for ctutils 0.4.5,
rustls-webpki 0.103.16, webpki-root-certs 1.0.11, and i18n-config 0.4.8
without basic-toml, because menhera 10d still stops at the unpatched
registry versions; do not ignore those advisories; do not fetch crates.io
to skip the cooldown). Prior 2026-08-26 (Cargo.lock SHA-1/MD5 inventory: no sha1/md5
crates; product TLS is rustls+aws-lc-rs TLS 1.3; ring is locked as a
rustls optional dep). Prior 2026-08-20 (extra mailbox domains get the same
mail-auth DNS **and** the same hosted DNSSEC as the primary; leftover
parent DS is a SERVFAIL class to clear then sign, not leftover-unsigned).
Prior 2026-08-19 (sshd host keys: module advertises/generates
ed25519 only; live host still offers RSA until a deploy. Journald paper
trail size-capped; request log still omits Authorization/Cookie;
Onion-Location + Alt-Svc on Axum HTTPS; live Arti unit active; Tor
Browser verify still residual)

This document is posture and design, not a penetration-test report. Open
implementation details are marked honestly. Not operator-accepted unless you
say so.

### Host security elevation ladder (B0-B7)

Enabling already-shipped modules on a real box is **operator host work** with
proof gates. Sample `#mail-vps` keeps public HTTPS, `requireDeployMaterial`,
Arti, ban enforce, and production Nostr **commented** so eval needs no host
PEMs. Ordered stages (B0 preserve SSH access through B7 shrink transitional
fail2ban), proof columns, and D1 hybrid TLS honesty:
[deploy-host-local.md](deploy-host-local.md) section 6. Day-one automation:
[OPS.md](OPS.md). Residual host rows: [RESIDUAL.md](../RESIDUAL.md).

## Goals

- Run mail and product HTTPS on hardware/VPS **we control**, rebuildable from
  a flake, without a required third-party reverse-proxy CDN.
- Separate **deploy secrets**, **human vault**, and **disk encryption** so
  none is asked to do the others' job.
- Authenticate product operators/users with **Nostr cryptography** at our
  edge; keep Stalwart as the mail engine with ordinary mail credentials.
- Prefer **LUKS2** at rest when install allows; harden the live system
  regardless.

## Hash inventory (Cargo, 2026-08-26)

Best-effort `crates/Cargo.lock` parse (444 packages): **no** crate named
sha1/md5. Product rustls features `aws-lc-rs` + TLS 1.3 ServerConfig.
`ring` is still *listed* under rustls 0.23.42 in the lockfile; we did
not prove the UI binary links ring SHA-1. Git object IDs and Nixpkgs C
libraries are out of this lockfile. Full method and leftovers:
[research/hash-primitives-lockfile-2026-08-26.md](research/hash-primitives-lockfile-2026-08-26.md).

**Automated:** `just audit` is hermetic `cargo-audit audit --no-fetch --stale --deny warnings` against flake
input `advisory-db` (RustSec). A warning fails that check. `just deny` is
`cargo-deny` bans (no sha1/md5 crates) and **is** in `checks.*.ci`.
`just audit` is in `checks.*.ci`. `h2` is 0.4.16 (RUSTSEC-2026-0258
cleared). Workspace rustls is **0.23.45** (RUSTSEC-2026-0285 TLS 1.3
handshake messages across encryption-level boundaries). menhera 10d/7d
still stop at 0.23.44; 3d already lists 0.23.45. The lock uses git
`[patch.crates-io]` of rustls tag `v/0.23.45` (rev
`2976d90fd1c2db6b518700dd101b714069cfcb17`), same class as the chacha20
git patch, until 10d lists 0.23.45. Do not ignore that advisory. Do not
fetch crates.io to skip menhera. Workspace `age` is 0.12. That bump
pulls i18n-embed-fl 0.10.1, which uses proc-macro-error3.
RUSTSEC-2026-0173 is proc-macro-error2, not age. `instant`
(RUSTSEC-2024-0384) left the lock with nostr 0.45 (universal-time, not
instant).

On 2026-12-10 those git patches left the lock (see *Last updated*). The
2026-10-24 record follows.

On 2026-10-24, menhera 10d still stopped at ctutils 0.4.3, rustls-webpki
0.103.15, and webpki-root-certs 1.0.9. The lock uses git
`[patch.crates-io]` of ctutils tag `ctutils-v0.4.5` (rev
`88d6e90d4cfd2fc3333d00e13c99241507d2138f`) for
[RUSTSEC-2026-0385](https://rustsec.org/advisories/RUSTSEC-2026-0385)
(accessed: 2026-10-24), rustls-webpki tag `v/0.103.16` (rev
`8ecdcc76f56b68fda67a6adf7976f5eed5006a4c`) for
[RUSTSEC-2026-0382](https://rustsec.org/advisories/RUSTSEC-2026-0382)
(accessed: 2026-10-24), and webpki-root-certs tag `v/1.0.11` (rev
`7ebfa0b377fd0c7e0a2848f9d9b2867a4c2198cf`) for
[RUSTSEC-2026-0383](https://rustsec.org/advisories/RUSTSEC-2026-0383)
(accessed: 2026-10-24). i18n-config 0.4.8 on menhera still depends on
basic-toml ([RUSTSEC-2026-0374](https://rustsec.org/advisories/RUSTSEC-2026-0374),
accessed: 2026-10-24; unmaintained, no patched versions). The lock
patches i18n-config to kellpossible/cargo-i18n rev
`2ce7b1dfe9a8cc224288bf50cbc2a67a6de863c4`, still version 0.4.8, which
uses the toml crate. Do not ignore those four advisories. Do not fetch
crates.io to skip menhera. Drop each git line when 10d lists the
patched registry version. The audit command does not pass --ignore. The
ignore list was removed on 2026-11-25.

On 2026-09-26 the lock replaced registry faster-hex 0.10.0 with git tag
v0.10.1 (rev `c817979830ea5be2eafe0b0c99cb83b017ae2b8f`) for
RUSTSEC-2026-0306. `faster_hex::hex_decode_unchecked` on x86 and x86_64,
with AVX2, loads 32 bytes from `src` and from `src[32..]` without
requiring `src` to hold 64 bytes. menhera-cooldown 10d does not list
0.10.1 yet (published 2026-09-23), so the lock uses that public git tag
instead of the registry crate. Do not ignore RUSTSEC-2026-0306.
See [RUSTSEC-2026-0306](https://rustsec.org/advisories/RUSTSEC-2026-0306)
(accessed: 2026-09-26).

On 2026-09-26 the operator ignored two RustSec records, and only those
two. Both are type INFO, informational "unmaintained". They are not
CVEs. The OSV records have cvss null and no CVE alias. `paste`
(RUSTSEC-2024-0436) pastes identifiers inside a compile-time macro. The
dtolnay/paste repo was archived on 2024-10-06. The advisory text is only
that the project is unmaintained. It does not describe a vulnerability.
https://rustsec.org/advisories/RUSTSEC-2024-0436
`proc-macro-error2` (RUSTSEC-2026-0173) prints compiler errors when a
procedural macro fails. The author confirmed it is unmaintained. The
advisory does not describe an exploitable bug.
https://rustsec.org/advisories/RUSTSEC-2026-0173
Both entered this lock only through Leptos. The management UI is the
only product crate that depends on Leptos. Its source does not call
paste or proc-macro-error. The crates run inside rustc while the UI is
compiled. They are not in the mail server process and not in the running
management UI process. A lockfile pin means a later crates.io upload
does not enter the build until someone updates the lock. Do not vendor
Leptos to clear paste. The audit command does not pass --ignore. The
ignore list was removed on 2026-11-25. paste 1.0.15, advisory
RUSTSEC-2024-0436, has no patched release. Dependents in Cargo.lock are
either_of 0.1.9, leptos 0.8.23, reactive_graph 0.2.16, reactive_stores
0.4.4, and tachys 0.2.19. The ignore was not put back. heapless 0.8.0 is
below the patched line >=0.9.4 (RUSTSEC-2026-0580). faster-hex 0.10.1
requires heapless ^0.8 when alloc is off. nostr 0.45.7 requires
faster-hex ^0.10. Heapless 0.9 was not forced onto that requirement. No
ignore was added. just audit-remote has not been run since the ignore
was removed. Do not claim a new exit code.
proc-macro-error3 stays because i18n-embed-fl 0.10.1 uses it. See
`.cargo/audit.toml` and
[research/cargo-audit-2026-08-26.md](research/cargo-audit-2026-08-26.md).
Bump the DB with `nix flake update advisory-db`.

Operator decision 2026-12-15 15:10 (supersedes the 2026-12-10 ten-ID
ignore and the "no ignore" statements above): one cargo-audit ignore,
RUSTSEC-2024-0436 only (paste 1.0.15 via leptos; maintainer gbj keeps
paste, [leptos issue 3685](https://github.com/leptos-rs/leptos/issues/3685),
accessed: 2026-12-15). Heapless IDs are not ignored. `--deny warnings`
stays, so any other advisory fails. The same ignore is in
`.cargo/audit.toml`, deny.toml, and flake.nix `checks.*.cargo-audit`.
deny.toml also has per-crate license exceptions: CDLA-Permissive-2.0
for webpki-root-certs and BSL-1.0 for xxhash-rust.

On 2026-10-03 `just audit-remote` ran `checks.x86_64-linux.cargo-audit` against advisory-db rev `ef6173cbc5c50ec8166f9a5b28f07834144373ee` (locked the same day). cargo-audit 0.22.1 loaded 1290 advisories and scanned 481 crate dependencies in the existing repo-root `Cargo.lock`. The command exited 0. It printed no new RustSec id and no CVE name. The advisory files for the two ignored records still have no `aliases` field and no CVE name: RUSTSEC-2024-0436 (`paste`, informational unmaintained) and RUSTSEC-2026-0173 (`proc-macro-error2`, informational unmaintained). `--deny warnings` stayed on. No third ignore was added. This scan did not refresh `Cargo.lock`. The worktree lock later had 479 package name lines. The cargo-audit constituent inside `just check-remote` scanned those 479 dependencies and that derivation completed with no new RustSec id. The CI aggregate did not finish, because the builder SSH connection failed. A later `cargo update` needs the same check again.
See [RUSTSEC-2024-0436](https://rustsec.org/advisories/RUSTSEC-2024-0436)
and [RUSTSEC-2026-0173](https://rustsec.org/advisories/RUSTSEC-2026-0173)
(accessed: 2026-10-03).

On 2026-10-09, for the lock-and-suite wave named 2026-10-05, `just audit-remote` ran `checks.x86_64-linux.cargo-audit` against the same advisory-db rev `ef6173cbc5c50ec8166f9a5b28f07834144373ee`. The derivation was already in the local store, so the Nix build was a cache hit and exited 0. `nix log` for that output was empty. The same cargo-audit 0.22.1 command line (including `--deny warnings` and the two ignores) was run from those store inputs so the text could be recorded. It loaded 1290 advisories and scanned 479 crate dependencies in the current repo-root `Cargo.lock`. Exit 0. It printed no RustSec id and no CVE name. The same command without those two ignores also exited 0 and printed no RustSec id and no CVE name. The locked advisory files still have no `aliases` field and no CVE name: RUSTSEC-2024-0436 (`paste`, informational unmaintained) and RUSTSEC-2026-0173 (`proc-macro-error2`, informational unmaintained). Both crate names are in this lock. No third ignore was added. This scan did not refresh `Cargo.lock`. The builder account has no cargo config and no menhera index. Menhera is only in the laptop cargo config, so this wave did not run `cargo update`.
See [RUSTSEC-2024-0436](https://rustsec.org/advisories/RUSTSEC-2024-0436)
and [RUSTSEC-2026-0173](https://rustsec.org/advisories/RUSTSEC-2026-0173).
The text checked on 2026-10-09 is the locked advisory-db copy at that rev, not a new fetch of those pages.

### Suite, 2026-10-09

Lock-and-suite wave named 2026-10-05. These commands ran on 2026-10-09. `cargo update` was not run here, because menhera is only in the laptop cargo config. The builder account has no cargo config.

- `just audit-remote` exited 0. Result is the paragraph above. No new RustSec id and no CVE name.
- `just check-remote` exited 0. No ssh-ng drop. The log had 209 `test result: ok` lines and no `test result: FAILED`.
- `just check-heavy` exited 0. The mail VM test script finished in 98.69 seconds. Forcing `max-jobs = 0` is not part of that recipe. One earlier attempt that did force it exited 1, because the VM run needs `kvm` and `nixos-test` and the remote builder does not advertise those features. That was not an ssh drop, and it was not a second loop of a failed recipe run.
- `just deploy-dry-run` exited 0. It printed the planned copy and switch and did not connect. `just deploy` was not run. `--install-secrets` was not passed.

On 2026-10-10, after `cargo update` (cargo 1.99.0, menhera index, 0 packages moved), `just audit-remote` ran `checks.x86_64-linux.cargo-audit`. It exited 0. The Nix build log loaded 1290 advisories and scanned 481 crate dependencies in this repo-root `Cargo.lock`. It printed no RustSec id and no CVE name. The builder log also printed `warning: couldn't open crates.io index` (os error 2) under `--no-fetch`. That is not an advisory. Replaying that same `cargo-audit` 0.22.1 command from the derivation's store inputs also exited 0, printed the same 1290 and 481 counts, and printed no RustSec id. `--deny warnings` stayed on. Ignores stayed RUSTSEC-2024-0436 (`paste`) and RUSTSEC-2026-0173 (`proc-macro-error2`). No third ignore was added. The lock hash scanned is `sha256-YvPc+++PxY6cDk8ocpI6pVe5CJpTm91I969M5Tu5Fg8=`, the same as the repo `Cargo.lock`. Ceiling crates stayed reqwest 0.12.28, tower-http 0.6.11, rustls 0.23.45, and nostr 0.45.5.
See [RUSTSEC-2024-0436](https://rustsec.org/advisories/RUSTSEC-2024-0436)
and [RUSTSEC-2026-0173](https://rustsec.org/advisories/RUSTSEC-2026-0173)
(accessed: 2026-10-10).

On 2026-10-18, `cargo update -p paste -p leptos -p either_of -p reactive_graph -p reactive_stores -p tachys` on the menhera-cooldown index locked 0 packages. `paste` stayed 1.0.15. `proc-macro-error2` is not in `Cargo.lock`. The locked advisory for RUSTSEC-2024-0436 has `patched = []`. The locked advisory for RUSTSEC-2026-0173 has `patched = []` and names `proc-macro-error2`. cargo-audit 0.22.1 with `--deny warnings` and no ignore, against that advisory database and this lock, exited 1 and reported only RUSTSEC-2024-0436. On that date, `checks.*.cargo-audit` ran the same command with `--ignore RUSTSEC-2024-0436`. The audit command does not pass --ignore. The ignore list was removed on 2026-11-25. A `[patch.crates-io]` of paste to pastey 0.2.3 was rejected as the same source, and a path patch of package `pastey` version 1.0.15 was not used in the crate graph. Leptos 0.8.22 and 0.9.0-rc0 still depend on `paste` 1.0. Do not vendor Leptos to clear paste.
See [RUSTSEC-2024-0436](https://rustsec.org/advisories/RUSTSEC-2024-0436)
and [RUSTSEC-2026-0173](https://rustsec.org/advisories/RUSTSEC-2026-0173)
(accessed: 2026-10-18).

## Non-goals (this doc)

- Live Vaultwarden unit / first admin user (S7b host residual after token;
  S7a module offline done; A0 `host-cutover --with-vaultwarden` scripts
  install kind + enable fragment; sample host stays enable=false).
- Full public / onion exposure design for VW (operator residual; no invented
  Q-ARTI answers).
- Actually reformatting a live VPS with LUKS this turn.
- Claiming FDE stops a malicious cloud hypervisor with live memory access.
- Claiming Vaultwarden encrypts Stalwart/RocksDB mail data.

## Threat model (sketch)

| Threat | Mitigations (layered) | Residual |
|--------|----------------------|----------|
| Stolen disk / volume snapshot offline | LUKS2 FDE; provider volume encryption if any | Hypervisor live peek; bad unlock key handling |
| Git leak of repo | **Zero secret material in public tree** (plain or ciphertext); secrets host/out-of-band only | Operator accidentally commits secrets; still scrub and rotate |
| Laptop age key theft | Operator OPSEC; optional separate deploy keys; Vaultwarden for day-to-day human secrets | If age key + host ciphertext both leak, deploy secrets burn |
| Stolen VPS root while running | SSH keys only; fail2ban; minimal ports; no CF as excuse for weak origin | Rootkits; 0-days; weak app auth |
| Credential stuffing on web UI | Nostr signatures (not password reuse); rate limits; allowlists | Stolen nsec; XSS stealing session |
| Mail protocol abuse | Stalwart limits, greylist/spam, fail2ban careful expansion | Volume floods; reputation if open relay misconfig |
| Backup exfil | restic encryption; separate restic password in sops + offline copy | Backup repo ACL mistakes |
| Supply chain (nixpkgs, crates) | flake.lock pins; prefer minimal deps; review upgrades | Upstream compromise |
| Legacy site RCE | **Static files only**; no PHP for old content | Edge bugs; upload pipeline mistakes |
| CDN/MitM dependency | No required Cloudflare hop; our TLS | Operator DNS mistakes |

## No Cloudflare required path

See [EDGE_AND_TLS.md](EDGE_AND_TLS.md) and open-choices.

- A/AAAA for mail and services point **at the VPS**.
- We own TLS termination, rate limits, and basic abuse controls.
- DNS may still use any registrar (including Cloudflare **DNS-only**).
- Do not design features that only work behind CF Access/Workers/Tunnel/WAF.

## Network and edge

- Public: 25, 465, 587, 993, 4190, 80/443 (and SSH on a chosen port).
- Loopback only: management-ui, Stalwart HTTP, Vaultwarden (when enabled;
  default rocket 127.0.0.1:8222; world bind needs allowNonLoopbackListen).
- Edge: nginx transitional-to-delete -> Rust target (operator direction
  2026-07-30); UDS preferred for local backends. See EDGE_AND_TLS.md.
- Hardening: `modules/hardening.nix` (SSH, light fail2ban; optional
  `accessControl` nft sets). When hardening is on, sshd **hostKeys** is
  exactly one ed25519 key at `/etc/ssh/ssh_host_ed25519_key`. The
  daemon used to also offer RSA (NixOS 26.05 default is rsa-4096 +
  ed25519). Clients already preferred ssh-ed25519. This module stops
  generating and advertising rsa. Live deploy is leftover: the running
  host still advertises RSA until a `deploy-host` switch. Dropping rsa
  from `hostKeys` does **not** delete leftover RSA files on disk.
  **PQ honesty:** dropping RSA host keys is classical SSH hygiene.
  Ed25519 is not post-quantum. OpenSSH host keys are not PQ. PQConnect
  is a separate userspace path; it is not a host-key swap. Do not claim
  this change is PQ. Ban path: rate limit + ban decide (`ban.rs`),
  enforcement default off. Target remains merciless ban + whitelist +
  last-used; Q-ACL-* open. See
  [research/access-control-fail2ban.md](research/access-control-fail2ban.md)
  and [EDGE_AND_TLS.md](EDGE_AND_TLS.md) operator end-to-end recipes
  (`nix run .#e2e` / `nix run .#e2e-host`, or `just e2e` / `just e2e-host`).
  Not a full WAF and not Cloudflare-dependent.
- PQC: management-ui **rustls + aws-lc-rs** with `prefer-post-quantum` offers
  hybrid **X25519MLKEM768** first among default kx groups (**D1**; hermetic
  unit proof of provider groups, not automatic live-host hybrid negotiation).
  Host probe after B1: `nix run .#surmount-tls-hybrid` (env
  `SURMOUNT_E2E_BASE_URL`; exit 2 BLOCKED if unset; not CI cutover).
  PQConnect is a **separate** path-layer track (**D2**;
  not a substitute for D1). Research:
  [research/pqconnect-and-pqc.md](research/pqconnect-and-pqc.md); referenced in
  [EDGE_AND_TLS.md](EDGE_AND_TLS.md), [deploy-host-local.md](deploy-host-local.md).
- **Mail auth classical dual-sign (operator direction 2026-08-11):** Day-1
  DKIM is **Ed25519 + RSA-4096** (selectors `stalwart` / `stalwart-rsa`).
  Best algorithms receivers accept today. **Neither is post-quantum**; larger
  RSA does not buy meaningful quantum resistance (Shor). Do not claim PQ from
  RSA-4096. When IETF/receivers support PQ or hybrid mail auth, Surmount
  tracks that residual separately from D1 TLS hybrid and D2 PQConnect.
  Checklist and paths: [DNS.md](DNS.md) *Hardness and quantum honesty*.
- **Mail records on every mailbox domain (operator 2026-08-20):** extra
  domains this host sends or receives through (examples:
  `cryptoquick.com`, `baxterartworks.com`) get the **same** mail-auth DNS
  as the primary, **including primary-class DNSSEC** (Namecheap hosted
  **DNSSEC Status ON**; ECDSA P-256 SHA-256 algorithm 13 acceptable for
  now): working Namecheap hosted DNS, SPF, dual DKIM TXT, DMARC
  at the operator-directed policy (live mailbox `_dmarc` is
  `p=quarantine`; do **not** use `p=reject`; Baxter intended is
  `p=quarantine`; public `_dmarc.baxterartworks.com` may stay NXDOMAIN
  while EmailType is FWD), TLS-RPT, CAA, MTA-STS on names this cert and
  this host actually serve. Do **not** harden only `surmount.systems`.
  A leftover parent **DS** with no matching child DNSKEY is a DNSSEC
  honesty fail: validating resolvers SERVFAIL the zone (`cryptoquick.com`
  was that class). That leftover is a SERVFAIL **bug to clear then
  sign**, not a reason to leave the zone unsigned. We asked cryptoquick
  OFF only because leftover DS 2368 (alg 13, digest type 1 SHA-1) had no
  DNSKEY. Operator wants ON same as `surmount.systems`. Do **not** re-add
  2368 by hand. DS digest type 1 (SHA-1) is also a fail, even if a
  DNSKEY exists. Static-site-only extra vhosts are not automatically
  mail domains. Public MX on registrar eforward is a **fail** for a
  claimed mailbox (`domain-audit`; `--live set-mx` is not a flip while
  EmailType is FWD). See also: [DNS.md](DNS.md),
  [COMPACTION-PIN.md](COMPACTION-PIN.md), [../AGENTS.md](../AGENTS.md).
- **Arti onion/hidden services (REQUIRED):** services must be reachable via
  Arti HS alongside clearnet; HS keys never in git; not a clearnet edge
  replacement. Clearnet HTTPS advertises the onion with **Onion-Location**
  and **Alt-Svc** (apex, www, services, extra static Hosts, MTA-STS;
  one v3 per public HTTP Host; Onion-Location is that Host's onion root
  plus path; process-start load; restart after hostname/env/map/static-vhost
  change). Live unit
  `surmount-arti-hidden-service` is **active** (2026-08-17); Tor Browser
  verify and operator HS backup remain residual. Do **not** claim B3 fully
  closed. [research/arti-and-secrets-manager.md](research/arti-and-secrets-manager.md),
  [COMPACTION-PIN.md](COMPACTION-PIN.md) section 7,
  [EDGE_AND_TLS.md](EDGE_AND_TLS.md).

## Identity: Nostr product auth (high level)

Proposed direction (open-choices). Product mode for operators is **Nostr** at
the Axum edge (not HTTP Basic, not a password farm).

### Public edge policy (2026-08-12)

| Situation | Required |
|-----------|----------|
| **Public** product HTTPS / non-loopback operator console (services Host) | `authMode = "nostr"` + host session secret + allowlist |
| Loopback / lab / `just dev` | `authMode = "off"` allowed (open console; not public-safe) |
| Apex / www Host | Public packaged SurmountSystems/site (not the console); orthogonal to Nostr gate |

When mode is **off**, middleware does **not** gate routes: anonymous visitors
see full console HTML and inventory APIs. That is **lab only**. Do not leave
the live services Host on auth-off.

**Host enable (B4):** install `session-secret` and `nostr-allowlist` on Domain
B, set private host-local `authMode = "nostr"` (plus paths and
`publicBaseUrl`), switch, prove login redirect / API 401 / health 200. Full
operator runbook and proof curls: [OPS.md](OPS.md) section *Production Nostr
auth on the public edge (B4)*. Secrets shapes: [SECRETS.md](SECRETS.md).
Edge wording: [EDGE_AND_TLS.md](EDGE_AND_TLS.md).

**Footgun guard (product):** public primary edge + auth-off is refused
(binary + Nix assert). Lab/CI keep auth-off on loopback.
**Live B4 (2026-08-12):** public services is Nostr-gated (anon `/` login,
`/api/v1/domains` 401, `/health` 200). Apex/www serve packaged
`SurmountSystems/site` (2026-08-18).
Q-AUTH-1 still open. Report: `.agents/reports/impl-auth-live-b4-switch.md`.

### What we do

- Operators (later users) prove control of a Nostr keypair (**npub** public,
  **nsec** private, never stored by us).
- HTTP APIs prefer **[NIP-98](https://nips.nostr.com/98)**: ephemeral event
  kind `27235`, tags `u` (absolute URL) and `method`, optional `payload`
  SHA-256, short `created_at` window; header
  `Authorization: Nostr <base64(event)>`.
- **Foundation (2026-08-01):** management-ui verifies NIP-98 with **rust-nostr**
  (`nostr` crate; not JS NDK). Scaffold session is an HMAC-signed HttpOnly
  cookie (`SURMOUNT_SESSION_SECRET` host-only). Allowlist via
  `SURMOUNT_NOSTR_ALLOWLIST` (env) or optional `SURMOUNT_NOSTR_ALLOWLIST_FILE`
  (same parse rules; **env wins** when non-empty). Empty allowlist is
  fail-closed. Mode `off` default for local dev / loopback only. Full Q-AUTH-1
  (durable store, bootstrap UX, key-loss) still residual (do not invent product
  answers here).
- After login, **sessions** (cookie or server-side) are expected so SSR pages
  are usable without signing every GET (exact design open).
- **[NIP-42](https://nips.nostr.com/42)** is relay AUTH; relevant if we speak
  relay protocol, not a drop-in browser session by itself.

### What Stalwart does

- Holds **mail accounts** and protocol auth (passwords, app passwords, OAuth
  device flows as configured).
- Supports external **OIDC/LDAP/SQL** directories
  ([OIDC backend](https://stalw.art/docs/auth/backend/oidc/)) and can act as
  OIDC provider/client. That is **not** the same as Nostr.
- **Does not** natively verify Nostr npub signatures unless we build a bridge.

### Mailbox password hashing

The management UI does **not** hash mailbox passwords in the browser or in
Axum. `POST /api/v1/accounts/password` sends the plaintext secret only over
the already-authenticated operator session to loopback Stalwart
(`x:Account/set` `credentials.0` `@type Password`). The engine hashes.

Stalwart tag v0.16.24 (source re-checked 2026-10-03; the live pin in `nix/packages/stalwart-mail.nix` is **0.16.27** and the 1.x cutover target is **1.2.4** as of 2026-12-12; the Argon2id default was not re-read on the 1.2.4 tag) uses
`Authentication.passwordHashAlgorithm`. The enum default is **Argon2id**.
Source (tag `v0.16.24`, re-checked 2026-10-03):

- `crates/registry/src/schema/enums.rs`: `PasswordHashAlgorithm` `#[default]
  Argon2id`
- `crates/registry/src/schema/structs.rs`: `Authentication` field
  `password_hash_algorithm: PasswordHashAlgorithm`
- `crates/directory/src/core/secret.rs`: `hash_secret` for `Argon2id` calls
  `Argon2::default().hash_password`

Tag `v0.16.24` `structs_impl.rs` does not mention `password_hash_algorithm`.
The 0.16.15 citation of an explicit `impl Default for Authentication` in
that file is not in this tag.

Public docs (same default; accessed: 2026-08-14):
[Passwords](https://stalw.art/docs/auth/authentication/password/) and
[Authentication.passwordHashAlgorithm](https://stalw.art/docs/ref/object/authentication/#passwordhashalgorithm)
(`argon2id` | `bcrypt` | `scrypt` | `pbkdf2`).

Policy runs at **set time**. Existing empty mailbox credentials stay empty
until the operator sets a password. Changing the algorithm later does not
rewrite stored hashes; IMAP still verifies known prefixes (`$argon2`, and
others listed on the Passwords page).

Optional host pin (not auto-applied; default is already Argon2id):

```bash
stalwart-cli update Authentication --field passwordHashAlgorithm=argon2id
```

Verify: `stalwart-cli get Authentication` and confirm
`passwordHashAlgorithm` is `argon2id`.

### Bridge pattern

```text
Browser --NIP-98/session--> Axum/Leptos --maps npub--> role + mailbox
                                |
                                +-- service creds / managed tokens --> Stalwart
MUA --app password--> Stalwart (IMAP/SMTP)   [issued via admin after Nostr login]
```

Open: first-operator bootstrap allowlist, key-loss recovery, whether Surmount
ever becomes an OIDC IdP that Stalwart trusts.

## Secrets: three layers

Full write-up: [SECRETS.md](SECRETS.md). Summary:

| Layer | Tool | Protects | Does not replace |
|-------|------|----------|------------------|
| **A. Deploy** | sops-nix + age (host-local) | Service secrets on host at activation; **never in public git** | Human UX vault; FDE |
| **B. Human vault** | Vaultwarden (S7a offline done; S7b scripted by host-cutover after token) | Operator passwords/TOTP/notes | Deploy secrets at rebuild; mail store crypto |
| **C. Disk** | LUKS2 | Offline disk/snapshot; unlock material **never in git** | Running OS compromise |

**NEVER secrets in git** (plain or ciphertext). [hygiene.md](hygiene.md).

**agenix:** not dual-stacked; sops-nix primary only.

**Vaultwarden** ([upstream](https://github.com/dani-garcia/vaultwarden/)):

- Surmount wrap: `surmount.vaultwarden.*` over stock `services.vaultwarden`
  (default enable false on sample host). Offline S7a shipped; S7b enable path
  scripted by A0 host-cutover after token (live unit host-gated). Detail:
  [SECRETS.md](SECRETS.md) section 5.
- Defaults: SQLite, loopback Rocket (`127.0.0.1:8222`), `SIGNUPS_ALLOWED`
  forced false, `configureNginx` refused (Axum-first edge; no nginx product
  edge for VW).
- **Public path (optional):** `managementUi.vaultwardenProxyEnable` reverse-
  proxies `/vault/` (configurable) on the Axum edge to loopback Rocket.
  Vaultwarden login is SoT on that path day-one (no Nostr gate). WebSocket
  Upgrade is forwarded. Admin CSP is not applied to proxied VW responses
  (frame denial still applied; do not iframe VW into the console). Prefer
  after public https edge is real. Console Open vault becomes same-origin
  path when proxy is on. Default off on sample host.
- Without path proxy: console still surfaces operator-published URL / loopback
  derive as an external link ("not reverse-proxied here").
- **Admin token:** host EnvironmentFile path only
  (`adminTokenEnvFile`, e.g. `/run/surmount-secrets/vaultwarden/admin.env`
  via `nix run .#secrets-install-host`). Never inline in Nix config /
  `extraConfig` (stock config is store-bound and world-readable). Not
  "sops-inline secret string" as the product path. Never log ADMIN_TOKEN
  through the path proxy.
- Backups of `/var/lib/vaultwarden` are critical when live (restic paths are
  operator residual until enable).
- Chicken-and-egg: needs domain B host file to start; cannot supply secrets to
  pure flake eval; never activation feed for other units.

## LUKS2 full disk encryption on NixOS VPS

**sops-nix does not unlock LUKS2.** Deploy-secret decrypt runs at activation
after root is mounted. Research (patterns, chicken-and-egg):
[research/luks2-and-deploy-secrets.md](research/luks2-and-deploy-secrets.md).

### Capability

NixOS supports LUKS/LUKS2 well:

- `boot.initrd.luks.devices.*`
- [Full Disk Encryption wiki](https://wiki.nixos.org/wiki/Full_Disk_Encryption)
- [Remote disk unlocking](https://wiki.nixos.org/wiki/Remote_disk_unlocking)
  (SSH/dropbear in initrd)
- **disko** for declarative partition+LUKS layouts
- **nixos-anywhere** can upload disk encryption keys at install
  ([howto](https://nix-community.github.io/nixos-anywhere/howtos/secrets.html))
- `systemd-cryptenroll` for TPM2/FIDO2 where hardware exists

### VPS reality

- Many provider "NixOS images" boot **unencrypted root**.
- FDE usually means **custom install**: nixos-anywhere + disko, custom ISO,
  or rescue-environment reformat (downtime).
- Most VPS **lack a useful TPM** for unattended unlock you control.
- Headless unlock choices:

  | Method | Pros | Cons |
  |--------|------|------|
  | Passphrase via initrd SSH | Simple, well documented | Manual after every reboot/crash; network must come up in initrd |
  | Tang/Clevis | Unattended if Tang up | Extra infra; network trust story |
  | TPM2 enroll | Unattended on bare metal | Rare/absent on VPS; PCR fragility; weak vs stolen whole machine |
  | Host-local keyfile on unencrypted boot | Convenience | Often **weaker** (key next to ciphertext); never from git |
  | sops-nix decrypt of keyfile on root | N/A for root unlock | **Too late**; root already must be open |
  | Any unlock material in public git | Forbidden | Plain or ciphertext; do not suggest |

### Recommended Surmount posture

1. **Prefer** providers/workflows that allow LUKS2 root via disko +
   nixos-anywhere (or equivalent) on greenfield or planned reinstall.
2. Plan **initrd SSH + passphrase unlock** as the default remote story
   (Option 1) unless better hardware appears; document NIC modules and
   static/DHCP in initrd.
3. Keep LUKS passphrases / recovery keys **offline** (paper, USB, human vault
   not only on this disk). **Never in git** (plain or encrypted).
4. Treat provider "encrypted volume" checkboxes as optional extra, not a
   substitute for OS LUKS we understand.
5. **Interim:** running on an unencrypted provider image is allowed with
   residual risk accepted until reinstall; do not pretend FDE exists.
6. Do **not** claim sops-nix configures FDE or unlocks root.
7. Do **not** store LUKS keyfiles as sops ciphertext in the public repo.

### What FDE does and does not do

**Does:** raise cost of offline disk theft, abandoned disks, many snapshot
exfil scenarios when the volume is locked.

**Does not:** stop root on a running system, malicious host ops with memory
access, ransomware already executing as root, or replace application auth.

## Auth failure to ban matrix (management-ui)

Accurate to code in `crates/management-ui/src/main.rs` (not aspirational
Q-ACL-1 surface answers). Enforcement still depends on
`SURMOUNT_BAN_ENFORCEMENT` (`off` = signal ignored, `dry-run`/`enforce` =
record; whitelist never banned). Hermetic tests:
`surface_audit_404_and_501_do_not_auto_ban`,
`auth_failure_ban_matrix_signals_and_skips`.

| Surface | Condition | Calls `signal_unauthorized`? |
|---------|-----------|------------------------------|
| `POST /api/v1/auth/session` | Event parse fail (missing/malformed body or Authorization) | **Yes** |
| `POST /api/v1/auth/session` | NIP-98 verify fail (sig, allowlist, skew, `u`, method) | **Yes** |
| Protected HTML/API (mode=nostr) | Missing session cookie and no `Authorization: Nostr` | **No** (gate only: redirect `/login` or 401) |
| Protected path | `Authorization: Nostr` present and error is BadSignature, NotAllowlisted, WrongKind, Skew, UrlMismatch, or MethodMismatch | **Yes** |
| Protected path | `Authorization: Nostr` present but unparseable (Malformed) | **No** (log gate only; not in ban match list) |
| Unknown HTML path | mode=nostr: temporary redirect to `/login` (gate); mode=off: 404 | **No** |
| Unknown `/api/...` path | mode=nostr without credentials: 401 gate | **No** |
| `POST /api/v1/jmap` | 501 when reached (auth off or authenticated); under mode=nostr without credentials the gate returns 401 first | **No** ban either way |
| `GET /health` | Always public | **No** |

Structured logs on auth fail use surface + `auth_error_kind` only (no cookie,
nsec, Authorization, or event JSON). Full Q-ACL-1 (which other mail/HTTP
surfaces must raise the hook) remains open.

## Application hardening (product UI / webmail)

- Nostr auth + short-lived NIP-98 windows; bind session to expectations
  (HTTPS, Secure cookies, sensible SameSite) when sessions exist.
- **Session cookie (shipped scaffold):** `surmount_session` is **HttpOnly**,
  **SameSite=Lax**, **Path=/**; **Secure** is set when listen mode is HTTPS
  (`secure_cookies` from `listen_mode.is_https()`). SameSite=Lax already
  blocks most cross-site POSTs from carrying the cookie.
- **CSRF (shipped):** cookie-authenticated mutations use **double-submit**
  except mailbox password, create mailbox, and grant-console. Session
  exchange and authenticated `GET /mail` set **HttpOnly** `surmount_csrf`
  (Path=/, SameSite=Lax, Secure when HTTPS) as a belt. `GET /mail` embeds a
  **session-bound** token (HMAC of the session cookie with purpose
  `surmount-csrf-session-v1`) in `#mailbox-csrf` / `#mailbox-create-csrf` /
  `#mailbox-grant-csrf` and is `Cache-Control: no-store`.
  `POST /api/v1/accounts/password`, `POST /api/v1/accounts`, and
  `POST /api/v1/accounts/console` verify `X-CSRF-Token` / JSON `csrf`
  against that session HMAC (constant-time). The CSRF cookie may be absent;
  session + matching hidden/header token is enough. Session + empty/wrong
  token is **403**. No session is **401**.
  `POST /api/v1/auth/logout` still requires double-submit cookie+header.
  `PATCH /api/v1/accounts/{id}` still requires double-submit when a session
  cookie is present (NIP-98-only or lab auth-off escape skips CSRF).
- **Create mailbox is Administrator only (2026-08-14).** No public signup.
  Auth-off create is **403** without the lab directory escape. Console User
  is **403** even if they POST the form. Stalwart create is always engine
  **User** (never Stalwart Admin from the portal). Reserved local-part
  `admin` is refused. Map file
  `/var/lib/surmount/console/accounts.json` is owner `surmount-ui` mode
  **0600**; writes are temp-then-rename; existing symlink, directory, or
  world-writable inode is refused. Role is re-read from the map on every
  request. Cookie stays `{ sub, exp }` only. Host allowlist keys with no
  map row stay Administrator. User npubs are not copied to the allowlist.
- **Attach npub is Administrator only (2026-08-20).** `/mail` Grant console
  login posts `POST /api/v1/accounts/console` with session-bound CSRF.
  Bech32 `npub1...` (or hex) is validated; garbage and nsec are refused
  without echoing the token. Directory listing may stay unavailable; the
  bind writes the console map so that npub can log into the services
  portal (AuthMode nostr). User npubs stay in the map, not the host
  allowlist. Q-AUTH-1 is unchanged.
- **Baseline security headers (shipped on management router):**
  `Content-Security-Policy` lean for SSR admin (`default-src 'self'`, no
  third-party hosts; `script-src` with per-request nonce for `/login`
  NIP-07 inline script; `style-src 'self' 'unsafe-inline'` for DOGE CSS;
  `frame-ancestors 'none'`), `X-Content-Type-Options: nosniff`,
  `Referrer-Policy: no-referrer`, `X-Frame-Options: DENY`.
  **Onion-Location + Alt-Svc (2026-08-17, every public Host 2026-08-20;
  per-site v3 2026-09-11):**
  emitted on mapped HTTPS 2xx/3xx (apex, www, services, extra static
  Hosts, MTA-STS; one v3 per Host; Onion-Location is
  `http://{that-host-onion}{path}`).
  Not on `.onion` Host, not on the `:80` redirect router, not on the
  local Arti cleartext bind. Mail unmapped. 4xx/5xx emit nothing.
  Mapping is loaded at process start (no hot-reload). Dump on
  `GET /api/v1/system` `onion_discovery` (admin-gated when Nostr on).
  Header presence is not a Tor Browser Alt-Svc upgrade proof.
- Full webmail CSP / attachment sandbox remains residual (hostile email HTML).
- Rate-limit auth endpoints at edge and app.
- Do not expose Stalwart admin on the public internet long-term.
- Attachments: size limits, content-type caution, no drive-by exec paths.
- **Operator-only request and TLS logs (journald).** The Axum edge writes
  structured `http_request` and `tls_handshake_failed` lines to journald
  (`surmount-management-ui`; info on stdout, WARN+ on stderr). They are
  not world-readable and are not dumped on any HTTP route (`/health` and
  `/api/health` stay status JSON only). Do not add a public log viewer or
  write access logs under `/var/log` / `/var/lib/surmount`. Operators
  read via `just host-logs` or `journalctl -u surmount-management-ui`
  over SSH. Fields omit query content, cookies, Authorization, PEM, and
  cert bytes. Peer IP is a journal field only. Persistent journal is
  size-capped (`surmount.logging`; scaffold SystemMaxUse 1G, not a guest
  disk SKU). Never log passwords, tokens, or HS keys. Detail:
  [OPS.md](OPS.md) *Logging*.

## Backups and recovery (security-relevant)

- restic (or equivalent) for `/var/lib/stalwart-mail`, Vaultwarden data,
  and other state; password from sops. Prefer stop-service or FS snapshot
  consistency for RocksDB (DATASTORES.md).
- Separate offline copies of: age identities, LUKS recovery, restic password,
  Vaultwarden admin recovery.
- Test restore drills; a backup never restored is unproven.

## Intentional architecture diagram

```text
                     +---------------------------+
                     | Operators / users         |
                     | - Nostr nsec (client)     |
                     | - Vaultwarden clients     |
                     +-------------+-------------+
                                   |
           +-----------------------+-----------------------+
           | HTTPS (our edge)                              | (human apps)
           v                                               v
  +------------------+                           +------------------+
  | Axum + Leptos    |  optional /vault/ path    | Vaultwarden      |
  | Nostr verify     |  proxy to loopback Rocket | (Bitwarden API)  |
  | admin + webmail  |  (or console link only)  | passwords/TOTP   |
  +--------+---------+                           +--------+---------+
           | service tokens / JMAP                         ^
           v                                               |
  +------------------+                    host EnvironmentFile
  | Stalwart         |                    (domain B ADMIN_TOKEN)
  | mail + RocksDB   |                    never store-bound secret
  +--------+---------+
           |
  =========+==========  LUKS2 (preferred) wraps block device
  | root FS + data   |
  | deploy decrypt-> |  age key on host; secrets host-local only
  | /run/secrets     |
  ===================

  public git: ZERO secrets (plain or ciphertext)
  LUKS unlock material: never in git
  no required Cloudflare hop
  Arti onion/HS REQUIRED (alongside clearnet; live unit + discovery
  headers 2026-08-17; Tor verify / HS backup residual)
  single VPS (multi-host deferred)
```

## Related modules and docs

| Path | Role |
|------|------|
| `modules/hardening.nix` | SSH (ed25519 host key only; no rsa generate/advertise) / transitional fail2ban sketch; merciless target in header |
| `modules/networking.nix` | Firewall ports |
| `modules/secrets.nix` | sops-nix wiring |
| `modules/web.nix` | edge TLS (transitional nginx) |
| [SECRETS.md](SECRETS.md) | Full secrets story |
| [OPS.md](OPS.md) | Logs, scripts, runbooks |
| [EDGE_AND_TLS.md](EDGE_AND_TLS.md) | Edge/TLS/no CF; Arti HS required |
| [COMPACTION-PIN.md](COMPACTION-PIN.md) | Compaction reload pin |
| [research/luks2-and-deploy-secrets.md](research/luks2-and-deploy-secrets.md) | sops vs LUKS |
| [research/pqconnect-and-pqc.md](research/pqconnect-and-pqc.md) | PQConnect + TLS PQ |
| [research/arti-and-secrets-manager.md](research/arti-and-secrets-manager.md) | Arti HS + VW vs SM |
| [research/access-control-fail2ban.md](research/access-control-fail2ban.md) | Ban/whitelist design |
