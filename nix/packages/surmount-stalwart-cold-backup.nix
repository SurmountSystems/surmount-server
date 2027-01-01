# Hermetic crane build of crates/surmount-stalwart-cold-backup.
# Stop stalwart-mail, rsync /var/lib/stalwart-mail onto the warm copy at
# /mnt/hdd/backups/stalwart-mail, write SHA256SUMS, start the unit.
# Wrap PATH with systemd and rsync. Hermetic fake-CLI tests only.
# Never live stop of stalwart-mail as CI green.
#
# Call as: pkgs.callPackage ./surmount-stalwart-cold-backup.nix { inherit craneLib; }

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
    pname = "surmount-stalwart-cold-backup";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [ pkg-config ];
    buildInputs = [ ];
    cargoExtraArgs = "-p surmount-stalwart-cold-backup";
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;

  unwrapped = craneLib'.buildPackage (
    commonArgs
    // {
      inherit cargoArtifacts;
      cargoTestExtraArgs = "-p surmount-stalwart-cold-backup -- --test-threads=80";
      meta = {
        description = "Cold backup of /var/lib/stalwart-mail onto /mnt/hdd/backups/stalwart-mail";
        mainProgram = "surmount-stalwart-cold-backup";
        license = lib.licenses.unlicense;
      };
    }
  );
in
pkgs.symlinkJoin {
  name = "surmount-stalwart-cold-backup";
  paths = [ unwrapped ];
  nativeBuildInputs = [ pkgs.makeBinaryWrapper ];
  postBuild = ''
    wrapProgram $out/bin/surmount-stalwart-cold-backup \
      --prefix PATH : ${
        lib.makeBinPath [
          pkgs.systemd
          pkgs.rsync
        ]
      }
  '';
  meta = unwrapped.meta;
}
