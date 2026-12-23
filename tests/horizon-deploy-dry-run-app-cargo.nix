# Dest-contract: horizon wrap cargo is official-dist 1.100.1.
# Refuse host-channel 1.99.1 (A1 wrap PATH leak), unsigned nixpkgs-rust
# cargo 4w7i8bjh (hydra 404), from-source dzcqnhga, and python3-*-env.drv.
# Official-dist cargo is named cargo-1.100.1; that name is required.
# mkPkgsBare must NOT apply nix/horizon-rust-1.100.1-overlay.nix.
# Wrap PATH cargo stays official-dist 1.100.1 (crane-rust / rust-toolchain
# / pkgsRust). Overlay file stays on disk. Mail-host overlay is separate.
#
#   nix --option builders '' --option max-jobs 0 eval --impure --raw --expr 'import ./tests/horizon-deploy-dry-run-app-cargo.nix {}'
#
# Instantiate only. Do not nix build. Do not just deploy. Do not
# just deploy-dry-run. Do not vendor --store.
{
  flake ? builtins.getFlake (toString ./..),
}:
let
  id = import ./rustc-floor-identity-lib.nix;
  inherit (id) hasInfix afterFirst beforeFirst;

  system = "x86_64-linux";
  pkg = flake.packages.${system}.surmount-deploy-host;
  app = flake.apps.${system}."deploy-dry-run";
  cargo = pkg.horizonCargo or (throw "surmount-deploy-host passthru.horizonCargo missing");
  cargoOut = builtins.unsafeDiscardStringContext (toString cargo.outPath);
  cargoName = cargo.name or "";
  cargoVersion = cargo.version or "";
  # Pure dest-eval cannot readFile a store .drv. Flatten drvPath, context,
  # and drvAttrs strings (PATH, args, input drv names).
  flattenText =
    v:
    if builtins.isString v then
      [ (builtins.unsafeDiscardStringContext v) ]
    else if builtins.isList v then
      builtins.concatMap flattenText v
    else if builtins.isAttrs v && v ? drvPath then
      [ (builtins.unsafeDiscardStringContext (toString v.drvPath)) ]
    else
      [ ];
  drvText =
    drv:
    builtins.concatStringsSep " " (
      [ (builtins.unsafeDiscardStringContext (toString drv.drvPath)) ]
      ++ flattenText (builtins.attrValues (drv.drvAttrs or { }))
      ++ builtins.attrNames (builtins.getContext (toString drv.drvPath))
    );
  wrapDrv = drvText pkg;
  unwrapped = pkg.unwrapped or (throw "surmount-deploy-host passthru.unwrapped missing");
  unwrappedDrv = drvText unwrapped;
  craneText = builtins.readFile ../nix/crane-rust.nix;
  wrapText = builtins.readFile ../nix/packages/surmount-deploy-host.nix;
  helperText = builtins.readFile ../nix/horizon-substitutable-cargo.nix;
  appsText = builtins.readFile ../nix/just-recipe-apps.nix;
  justText = builtins.readFile ../justfile;
  flakeText = builtins.readFile ../flake.nix;
  overlayText = builtins.readFile ../nix/horizon-rust-1.100.1-overlay.nix;
  mkPkgsBareBody = beforeFirst "mkPatchedDeployRs" (afterFirst "mkPkgsBare =" flakeText);
  pkgsRust = import flake.inputs.nixpkgs-rust { inherit system; };
  overlayOnDisk = import flake.inputs.nixpkgs {
    inherit system;
    overlays = [ (import ../nix/horizon-rust-1.100.1-overlay.nix) ];
  };
  overlayRustcVersion = overlayOnDisk.rustc.version;
  overlayCargoPname = overlayOnDisk.cargo.pname or "";
  overlayCargoVersion = overlayOnDisk.cargo.version;
  pkgsRustVersion = pkgsRust.rustc.version;

  listsPythonEnv = text: hasInfix "python3-" text && hasInfix "-env.drv" text;
  listsFromSource = text: hasInfix "dzcqnhga" text;
  listsFloor199 =
    text:
    hasInfix "rustc-1.99.1" text
    || hasInfix "cargo-1.99.1" text
    || hasInfix "rustc-wrapper-1.99.1" text;

  program = app.program;
in
if !hasInfix "self.packages.\${system}.surmount-deploy-host" appsText then
  throw "just-recipe-apps.nix must wrap self.packages.\${system}.surmount-deploy-host"
else if !hasInfix "nix run --builders '' .#deploy-dry-run -- \"$@\"" justText then
  throw "justfile deploy-dry-run line must stay nix run --builders '' .#deploy-dry-run -- \"$@\""
