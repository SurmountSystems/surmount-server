# Eval-only contracts for Surmount arti-onion-service package expression.
# Does not build arti (no network Tor, no cargo compile). Proves version pin,
# feature list, and capability passthru are wired on the derivation attrset.
#
# Full module startDaemon path: tests/module-eval.nix (fake packages).
# Call from flake: import ./tests/arti-onion-package.nix {
#   inherit pkgs lib rustPlatform artiUnstable;
# }
# rustPlatform is required. A missing argument must not select
# mail-host pkgs.rustPlatform (nixos-26.05 rustc 1.95.0).
# The flake passes mkArtiRustPlatform (nixpkgs-rust rustc 1.100.0).

{
  pkgs,
  lib,
  rustPlatform ? throw "tests/arti-onion-package.nix: rustPlatform is required. Pass nixpkgs-rust mkArtiRustPlatform (rustc 1.100.0). Do not default to pkgs.rustPlatform (mail-host rustc 1.95.0).",
  artiUnstable,
}:
let
  pkg = pkgs.callPackage ../nix/packages/arti-onion-service.nix {
    inherit rustPlatform artiUnstable;
  };

  buildFeatures = pkg.cargoBuildFeatures or pkg.buildFeatures or [ ];
  checkFeatures = pkg.cargoCheckFeatures or pkg.checkFeatures or [ ];
  passthruFeatures = pkg.passthru.onionServiceFeatures or [ ];

  capable =
    (pkg.passthru.surmountOnionServiceCapable or false) || (pkg.surmountOnionServiceCapable or false);

  metaText = ''
    ${pkg.meta.description or ""}
    ${pkg.meta.longDescription or ""}
  '';

  noKeyMaterial =
    s:
    !(
      lib.hasInfix "BEGIN PRIVATE" s
      || lib.hasInfix "PRIVATE KEY" s
      || lib.hasInfix "hs_ed25519_secret_key" s
      || lib.hasInfix "BEGIN OPENSSH" s
    );

  # Named contract: Surmount owns current upstream Arti (not nixpkgs 1.4.2 lag).
  # Exact pin is the package binding in arti-onion-service.nix (2.9.0).
  t0 =
    assert pkg.version == "2.9.0";
    assert !(lib.hasPrefix "1.4" pkg.version);
    "t0-version-2.9.0-ok";

  t1 =
    assert builtins.elem "onion-service-service" buildFeatures;
    assert builtins.elem "onion-service-service" checkFeatures;
    "t1-onion-service-feature-ok";

  # Match nix/packages/arti-onion-service.nix onionServiceFeatures (spec 4.3).
  expectedFeatures = [
    "onion-service-service"
    "hs-pow-full"
    "restricted-discovery"
    "onion-service-client"
    "hsc"
    "keymgr"
  ];
  t1b =
    assert builtins.elem "hs-pow-full" buildFeatures;
    assert builtins.elem "hs-pow-full" checkFeatures;
    assert builtins.elem "restricted-discovery" buildFeatures;
    assert builtins.elem "restricted-discovery" checkFeatures;
    assert buildFeatures == expectedFeatures;
    assert checkFeatures == expectedFeatures;
    "t1b-hs-pow-full-feature-ok";

  t2 =
    assert capable;
    "t2-capable-passthru-ok";

  t3 =
    assert pkg.pname == "arti-onion-service";
    "t3-distinct-pname-ok";

  t4 =
    assert noKeyMaterial metaText;
    "t4-no-key-material-in-meta-ok";

  t5 =
    # Stock pkgs.arti must not claim Surmount capability.
    assert !((pkgs.arti.passthru.surmountOnionServiceCapable or false));
    assert !((pkgs.arti.surmountOnionServiceCapable or false));
    "t5-stock-arti-not-capable-ok";

  t6 =
    assert builtins.elem "onion-service-service" passthruFeatures;
    assert builtins.elem "hs-pow-full" passthruFeatures;
    assert passthruFeatures == buildFeatures;
    "t6-passthru-onion-service-features-ok";

  # Module gate for enable_pow (modules/arti-hidden-service.nix).
  t6b =
    assert (pkg.passthru.surmountHsPowFull or false);
    assert !((pkgs.arti.passthru.surmountHsPowFull or false));
    "t6b-hs-pow-full-claim-ok";

  # Named contract: Surmount owns GitLab-source packaging for arti 2.9.0
  # with this prefetched cargoHash. Reject the old missing-hash mode.
  # Not a silent return to feature-only overrideAttrs of host nixpkgs 1.4.x.
  packaging = pkg.passthru.surmountArtiPackaging or { };
  expectedCargoHash = "sha256-hlB0N4mU5xeIcYjAuScgXMlQ283sr7nLUvmgWBM8Ji0=";
  t7 =
    assert (packaging.mode or null) != "gitlab-source-cargoHash-missing";
    assert (packaging.mode or null) == "gitlab-source-cargoHash-set";
    assert (pkg.cargoHash or null) == expectedCargoHash;
    assert lib.hasInfix expectedCargoHash (packaging.reason or "");
    assert lib.hasInfix "missing-hash throw is gone" (packaging.reason or "");
    assert packaging.upstreamTag or null == "arti-v${pkg.version}";
    "t7-packaging-provenance-ok";

  results = [
    t0
    t1
    t1b
    t2
    t3
    t4
    t5
    t6
    t6b
    t7
  ];
in
{
  inherit results;
  ok = results;
}
