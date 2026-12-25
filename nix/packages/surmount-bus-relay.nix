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

  src = lib.cleanSourceWith {
    src = craneLib'.path ../..;
    filter = path: type: craneLib'.filterCargoSources path type;
  };

  commonArgs = {
    inherit src;
    pname = "surmount-bus-relay";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [ ];
    buildInputs = [ ];
    cargoExtraArgs = "-p surmount-bus-relay";
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;
in
craneLib'.buildPackage (
  commonArgs
  // {
    inherit cargoArtifacts;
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
