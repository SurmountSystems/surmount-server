# Splora git pin the systems status surface must observe.
# The management UI unit exports environment. Host status and the
# systems dashboard read that same string. The locked flake input rev
# has to match expected or this file throws.
#
# Heartwood spec 7.5: Splora rustc is official dist 1.101.0 wrapRustcWith,
# not nixpkgs-rust rustc. Do not unify those inputs. wrap.drvPath must
# equal the mail-host official-dist wrap (mail-host-rust wrapRustcWith of
# official-dist-rustc-1.101.0.nix) and must not equal unoverlaid
# nixpkgs-rust rustc (90fcc98 rustc 1.100.1).
#
# Dest-eval (instantiate only; dest client 0):
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file nix/splora-pin-status.nix --apply 'x: x.destEval'
#
# Quote rustc --version from wrapRustc after dest-eval is green. That
# realize is dest daemon jobs, not dest-eval client 0. This attrset has
# __functor, so nix build --file wrapRustc applies wrapRustc as the
# functor argument. Realize with --expr:
#
#   nix --option builders '' build --impure --expr '(import ./nix/splora-pin-status.nix).wrapRustc' --out-link /tmp/t9-splora-wrap-rustc
#   /tmp/t9-splora-wrap-rustc/bin/rustc --version
#
# Import as { lib, sploraRev } from management-ui and tests/splora-package.nix.
# Do not just deploy.
let
  expected = "79e0cae72e6e3d709465929c04866575f0acdd6e";
  expectedRustc = "1.101.0";
  expectedWrapName = "rustc-wrapper-1.101.0";
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
  toolchainText = builtins.readFile ./splora-toolchain.nix;

  # Heartwood spec 7.5 named pin: upgrade the Splora toolchain from the
  # leftover nixpkgs-rust 1.100.1 compiler to official dist rustc 1.101.0
  # wrapRustcWith. Source identity is fail-closed before wrap.version.
  splora_rustc_official_dist_wrap_source =
    hasInfix "official-dist-rustc-1.101.0.nix" toolchainText
    && hasInfix "wrapRustcWith" toolchainText
    && hasInfix expectedWrapName toolchainText
    && hasInfix expectedRustc toolchainText
    && !hasInfix "nixpkgs-rust rustc 1.100.1" toolchainText;

  sourceThrow = "splora_rustc_official_dist_wrap: nix/splora-toolchain.nix must pin official dist rustc 1.101.0 wrapRustcWith (Heartwood spec 7.5)";

  pkgsRustMail = import ./mail-host-rust.nix { system = "x86_64-linux"; };
  unoverlaidRustc = pkgsRustMail.rustc;
  mailHostWrap =
    let
      rustc-unwrapped = pkgsRustMail.callPackage ./official-dist-rustc-1.101.0.nix { };
    in
    pkgsRustMail.wrapRustcWith { inherit rustc-unwrapped; };

  wrapRustc =
    let
      wired = import ./splora-toolchain.nix {
        lib = pkgsRustMail.lib;
        pkgsRust = pkgsRustMail;
        sploraInput = null;
        system = "x86_64-linux";
      };
    in
    wired.toolchain.passthru.rustc;

  destEval =
    if !splora_rustc_official_dist_wrap_source then
      throw sourceThrow
    else if !(builtins.isFunction pkgsRustMail.wrapRustcWith) then
      throw "splora_rustc_official_dist_wrap: wrapRustcWith is not a function"
    else if wrapRustc.version != expectedRustc then
      throw ("splora_rustc_official_dist_wrap: wrap.version is not 1.101.0: " + wrapRustc.version)
    else if wrapRustc.name != expectedWrapName then
      throw (
        "splora_rustc_official_dist_wrap: wrap.name is not rustc-wrapper-1.101.0: " + wrapRustc.name
      )
    else if wrapRustc.drvPath == unoverlaidRustc.drvPath then
      throw "splora_rustc_official_dist_wrap: wrap is unoverlaid nixpkgs-rust rustc"
    else if wrapRustc.drvPath != mailHostWrap.drvPath then
      throw (
        "splora_rustc_official_dist_wrap: wrap.drvPath is not mail-host official-dist wrap.drvPath: splora="
        + wrapRustc.drvPath
        + " mail-host="
        + mailHostWrap.drvPath
      )
    else
      "splora_rustc_official_dist_wrap-ok wrap.version="
      + wrapRustc.version
      + " wrap.name="
      + wrapRustc.name
      + " rev="
      + expected;
in
{
  inherit destEval wrapRustc;

  __functor =
    _:
    { lib, sploraRev }:
    if !lib.isString sploraRev || sploraRev != expected then
      throw "splora status pin is ${toString sploraRev}, expected ${expected}"
    else if !splora_rustc_official_dist_wrap_source then
      throw sourceThrow
    else
      {
        rev = sploraRev;
        environment = "SURMOUNT_SPLORA_REV=${sploraRev}";
        rustcVersion = expectedRustc;
        wrapName = expectedWrapName;
      };
}
