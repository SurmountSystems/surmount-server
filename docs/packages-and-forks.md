# Packages and forks (how Surmount ships software today)

Plain English. No assumption that the reader already knows Fix ladder codes.
Ladder detail still lives in [fix-and-fixos.md](fix-and-fixos.md) if you
want depth.

**Last updated:** 2026-12-25 (dest crate lock prune on surmount-2: workspace rust-version 1.101.0 freeze, trim-paths=object freeze, dest PATH rustc 1.100.1 versus store rust-stable 1.101.0, dest cargo audit 465 crate dependencies with yanked on, yanked dest gate `tests/yanked-crate-dest-gate.nix`, dest flake-inputs bump not sampled). Prior 2026-12-22 (btop 1.4.8 overlay `nix/btop-paused-terminal-overlay.nix` appends `nix/patches/btop-paused-terminal-stall.patch` from aristocratos/btop commit 66f4335e; version stays 1.4.8; `modules/btop.nix` stays `pkgs.btop`). Prior 2026-12-14 (host channel nixos-unstable-small f56b7191; sqlite overlay doCheck=true with walsetlk excluded; rustc 1.100.1 stays nixpkgs-rust 90fcc98f). Prior 2026-12-13 (host channel nixos-unstable a349d4b3; rustc 1.99.1 vs 1.100.1; overlay keep/drop quoted; Arti 2.9.0; qemu-ga 11.1.2; meson hook in Rust). Prior 2026-12-12 (Stalwart pins are release binaries: 0.16.27 live and 1.2.4 as the gated cutover target, plus stalwart-migrate 1.1.0. The 1.1.0 source tarball and numeric-merge patch text was stale and is replaced in section 3.1.) Prior 2026-11-26 (The mail-vps package list uses nixpkgs `tokei` instead of `scc`. `htop` is not in that list. `btop` stays the host package from `modules/btop.nix`.) Prior 2026-10-23 (grok-oss and tau are not mail-host packages. The flake does not take those inputs and does not wire `packages.grok-oss` or `packages.tau`. Default mail-vps does not enable `surmount.grokOss` or `surmount.tau`. Host-local must not re-enable them. nixpkgs-rust stayed `9ecc0a672e9ef2ca4eec8e87dbee653607a7d332`, rustc 1.99.1. Host channel stayed nixos-26.05. Wrapped `speedtest` is `pkgs.ookla-speedtest` plus license/GDPR flags. `scc` is the nixpkgs package. `fio` and `sysstat` are nixpkgs packages on the mail-vps PATH.) Prior 2026-10-20 (grok-oss is commit pin `6703706cc7419ba71af549c1562017f302173c19`. nixpkgs-rust stayed `9ecc0a672e9ef2ca4eec8e87dbee653607a7d332`, rustc 1.99.1. Host channel stayed nixos-26.05. Wrapped `speedtest` is `pkgs.ookla-speedtest` plus license/GDPR flags. `scc` is the nixpkgs package.) Prior 2026-10-19 (grok-oss is commit pin `525538172dc21391bc690a4cc4a8706a5c554e47`. nixpkgs-rust stayed `9ecc0a672e9ef2ca4eec8e87dbee653607a7d332`, rustc 1.99.1. Crane stayed `bd63bf1d0a0f6dcacd7549c714a671ee63b0db6a`. sops-nix stayed `44931708c62937c2b1bf7953902989fa5bb9ee1b`. tau stayed `d2e1955b0491f538a486007d0d3ab779d95a828f`. Host channel stayed nixos-26.05. The package build uses `surmount-rust-1.99.1`.) Prior 2026-10-18 (nixpkgs-rust is commit `9ecc0a672e9ef2ca4eec8e87dbee653607a7d332`, rustc 1.99.1, `pkgs.arti` 2.7.0. grok-oss is commit pin `182293cb30fa5414dd47686b92708103519b7462`. Crane stayed `bd63bf1d0a0f6dcacd7549c714a671ee63b0db6a`. sops-nix stayed `44931708c62937c2b1bf7953902989fa5bb9ee1b`. tau stayed `d2e1955b0491f538a486007d0d3ab779d95a828f`. The package build uses `surmount-rust-1.99.1`.) Prior 2026-10-18 (flake input tau is the operator-synced repo SurmountSystems/tau at rev d2e1955b0491f538a486007d0d3ab779d95a828f, and surmount.tau.enable defaults false.) Prior 2026-10-17 (nixpkgs-rust moved to nixpkgs master `c46e6c9a80d68a8b92e75a2d2cb078a8f6d8dd81`, rustc 1.99.0, `pkgs.arti` 2.7.0. Crane moved to `bd63bf1d0a0f6dcacd7549c714a671ee63b0db6a`, one internal flake.lock commit after `47b6b27`. sops-nix stayed `44931708`. grok-oss is commit pin `decb052744d25b63dbca8a95ca65b4ad794b9ad5` on `github:SurmountSystems/grok-oss`, not floating `main`. nixpkgs nixos-26.05 stayed `26f4107e47e3ad0ffd0db220469ba83b6f6d96e8`. splora stayed `5164864cb7349fabc961b5e6c9da2829106bff5f`. advisory-db stayed `999ec89d5d3f10f20be14750ec8c2d8b44e0ac9b`. surmount-site stayed `82e07195e6aa221efe838e652ed8d2d8535b5cac`. Stalwart server 0.16.26, cli 1.0.13, webui 1.0.11, spam-filter 3.0.2, and vandelay 1.0.12 were still the latest GitHub tags. The package build still uses `surmount-rust-1.99.0`.) Prior 2026-10-17 (nixpkgs-rust `93b590222c0327b3d952e8e30905e2bd5fed3293`, rustc 1.99.0, `pkgs.arti` 2.7.0. Stalwart server 0.16.26, vandelay 1.0.12. sops-nix `44931708`. Crane stayed `47b6b27`. grok-oss is commit pin `decb052744d25b63dbca8a95ca65b4ad794b9ad5`, crate version still 1.0.45 in `xai-grok-version`. nixpkgs nixos-26.05 is `26f4107e47e3ad0ffd0db220469ba83b6f6d96e8`. splora is `5164864cb7349fabc961b5e6c9da2829106bff5f`. advisory-db is `999ec89d5d3f10f20be14750ec8c2d8b44e0ac9b`. surmount-site stayed `82e07195e6aa221efe838e652ed8d2d8535b5cac`. The package build still uses `surmount-rust-1.99.0`.) Prior 2026-10-14 (grok-oss `main` moved to `b7ab91532c9e8008081b4f281794be43ecae73a6`, GitHub pull 167, crate version 1.0.45 in `xai-grok-version`. The package build still uses `surmount-rust-1.99.0`.) Prior 2026-10-10 (nixpkgs-rust moved off nixos-unstable to `c9f19b6be67332ce2ee7520c1630c804685df838`, rustc 1.99.0, `pkgs.arti` still 2.6.0. Host nixos-26.05 `pkgs.rustc` is still 1.95.0. grok-oss was `github:SurmountSystems/grok-oss/main` at `d1d3b7377e85c760caf17b74cf6d319301a77d1e`. Crane stayed `47b6b27ed9a3a9181415e4367d0c30ab2a0e0250`.) Prior 2026-10-03 (flake lock moved: nixpkgs nixos-26.05 `774debe7a0d1b496e35677ad955a1011c6ff74f3`, nixpkgs-rust `c59305bab2065cfecc4944690d9eedbb56f3a9fa` with rustc 1.98.1 and `pkgs.arti` 2.6.0, advisory-db `ef6173cbc5c50ec8166f9a5b28f07834144373ee`, splora `32f52e8da3ae860a36d39bce334e80e7e624d5a8`, crane `47b6b27ed9a3a9181415e4367d0c30ab2a0e0250`, sops-nix `5efb5a6f4f5ab192817d28557dd4d650fa14d866`. surmount-site stayed `82e07195e6aa221efe838e652ed8d2d8535b5cac`. grok-oss stayed `6edf5fda9507c9e3c9c9f5a67871ebb3ce6cca7d` because branch `remote-1` is gone. Stalwart FODs are server 0.16.24, cli 1.0.13, webui 1.0.11, spam-filter 3.0.2, and vandelay 1.0.11. The Arti package stayed 2.6.0.) Prior 2026-09-19 (`surmount.sploraIndexer` is the host-local single-knob wrap over imported `nixosModules.splora`; flake input `splora` on the `surmount` branch, then locked rev `be3603dbd8e6ef0c24e37fe07beaf8067bfa2d0b`; prior lock `22d6dcf7f76c1cacc23220d80203099018cde3aa`; instance options already include cookieFile, daemonRpcAddr, jsonrpcImport, daemonDir = null, publicHealth, db cache 24, httpSocketFile default `/run/splora/${name}.http.sock`; this repo does not wrap crane src). Prior 2026-09-01 (this tree briefly wrapped crane src; that wrap is deleted). Prior 2026-09-01 (flake input `splora` from `github:SurmountSystems/splora` on the `surmount` branch; not in-tree). Prior 2026-08-27 (workspace clippy style allows in `crates/Cargo.toml`; flake clippy is `-D warnings` only. Overlay/packages/`just` still `nix run` only.)
**Operator direction:** [operator-direction.md](operator-direction.md)

