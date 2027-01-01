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

  # Host channel: nixos-unstable-small. Deploy: just deploy / just deploy-dry-run
  # four-step pipeline (see docs/TEST-AND-DEPLOY.md). Laptop nix run .#deploy
  # is the old miss. Host-local under ./host-local is auto-imported when
  # present (path flake / remote rsync without .git); never committed.

  # Do not set nixConfig extra-substituters here. cache.nixos.org is already
  # the default cache. Guest nixos-rebuild is not a trusted flake-config
  # context, so extra-substituters / extra-trusted-public-keys only printed
  # "ignoring untrusted flake configuration" on the switch (2026-09-20).

  inputs = {
    # Host channel: nixos-unstable-small. Bump deliberately after reading
    # release notes. Newest refs/heads/nixos-unstable-small quoted 2026-12-14
    # via git ls-remote and GitHub API is
    # f56b7191d809249788d7f197f635b2526b860bca (gdal: 3.11.5 -> 3.12.1,
    # committer date 2026-12-14T04:46:15Z). Hydra eval 1832825 uses that
    # revision. Do not use master as the host channel. Default rust on
    # this rev is rust_1_99 (all-packages.nix rust = rust_1_99), so
    # pkgs.rustc.version is 1.99.1. Do not unify this input with
    # nixpkgs-rust: mail-host and dest compilers are official dist
    # 1.101.0 wrapRustcWith, not channel rustc. Unifying would drop
    # those compilers onto 1.99.1.
    # sqlite.version on this rev is 3.54.1. Stalwart engine is NOT taken
    # from this channel. See nix/packages/stalwart-mail.nix and
    # modules/stalwart-service.nix. Arti engine is NOT taken from this
    # channel. See nix/packages/arti-onion-service.nix (Surmount-owned
    # 2.9.0 source build; cargoHash is set to
    # sha256-hlB0N4mU5xeIcYjAuScgXMlQ283sr7nLUvmgWBM8Ji0=).
    # Builder-login Lean is NOT pkgs.lean4 from this channel.
    # See nix/packages/lean4.nix (official release v4.37.1).
    # Inner deploy Nix stays 2.36.0.
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable-small";

    # rustc/cargo for crane packages, Arti, Stalwart, wasm-bindgen, and
    # the mail-host rustc overlay. Not the mail-host channel
    # nixos-unstable-small. Host channel rustc.version on f56b7191 is
    # 1.99.1 (rust = rust_1_99). Proven: nix eval --raw --option builders ''
    # github:NixOS/nixpkgs/90fcc98f209dfeaaa598e945beb07f767fb5a383#rustc.version
    # prints 1.100.1. 1_100.nix there sets rustcVersion = "1.100.1" and
    # bootstrapVersion = "1.100.1". nixpkgs-rust 90fcc98 is the
    # non-compiler channel (arti, cargo-auditable). Mail-host and dest
    # compilers are official dist 1.101.0 wrapRustcWith. Do not
    # float this input onto f56b7191. just update-flakes leaves this
    # commit pin (see crates/surmount-deploy-host leave_commit_pin).
    # Prior lock 981724d1e07192596b94a2dcd4bd3c30139cc508 was rustc 1.100.0.
    # Do not add a second nixpkgs input. The mail-host channel is
    # nixos-unstable-small. Crane has no nixpkgs input: nix/crane-rust.nix
    # overlays the host pkgs with this rustc so crane-utils does not
    # take channel rustc 1.99.1. overrideToolchain supplies the joined
    # toolchain for crate builds.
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
    # HEAD 79e0cae72e6e3d709465929c04866575f0acdd6e (read 2026-12-13).
    splora.url = "github:SurmountSystems/splora/79e0cae72e6e3d709465929c04866575f0acdd6e";

    # deploy-rs master tip 56ceacc7431bf090cfdb7ac397b95bc0c5d47f9a
    # (read 2026-12-13). src/bin/activate.rs deactivate still calls
    # Command::new(format!("{}/deploy-rs-activate", profile_path)), so
    # nix/patches/deploy-rs-reactivate-fallback.patch still applies.
    # Do not set inputs.nixpkgs.follows. This input keeps its own nixpkgs.
    # Do not import deploy-rs.lib.${system}.deployChecks (Python check-jsonschema).
    deploy-rs.url = "github:serokell/deploy-rs/56ceacc7431bf090cfdb7ac397b95bc0c5d47f9a";

    lanzaboote = {
      url = "github:nix-community/lanzaboote/v1.2.0";
      inputs.nixpkgs.follows = "nixpkgs";
      inputs.crane.follows = "crane";
      inputs.rust-overlay.follows = "splora/rust-overlay";
    };

    # Determinate Nix 3.25.0. Tag v3.25.0 is commit
    # c767ae7a4446ed6ab469bd44b3850ea11bb91bb2 (read 2026-12-13).
    # .version-determinate in that commit is 3.25.0. Bundled Nix
    # .version is still 2.35.6, older than upstream Nix 2.36.0, so the
    # mail-host upstream Nix tarball stays. Do not take 2.35.6 as the
    # deploy wrapper. Prior pin 90aa86e46c7837286517eb40248b9dd0f8803459
    # (v3.24.5). Parallel evaluation has been available since 3.11.1.
    # https://docs.determinate.systems/determinate-nix/parallel-eval
    # (accessed: 2026-11-25). Do not float this input. Do not follow
    # nixpkgs: that flake pins its own nixpkgs. This pin does not build
    # packages from the input into the mail-host closure.
    determinate-nix.url = "github:DeterminateSystems/nix-src/c767ae7a4446ed6ab469bd44b3850ea11bb91bb2";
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
      lanzaboote,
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

      # Unoverlaid host-channel pkgs. Do not apply
      # nix/horizon-rust-1.101.0-overlay.nix (that overlay poisons glib,
      # maturin, and nix-2.36.0 off cache.nixos.org). Official-dist cargo
      # 1.101.0 and rustc 1.101.0 stay on crane / pkgsRust.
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

      # nixpkgs-rust: wrapRustcWith and non-compiler attrs (90fcc98f).
      # Compilers are official dist 1.101.0 via wrapRustcWith.
      mkPkgsRust =
        system:
        import nixpkgs-rust {
          inherit system;
          overlays = [ (import ./nix/horizon-rust-1.101.0-overlay.nix) ];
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
      # surmountPins is mail-host only (nix/mail-host-overlays.nix).
      # mkPkgs does not apply it. Host nixpkgs glibc is already 2.44
      # (quoted a349d4b3), so glibc-2.44-overlay.nix is not applied.
      # Keep glibc-header-gen-overlay.nix: python3 still throws, and
      # glibc Makerules still need surmount-glibc-gen-as-const.
      # pins overrides llvmPackages_21; that rebuilds rustc and LLVM
      # so cache.nixos.org 404s. checks.x86_64-linux.cargo-audit
      # keeps channel rustc and LLVM and can hit cache.nixos.org.
      surmountOverlayParts = import ./nix/overlays.nix;
      surmountPins = surmountOverlayParts.pins;
      surmountTzdata = surmountOverlayParts.tzdata;
      surmountNoHaskell = surmountOverlayParts.noHaskell;
      surmountDestPkgsWrap = surmountOverlayParts.destPkgsWrap;
      # Mail-vps only, after noHaskell. Top-level python and python3 still
      # throw. Locale data is still produced by localedef. This does not
      # assign final.python3.
      glibcHeaderGenOverlay = import ./nix/glibc-header-gen-overlay.nix;

      # Boot fetchurl does not take nativeBuildInputs. fetchpatch passes
      # that argument (nixpkgs pkgs/build-support/fetchurl/boot.nix,
      # inner set at line 34 on nixos-unstable-small f56b7191). Dest extra
      # wrapping hits that lambda while evaluating cargo-auditable
      # vendor-staging through nix-prefetch-git, git-minimal, curl, and
      # libev fetchpatch. Default fetchurl lists curl in
      # nativeBuildInputs. When curl is a throw (python-out / noHaskell),
      # that default cannot be used. Boot fetchurl uses <nix/fetchurl.nix>
      # and does not need the curl package. boot.nix is a strict five-arg
      # lambda (url, urls, sha256, hash, name) and rejects postFetch.
      # When args has postFetch, recursiveHash, downloadToTemp, or
      # outputHashMode = recursive, wrapBoot does not use boot as the
      # final drv (no flat tarball hash for a two-stage FOD). A
      # stdenvNoCC recursive FOD downloads with curl on PATH (not
      # pkgs.curl). wrapBoot does not interpolate
      # prev.stdenv.bootstrapTools. Dest stdenv does not expose that
      # attr. Then eval "$postFetch". builtin:fetchurl cannot be the
      # final builder when postFetch is set. Simple attrsets still use
      # boot plus extendDerivation. It does not assign python, python3,
      # or curl. It does not inline a Python or C program. Body lives
      # in this tracked file because flakes omit untracked paths.
      fetchurlBootNativeBuildInputsOverlay =
        _final: prev:
        let
          # boot.nix inner set (line 34) takes only these names.
          bootArgNames = [
            "url"
            "urls"
            "sha256"
            "hash"
            "name"
          ];
          # Lazy unoverlaid curl for wrapBoot needsPost. mkPkgsBare is
          # import nixpkgs { inherit system; } with no Surmount overlays,
          # so this curl and its fetchpatch use stock nixpkgs fetchers
          # and cannot recurse into wrapBoot. Do not use prev.curlMinimal
          # (libev fetchpatch cycle). Do not use i686 busybox (no wget
          # applet; dest dest-full 2026-12-29 8:53 PM MT, 67 patch FODs).
          # Do not interpolate prev.unzip, prev.patchutils, pkgs.curl, or
          # prev.stdenv.bootstrapTools. Forced only when a needsPost FOD
          # interpolates wrapBootCurl.
          unoverlaidPkgs = mkPkgsBare "x86_64-linux";
          wrapBootCurl = unoverlaidPkgs.curl;
          wrapBootCacert = unoverlaidPkgs.cacert;
          # fetchpatch postFetch needs lsdiff/filterdiff.
          # Do not interpolate prev.patchutils (fetchpatch cycle).
          # fetchpatch FODs use stdenv-spliced patchutils_0_3_3. Default
          # unoverlaid patchutils is 0.3.4; filterdiff --clean keeps git
          # headers (0005 dest dest-log 2026-12-29). Do not interpolate
          # prev.patchutils.
          wrapBootPatchutils = unoverlaidPkgs.patchutils_0_3_3;
          # Do not use lib.filterAttrs. That evaluates every attribute
          # value. fetchzip nativeBuildInputs includes glibcLocalesUtf8.
          # Forcing that while wrapping fetchzip infinite-recurses through
          # glibc-locales. args ? name does not force args.name.
          selectBootArgs =
            args:
            builtins.listToAttrs (
              builtins.concatMap (
                n:
                if args ? ${n} then
                  [
                    {
                      name = n;
                      value = args.${n};
                    }
                  ]
                else
                  [ ]
              ) bootArgNames
            );
          # Do not call boot with nativeBuildInputs. boot.nix rejects
          # postFetch. A needsPost attrset is not boot-as-src and is not
          # builtin:fetchurl-flat (no flat tarball hash for a recursive
          # FOD). postFetch / recursiveHash / downloadToTemp /
          # outputHashMode = recursive run in a stdenvNoCC recursive FOD
          # that downloads with curl on PATH (not pkgs.curl, not
          # prev.stdenv.bootstrapTools). wrapBoot must not interpolate
          # prev.stdenv.bootstrapTools. Dest stdenv does not expose that
          # attr. sets SSL_CERT_FILE from prev.cacert, uses downloadToTemp,
          # then eval "$postFetch". Do not evaluate args.nativeBuildInputs.
          # Do not pass nativeBuildInputs into fetchurlBoot. Do not call
          # prev.fetchurl: that is all-packages fetchurl, which
          # instantiates curlMinimal.override and then
          # coreutils.override { inherit perl } on stdenv.overrides
          # coreutils (linux last stage pins prevStage coreutils). That
          # lambda is minimal-bootstrap coreutils/static.nix, which does
          # not take perl.
          # extendMkDerivation (fetchzip) passes `final: attrs`. Boot only
          # takes a set. lib.fix the function, then keep extras off boot.
          # Do not overrideAttrs the boot result (that pulls stdenv and
          # glibc-locales). Do not assign python, python3, or curl.
          # Boot fetchurl has no passthru. clang inherit (monorepoSrc)
          # passthru needs the attr on the fetchzip result. drv // extras
          # does not stick on a <nix/fetchurl.nix> derivation. extendDerivation
          # attaches passthru (and meta, derivationArgs) the way mkDerivation
          # does. Always set passthru so inherit cannot miss it. Flatten
          # passthru keys (gitRepoUrl) onto the drv. args ? passthru does
          # not force nativeBuildInputs.
          wrapBoot =
            boot: args:
            if builtins.isFunction args then
              wrapBoot boot (
                prev.lib.fix (
                  final:
                  let
                    raw = args final;
                    rawSet = if builtins.isAttrs raw then raw else { };
                  in
                  # fetchFromGitHub stores githubBase, owner, and repo in
                  # derivationArgs. Full fetchurl merges that set onto the
                  # derivation. Boot has no such merge, so the fixed point
                  # must.
                  (rawSet.derivationArgs or { }) // rawSet
                )
              )
            else if !(builtins.isAttrs args) then
              boot args
            else
              let
                thePassthru = if args ? passthru then args.passthru else { };
                extras =
                  (if args ? derivationArgs then args.derivationArgs else { })
                  // {
                    passthru = thePassthru;
                  }
                  // (if args ? meta then { meta = args.meta; } else { })
                  // thePassthru;
                postFetchVal = if args ? postFetch then args.postFetch else "";
                recursiveHashVal = args.recursiveHash or false;
                downloadToTempVal = args.downloadToTemp or false;
                needsPost =
                  (args ? postFetch)
                  || recursiveHashVal
                  || downloadToTempVal
                  || ((args.outputHashMode or "") == "recursive");
                outputHashVal =
                  if args ? hash && args.hash != "" then
                    args.hash
                  else if args ? sha256 && args.sha256 != "" then
                    args.sha256
                  else
                    "";
                outputHashAlgoVal = if args ? hash && args.hash != "" then "" else "sha256";
                nameVal =
                  if args ? name && args.name != null then
                    args.name
                  else if args ? url then
                    baseNameOf (toString args.url)
                  else
                    "source";
                urlList =
                  if args ? urls then
                    args.urls
                  else if args ? url then
                    [ args.url ]
                  else
                    [ ];
                sslCertFile = "${wrapBootCacert}/etc/ssl/certs/ca-bundle.crt";
                drv =
                  if !needsPost then
                    boot (selectBootArgs args)
                  else
                    prev.stdenvNoCC.mkDerivation {
                      name = nameVal;
                      urls = urlList;
                      # fetchpatch FODs are flat (libxslt 0005 dest dest-log
                      # 2026-12-29 specified sha256-aXrO is a flat file
                      # hash). fetchzip is recursive. Do not force recursive.
                      outputHashMode =
                        if recursiveHashVal || ((args.outputHashMode or "") == "recursive") then
                          "recursive"
                        else
                          (args.outputHashMode or "flat");
                      outputHash = outputHashVal;
                      outputHashAlgo = outputHashAlgoVal;
                      preferLocalBuild = true;
                      postFetch = postFetchVal;
                      unpack = recursiveHashVal || ((args.outputHashMode or "") == "recursive");
                      recursiveHash = recursiveHashVal || ((args.outputHashMode or "") == "recursive");
                      downloadToTemp = true;
                      SSL_CERT_FILE = sslCertFile;
                      # Do not pass args.nativeBuildInputs: that forces
                      # fetchzip glibcLocalesUtf8 and infinite-recurses.
                      # Do not interpolate prev.unzip or prev.patchutils.
                      # unzip CVE patches are fetchpatch, so wrapBoot
                      # needsPost plus unzip is infinite recursion
                      # (zstd source -> unzip -> fetchpatch -> unzip).
                      # Unoverlaid nixpkgs curl (mkPkgsBare) puts curl on
                      # PATH. TLS stays on. Do not pass
                      # --no-check-certificate.
                      nativeBuildInputs = [
                        wrapBootCurl.bin
                        wrapBootPatchutils
                      ];
                      dontUnpack = true;
                      dontConfigure = true;
                      dontBuild = true;
                      dontFixup = true;
                      installPhase = ''
                        runHook preInstall
                        downloadedFile="$TMPDIR/file"
                        mkdir -p "$TMPDIR"
                        curlBin="$(command -v curl || true)"
                        export SSL_CERT_FILE="${sslCertFile}"
                        if [ -z "$curlBin" ] || [ ! -x "$curlBin" ]; then
                          echo "error: wrapBoot unoverlaid curl missing on PATH" >&2
                          exit 1
                        fi
                        success=
                        # googlesource ?format=TEXT is a glob. Unquoted
                        # $urls plus nullglob yields zero URLs.
                        set -f
                        for u in $urls; do
                          if "$curlBin" --location --max-redirs 20 --retry 3 --fail --cacert "$SSL_CERT_FILE" --output "$downloadedFile" "$u"; then
                            success=1
                            break
                          else
                            echo "error: wrapBoot curl exit $? for $u" >&2
                          fi
                        done
                        set +f
                        if [ -z "$success" ]; then
                          echo "error: cannot download $name from any url" >&2
                          exit 1
                        fi
                        ${
                          if downloadToTempVal then
                            ""
                          else
                            ''
                              cp -f "$downloadedFile" "$out"
                              downloadedFile="$out"
                            ''
                        }
                        eval "$postFetch"
                        runHook postInstall
                      '';
                    };
              in
              prev.lib.extendDerivation true extras drv;
          wrappedBoot = wrapBoot prev.stdenv.fetchurlBoot;
        in
        {
          # Do not assign stdenv.fetchurlBoot. nixpkgs stage.nix applies
          # stdenvOverrides after every user overlay. Wrapping fetchurlBoot
          # is wrapping all of pkgs.fetchurl. That made glibc-locales
          # infinite-recurse. wrapBoot applies only to fetchpatch and
          # fetchzip so libev fetchpatch and fetchFromGitHub do not pass
          # nativeBuildInputs into boot.nix. Do not import boot.nix.
          fetchpatch = prev.fetchpatch.override { fetchurl = wrappedBoot; };
          fetchzip = prev.fetchzip.override { fetchurl = wrappedBoot; };
        };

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
        stalwart-mail-v1 = self.packages.${system}.stalwart-mail-v1;
        stalwart-migrate = self.packages.${system}.stalwart-migrate;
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
        surmount-bus-relay = self.packages.${system}.surmount-bus-relay;
        surmount-rustc-floor-check = self.packages.${system}.surmount-rustc-floor-check;
        surmount-nix-store-key = self.packages.${system}.surmount-nix-store-key;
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
        # Isolated crate crane wrap (nix/packages/carbonado.nix). Not a
        # workspace member until L2-REG Cargo.toml enroll.
        surmount-carbonado = self.packages.${system}.surmount-carbonado;
        surmount-uptime-monitor = self.packages.${system}.surmount-uptime-monitor;
        # Surmount Vaultwarden 1.38.0 PostgreSQL (nix/packages/vaultwarden.nix).
        # wrapRustcWith 1.101.0 via packages.vaultwarden. Replaces stock
        # prev.vaultwarden. Default enable stays false. Do not copy rsa_key
        # between hosts. DATABASE_URL never belongs in the Nix store.
        vaultwarden = self.packages.${system}.vaultwarden;
        # Git Bolt verifier from nix/packages/git-bolt.nix. wrapRustcWith
        # 1.101.0. pkgs.surmount-git is Git 2.54+ (gitFloor). Default
        # surmount.gitBolt.enable stays false. Do not enroll a bin named
        # surmount-git-bolt. Host receipt key never in /nix/store.
        surmount-git-bolt-verifier = self.packages.${system}.surmount-git-bolt-verifier;
        surmountGitBoltVerifier = self.packages.${system}.surmount-git-bolt-verifier;
        surmount-git = self.packages.${system}.surmount-git;
        # Official Lean 4.37.1 linux x86_64. Not channel pkgs.lean4.
        surmount-lean4 = self.packages.${system}.surmount-lean4;
        # Crane lzbt-systemd on official dist rustc 1.101.0 wrapRustcWith.
        # Not lanzaboote rust-overlay 1.98.1.
        lzbt-systemd = self.packages.${system}.lzbt-systemd;
        # Flake-input packages. Upstream crane src omits .cargo/config.toml
        # (laptop cargo still uses Menhera). Do not wrap src again here.
        splora = self.packages.${system}.splora;
        splora-liquid = self.packages.${system}.splora-liquid;
        # Dest remaining rustc-wrapper-1.99.1 via splora-web-trunk was
        # flake packages.splora-web (mkPkgsBare cargo-auditable byjl37mg).
        # management-ui uses pkgs.splora-web when present; without this
        # name, noHaskell overlay wasm-bindgen-cli never reached dest.
        splora-web = self.packages.${system}.splora-web;
        # Wrapped Ookla CLI. Unfree allowlist is only ookla-speedtest.
        speedtest = self.packages.${system}.speedtest;
        # Bitcoin Core 32.2 source pin. Mutinynet is a separate package.
        bitcoind = self.packages.${system}.bitcoind;
        # Package set without the python3 throw. noHaskell wrap copies
        # qemu.ga and patchelfs with this set's runCommand/glibc.
        # Do not interpolate prev.qemu.ga or prev.glibc after python3
        # throws: nixpkgs callPackage uses final.python3. This is
        # mkPkgsBare, not a second nixpkgs URL.
        surmountQemuGaSrc = mkPkgsBare system;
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
      # Toolchain from nix/rust-toolchain.nix (official dist rustc 1.101.0 wrapRustcWith).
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
              || (builtins.match ".*\\.(html|css|js|svg|png|toml|json|sql|txt|md|sh|nix)$" path != null)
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
              || (builtins.match ".*\\.(html|css|js|svg|png|toml|json|sql|txt|md|sh|nix)$" path != null)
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

      hostLocalSurmount2Modules =
        let
          hl = ./host-local-surmount-2;
        in
        if !(builtins.pathExists hl) then
          [ ]
        else if builtins.pathExists (hl + "/default.nix") then
          [ hl ]
        else
          (lib.optional (builtins.pathExists (hl + "/hardware-configuration.nix")) (
            hl + "/hardware-configuration.nix"
          ))
          ++ (lib.optional (builtins.pathExists (hl + "/network.nix")) (hl + "/network.nix"));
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

      # Primary sample host: mail-vps (nixos-unstable). Generic public path only;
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
            ./nix/mail-vps-disable-cinnamon.nix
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
                    ;
                  system = "x86_64-linux";
                };
              }
            )
          ]
          ++ hostLocalModules
          ++ [
            (
              { lib, ... }:
              {
                # Mirror surmount-2: apply fetchurlBootNativeBuildInputsOverlay
                # and surmountDestPkgsWrap after mail-host overlays and
                # host-local so glibc surmount-glibc-gen-as-const, p11-kit,
                # fetchgit/fetchFromGitHub, nix-prefetch-git, maturin,
                # kmodigest/linux, switch-to-configuration(-ng), splora-web,
                # and surmount-deploy-host stay on official-dist 1.101.0.
                nixpkgs.overlays = lib.mkAfter [
                  fetchurlBootNativeBuildInputsOverlay
                  surmountDestPkgsWrap
                ];
              }
            )
          ];
        };

        surmount-mail = self.nixosConfigurations.mail-vps;

        surmount-2 = nixpkgs.lib.nixosSystem {
          system = "x86_64-linux";
          specialArgs = { inherit self; };
          modules =
            (import ./nix/surmount-2-nixos-modules.nix {
              inherit
                lanzaboote
                sops-nix
                surmountPins
                surmountTzdata
                surmountOverlay
                surmountNoHaskell
                glibcHeaderGenOverlay
                ;
            })
            ++ hostLocalSurmount2Modules
            ++ [
              (
                { lib, ... }:
                {
                  # Dest install must not ship hydra cargo-1.101.0
                  # (python3-3.14.10 in buildInputs). Dest hydra rustfmt
                  # wraps that cargo on PATH. Official-dist cargo 1.101.0
                  # and official-dist rustfmt 1.101.0 are dest PATH.
                  # Do not apply horizon-rust overlay to dest pkgs.
                  # rust-bindgen-unwrapped calls rustfmt.override
                  # { asNightly = true; }; official-dist rustfmt keeps
                  # callPackage override and returns a working rustfmt.
                  # destPkgsWrap: dest rustfmt, dest cargo, dest gitMinimal,
                  # dest cargo-auditable inherit rustc cargo onto
                  # wrapRustcWith 1.101.0 (copy gitMinimal wrap). Do not
                  # prev.callPackage official-dist cargo/rustfmt.
                  nixpkgs.overlays = lib.mkAfter [
                    fetchurlBootNativeBuildInputsOverlay
                    surmountDestPkgsWrap
                  ];
                }
              )
            ];
        };
      };

      # Node schema for deploy-rs. Vendor-only apps.deploy-rs-switch is
      # nix/deploy-app.nix. apps.deploy, apps.deploy-dry-run and
      # apps.deploy-copy-rehearsal are surmount-deploy-host recipe apps
      # (nix/just-recipe-apps.nix, crates/surmount-deploy-host/src/deploy_pipeline.rs).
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
          # Inner nix for surmount-deploy-host: nixpkgs nixVersions.nix_2_36
          # (2.36.0) with its full closure, from unoverlaid mkPkgsBare so
          # nix-2.36.0 substitutes. mkPkgs does not apply surmountPins.
          # This does not apply them either.
          deployHostNix = import ./nix/packages/deploy-host-nix.nix {
            inherit pkgs;
          };
        in
        {
          management-ui = pkgs.callPackage ./nix/packages/management-ui.nix {
            inherit craneLib pkgsRust;
          };
          # Release binaries, not cargo source builds. Do not pass
          # rustPlatform here. stalwart-mail is the 0.16.27 default package.
          # 1.3.2 is the repository pin for stalwart-mail-v1. The live mail
          # server stays on 1.2.4 until a separately approved mail-vps upgrade.
          # Do not call 1.3.2 live. cutover stays true (modules/
          # stalwart-store-migrate.nix). stalwart-migrate copies the store.
          stalwart-mail = pkgs.callPackage ./nix/packages/stalwart-mail.nix { };
          stalwart-mail-v1 = pkgs.callPackage ./nix/packages/stalwart-mail.nix { version = "1.3.2"; };
          stalwart-migrate = pkgs.callPackage ./nix/packages/stalwart-migrate.nix { };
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
          surmount-bus-relay = pkgs.callPackage ./nix/packages/surmount-bus-relay.nix {
            inherit craneLib pkgsRust;
          };
          surmount-nix-store-key = pkgs.callPackage ./nix/packages/surmount-nix-store-key.nix {
            inherit craneLib pkgsRust;
          };
          surmount-rustc-floor-check = pkgs.callPackage ./nix/packages/surmount-rustc-floor-check.nix {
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
          surmount-nix-hdd-cutover = pkgs.callPackage ./nix/packages/surmount-nix-hdd-cutover.nix {
            inherit craneLib pkgsRust;
          };
          surmount-acme-namecheap = pkgs.callPackage ./nix/packages/surmount-acme-namecheap.nix {
            inherit craneLib pkgsRust;
          };
          surmount-stalwart-ops = pkgs.callPackage ./nix/packages/surmount-stalwart-ops.nix {
            inherit craneLib pkgsRust;
          };
          surmount-stalwart-cold-backup = pkgs.callPackage ./nix/packages/surmount-stalwart-cold-backup.nix {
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
          # Isolated crate until workspace member enroll. File is
          # nix/packages/carbonado.nix (not surmount-carbonado.nix).
          # Call shape from that file: inherit craneLib pkgsRust.
          surmount-carbonado = pkgs.callPackage ./nix/packages/carbonado.nix {
            inherit craneLib pkgsRust;
          };
          surmount-uptime-monitor = pkgs.callPackage ./nix/packages/surmount-uptime-monitor.nix {
            inherit craneLib pkgsRust;
          };
          # Surmount Vaultwarden 1.38.0+surmount, dbBackend postgresql.
          # rustPlatform is official dist rustc 1.101.0 wrapRustcWith
          # (mkArtiRustPlatform). Path src from horizon localFork or dest
          # destFork; this call does not fetch GitHub. Heavy cargo build,
          # not in checks.ci. Default enable stays false.
          vaultwarden = pkgs.callPackage ./nix/packages/vaultwarden.nix {
            rustPlatform = mkArtiRustPlatform system;
            dbBackend = "postgresql";
          };
          # Git Bolt verifier (crates/surmount-git-bolt-verifier). File is
          # nix/packages/git-bolt.nix. Call shape from that file and from
          # docs/GIT-BOLT.md: inherit craneLib pkgsRust. wrapRustcWith
          # 1.101.0. pkgs.surmount-git is gitFloor of channel Git (2.56.1
          # on f56b7191, floor 2.54). Heavy cargo build, not in checks.ci.
          # Default enable stays false. Do not enroll a crate named
          # surmount-git-bolt.
          surmount-git-bolt-verifier = pkgs.callPackage ./nix/packages/git-bolt.nix {
            inherit craneLib pkgsRust;
          };
          surmount-git = self.packages.${system}.surmount-git-bolt-verifier.surmount-git;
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
          # rustPlatform is official dist rustc 1.101.0 wrapRustcWith (mkArtiRustPlatform).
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
              # crane-utils, trunk and cargo-auditable come from the mkLib
              # pkgs, not overrideToolchain. crane-rust.nix keeps them on
              # rust 1.101.0 (same as packages and mkManagementUiCrane).
              pkgsCraneSploraWeb = import ./nix/crane-rust.nix {
                pkgs = pkgsSploraWeb;
                inherit pkgsRust;
              };
              craneLibSploraWeb = (crane.mkLib pkgsCraneSploraWeb).overrideToolchain rustToolchain;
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
          # Bitcoin Core 32.2 source pin. Stock doCheck stays.
          bitcoind = pkgs.callPackage ./nix/packages/bitcoind.nix { };
          # Mutinynet-only bitcoind. Does not replace pkgs.bitcoind.
          # testnet3 and testnet4 stay on the stock 32.2 package.
          bitcoind-mutinynet = pkgs.callPackage ./nix/packages/bitcoind-mutinynet.nix {
            bitcoind = self.packages.${system}.bitcoind;
          };
          # Official Lean v4.37.1 linux x86_64 release. Not pkgs.lean4.
          surmount-lean4 = pkgs.callPackage ./nix/packages/lean4.nix { };
          # Crane source-build of lanzaboote lzbt-systemd on rustc 1.101.0.
          # Pass pkgsRust rustc/cargo so callPackage does not auto-fill
          # mkPkgsBare rustc. Dest destPkgsWrap re-overrides those
          # formals onto wrapRustcWith 1.101.0. rustc-unwrapped is
          # official dist (same drv as destPkgsWrap inherit
          # rustc-unwrapped). stub EFI is
          # nix/packages/lanzaboote-stub.nix so crane-utils rides
          # crane-rust.nix wrapRustcWith 1.101.0. Do not use
          # lanzaboote.packages stub (host rustc-wrapper-1.99.1). Do
          # not use that flake's rust-overlay lzbt installer. Do not
          # apply horizon-rust overlay to dest pkgs.
          lzbt-systemd =
            let
              mailHostRust = import ./nix/mail-host-rust.nix { inherit system; };
              officialDistRustcUnwrapped = mailHostRust.callPackage ./nix/official-dist-rustc-1.101.0.nix { };
              pkgsRustStub = pkgsRust // {
                wrapRustcWith = mailHostRust.wrapRustcWith;
                rustc-unwrapped = officialDistRustcUnwrapped;
              };
            in
            pkgs.callPackage ./nix/packages/lzbt-systemd.nix {
              inherit craneLib pkgsRust;
              inherit (pkgsRust) rustc cargo;
              rustc-unwrapped = officialDistRustcUnwrapped;
              rustc-wrapper = pkgsRust.rustc;
              lanzabooteSrc = lanzaboote;
              stub = pkgs.callPackage ./nix/packages/lanzaboote-stub.nix {
                inherit craneLib;
                pkgsRust = pkgsRustStub;
                inherit (pkgsRustStub) rustc cargo rustc-unwrapped;
                lanzabooteSrc = lanzaboote;
              };
            };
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
          # Eval-time dest-eval (same import as checks.dest-eval-contracts).
          # Program is coreutils true so nix run needs no wrap drv at max-jobs 0.
          dest-eval-contracts =
            let
              result = import ./tests/dest-eval-contracts.nix {
                flake = self;
                inherit (nixpkgs) lib;
                inherit (nixpkgs.lib) nixosSystem;
              };
            in
            {
              type = "app";
              program = builtins.seq result "${(mkPkgsBare system).coreutils}/bin/true";
            };
          surmount-private-data = {
            type = "app";
            program = "${self.packages.${system}.surmount-private-data}/bin/surmount-private-data";
          };
          setup-git-hook = {
            type = "app";
            program = "${self.packages.${system}.surmount-private-data}/bin/setup-git-hook";
          };
          surmount-bus-relay = {
            type = "app";
            program = "${self.packages.${system}.surmount-bus-relay}/bin/surmount-bus-relay";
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
          surmount-stalwart-cold-backup = {
            type = "app";
            program = "${
              self.packages.${system}.surmount-stalwart-cold-backup
            }/bin/surmount-stalwart-cold-backup";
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
          # Dest store wrap of dest-nix-hdd-cutover. Not dest overlay
          # official-dist cargo/rustfmt. Not mail-vps overlay.
          dest-nix-hdd-cutover = {
            type = "app";
            program = "${self.packages.${system}.surmount-nix-hdd-cutover}/bin/dest-nix-hdd-cutover";
          };
          # Leftover vendor switcher app. just deploy must not call it.
          # Horizon nix run .#deploy must not interpolate this file
          # (unsigned vendor cargo).
          deploy-rs-switch = import ./nix/deploy-app.nix {
            inherit system deploy-rs;
            pkgs = mkPkgsBare system;
          };
        }
      );

      checks = forAllSystems (
        system:
        let
          pkgs = mkPkgs system;
          # Same joined toolchain crane uses (nix/rust-toolchain.nix).
          rustToolchain = import ./nix/rust-toolchain.nix { pkgs = mkPkgsRust system; };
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
              crate = "surmount-bus-relay";
              extraNative = [ ];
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

          arti-isolated =
            let
              r = import ./tests/arti-isolated.nix { inherit pkgs lib; };
            in
            pkgs.writeText "arti-isolated" (lib.concatStringsSep "\n" r.ok);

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
          # One advisory ignore: RUSTSEC-2024-0436 (paste via leptos).
          # Operator 2026-12-15 15:10; gbj keeps paste:
          # https://github.com/leptos-rs/leptos/issues/3685
          # Do not add heapless or any other ID. --deny warnings stays.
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
                ignore = ["RUSTSEC-2024-0436"]
                AUDIT
                cp .cargo/audit.toml "$HOME/.cargo/audit.toml"
                cargo-audit audit --no-fetch --stale --deny warnings \
                  -d ${advisory-db} \
                  -f ${./Cargo.lock}
                mkdir -p "$out"
                echo ok > "$out/ok"
              '';

          # Ban sha1/sha-1/md5 crate names in Cargo.lock. md-5 only as an
          # oo7 wrap (deny.toml). Pure Nix fromTOML. Zero bash.
          cargo-deny-bans =
            let
              result = import ./tests/cargo-deny-bans.nix;
            in
            builtins.toFile "surmount-cargo-deny-bans" result;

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

          # Realized generic mkPkgsBare rg 16.0.0. Does not instantiate
          # mail-vps toplevel. t75 in module-eval is eval-only.
          mail-host-ripgrep = import ./tests/mail-host-ripgrep.nix {
            pkgs = mkPkgsBare system;
            ripgrep = (mkPkgsBare system).ripgrep;
            mailVpsRipgrepVersion = self.nixosConfigurations.mail-vps.pkgs.ripgrep.version;
          };

          # Joined toolchain cargo --version starts with cargo 1.101.0 (.
          # Executes after Hunter GPG-signs. Not tests/crane-cargo-cli-version.nix.
          crane-cargo-cli-execute = import ./tests/crane-cargo-cli-execute.nix {
            inherit pkgs rustToolchain;
          };

          # rustc/cargo/rustc-wrapper must match official dist rustc 1.101.0
          # wrapRustcWith and official-dist-cargo-1.101.0.nix cargo by
          # store-path identity, not version strings. ci rustc-floor-mail-vps
          # walks named crane package wraps via checkNamed. checkToplevel
          # stays for explicit mail-vps-eval (not in ci). Horizon dest-eval
          # of dest-tests does not instantiate that toplevel.
          rustcFloor = import ./nix/rustc-floor-check.nix {
            inherit
              lib
              pkgs
              craneLib
              cargoArtifacts
              ;
            # destTests cannot add .bin fixtures onto mkManagementUiCrane
            # src (that filter keeps .txt and drops .bin). Use the crane
            # package src, which is the one testdata keep.
            commonArgs = commonArgs // {
              src = self.packages.${system}.surmount-rustc-floor-check.src;
            };
          };

          pkgsRustFloor = mkPkgsRust system;
          officialDistCargo = (mkPkgsBare system).callPackage ./nix/official-dist-cargo-1.101.0.nix { };
          officialDistRustc = (mkPkgsBare system).callPackage ./nix/official-dist-rustc-1.101.0.nix { };
          officialDistClippy = (mkPkgsBare system).callPackage ./nix/official-dist-clippy-1.101.0.nix { };
          officialDistRustfmt = (mkPkgsBare system).callPackage ./nix/official-dist-rustfmt-1.101.0.nix { };
          rustcFloorPins = {
            pinnedRustc = pkgsRustFloor.rustc-unwrapped;
            pinnedCargo = officialDistCargo;
            pinnedRustcWrapper = pkgsRustFloor.rustc;
          };

          dest-eval-contracts =
            let
              result = import ./tests/dest-eval-contracts.nix {
                flake = self;
                inherit (nixpkgs) lib;
                inherit (nixpkgs.lib) nixosSystem;
              };
            in
            # Eval-time store path so dest-eval can nix build with max-jobs 0
            # (writeText is a local derivation and cannot build at 0 jobs).
            builtins.toFile "dest-eval-contracts" result;

          fetchzip-fetchpatch-fod =
            let
              result = import ./tests/fetchzip-fetchpatch-fod.nix {
                flake = self;
              };
            in
            # Eval-time store path so dest-eval can nix build with max-jobs 0
            # (writeText is a local derivation and cannot build at 0 jobs).
            # The test token must not carry wrapBoot builder derivation context.
            builtins.toFile "fetchzip-fetchpatch-fod" result;

          rustc-floor-identity =
            let
              result = import ./tests/rustc-floor-identity.nix;
            in
            pkgs.writeText "rustc-floor-identity" result;

          # Dest-evals only. Do not instantiate the surmount-2 toplevel.
          # Attr name cannot contain 1.101.0 (Nix parses that as a float).
          lzbt-systemd-rustc-1-101-0 =
            let
              result = import ./tests/lzbt-systemd-rustc-1.101.0.nix;
            in
            pkgs.writeText "lzbt-systemd-rustc-1.101.0" result;

          lean4-no-subfloor-bins =
            let
              result = import ./tests/lean4-no-subfloor-bins.nix;
            in
            pkgs.writeText "lean4-no-subfloor-bins" result;

          bus-relay-surmount-2 =
            let
              result = import ./tests/bus-relay-surmount-2.nix;
            in
            pkgs.writeText "bus-relay-surmount-2" result;

          bus-relay-surmount-2-host-local =
            let
              result = import ./tests/bus-relay-surmount-2-host-local.nix;
            in
            pkgs.writeText "bus-relay-surmount-2-host-local" result;

          surmount-2-rustc-floor-check-package =
            let
              result = import ./tests/surmount-2-rustc-floor-check-package.nix;
            in
            pkgs.writeText "surmount-2-rustc-floor-check-package" result;

          stalwart-mail-v1-pin =
            let
              result = import ./tests/stalwart-mail-v1-pin.nix;
            in
            pkgs.writeText "stalwart-mail-v1-pin" result;

          surmount-rustc-floor-check-src-testdata =
            let
              result = import ./tests/surmount-rustc-floor-check-src-testdata.nix;
            in
            pkgs.writeText "surmount-rustc-floor-check-src-testdata" result;

          rustc-floor-identity-a1 =
            let
              r = builtins.tryEval (import ./tests/rustc-floor-identity-1.99.1.nix);
            in
            if r.success then
              throw "tests/rustc-floor-identity-1.99.1.nix must throw"
            else
              pkgs.writeText "rustc-floor-identity-a1" "throws";

          # Build-time .drv graph pins (every one official dist 1.101.0).
          # Each rust toolchain .drv in the toplevel graph must sit in the
          # .drv closure of these roots, bootstrap drvs included. An
          # auditable-cargo wrapper passes when every toolchain .drv it
          # wraps is pinned. Host-local services (qemu-ga, splora) are in
          # the graph when the flake source has host-local: the deploy
          # pipeline builds this check from the staged path: flake.
          # Use pkgsRustFloor.cargo (mail-host-rust callPackage official-dist
          # cargo 1.101.0, 5cwbq9p2) matching the other four pkgsRustFloor
          # roots, tests/mail-vps-rustc-floor-pinned-drv.nix, and the
          # mail-vps / surmount-2 overlays (officialDistCargo is mkPkgsBare
          # callPackage 6p0dc7id for horizon packages.*).
          rustcFloorBuildGraphPins = [
            pkgsRustFloor.rustc-unwrapped
            pkgsRustFloor.rustc
            pkgsRustFloor.cargo
            pkgsRustFloor.clippy
            pkgsRustFloor.rustfmt
          ];

          rustc-floor-mail-vps-build-graph =
            if system == "x86_64-linux" then
              rustcFloor.checkBuildGraph {
                name = "rustc-floor-mail-vps-build-graph";
                toplevel = self.nixosConfigurations.mail-vps.config.system.build.toplevel;
                pinnedRoots = rustcFloorBuildGraphPins;
              }
            else
              pkgs.writeText "rustc-floor-mail-vps-build-graph-skip" "skip";

          # Dest-eval only. Instantiates dest toplevel. Not in ci.
          # Dest cargo 5cwbq9p2 is dest overlay official-dist cargo with
          # dest rustc override. rustcFloorBuildGraphPins officialDistCargo
          # is mkPkgsBare without that override (a different hash). Dest
          # floor pins dest overlay toolchain so dest cargo is a pin, not
          # remaining. Do not edit nix/rustc-floor-check.nix.
          rustc-floor-surmount-2-build-graph =
            if system == "x86_64-linux" then
              rustcFloor.checkBuildGraph {
                name = "rustc-floor-surmount-2-build-graph";
                toplevel = self.nixosConfigurations.surmount-2.config.system.build.toplevel;
                pinnedRoots = [
                  self.nixosConfigurations.surmount-2.pkgs.rustc-unwrapped
                  self.nixosConfigurations.surmount-2.pkgs.rustc
                  self.nixosConfigurations.surmount-2.pkgs.cargo
                  self.nixosConfigurations.surmount-2.pkgs.clippy
                  self.nixosConfigurations.surmount-2.pkgs.rustfmt
                ];
              }
            else
              pkgs.writeText "rustc-floor-surmount-2-build-graph-skip" "skip";

          rustc-floor-mail-vps =
            if system == "x86_64-linux" then
              rustcFloor.checkNamed (
                {
                  name = "rustc-floor-mail-vps";
                  roots = [
                    self.packages.${system}.management-ui
                    self.packages.${system}.surmount-rustc-floor-check
                    self.packages.${system}.surmount-deploy-host
                  ];
                }
                // rustcFloorPins
              )
            else
              pkgs.writeText "rustc-floor-mail-vps-skip" "skip";

          # Explicit mail-vps floor (not in ci). Instantiates mail-vps toplevel.
          rustc-floor-mail-vps-eval =
            if system == "x86_64-linux" then
              rustcFloor.checkToplevel (
                {
                  name = "rustc-floor-mail-vps-eval";
                  toplevel = self.nixosConfigurations.mail-vps.config.system.build.toplevel;
                }
                // rustcFloorPins
              )
            else
              pkgs.writeText "rustc-floor-mail-vps-eval-skip" "skip";

          # Fast CI aggregate: rust quality + module contracts + nixfmt.
          # Excludes mail-vm-test, stalwart FODs, host e2e.
          # Inspects named derivations (ripgrep 16.0.0, rustc/cargo floor of
          # package wraps). Does not instantiate mail-vps toplevel.
          # Full mail-vps stays checks.x86_64-linux.mail-vps-eval.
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
              rustcFloor.destTests
              rustc-floor-identity
              rustc-floor-identity-a1
              rustc-floor-mail-vps
              dest-eval-contracts
              self.packages.${system}.surmount-rustc-floor-check
              stalwart-mail-v1-pin
              rustcFloor.graphFixtureCheck
              module-eval-contract
              mail-host-ripgrep
              crane-cargo-cli-execute
              deploy-secrets-contract
              just-recipe-bodies-contract
              arti-module-contract
              arti-isolated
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
            mail-host-ripgrep
            crane-cargo-cli-execute
            deploy-rs-rollback-contract
            deploy-secrets-contract
            just-recipe-bodies-contract
            arti-module-contract
            arti-isolated
            arti-onion-package-contract
            public-site-package-contract
            splora-package-contract
            nix-fmt-check
            cargo-audit
            cargo-deny-bans
            ci
            ;

          rustc-floor-check-test = rustcFloor.destTests;
          rustc-floor-listing-fixture = rustcFloor.listingFixtureCheck;
          rustc-floor-build-graph-fixture = rustcFloor.graphFixtureCheck;
          inherit
            dest-eval-contracts
            fetchzip-fetchpatch-fod
            rustc-floor-identity
            rustc-floor-identity-a1
            rustc-floor-mail-vps
            rustc-floor-mail-vps-eval
            rustc-floor-mail-vps-build-graph
            rustc-floor-surmount-2-build-graph
            lzbt-systemd-rustc-1-101-0
            lean4-no-subfloor-bins
            bus-relay-surmount-2
            bus-relay-surmount-2-host-local
            surmount-2-rustc-floor-check-package
            stalwart-mail-v1-pin
            surmount-rustc-floor-check-src-testdata
            ;

          # Attr name cannot contain an unquoted 1.101.0 (Nix parses that as a float).
          "official-dist-1.101.0-elf-interpreter" =
            if system == "x86_64-linux" then
              pkgs.runCommand "official-dist-1.101.0-elf-interpreter"
                {
                  nativeBuildInputs = [ pkgs.patchelf ];
                  inherit
                    officialDistRustc
                    officialDistCargo
                    officialDistClippy
                    officialDistRustfmt
                    ;
                }
                ''
                  set -eu
                  failfile="$PWD/unpatched"
                  : > "$failfile"
                  walk() {
                    root="$1"
                    for dir in bin lib libexec; do
                      [ -d "$root/$dir" ] || continue
                      find "$root/$dir" -type f -print | while IFS= read -r f; do
                        hdr=$(od -An -tx1 -N4 "$f" | tr -d ' \n')
                        [ "$hdr" = "7f454c46" ] || continue
                        if ! interp=$(patchelf --print-interpreter "$f" 2>/dev/null); then
                          continue
                        fi
                        rel="''${f#"$root"/}"
                        pkg="''${root##*/}"
                        if [ "$interp" = "/lib64/ld-linux-x86-64.so.2" ]; then
                          echo "$pkg $rel still on /lib64/ld-linux-x86-64.so.2" >> "$failfile"
                          echo "$pkg $rel still on /lib64/ld-linux-x86-64.so.2" >&2
                          continue
                        fi
                        case "$interp" in
                          /nix/store/*) ;;
                          *)
                            echo "$pkg $rel interpreter outside Nix store: $interp" >> "$failfile"
                            echo "$pkg $rel interpreter outside Nix store: $interp" >&2
                            ;;
                        esac
                      done
                    done
                  }
                  walk "$officialDistRustc"
                  walk "$officialDistCargo"
                  walk "$officialDistClippy"
                  walk "$officialDistRustfmt"
                  if [ -s "$failfile" ]; then
                    echo "official-dist-1.101.0-elf-interpreter: unpatched ELF interpreters" >&2
                    cat "$failfile" >&2
                    exit 1
                  fi
                  mkdir -p "$out"
                  echo ok > "$out/ok"
                ''
            else
              pkgs.writeText "official-dist-1.101.0-elf-interpreter-skip" "skip";

          # Attr name cannot contain an unquoted 1.101.0 (Nix parses that as a float).
          # Unfixed clippy has no lib/rustlib; clippy-driver must fail with E0463 std.
          "official-dist-1.101.0-clippy-sysroot" =
            if system == "x86_64-linux" then
              pkgs.runCommand "official-dist-1.101.0-clippy-sysroot"
                {
                  nativeBuildInputs = [ officialDistClippy ];
                }
                ''
                  set -eu
                  log="$PWD/clippy-driver.log"
                  : > "$log"
                  if ! command -v clippy-driver >/dev/null; then
                    echo "official-dist-1.101.0-clippy-sysroot: clippy-driver missing from PATH" >&2
                    exit 1
                  fi
                  echo "clippy-driver=$(command -v clippy-driver)" >> "$log"
                  sysroot=$(clippy-driver --print sysroot)
                  echo "sysroot=$sysroot" >> "$log"
                  printf '%s\n' \
                    'pub fn size() -> usize {' \
                    '    std::mem::size_of::<u8>()' \
                    '}' \
                    > lib.rs
                  status=0
                  clippy-driver --crate-type lib --emit metadata --edition 2021 lib.rs >> "$log" 2>&1 || status=$?
                  cat "$log" >&2
                  if [ "$status" -ne 0 ]; then
                    echo "official-dist-1.101.0-clippy-sysroot: clippy-driver exited $status" >&2
                    exit 1
                  fi
                  rustlib="$sysroot/lib/rustlib"
                  if [ -L "$rustlib" ]; then
                    rustlib=$(readlink -f "$rustlib")
                  fi
                  if [ ! -d "$rustlib" ]; then
                    echo "official-dist-1.101.0-clippy-sysroot: lib/rustlib missing or not a directory under $sysroot" >&2
                    exit 1
                  fi
                  found=0
                  for f in "$rustlib"/x86_64-unknown-linux-gnu/lib/libstd-*.rlib; do
                    if [ -f "$f" ]; then
                      found=1
                      break
                    fi
                  done
                  if [ "$found" -eq 0 ]; then
                    echo "official-dist-1.101.0-clippy-sysroot: no x86_64-unknown-linux-gnu/lib/libstd-*.rlib under $rustlib" >&2
                    exit 1
                  fi
                  mkdir -p "$out"
                  echo ok > "$out/ok"
                ''
            else
              pkgs.writeText "official-dist-1.101.0-clippy-sysroot-skip" "skip";

          # Attr name cannot contain an unquoted 1.101.0 (Nix parses that as a float).
          # wrapRustcWith rustc plus overlay cargo. Unfixed bundled lld omits
          # liburcu from RUNPATH on host gnu.
          "official-dist-1.101.0-rustc-runpath" =
            if system == "x86_64-linux" then
              pkgs.runCommand "official-dist-1.101.0-rustc-runpath"
                {
                  nativeBuildInputs = [
                    pkgsRustFloor.rustc
                    pkgsRustFloor.cargo
                    pkgs.stdenv.cc
                    pkgs.patchelf
                    pkgs.binutils
                  ];
                  buildInputs = [ pkgs.liburcu ];
                }
                ''
                  set -eu
                  log="$PWD/runpath.log"
                  : > "$log"
                  liburcu="${pkgs.liburcu}"
                  echo "liburcu=$liburcu" >> "$log"
                  if ! command -v rustc >/dev/null; then
                    echo "official-dist-1.101.0-rustc-runpath: rustc missing from PATH" >&2
                    cat "$log" >&2
                    exit 1
                  fi
                  if ! command -v cargo >/dev/null; then
                    echo "official-dist-1.101.0-rustc-runpath: cargo missing from PATH" >&2
                    cat "$log" >&2
                    exit 1
                  fi
                  echo "rustc=$(command -v rustc)" >> "$log"
                  echo "cargo=$(command -v cargo)" >> "$log"
                  rustc -vV >> "$log" 2>&1
                  cargo -V >> "$log" 2>&1
                  for triple in x86_64-unknown-linux-musl wasm32-unknown-unknown aarch64-unknown-linux-gnu; do
                    echo "+ rustc --print cfg --target $triple" >> "$log"
                    if ! rustc --print cfg --target "$triple" >> "$log" 2>&1; then
                      echo "official-dist-1.101.0-rustc-runpath: rustc --print cfg --target $triple failed" >&2
                      cat "$log" >&2
                      exit 1
                    fi
                  done
                  printf '%s\n' \
                    '#[link(name = "urcu")]' \
                    'extern "C" {' \
                    '    fn urcu_memb_register_thread();' \
                    '}' \
                    'fn main() {' \
                    '    unsafe { urcu_memb_register_thread(); }' \
                    '}' \
                    > main.rs
                  echo "+ rustc -v --edition 2021 -L $liburcu/lib -o rustc-urcu-runpath main.rs" >> "$log"
                  if ! rustc -v --edition 2021 -L "$liburcu/lib" -o rustc-urcu-runpath main.rs >> "$log" 2>&1; then
                    echo "official-dist-1.101.0-rustc-runpath: rustc compile failed" >&2
                    cat "$log" >&2
                    exit 1
                  fi
                  mkdir -p probe/src
                  printf '%s\n' \
                    '[package]' \
                    'name = "urcu-runpath"' \
                    'version = "0.0.0"' \
                    'edition = "2021"' \
                    > probe/Cargo.toml
                  cp main.rs probe/src/main.rs
                  export CARGO_HOME="$PWD/cargo-home"
                  export CARGO_TARGET_DIR="$PWD/probe-target"
                  export RUSTFLAGS="-L $liburcu/lib"
                  mkdir -p "$CARGO_HOME"
                  echo "+ cargo build -v --offline --manifest-path probe/Cargo.toml" >> "$log"
                  if ! cargo build -v --offline --manifest-path probe/Cargo.toml >> "$log" 2>&1; then
                    echo "official-dist-1.101.0-rustc-runpath: cargo compile failed" >&2
                    cat "$log" >&2
                    exit 1
                  fi
                  cargo_bin="$CARGO_TARGET_DIR/debug/urcu-runpath"
                  inspect() {
                    name="$1"
                    bin="$2"
                    echo "=== $name bin=$bin ===" >> "$log"
                    echo "needed:" >> "$log"
                    patchelf --print-needed "$bin" >> "$log" 2>&1 || true
                    echo "rpath:" >> "$log"
                    patchelf --print-rpath "$bin" >> "$log" 2>&1 || true
                    echo "interpreter:" >> "$log"
                    patchelf --print-interpreter "$bin" >> "$log" 2>&1 || true
                    echo "readelf -d:" >> "$log"
                    readelf -d "$bin" >> "$log" 2>&1 || true
                    echo ".comment:" >> "$log"
                    readelf -p .comment "$bin" >> "$log" 2>&1 || true
                  }
                  inspect rustc rustc-urcu-runpath
                  inspect cargo "$cargo_bin"
                  fail=0
                  check_bin() {
                    name="$1"
                    bin="$2"
                    needed=$(patchelf --print-needed "$bin" 2>/dev/null || true)
                    rpath=$(patchelf --print-rpath "$bin" 2>/dev/null || true)
                    interp=$(patchelf --print-interpreter "$bin" 2>/dev/null || true)
                    case "$needed" in
                      *liburcu*) ;;
                      *)
                        echo "official-dist-1.101.0-rustc-runpath: $name NEEDED lacks liburcu" >> "$log"
                        fail=1
                        ;;
                    esac
                    case "$rpath" in
                      *"$liburcu"*) ;;
                      *)
                        echo "official-dist-1.101.0-rustc-runpath: $name RUNPATH missing liburcu store path ($liburcu); rpath=$rpath" >> "$log"
                        fail=1
                        ;;
                    esac
                    if [ "$interp" = "/lib64/ld-linux-x86-64.so.2" ]; then
                      echo "official-dist-1.101.0-rustc-runpath: $name interpreter is /lib64/ld-linux-x86-64.so.2" >> "$log"
                      fail=1
                    fi
                  }
                  check_bin rustc rustc-urcu-runpath
                  check_bin cargo "$cargo_bin"
                  cat "$log" >&2
                  if [ "$fail" -ne 0 ]; then
                    echo "official-dist-1.101.0-rustc-runpath: RUNPATH/NEEDED/interpreter contract failed" >&2
                    exit 1
                  fi
                  mkdir -p "$out"
                  echo ok > "$out/ok"
                ''
            else
              pkgs.writeText "official-dist-1.101.0-rustc-runpath-skip" "skip";

          # Package build (also in ci).
          management-ui = self.packages.${system}.management-ui;

          # Optional / heavy (not in ci aggregate).
          stalwart-mail-v1 = self.packages.${system}.stalwart-mail-v1;
          stalwart-migrate = self.packages.${system}.stalwart-migrate;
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
              # Match crane toolchain (official dist rustc 1.101.0 wrapRustcWith).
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
              echo "  nix build .#stalwart-mail   # release binary 0.16.27 (live)"
              echo "  nix build .#stalwart-mail-v1   # release binary 1.3.2 (cutover-target package)"
            '';
          };
        }
      );

      # Rust nixfmt-rs. Not (mkPkgs system).nixfmt: that attr is Haskell
      # pkgs.nixfmt, and the mail-host gcc.arch overlay must not build it.
      formatter = forAllSystems (system: nixfmt-rs.packages.${system}.default);
    };
}
