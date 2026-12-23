# Hermetic crane build of crates/surmount-nix-hdd-cutover.
# Dest Nix HDD cutover CLI. Wrap PATH with dest store rsync and dest
# store systemctl. makeBinaryWrapper ELF, not bash.
#
# Call as: pkgs.callPackage ./surmount-nix-hdd-cutover.nix { inherit craneLib; }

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
    pname = "surmount-nix-hdd-cutover";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [ pkg-config ];
    buildInputs = [ ];
    cargoExtraArgs = "-p surmount-nix-hdd-cutover";
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;

  unwrapped = craneLib'.buildPackage (
    commonArgs
    // {
      inherit cargoArtifacts;
      cargoTestExtraArgs = "-p surmount-nix-hdd-cutover";
      meta = {
        description = "Dest Nix store cutover onto /mnt/hdd";
        mainProgram = "dest-nix-hdd-cutover";
        license = lib.licenses.unlicense;
      };
    }
  );
in
pkgs.symlinkJoin {
  name = "surmount-nix-hdd-cutover";
  paths = [ unwrapped ];
  nativeBuildInputs = [ pkgs.makeBinaryWrapper ];
  postBuild = ''
    wrapProgram $out/bin/dest-nix-hdd-cutover \
      --prefix PATH : ${
        lib.makeBinPath [
          pkgs.rsync
          pkgs.systemd
        ]
      }
  '';
  meta = unwrapped.meta;
}
