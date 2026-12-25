# Dest-eval: crane package src keeps all 43 tracked testdata fixtures.
# callPackage nix/packages/surmount-rustc-floor-check.nix with craneLib
# from flake.lock plus pkgsRust. Then builtins.readDir of
# ${pkg.src}/crates/surmount-rustc-floor-check/testdata. Throws until
# that listing has all 43 names, including the three identity .bin files
# (1.100.1 below-floor, 1.101.0 live pin, below-floor.bin).
# Source identity: testdata keep present, not filterCargoSources alone,
# import rust-toolchain, passthru.rustc, no 1.98.1, no
# fromRustupToolchainFile. Does not instantiate
# config.system.build.toplevel. Not a path: flake of this checkout.
#
#   nix --option builders '' --option max-jobs 0 eval --raw --file tests/surmount-rustc-floor-check-src-testdata.nix
#
# Stdout token: surmount-rustc-floor-check-src-testdata-ok
let
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;

  lock = builtins.fromJSON (builtins.readFile ../flake.lock);
  fetchLocked =
    inputName:
    let
      n = lock.nodes.${lock.nodes.root.inputs.${inputName}}.locked;
    in
    builtins.fetchTree {
      type = n.type;
      owner = n.owner;
      repo = n.repo;
      rev = n.rev;
      narHash = n.narHash;
    };

  nixpkgsSrc = fetchLocked "nixpkgs";
  nixpkgsRustSrc = fetchLocked "nixpkgs-rust";
  craneSrc = fetchLocked "crane";
  system = "x86_64-linux";
  pkgs = import nixpkgsSrc {
    inherit system;
    config = { };
    overlays = [ ];
  };
  pkgsRust = import nixpkgsRustSrc {
    inherit system;
    config = { };
    overlays = [ ];
  };
  inherit (pkgs) lib;
  # crane.mkLib is import ./default.nix { inherit pkgs; }. The package
  # itself overrideToolchain with nix/rust-toolchain.nix. Dest-eval does
  # not import nix/crane-rust.nix: that file forces cargo.outPath.
  craneLib = import craneSrc { inherit pkgs; };

  pkgPath = ../nix/packages/surmount-rustc-floor-check.nix;
  pkgExists = builtins.pathExists pkgPath;
  pkgText = if pkgExists then builtins.readFile pkgPath else "";
  toolchainText = builtins.readFile ../nix/rust-toolchain.nix;

  pkg = pkgs.callPackage pkgPath {
    inherit craneLib pkgsRust;
  };

  testdataRel = "crates/surmount-rustc-floor-check/testdata";
  testdataPath = "${pkg.src}/${testdataRel}";
  testdataExists = builtins.pathExists testdataPath;
  present = if testdataExists then builtins.attrNames (builtins.readDir testdataPath) else [ ];

  required = [
    "a1-cargo-1.99.1.txt"
    "a1-jyzy9hc-1.99.1.txt"
    "a1-rustc-1.99.1.txt"
    "a1-rustc-wrapper-1.99.1.txt"
    "allowed-1.100.1.txt"
    "allowed-1.101.0.txt"
    "allowed-graph-1.100.1.txt"
    "allowed-graph-1.101.0.txt"
    "allowed-lzbt-systemd-1.100.1.txt"
    "below-floor-absent.txt"
    "below-floor-four.txt"
    "drv-graph-1.100.1.txt"
    "drv-graph-1.101.0.txt"
    "drv-graph-1.99.1.txt"
    "drv-graph-wrapper-1.99.1.txt"
    "drv-graph-wrapper-pinned.txt"
    "floor-1.100.1.txt"
    "floor-1.101.0.txt"
    "librsvg-1.99.1-drv.txt"
    "lzbt-systemd-1.100.1.txt"
    "lzbt-systemd-1.2.0-below-floor.bin"
    "lzbt-systemd-1.2.0-graph-1.100.1.txt"
    "lzbt-systemd-1.2.0-graph-1.101.0.txt"
    "lzbt-systemd-1.2.0-graph-1.99.1.txt"
    "lzbt-systemd-1.2.0-rustc-1.100.1.bin"
    "lzbt-systemd-1.2.0-rustc-1.101.0.bin"
    "lzbt-systemd-1.2.0-sibling-1.100.1.txt"
    "lzbt-systemd-1.2.0-sibling-1.101.0.txt"
    "mixed-wrapper-1.99.1.txt"
    "path-info-json-wrapper.txt"
    "prefix-pin-1.100.1.txt"
    "prefix-pin-1.101.0.txt"
    "rustc-1.100.1-doc.txt"
    "rustc-1.100.1-man.txt"
    "rustc-1.101.0-doc.txt"
    "rustc-1.101.0-man.txt"
    "rustc-1.99.1-doc.txt"
    "spoof-1.100.1-wrong-hash.txt"
    "tools-1.100.1.txt"
    "tools-1.101.0.txt"
    "tools-1.99.1.txt"
    "unrelated.txt"
    "why-depends-wrapper.txt"
  ];

  identityBins = [
    "lzbt-systemd-1.2.0-rustc-1.100.1.bin"
    "lzbt-systemd-1.2.0-rustc-1.101.0.bin"
    "lzbt-systemd-1.2.0-below-floor.bin"
  ];

  missing = builtins.filter (n: !(builtins.elem n present)) required;
  extra = builtins.filter (n: !(builtins.elem n required)) present;
  missingBins = builtins.filter (n: !(builtins.elem n present)) identityBins;

  oneLineFilter = "filter = path: type: craneLib'.filterCargoSources path type;";
