# Hermetic crane build of crates/management-ui.
# Call as: pkgs.callPackage ./management-ui.nix { inherit craneLib; }
# or via the flake overlay which injects craneLib.
#
# Leptos 0.8 SSR MSRV is rustc 1.88+. Toolchain comes from
# nix/rust-toolchain.nix (nixpkgs-rust rustc 1.100.0).

{
  lib,
  pkgs,
  pkgsRust ? pkgs,
  craneLib,
  pkg-config,
  openssl,
  # Optional: cargo artifacts for faster incremental CI later.
}:
let
  rustToolchain = import ../rust-toolchain.nix { pkgs = pkgsRust; };
  craneLib' = craneLib.overrideToolchain rustToolchain;

  src = lib.cleanSourceWith {
    src = craneLib'.path ../..;
    filter =
      path: type:
      (craneLib'.filterCargoSources path type)
      || (builtins.match ".*\\.(html|css|js|svg|png|toml|json|sql)$" path != null)
      # Extra-Host NIP-05 fixture: testdata/.../.well-known/nostr.json.
      # filterCargoSources drops dotdirs.
      || (type == "directory" && baseNameOf path == ".well-known");
  };

  commonArgs = {
    inherit src;
    pname = "surmount-management-ui";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [ pkg-config ];
    # reqwest rustls-tls usually needs no openssl; keep pkg-config light.
    # If a dep pulls openssl-sys, add openssl to buildInputs.
    buildInputs = [ ];
    # Workspace member
    cargoExtraArgs = "-p surmount-management-ui";
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;
in
craneLib'.buildPackage (
  commonArgs
  // {
    inherit cargoArtifacts;
    # Run all unit tests and non-PostgreSQL integration tests with doCheck = true.
    # heartwood_t7 and pg_datastore boot a live PostgreSQL 18 cluster via
    # SURMOUNT_PG_BIN on dest; pkgs.postgresql_18 pulls Python into its build
    # closure, which mail-vps forbids.
    cargoTestExtraArgs = "--lib --bins --test ha_trust_fail_closed --test login_html_hygiene --test nip98_origin_and_replay --test onion_cleartext_x_real_ip --test onion_listener_vhost --test onion_reload --test onion_vhost_host";
    # reqwest rustls still loads the OS CA bundle inside Client::build.
    SSL_CERT_FILE = "${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt";
    meta = {
      description = "Surmount management UI (Axum + Leptos SSR)";
      mainProgram = "surmount-management-ui";
      # Matches crates/ Cargo.toml SPDX: Unlicense (public domain dedication).
      license = lib.licenses.unlicense;
    };
  }
)
