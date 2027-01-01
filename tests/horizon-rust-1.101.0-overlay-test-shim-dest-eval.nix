# Dest-eval: horizon-rust-1.101.0 overlay test shim wrap.version is 1.101.0.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/horizon-rust-1.101.0-overlay-test-shim-dest-eval.nix
#
# Instantiate only. Do not nix build. Do not just deploy.
let
  pkgs0 = import ../nix/mail-host-rust.nix { system = "x86_64-linux"; };
  shim = import ../nix/horizon-rust-1.101.0-overlay-test-shim.nix;
  pkgs = shim pkgs0;
  wrap = pkgs.rustc;
in
if wrap.version != "1.101.0" then
  throw (
    "horizon-rust-1.101.0-overlay-test-shim-dest-eval: wrap.version is not 1.101.0: " + wrap.version
  )
else if wrap.name != "rustc-wrapper-1.101.0" then
  throw (
    "horizon-rust-1.101.0-overlay-test-shim-dest-eval: wrap.name is not rustc-wrapper-1.101.0: "
    + wrap.name
  )
else
  "horizon-rust-1.101.0-overlay-test-shim-ok wrap.version=" + wrap.version + " wrap.name=" + wrap.name
