# Dest-eval: 1.101.0 official-dist files and overlay are the live floor
# identity. Store-path identity plus dest SRI. Does not require floor
# testdata (L3-A-floor write set).
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/rustc-floor-identity-1.101.0.nix
#
# Red sibling (must throw, non-zero):
#   nix --option builders '' --option max-jobs 0 eval --raw --file tests/rustc-floor-identity-1.99.1.nix
#
# Instantiate only. Do not nix build. Do not just deploy.
let
  id = import ./rustc-floor-identity-lib.nix;
  inherit (id) hasInfix classifiedViolations;
  rustcText = builtins.readFile ../nix/official-dist-rustc-1.101.0.nix;
  cargoText = builtins.readFile ../nix/official-dist-cargo-1.101.0.nix;
  clippyText = builtins.readFile ../nix/official-dist-clippy-1.101.0.nix;
  rustfmtText = builtins.readFile ../nix/official-dist-rustfmt-1.101.0.nix;
  overlayText = builtins.readFile ../nix/horizon-rust-1.101.0-overlay.nix;
  rustcSri = "sha256-5LAVy9LMir1Eq3npf4E+n2BTBp7xyzCTgp0vJeGmuu0=";
  rustStdSri = "sha256-YRTfkkWbASFEps3v13eVSTRKEVyxRdVVQaUcuncZs7Q=";
  cargoSri = "sha256-PjRdJ3NtP9hNoSX22QI8STvOqjqKbVAHyzmIoo+8og4=";
  rustfmtSri = "sha256-5+nmM29kq/tpMev4b+U/D1ozXZ+Dm34PjgpQrS6pjgU=";
  clippySri = "sha256-9cRRbC5p2VoQ7iED1yNHBlS5uKsXxJmCdzbfUimepA8=";
  pinRustc = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-rustc-1.101.0";
  pinCargo = "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-cargo-1.101.0";
  pinWrapper = "/nix/store/cccccccccccccccccccccccccccccccc-rustc-wrapper-1.101.0";
  allowedText = pinRustc + "\n" + pinCargo + "\n" + pinWrapper + "\n";
  greenText = allowedText;
  a1Text = "/nix/store/hcmgmryrfi3v619wgr7kcydxc3nvlnr0-rustc-1.99.1\n";
  oldText = "/nix/store/dddddddddddddddddddddddddddddddd-rustc-1.100.1\n";
  greenHits = classifiedViolations greenText allowedText;
  a1Hits = classifiedViolations a1Text allowedText;
  oldHits = classifiedViolations oldText allowedText;
  red99 = builtins.tryEval (import ./rustc-floor-identity-1.99.1.nix);
in
if !hasInfix rustcSri rustcText then
  throw "rustc-floor-identity-1.101.0: official-dist-rustc missing dest rustc SRI"
else if !hasInfix rustStdSri rustcText then
  throw "rustc-floor-identity-1.101.0: official-dist-rustc missing dest rust-std SRI"
else if !hasInfix cargoSri cargoText then
  throw "rustc-floor-identity-1.101.0: official-dist-cargo missing dest cargo SRI"
else if !hasInfix clippySri clippyText then
  throw "rustc-floor-identity-1.101.0: official-dist-clippy missing dest clippy SRI"
else if !hasInfix rustfmtSri rustfmtText then
  throw "rustc-floor-identity-1.101.0: official-dist-rustfmt missing dest rustfmt SRI"
else if !hasInfix rustcSri rustfmtText then
  throw "rustc-floor-identity-1.101.0: official-dist-rustfmt missing dest rustc lib SRI"
else if !hasInfix rustcSri clippyText then
  throw "rustc-floor-identity-1.101.0: official-dist-clippy missing dest rustc lib SRI"
else if !hasInfix "wrapRustcWith" overlayText then
  throw "rustc-floor-identity-1.101.0: overlay does not wrap via wrapRustcWith"
else if !hasInfix "official-dist-rustc-1.101.0.nix" overlayText then
  throw "rustc-floor-identity-1.101.0: overlay does not call official-dist-rustc-1.101.0.nix"
else if greenHits != [ ] then
  throw (
    "rustc-floor-identity-1.101.0: 1.101.0 pin listing must pass store-path identity: "
    + builtins.concatStringsSep " " greenHits
  )
else if a1Hits == [ ] then
  throw "rustc-floor-identity-1.101.0: 1.99.1 rustc must fail store-path identity"
else if oldHits == [ ] then
  throw "rustc-floor-identity-1.101.0: 1.100.1 rustc must fail store-path identity"
else if red99.success then
  throw "rustc-floor-identity-1.101.0: rustc-floor-identity-1.99.1.nix must throw"
else
  "rustc-floor-identity-1.101.0-ok wrapRustcWith official-dist rustc="
  + rustcSri
  + " cargo="
  + cargoSri