---

## 1. Three names that matter

| Name | What it is | Today? |
|------|------------|--------|
| **upstream nixpkgs** | Community package set and NixOS modules. Flake input `nixpkgs` (currently **nixos-unstable-small**, locked `f56b7191d809249788d7f197f635b2526b860bca`). Host rustc on that rev is **1.99.1**. Small `rust_1_100` is **1.100.0**. Crate rustc from `nixpkgs-rust` `90fcc98f209dfeaaa598e945beb07f767fb5a383` is **1.100.1**. Workspace `rust-version` freeze is **1.101.0**. dest PATH rustc on surmount-2 is **1.100.1**. dest store rust-stable is **1.101.0**. dest flake-inputs bump: not sampled (L3-B-flake-inputs waits on L2-A-wire freeze). Do not unify those inputs. | Yes. Base OS, kernel, many libraries, unrelated services. |
| **Surmount package overlay** | Packages and modules **we own in this repo** so critical engines are not stuck on channel lag. Lives under `nix/packages/`, wired through `nix/overlays.nix` and `flake.nix`. | Yes. Stalwart pin, CLI, webui assets, spam-filter FODs, management-ui, custom Stalwart service module. |
| **future fixpkgs channel** | A later shared Surmount package set/channel other repos can consume (same pins, one bump). | Not shipping as a separate product yet. Grow into it when multiple trees need the same overlay. |

**Fix** / **FixOS** are names for deeper ownership of Nix / NixOS lineage if
evidence says we need it. They are not required to understand day-to-day
package bumps in this repo.

```text
  upstream nixpkgs  (community)
         |
         |  overlay / flake packages
         v
  Surmount package overlay  (this repo: nix/packages + modules)
         |
         |  later, if many repos need the same pins
         v
  future fixpkgs channel  (shared Surmount set)
```

---

## 2. What we own in-tree today

