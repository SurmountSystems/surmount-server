# Dest-contract: mail-host rustc/cargo stay hydra-built 1.100.1 from
# nixpkgs-rust 90fcc98f. sqlite checkPhase stays on, walsetlk only
# excluded, 32 jobs. Mail-host overlay must not import
# horizon-substitutable-cargo.nix or crane-rust.nix. Do not apply
# glibc-2.44-overlay.nix.
#
#   nix --option builders '' --option max-jobs 0 --option require-sigs true \
#     eval --impure --raw --file tests/mail-host-rustc-sqlite-overlay.nix
#
# Instantiate only. Do not nix build. Do not just deploy. Do not
# just deploy-dry-run. Do not vendor --store.
let
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
  overlayText = builtins.readFile ../nix/overlays.nix;
  sqliteText = builtins.readFile ../nix/sqlite-walsetlk-check-overlay.nix;
  mailHostRustText = builtins.readFile ../nix/mail-host-rust.nix;
  mailHostOverlaysText = builtins.readFile ../nix/mail-host-overlays.nix;
  rustPkgs = import ../nix/mail-host-rust.nix { system = "x86_64-linux"; };
  rustcVersion = rustPkgs.rustc.version;
  cargoVersion = rustPkgs.cargo.version;
  rustcOut = builtins.unsafeDiscardStringContext (toString rustPkgs.rustc.outPath);
  cargoOut = builtins.unsafeDiscardStringContext (toString rustPkgs.cargo.outPath);
  unwrappedOut = builtins.unsafeDiscardStringContext (toString rustPkgs.rustc-unwrapped.outPath);
in
if hasInfix "import ./horizon-substitutable-cargo.nix" overlayText then
  throw "mail-host overlay must not import nix/horizon-substitutable-cargo.nix"
else if hasInfix "import ./crane-rust.nix" overlayText then
  throw "mail-host overlay must not import nix/crane-rust.nix"
else if hasInfix "import ./glibc-2.44-overlay.nix" mailHostOverlaysText then
  throw "mail-host overlay list must not apply nix/glibc-2.44-overlay.nix"
else if !hasInfix "rustc = mailHostRust.rustc" overlayText then
  throw "mail-host overlay must set rustc = mailHostRust.rustc"
else if !hasInfix "cargo = mailHostRust.cargo" overlayText then
  throw "mail-host overlay must set cargo = mailHostRust.cargo"
else if !hasInfix "rustc-wrapper = mailHostRust.rustc" overlayText then
  throw "mail-host overlay must set rustc-wrapper = mailHostRust.rustc"
else if !hasInfix "buildPackages = prev.buildPackages //" overlayText then
  throw "mail-host overlay must overlay buildPackages rustc/cargo/wrapper"
else if !hasInfix "90fcc98f209dfeaaa598e945beb07f767fb5a383" mailHostRustText then
  throw "mail-host-rust.nix must pin nixpkgs-rust 90fcc98f"
else if rustcVersion != "1.100.1" then
  throw ("mail-host rustc.version is not 1.100.1: " + rustcVersion)
else if cargoVersion != "1.100.1" then
  throw ("mail-host cargo.version is not 1.100.1: " + cargoVersion)
else if !hasInfix "ywxxzd1zl84wg35v1lxgjxs4s2crlybg" rustcOut then
  throw ("mail-host rustc wrapper outPath is not hydra ywxxzd1: " + rustcOut)
else if !hasInfix "mpcsl3zr3kw505f944scjkcsaykybhpy" unwrappedOut then
  throw ("mail-host rustc-unwrapped outPath is not hydra mpcsl3zr: " + unwrappedOut)
else if !hasInfix "4w7i8bjhf4kmfbf54ll9ch42gzyjw962" cargoOut then
  throw ("mail-host cargo outPath is not nixpkgs-rust 4w7i8bjh: " + cargoOut)
else if !hasInfix "doCheck = true" sqliteText then
  throw "sqlite overlay must set doCheck = true"
else if hasInfix "doCheck = false" sqliteText then
  throw "sqlite overlay must not set package-wide doCheck = false"
else if !hasInfix "~walsetlk" sqliteText then
  throw "sqlite overlay must exclude only walsetlk"
else if !hasInfix "NJOB = \"32\"" sqliteText then
  throw "sqlite overlay must set NJOB=32"
else
  "mail-host-rustc-sqlite-overlay-ok rustc=" + rustcOut + " cargo=" + cargoOut
