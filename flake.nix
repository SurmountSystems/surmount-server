# Surmount Server  -  main flake entry.
# Outputs: nixosConfigurations, packages, apps, checks, devShells, nixosModules.
#
# Hermetic: evaluation and builds use locked inputs (flake.lock). Secrets
# decrypt only on the target host via sops-nix; never at eval time from
# the public tree.
#
# Host CI-style loop: just check  (fmt --check, clippy -D warnings, cargo test)
# Full flake CI aggregate: just ci  (alias check-ci; or: nix build .#checks.<system>.ci)
# GHA: .github/workflows/ci.yml job display name is `just ci` (required-check footgun)
# End-to-end: nix run .#e2e (local) / nix run .#e2e-host (env-gated; never in ci)
# Operator bins: nix run .#<app> -- args (just aliases only nix-run).
# Speedtest: nix run .#speedtest (Ookla CLI; --accept-license --accept-gdpr).
# Module: surmount.speedtest.enable ; timer: surmount.speedtest.periodic.enable
# (default off, interval 6h, JSON to the journal, optional logFile).
# Heavy: mail-vm-test, mail-vps-eval, stalwart-mail package are optional.

{
  description = "Surmount mail + web NixOS foundation (Stalwart, HTTPS edge, management UI)";

  # Host channel: release-26.11. Deploy: just deploy-host /
  # nix run .#surmount-deploy-host (public rsync + private host-local +
  # path: flake rebuild). See docs/deploy-host-local.md. Host-local under
  # ./host-local is auto-imported when present (path flake / remote rsync
  # without .git); never committed.

  # Do not set nixConfig extra-substituters here. cache.nixos.org is already
  # the default cache. Guest nixos-rebuild is not a trusted flake-config
  # context, so extra-substituters / extra-trusted-public-keys only printed
  # "ignoring untrusted flake configuration" on the switch (2026-09-20).

  inputs = {
    # Prefer stable for a mail host. Bump deliberately after reading release notes.
    # Host channel: release-26.11 (operator direction 2026-11-25).
    # Stalwart engine is NOT taken from this channel. See
    # nix/packages/stalwart-mail.nix and modules/stalwart-service.nix.
    # Arti engine is NOT taken from this channel. See
    # nix/packages/arti-onion-service.nix (Surmount-owned 2.9.0 source build;
    # cargoHash is set to sha256-hlB0N4mU5xeIcYjAuScgXMlQ283sr7nLUvmgWBM8Ji0=).
    # Builder-login Lean is NOT pkgs.lean4 from this channel (4.29.1).
    # See nix/packages/lean4.nix (official release v4.35.0).
    nixpkgs.url = "github:NixOS/nixpkgs/release-26.11";

    # rustc/cargo for crane packages, Arti, Stalwart, wasm-bindgen, and
    # the mail-host rustc overlay. Not the mail-host channel
    # release-26.11. Not nixos-unstable.
    # Proven: nix eval --raw --option builders ''
    # github:NixOS/nixpkgs/90fcc98f209dfeaaa598e945beb07f767fb5a383#rustc.version
    # prints 1.100.1. 1_100.nix there sets rustcVersion = "1.100.1" and
    # bootstrapVersion = "1.100.1".
    # Live eval of f0a05442b535f5273e2b2252700f7f776a0bccd7 prints 1.99.1.
    # Do not float this input onto that rev. just update-flakes leaves
    # this commit pin (see crates/surmount-deploy-host leave_commit_pin).
    # Prior lock 981724d1e07192596b94a2dcd4bd3c30139cc508 was rustc 1.100.0.
    # Do not add a second nixpkgs input. The mail-host channel is
    # release-26.11. Crane has no nixpkgs input: nix/crane-rust.nix
    # overlays the host pkgs with this rustc so crane-utils does not
    # take release-26.11 rustc 1.99.1. overrideToolchain supplies the
    # joined toolchain for crate builds.
    nixpkgs-rust.url = "github:NixOS/nixpkgs/90fcc98f209dfeaaa598e945beb07f767fb5a383";

    # Pin input URLs to flake.lock revs for reproducible originals; bump via
    # intentional `nix flake update` (or lock edit), not floating HEAD.
    # Crane release v0.24.0 is 692f7e9 (2026-08-21), older than master.
    # Master tip 5b11710bb76ad7a97764dc630775a89d34d8c019, read 2026-11-30
    # (commit date 2026-11-18). Subject: feat: populate meta.description
    # from Cargo.toml (#1091). Still HEAD of ipetkov/crane master. Not a
    # broken HEAD. Prior pin bd63bf1d0a0f6dcacd7549c714a671ee63b0db6a.
    crane.url = "github:ipetkov/crane/5b11710bb76ad7a97764dc630775a89d34d8c019";
    # crane follows its own nixpkgs; we pass pkgs from our nixpkgs in outputs.

    # sops-nix has no versioned GitHub release. Tip
    # c60841d57ffe90c58b845298e873b63cca15afdd, read 2026-12-10 (commit
    # date 2026-12-05). Subject: Document post-quantum cryptography
    # support in Age. Since the prior pin, the NixOS module moved into
    # modules/sops/common.nix plus a NixOS backend, and a Finix module
    # was added. Prior pin d5abe5e53200ad48254e8e6bd95e6cef94e66577.
    sops-nix = {
      url = "github:Mic92/sops-nix/c60841d57ffe90c58b845298e873b63cca15afdd";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # Rust nixfmt (Mic92/nixfmt-rs), not Haskell pkgs.nixfmt.
    # Default-branch HEAD c97319fbcf7201b12ee84a7380bc4d5aa03635ca,
    # read 2026-12-10 (commit date 2026-12-09). Do not float main.
    # Prior pin 9c1823105263445e0e9efbf3ae6492a114ec4733. Their published byte match is Haskell nixfmt 1.2.0,
    # not this channel's pkgs.nixfmt 1.5.0. Do not set
    # inputs.nixpkgs.follows: their flake pins its own nixpkgs, so this
    # repo's gcc.arch overlay cannot reach the formatter build.
    nixfmt-rs.url = "github:Mic92/nixfmt-rs/c97319fbcf7201b12ee84a7380bc4d5aa03635ca";

    # Public static site for apex/www. Fetch the git tree (HTML/CSS/JS).
    # Operator bumps: just publish (nix flake update surmount-site).
    surmount-site = {
      url = "github:SurmountSystems/site";
      flake = false;
    };

    # RustSec advisory-db for hermetic cargo-audit (offline in checks.ci).
    # Bump: nix flake update advisory-db
    advisory-db = {
      url = "github:rustsec/advisory-db";
      flake = false;
    };

    # Splora (Esplora-compatible indexer). Operator bumps with nix flake update splora.
    # NixOS module is nixosModules.splora. REST is one indexer instance plus
    # JSON-RPC and a cookie; a local bitcoind datadir is not required.
    # Status observes this rev via nix/splora-pin-status.nix (do not float).
    # Operator 2026-12-07 surmount-styles tip 3081120.
    splora.url = "github:SurmountSystems/splora/308112069a95a23c7130a2e74ee667616643be06";

    # deploy-rs master tip 34e1c5895f8bfd00e2dfb12548c0041407dce717
    # (2026-12-04), merge of #415 (remove the canary when activation
    # confirmation fails) after #412 (roll back before signalling
    # cancellation). Only src/bin/activate.rs changed since the prior
    # pin dcc5dde3edaccd5accc6d1e99f1cccd8718fffc3; src/cli.rs and
    # src/push.rs are unchanged. Do not set
    # inputs.nixpkgs.follows. This input keeps its own nixpkgs.
    # Do not import deploy-rs.lib.${system}.deployChecks (Python check-jsonschema).
    deploy-rs.url = "github:serokell/deploy-rs/34e1c5895f8bfd00e2dfb12548c0041407dce717";

    # Determinate Nix 3.24.5. Tag v3.24.5 is commit
    # 90aa86e46c7837286517eb40248b9dd0f8803459 (read 2026-12-10).
    # .version-determinate in that commit is 3.24.5. Bundled Nix
    # .version is 2.35.6, older than upstream Nix 2.36.0, so the
    # mail-host upstream Nix tarball stays. Prior pin
    # fac60014a05a074d3f798a1bafdae97430cc5aa1. Parallel evaluation has been available since 3.11.1.
    # https://docs.determinate.systems/determinate-nix/parallel-eval
    # (accessed: 2026-11-25). Do not float this input. Do not follow
    # nixpkgs: that flake pins its own nixpkgs. This pin does not build
    # packages from the input into the mail-host closure.
    determinate-nix.url = "github:DeterminateSystems/nix-src/90aa86e46c7837286517eb40248b9dd0f8803459";
  };

  outputs =
    {
      self,
      nixpkgs,
      nixpkgs-rust,
      crane,
      sops-nix,
      nixfmt-rs,
      surmount-site,
      advisory-db,
      splora,
      deploy-rs,
      determinate-nix,
      ...
    }:
    let
      inherit (nixpkgs) lib;
      # Overlay attrs are also named splora / splora-liquid; keep the flake input.
      sploraInput = splora;
      # Metadata only. Do not evaluate determinate-nix.packages.
      determinateNixRev = determinate-nix.rev;

      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];

      forAllSystems = f: nixpkgs.lib.genAttrs systems f;

      mkPkgsBare =
        system:
        import nixpkgs {
          inherit system;
        };

      # Patched deploy-rs: reactivate last generation runs deploy-rs-activate
      # if present, else $PROFILE/bin/switch-to-configuration switch. Overlay
      # plus overrideAttrs so packages.deploy-rs and lib.activate.nixos share
      # that activate binary.
      mkPatchedDeployRs =
        system:
        let
          pkgs = import nixpkgs {
            inherit system;
            overlays = [
              deploy-rs.overlays.default
              (final: prev: {
                deploy-rs = prev.deploy-rs // {
                  deploy-rs = prev.deploy-rs.deploy-rs.overrideAttrs (old: {
                    patches = (old.patches or [ ]) ++ [
                      ./nix/patches/deploy-rs-reactivate-fallback.patch
                    ];
                  });
                };
              })
            ];
          };
        in
        {
          inherit (pkgs.deploy-rs) lib;
          packages = {
            inherit (pkgs.deploy-rs) deploy-rs;
            default = pkgs.deploy-rs.deploy-rs;
          };
        };

      patchedBySystem = forAllSystems mkPatchedDeployRs;
      patched = {
        lib = forAllSystems (system: patchedBySystem.${system}.lib);
        packages = forAllSystems (system: patchedBySystem.${system}.packages);
      };

      # nixpkgs-rust: rustc/cargo for Arti MSRV + matching arti for cargoDeps.
      mkPkgsRust =
        system:
        import nixpkgs-rust {
          inherit system;
        };

      # nix/overlays.nix exports .pins and .tzdata. Not a second overlay
      # home. surmountOverlay remains the Surmount package set.
      # .pins is the upstream Nix 2.36.0 binary tarball (not nix-cli,
      # not nix-everything).
      # .tzdata sets tzdata 2026e doCheck = false (now.ck). The mail-host
      # nixosSystem below imports .tzdata. mkPkgs does not, so
      # checks.x86_64-linux.ci does not rebuild CPython for that skip.
      # .noHaskell replaces nixos-firewall-tool with writeShellScriptBin.
      # It does not call prev.nixos-firewall-tool. It throws if the mail
      # host references ghc, haskellPackages, haskell.compiler, hadrian,
      # ShellCheck, python, python3, or pythonPackages. The firewall-tool
      # check was the remaining Haskell edge. mkPkgs does not import it.
      # glibc244Overlay and surmountPins are mail-host only
      # (nix/mail-host-overlays.nix). mkPkgs does not apply them.
      # pins overrides llvmPackages_21; that rebuilds rustc and LLVM
      # so cache.nixos.org 404s. checks.x86_64-linux.cargo-audit
      # keeps channel rustc and LLVM and can hit cache.nixos.org.
      surmountOverlayParts = import ./nix/overlays.nix;
      surmountPins = surmountOverlayParts.pins;
      surmountTzdata = surmountOverlayParts.tzdata;
      surmountNoHaskell = surmountOverlayParts.noHaskell;
      # Mail-vps only, after noHaskell. Top-level python and python3 still
      # throw. Locale data is still produced by localedef. This does not
      # assign final.python3.
      glibcHeaderGenOverlay = import ./nix/glibc-header-gen-overlay.nix;
      # After the header overlay. Replaces pkgs.glibc with the released
      # 2.44 already packaged by Splora's locked nixpkgs. The mail-host
      # channel is release-26.11. Splora's own rev is not moved.
      # Mail-host package set only. mkPkgs does not apply this overlay.
      glibc244Overlay = import ./nix/glibc-2.44-overlay.nix sploraInput.inputs.nixpkgs;

      # rustPlatform whose rustc meets Arti MSRV; C deps still come from host pkgs.
      mkArtiRustPlatform =
        system:
        let
          pkgsRust = mkPkgsRust system;
        in
        (mkPkgsBare system).makeRustPlatform {
          inherit (pkgsRust) rustc cargo;
        };

      surmountOverlay = system: final: prev: {
        surmount-management-ui = self.packages.${system}.management-ui;
        stalwart-mail = self.packages.${system}.stalwart-mail;
        stalwart = self.packages.${system}.stalwart-mail;
        stalwart-cli = self.packages.${system}.stalwart-cli;
        vandelay = self.packages.${system}.vandelay;
        # Namecheap DNS-01 hook **code** (not secrets). management-ui may default
        # acme.dnsHookPath to this store path when external-hook is enabled.
        acme-dns-hook-namecheap = self.packages.${system}.acme-dns-hook-namecheap;
        # Distinct from stock prev.arti (client-default). Module prefers this
        # when surmount.artiHiddenService.package is null.
        artiOnionService = self.packages.${system}.arti-onion-service;
        # Public apex/www static site (SurmountSystems/site flake input).
        surmount-public-site = self.packages.${system}.surmount-public-site;
        # Ops bins (one callPackage file each; not a mega ops.nix).
        surmount-private-data = self.packages.${system}.surmount-private-data;
        surmount-host-logs = self.packages.${system}.surmount-host-logs;
        surmount-shc = self.packages.${system}.surmount-shc;
        surmount-niced-builder = self.packages.${system}.surmount-niced-builder;
        surmount-scram = self.packages.${system}.surmount-scram;
        surmount-leftover-homes = self.packages.${system}.surmount-leftover-homes;
        surmount-host-probe = self.packages.${system}.surmount-host-probe;
        surmount-static-sites = self.packages.${system}.surmount-static-sites;
        surmount-diskstation = self.packages.${system}.surmount-diskstation;
        surmount-deploy-host = self.packages.${system}.surmount-deploy-host;
        surmount-dns-zone = self.packages.${system}.surmount-dns-zone;
        surmount-domain-audit = self.packages.${system}.surmount-domain-audit;
        surmount-host-cutover = self.packages.${system}.surmount-host-cutover;
        surmount-acme-namecheap = self.packages.${system}.surmount-acme-namecheap;
        surmount-stalwart-ops = self.packages.${system}.surmount-stalwart-ops;
        surmount-mail-import = self.packages.${system}.surmount-mail-import;
        surmount-secrets-install = self.packages.${system}.surmount-secrets-install;
        surmount-secrets-prompt = self.packages.${system}.surmount-secrets-prompt;
        surmount-rekey = self.packages.${system}.surmount-rekey;
        # Official Lean 4.35.0 linux x86_64. Not channel pkgs.lean4.
        surmount-lean4 = self.packages.${system}.surmount-lean4;
        # Flake-input packages. Upstream crane src omits .cargo/config.toml
        # (laptop cargo still uses Menhera). Do not wrap src again here.
        splora = self.packages.${system}.splora;
        splora-liquid = self.packages.${system}.splora-liquid;
        # Wrapped Ookla CLI. Unfree allowlist is only ookla-speedtest.
        speedtest = self.packages.${system}.speedtest;
      };

      mkPkgs =
        system:
        import nixpkgs {
          inherit system;
          overlays = [
            (surmountOverlay system)
          ];
        };

      # Shared crane args for management-ui checks (test/clippy/fmt).
      # Toolchain from nix/rust-toolchain.nix (nixpkgs-rust rustc 1.100.1).
      # crane-utils uses rustPlatform from mkLib pkgs, not overrideToolchain.
      mkManagementUiCrane =
        system:
        let
          pkgs = mkPkgsBare system;
          pkgsRust = mkPkgsRust system;
          pkgsCrane = import ./nix/crane-rust.nix { inherit pkgs pkgsRust; };
          rustToolchain = import ./nix/rust-toolchain.nix { pkgs = pkgsRust; };
          craneLib = (crane.mkLib pkgsCrane).overrideToolchain rustToolchain;
          src = lib.cleanSourceWith {
            src = craneLib.path ./.;
            filter =
              path: type:
              (craneLib.filterCargoSources path type)
              || (builtins.match ".*\\.(html|css|js|svg|png|toml|json|txt|md|sh|nix)$" path != null)
              || (builtins.match ".*authorized_keys$" path != null)
              # Extra-Host NIP-05 fixture: testdata/.../.well-known/nostr.json.
              # filterCargoSources drops dotdirs.
              || (type == "directory" && baseNameOf path == ".well-known");
          };
          # host-probe and deploy-host tests include_str the repo justfile.
          # The shared src filter drops it. This copy is only for those
          # crates' test and clippy checks (crateTestsReadJustfile).
          srcWithJustfile = lib.cleanSourceWith {
            src = craneLib.path ./.;
            filter =
              path: type:
              (craneLib.filterCargoSources path type)
              || (builtins.match ".*\\.(html|css|js|svg|png|toml|json|txt|md|sh|nix)$" path != null)
              || (builtins.match ".*authorized_keys$" path != null)
              || (type == "directory" && baseNameOf path == ".well-known")
              || (type == "regular" && baseNameOf path == "justfile");
          };
          commonArgs = {
            inherit src;
            pname = "surmount-management-ui";
            version = "0.1.0";
            strictDeps = true;
            nativeBuildInputs = [ pkgs.pkg-config ];
            buildInputs = [ ];
            cargoExtraArgs = "-p surmount-management-ui";
          };
          cargoArtifacts = craneLib.buildDepsOnly commonArgs;
        in
        {
          inherit
            pkgs
            craneLib
            src
            srcWithJustfile
            commonArgs
            cargoArtifacts
            ;
        };

      # Private host-local overlay at flake root ./host-local (gitignored).
      # Public git eval: path missing => empty list (same as today).
      # After deploy-host rsync (no .git + host-local at REMOTE/host-local/),
      # path: flake rebuild sees the dir and applies modules. Known names only
      # (no wildcard *.nix) so stray files cannot surprise switch.
      # Layout: docs/deploy-host-local.md
      hostLocalModules =
        let
          hl = ./host-local;
        in
        if !(builtins.pathExists hl) then
          [ ]
        else if builtins.pathExists (hl + "/default.nix") then
          # Operator-owned entry module (may import hardware, net, keys).
          [ hl ]
        else if builtins.pathExists (hl + "/host-local.nix") then
          # First-deploy style single overlay (imports hardware itself when needed).
          # Holds real hostname / addressing / SSH keys. Never commit this file.
          [ (hl + "/host-local.nix") ]
        else
          (lib.optional (builtins.pathExists (hl + "/hardware-configuration.nix")) (
            hl + "/hardware-configuration.nix"
          ))
          ++ (lib.optional (builtins.pathExists (hl + "/hostname.nix")) (hl + "/hostname.nix"))
          ++ (lib.optional (builtins.pathExists (hl + "/networking.nix")) (hl + "/networking.nix"))
          # Private ACME fragment from host profile render
          # (surmount-render-host-profile-acme -> host-local-acme.nix).
          ++ (lib.optional (builtins.pathExists (hl + "/host-local-acme.nix")) (hl + "/host-local-acme.nix"))
          ++ (
            if builtins.pathExists (hl + "/authorized_keys") then
              [
                (
                  { lib, ... }:
                  let
                    authKeys = hl + "/authorized_keys";
                  in
                  {
                    # B0: wire host-local key file into evaluated SSH config
                    # (driver file check alone is not enough without this).
                    users.users.root.openssh.authorizedKeys.keyFiles = lib.mkAfter [ authKeys ];
                    # Sample host defines surmount; merges when present.
                    users.users.surmount.openssh.authorizedKeys.keyFiles = lib.mkAfter [ authKeys ];
                  }
                )
              ]
            else
              [ ]
          );
    in
    {
      # Locked Determinate Nix revision. Not a package build.
      inherit determinateNixRev;

      nixosModules = {
        default = {
          imports = [
            ./modules
            sops-nix.nixosModules.sops
            sploraInput.nixosModules.splora
          ];
        };
        surmount = self.nixosModules.default;
      };

      # Primary sample host: mail-vps (release-26.11). Generic public path only;
      # real hostname / hardware / SSH keys via ./host-local when present.
      # surmount-mail is a historical product alias (same config).
      # Do not enable public https / Arti / Vaultwarden here without host material.
      nixosConfigurations = {
        mail-vps = nixpkgs.lib.nixosSystem {
          system = "x86_64-linux";
          specialArgs = { inherit self; };
          modules = [
            sops-nix.nixosModules.sops
            ./modules
            sploraInput.nixosModules.splora
            ./hosts/mail-vps/configuration.nix
            (
              { ... }:
              {
                nixpkgs.overlays = import ./nix/mail-host-overlays.nix {
                  inherit
                    surmountPins
                    surmountTzdata
                    surmountOverlay
                    surmountNoHaskell
                    glibcHeaderGenOverlay
                    glibc244Overlay
                    ;
                  system = "x86_64-linux";
                };
              }
            )
          ]
          ++ hostLocalModules;
        };

        surmount-mail = self.nixosConfigurations.mail-vps;
      };

      # Node schema for deploy-rs. Vendor-only apps.deploy-rs-switch is
      # nix/deploy-app.nix. Horizon apps.deploy and apps.deploy-dry-run are
      # vendor SSH drivers (nix/deploy-dry-run-horizon.nix).
      deploy = import ./nix/deploy-node.nix {
        inherit self;
        deploy-rs = patched;
      };

      packages = forAllSystems (
        system:
        let
          pkgs = mkPkgsBare system;
          pkgsRust = mkPkgsRust system;
          pkgsCrane = import ./nix/crane-rust.nix { inherit pkgs pkgsRust; };
          rustToolchain = import ./nix/rust-toolchain.nix { pkgs = pkgsRust; };
          craneLib = (crane.mkLib pkgsCrane).overrideToolchain rustToolchain;
          e2ePkgs = pkgs.callPackage ./nix/packages/surmount-e2e.nix {
            inherit craneLib pkgsRust;
          };
          # Not a rec set. Sibling attrs cannot see sploraToolchain.
          sploraToolchain = import ./nix/splora-toolchain.nix {
            inherit
              lib
              sploraInput
              pkgsRust
              system
              ;
          };
          # Inner nix for surmount-deploy-host. Calls the already-working
          # 2.36.0 tarball pin. mkPkgs does not apply glibc244Overlay
          # or surmountPins. This import does not apply them either.
          deployHostNix = import ./nix/packages/deploy-host-nix.nix {
            inherit nixpkgs system;
          };
        in
        {
          management-ui = pkgs.callPackage ./nix/packages/management-ui.nix {
            inherit craneLib pkgsRust;
          };
          # Release binary 0.16.26. Not a cargo source build. The live
          # store under /var/lib/stalwart-mail is pre-1.0. Stalwart 1.x
          # refuses that store. Do not pass rustPlatform here.
          stalwart-mail = pkgs.callPackage ./nix/packages/stalwart-mail.nix { };
          stalwart = self.packages.${system}.stalwart-mail;
          stalwart-cli = pkgs.callPackage ./nix/packages/stalwart-cli.nix { };
          vandelay = pkgs.callPackage ./nix/packages/vandelay.nix { };
          stalwart-webui = pkgs.callPackage ./nix/packages/stalwart-webui.nix { };
          stalwart-spam-filter = pkgs.callPackage ./nix/packages/stalwart-spam-filter.nix { };
          # DNS-01 Namecheap helper **code** only (credentials stay Domain A /run).
          acme-dns-hook-namecheap = pkgs.callPackage ./nix/packages/acme-dns-hook-namecheap.nix {
            inherit craneLib pkgsRust;
          };
          # Apex/www static files from locked github:SurmountSystems/site.
          surmount-public-site = pkgs.callPackage ./nix/packages/surmount-public-site.nix {
            src = surmount-site;
          };
          # Surmount-owned Arti 2.9.0 + onion-service-service (HS publish).
          # Not a drop-in for pkgs.arti; heavy cargo build, not in checks.ci.
          # rustPlatform from nixpkgs-rust (MSRV 1.92). The Arti 2.9.0
          # cargoHash is set to
          # sha256-hlB0N4mU5xeIcYjAuScgXMlQ283sr7nLUvmgWBM8Ji0=.
          # Do not use artiUnstable.cargoDeps (that tree is 2.7.0).
          # C deps from host pkgs.
          arti-onion-service = pkgs.callPackage ./nix/packages/arti-onion-service.nix {
            rustPlatform = mkArtiRustPlatform system;
            artiUnstable = (mkPkgsRust system).arti;
          };
          # End-to-end runners (Rust). Host app is never a flake check.
          e2e = e2ePkgs.e2e;
          e2e-host = e2ePkgs.e2e-host;
          # Operator tools (Rust + crane). One file each under nix/packages/.
          # just aliases only nix-run. Crate src missing => package evals,
          # build fails closed.
          surmount-private-data = pkgs.callPackage ./nix/packages/surmount-private-data.nix {
            inherit craneLib pkgsRust;
          };
          surmount-host-logs = pkgs.callPackage ./nix/packages/surmount-host-logs.nix {
            inherit craneLib pkgsRust;
          };
          surmount-shc = pkgs.callPackage ./nix/packages/surmount-shc.nix {
            inherit craneLib pkgsRust;
          };
          surmount-niced-builder = pkgs.callPackage ./nix/packages/surmount-niced-builder.nix {
            inherit craneLib pkgsRust;
          };
          surmount-scram = pkgs.callPackage ./nix/packages/surmount-scram.nix {
            inherit craneLib pkgsRust;
          };
          surmount-leftover-homes = pkgs.callPackage ./nix/packages/surmount-leftover-homes.nix {
            inherit craneLib pkgsRust;
          };
          surmount-host-probe = pkgs.callPackage ./nix/packages/surmount-host-probe.nix {
            inherit craneLib pkgsRust;
          };
          surmount-static-sites = pkgs.callPackage ./nix/packages/surmount-static-sites.nix {
            inherit craneLib pkgsRust;
          };
          surmount-diskstation = pkgs.callPackage ./nix/packages/surmount-diskstation.nix {
            inherit craneLib pkgsRust;
          };
          deploy-host-nix = deployHostNix;
          surmount-deploy-host = pkgs.callPackage ./nix/packages/surmount-deploy-host.nix {
            inherit craneLib pkgsRust;
            inherit deployHostNix;
          };
          surmount-dns-zone = pkgs.callPackage ./nix/packages/surmount-dns-zone.nix {
            inherit craneLib pkgsRust;
          };
          surmount-domain-audit = pkgs.callPackage ./nix/packages/surmount-domain-audit.nix {
            inherit craneLib pkgsRust;
          };
          surmount-host-cutover = pkgs.callPackage ./nix/packages/surmount-host-cutover.nix {
            inherit craneLib pkgsRust;
          };
          surmount-acme-namecheap = pkgs.callPackage ./nix/packages/surmount-acme-namecheap.nix {
            inherit craneLib pkgsRust;
          };
          surmount-stalwart-ops = pkgs.callPackage ./nix/packages/surmount-stalwart-ops.nix {
            inherit craneLib pkgsRust;
          };
          surmount-mail-import = pkgs.callPackage ./nix/packages/surmount-mail-import.nix {
            inherit craneLib pkgsRust;
          };
          surmount-secrets-install = pkgs.callPackage ./nix/packages/surmount-secrets-install.nix {
            inherit craneLib pkgsRust;
          };
          surmount-secrets-prompt = pkgs.callPackage ./nix/packages/surmount-secrets-prompt.nix {
            inherit craneLib pkgsRust;
          };
          surmount-rekey = pkgs.callPackage ./nix/packages/surmount-rekey.nix {
            inherit craneLib pkgsRust;
          };
          # Flake-input splora packages. Upstream crane omits
          # .cargo/config.toml from src and builds --offline --locked.
          # Not in checks.ci: the real package is a rocksdb crane build.
          # nix/splora-toolchain.nix re-calls that flake and points its
          # crane toolchain at nix/rust-toolchain.nix (nixpkgs-rust
          # rustc and cargo). sploraToolchain is bound in the let above.
          # This attrset is not rec.
          splora = sploraToolchain.splora;
          splora-liquid = sploraToolchain.splora-liquid;
          # Trunk client from frontend/web. cargoHash is the fetchCargoVendor
          # vendor-staging hash in nix/packages/splora-web.nix. This Nix src
          # omits the laptop Menhera config. The build phase is offline.
          # rustPlatform is nixpkgs-rust rustc 1.100.1 (mkArtiRustPlatform).
          # Do not leave callPackage to inject mail-host rustPlatform
          # (nixos-26.05 rustc 1.95.0) into wasm-bindgen or the web vendor.
          # Separate nixpkgs (nix/splora-web-nixpkgs.nix), not every
          # mail-host overlay. Splora rev 3081120 does not put Sass on
          # the release web. nix/packages/splora-web.nix drops the
          # dart-sass that crane buildTrunkPackage appends. This import
          # does not rewrite buf and does not overlay libcap.
          # mail-vps.pkgs.libcap still uses nix/libcap-without-go-overlay.nix.
          splora-web =
            let
              pkgsSploraWeb = import ./nix/splora-web-nixpkgs.nix {
                inherit nixpkgs system;
              };
              craneLibSploraWeb = (crane.mkLib pkgsSploraWeb).overrideToolchain rustToolchain;
            in
            pkgsSploraWeb.callPackage ./nix/packages/splora-web.nix {
              craneLib = craneLibSploraWeb;
              inherit sploraInput;
              rustPlatform = mkArtiRustPlatform system;
            };
          # Rust nixfmt-rs (Mic92). Not Haskell pkgs.nixfmt and not
          # nixfmt-rfc-style (that alias is the channel Haskell package).
          # Upstream attribute is packages.${system}.default. Binary name
          # is nixfmt. Author claims byte-identical output with Haskell
          # nixfmt 1.2.0, not with nixos-26.05 pkgs.nixfmt 1.5.0.
          # Pin 346cbaf52347495cc97ac316ef4e37108bab5dd8, read 2026-11-05.
          # Use: nix run .#nixfmt -- file.nix   or   nix shell .#nixfmt -c nixfmt ...
          nixfmt = nixfmt-rs.packages.${system}.default;
          # Flake-pinned just for GHA (`nix shell .#just -c just ci`) and local
          # bootstrap without a host just install.
          just = pkgs.just;
          # Mutinynet-only bitcoind. Does not replace pkgs.bitcoind.
          # testnet3 and testnet4 stay on the stock 32.1 package.
          bitcoind-mutinynet = pkgs.callPackage ./nix/packages/bitcoind-mutinynet.nix { };
          # Official Lean v4.35.0 linux x86_64 release. Not pkgs.lean4.
          surmount-lean4 = pkgs.callPackage ./nix/packages/lean4.nix { };
          # Ookla Speedtest CLI with --accept-license --accept-gdpr.
          # Unfree predicate is only ookla-speedtest. nix run .#speedtest
          speedtest =
            let
              pkgsOokla = import nixpkgs {
                inherit system;
                config.allowUnfreePredicate =
                  pkg:
                  builtins.elem (lib.getName pkg) [
                    "ookla-speedtest"
                    "speedtest"
                  ];
              };
            in
            pkgsOokla.callPackage ./nix/packages/speedtest.nix { };
          # tokei from the host nixpkgs channel. Replaces boyter/scc.
          tokei = pkgs.tokei;
          # Same patched CLI as activate-rs inside the profile.
          deploy-rs = patched.packages.${system}.deploy-rs;
          default = self.packages.${system}.management-ui;
        }
      );

      apps = forAllSystems (
        system:
        {
          e2e = {
            type = "app";
            program = "${self.packages.${system}.e2e}/bin/surmount-e2e";
          };
          e2e-host = {
            type = "app";
            program = "${self.packages.${system}.e2e-host}/bin/surmount-e2e-host";
          };
          surmount-private-data = {
            type = "app";
            program = "${self.packages.${system}.surmount-private-data}/bin/surmount-private-data";
          };
          surmount-host-logs = {
            type = "app";
            program = "${self.packages.${system}.surmount-host-logs}/bin/surmount-host-logs";
          };
          surmount-shc = {
            type = "app";
            program = "${self.packages.${system}.surmount-shc}/bin/surmount-shc";
          };
          surmount-niced-builder = {
            type = "app";
            program = "${self.packages.${system}.surmount-niced-builder}/bin/surmount-niced-builder";
          };
          surmount-scram = {
            type = "app";
            program = "${self.packages.${system}.surmount-scram}/bin/surmount-scram";
          };
          surmount-leftover-homes = {
            type = "app";
            program = "${self.packages.${system}.surmount-leftover-homes}/bin/surmount-leftover-homes";
          };
          surmount-inxi-host = {
            type = "app";
            program = "${self.packages.${system}.surmount-host-probe}/bin/surmount-inxi-host";
          };
          surmount-btop-host = {
            type = "app";
            program = "${self.packages.${system}.surmount-host-probe}/bin/surmount-btop-host";
          };
          surmount-tls-hybrid = {
            type = "app";
            program = "${self.packages.${system}.surmount-host-probe}/bin/surmount-tls-hybrid";
          };
          surmount-et = {
            type = "app";
            program = "${self.packages.${system}.surmount-host-probe}/bin/surmount-et";
          };
          surmount-grok-oss = {
            type = "app";
            program = "${self.packages.${system}.surmount-host-probe}/bin/surmount-grok-oss";
          };
          surmount-deploy-static-sites = {
            type = "app";
            program = "${self.packages.${system}.surmount-static-sites}/bin/surmount-deploy-static-sites";
          };
          surmount-sync-static-sites = {
            type = "app";
            program = "${self.packages.${system}.surmount-static-sites}/bin/surmount-sync-static-sites";
          };
          surmount-diskstation-afp-mount = {
            type = "app";
            program = "${self.packages.${system}.surmount-diskstation}/bin/surmount-diskstation-afp-mount";
          };
          surmount-diskstation-discover = {
            type = "app";
            program = "${self.packages.${system}.surmount-diskstation}/bin/surmount-diskstation-discover";
          };
          surmount-copy-mailplus-uid = {
            type = "app";
            program = "${self.packages.${system}.surmount-diskstation}/bin/surmount-copy-mailplus-uid";
          };
          surmount-fix-public-dashboard = {
            type = "app";
            program = "${self.packages.${system}.surmount-diskstation}/bin/surmount-fix-public-dashboard";
          };
          surmount-deploy-host = {
            type = "app";
            program = "${self.packages.${system}.surmount-deploy-host}/bin/surmount-deploy-host";
          };
          surmount-dns-zone = {
            type = "app";
            program = "${self.packages.${system}.surmount-dns-zone}/bin/surmount-dns-zone";
          };
          surmount-domain-audit = {
            type = "app";
            program = "${self.packages.${system}.surmount-domain-audit}/bin/surmount-domain-audit";
          };
          surmount-host-cutover = {
            type = "app";
            program = "${self.packages.${system}.surmount-host-cutover}/bin/surmount-host-cutover";
          };
          acme-dns-hook-namecheap-bin = {
            type = "app";
            program = "${self.packages.${system}.surmount-acme-namecheap}/bin/acme-dns-hook-namecheap";
          };
          surmount-laptop-renew-cert = {
            type = "app";
            program = "${self.packages.${system}.surmount-acme-namecheap}/bin/surmount-laptop-renew-cert";
          };
          surmount-render-host-profile-acme = {
            type = "app";
            program = "${
              self.packages.${system}.surmount-acme-namecheap
            }/bin/surmount-render-host-profile-acme";
          };
          acme-dns-hook-namecheap-dispatch = {
            type = "app";
            program = "${self.packages.${system}.surmount-acme-namecheap}/bin/acme-dns-hook-namecheap-dispatch";
          };
          acme-dns-hook-lab = {
            type = "app";
            program = "${self.packages.${system}.surmount-acme-namecheap}/bin/acme-dns-hook-lab";
          };
          surmount-deploy-host-post-switch-smoke = {
            type = "app";
            program = "${
              self.packages.${system}.surmount-deploy-host
            }/bin/surmount-deploy-host-post-switch-smoke";
          };
          surmount-host-material-inventory = {
            type = "app";
            program = "${self.packages.${system}.surmount-host-cutover}/bin/surmount-host-material-inventory";
          };
          register-dkim = {
            type = "app";
            program = "${self.packages.${system}.surmount-stalwart-ops}/bin/register-dkim";
          };
          free-stalwart-public-443 = {
            type = "app";
            program = "${self.packages.${system}.surmount-stalwart-ops}/bin/free-stalwart-public-443";
          };
          point-stalwart-mail-tls = {
            type = "app";
            program = "${self.packages.${system}.surmount-stalwart-ops}/bin/point-stalwart-mail-tls";
          };
          add-stalwart-token = {
            type = "app";
            program = "${self.packages.${system}.surmount-stalwart-ops}/bin/add-stalwart-token";
          };
          bootstrap-stalwart-api-token = {
            type = "app";
            program = "${self.packages.${system}.surmount-stalwart-ops}/bin/bootstrap-stalwart-api-token";
          };
          stalwart-recovery-unlock = {
            type = "app";
            program = "${self.packages.${system}.surmount-stalwart-ops}/bin/stalwart-recovery-unlock";
          };
          surmount-mail-import-maildir = {
            type = "app";
            program = "${self.packages.${system}.surmount-mail-import}/bin/surmount-mail-import-maildir";
          };
          secrets-install-host = {
            type = "app";
            program = "${self.packages.${system}.surmount-secrets-install}/bin/secrets-install-host";
          };
          secrets-export-bw-to-staging = {
            type = "app";
            program = "${self.packages.${system}.surmount-secrets-install}/bin/secrets-export-bw-to-staging";
          };
          surmount-secrets-prompt = {
            type = "app";
            program = "${self.packages.${system}.surmount-secrets-prompt}/bin/surmount-secrets-prompt";
          };
          surmount-rekey = {
            type = "app";
            program = "${self.packages.${system}.surmount-rekey}/bin/surmount-rekey";
          };
          speedtest = {
            type = "app";
            program = "${self.packages.${system}.speedtest}/bin/speedtest";
          };
          tokei = {
            type = "app";
            program = "${self.packages.${system}.tokei}/bin/tokei";
          };
        }
        // import ./nix/just-recipe-apps.nix { inherit self system; }
        // {
          # Leftover vendor switcher app. just deploy must not call it.
          # Horizon nix run .#deploy must not interpolate this file
          # (unsigned vendor cargo).
          deploy-rs-switch = import ./nix/deploy-app.nix {
            inherit system deploy-rs;
            pkgs = mkPkgsBare system;
          };
          # just deploy step 2 (live-disk vs live-DB copy rehearsal) for a
          # target host. mkPkgsBare writeShellApplication; jq parses
          # nix path-info --json --json-format 2.
          deploy-copy-rehearsal = import ./nix/deploy-copy-rehearsal.nix {
            pkgs = mkPkgsBare system;
          };
          # Four-step horizon helper (mkPkgsBare writeTextFile). Does not
          # interpolate crane or unsigned vendor cargo. Step 4 realizes
          # deploy-rs on horizon from the flake input. just deploy is
          # the product path and is not nix run of this app. Agents must
          # not run real just deploy.
          deploy = import ./nix/deploy-dry-run-horizon.nix {
            pkgs = mkPkgsBare system;
            vendorDryRun = false;
          };
          deploy-dry-run =
            (import ./nix/deploy-dry-run-check.nix {
              inherit self system;
              app = import ./nix/deploy-dry-run-horizon.nix {
                pkgs = mkPkgsBare system;
                vendorDryRun = true;
              };
            }).deploy-dry-run;
        }
      );

      checks = forAllSystems (
        system:
        let
          pkgs = mkPkgs system;
          ui = mkManagementUiCrane system;
          inherit (ui)
            craneLib
            commonArgs
            cargoArtifacts
            src
            srcWithJustfile
            ;

          # reqwest 0.13 rustls builds a platform verifier inside Client::build,
          # including plain-HTTP callers. The sandbox has no CA bundle unless
          # SSL_CERT_FILE points at cacert. rustls-native-certs reads that file.
          sandboxCa = {
            SSL_CERT_FILE = "${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt";
          };

          management-ui-test = craneLib.cargoTest (
            commonArgs
            // sandboxCa
            // {
              inherit cargoArtifacts;
              cargoTestExtraArgs = "-p surmount-management-ui";
            }
          );

          management-ui-clippy = craneLib.cargoClippy (
            commonArgs
            // {
              inherit cargoArtifacts;
              cargoClippyExtraArgs = "--all-targets -- -D warnings";
            }
          );

          # Explicit pname/version: workspace root Cargo.toml has no [package]
          # name; crane would otherwise warn and use placeholder 0.0.1.
          management-ui-fmt = craneLib.cargoFmt {
            inherit src;
            pname = "surmount-management-ui";
            version = "0.1.0";
          };

          # Pure e2e helpers + host-gate contracts (no VPS; not host probes).
          e2e-pure-test = craneLib.cargoTest (
            commonArgs
            // sandboxCa
            // {
              inherit cargoArtifacts;
              pname = "surmount-e2e-pure";
              cargoExtraArgs = "-p surmount-e2e";
              cargoTestExtraArgs = "-p surmount-e2e --lib";
            }
          );

          # Clippy for e2e crate bins + lib (management-ui clippy is package-scoped).
          e2e-clippy = craneLib.cargoClippy (
            commonArgs
            // {
              inherit cargoArtifacts;
              pname = "surmount-e2e";
              cargoExtraArgs = "-p surmount-e2e";
              cargoClippyExtraArgs = "--all-targets -- -D warnings";
            }
          );

          # Ops crate src present (main or lib). Missing src stays out of
          # checks.ci and out of nix flake check so a half-landed crate does
          # not red the host quality bar.
          wave1CrateLanded =
            name:
            builtins.pathExists (./crates + "/${name}/src/main.rs")
            || builtins.pathExists (./crates + "/${name}/src/lib.rs");

          mkWave1Test =
            pname: extra:
            craneLib.cargoTest (
              commonArgs
              // sandboxCa
              // extra
              // {
                inherit cargoArtifacts;
                inherit pname;
                cargoExtraArgs = "-p ${pname}";
                cargoTestExtraArgs = "-p ${pname}";
              }
            );

          mkWave1Clippy =
            pname: extra:
            craneLib.cargoClippy (
              commonArgs
              // extra
              // {
                inherit cargoArtifacts;
                inherit pname;
                cargoExtraArgs = "-p ${pname}";
                cargoClippyExtraArgs = "--all-targets -- -D warnings";
              }
            );

          waveOps = [
            {
              crate = "surmount-private-data";
              extraNative = [ pkgs.git ];
            }
            {
              crate = "surmount-host-logs";
              extraNative = [ ];
            }
            {
              crate = "surmount-shc";
              extraNative = [ ];
            }
            {
              crate = "surmount-niced-builder";
              extraNative = [
                pkgs.util-linux
                pkgs.coreutils
              ];
            }
            {
              crate = "surmount-scram";
              extraNative = [ ];
            }
            {
              crate = "surmount-leftover-homes";
              extraNative = [ pkgs.git ];
            }
            {
              crate = "surmount-host-probe";
              extraNative = [ ];
            }
            {
              crate = "surmount-static-sites";
              extraNative = [ ];
            }
            {
              crate = "surmount-diskstation";
              extraNative = [ ];
            }
            {
              crate = "surmount-deploy-host";
              # update_flakes_uses_resolve_tool_for_nix and
              # vendor_same_host_local_exec need git and ssh on PATH.
              # Nothing is fetched and nothing is dialed in the sandbox.
              extraNative = [
                pkgs.git
                pkgs.openssh
              ];
            }
            {
              crate = "surmount-dns-zone";
              extraNative = [ ];
            }
            {
              crate = "surmount-domain-audit";
              extraNative = [ ];
            }
            {
              crate = "surmount-host-cutover";
              extraNative = [ ];
            }
            {
              crate = "surmount-acme-namecheap";
              extraNative = [ ];
            }
            {
              crate = "surmount-stalwart-ops";
              extraNative = [ ];
            }
            {
              crate = "surmount-mail-import";
              extraNative = [ ];
            }
            {
              crate = "surmount-secrets-install";
              extraNative = [ pkgs.coreutils ];
            }
            {
              crate = "surmount-secrets-prompt";
              extraNative = [ pkgs.bash ];
            }
            {
              crate = "surmount-rekey";
              extraNative = [ ];
            }
          ];

          # These crates' tests include_str the repo justfile.
          crateTestsReadJustfile =
            crate:
            builtins.elem crate [
              "surmount-host-probe"
              "surmount-deploy-host"
            ];

          wave1CheckAttrs = lib.foldl' (
            acc: spec:
            let
              landed = wave1CrateLanded spec.crate;
            in
            acc
            // lib.optionalAttrs landed {
              ${spec.crate} = self.packages.${system}.${spec.crate};
              "${spec.crate}-test" = mkWave1Test spec.crate (
                {
                  nativeBuildInputs = commonArgs.nativeBuildInputs ++ spec.extraNative;
                }
                // lib.optionalAttrs (crateTestsReadJustfile spec.crate) {
                  src = srcWithJustfile;
                }
                // lib.optionalAttrs (spec.crate == "surmount-private-data") {
                  # The shared src drops extensionless script/git-hooks/pre-commit.
                  src = self.packages.${system}.surmount-private-data.workspaceSrc;
                }
              );
              "${spec.crate}-clippy" = mkWave1Clippy spec.crate (
                lib.optionalAttrs (crateTestsReadJustfile spec.crate) {
                  src = srcWithJustfile;
                }
              );
            }
          ) { } waveOps;

          wave1CiExtras = lib.concatMap (
            spec:
            lib.optionals (wave1CrateLanded spec.crate) [
              self.packages.${system}.${spec.crate}
              wave1CheckAttrs."${spec.crate}-test"
              wave1CheckAttrs."${spec.crate}-clippy"
            ]
          ) waveOps;

          # Single full nixosSystem module eval (secrets + Arti + management-ui).
          # Thin pure checks below do not re-import nixosSystem (Issue 7).
          module-eval-contract =
            let
              r = import ./tests/module-eval.nix {
                inherit pkgs lib;
                inherit sops-nix;
                sploraNixosModule = sploraInput.nixosModules.splora;
                inherit glibc244Overlay;
              };
            in
            pkgs.writeText "module-eval-contract" (builtins.toJSON r.ok);

          # Eval-only rollback flags. Not in ci: forcing path instantiates
          # the mail-vps toplevel. Not deployChecks.
          deploy-rs-rollback-contract =
            let
              r = import ./tests/deploy-rs-rollback.nix {
                inherit lib;
                deploy = self.deploy;
              };
            in
            pkgs.writeText "deploy-rs-rollback-contract" (builtins.toJSON r.ok);

          # Eval-only: flake-input packages pass through (no crane build).
          splora-package-contract =
            let
              r = import ./tests/splora-package.nix {
                inherit lib system;
                sploraFlake = sploraInput;
              };
            in
            pkgs.writeText "splora-package-contract" (builtins.toJSON r.ok);

          # Pure host-path charset only (no nixosSystem).
          deploy-secrets-contract =
            let
              r = import ./tests/deploy-secrets.nix { inherit lib; };
            in
            pkgs.writeText "deploy-secrets-contract" (builtins.toJSON r.ok);

          # Just recipe bodies are one nix run line, or a dependency list.
          just-recipe-bodies-contract =
            let
              r = import ./tests/just-recipe-bodies.nix { inherit lib; };
            in
            pkgs.writeText "just-recipe-bodies-contract" (builtins.toJSON r.ok);

          # Pure Arti path-shape only (no nixosSystem; full arti in module-eval).
          arti-module-contract =
            let
              r = import ./tests/arti-module.nix { inherit lib; };
            in
            pkgs.writeText "arti-module-contract" (builtins.toJSON r.ok);

          # Eval-only: packaged SurmountSystems/site files (no network after lock).
          public-site-package-contract =
            let
              bare = mkPkgsBare system;
              r = import ./tests/public-site-package.nix {
                pkgs = bare;
                inherit lib;
                src = surmount-site;
              };
            in
            pkgs.writeText "public-site-package-contract" (builtins.toJSON r.ok);

          # Eval-only: arti-onion-service version/features/passthru (no cargo build).
          arti-onion-package-contract =
            let
              # Bare pkgs + same args as packages.*.arti-onion-service.
              bare = mkPkgsBare system;
              r = import ./tests/arti-onion-package.nix {
                pkgs = bare;
                inherit lib;
                rustPlatform = mkArtiRustPlatform system;
                artiUnstable = (mkPkgsRust system).arti;
              };
            in
            pkgs.writeText "arti-onion-package-contract" (builtins.toJSON r.ok);

          # Offline RustSec audit of Cargo.lock (no crates.io).
          # Operator decision 2026-12-10, review by 2027-03-10: exactly ten
          # IDs are ignored, each with a reason in the audit.toml below.
          # heapless 0.8.0 (RUSTSEC-2026-0574 to 0582) is pulled by nostr
          # 0.45.10 through faster-hex 0.10.x and its code is compiled out
          # with our features. No nostr release fixes it. paste 1.0.15
          # (RUSTSEC-2024-0436) is unmaintained and comes from leptos 0.8
          # and the 0.9 RC. --deny warnings stays, so any other advisory
          # still fails. deny.toml carries the same ten ignores.
          # yanked.enabled is false because the sandbox has no crates.io
          # index. cargo-audit otherwise prints "couldn't open crates.io
          # index" and still exits 0. The nixos-26.05 cargo-audit binary
          # has no --no-yanked flag. Since menhera was removed
          # (2026-12-10), nothing refuses a yanked crate at cargo update.
          # This check does not pretend to scan yanks.
          cargo-audit =
            pkgs.runCommand "surmount-cargo-audit"
              {
                nativeBuildInputs = [ pkgs.cargo-audit ];
              }
              ''
                set -euo pipefail
                export HOME="$PWD/home"
                mkdir -p .cargo "$HOME/.cargo"
                cat > .cargo/audit.toml <<'AUDIT'
                [yanked]
                enabled = false

                [advisories]
                ignore = [
                  "RUSTSEC-2026-0574", # heapless 0.8.0 via nostr and faster-hex, compiled out, no fix. Review by 2027-03-10.
                  "RUSTSEC-2026-0575", # heapless 0.8.0 via nostr and faster-hex, compiled out, no fix. Review by 2027-03-10.
                  "RUSTSEC-2026-0576", # heapless 0.8.0 via nostr and faster-hex, compiled out, no fix. Review by 2027-03-10.
                  "RUSTSEC-2026-0577", # heapless 0.8.0 via nostr and faster-hex, compiled out, no fix. Review by 2027-03-10.
                  "RUSTSEC-2026-0578", # heapless 0.8.0 via nostr and faster-hex, compiled out, no fix. Review by 2027-03-10.
                  "RUSTSEC-2026-0579", # heapless 0.8.0 via nostr and faster-hex, compiled out, no fix. Review by 2027-03-10.
                  "RUSTSEC-2026-0580", # heapless 0.8.0 via nostr and faster-hex, compiled out, no fix. Review by 2027-03-10.
                  "RUSTSEC-2026-0581", # heapless 0.8.0 via nostr and faster-hex, compiled out, no fix. Review by 2027-03-10.
                  "RUSTSEC-2026-0582", # heapless 0.8.0 via nostr and faster-hex, compiled out, no fix. Review by 2027-03-10.
                  "RUSTSEC-2024-0436", # paste 1.0.15 unmaintained, leptos 0.8 and 0.9 RC. Review by 2027-03-10.
                ]
                AUDIT
                cp .cargo/audit.toml "$HOME/.cargo/audit.toml"
                cargo-audit audit --no-fetch --stale --deny warnings \
                  -d ${advisory-db} \
                  -f ${./Cargo.lock}
                mkdir -p "$out"
                echo ok > "$out/ok"
              '';

          # Ban sha1/md5 *crate names* in the lockfile (no cargo metadata).
          # deny.toml is the human/cargo-deny config for a full shell.
          cargo-deny-bans = pkgs.runCommand "surmount-cargo-deny-bans" { } ''
            set -euo pipefail
            if grep -E '^name = "(sha1|sha-1|md5|md-5)"$' ${./Cargo.lock}; then
              echo "banned hasher crate name in Cargo.lock" >&2
              exit 1
            fi
            mkdir -p "$out"
            echo ok > "$out/ok"
          '';

          nix-fmt-check =
            pkgs.runCommand "nix-fmt-check"
              {
                nativeBuildInputs = [
                  # Rust nixfmt-rs. Not pkgs.nixfmt (Haskell, compiles GHC).
                  nixfmt-rs.packages.${system}.default
                ];
              }
              ''
                set -euo pipefail
                root=${self}
                fail=0
                mapfile -d "" -t files < <(
                  find "$root/modules" "$root/tests" "$root/hosts" "$root/nix" \
                    -type f -name '*.nix' -print0 2>/dev/null
                  printf '%s\0' "$root/flake.nix"
                )
                for f in "''${files[@]}"; do
                  [ -n "$f" ] || continue
                  if ! nixfmt --check "$f"; then
                    echo "nixfmt failed: $f" >&2
                    fail=1
                  fi
                done
                if [ "$fail" -ne 0 ]; then
                  exit 1
                fi
                mkdir -p "$out"
                echo ok > "$out/ok"
              '';

          # just check is fmt, then clippy, then test. releaseTools.aggregate
          # builds constituents in parallel, so each clippy derivation depends
          # on cargo fmt and nixfmt. The store paths are string context, not
          # buildInputs: nix-fmt-check is a file, and stdenv would source a
          # file in buildInputs.
          afterFmt =
            drv:
            drv.overrideAttrs (old: {
              preBuild = ''
                test -e ${management-ui-fmt}
                test -e ${nix-fmt-check}
                ${old.preBuild or ""}
              '';
            });

          # Fast CI aggregate: rust quality + module contracts + nixfmt.
          # Excludes mail-vm-test, mail-vps toplevel, stalwart FODs, host e2e.
          ci = pkgs.releaseTools.aggregate {
            name = "surmount-ci";
            constituents = [
              self.packages.${system}.management-ui
              management-ui-test
              management-ui-fmt
              nix-fmt-check
              (afterFmt management-ui-clippy)
              e2e-pure-test
              (afterFmt e2e-clippy)
              module-eval-contract
              deploy-secrets-contract
              just-recipe-bodies-contract
              arti-module-contract
              arti-onion-package-contract
              public-site-package-contract
              splora-package-contract
              cargo-deny-bans
              cargo-audit
            ]
            ++ lib.concatMap (
              spec:
              lib.optionals (wave1CrateLanded spec.crate) [
                self.packages.${system}.${spec.crate}
                wave1CheckAttrs."${spec.crate}-test"
                (afterFmt wave1CheckAttrs."${spec.crate}-clippy")
              ]
            ) waveOps;
          };
        in
        {
          inherit
            management-ui-test
            management-ui-clippy
            management-ui-fmt
            e2e-pure-test
            e2e-clippy
            module-eval-contract
            deploy-rs-rollback-contract
            deploy-secrets-contract
            just-recipe-bodies-contract
            arti-module-contract
            arti-onion-package-contract
            public-site-package-contract
            splora-package-contract
            nix-fmt-check
            cargo-audit
            cargo-deny-bans
            ci
            ;

          # Package build (also in ci).
          management-ui = self.packages.${system}.management-ui;

          # Optional / heavy (not in ci aggregate).
          stalwart-webui = self.packages.${system}.stalwart-webui;
          stalwart-spam-filter = self.packages.${system}.stalwart-spam-filter;

          # Primary sample host toplevel eval (optional / heavy; not in ci).
          mail-vps-eval =
            if system == "x86_64-linux" then
              self.nixosConfigurations.mail-vps.config.system.build.toplevel
            else
              pkgs.runCommand "mail-vps-eval-skip" { } ''
                echo "skip nixosConfiguration eval on ${system}" > "$out"
              '';

          mail-vm-test =
            if system == "x86_64-linux" then
              import ./tests/mail.nix {
                inherit pkgs;
                inherit (pkgs) lib;
                nixosTest = pkgs.testers.nixosTest;
                # runNixOSTest pins node.pkgs to this overlaid set and marks
                # nixpkgs.overlays read-only. Do not assign that option here.
                surmountModules = [
                  sops-nix.nixosModules.sops
                  ./modules
                ];
                managementUi = self.packages.${system}.management-ui;
                deployRs = patched.packages.${system}.deploy-rs;
              }
            else
              pkgs.runCommand "mail-vm-test-skip" { } ''
                echo "skip vm test on ${system}" > "$out"
              '';
        }
        // wave1CheckAttrs
      );

      devShells = forAllSystems (
        system:
        let
          pkgs = mkPkgs system;
        in
        {
          default = pkgs.mkShell {
            packages = [
              # Match crane toolchain (nix/rust-toolchain.nix, nixpkgs-rust 1.100.1).
              (import ./nix/rust-toolchain.nix { pkgs = mkPkgsRust system; })
              pkgs.rust-analyzer
              pkgs.pkg-config
              # Rust nixfmt-rs. Not pkgs.nixfmt (Haskell, compiles GHC).
              nixfmt-rs.packages.${system}.default
              pkgs.just
              pkgs.sops
              pkgs.age
              pkgs.ssh-to-age
              pkgs.git
              pkgs.jq
            ];
            RUST_LOG = "info,surmount_management_ui=debug";
            shellHook = ''
              echo "Surmount dev shell  -  crates/ for Rust, modules/ for NixOS"
              echo "  just dev            # local management console → http://127.0.0.1:8080/"
              echo "  just check          # fmt --check + clippy + test (CI-style host bar)"
              echo "  just ci             # full flake checks.<system>.ci (GHA quality job)"
              echo "  just audit          # cargo-audit --offline (RustSec advisory-db)"
              echo "  just deny           # cargo-deny bans (no sha1/md5 crates)"
              echo "  just fmt-write      # apply cargo fmt + flake nixfmt"
              echo "  just e2e            # local hermetic end-to-end (nix run .#e2e)"
              echo "  just e2e-host       # host probes (needs SURMOUNT_E2E_HOST=1)"
              echo "  cargo test -p surmount-management-ui"
              echo "  cargo test -p surmount-e2e --lib"
              echo "  nix run .#surmount-private-data -- --tree"
              echo "  nix run .#surmount-host-logs -- --status"
              echo "  nix run .#surmount-shc -- --help"
              echo "  nix run .#surmount-inxi-host -- --help"
              echo "  nix run .#surmount-leftover-homes -- --tree"
              echo "  nix build .#management-ui"
              echo "  nix build .#stalwart-mail   # release binary 0.16.26"
            '';
          };
        }
      );

      # Rust nixfmt-rs. Not (mkPkgs system).nixfmt: that attr is Haskell
      # pkgs.nixfmt, and the mail-host gcc.arch overlay must not build it.
      formatter = forAllSystems (system: nixfmt-rs.packages.${system}.default);
    };
}
