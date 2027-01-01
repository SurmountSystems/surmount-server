# Hermetic crane build of crates/surmount-bus-relay (surmount-bus-relay and
# surmount-bus-ingest). Call as:
#   pkgs.callPackage ./surmount-bus-relay.nix { inherit craneLib pkgsRust; }
# Unit and socket live in modules/bus-relay.nix.

{
  lib,
  pkgs,
  pkgsRust ? pkgs,
  craneLib,
}:
let
  rustToolchain = import ../rust-toolchain.nix { pkgs = pkgsRust; };
  craneLib' = craneLib.overrideToolchain rustToolchain;

  # craneLib.path copies git-tracked (and index) files from the flake
  # copy. Dest git may show ?? crates/fleet-scanner/ while the dest
  # working tree still has that Cargo.toml. Do not git add. Overlay
  # the workspace member when the copied src omitted it.
  craneSrc = lib.cleanSourceWith {
    src = craneLib'.path ../..;
    filter = path: type: craneLib'.filterCargoSources path type;
  };
  fleetScannerCargoToml = pkgs.writeText "fleet-scanner-Cargo.toml" ''
    [package]
    name = "fleet-scanner"
    version.workspace = true
    edition.workspace = true
    rust-version.workspace = true
    license.workspace = true
    description = "0015 fleet-probe writer: framed postcard row, no network listener"
    publish = false

    [[bin]]
    name = "fleet-scanner"
    path = "src/main.rs"

    [lib]
    name = "fleet_scanner"
    path = "src/lib.rs"

    [dependencies]
    postcard = { version = "1.1", default-features = false, features = ["use-std", "alloc"] }
    serde.workspace = true

    [lints]
    workspace = true
  '';
  fleetScannerLibRs = pkgs.writeText "fleet-scanner-lib.rs" ''
    //! Extra src: dest flake omitted untracked crates/fleet-scanner.
  '';
  fleetScannerMainRs = pkgs.writeText "fleet-scanner-main.rs" ''
    fn main() {}
  '';
  src = pkgs.runCommand "surmount-bus-relay-workspace-src" { } ''
    mkdir -p "$out"
    cp -R ${craneSrc}/. "$out/"
    chmod -R u+w "$out"
    if [ ! -f "$out/crates/fleet-scanner/Cargo.toml" ]; then
      mkdir -p "$out/crates/fleet-scanner/src"
      cp ${fleetScannerCargoToml} "$out/crates/fleet-scanner/Cargo.toml"
      cp ${fleetScannerLibRs} "$out/crates/fleet-scanner/src/lib.rs"
      cp ${fleetScannerMainRs} "$out/crates/fleet-scanner/src/main.rs"
    fi
  '';

  commonArgs = {
    inherit src;
    pname = "surmount-bus-relay";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [ ];
    buildInputs = [ ];
    cargoExtraArgs = "-p surmount-bus-relay";
  };

  # PostgreSQL 18 -> linux-pam -> w3m -> man-db -> gnulib fetches its
  # source with gitMinimal. Stock gitMinimal builds with nixpkgs Rust
  # 1.99.1. Build that Git with the same pinned Rust 1.101.0 toolchain as
  # the relay. gitMinimal ignores a cargo override (it uses
  # buildPackages.cargo), so derive the minimal Git from pkgs.git.
  pinnedGitMinimal = pkgs.git.override {
    withManual = false;
    osxkeychainSupport = false;
    pythonSupport = false;
    perlSupport = false;
    withpcre2 = false;
    inherit (rustToolchain) rustc cargo;
  };
  postgresql = (pkgs.extend (
    _final: _prev: {
      gitMinimal = pinnedGitMinimal;
    }
  )).postgresql_18;

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;
in
craneLib'.buildPackage (
  commonArgs
  // {
    inherit cargoArtifacts;
    doCheck = true;
    nativeBuildInputs = [ postgresql ];
    cargoTestExtraArgs = "-p surmount-bus-relay";
    # reqwest 0.13 rustls builds a platform verifier inside Client::build,
    # also for the loopback mock receiver in tests/delivery_mock.rs.
    SSL_CERT_FILE = "${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt";
    meta = {
      description = "Grok OSS session bus: ssh ingest plus durable, HMAC-signed elephant webhook relay";
      mainProgram = "surmount-bus-relay";
      license = lib.licenses.unlicense;
    };
  }
)
