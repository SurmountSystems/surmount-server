# Minimal nixosTest for old-sshd plus new-PAM, sshd restart policy, and
# patched activate-rs deactivate. Not a full mail-vps VM. Not a custom
# Rust QEMU harness. testScript is the upstream nixpkgs nixosTest runner.
{
  pkgs,
  lib,
  nixosTest,
  surmountModules,
  managementUi,
  deployRs,
}:

let
  fixture = import ./sshd-abi-fixture.nix { inherit pkgs lib; };

  activateDrv =
    if lib.isDerivation deployRs then
      deployRs
    else
      deployRs.deploy-rs or deployRs.default or deployRs;

  # deploy-rs remote helper. Subcommand revoke is deactivate().
  activateBin = "${activateDrv}/bin/activate";

  # Current nixpkgs aliases.nix replaced pkgs.nixosTest. Prefer testers.
  runTest =
    if pkgs.testers ? nixosTest then
      pkgs.testers.nixosTest
    else if pkgs.testers ? runNixOSTest then
      pkgs.testers.runNixOSTest
    else
      nixosTest;
in
# surmountModules and managementUi stay in the argument set because flake.nix
# passes them. This test is not a full mail-vps VM and does not import them.
runTest {
  name = "surmount-sshd-abi-rollback";

  nodes = {
    client = fixture.clientModule;

    server = {
      imports = [ fixture.serverBaseModule ];
      # Bootloader disk image only contains the system closure. Put patched
      # activate-rs on the node so revoke is not a missing store path.
      environment.systemPackages = [ activateDrv ];
      specialisation.newpam-keep.inheritParentConfig = true;
      specialisation.newpam-keep.configuration = fixture.keepSpecialisationModule;
      specialisation.newpam-restart.inheritParentConfig = true;
      specialisation.newpam-restart.configuration = fixture.restartSpecialisationModule;
    };
  };

  testScript =
    { nodes, ... }:
    let
      base = "${nodes.server.system.build.toplevel}";
      keep = "${base}/specialisation/newpam-keep";
      restart = "${base}/specialisation/newpam-restart";
    in
    ''
      ssh_cmd = (
          "ssh -o BatchMode=yes -o ConnectionAttempts=1 -o ConnectTimeout=8 "
          "-o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no "
          "-i /etc/ssh-abi/id_ed25519 root@server true"
      )

      def wait_ssh():
          server.wait_for_open_port(22)

      start_all()
      wait_ssh()
      client.wait_for_unit("multi-user.target")

      with subtest("baseline: old sshd, no probe, a new SSH login works"):
          client.succeed(ssh_cmd)

      with subtest("seed system profile generations without deploy-rs-activate"):
          server.succeed("test ! -e /run/current-system/deploy-rs-activate")
          server.succeed("mkdir -p /nix/var/nix/profiles")
          server.succeed("nix-env -p /nix/var/nix/profiles/system --set ${base}")

      with subtest("TDD A: restartIfChanged false, new PAM, a new SSH login fails"):
          server.succeed("${keep}/bin/switch-to-configuration test")
          wait_ssh()
          server.succeed("grep -F pam_probe /etc/pam.d/sshd")
          client.fail(ssh_cmd)

      with subtest("TDD B: restartIfChanged true, new sshd, a new SSH login succeeds"):
          server.succeed("${restart}/bin/switch-to-configuration test")
          wait_ssh()
          client.succeed(ssh_cmd)

      with subtest("rollback: patched activate-rs deactivate against a generation without deploy-rs-activate"):
          server.succeed("${base}/bin/switch-to-configuration test")
          server.succeed("systemctl restart sshd.service")
          wait_ssh()
          client.succeed(ssh_cmd)
          server.succeed("rm -f /nix/var/nix/profiles/system /nix/var/nix/profiles/system-*-link")
          server.succeed("nix-env -p /nix/var/nix/profiles/system --set $(readlink -f ${base})")
          server.succeed("test ! -e /nix/var/nix/profiles/system/deploy-rs-activate")
          server.succeed("nix-env -p /nix/var/nix/profiles/system --set $(readlink -f ${keep})")
          server.succeed("test $(nix-env -p /nix/var/nix/profiles/system --list-generations | wc -l) -ge 2")
          server.succeed("${keep}/bin/switch-to-configuration test")
          wait_ssh()
          client.fail(ssh_cmd)
          server.succeed("test ! -e /nix/var/nix/profiles/system/deploy-rs-activate")
          server.succeed("${activateBin} revoke --profile-path /nix/var/nix/profiles/system")
          server.succeed("systemctl restart sshd.service")
          wait_ssh()
          client.succeed(ssh_cmd)
    '';
}