| Path | Role |
|------|------|
| `nix/packages/stalwart-mail.nix` | Stalwart server pins: live server 1.2.4 when cutover is true, repository pin `stalwart-mail-v1` 1.3.2 as of 2026-12-22 because upstream withdrew v1.2.4 (upgrading the live server is a separate decision), 0.16.27 remains in tree as the default package argument, release binaries |
| `nix/packages/stalwart-migrate.nix` | `stalwart-migrate` 1.1.0 release binary (0.16 to 1.x store copy) |
| `nix/packages/stalwart-cli.nix` | CLI pin (admin only; no Maildir import on 1.0.x) |
| `nix/packages/vandelay.nix` | Official 0.16 Maildir++ / JMAP importer-exporter |
| `nix/packages/stalwart-webui.nix` | WebUI assets FOD |
| `nix/packages/stalwart-spam-filter.nix` | Spam rules FODs |
| `nix/packages/management-ui.nix` | Surmount Axum UI (crane) |
| `nix/packages/surmount-public-site.nix` | Apex/www static site from flake input `github:SurmountSystems/site` (no NPM; operator bumps rev) |
| `nix/packages/arti-onion-service.nix` | Surmount-owned Arti **2.9.0** source build + `onion-service-service` and `hs-pow-full`; distinct from stock `pkgs.arti`. Stock on a349d4b3 is also 2.9.0 with `buildFeatures = [ "full" ]`, not those two features by name. `cargoHash` is set to sha256-hlB0N4mU5xeIcYjAuScgXMlQ283sr7nLUvmgWBM8Ji0=. |
| `nix/packages/surmount-private-data.nix` | Private-data pattern scanner (crane). `nix run .#surmount-private-data`. Pre-commit + `just check-private-data` / `just private-data`. |
| `nix/packages/surmount-host-logs.nix` | Host journal status/follow (crane). `nix run .#surmount-host-logs`. `just host-logs`. Journald stays source of truth. |
| `nix/packages/surmount-shc.nix` | SHC customer user-api client (crane; rDNS PTR + tickets). `nix run .#surmount-shc`. `just rdns-shc`. No python3. |
| `nix/packages/surmount-niced-builder.nix` | Niced ssh-ng nix-daemon helper (crane). `nix run .#surmount-niced-builder`. Installed as `/etc/surmount/niced-builder` when remote builder is on. MemoryMax stays on the NixOS module. Not a mail wrapper. |
| `nix/packages/lean4.nix` | Official Lean **4.37.1** linux x86_64 release (tag `v4.37.1`). `nix run` is not the builder path. `modules/remote-builder.nix` puts `lean`, `lake`, `leanc`, and `leanmake` on the nixbuilder login PATH from this pin. Not channel `pkgs.lean4` (4.29.1). |
| `nix/packages/surmount-leftover-homes.nix` | Refuse leftover repo `.agents` / `.grok` homes (crane). `nix run .#surmount-leftover-homes`. Fixtures live under `crates/surmount-leftover-homes/testdata/`. |
| `nix/packages/surmount-host-probe.nix` | inxi (no TTY), btop (TTY), hybrid TLS probe, Eternal Terminal client. `nix run .#surmount-inxi-host` / `.#surmount-btop-host` / `.#surmount-tls-hybrid` / `.#surmount-et`. |
| `nix/packages/surmount-static-sites.nix` | Apex/www publish + proven DS3018xs extra vhosts. `nix run .#surmount-deploy-static-sites` / `.#surmount-sync-static-sites`. |
| `nix/packages/surmount-diskstation.nix` | AFP mount, mDNS discover, MailPlus uid copy, public-dashboard compose. `nix run .#surmount-diskstation-afp-mount` and sibling apps. |
| `nix/packages/surmount-deploy-host.nix` | Host deploy driver (crane). `nix run .#surmount-deploy-host`. |
| `nix/packages/surmount-dns-zone.nix` | Namecheap zone tool (crane). `nix run .#surmount-dns-zone`. |
| `nix/packages/surmount-domain-audit.nix` | Public DNS/mail posture audit (crane). `nix run .#surmount-domain-audit`. |
| `nix/packages/surmount-host-cutover.nix` | Host cutover pack (crane). `nix run .#surmount-host-cutover`. |
| `nix/packages/surmount-acme-namecheap.nix` | Namecheap DNS-01 hook, laptop renew, host-profile render (crane). `nix run .#surmount-laptop-renew-cert` and sibling apps. |
| `nix/packages/surmount-stalwart-ops.nix` | Stalwart operator drivers (crane). `nix run .#register-dkim`, `.#free-stalwart-public-443`, `.#point-stalwart-mail-tls`, `.#add-stalwart-token`, `.#bootstrap-stalwart-api-token`, `.#stalwart-recovery-unlock`. |
| `nix/packages/surmount-mail-import.nix` | Maildir++ import via Vandelay (crane). `nix run .#surmount-mail-import-maildir`. |
| `nix/packages/surmount-secrets-install.nix` | Domain A to Domain B install + Vaultwarden export-to-staging (crane). `nix run .#secrets-install-host` / `.#secrets-export-bw-to-staging`. |
| `nix/packages/surmount-secrets-prompt.nix` | Domain A no-echo intake (crane). `nix run .#surmount-secrets-prompt`. `just secrets-prompt`. |
| `nix/packages/surmount-rekey.nix` | SHC backup re-key paste (X25519 age identity + gpg wrap, not the age crate). `nix run .#surmount-rekey`. `just rekey`. Prints `age1...` for type PGP. Never prints the age secret. |
| `nix/overlays.nix` | Extra pins (flake `surmountOverlay` is primary). tzdata 2026e sets `doCheck = false`. Host channel is **nixos-unstable-small** locked `f56b7191`. Channel `pkgs.nix` is **2.35.6**. Inner deploy Nix stays **2.36.0**. Do not take 2.35.6 as the deploy wrapper. |
| `modules/stalwart-service.nix` | 0.16+ `config.json` service (disables both stock paths: `services/mail/stalwart-mail.nix` and `services/mail/stalwart.nix`; option `services.stalwart`; unit stays `stalwart-mail.service`) |
| `modules/*.nix` | Surmount NixOS modules |
| `flake.nix` / `flake.lock` | Inputs, checks, host entrypoints |
| `nix/packages/systemd-builtin-units.nix` | Rust replacement for systemd 262.2 `generate-builtin-units.py` (`surmount-systemd-builtin-units`). |
| `nix/packages/filesystem-sets-gen/main.rs` | Std-only Rust generator that replaced systemd `filesystem-sets.py` (`filesystem-sets-gen`). |
| `nix/packages/systemd-dlopen-runpath.nix` | Python-free FDO `.note.dlopen` RUNPATH walker (`surmount-systemd-dlopen-runpath`). `n_type` `0x407c0c0a`. Not stock auto-patchelf. |

**systemd Python replacements:** meson no longer runs python3. These
Rust programs replace the Python tools that build still needed.

