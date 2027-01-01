# Hermetic crane build of crates/surmount-niced-builder.
# Call as: pkgs.callPackage ./surmount-niced-builder.nix { inherit craneLib; }
# systemd is a formal so dest destPkgsWrap can override PATH wrap onto
# dest systemdOverlaid / dest p11-kit. Default is pkgs.systemd.
# util-linux is a formal so dest destPkgsWrap can override PATH wrap
# and unwrapped nativeBuildInputs onto dest wrap util-linux whose
# xmlto / git-minimal is dest gitMinimal rustSupport=false. dest wrap
# systemd covers systemd-run, not ionice. Do not drop util-linux.
# Default is pkgs.util-linux. MemoryMax on the host still lives in
# modules/remote-builder.nix.

{
  lib,
  pkgs,
  pkgsRust ? pkgs,
  craneLib,
  pkg-config,
  systemd ? pkgs.systemd,
  util-linux ? pkgs.util-linux,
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
    pname = "surmount-niced-builder";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [
      pkg-config
      util-linux
      pkgs.coreutils
    ];
    buildInputs = [ ];
    cargoExtraArgs = "-p surmount-niced-builder";
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;

  unwrapped = craneLib'.buildPackage (
    commonArgs
    // {
      inherit cargoArtifacts;
      cargoTestExtraArgs = "-p surmount-niced-builder";
      meta = {
        description = "Niced ssh-ng nix-daemon helper (not a mail unit wrapper)";
        mainProgram = "surmount-niced-builder";
        license = lib.licenses.unlicense;
      };
    }
  );
in
pkgs.symlinkJoin {
  name = "surmount-niced-builder";
  paths = [ unwrapped ];
  nativeBuildInputs = [ pkgs.makeBinaryWrapper ];
  postBuild = ''
    wrapProgram $out/bin/surmount-niced-builder \
      --prefix PATH : ${
        lib.makeBinPath [
          systemd
          util-linux
          pkgs.coreutils
        ]
      }
  '';
  meta = unwrapped.meta;
}
