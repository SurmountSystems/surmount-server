# Surmount-owned Arti with onion-service-service (hidden service publish),
# hs-pow-full (onion service proof-of-work), restricted-discovery, onion-service-client,
# hsc, and keymgr.
#
# Why not stock pkgs.arti from the host nixpkgs channel?
#   Quoted a349d4b3 pkgs.arti.version is 2.9.0 with buildFeatures = [ "full" ].
#   That is not onion-service-service and hs-pow-full by name. Keep this
#   package until a quoted eval shows those two features on stock pkgs.arti.
#   Greenfield Surmount still owns the HS publish plus PoW surface.
#
# Why not only overrideAttrs on host pkgs.arti?
#   Feature-only overrides inherit the channel feature set. This expression
#   owns the upstream tag (arti-v2.9.0), onion-service-service, hs-pow-full,
#   restricted-discovery, onion-service-client, hsc, keymgr, and Surmount
#   capability passthru.
#
# Why source build (not binary FOD like Stalwart)?
#   Tor Project does not publish multi-arch Arti release binaries comparable
#   to Stalwart's GitHub release tarballs. Official path is cargo from the
#   GitLab monorepo (tag arti-vX.Y.Z).
#
# Vendor / crates.io:
#   fetch-cargo-vendor against crates.io returned HTTP 403 from this
#   environment (same class of failure that forced Stalwart to release-binary
#   FODs). nix eval on nixpkgs-rust 981724d1e07192596b94a2dcd4bd3c30139cc508
#   printed pkgs.arti.version 2.9.0 with buildFeatures ["full"] only.
#   Do not set cargoDeps to that tree. cargoHash for arti-v2.9.0 is
#   sha256-hlB0N4mU5xeIcYjAuScgXMlQ283sr7nLUvmgWBM8Ji0= (commit 61d1909). The missing-hash
#   throw is gone. Do not pretend that vendor tree matches this source.
#
# Toolchain:
#   crates/arti/Cargo.toml in the arti-v2.9.0 tree sets rust-version = "1.92".
#   Older host channels had rustc < 1.91 and rustPackages_* tops out at 1.89.
#   The flake passes a rustPlatform whose rustc/cargo meet MSRV (from the
#   nixpkgs-rust input), without rebasing the whole host OS channel.
#
# Features: onion-service-service on the arti binary (HS publish / tor-hsrproxy)
#   and hs-pow-full (onion service proof-of-work, Equi-X). Without hs-pow-full,
#   arti-v2.9.0 crates/tor-hsservice/src/config.rs rejects enable_pow = true
#   with NoCompileTimeSupport, so the module's PoW stanzas need this feature.
#   Upstream marks hs-pow-full __is_experimental (crates/arti/Cargo.toml).
#   restricted-discovery is the published 2.9.0 feature
#   ["tor-hsservice/restricted-discovery"] (no longer experimental on this tag).
#   onion-service-client, hsc, and keymgr are required for restricted-discovery
#   client daemons and `arti hsc` with `--generate no`. hsc remains
#   experimental on this tag. keymgr is a no-op flag on 2.9.0 and is still
#   listed because spec 4.3 names it. vanguards is already a default feature of the
#   arti binary and buildFeatures adds to the default set, so it needs no
#   entry here. Prefer these lean features over nixpkgs-unstable `full`.
#   Counter Galois Onion is always on since 2.6.0, so this package does not pass
#   that flag and does not use full.
#
# Identity: nix/patches/arti-require-existing-identity.patch makes launch fail
#   closed when SURMOUNT_ARTI_REQUIRE_EXISTING_IDENTITY=1 if KS_hs_id or the
#   matching KP_hs_id is missing or inconsistent. Units set that variable.
#   Short-lived descriptor keys still generate. Never mint a missing identity.
#
# Never put HS private keys in this expression or the repo.
# Live Tor publish still requires operator host keys + network verify (residual).
#
# Bump procedure:
#   1. Set the single `version` binding below to "X.Y.Z" (GitLab tag
#      arti-vX.Y.Z). The drv version and the src tag both use that binding.
#   2. Prefetch cargoHash for this tag. Do not reuse nixpkgs pkgs.arti cargoDeps.
#   3. Refresh src hash (nix build until got: hash, or prefetch).
#   4. Confirm MSRV still met by nixpkgs-rust rustc.
#   5. Re-read upstream CHANGELOG / example config for TOML shape drift.
#   6. Keep passthru.surmountOnionServiceCapable = true and
#      passthru.surmountRestrictedDiscovery = true.
#   7. Keep nix/patches/arti-require-existing-identity.patch applied.
#
# Modelled on nixpkgs pkgs/by-name/ar/arti/package.nix (2.7.0 shape). Source
# tag is now arti-v2.9.0.
# buildAndTestSubdir, tokio-util postPatch, ARTI_FS_DISABLE_PERMISSION_CHECKS)
# with Surmount pname, lean HS feature, and capability passthru.
#
# Upstream: https://gitlab.torproject.org/tpo/core/arti
# Research: docs/research/arti-and-secrets-manager.md
# Version audit: docs/research/version-audit.md