1. `surmount-systemd-builtin-units` (`nix/packages/systemd-builtin-units.nix`) generates builtin units.
2. minijinja-cli (upstream static binary in `nix/overlays.nix`) renders systemd templates.
3. `filesystem-sets-gen` (`nix/packages/filesystem-sets-gen/main.rs`) emits filesystem-sets C.
4. `surmount-systemd-dlopen-runpath` (`nix/packages/systemd-dlopen-runpath.nix`) walks FDO `.note.dlopen` notes (`n_type` `0x407c0c0a`) and writes `DT_RUNPATH`. Stock auto-patchelf stays off (`dontAutoPatchelf = true`).
5. `meson-setup-hook-gen` (`nix/packages/meson-setup-hook/main.rs`) emits the muon meson setup hook. Channel meson 1.12.1 is still `python3.pkgs.buildPythonApplication` (quoted a349d4b3). Keep muon.

## Overlay keep and drop (quoted f56b7191, 2026-12-14)

Drop only when the channel already does the job. Keep when the mail-host python3 throw, muon, or a serial check still requires the overlay.

1. Drop `glibc-2.44-overlay.nix` and `glibc-2.44-stdenv-deps.nix` from the mail-host overlay list. `pkgs.glibc.version` on f56b7191 is `2.44-79`, equal to live gen 85. Do not apply that overlay. Mixing a second glibc with nixpkgs-rust rustc (narinfo refs glibc 2.44-57) is forbidden. Highest glibc in the new closure must remain 2.44-79.
2. Keep `glibc-header-gen-overlay.nix`. python3 still throws, and glibc Makerules still call `surmount-glibc-gen-as-const`.
3. Keep `nix-boehmgc-install.nix`. Inner Nix is still the 2.36.0 binary FOD that needs `libgc.so.1`.
4. Keep `sqlite-walsetlk-check-overlay.nix`. sqlite 3.54.1 keeps `doCheck = true`. Overlay sets `TSTRNNR_OPTS=~walsetlk`, `NJOB=32`, and a postPatch early `finish_test; return` so `do_test 3.7` cannot hang. NIX_BUILD_CORES stays 32. Do not set `doCheck = false`. Do not skip the whole suite.
5. Keep `llvmPackages_21` on the mail-host overlay list only. `llvmPackages_21.libllvm.nativeBuildInputs` still names `python3-3.14.10-env`, and cmakeFlags still include `LLVM_INCLUDE_TESTS=TRUE` and `LLVM_BUILD_TESTS=TRUE`.
6. Keep muon as `pkgs.meson`. Channel meson 1.12.1 is still a Python application. The setup hook is now emitted by Rust (`meson-setup-hook-gen`). No product `meson-setup-hook.sh`.
7. Keep `surmountQemuGa`. Stock `qemu.ga` is 11.1.2 and `nativeBuildInputs` include python3. The wrap copies channel `qemu.ga` from `surmountQemuGaSrc` (flake `mkPkgsBare` / module-eval `pkgs`) and patchelfs it with that set's `runCommand` and glibc. Do not interpolate `prev.qemu.ga` or `prev.glibc` after the python3 throw: nixpkgs `callPackage` uses `final.python3`, and `prev.runCommand` still evaluates unfixed glibc. Do not use autoPatchelfHook. t73b expects name prefix `qemu-ga-11.1.2`.
8. Keep bind, pixman, protobuf, libcap-without-go, libpsl-without-python, grub-mount, pcsclite, shared-mime-info, discarded-qualifiers, eternal-terminal, and nix-skip-clang-tidy overlays. Channel evals did not quote that those checks already pass.
9. Keep Arti as `nix/packages/arti-onion-service.nix`. Stock `pkgs.arti` is 2.9.0 with `buildFeatures = [ "full" ]`, not `onion-service-service` and `hs-pow-full` by name.
10. Keep `nix/mail-vps-disable-cinnamon.nix`. Quoted 2026-12-13T15:25:02Z `nix --option builders '' eval .#nixosConfigurations.mail-vps.pkgs.surmountQemuGa.name` failed with `The option hardware.bluetooth does not exist` from `services/desktop-managers/cinnamon.nix`. After importing this disable, the same eval printed `qemu-ga-11.1.2`. Interpolating `prev.qemu.ga` or `prev.glibc` into the wrap still threw `mail-host eval refuses python3`. The wrap now uses `surmountQemuGaSrc` (a package set without the throw) for qemu.ga, runCommand, and glibc.
11. Keep `nix/btop-paused-terminal-overlay.nix`. Version stays 1.4.8. Overlay appends `nix/patches/btop-paused-terminal-stall.patch` (aristocratos/btop commit 66f4335e, pull request 1863). `atomic<bool> writing` wraps the runner `cout` flush. `wait_idle` in `Runner::run` and `Runner::stop` accrues stalled time only when not writing or quitting, each step capped at 1000ms. `modules/btop.nix` stays `pkgs.btop`. Do not bump the package version.

**Flake input, not in-tree:** `splora` is `github:SurmountSystems/splora` on
the `surmount` branch (locked rev `79e0cae72e6e3d709465929c04866575f0acdd6e`; GitHub HEAD 2026-12-13).
This repo imports `nixosModules.splora` and overlays `pkgs.splora` /
`pkgs.splora-liquid` from the input packages. Operator bumps with
`nix flake update splora`. Do not copy the splora tree into this repo.
Mempool REST needs a reachable Bitcoin JSON-RPC, a cookie file path, and
one indexer instance. A local bitcoind datadir on this guest is not
required for REST. This tree keeps `surmount.sploraIndexer` as the
host-local single knob (default off): one imported instance, cookie path
charset, `daemonDir = null`, first-class `jsonrpcImport` / `publicHealth`
/ 24 MiB db cache. The wrap does not fight the imported module; it does
not mkForce ReadOnlyPaths or inject those flags via extraArgs. HTTP/2 and
HTTP/3 stay on this-tree Axum. Do not start five indexers. Do not set
`services.splora.enable` or `surmount.sploraIndexer.enable` on the public
sample host.

