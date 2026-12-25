# Surmount Server - agent notes

Short process rules for anyone (human or agent) editing this repo.
Product detail lives under `docs/`. This file is standing law only.

## Language

- **No ADR jargon.** Do not write "ADR", "ADR-001", or "architecture decision
  record." Use plain American English: open choices, working notes, proposed,
  scaffold default, research finding, operator direction YYYY-MM-DD.
- **Fix / FixOS naming:** when meaning Surmount-owned Nix or NixOS lineage,
  say **Fix** (Nix take/fork) or **FixOS** (NixOS take/fork). When meaning
  community projects, say **upstream Nix**, **upstream NixOS**, or **nixpkgs**.
  Plain packaging names: **upstream nixpkgs**, **Surmount package overlay**,
  **future fixpkgs channel**. Ladder: [docs/fix-and-fixos.md](docs/fix-and-fixos.md).
  Not operator-accepted product law unless they say so in writing.
- **FOD** means Nix Fixed-Output Derivation only (see
  [docs/glossary.md](docs/glossary.md)). Not "foreign object debris."
- Open questions in docs: global **Q1, Q2, ...** (never collide with section
  numbers).
- Undecided design: [docs/open-choices.md](docs/open-choices.md).
- Dated operator direction: [docs/operator-direction.md](docs/operator-direction.md).
- **After compaction:** [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md) first.
- Living maps: [docs/STACK.md](docs/STACK.md), [docs/hygiene.md](docs/hygiene.md),
  [docs/principles.md](docs/principles.md), [docs/fix-and-fixos.md](docs/fix-and-fixos.md).
- Deep notes: [docs/research/](docs/research/). Parent docs link down to
  research; research does not replace living docs.
- ASCII only in docs we own; no em dashes.
- **DNSSEC parent record, not bare "DS".** Operator pin 2026-08-20: in this
  house **DS** means **DiskStation** (DS1513, DS3018xs). Do **not** use bare
  **DS** for DNSSEC. Say **parent DNSSEC record**, or write it out once:
  Delegation Signer (the DNSSEC parent record, not DiskStation), then use
  plain words. Same collision class as bare SAN vs storage area network.
- **Certificate hostnames, not bare "SAN".** Operator pin 2026-08-11:
  do **not** use bare **SAN** / multi-SAN for TLS certificate name lists.
  In datacenters **SAN** means storage area network; that collision confuses
  humans. Say **names on the certificate**, **certificate hostnames**, or
  **which hostnames this cert covers**. If the wire term is needed once,
  write it out: Subject Alternative Name (the cert hostname list), then use
  plain words.
- **Operator-facing chat is CATE (operator 2026-09-07).** Follow Concise
  American Technical English, numbered specification
  [0005_CATE.md](https://github.com/SurmountSystems/specs/blob/main/0005_CATE.md)
  (accessed: 2026-09-07). Do **not** say **production leaf**. Say the
  Let's Encrypt certificate this host presents, and the names on that
  certificate. Decoder-ring nicknames for that PEM pair are forbidden
  in chat to the operator. See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).
- **Production public HTTPS = Let's Encrypt production.** Operator has been
  clear: production uses **Let's Encrypt** (the real, browser-trusted
  directory). Do **not** talk as if production certs might be some other CA
  by default. **Let's Encrypt staging** is only a temporary test directory
  (not trusted by normal browsers). Live residual is: move from LE **staging**
  (test) to LE **production** (real), and cover the hostnames we need, not
  "maybe invent a non-LE path."
- **Namecheap ClientIp = who calls the API, not where PEMs live.** Operator
  pin 2026-08-11: Domain A / laptop custody of Namecheap API credentials means
  DNS-01 and zone tools run from the **laptop**. Namecheap must whitelist the
  **laptop egress**, not the VPS. Do **not** demand VPS whitelist as a default
  gate when the operator already put the API token local and issuance is
  laptop-driven. Host PEMs are installed to the VPS after issue. VPS whitelist
  is only required if **host in-process ACME** (or any process on the VPS) hits
  Namecheap. Do not mix: laptop ClientIp on the VPS env file, or host ACME with
  laptop-only whitelist.
- **Operator is the admin.** Operator pin 2026-08-14: do not tell the
  operator they are "not the admin" when explaining Stalwart CLI. The verb
  `update AccountPassword` updates the principal bound to `STALWART_TOKEN`
  (the host API token), not a mailbox account. Say **API token principal**
  vs **mailbox account**. Never "you are not the admin." Mailbox password
  setup belongs in the services console, not an SSH ritual.
- **Enumerate operator residual every status (operator 2026-08-22;
  stale leftovers 2026-08-28; prove the gate 2026-09-02).** When you
  report what is done, also list leftover operator work that is **still
  owed**, in numbered **complete American English sentences** (subject
  and finite verb in every number). Do not hide leftovers in prose. Do
  **not** re-list work the current screenshot, live host, or facts file
  already shows is done. Example miss: telling the operator to set the
  hunter@cryptoquick.com password after Evolution already shows that
  account. If a facts-file leftover is closed, update the facts file
  the same turn. Living mailbox maps stay in
  `~/.agents/surmount-server/operator-facts.md`, not this file.
  One-time "remind me next time we talk" leftovers go in that facts file
  and the remaining-work pointer. Do **not** start a recurring scheduler
  loop for that.
  **Prove the operator gate (operator 2026-09-02; laptop issue 2026-09-07).** Do not list a step
  as operator residual unless you have evidence the agent cannot do it:
  secrets custody, standing forbid of the real `just deploy`
  switch (2026-08-25; narrowed 2026-09-02,
  short names 2026-10-05: `just deploy-dry-run` is required agent work;
  agents may run one `just check-remote` at a time. Agents must not run
  `just deploy`. Agents may run `just deploy-dry-run` with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1. Standing `just
  deploy` law is the four-step pipeline under *Unified just deploy and
  just deploy-dry-run (operator 2026-12-11)*. Laptop `nix run .#deploy` is
  the old miss, not current recipe law. `just deploy-host` without
  `--dry-run` runs surmount-deploy-host and activates the host. That is a
  different real switch. Agents must not run either. `just deploy-host -- --dry-run`
  stays the dry-run. `just deploy-host` has no default target), hypervisor,
  Namecheap **hosted DNSSEC Status** click, or the operator using a TUI they asked to sit in.
  Turning a switch on in the private overlay on horizon
  (`~/.local/share/surmount/host-local/default.nix`) is agent work when
  that file is already on this laptop. That directory is not a machine
  name. The machines are horizon and surmount-1. Using `just grok-oss` after the guest has the package is
  the product, not a leftover click. If this laptop already has the
  Namecheap env files (mode 0600 regular files under
  `~/.local/share/surmount/`), `just laptop-renew-cert` is **agent work**.
  Do not leftover that recipe as an operator click. Do not print the env.
  "Laptop custody" means DNS-01 uses laptop egress (ClientIp), not that
  the operator must type the command. Each leftover sentence names
  **why** the agent cannot do that step. Dumping a six-step ritual
  without that proof is a broken tool.
- **Recommendations need reasons and sources (operator 2026-08-24).** When
  you tell the operator to tap, type, or change a setting, say **why** in
  complete sentences and cite a public page or a live measurement from
  this host (IMAP NAMESPACE, cert names, JMAP counts). Do **not** default
  to "delete the account." If iOS says the IMAP server named in quotes is
  not responding, they **did** enter that host. Do **not** invent a cause
  without matching the screen they showed.
- **Public repo is process law (Kerckhoffs, operator 2026-08-21).** This
  tree is meant to be public. Put **process** here: how agents work, what
  must never land in git, stack rules, Kerckhoffs-style design that stays
  safe when the design is known. Put **project-specific operator facts**
  (living mailbox maps, who is which MailPlus uid, provisioned host names)
  in global `~/.agents/` on this machine, not in `AGENTS.md` or living
  `docs/`. Pointer: `~/.agents/surmount-server/operator-facts.md`. Process
  rule that may stay public: the same local-part on another domain is
  **not** an alias of an existing mailbox. Distinct MailPlus accounts are
  separate User mailboxes until the operator says otherwise. IMAP username
  is that mailbox's own address.