else if hasInfix "horizon-rust-1.100.1-overlay.nix" mkPkgsBareBody then
  throw "mkPkgsBare overlays must omit nix/horizon-rust-1.100.1-overlay.nix"
else if !hasInfix "rustc-wrapper" overlayText then
  throw "horizon rust overlay must assign rustc-wrapper"
else if !hasInfix "rustPackages" overlayText then
  throw "horizon rust overlay must assign rustPackages"
else if !hasInfix "buildPackages = prev.buildPackages //" overlayText then
  throw "horizon rust overlay must overlay buildPackages"
else if hasInfix "cargo = pkgsRust.cargo" craneText then
  throw "crane-rust.nix must not overlay nixpkgs-rust cargo (4w7i8bjh hydra 404)"
else if !hasInfix "horizon-substitutable-cargo.nix" craneText then
  throw "crane-rust.nix must fail-closed through horizon-substitutable-cargo.nix"
else if !hasInfix "pkgsRust.clippy" craneText then
  throw "crane-rust.nix must take clippy from pkgsRust"
else if !hasInfix "pkgsRust.rustfmt" craneText then
  throw "crane-rust.nix must take rustfmt from pkgsRust"
else if !hasInfix "pkgsRust.cargo-auditable" craneText then
  throw "crane-rust.nix must take cargo-auditable from pkgsRust"
else if !hasInfix "horizon-substitutable-cargo.nix" wrapText then
  throw "surmount-deploy-host.nix must fail-closed through horizon-substitutable-cargo.nix"
else if !hasInfix "official-dist-cargo-1.100.1.nix" wrapText then
  throw "surmount-deploy-host wrap PATH must pin official-dist cargo 1.100.1"
else if !hasInfix "horizonCargo" wrapText then
  throw "surmount-deploy-host wrap PATH must use horizonCargo"
else if hasInfix "rustToolchain.cargo" wrapText then
  throw "surmount-deploy-host wrap PATH must not take rustToolchain.cargo from nixpkgs-rust"
else if !hasInfix "4w7i8bjh" helperText then
  throw "horizon-substitutable-cargo.nix must throw on unsigned 4w7i8bjh"
else if !hasInfix "dzcqnhga" helperText then
  throw "horizon-substitutable-cargo.nix must throw on from-source dzcqnhga class"
else if !hasInfix "1.99.1" helperText then
  throw "horizon-substitutable-cargo.nix must throw on host-channel 1.99.1"
else if hasInfix "4w7i8bjh" cargoOut then
  throw ("horizon wrap cargo outPath is unsigned 4w7i8bjh: " + cargoOut)
else if hasInfix "dzcqnhga" cargoOut then
  throw ("horizon wrap cargo is from-source cargo-1.100.1: " + cargoName + " " + cargoOut)
else if hasInfix "1.99.1" cargoName || cargoVersion == "1.99.1" then
  throw ("horizon wrap cargo is host-channel 1.99.1: " + cargoName + " " + cargoOut)
else if cargoVersion != "1.100.1" then
  throw ("horizon wrap cargo.version is not 1.100.1: " + cargoName + " " + cargoVersion)
else if listsPythonEnv wrapDrv || listsFromSource wrapDrv || listsFloor199 wrapDrv then
  throw "surmount-deploy-host wrap drv still plans python3-*-env.drv, dzcqnhga, or 1.99.1 rustc/cargo/wrapper"
else if
  listsPythonEnv unwrappedDrv || listsFromSource unwrappedDrv || listsFloor199 unwrappedDrv
then
  throw "surmount-deploy-host unwrapped drv still plans python3-*-env.drv, dzcqnhga, or 1.99.1 rustc/cargo/wrapper"
else if pkgsRustVersion != "1.100.1" then
  throw ("pkgsRust rustc.version is not 1.100.1: " + pkgsRustVersion)
else if overlayRustcVersion != "1.100.1" then
  throw ("overlay-on-disk rustc.version is not 1.100.1: " + overlayRustcVersion)
else if overlayCargoPname != "cargo" then
  throw ("overlay-on-disk cargo.pname is not cargo: " + overlayCargoPname)
else if overlayCargoVersion != "1.100.1" then
  throw ("overlay-on-disk cargo.version is not 1.100.1: " + overlayCargoVersion)
else if
  !(hasInfix "/bin/surmount-deploy-host" program || hasInfix "surmount-just-recipe-apps" program)
then
  throw ("deploy-dry-run.program is not the recipe wrap: " + program)
else
  "horizon-deploy-dry-run-app-cargo-ok cargo="
  + cargoOut
  + " rustc.version="
  + pkgsRustVersion
  + " cargo.pname="
  + overlayCargoPname
