# Hermetic crane build of crates/surmount-ha-drill.
# Isolated crate until L2-REG enrolls it as a workspace member.
# Do not use cargoExtraArgs = "-p surmount-ha-drill" until that enrollment.
# Rust QEMU driver. No Python. No testers.nixosTest. No testScript.
#
# Dest QEMU run env (crate QemuLaunchConfig::from_env, not this derivation):
# SURMOUNT_HA_DRILL_QEMU=1
# SURMOUNT_HA_DRILL_WORKDIR
# SURMOUNT_HA_DRILL_SOCKDIR
# SURMOUNT_HA_DRILL_KERNEL
# SURMOUNT_HA_DRILL_INITRD
# SURMOUNT_HA_DRILL_QEMU_BIN
#
# Call as: pkgs.callPackage ./surmount-ha-drill.nix { inherit craneLib; }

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
    src = craneLib'.path ../../crates/surmount-ha-drill;
    filter = path: type: craneLib'.filterCargoSources path type;
  };

  commonArgs = {
    inherit src;
    pname = "surmount-ha-drill";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [ ];
    buildInputs = [ ];
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;
in
craneLib'.buildPackage (
  commonArgs
  // {
    inherit cargoArtifacts;
    meta = {
      description = "Rust QEMU multi-node HA failover drill. No Python test driver.";
      mainProgram = "surmount-ha-drill";
      license = lib.licenses.unlicense;
    };
  }
)