Tau is not a mail-host package. This flake does not take a tau input
and does not overlay `pkgs.tau`. `surmount.tau.enable` defaults false
and eval fails if it is true. Do not re-enable from host-local.

Grok OSS is not a mail-host package. This flake does not take a
grok-oss input and does not overlay `pkgs.grok-oss`.
`surmount.grokOss.enable` defaults false and eval fails if it is true.
Do not re-enable from host-local.

### Upstream crane omits Menhera config from Nix src (Splora)

The committed splora `.cargo/config.toml` still has
`[source.crates-io] replace-with = "menhera-cooldown"` for laptop
`cargo`. Laptop cargo in the splora git tree still uses Menhera.

The pin's crane `src` omits that file and keeps `Cargo.lock`. After
vendor, `buildDepsOnly`, `buildPackage`, and nextest pass
`--offline --locked`, so Nix does not query
`index.crates.menhera.org`. That strip lives in the splora flake, not
in this overlay. Do not add a second wrap here that copies src and
rewrites `.cargo/config.toml`.

Eval proof (no rocksdb compile, no guest OOM):
`nix eval --max-jobs 0 path:$PWD#checks.x86_64-linux.splora-package-contract`.
That check reads the input config (still Menhera for laptop cargo) and
asserts this tree does not set a wrap passthru. It does not build
`splora-deps`. Do not `nix build .#splora` on the mail guest from an
agent. Do not set `outputHash` on `splora-deps` to give it network.

### Reasonable leftover exceptions (not product bash)

Product ops drivers are Rust plus one `callPackage` file each. These leftovers
are **not** that class. Do not treat them as unfinished conversion, and do not
grow new `.sh` drivers next to them.

| Leftover | Why it may stay |
|----------|-----------------|
| `crates/surmount-leftover-homes/testdata/*.sh` (three files: bad mkdir relative, bad mkdir root, good mktemp) | Scanner **fixtures**. They are sample inputs the crate tests read, not programs we run. |
| `script/git-hooks/pre-commit` | Git requires a shebang file. This one execs PATH `surmount-private-data --git-hook` with the hook basename. Stamp matching and hook mode live in the crate. Install the flake package onto PATH (`docs/hygiene.md`). It is not a product driver. |
| `script/git-hooks/pre-push` | Symlink to `pre-commit`. Same shebang, `--git-hook pre-push` (stdin refs). |
| `script/laptop-renew/*.service` and `*.timer` | systemd units for laptop Let's Encrypt renew. The program is `nix run .#surmount-laptop-renew-cert`. |

Do **not** wrap leftover bash in `writeShellApplication`. Do **not** grow
`justfile` into a second program. Operator face is `nix run .#<app>` with a
thin just alias.

**Arti note:** stock nixpkgs `pkgs.arti` on host a349d4b3 is **2.9.0** with
`buildFeatures` `["full"]` only. That is not `onion-service-service` and
`hs-pow-full`. Surmount owns the Arti pin at
`nix/packages/arti-onion-service.nix` (`2.9.0` from GitLab `arti-v2.9.0`).
The package does not use stock `cargoDeps`. `cargoHash` for 2.9.0 is
`sha256-hlB0N4mU5xeIcYjAuScgXMlQ283sr7nLUvmgWBM8Ji0=`.
The package enables cargo feature `onion-service-service` and is exposed as
`pkgs.artiOnionService` / `packages.*.arti-onion-service` (it does **not**
replace `pkgs.arti`). rustc
comes from flake input `nixpkgs-rust` when Arti MSRV exceeds the host
channel pin. Module `arti-hidden-service.nix` prefers
the Surmount package when `package` is null. Cargo build is heavy and is
**not** in `checks.*.ci`; the eval contract asserts version 2.9.0 and does
not embed a fake hash.
Live Tor publish remains residual (operator HS keys + network verify). No
official multi-arch Arti release binaries, so this is source build not binary
FOD.

**Why own Stalwart here:** older host channels shipped ancient 0.11.8.
Greenfield wants **current** Stalwart. Channel lag is not a reason to ship
old mail.

**Why own Arti here:** same spirit. Channel 1.4.2 lag is not a reason to ship
old Tor for the required HS surface.

**Operator tools:** each tool is one `callPackage` file under
`nix/packages/`, a workspace crate, flake `packages` / `apps` / overlay
attr, and hermetic `checks` (in `checks.*.ci` when crate src is present).
`just` is a thin alias that only `nix run`s. Product `script/*.sh` drivers
are gone. This is **not** a mega `ops.nix` and **not** leftover bash copied
into `writeShellApplication`.

**SHA-1 (later DNS wave, not a Wave 1 parser):** DNS / parent DNSSEC tooling
must fail closed on DS digest type 1 (SHA-1). Do not treat leftover SHA-1
parent records as acceptable. Wave 1 does not add a DNS parser. Living
policy: [DNS.md](DNS.md), [SECURITY.md](SECURITY.md).

---

## 3. Packaging modes for Stalwart

### 3.1 Current: release-binary FODs, two pins

- `nix/packages/stalwart-mail.nix` downloads the upstream release binary
  (`stalwart-<arch>-unknown-linux-gnu.tar.gz`) and patches the ELF
  interpreter and rpath. It holds two pins, picked by its `version`
  argument: **1.2.4** is the live engine when
  `surmount.stalwartStoreMigrate.cutover` is true. The repository pin
  for flake package `stalwart-mail-v1` moved to **1.3.2** on 2026-12-22
  because upstream withdrew v1.2.4, and upgrading the live server is a
  separate decision. **0.16.27** remains in tree as the default
  package argument (flake package `stalwart-mail`). cutover stays true.
  Checked 2026-12-22: 1.3.2 is the newest 1.x tag, 0.16.27
  the newest 0.16.x.
- `nix/packages/stalwart-migrate.nix` pins the upstream `stalwart-migrate`
  release binary (**1.1.0**, 2026-12-04, standard build). 1.1.0 writes stores
  for Stalwart v1.2.3 and newer.
