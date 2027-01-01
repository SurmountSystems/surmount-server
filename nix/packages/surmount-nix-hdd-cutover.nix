# Hermetic crane build of crates/surmount-nix-hdd-cutover.
# Dest dedicated Nix SSD CLI. Wrap PATH of dest dest-nix-hdd-cutover
# with dest store rsync, dest store systemd (systemctl, udevadm), dest
# store util-linux (sfdisk, blkid, wipefs), and dest store e2fsprogs
# (mkfs.ext4). makeBinaryWrapper ELF, not bash. Zero Python.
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

  # wrap_path.rs reads this Nix file. filterCargoSources drops it.
  src = lib.cleanSourceWith {
    src = craneLib'.path ../..;
    filter =
      path: type:
      (craneLib'.filterCargoSources path type)
      || lib.hasSuffix "/nix/packages/surmount-nix-hdd-cutover.nix" path;
  };

  commonArgs = {
    inherit src;
    pname = "surmount-nix-hdd-cutover";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [
      pkg-config
      pkgs.util-linux
    ];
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
        description = "Dest dedicated Nix SSD cutover CLI";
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
          pkgs.util-linux
          pkgs.e2fsprogs
        ]
      }
  '';
  meta = unwrapped.meta;
}
