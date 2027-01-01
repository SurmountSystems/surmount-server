# Dest-eval: horizon-rust-1.101.0 overlay wrap.version is 1.101.0.
# wrap dest-eval GREEN or STOP.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/horizon-rust-1.101.0-overlay-dest-eval.nix
#
# Instantiate only. Do not nix build. Do not just deploy.
let
  pkgs0 = import ../nix/mail-host-rust.nix { system = "x86_64-linux"; };
  overlay = import ../nix/horizon-rust-1.101.0-overlay.nix;
  pkgs = pkgs0.appendOverlays [ overlay ];
  wrap = pkgs.rustc;
  overlayText = builtins.readFile ../nix/horizon-rust-1.101.0-overlay.nix;
  cmakePathText = builtins.readFile ../nix/official-dist-rustc-1.101.0-cmake-path.nix;
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
in
if !(builtins.isFunction pkgs0.wrapRustcWith) then
  throw "horizon-rust-1.101.0-overlay-dest-eval: wrapRustcWith is not a function"
else if !hasInfix "official-dist-rustc-1.101.0.nix" overlayText then
  throw "horizon-rust-1.101.0-overlay-dest-eval: overlay does not call official-dist-rustc-1.101.0.nix"
else if !hasInfix "official-dist-cargo-1.101.0.nix" overlayText then
  throw "horizon-rust-1.101.0-overlay-dest-eval: overlay does not call official-dist-cargo-1.101.0.nix"
else if !hasInfix "official-dist-clippy-1.101.0.nix" overlayText then
  throw "horizon-rust-1.101.0-overlay-dest-eval: overlay does not call official-dist-clippy-1.101.0.nix"
else if !hasInfix "official-dist-rustfmt-1.101.0.nix" overlayText then
  throw "horizon-rust-1.101.0-overlay-dest-eval: overlay does not call official-dist-rustfmt-1.101.0.nix"
else if !hasInfix "wrapRustcWith" overlayText then
  throw "horizon-rust-1.101.0-overlay-dest-eval: overlay does not wrap via wrapRustcWith"
else if !hasInfix "official-dist-rustc-1.101.0-cmake-path.nix" overlayText then
  throw "horizon-rust-1.101.0-overlay-dest-eval: overlay does not put cmake on wrap PATH"
else if !hasInfix "wrapProgram" cmakePathText then
  throw "horizon-rust-1.101.0-overlay-dest-eval: cmake-path wrap must call wrapProgram"
else if !hasInfix "--prefix PATH" cmakePathText then
  throw "horizon-rust-1.101.0-overlay-dest-eval: cmake-path wrap must prefix PATH with cmake"
else if wrap.version != "1.101.0" then
  throw ("horizon-rust-1.101.0-overlay-dest-eval: wrap.version is not 1.101.0: " + wrap.version)
else if wrap.name != "rustc-wrapper-1.101.0" then
  throw (
    "horizon-rust-1.101.0-overlay-dest-eval: wrap.name is not rustc-wrapper-1.101.0: " + wrap.name
  )
else
  "horizon-rust-1.101.0-overlay-ok wrap.version=" + wrap.version + " wrap.name=" + wrap.name