- `surmount.stalwartStoreMigrate.cutover` stays true
  (`modules/stalwart-store-migrate.nix`). Do not delete, replace, or
  reimport the live store under `/var/lib/stalwart-mail`. Never point a
  second engine at `/var/lib/stalwart-mail/db`.
- RocksDB is bundled in the release binaries. This repo does not link
  `pkgs.rocksdb` for Stalwart.
- History: an earlier tree built a 1.1.0 source tarball with
  `nix/patches/stalwart-1.1.0-numeric-value-merge.patch` so 1.x could open the
  0.16 store. That approach is gone: no package references the patch any
  more, and the migrated v1 store is written by `stalwart-migrate` instead.
  The patch file is still in the tree, unreferenced.

### 3.2 Goal when the RocksDB pin matches: system RocksDB

When the crate and `pkgs.rocksdb` are the same RocksDB:

1. Build Stalwart from a **known source rev** (upstream tag or Surmount fork).
2. Link **`pkgs.rocksdb`** (or fixpkgs rocksdb) with a known version/ABI
   rather than relying only on the crate-bundled sources.
3. One RocksDB to patch and audit on the host story; better determinism for
   native code we care about.

Do not point a Stalwart build at nixpkgs RocksDB 10.10.1. That is a
different library than the 11.8.1 submodule the crate compiles. Mark that
gap honestly. The release binaries in use today bundle their own RocksDB.

### 3.3 Spam-filter and WebUI FODs

Separate fixed-output fetches. Bump when upstream release notes require it.
Not the message database.

---

## 4. Surmount fork of Stalwart

**Directed (operator 2026-07-30 follow-up):** use
**SurmountSystems/stalwart** so Surmount can patch when needed. The fork
**must be integrated into our Nix flakes** (flake input), not left as a
forever side manual build outside the flake.

**Remote:**
`git@github.com:SurmountSystems/stalwart.git`
(HTTPS equivalent if the repo is public and SSH is undesirable for flakes.)

### Required: flake input consume path

Document the wired choice in `flake.nix` comments when the input lands.

#### Primary: flake input with pinned rev

```nix
# Illustrative only. Operator sets ref/rev and bumps deliberately.
stalwart-src = {
  url = "git+ssh://git@github.com/SurmountSystems/stalwart.git?ref=main";
  # After first lock, prefer pinning flake.lock rev; bump with:
  #   nix flake lock --update-input stalwart-src
  # For tag tracking:
  #   url = "git+ssh://git@github.com/SurmountSystems/stalwart.git?ref=refs/tags/v0.16.15";
};
```

- **Operator** bumps the input when the fork moves.
- Package expression builds from `inputs.stalwart-src` when source build is
  enabled.
- Until source build works, the fork still tracks **release tags** and we can
  keep binary FODs whose version matches the fork's release line (URLs may
  still point at upstream release assets until fork assets differ).

#### Optional aid: operator-managed path or submodule under `ref/`

```text
ref/stalwart/   # submodule or manual clone; operator maintains
```

- Prefer flake inputs over ambient paths for pure eval.
- `ref/` remains study-only for unrelated trees; if used as a build input,
  it must be intentional and locked, and still not replace flake integration
  as the long-term story.
- **Operator** updates the submodule. Agents do not `git submodule update`
  push cycles unless explicitly instructed.

#### Release binaries for the live and target server packages

The live server is 1.2.4. The default package argument is the upstream
0.16.27 release binary and the cutover-target package is the 1.3.2
release binary, both from
`nix/packages/stalwart-mail.nix`. A fork flake input is not required for
either. The repository pin moved to 1.3.2 on 2026-12-22 because
upstream withdrew v1.2.4, and upgrading the live server is a separate
decision.

1. Fork tracks/mirrors upstream tags (or Surmount-tagged releases).
2. While the package is a release binary, `nix/packages/stalwart-mail.nix`
   downloads it. A source build only follows once the fork matters.
3. When a later Surmount fork rev matters, switch the source input to
   that rev via the flake input.

### Agent rules (hard)

| Agents may | Agents must not |
|------------|-----------------|
| Read package files; suggest version bumps | `git commit` / `git push` to the fork or this repo |
| Update hashes **in this repo** when the operator asked for a version bump | Open PRs to SurmountSystems/stalwart without explicit instruction |
| Document consume patterns | Assume network clone of the fork is always allowed |
| Mark binary vs source gaps | Touch fork git history "to help" |

Agents never treat fork maintenance as implied by a docs edit.

### Bump checklist (human)

1. Decide version or fork rev.
2. If binary FOD: prefetch tarballs; paste hashes into
   `nix/packages/stalwart-mail.nix` (and cli/webui/spam as needed).
3. If source input: `nix flake lock --update-input stalwart-src` (or edit rev).
4. Read upstream `UPGRADING` notes for that tag.
5. `nix build .#stalwart-mail` (and checks).
6. Update evidence notes if store/config surface changed.
7. Human-signed commit in **this** repo when ready.

---

## 5. How this relates to Fix / fixpkgs later

| Phase | What you do |
|-------|-------------|
| Now | Surmount package overlay in `surmount-server` only |
| Several hosts/repos need same pins | Extract overlay into a small flake others input (**early fixpkgs-shaped channel**) |
| Module/installer policy diverges hard | Climb FixOS ladder with evidence ([fix-and-fixos.md](fix-and-fixos.md)) |
| Evaluator/daemon policy diverges hard | Climb Fix ladder with evidence |

Do not rename day-to-day overlay work as "we forked NixOS" if we only pin
Stalwart binaries.

---

## 6. Version validation

### tzdata 2026e `now.ck` (2026-11-04)

