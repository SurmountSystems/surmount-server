# Red dest-eval: a fixture closure that includes 1.99.1 rustc/cargo
# store paths must throw. Store-path identity, not version strings.
# 1.101.0 is the live floor. This file stays the 1.99.1 identity throw.
#
#   nix --option builders '' --option max-jobs 0 eval --raw --file tests/rustc-floor-identity-1.99.1.nix
#
# Expected: non-zero. Do not nix build. Do not just deploy.
let
  id = import ./rustc-floor-identity-lib.nix;
  listing = builtins.readFile ../crates/surmount-rustc-floor-check/testdata/a1-jyzy9hc-1.99.1.txt;
  allowed = builtins.readFile ../crates/surmount-rustc-floor-check/testdata/allowed-1.100.1.txt;
  hits = id.classifiedViolations listing allowed;
  a1Rustc = "/nix/store/hcmgmryrfi3v619wgr7kcydxc3nvlnr0-rustc-1.99.1";
  a1Cargo = "/nix/store/qcvz2m54clyc8ay5p072yaks19wyq9hw-cargo-1.99.1";
  a1Wrapper = "/nix/store/7ab7f0igrr7w2qj5j1kgfcql2xmzkrxg-rustc-wrapper-1.99.1";
in
if hits == [ ] then
  throw "rustc-floor-identity-1.99.1: 1.99.1 fixture must not pass store-path identity"
else
  throw (
    "rustc-floor-identity-1.99.1: listing is not the pinned store-path identity: "
    + a1Rustc
    + " "
    + a1Cargo
    + " "
    + a1Wrapper
    + " hits="
    + builtins.concatStringsSep " " hits
  )