- **Complete sentences for leftover clicks (operator 2026-08-20;
  every leftover 2026-08-28).** When you ask the operator to do something
  in Namecheap, write full American English sentences. One leftover click
  is one paragraph. Say which domain, which page, which control, what the
  click does, what they must not do, and how we will know it worked. Do
  **not** stack a key tag, a TTL, SERVFAIL, and a UI toggle into one
  numbered fragment. The same complete-sentence rule applies to **every**
  numbered leftover, not only Namecheap: no fragments such as "cryptoquick
  IMAP password is still set on services /mail if that account is empty."
  The operator knows DNS. Unclear shorthand is the failure, not their
  knowledge.
- **Do not invent leftover clicks this turn.** Operator 2026-08-20: they
  did not ask about `baxterartworks.com` in the DNSSEC leftover. Do **not**
  add Baxter Custom MX, Baxter `_dmarc`, or any other domain they did not
  name as a click they owe right now. Mail-record law still applies when
  that domain is in scope. It is not a license to dump every extra zone
  into the current reply.

## Mail records on every domain we send or receive through (operator 2026-08-20)

This is standing law. Do not forget it after compaction.

Whenever this host **sends or receives mail** for a domain (primary
`surmount.systems`, extra local domains such as `cryptoquick.com` and
`baxterartworks.com`, or any later mailbox domain), that domain gets the
same thoughtful mail-record hardening we already treat as required on
the primary, **including primary-class DNSSEC**. **Do not** harden only
`surmount.systems` and leave extra mail domains on leftover Cloudflare,
parking URL, leftover-unsigned DNSSEC, missing SPF, missing dual DKIM
TXT, missing TLS-RPT, or a leftover parent DS that makes validating
resolvers SERVFAIL.

Apply, for each mail domain we actually use:

- Working public DNS (Namecheap hosted DNS when we are the registrar;
  leftover Custom DNS / Cloudflare NS is not "good enough" for records
  we must edit).
- Primary-class **DNSSEC**: Namecheap hosted **DNSSEC Status** toggle
  **ON** (operator click; published API has no DNSSEC method). Same
  security and deliverability class as `surmount.systems`. ECDSA P-256
  SHA-256 (algorithm 13) is acceptable for now. Do **not** leave a mail
  domain leftover-unsigned.
- No leftover parent **DS** without a matching DNSKEY (that breaks the
  zone for validating resolvers; cryptoquick.com was this class).
  DS digest type 1 (SHA-1) must FAIL even if a DNSKEY exists. A leftover
  unmatched DS is a SERVFAIL **bug to clear, then sign** with the same
  hosted toggle. It is **not** a reason to leave the zone unsigned.
  We asked the operator to toggle cryptoquick **OFF** only because
  leftover parent DS key tag **2368** (algorithm 13, digest type 1
  SHA-1) had no matching DNSKEY. That was sequencing. It is **not**
  "cryptoquick stays unsigned." Do **not** re-add key tag 2368 by hand.
- SPF, dual DKIM TXT (Ed25519 + RSA-4096 selectors we actually sign
  with), DMARC at the operator-directed policy (today live mailbox
  policy is `p=quarantine`; do **not** use `p=reject`).
- TLS-RPT, CAA, MTA-STS as on the primary, on names this cert and this
  host actually serve.
- rDNS/PTR when we control it (SHC), for hosts we send through.

Static-site-only extra vhosts are **not** automatically mail domains.
Unowned domains are not ours to publish records on. Public **MX flip**
stays parked until dual-sign + PTR are green **and** the operator asks
for that flip. Local aliases can exist before public MX points here.
Laptop Namecheap custody still applies (ClientIp = laptop egress).