Locked nixpkgs is `github:NixOS/nixpkgs/nixos-26.05` rev
`7dcdd87373d72e7a2173e4db02e20d3d7f495cfd`. That rev builds tzdata
2026e with `doCheck = true`. On or after 2026-11-01 the `now.ck` test
fails (`make: *** [Makefile:1006: now.ck] Error 1`) because
America/Phoenix and America/Vancouver are identical from now on. The
same check also names America/Mexico_City with America/Edmonton, and
America/Jamaica with America/Winnipeg. That is a date-dependent check,
not a gcc failure and not an x86-64-v3 failure. The failing step is
`awk -f checknow.awk zonenow.tab` (make target `now.ck`). `nix/overlays.nix`
copies [NixOS/nixpkgs pull 582069](https://github.com/NixOS/nixpkgs/pull/582069)
(accessed: 2026-11-04) until this lock contains that change. The overlay
sets `doCheck = false` with the same IANA thread comment as the pull.
The flake applies that file beside
`surmountOverlay` for `mkPkgs` and for `nixosConfigurations.mail-vps`.
`gcc.arch` and x86-64-v3 stay as they are. `surmount-remote` stays.

When touching package pins:

1. Check upstream latest stable/tag for that component.
2. Prefer current majors (greenfield rule).
3. Record measured version in architecture-review / research notes when the
   pin changes meaningfully.
4. Do not leave docs saying "current" with a stale concrete number elsewhere
   without a pointer to the package file as source of truth.

Source of truth for Stalwart server version: `nix/packages/stalwart-mail.nix`
`version` field (and `flake.lock` if a src input exists).

---

## 7. Dest crate lock, rustc floor, and leftover compilers (2026-12-25)

**horizon** is this laptop. **surmount-2** is dest. The dest checkout is
`/home/nixbuilder/surmount-server-dest-parallel`. dest cargo env is
`CARGO_TARGET_DIR=/home/nixbuilder/cargo-target` and `CARGO_BUILD_JOBS=80`
under `nice -n 19`. Never `/dev/shm`. Never max-jobs 32. Do not add
`#[optimize]` attributes. Keep surmount-1 `x86-64-v3` and surmount-2
`x86-64-v4`. Keep zero Python and bash in runtime closures.

### Workspace freeze (horizon L3-A-manifest)

Root `Cargo.toml` is a virtual workspace. Frozen keys:

```
rust-version = "1.101.0"
```

```
[profile.release]
trim-paths = "object"
```

Those keys landed in 30 manifests (1 root + 26 members + 3 excluded).
`[workspace.dependencies]` was not edited. The freeze is not a dest
flake-inputs bump.

### dest rustc and cargo (this-turn dest probes)

dest PATH (`/run/current-system/sw/bin`):

```
rustc 1.100.1 (20ddd0171 2026-11-25) (built from a source tarball)
RUSTC_EXIT:0
cargo 1.100.1 (3acc79c0c 2026-11-05)
CARGO_EXIT:0
```

dest store rust-stable
`/nix/store/xclcqzk89riwivx80di7b9g3x9qjkccb-rust-stable/bin`:

```
rustc 1.101.0 (4fe83d837 2026-12-22)
cargo 1.101.0 (6b5fa4792 2026-12-16)
clippy 0.1.101 (4fe83d837d 2026-12-22)
```

PATH cargo 1.100.1 cannot parse `trim-paths = "object"`. Workspace
clippy that parsed the freeze used dest store rust-stable 1.101.0.
Putting rustc 1.101.0 on dest PATH is leftover dest rustc floor work.

dest `rustc --print cfg` (PATH 1.100.1):

```
debug_assertions
panic="unwind"
target_abi=""
target_arch="x86_64"
target_endian="little"
target_env="gnu"
target_family="unix"
target_feature="fxsr"
target_feature="sse"
target_feature="sse2"
target_has_atomic="16"
target_has_atomic="32"
target_has_atomic="64"
target_has_atomic="8"
target_has_atomic="ptr"
target_has_atomic_primitive_alignment="16"
target_has_atomic_primitive_alignment="32"
target_has_atomic_primitive_alignment="64"
target_has_atomic_primitive_alignment="8"
target_has_atomic_primitive_alignment="ptr"
target_os="linux"
target_pointer_width="64"
target_vendor="unknown"
unix
```

dest has no rustup. dest `rustc +nightly -Z unstable-options --print=check-cfg`
and dest `rustc -Z unstable-options --print=check-cfg` both exit 1:

```
error: the option `Z` is only accepted on the nightly compiler
```

That nightly `check-cfg` probe is leftover.

**dest flake-inputs bump:** not sampled (L3-B-flake-inputs waits on
L2-A-wire freeze). Baseline and L3-A-wire still quote `flake.lock`
nixpkgs-rust `90fcc98f209dfeaaa598e945beb07f767fb5a383`.

### Before versus after dest cargo counts

Counts come from `/home/hunter/.agents/reports/l3-b-baseline-audit-prune.md`
(before) and `/home/hunter/.agents/reports/l3-b-lock-prune.md` (after).
This section does not invent a number those reports did not print.

| Metric | Before (baseline) | After (lock) |
| --- | --- | --- |
| Occupancy COUNT_EXCL_DAEMON | 0 | 0 |
| dest PATH rustc / cargo | 1.100.1 / 1.100.1 | 1.100.1 / 1.100.1 |
| dest store rust-stable | not the PATH guest | rustc 1.101.0, cargo 1.101.0, clippy 0.1.101 |
| Cargo.lock packages | 463 | 465 crate dependencies (dest cargo audit) |
| dest cargo audit --deny warnings | EXIT=0, yanked on, 0 yanked names, 0 warnings, ignore RUSTSEC-2024-0436 | EXIT=0, yanked on, YANKED_KEY_ABSENT, 465 crate dependencies |
| dest cargo deny check | EXIT=0, advisories/bans/licenses/sources ok | EXIT=0, warning[advisory-not-detected] RUSTSEC-2024-0436 |
| Unique crate names with 2+ versions (lock) | 29 | not sampled |
| dest linux cargo tree -d two-version names | 16 | not counted as a number in the lock report; dest cargo tree -d listed two-version crates including h3 0.0.8/0.0.9 and h3-quinn 0.0.10/0.0.12 plus the names also listed in the baseline |
| cargo-deny duplicate warning names | 18 | not counted as a number in the lock report; dest cargo deny added h3 and h3-quinn duplicates; thiserror-impl and windows-link/windows-sys still warn |
| paste | yes, 1.0.15 via leptos 0.8.23 | yes, 1.0.15 via leptos (keep RUSTSEC-2024-0436 until paste is gone) |
| heapless | no | not re-sampled |
| dest cargo-machete unused names | rustls-pki-types (management-ui), EXIT=1 | none, EXIT=0 |
| dest cargo-udeps | dest does not have it | not sampled |
| dest cargo-outdated root behind latest | h3, h3-quinn, rpassword | not sampled |
| dest flake.lock nodes | 32 | dest flake-inputs bump: not sampled |
| generic-array 0.14.7 | wait (lock via crypto-common 0.1.7) | wait |
| matchit 0.8.4 / axum 0.8.9 | wait | wait |
| rpassword in Cargo.lock | 7.5.5 (outdated vs 8.0.0) | 8.0.0 (lock dest cargo deny duplicate list) |

Yanked dest gate: `tests/yanked-crate-dest-gate.nix`. Token
`yanked-crate-dest-gate-ok`. Named dest dest-eval contracts:

- `yanked_crate_dest_gate_ok_deny_toml_yanked_deny`
- `yanked_crate_dest_gate_ok_ignore_is_only_rustsec_2024_0436`
- `yanked_crate_dest_gate_ok_dest_audit_does_not_disable_yanked`
- `yanked_crate_dest_gate_ok_dest_eval_contracts_loads_this`

Keep `RUSTSEC-2024-0436` ignored until paste is gone. Do not dump a
crates.io tree for generic-array 0.14.7 or matchit 0.8.4.

### dest cargo test and dest clippy (lock report; not re-run)

This L3 did not re-run dest `cargo test --workspace` or dest workspace
clippy. Quote the lock report:

- dest `cargo test --workspace`: already 101 on three
  `surmount-rustc-floor-check` tests. Do not edit
  `crates/surmount-rustc-floor-check`.
- dest `cargo clippy --workspace --all-targets -- -D warnings`: 101 on
  floor-check unused imports. Same command with
  `--exclude surmount-rustc-floor-check`: 0.
- dest clippy on the three extra crates
  (`surmount-glibc-gen-as-const`, `surmount-systemd-builtin-units`,
  `surmount-systemd-dlopen-runpath`): 0.

### dest-eval-contracts (this-turn dest sample)

Occupancy at sample time: `COUNT_EXCL_DAEMON=0`. Command:

```
nix --option builders '' --option max-jobs 0 --option cores 0 build .#checks.x86_64-linux.dest-eval-contracts
```

Quoted dest result:

```
error: Path 'tests/rustc-floor-identity-1.101.0.nix' in the repository "/home/nixbuilder/surmount-server-dest-parallel" is not tracked by Git.
DEST_EVAL_EXIT:1
```

This L3 did not `git add` on dest or on horizon.

### Host CPU arches (keep)

mail-vps stays `x86-64-v3` (`hosts/mail-vps/configuration.nix`:
"Measured guest CPU is x86-64-v3 (no avx512)"). dest stays `x86-64-v4`
(`hosts/surmount-2/configuration.nix` `mailHostCpu.arch = "x86-64-v4"`).
dest still advertises `gccarch-x86-64-v3` so it can build mail-vps
(`nix/surmount-2-nixos-modules.nix`). Do not fold dest into v3. Do not
raise mail-vps to v4.

### Runtime closures (keep)

Keep zero Python and bash in runtime closures. That is standing
keep, not a new closure walk this turn.

### Leftover compilers (do not implement)

These stay leftovers. dest PATH rustc 1.100.1 and dest store rust-stable
1.101.0 did not product-enable them. dest has no rustup nightly.

1. nightly-only `#[optimize]` (do not add these attributes)
2. `rustc_codegen_cranelift`
3. BOLT
4. PGO
5. MLGO
6. `checksum-freshness` (dest `cargo rustc -Z help` lists
   `-Z checksum-freshness` on PATH cargo 1.100.1 and store cargo 1.101.0;
   still leftover, not product)
7. `-Z randomize-layout` (dest `rustc -Z help` is nightly-only; grep
   printed nothing)
8. `rustc_codegen_gcc`
9. `llvm-bolt`
10. `cargo-pgo`
11. `llvm-profdata`
12. `enable-mlgo` (dest `rustc -C llvm-args=--help-hidden | grep enable-mlgo`
    printed nothing on PATH rustc 1.100.1)
13. `embed-bitcode` (dest `rustc -C help` lists
    `-C embed-bitcode=val -- emit bitcode in rlibs (default: yes)` on
    PATH 1.100.1 and store 1.101.0; leftover, not a product policy change)
14. `-C llvm-args` (dest LLVM accepts llvm-args; do not product-wire
    MLGO or BOLT through them)
15. `-Z unstable-options` (dest stable rustc rejects `-Z`; dest has no
    nightly)

dest `rustc --print cfg -Cllvm-args=-regalloc-advisor` (PATH 1.100.1 and
store 1.101.0):

```
rustc -Cllvm-args="..." with: Unknown command line argument '-regalloc-advisor'.  Try: 'rustc -Cllvm-args="..." with --help'
rustc -Cllvm-args="..." with: Did you mean '--regalloc-enable-advisor'?
```

dest LLVM help-hidden names `--regalloc-enable-advisor` and
`--mlregalloc-max-eviction-count`. Those are leftover MLGO-adjacent
flags. Do not turn them on.

---

## 8. Related

- [principles.md](principles.md) - hermeticity, system libs, security
- [operator-direction.md](operator-direction.md) - dated direction including fork
- [fix-and-fixos.md](fix-and-fixos.md) - ownership ladder
- [architecture-review.md](architecture-review.md) - measured pins
- `nix/packages/stalwart-mail.nix` - live package
- `tests/yanked-crate-dest-gate.nix` - dest yanked dest-eval gate
- root `Cargo.toml` - workspace `rust-version` and `trim-paths = "object"` freeze
