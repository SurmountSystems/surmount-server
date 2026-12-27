# Hermetic crane build of crates/surmount-backup.
# Postgres archive_command target: surmount-backup wal-archive %p %f
# Official dist rustc 1.101.0 wrapRustcWith via rust-toolchain.nix.
# No Python. No handwritten C. No Meson program body.
#
# Call as: pkgs.callPackage ./surmount-backup.nix { inherit craneLib; }

{
  lib,
  pkgs,
  pkgsRust ? pkgs,
  craneLib,
  pkg-config,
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
    pname = "surmount-backup";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [ pkg-config ];
    buildInputs = [ ];
    cargoExtraArgs = "-p surmount-backup";
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;

  unwrapped = craneLib'.buildPackage (
    commonArgs
    // {
      inherit cargoArtifacts;
      cargoTestExtraArgs = "-p surmount-backup -- --test-threads=80";
      meta = {
        description = "Unified PITR backups (WAL archive, restore-pitr). Independent of replication.";
        mainProgram = "surmount-backup";
        license = lib.licenses.unlicense;
      };
    }
  );

  # PostgreSQL 18 tools for dest tests and the wrapper PATH.
  # Quoted tools: pg_basebackup, pg_verifybackup, pg_ctl, postgres, psql, initdb.
  postgresql = pkgs.postgresql_18;
in
pkgs.symlinkJoin {
  name = "surmount-backup";
  paths = [ unwrapped ];
  nativeBuildInputs = [ pkgs.makeBinaryWrapper ];
  postBuild = ''
    wrapProgram $out/bin/surmount-backup \
      --prefix PATH : ${
        lib.makeBinPath [
          postgresql
          pkgs.rsync
          pkgs.git
          pkgs.restic
          pkgs.coreutils
        ]
      } \
      --set POSTGRES_BINDIR ${postgresql}/bin
  '';
  meta = unwrapped.meta;
}