{
  lib,
  stdenv,
  rustPlatform,
  fetchFromGitLab,
  pkg-config,
  sqlite,
  openssl,
  zstd,
  versionCheckHook,
  # Still passed by the flake. Not a cargoDeps source for 2.9.0.
  artiUnstable,
}:

let
  # Single source of truth for pin, drv version, and GitLab tag.
  version = "2.9.0";

  # One list for buildFeatures, checkFeatures and the passthru claim.
  # Spec 4.3: restricted-discovery, onion-service-client, hsc, and keymgr.
  # arti-v2.9.0 crates/arti/Cargo.toml: restricted-discovery =
  # ["tor-hsservice/restricted-discovery"] (stable on this tag).
  # onion-service-client is also a default feature; hsc stays experimental;
  # keymgr is a no-op flag kept because the spec names it.
  # onion-service-cli-extra is required alongside hsc on 2.9.0 because
  # cli_tests crate::util and the hsc ctor-migrate subcommand are gated on it.
  onionServiceFeatures = [
    "onion-service-service"
    "hs-pow-full"
    "restricted-discovery"
    "onion-service-client"
    "hsc"
    "keymgr"
    "onion-service-cli-extra"
  ];
in
assert lib.assertMsg (
  artiUnstable != null
) "arti-onion-service: artiUnstable is passed by the flake; it is not cargoDeps for ${version}";

