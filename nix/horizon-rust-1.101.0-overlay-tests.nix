# Dest-eval tests for horizon-rust-1.101.0 overlay compilers.
# wrap.version must be 1.101.0. wrap dest-eval GREEN or STOP.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file nix/horizon-rust-1.101.0-overlay-tests.nix
#
# Instantiate only. Do not nix build. Do not just deploy.
let
  pkgs0 = import ./mail-host-rust.nix { system = "x86_64-linux"; };
  pkgs = (import ./horizon-rust-1.101.0-overlay-test-shim.nix) pkgs0;
  wrap = pkgs.rustc;
  rustcSri = "sha256-5LAVy9LMir1Eq3npf4E+n2BTBp7xyzCTgp0vJeGmuu0=";
  rustStdSri = "sha256-YRTfkkWbASFEps3v13eVSTRKEVyxRdVVQaUcuncZs7Q=";
  cargoSri = "sha256-PjRdJ3NtP9hNoSX22QI8STvOqjqKbVAHyzmIoo+8og4=";
  rustfmtSri = "sha256-5+nmM29kq/tpMev4b+U/D1ozXZ+Dm34PjgpQrS6pjgU=";
  clippySri = "sha256-9cRRbC5p2VoQ7iED1yNHBlS5uKsXxJmCdzbfUimepA8=";
  rustcHash = pkgs.rustc-unwrapped.src.outputHash or "";
  rustStdHash = pkgs.rustc-unwrapped.rustStdSrc.outputHash or "";
  cargoHash = pkgs.cargo.src.outputHash or "";
  rustfmtHash = pkgs.rustfmt.src.outputHash or "";
  clippyHash = pkgs.clippy.src.outputHash or "";
in
if !(builtins.isFunction pkgs0.wrapRustcWith) then
  throw "horizon-rust-1.101.0-overlay-tests: wrapRustcWith is not a function"
else if wrap.version != "1.101.0" then
  throw ("horizon-rust-1.101.0-overlay-tests: wrap.version is not 1.101.0: " + wrap.version)
else if wrap.name != "rustc-wrapper-1.101.0" then
  throw ("horizon-rust-1.101.0-overlay-tests: wrap.name is not rustc-wrapper-1.101.0: " + wrap.name)
else if pkgs.rustc-unwrapped.version != "1.101.0" then
  throw (
    "horizon-rust-1.101.0-overlay-tests: rustc-unwrapped.version is not 1.101.0: "
    + pkgs.rustc-unwrapped.version
  )
else if pkgs.cargo.version != "1.101.0" then
  throw ("horizon-rust-1.101.0-overlay-tests: cargo.version is not 1.101.0: " + pkgs.cargo.version)
else if pkgs.clippy.version != "1.101.0" then
  throw ("horizon-rust-1.101.0-overlay-tests: clippy.version is not 1.101.0: " + pkgs.clippy.version)
else if pkgs.rustfmt.version != "1.101.0" then
  throw (
    "horizon-rust-1.101.0-overlay-tests: rustfmt.version is not 1.101.0: " + pkgs.rustfmt.version
  )
else if rustcHash != rustcSri then
  throw ("horizon-rust-1.101.0-overlay-tests: rustc src SRI is not dest convert: " + rustcHash)
else if rustStdHash != rustStdSri then
  throw ("horizon-rust-1.101.0-overlay-tests: rust-std src SRI is not dest convert: " + rustStdHash)
else if cargoHash != cargoSri then
  throw ("horizon-rust-1.101.0-overlay-tests: cargo src SRI is not dest convert: " + cargoHash)
else if rustfmtHash != rustfmtSri then
  throw ("horizon-rust-1.101.0-overlay-tests: rustfmt src SRI is not dest convert: " + rustfmtHash)
else if clippyHash != clippySri then
  throw ("horizon-rust-1.101.0-overlay-tests: clippy src SRI is not dest convert: " + clippyHash)
else
  "horizon-rust-1.101.0-overlay-tests-ok wrap.version="
  + wrap.version
  + " wrap.name="
  + wrap.name
  + " cargo.version="
  + pkgs.cargo.version
  + " clippy.version="
  + pkgs.clippy.version
  + " rustfmt.version="
  + pkgs.rustfmt.version