in
if !pkgExists then
  throw "nix/packages/surmount-rustc-floor-check.nix is missing"
else if !testdataExists then
  throw "filtered src testdata directory is missing; want 43 names including lzbt-systemd-1.2.0-rustc-1.101.0.bin, lzbt-systemd-1.2.0-rustc-1.100.1.bin, and lzbt-systemd-1.2.0-below-floor.bin"
else if missingBins != [ ] then
  throw "filtered src testdata is missing identity bins: ${lib.concatStringsSep " " missingBins}"
else if missing != [ ] then
  throw "filtered src testdata is missing names: ${lib.concatStringsSep " " missing}"
else if extra != [ ] then
  throw "filtered src testdata has extra names: ${lib.concatStringsSep " " extra}"
else if builtins.length present != 43 then
  throw "filtered src testdata has ${toString (builtins.length present)} names, want 43"
else if !hasInfix "/crates/surmount-rustc-floor-check/testdata" pkgText then
  throw "surmount-rustc-floor-check.nix must keep /crates/surmount-rustc-floor-check/testdata"
else if hasInfix oneLineFilter pkgText then
  throw "surmount-rustc-floor-check.nix must not use filterCargoSources alone"
else if !hasInfix "import ../rust-toolchain.nix" pkgText then
  throw "surmount-rustc-floor-check.nix must import nix/rust-toolchain.nix"
else if !hasInfix "craneLib.overrideToolchain" pkgText then
  throw "surmount-rustc-floor-check.nix must overrideToolchain with rust-toolchain.nix"
else if !hasInfix "rustc = pkgsRust.rustc" pkgText then
  throw "surmount-rustc-floor-check.nix must set passthru.rustc = pkgsRust.rustc"
else if !hasInfix ''cargoExtraArgs = "-p surmount-rustc-floor-check"'' pkgText then
  throw "surmount-rustc-floor-check.nix must set cargoExtraArgs = \"-p surmount-rustc-floor-check\""
else if hasInfix "fromRustupToolchainFile" pkgText then
  throw "surmount-rustc-floor-check.nix must not use rust-overlay fromRustupToolchainFile"
else if hasInfix "1.98.1" pkgText then
  throw "surmount-rustc-floor-check.nix must not pin rustc 1.98.1"
else if hasInfix "doCheck = false" pkgText then
  throw "surmount-rustc-floor-check.nix must not set doCheck = false"
else if hasInfix "fromRustupToolchainFile" toolchainText then
  throw "nix/rust-toolchain.nix must not use rust-overlay fromRustupToolchainFile"
else if hasInfix "1.98.1" toolchainText then
  throw "nix/rust-toolchain.nix must not pin rustc 1.98.1"
else if pkgsRust.rustc.version != "1.100.1" then
  throw "nixpkgs-rust rustc.version must be 1.100.1, got ${pkgsRust.rustc.version}"
else
  "surmount-rustc-floor-check-src-testdata-ok"