rustPlatform.buildRustPackage (finalAttrs: {
  pname = "arti-onion-service";
  inherit version;

  src = fetchFromGitLab {
    domain = "gitlab.torproject.org";
    group = "tpo";
    owner = "core";
    repo = "arti";
    tag = "arti-v${finalAttrs.version}";
    # Fixed-output hash of the arti-v2.9.0 GitLab source (commit 61d1909).
    hash = "sha256-mU4GdpMu1qNf29Ntbii0rXDmOSXtETOji7GPvlKAu0Q=";
  };

  # Fail closed when SURMOUNT_ARTI_REQUIRE_EXISTING_IDENTITY=1 if KS_hs_id
  # or matching KP_hs_id is missing or inconsistent. Units set that variable.
  # Short-lived descriptor keys still generate.
  patches = [
    ../patches/arti-require-existing-identity.patch
  ];

  # Working around a bug in cargo that appears with cargo-auditable, see
  # https://github.com/rust-secure-code/cargo-auditable/issues/124.
  # cargo-auditable 0.7.7 forwards arti's enabled feature names unqualified
  # across the workspace when it runs cargo metadata: arti hsc ->
  # experimental-api -> visibility. equix 0.8.2 hides its optional visibility
  # dependency behind "dep:visibility", so it has no visibility feature and
  # cargo metadata fails. Adding an empty `visibility = []` feature under
  # [features] in crates/equix/Cargo.toml lets cargo metadata accept the name
  # without enabling equix's visibility dependency or bucket-array. Audit of
  # all 74 Arti crates found equix is the only collision.
  postPatch = ''
    substituteInPlace crates/arti/Cargo.toml \
      --replace-fail '"http"' '"dep:http"' \
      --replace-fail '"tokio-util"' '"dep:tokio-util"' \
      --replace-fail '"opentelemetry-appender-tracing",' ""
    substituteInPlace crates/equix/Cargo.toml \
      --replace-fail \
        ${lib.escapeShellArg "\n[features]\n"} \
        ${lib.escapeShellArg "\n[features]\nvisibility = []\n"}
  '';

  buildAndTestSubdir = "crates/arti";

  # Host-channel pkgs.arti on a349d4b3 is 2.9.0 with buildFeatures ["full"]
  # only. That is not onion-service-service and hs-pow-full. Keep this
  # package. Do not point cargoDeps at stock pkgs.arti.
  cargoHash = "sha256-hlB0N4mU5xeIcYjAuScgXMlQ283sr7nLUvmgWBM8Ji0=";

  nativeBuildInputs = lib.optionals stdenv.hostPlatform.isLinux [ pkg-config ];

  buildInputs = [
    sqlite
    zstd
  ]
  ++ lib.optionals stdenv.hostPlatform.isLinux [ openssl ];

  # Lean HS publish surface plus PoW (not nixpkgs-unstable `full`).
  # buildRustPackage maps buildFeatures -> cargoBuildFeatures on the drv.
  buildFeatures = onionServiceFeatures;
  checkFeatures = onionServiceFeatures;

  checkFlags = [
    # problematic test that hangs the build (still skipped on 2.9.0)
    "--skip=reload_cfg::test::watch_single_file"
  ];

  # CLI tests validate FS/runtime hardening and break in the Nix sandbox.
  # Does NOT affect downstream users of the installed binary.
  env.ARTI_FS_DISABLE_PERMISSION_CHECKS = 1;

  nativeInstallCheckInputs = [ versionCheckHook ];
  doInstallCheck = true;
  # Binary is still `arti` (upstream mainProgram); pname is Surmount-distinct.
  versionCheckProgram = "${placeholder "out"}/bin/arti";
  versionCheckProgramArg = "--version";

  passthru = {
    # Module fail-closed gate: only this Surmount package claims capability.
    # Stock pkgs.arti must not set this. Operators who point package at stock
    # arti must set packageIsOnionServiceCapable manually (documented footgun).
    surmountOnionServiceCapable = true;
    inherit onionServiceFeatures;
    # Module gate for enable_pow: only a binary built with hs-pow-full accepts
    # it (see Features above).
    surmountHsPowFull = true;
    # Module gate for restricted services (spec 4.3). Stock pkgs.arti must
    # not set this. Evaluation fails if a restricted service is enabled and
    # this passthrough is absent.
    surmountRestrictedDiscovery = true;
    # Honest packaging provenance for audits.
    surmountArtiPackaging = {
      mode = "gitlab-source-cargoHash-set";
      upstreamTag = "arti-v${finalAttrs.version}";
      reason = "arti 2.9.0 cargoHash is sha256-hlB0N4mU5xeIcYjAuScgXMlQ283sr7nLUvmgWBM8Ji0=; the missing-hash throw is gone; nixpkgs-rust arti cargoDeps is not this source";
    };
  };

  meta = {
    description = "Arti with onion-service-service, hs-pow-full, and restricted-discovery (Surmount HS publish package)";
    longDescription = ''
      Surmount-owned build of upstream Arti ${finalAttrs.version} from Tor
      Project GitLab (tag arti-v${finalAttrs.version}), with cargo feature
      onion-service-service so `arti proxy` can publish Tor onion/hidden
      services (tor-hsrproxy path), hs-pow-full so onion services can
      require proof-of-work under load, and restricted-discovery plus
      onion-service-client, hsc, and keymgr for authorized-client onions
      and `arti hsc` with `--generate no`. Launch fails closed when
      SURMOUNT_ARTI_REQUIRE_EXISTING_IDENTITY=1 if the identity is missing.
      Distinct from stock pkgs.arti (client-default and often
      channel-lagged). Pair with Surmount module option
      packageIsOnionServiceCapable (auto when this package is selected
      via passthru.surmountOnionServiceCapable). Never contains HS private keys.
    '';
    mainProgram = "arti";
    homepage = "https://arti.torproject.org/";
    changelog = "https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v${finalAttrs.version}/CHANGELOG.md";
    license = with lib.licenses; [
      asl20
      mit
    ];
  };
})