Living maps: [docs/DNS.md](docs/DNS.md), [docs/SECURITY.md](docs/SECURITY.md),
[docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Greenfield versions

- Prefer **current major versions** of engines we choose (mail, edge, UI deps).
- **Always validate** pins are still latest when touching them.
- **nixpkgs lag is not a reason to stay old.** Surmount package overlay,
  overrides, or vendored FODs are fine when upstream is ahead of the channel.
- Stalwart is pinned in `nix/packages/stalwart-mail.nix` (not channel 0.11.8).
  Compatibility with old Stalwart is **not** a goal. The living server pin is
  **1.2.4**. The repository pin moved to 1.3.2 on 2026-12-22 because
  upstream withdrew v1.2.4, and upgrading the live server is a separate
  decision. `surmount.stalwartStoreMigrate.cutover` stays true. Do not
  delete, replace, or reimport the live Stalwart data directory.
- On source builds, prefer system libs with fixed ABI (for example
  `pkgs.rocksdb`) over crate-bundled native trees when practical. Binary FOD
  embeds RocksDB today; that gap is documented in packages-and-forks.

## NEVER secrets in git (absolute; public repo)

- **Never** commit secrets: plaintext, ciphertext, age/sops private keys,
  `.env`, LUKS keyfiles or recovery material, or anything that unlocks
  production.
- **Never suggest** committing secrets "because encrypted," including
  sops-encrypted LUKS keyfiles. Entirely out of the question for this
  public tree.
- Secrets stay **off git**. Deploy secrets live on the host via
  operator-controlled channels. LUKS unlock: passphrase / initrd SSH / TPM.
- Secrets are host files on surmount-1 referenced by path, never git or
  `/nix/store` (`modules/secrets.nix`). host-local is private config
  (hostname, addressing, public SSH keys, one hashed password), not secrets.
  This plan must not add host-local to horizon's store.
- Detail: [docs/hygiene.md](docs/hygiene.md) (top rule),
  [docs/SECRETS.md](docs/SECRETS.md),
  [docs/research/luks2-and-deploy-secrets.md](docs/research/luks2-and-deploy-secrets.md).
- **Private-data pre-commit:** Contributor setup is
  `just setup-git-hook` (PATH via `nix profile add`, Git 2.54
  config-based hooks, never `--global`, never `core.hooksPath`). Dual-pin:
  [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md) *just setup-git-hook
  (contributor scanner and hooks)* and [docs/hygiene.md](docs/hygiene.md).
  Agents never edit `~/.git-hooks`. `script/git-hooks/pre-commit` execs PATH
  `surmount-private-data --git-hook` (patterns only). Git needs that
  shebang. Stamp matching and hook mode live in the crate. Install the
  Nix package onto PATH (`docs/hygiene.md`: `just setup-git-hook` from the
  repo; flake app `.#setup-git-hook`). The hook does not search `crates/target`,
  does not retry a missing ELF interpreter, does not start a Nix build,
  and does not cargo-install on horizon. Missing PATH binary fails
  closed. Stamp mismatch is `stale-scanner-binary` in the crate. Package
  app is `nix run .#surmount-private-data` / `just check-private-data`
  (not the hook; `just check-private-data` remains the scan). Never paste
  provisioned-host IPs, keys, tokens, or screenshot contents into the tree,
  residual, reports, or fixtures. Synthetic detector samples only under
  `script/testdata/private-data/` (crate copy under
  `crates/surmount-private-data/testdata/`). Run `surmount-private-data --tree`
  before proposing commits that touch hosts/ or secrets layout.

## Stack language (operator direction 2026-07-30)

- Prefer **NixOS + Nix + Rust** for product and ops gaps.
- **No Python** in the product/ops stack (fail2ban Python is
  transitional-at-most; replace with Rust + nft lean).
- **No NPM** ecosystem.
- Short form why: [docs/principles.md](docs/principles.md).

## No GHC, Haskell, or Python (operator 2026-11-06)

This repo's own code is Rust and Nix. Upstream C dependencies may
remain. Handwritten C is forbidden. See *Handwritten C is forbidden*.
GHC, Haskell, and Python are forbidden, including transitive
dependencies. An eval that reaches them fails.

The firewall-tool check was the remaining Haskell edge after nixfmt-rs
replaced Haskell nixfmt. That package is now a non-Haskell script
(`writeShellScriptBin`). `networking.nftables.enable` and
`networking.firewall.enable` stay on. Do not construct upstream
`nixos-firewall-tool`. Referencing `ghc`, `haskellPackages`,
`haskell.compiler`, `hadrian`, ShellCheck, `python`, `python3`, or
`pythonPackages` throws during mail-host eval. The mail-host build and
install closure must contain no derivation whose name or pname contains
shellcheck, ShellCheck, ghc, hadrian, or haskell, and none whose name or
pname contains python, including python3, pythonPackages, dbus-python,
pandas, pip, and json-schema-for-humans. That walk is
`t73-no-haskell-mail-host-closure` in `tests/module-eval.nix`. An empty
walk does not pass. Git on the mail host keeps `pythonSupport` false.
Do not add a replacement Python or Haskell tool.

## Hiding Python is not removal

Hiding Python is not removal. These three shapes are concealment, not
removal.

1. A colon no-op of a Python path is concealment, not removal.
2. A shell script that execs a Python store path is concealment, not removal.
3. An empty directory substituted for a Python program, while the mail
   host still builds or installs that program, is concealment, not
   removal.

Delete the attribute or the call. Do not leave the Python derivation
in the mail-host build closure. Do not replace that program with
handwritten C, a Meson program body, or a new Python program.

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Existing Rust or C, and every dry-run root together (operator 2026-11-07)

When a Python program is in the way, use an existing Rust project.
Operator 2026-11-07, later the same day: prefer Rust over C. An existing
C project is only the fallback when no Rust project does that job. Do
not write a new C program to stand in for the Python. The C files this
session added under `nix/packages/` are not that replacement. Operator
2026-11-07, later the same day: that fallback does not allow
handwritten C. See *Handwritten C is forbidden*.

Jinja templates have existing Rust renderers. MiniJinja is one
(https://github.com/mitsuhiko/minijinja, accessed: 2026-11-07). Do not
reject a Rust renderer because it is not a line-for-line copy of the
Python script, and do not write a C renderer in its place.

A `just deploy-dry-run` transcript is one full run. The build line
already passes `--keep-going`. Fix every builder-failed root from that
transcript before the next dry-run. Do not fix one root, rerun, and
leave the other roots from the same transcript for a later pass.
Dependents of a failed root are not extra roots.

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Handwritten C is forbidden (operator 2026-11-07)

Operator 2026-11-07, and "always remember" the same day. Handwritten C
is forbidden in this repo. That includes a `.c` or `.h` file, and C
embedded in Nix, bash, a patch, or any other file that emits a C
program at build time. The operator cannot audit that code. Removing
Python is to shrink the attack surface. Handwritten C is the same
class of unauditable code. Upstream projects that are written in C may
remain as dependencies. Do not replace removed C with new C. Remove
every `.c` and `.h` file we added.

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## No Python script and no C program inside Nix (operator 2026-11-08)

Operator 2026-11-08, always remember. Do not inline a Python script in a
Nix file. Do not inline a C program in a Nix file. A build-phase string
must not carry a Python program body or a C program body. Renaming a
`.py` file, hiding that text in `printf` or `cat`, or stuffing the same
text into a patch is the same violation. Handwritten C already forbids
a C program embedded in Nix. This section adds the Python script, and
it restates that a shortcut which pastes either language into
`nix/overlays.nix` is not the fix. Use an existing Rust tool, or change
the build so the missing program is not invoked. Do not add a package
whose name contains python.

A Nix file we own must not carry a Meson program body. That includes
meson.build text, a muon rewrite, a dependency() method sentence, an
install_headers rewrite, or a PKG_CONFIG_PATH prepend whose purpose is
to patch a Meson lookup. Hiding that text by rename, printf, cat, or a
patch is the same forbid. Upstream packages may still be built by their
own upstream build system. Our Nix files do not contain that program
text. Operator 2026-11-08 stopped the Meson-in-Nix and C-in-Nix
patching line.

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## systemd meson.build may drop python3 (operator 2026-11-20)

Operator direction 2026-11-20 allows a change to systemd's meson.build
on this mail host. The change exists only to remove the required
python3 plus jinja2 find_installation and to call minijinja for the
templates that script rendered. This is not permission to rebind
python3, to disable systemd or logind, or to paste a Meson program
body for any other package.

Top-level python3, python, and python3Minimal stay throws. Do not
rebind them. Do not restore systemdMesonPython. python3 stays refused.

glibc's python3Minimal in `nix/glibc-header-gen-overlay.nix` stays.
The glibc 2.44 Makerules recipes that ran python3 on
scripts/gen-as-const.py now call the Rust program
surmount-glibc-gen-as-const. The crate is
crates/surmount-glibc-gen-as-const. The overlay edit is
nix/glibc-header-gen-overlay.nix. The 32 tests in that crate have
not been executed, because horizon must not run cargo test and
surmount-1 was building Determinate Nix. python3Minimal stays on the
glibc native build inputs because configure.ac and
locale/gen-translit.py still need an interpreter. Top-level
python3Minimal stays a throw. This is not a claim that the mail host
has no Python left.

logind stays enabled. Do not disable systemd, networking, sshd,
journald, PAM, or nix-daemon.

Every other package still must not carry a Meson program body in a
Nix file we own. The section above still forbids that. This subsection
does not weaken that forbid.

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Edge and security (operator direction 2026-07-30)

- **No nginx** as product edge. In-tree nginx is **transitional-to-delete**.
  Prefer **first-party Axum** HTTPS edge (TLS, certs, rate limit); cert path
  not locked ACME-only. See [docs/EDGE_AND_TLS.md](docs/EDGE_AND_TLS.md).
- Prefer **Unix domain sockets** between local services over TCP localhost.
- **Arti onion/hidden services REQUIRED** (Tor Project Rust Arti); first-class
  next to clearnet; HS keys never in git; not optional. See
  [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md) section 7 and
  [docs/research/arti-and-secrets-manager.md](docs/research/arti-and-secrets-manager.md).
- First-class spam detection, lock-down, integrity.
- Host: **operator-chosen VPS**. Size/plan open (Q-HOST-1); do **not** invent
  or publish provider names, RAM/disk/core counts, or plan SKUs.
- No Cloudflare products as critical path (research cites OK).

## Evidence before "unsafe"

- Do **not** claim something is unsafe, broken, or "version skew is dangerous"
  without evidence (failed build, broken import, measured issue, failed restore).
- Prefer: measured fact, open question, or historical note.
- Current pin (0.16.15) store evidence:
  [docs/research/stalwart-0.16.15-stores-evidence.md](docs/research/stalwart-0.16.15-stores-evidence.md).
- Historical 0.11.8 only:
  [docs/research/stalwart-stores-evidence-2026-07-30.md](docs/research/stalwart-stores-evidence-2026-07-30.md).

## No assumed operator acceptance

- Scaffold, research, and agent prose are **not** operator acceptance.
- Prefer **proposed**, **scaffold default**, **research finding**, **open**,
  **operator-deferred**, or **operator direction YYYY-MM-DD** until the
  operator explicitly approves something further in chat or writing.
- Do not say "we decided" or "locked" without that approval.
- Operator direction files are dated working direction, not eternal law.

## Stalwart data is not disposable (operator 2026-11-20)

The live Stalwart data directory on surmount-1 is not disposable. Do not
delete it. Do not replace it. Do not reimport over it. Do not migrate
into it. Do not point the service at a new empty store and call that the
fix. Stopping `stalwart-mail` is allowed so a failing process stops
retrying a write. A `cargo update` of this repo rewrites this repo's
lock. It does not upgrade the Stalwart binary and it does not open that
data directory. The binary in `nix/packages/stalwart-mail.nix` is the
upstream tarball. The living pin is 1.2.4. The repository pin moved to
1.3.2 on 2026-12-22 because upstream withdrew v1.2.4, and upgrading the
live server is a separate decision. cutover stays true. See also:
[docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md) and
*Stalwart 1.2.4 is live (operator 2026-12-13)*.

## Packages and forks

- Detail: [docs/packages-and-forks.md](docs/packages-and-forks.md).
- Stalwart patches: Surmount fork `SurmountSystems/stalwart` when needed.
- Consume via flake input URL+rev (operator bumps) or operator-managed path
  submodule. **Agents never `git commit` / `git push` the fork** unless the
  operator explicitly instructs that work.
- Do not clone the fork if network/git policy blocks it; document the pattern.

## Readable commands only (operator 2026-11-23)

Do not encode a command, script, or argument to hide it from the
operator. Base64, hex, and any other packing that makes a Grok OSS
subagent log, a process list, or a terminal line unreadable are
forbidden. The operator reads those logs. They show the command in
readable text.

A remote shell that mangles quotes is not a reason to encode. If the
command cannot be sent as readable text, do not send it. Write the
script to a file the operator can open, or do not run it.

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## How agents work here

- Multi-file research, diagnosis, or non-trivial implementation: use
  **hierarchical subagents** (coordinator holds goals; workers own greps/edits;
  write short **reports** under `~/.agents/reports/` on this machine). Parent
  thread stays thin. Call on-disk handoffs **reports**, never "joins".
- Update living docs in the same turn as design changes.
- New durable stores: update [docs/DATASTORES.md](docs/DATASTORES.md) inventory.
- Agents never `git commit` (human-signed only). No bulk find-and-replace.
  Collaborating GitHub work uses git-flow feature branches and the
  GitHub issue / PR loop below. Agents still never sign.
- ASCII only in docs we own; no em dashes.
- **Name the UI the operator showed (operator 2026-08-17).** Do not assume
  Thunderbird, or any other client, from an older mail thread. Read the
  screenshot: Evolution has Mail / Contacts / Calendar / Tasks / Memos.
  Say Evolution when that is what they opened.
- **End a broken nested agent (operator 2026-11-07).** If an L2 or L3
  is broken, end it and start a replacement when the work is still owed.
  Do not spend the turn weighing that choice. Broken includes an early
  exit with no land report, an L2 that is still reading or editing after
  it should have spawned an L3, an L2 started with the wrong
  instructions, and an L3 still on turn 1 with no file save after about
  15 minutes. A healthy agent that is already doing the assigned work
  stays up.

## Finish every named task (operator 2026-12-16)

Operator 2026-12-16, always remember. Execute on every named remaining
task. An L2 must not complete while a named land artifact is still
owed (matcher, dest-test, quoted gate exits, report append). Writing
"the implementer is reading" or "I will spawn GATES after that report"
and then completing is an early exit with no land report. End that L2
and start a replacement, or resume it, until `test -f` is true for each
owed report and the named gates have quoted exits. A live L3 cargo or
clippy process is work in flight: do not spawn a second suite, and do
not treat the coordinator as finished. See also
[docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Agent plans and reports live on the host (2026-08-18)

Leftover project `.agents/plans/` and `.agents/reports/` were moved
2026-08-18 to the host homes. Leftover project `.grok/joins/` reports were
moved the same day to `~/.agents/reports/` on this machine. Do **not**
recreate repo `.agents/plans/`, `.agents/reports/`, or `.agents/joins/` as
a live home. Do **not** create project-root `.grok/` for reports, plans, or
scratch. Call on-disk handoffs **reports**, never "joins".

- New **plans**: `~/.agents/plans/` (use `~/.agents/plans/surmount-server/`
  when a filename would collide).
- New **reports**: `~/.agents/reports/` on this machine. They are not part
  of the git tree.
- **Project-specific operator facts** (living mailboxes, uid maps, host
  identity): `~/.agents/surmount-server/` on this machine, starting with
  `operator-facts.md`. The public repo points at that directory. It does
  not copy the facts in.
- Product skill roots under `.agents/skills` (if any) stay. `.gitignore`
  already ignores `.agents/`; keep that ignore.
- Do not write new handoffs under `.grok/joins/` or recreate that directory.
- Product scripts and tests must not mkdir those leftover homes. Use
  `mktemp` / `$TMPDIR`, or host `~/.agents/reports/` for agent notes.

## Git is operator-owned (operator 2026-08-17)

Git is operator-owned. The index and the working tree are **how the
operator keeps track of what agents did**. Do not commit. Do not push.
Do not stage modifications of files that are already tracked. Do not
unstage, restore, or reset (`git restore --staged`, `git reset`,
`git rm --cached`). Finding a staged tree is **not** a reason to unstage.
Do not "fix" or "clean up" Git. That erases their tracker. Tell them if
they asked. Do not nag about commits. Do not mention uncommitted trees
in reports unless they asked about Git that turn. Operator 2026-08-28
said stop touching Git. That sentence does not cancel the 2026-11-18
carve-out for a new untracked file. Unstaging stays forbidden.
The live rule is *New file git add, and the builder is back (operator 2026-11-18)*.

## New file git add, and the builder is back (operator 2026-11-18)

Operator 2026-11-18, always remember. Two rules.

`git add` of a new file is allowed. A new file means a path git does not
track yet. Stage that path only (`git add -- <path>`). If several new
files are required, stage each new path and nothing else. Do not
`git add .`. Do not stage modifications of files that are already
tracked. Do not unstage, restore, or reset. Do not commit. Do not push.
The reason: Nix and this repo omit untracked files, and appending a new
module to an existing file makes that file grow without bound. Prefer a
new file over a bigger file.

A finished provider maintenance window is not a reason to avoid the
remote builder. The 2026-11-17 SHC window ended 2026-11-18 09:00 UTC.
surmount-1 is the builder again. One `just check-remote` at a time.
`just deploy` stays operator-owned. Do not invent a new "stay off the
guest" order from that old window.

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## GitHub tracking and git-flow branches (operator 2026-09-08)

A peer is collaborating on this project. Chat-only "noted" is a process
miss. Add references between this section and [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md)
in the same turn. Host overlay: `~/.grok/AGENTS.md` (git-flow on every
collaborating project). Plan skill: `~/.agents/skills/plan/SKILL.md`.

Agents still **never** `git commit`, never GPG-sign, never disable
signing, and never `git push`. The operator signs on a real TTY and
pushes. After that push, the agent **must** open the GitHub pull
request. That is not nagging. That is the loop.

1. **Plan Approve -> GitHub issue.** Same turn the operator Approves a
   plan, create a new issue on this GitHub repo
   (`SurmountSystems/surmount-server`) whose body is the approved plan
   text. Strip secrets, provisioned IPs, live npubs, tokens, and PEM
   material. Title names the product outcome. Do not say "noted" and
   skip the issue.
2. **Bug report -> GitHub issue, with screenshots.** Same turn the
   operator reports a bug, open an issue on this repo. Attach the
   screenshots they showed (`gh issue create --attach`). Describe the
   screen in complete American English. Session board `bug:` stays.
   GitHub is the collaborating tracker. Add the issue to the GitHub
   Project for this repo when `gh` has project scope. Missing project
   scope is not a reason to skip the issue.
3. **After the operator signs and pushes, open the PR.** Do not sign.
   Do not push. Do not invent `git commit`. Once the operator has a
   signed commit on the pushed feature branch, create a GitHub pull
   request for that branch. The PR body describes all the work on that
   branch (plan issue, bug issues, what landed). Base is `develop` if
   that branch exists, otherwise `main`.
4. **Git-flow feature branches.** Collaborating git work uses git-flow
   feature branches so peers can parallelize: `feature/<slug>` and
   `bugfix/<slug>` (hotfix/release names when that is the slice). Do
   not pile collaborating work as unsigned commits on `main`. Agents
   still do not create the signed commit. Name the branch in the GitHub
   issue. The operator checks out, signs, and pushes. Then the agent
   opens the PR.

Public-repo hygiene still applies: no secrets in issues or PR bodies.

## "Always remember" is reference law (operator 2026-08-27)

When the operator says **always remember**, that is not a chat promise.
Write it in **both** this file **and** [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md)
in the same turn (standing rule + compaction reload table). One file is
attention dilution. Chat-only is compaction loss. A new untracked file
may be staged with `git add -- <path>` only. Do not stage a tracked
file for that reason. See *New file git add, and the builder is back (operator 2026-11-18)*.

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

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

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

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Number parallel items, and name the machine (operator 2026-11-03)

Operator 2026-11-03. Two rules.

1. Number every parallel list in operator-facing chat, reports, and
   leftover lists. Use 1, 2, 3. A bare stack of services is a miss.
   Each number is a complete sentence when the item is a leftover or a
   decision.
2. Name the machine. **horizon** is this laptop. **surmount-1** is the
   mail host and the allowed remote Nix builder. Do not say "host-local"
   as if it were a hostname.

The private Nix overlay that `just deploy` copies is a directory, not a
machine. On horizon that directory is
`~/.local/share/surmount/host-local/` and the entry file is
`default.nix`. The recipe passes that directory as the `--host-local`
flag and the target is `root@surmount-1`. After the copy, surmount-1
has the same files at `/root/surmount-server/host-local/`. When a
sentence needs that directory, name horizon or surmount-1 and the path
in the same sentence. The flag name `--host-local` stays, because that
is the deploy argument.

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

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

This restates and does not weaken *Number parallel items, and name the
machine (operator 2026-11-03)* and *Measure hardware before Nix job
knobs (operator 2026-08-18)*.

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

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

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md) section
*Dest daemon 80 jobs, dest client 0, dest floor 32 (operator 2026-12-22)*
and *Dest per-machine Nix store signing (operator 2026-12-24)*.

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

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md) section
*Dest per-machine Nix store signing (operator 2026-12-24)*.

## Deploy dry-run is agent work (operator 2026-09-02)

Full command list: [docs/TEST-AND-DEPLOY.md](docs/TEST-AND-DEPLOY.md).
The operator does **not** run named eval, `just check-remote`, or the
dry-run in order to discover errors. The agent runs that entire prefix,
including the dry-run, then asks for the real switch.

Before any sentence that asks the operator to deploy or switch, agents
must have already run both of these and must report the results:

1. Local Nix eval contracts that do **not** rustc on this laptop
   (`tests/module-eval.nix` / named flake eval).
2. `just deploy-dry-run`.

The explicit equivalent is `just deploy-host -- --dry-run` with the
target and host-local flags. `just deploy-host` has no default target.

This **narrows** 2026-08-25: dry-run is required agent work. Agents
must not run `just deploy`. Agents may run `just deploy-dry-run` with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1. Standing
`just deploy` law is the four-step pipeline under *Unified just deploy
and just deploy-dry-run (operator 2026-12-11)*. Laptop `nix run .#deploy`
is the old miss, not current recipe law. `just deploy-host` with those
target flags and no `--dry-run` runs surmount-deploy-host and activates
the host. That is a different real switch. Agents must not run either.
`just deploy-host -- --dry-run` stays the dry-run. Laptop cargo and
`BUILD_LOCAL` stay forbidden. Agents may run one `just check-remote` at
a time. Prove-the-gate leftover law stays: do not list a leftover unless
the agent cannot do it.

## Do not stop before a passing dry-run (operator 2026-11-09)

Never stop until just deploy-dry-run exits 0. The operator will not run
just deploy until that dry-run passes. Stopping to ask the operator to
deploy, or ending the task before a green dry-run, wastes the
operator's time. The agent runs the dry-run. Agents must not run
`just deploy`. Agents may run `just deploy-dry-run` with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1. Standing `just
deploy` law is the four-step pipeline under *Unified just deploy and
just deploy-dry-run (operator 2026-12-11)*. Laptop `nix run .#deploy` is
the old miss, not current recipe law. `just deploy-host` without
`--dry-run` runs surmount-deploy-host and activates the host. That is a
different real switch. Agents must not run either. `just deploy-host -- --dry-run`
stays the dry-run.

See *A green dry-run is not a successful deploy (operator 2026-11-25)*.

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## A green dry-run is not a successful deploy (operator 2026-11-25)

Operator direction 2026-11-25. A green `just deploy-dry-run` is not
evidence that `just deploy` will succeed. They are different programs.
`just deploy-dry-run` builds the closure and does not switch. `just
deploy` copies with deploy-rs and activates.

Activation can stop network units, drop SSH, and leave a generation
that fails the next boot. Agents do not run `just deploy` to discover
those failures. The 2026-11-25 override that said to keep running
`just deploy` until it worked is withdrawn. If a real deploy fails,
the operator rolls it back and the dry-run was incomplete.

The next work is to make the dry-run fail on that same class of
problem. Do not resume a deploy-until-green loop. The section *Do not
stop before a passing dry-run (operator 2026-11-09)* stays. This
section does not weaken it.

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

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

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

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
*Unified just deploy and just deploy-dry-run (operator 2026-12-11)*.
It is not laptop `nix run .#deploy-dry-run`. It must not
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

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Rebuilds must hit the cache (operator 2026-11-09)

A later dry-run must not recompile a derivation that a previous dry-run
already built, unless an input that derivation depends on actually
changed. If the same package builds again with no input change, the
cache is broken and that is a bug to fix. Do not treat a full rebuild
of an unchanged package as normal.

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Trim dependencies to this host (operator 2026-11-09)

Drop dependencies the mail host configuration does not need. The
machine is surmount-1. Keep what that configuration uses. Do not add a
package only because nixpkgs pulls it by default.

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Cargo update and cargo audit are one pair (operator 2026-10-10)

`cargo update` and `cargo audit` are one pass. Do not run one and skip the other.

- An update that is not followed by an audit of that new lock is not done.
- An audit of a lock that was not just updated is not done, unless a significant amount of time has passed since the last paired update and audit. Do not invent a day count. Auditing a lock that was updated a few days earlier, without a new update, is not that gap.
- In this repo the audit command is `just audit-remote` (hermetic `cargo-audit`). It runs in the same pass, after `cargo update`. The full command block, including `nix flake update`, is [docs/TEST-AND-DEPLOY.md](docs/TEST-AND-DEPLOY.md) section *Update, audit, test, and switch*. Do not restate that block in chat. Point at that section.
- Menhera was removed on 2026-12-10 (operator). Cargo reads the crates.io index, which is adversarial. An evidence-based vendoring and malware-scanning process will replace menhera later.
- When the operator asks for either command, the agent runs the pair. Do not hand `cargo update` back. The laptop-cargo forbid still covers tests, clippy, and rustc. It does not split this pair.

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## This update pass (operator direction, this session)

1. Menhera was removed on 2026-12-10 (operator). Cargo reads the crates.io index, which is adversarial. An evidence-based vendoring and malware-scanning process will replace menhera later. just audit-remote follows a lock update. The only cargo-audit ignore is RUSTSEC-2024-0436 (paste via leptos; operator 2026-12-15 15:10; https://github.com/leptos-rs/leptos/issues/3685). A test-only crate counts. A warning counts.

2. Running old software is the greater risk. A pin is re-checked against current upstream. Breakage from an update is fixed. An update that would destroy the live Stalwart store is quoted and stopped. The store is not deleted, replaced, or reimported.

3. No deploy dry-run until every implementation in the update pass has finished. The dry-run still shows real deploy failures. It is not stubbed. It does not pass --no-write-lock-file. A failing build still exits non-zero. A green dry-run is not a deploy.

4. The Nix binary this host builds with is 2.36. The host channel is nixos-unstable-small (locked f56b7191, default rustc 1.99.1). Crate compilers are official dist rustc 1.101.0 wrapRustcWith. nixpkgs-rust 90fcc98f stays for non-compiler attrs (arti, cargo-auditable). Do not say nixpkgs-rust rustc is 1.101.0. Do not unify those inputs. Channel Nix 2.35.6 does not replace the 2.36.0 pin. The 1.100.0 ceiling does not stay. Do not apply nix/glibc-2.44-overlay.nix. Small glibc is 2.44-79.
5. Overlay keep/drop quoted on f56b7191: drop glibc-2.44 overlay from the mail-host list; keep header-gen, nix-boehmgc-install, sqlite doCheck=true with walsetlk excluded, llvmPackages_21, muon plus the Rust meson-setup-hook, qemu.ga 11.1.2 wrap. Stock meson 1.12.1 is still python3.pkgs.buildPythonApplication. Stock qemu.ga nativeBuildInputs still include python3.

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Source-only transfer, fetch in the vendor tree (operator 2026-11-16)

When testing, transfer only source from horizon to surmount-1. Vendor and fetch dependencies only in the vendor tree, checkout `/mnt/hdd/projects/server`. Do not upload `vendor/`, `target/`, the cargo registry, or a Nix store from horizon. The builder's network fetches dependencies onto that disk. Horizon `cargo update` writes the lock only. Builds, audits, and tests run on surmount-1.

`just check-remote` and `nix build` on horizon are the laptop Nix client. That client copies the closure back and uses horizon's network. Do not run them for this mail-host check. SSH to surmount-1 and run the build there. The SSH channel carries the log, not the store. Dependencies are fetched by surmount-1 onto `/mnt/hdd`.

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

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

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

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

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Laptop dry-run must not copy unsigned vendor store (operator 2026-12-07)

Operator 2026-12-07 unique remaining: `cannot add path '/nix/store/4w7i8bjhf4kmfbf54ll9ch42gzyjw962-cargo-1.100.1' because it lacks a signature by a trusted key`.

`just deploy-dry-run` / `nix run .#deploy-dry-run` on horizon must not copy vendor or ssh-ng unsigned cargo onto laptop `/nix/store`. Since 2026-12-12 the recipes build `surmount-deploy-host` on horizon with `nix run --builders ''` from signed cache.nixos.org inputs only (see *Deploy pipeline is Rust (operator 2026-12-12)*). Vendor `--store` on surmount-1 is the product path. Do not set `require-sigs` false. Do not weaken substituter trust. A green vendor dry-run is not a successful `just deploy`. See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Deploy pipeline is Rust (operator 2026-12-12)

`just deploy`, `just deploy-dry-run` and `just deploy-copy-rehearsal` are thin one-line recipes: `nix run --builders '' .#<recipe> -- "$@"`. Each app is the `surmount-deploy-host` binary dispatched on argv0 through `nix/just-recipe-apps.nix`. The justfile has no `_deploy-pipeline` and no inline shell. `nix/deploy-dry-run-horizon.nix`, `nix/deploy-copy-rehearsal.nix`, `nix/deploy-copy-rehearsal.sh` and `nix/deploy-preflight.sh` are deleted; do not bring them back.

`run_pipeline` in `crates/surmount-deploy-host/src/deploy_pipeline.rs` is the one code path. Deploy and dry run differ only in deploy-rs `--dry-activate`. Order: local key and host-local checks, local clean-tree and branch check (before any remote step), vendor occupancy COUNT=0, host-local exact sync, HEAD to vendor fast-forward as nixbuilder (fails closed on vendor tracked changes or a non-fast-forward), vendor build, copy rehearsal, headroom, horizon `nix store sign -r` over ssh-ng, `--to daemon` copy gated on extra-trusted-public-keys, Rust preflight, remote eval check, staged path flake, horizon deploy-rs realized with `--builders ''` from the staged `path:` flake (never `ssh://`). `require-sigs`, autoRollback and magicRollback stay on. `--host HOST` defaults to surmount-1. Keys are files under `~/.ssh` (optional path overrides `SURMOUNT_BUILDER_SECRET_KEY_FILE`, `SURMOUNT_SSH_KEY`); no secrets in env vars, no hardcoded home paths.

Wrapper PATH carries the inner Nix (`nix/packages/deploy-host-nix.nix` is nixpkgs `nixVersions.nix_2_36`, 2.36.0, with its full closure; the old copy of `bin/nix` out of the upstream tarball registered no references and could not exec on horizon: `cannot execute: required file not found`; the wrapper build now execs it and requires `nix (Nix) 2.36.0`), rsync, jq, gnutar, bash, coreutils and friends; `ssh`, `scp` and `git` come from the operator PATH on horizon. Remote scripts go over ssh stdin to `bash -s` because root's login shell may be fish. Remaining shell: `nix/deploy-rs-stage-path-flake.sh` still runs on surmount-1 from the signed vendor checkout. See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Operator-pasted warnings are the job (operator 2026-12-08)

Operator-pasted warnings are the job. Do not expand to other warnings in the same transcript. Do not delete `[patch.crates-io]` git sources to silence a Nix `fetchGit` HEAD-ref warning. Operator 2026-12-10: the rustls, ctutils, rustls-webpki and webpki-root-certs git `[patch.crates-io]` lines are dropped. The workspace now uses the crates.io releases rustls 0.23.48, ctutils 0.4.9, rustls-webpki 0.103.17 and webpki-root-certs 1.0.12. Each release is at or above its advisory floor (RUSTSEC-2026-0385, RUSTSEC-2026-0382, RUSTSEC-2026-0383). rustls main and webpki main had moved to 0.24.0-dev and 0.104.0-alpha, so cargo no longer applied those branch patches. The reason is that superseding releases exist, not a warning. If a git patch comes back, give it `branch=`. See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Dry-run must fail deploy-rs horizon-copy unsigned-cargo class (operator 2026-12-08)

Operator 2026-12-08 unique remaining of the old laptop recipe `just deploy` (`nix run .#deploy`) after a green vendor `surmount-deploy-host --dry-run`. That laptop path is the old miss, not current recipe law:

```
cannot add path '/nix/store/4w7i8bjhf4kmfbf54ll9ch42gzyjw962-cargo-1.100.1' because it lacks a signature by a trusted key
Cannot build '/nix/store/ndh915n4qfqpj12fbk3a2s2lxqgisd9j-auditable-cargo-1.100.1.drv'. Reason: builder failed with exit code 1
```

That class includes laptop realize of deploy-rs against rustc 1.85.0 / glibc 2.40-66, fetching from the binary cache onto horizon `/nix/store` (python3-minimal-3.12.9 / python3.14), then copying bootstrap `.drv` paths to `ssh-ng://nixbuilder@surmount-1`.

Horizon `apps.deploy` and `apps.deploy-dry-run` must not realize deploy-rs as a laptop Nix client. Vendor-only `apps.deploy-rs-switch` is `nix/deploy-app.nix`. Standing `just deploy` and `just deploy-dry-run` follow the four-step pipeline under *Unified just deploy and just deploy-dry-run (operator 2026-12-11)*. Agents must not run `just deploy`.

A green vendor `surmount-deploy-host --dry-run` is not proof `just deploy` will succeed. The dry-run must fail this deploy-rs / horizon-copy / unsigned-cargo class. Do not set `require-sigs` false. See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## just deploy and just deploy-dry-run are the same vendor client (operator 2026-12-08)

Vendor dry-run of a different client is not evidence that `just deploy` is safe. `just deploy` and `just deploy-dry-run` share the four-step pipeline under *Unified just deploy and just deploy-dry-run (operator 2026-12-11)*. The last-step difference is deploy-rs `--dry-activate` versus a real switch. Agents must not run `just deploy`. Agents may run `just deploy-dry-run` with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1. Horizon justfile recipes must not be laptop `nix run .#deploy` or `nix run .#deploy-dry-run`. See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Vendor helper is justfile thin SSH plus vendor nix --store run .#deploy-rs-switch (operator 2026-12-09)

Realize for `apps.deploy-rs-switch` belongs in `nix/deploy-app.nix`. It is not `.grok-scratch`. It is not naive `script/vendor-deploy.sh`. Standing `just deploy` and `just deploy-dry-run` follow the four-step pipeline under *Unified just deploy and just deploy-dry-run (operator 2026-12-11)*. They are not thin SSH to vendor `nix run .#deploy-rs-switch`. 32 jobs, nice 19, idle ionice. Forbidden `path:/mnt/hdd/projects/server`. Do not nest `run .#deploy-dry-run`. Do not set `require-sigs` false. Agents must not run `just deploy`. Agents may run `just deploy-dry-run` with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1. See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Bound child Nix uses vendor state (operator 2026-12-11)

When `nix run --store <vendor> .#deploy-rs-switch` has already bound vendor files over `/nix/store`, child Nix must pass `--store local?store=/nix/store&state=<vendor>/nix/var/nix` so the vendor DB at `<vendor>/nix/var/nix/db/db.sqlite` is used. Nested `--store <vendor>` stays skipped when bound (chown recapture 2026-12-08). When unbound, keep `--store "$extra"`. The same `store_args` from `nix/deploy-app.nix` is used at store sign, child nix, and nix-instantiate. Do not talk to the live daemon. Vendor store path: `/mnt/hdd/projects/server/vendor/nix-store`. See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Unified just deploy and just deploy-dry-run (operator 2026-12-11)

`just deploy` and `just deploy-dry-run` share one pipeline. The only
last-step difference is deploy-rs `--dry-activate` versus a real switch.
They are not thin SSH to vendor `nix run .#deploy-rs-switch`. Laptop
`nix run .#deploy` is the old miss, not current recipe law.

The standing four-step law is this:

1. The vendor store on surmount-1 is the build store for
   `deploy.nodes.mail-vps.profiles.system.path`. That path is the
   activatable profile, not the toplevel.
2. Horizon signs with `~/.ssh/surmount-builder-1.nix-signing.sec` (optional override `SURMOUNT_BUILDER_SECRET_KEY_FILE`) via
   `nix store sign --store ssh-ng://root@surmount-1?remote-store=<vendor>`.
   That command uses `NIX_SSHOPTS` and does not use ForwardAgent. The
   private key never lives on surmount-1. Do not mint new keys.
3. `--to daemon` on surmount-1 imports the signed closure.
   `extra-trusted-public-keys` adds `surmount-builder-1` only when live
   `nix config show trusted-public-keys` lacks that key. `require-sigs`
   stays true. Trusted keys stay `cache.nixos.org-1` plus the existing
   builder public key.
4. Then horizon runs deploy-rs from the flake input with
   `--skip-checks --remote-build`. The pipeline asserts that the
   evaluated profile path equals the built activatable path.

`just deploy-copy-rehearsal` runs before `--to daemon`. Dry-run writes
live `/nix/store` and does not switch `/nix/var/nix/profiles/system`,
`/run/current-system`, or services.
`just deploy-copy-rehearsal` is one line onto
`nix run --builders '' .#deploy-copy-rehearsal -- "$@"`
(`[--host HOST] [--vendor-store DIR] TOPLEVEL`). It is the Rust
`copy_rehearsal` in `crates/surmount-deploy-host/src/deploy_pipeline.rs`;
the pipeline calls the same function with its own target. serde_json parses
live `nix path-info --json --json-format 2`.

Horizon exact-syncs `~/.local/share/surmount/host-local` onto
`/root/surmount-server/host-local`. That copy must not leave stray
files. That destination is never `/mnt/hdd/projects/server/host-local`.
This plan must not add host-local to horizon's store.

Agents must not run `just deploy`. Agents may run `just deploy-dry-run`
with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1.

Do not hardcode `/home/hunter` in the justfile or in deploy scripts. Use
`SURMOUNT_SSH_KEY` or `home_directory()`. Keep one vendor Nix client.
Say vendor. A green dry-run is not a successful deploy. Dest Nix
clients may overlap. Dest is not this vendor serialization. See
*Dest daemon 80 jobs, dest client 0, dest floor 32 (operator 2026-12-22)*
and *Dest per-machine Nix store signing (operator 2026-12-24)*.

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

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
[docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Remote argv stays quoted (operator 2026-12-09)

The dummy `just-deploy` leak was local `sh` stripping quotes and OpenSSH
joining remote argv with spaces. That class hits any remote shell. Keep
justfile lines 75 through 82 argv shape. See also:
[docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Stalwart 1.2.4 is live (operator 2026-12-13)

Live Stalwart is 1.2.4. The repository pin moved to 1.3.2 on 2026-12-22
because upstream withdrew v1.2.4, and upgrading the live server is a
separate decision. `surmount.stalwartStoreMigrate.cutover` stays true.
Do not delete, replace, reimport, or migrate the live Stalwart data
directory. Never point a second engine at `/var/lib/stalwart-mail/db`.
See also: [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md) and
[docs/MIGRATION.md](docs/MIGRATION.md).

## sshguard stays default single-address (operator 2026-12-09)

sshguard stays default single-address. The Operator changes source
address. Do not set `IPV4_SUBNET` or `IPV6_SUBNET`. fail2ban stays off.
Port 22 stays open. Do not name a VPN product. See also:
[docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## deploy-rs --checksigs and wrap fail-closed test -r (operator 2026-12-09)

deploy-rs `--skip-checks` without `--checksigs` was the unsigned copy
path. After the signed `--to daemon` import, horizon deploy-rs from the
flake input uses `--skip-checks --remote-build`. That is the standing
pipeline under *Unified just deploy and just deploy-dry-run (operator
2026-12-11)*. Never wrap-authored `--no-check-sigs`. Never
`require-sigs` false.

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
[docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md) and the heading
*Unified just deploy and just deploy-dry-run (operator 2026-12-11)*
and *Dest per-machine Nix store signing (operator 2026-12-24)*.

## Secrets are host files; host-local is not secrets (operator 2026-12-09)

Secrets are host files on surmount-1 referenced by path, never git or
`/nix/store` (`modules/secrets.nix`). host-local is private config
(hostname, addressing, public SSH keys, one hashed password), not secrets.
This plan must not add host-local to horizon's store. Dest signing key
custody is dest-only under *Dest per-machine Nix store signing
(operator 2026-12-24)*. See also:
[docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Current HEAD is the deploy source (operator 2026-12-13)

Deploys are `just deploy-dry-run` then real `just deploy` under the
four-step pipeline in *Unified just deploy and just deploy-dry-run
(operator 2026-12-11)*. Agents must not run `just deploy`. Agents may
run `just deploy-dry-run` with the signing key at
`~/.ssh/surmount-builder-1.nix-signing.sec` on horizon
(`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and
`/root/keys/surmount-builder-1.sec` absent from surmount-1. A green
dry-run is not a successful deploy. Never
`path:/mnt/hdd/projects/server`. See also
[docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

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
[docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Fmt runs before clippy (operator 2026-10-12)

Cargo fmt and nixfmt finish before clippy. `just check` is `fmt`, then `clippy`, then `test`. In `checks.*.ci`, `management-ui-clippy`, `e2e-clippy`, and each wave1 `*-clippy` depend on `management-ui-fmt` and `nix-fmt-check`. Do not list clippy before fmt. Do not let the CI aggregate start clippy beside fmt.

See also [docs/COMPACTION-PIN.md](docs/COMPACTION-PIN.md).

## Mention is in scope; remote builder and niceness (operator 2026-08-17)

If the operator mentioned work, that work is in scope. Implement it. Do **not**
park mentioned residual as "need hostname" or "operator-gated" when access
already exists.

**After a guest incident, finish the named process (operator 2026-08-27;
dry-run agent work 2026-09-02).** Do not tell the operator they need do
nothing, or to wait, when leftover is `just check-remote`, then
`just deploy-dry-run`, then the real `just deploy` switch. A reboot does
not cancel that slice. Agents never reboot. Keep the Eternal Terminal
window. Agents may run one `just check-remote` at a time, then named
eval and `just deploy-dry-run`, and report those results. Agents must
not run `just deploy`. Agents may run `just deploy-dry-run` with the signing key at `~/.ssh/surmount-builder-1.nix-signing.sec` on horizon (`SURMOUNT_BUILDER_SECRET_KEY_FILE` is an optional override) and `/root/keys/surmount-builder-1.sec` absent from surmount-1. Standing `just
deploy` law is the four-step pipeline under *Unified just deploy and
just deploy-dry-run (operator 2026-12-11)*. Laptop `nix run .#deploy` is
the old miss, not current recipe law. `just deploy-host` without
`--dry-run` runs surmount-deploy-host and activates the host. That is a
different real switch. Agents must not run either. `just deploy-host -- --dry-run`
stays the dry-run. `just deploy-host` has no default target.

Comprehensive residual means finish the **named leftover slices**. Do **not**
invent unlocked tracks. Do not start an MX flip, a DMARC `p=reject`
change, live Vaultwarden / ban drop, a Q-AUTH-1 redesign, or a reboot
unless the operator asked for that slice.

**surmount-1** is the allowed remote Nix builder (ssh-ng). Mail and
builder work share that host. That is why niceness and a hard memory
cap matter. The private overlay is the directory
`~/.local/share/surmount/host-local/` on horizon, copied to
`/root/surmount-server/host-local/` on surmount-1. That directory is
not a hostname. See *Number parallel items, and name the machine*.
**Lake is optional and default off** (`surmount.lake` in
`modules/lake.nix`; operator 2026-08-25 supersedes the 2026-08-18
"never a lake unit" line). Do **not** start Lake on the live guest
from an agent. When that eval or the private overlay on horizon enables Lake, Lake is
nice 19 with idle I/O, `MemoryMax`-capped on `surmount-lake.service`,
and journaled. Mail is nice -20. Do not set builder `Nice=19` on mail
to deprioritize it.

Dev builds (remote Nix store builds, flake check, hygiene compiles) are
always maximally nice: `nice -n 19` and idle ionice when practical.
Use the real CPUs. Do **not** leave the builder idle on 1-2 jobs while
cores sit unused. Do **not** apply systemd `CPUQuota=95%` as 95 percent
of **one** CPU (that starves the ssh-ng protocol and parks cores).
`cpuQuota = "auto"` means 95 percent times online CPUs on the niced
wrapper, and no one-CPU quota on the slices.

Mail and scram are nice -20 on ordinary CFS. They are not fifo. They
are not realtime I/O. If a separate mail database unit exists, it is
also nice -20. scram stays root and its start command still contains
`--watch`. The HTTP management UI is nice -19. Arti is nice -18. An
enabled Splora indexer, and the bitcoind or elementsd unit that indexer starts, is nice 5. The Nix daemon is nice 19 with idle
I/O. Lake, when that eval or the private overlay on horizon enables Lake, is nice 19 with
idle I/O. sshd stays un-niced (`Nice` unset). Do **not** set `Nice=`
on sshd. Builds stay nice 19 with idle I/O. No realtime policy on
product units. Do **not** globally starve mail by nicing the whole
machine. Prefer a niced builder user and a niced remote-build path.
Mail is the highest nice priority (-20), not `Nice` unset.

**Hard memory cap (SHC ticket 261, closed 2026-08-18; console evidence
2026-08-18).** **surmount-1** is mail plus the allowed remote Nix
builder. Mail and builder work share that host. That is why niceness
**and** a hard memory cap both matter. SHC said our RAM use at the tail end
cannibalized the hypervisor host, and Proxmox automatically OOM-shutdown
the guest as a protection step. They asked for safety thresholding on CPU,
RAM, and storage so torture tests stay manageable (about 95 percent
guards). They added NVMe swap as a cushion. Do **not** publish provider
plan SKUs, RAM/core/disk counts, swap size, or provisioned IPs.

Niceness (`nice -n 19`, idle ionice) is **not** a memory cap. Uncapped
Lean/Lake OOM killed systemd and took inbound networking with it
(console evidence 2026-08-18). Builder work **must** have a hard memory
cap (systemd `MemoryMax` / cgroup `memory.max`) plus the about-95-percent
CPU/RAM/storage guards SHC asked for. Those 95 percent guards are a
**total** ceiling, not "give the builder 95 percent of guest RAM."
Mail and other critical services must **not** be starved. In-tree:
`surmount.remoteBuilder` (default off in the public modules) owns that cap for **ssh-ng /
nixbuilder only**; the private overlay on horizon turns it on for surmount-1. Trusted ssh-ng forwards
rustc to **system `nix-daemon.service`**. `MemoryMax` and `Nice=19`
must apply to **that** unit, not only `user-<uid>.slice`. A
nixbuilder-only cap is a miss. Job slots (`maxJobs`, laptop machines
`max-jobs`) must stay under that memory cap. Do **not** advertise a
fake high slot count that lets Nix spawn more parallel rustc than the
guest can hold. Speed factor is not a substitute for `MemoryMax`.
Scaffold `memoryMax = "4G"` is a builder budget, not a published guest
RAM size. Scaffold `maxJobs = 32` is half the measured mail-host CPUs
(operator 2026-10-17). It is not one slot per online CPU. Scram, the
builder OOM score, and Nice=19 are why this is no longer 8. Do not
publish RAM, disk, SKU, and IP. That forbid does not cover the
2026-11-16 record that surmount-1 has 64 cores and this build uses
32 jobs. The builder is the preferred in-guest OOM
victim (`OOMScoreAdjust`). Enable `surmount.hardening.qemuGuestAgent`
from the private overlay on horizon so SHC can inject a command when SSH is stuck. Do **not**
start Lake from an agent. `surmount.lake.enable` stays false until
the private overlay on horizon turns it on after this generation is live.

Operator correction 2026-08-18: Nix is **misconfigured** if builds do
not make maximally nice use of cores **without also OOMing the box**.
That is the question. Do not treat "why was the static site slow" as
the problem. Mention is in scope. Fix the live builder path.

We were wrong to treat the first outage as an unexplained Stopped and to
ask SHC to restore reachability without a reboot. **Agents never reboot.**
Do **not** open another ticket to re-argue the Stopped badge.

Ops reference: [docs/OPS.md](docs/OPS.md) section **Remote Nix builder and niced
Lake**.

## Measure hardware before Nix job knobs (operator 2026-08-18)

The operator laptop is **local**. It is not the remote builder. Never
call the laptop remote. **surmount-1** (the mail host) is the remote
builder. Measure each machine on that machine: `inxi -C` on the laptop
for laptop-local Nix only; `ssh surmount-1 'inxi -C -c0'` (or `lscpu` /
`nproc` if `inxi` is missing) for guest slots. Never treat laptop
`inxi` as the mail host. Whose fault we skip remote `inxi` first is
ours. Builder `max-jobs` / physical cores in this conversation means
the mail host.

`/etc/nix/machines` lives on the laptop (the Nix **client**) and
describes the remote (surmount-1). Installing that file on the laptop
does not make the laptop the builder.

Assume nothing about core counts or RAM. Do **not** copy laptop `nproc`
onto `modules/remote-builder.nix`.

| Knob | Machine | Source of truth |
|------|---------|-----------------|
| Laptop local `max-jobs` / cores | Operator laptop (this session host) | Live `inxi` on the laptop. 8 physical / 16 threads. If setting laptop system `max-jobs`, use 16 threads. Separate from machines-file slots. Guest down: `BUILD_LOCAL=true just ...` (empty builders, local `max-jobs = auto`). |
| machines-file `max-jobs` (jobs sent to the builder) | Mail host surmount-1 | Live guest `nix.settings.max-jobs` after measuring that box with `ssh surmount-1 inxi` / `lscpu`. Not laptop inxi. |
| Guest `MemoryMax` / `CPUQuota` | Mail host | Live guest facts. Do not change unless those remote facts prove they are still wrong. |

System Nix does **not** read `~/.config/nix/machines`. Root and the
laptop `nix-daemon` need `/etc/nix/machines` plus
`builders = @/etc/nix/machines`. A sudo password on that install is a
local laptop prompt, not proof the laptop is remote. Do **not** publish
guest RAM, disk, SKU, or IP numbers in git. CPU model plus physical vs
logical may go in the local implement report only. See also:
[docs/OPS.md](docs/OPS.md) **Remote Nix builder**.

Assume nothing. Run `inxi` (or `lscpu` / `nproc`) **on the machine you
mean**. Remote mail-host specs go over SSH as `nixbuilder` **without
sudo** (`just host-inxi`, or `nix shell nixpkgs#inxi -c inxi ...`
until `pkgs.inxi` is on the guest PATH after deploy). Never treat the
laptop as the remote. Do **not** set guest `max-jobs` to raw guest
`nproc`. See also: [docs/OPS.md](docs/OPS.md) **Host hardware probe**.
