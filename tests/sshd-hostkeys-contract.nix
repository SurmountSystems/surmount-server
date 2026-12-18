# Targeted sshd host-key contract (not the 14-minute module-eval suite).
# Impure flake pin so `just test-sshd-hostkeys-eval` can nix-eval this file.
# Named contract: when hardening enables sshd, hostKeys is exactly one
# ed25519 key at /etc/ssh/ssh_host_ed25519_key. No rsa entry.
# Never embeds host SKUs, addresses, RAM, or guest disk sizes.
let
  flake = builtins.getFlake (toString ./..);
  system = builtins.currentSystem;
  inherit (flake.inputs.nixpkgs) lib;
  evalHardening =
    extra:
    lib.nixosSystem {
      inherit system;
      modules = [
        ../modules/options.nix
        ../modules/hardening.nix
        # modules/hardening.nix reads pkgs.surmountQemuGa, which only the
        # mail-host overlay list defines. Take that list from the deployed
        # config so this eval sees the same package set as mail-vps.
        { nixpkgs.overlays = flake.nixosConfigurations.mail-vps.config.nixpkgs.overlays; }
        {
          system.stateVersion = "26.05";
          networking.hostName = "sshd-hostkeys-eval";
          fileSystems."/" = {
            device = "nodev";
            fsType = "ext4";
          };
          boot.loader.grub.enable = false;
          surmount = lib.recursiveUpdate {
            enable = extra.enable or true;
            hardening.enable = extra.hardening.enable or true;
          } extra;
        }
      ];
    };
  failedAssertions = e: builtins.filter (a: !a.assertion) e.config.assertions;

  t43-sshd-hostkeys-ed25519-only-when-hardening-on =
    let
      e = evalHardening { };
      keys = e.config.services.openssh.hostKeys;
      first = builtins.head keys;
      types = map (k: k.type or "") keys;
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.hardening.enable == true;
    assert e.config.services.openssh.enable == true;
    assert e.config.services.openssh.settings.PasswordAuthentication == false;
    assert e.config.services.openssh.settings.KbdInteractiveAuthentication == false;
    assert builtins.length keys == 1;
    assert first.type == "ed25519";
    assert first.path == "/etc/ssh/ssh_host_ed25519_key";
    assert !(builtins.elem "rsa" types);
    "t43-sshd-hostkeys-ed25519-only-when-hardening-on-ok";

  # SHC 261: staff could not inject a command because the guest agent was
  # missing. Default off (non-QEMU hosts). Host-local enables it.
  t43b-qemu-guest-agent-off-by-default =
    let
      e = evalHardening { };
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.hardening.qemuGuestAgent.enable == false;
    assert e.config.services.qemuGuest.enable == false;
    "t43b-qemu-guest-agent-off-by-default-ok";

  t43c-qemu-guest-agent-on-when-enabled =
    let
      e = evalHardening { hardening.qemuGuestAgent.enable = true; };
      pkg = e.config.services.qemuGuest.package;
      asList =
        value:
        if value == null then
          [ ]
        else if builtins.isList value then
          value
        else
          [ value ];
      nbi = asList (pkg.nativeBuildInputs or [ ]);
      bi = asList (pkg.buildInputs or [ ]);
      inputNames = map (p: p.pname or p.name or "") (nbi ++ bi);
      nbiNames = map (p: p.pname or p.name or "") nbi;
      nameMatches = needle: name: name == needle || lib.hasPrefix (needle + "-") name;
      hasInput = needle: builtins.any (name: nameMatches needle name) inputNames;
      hasPatchelf = builtins.any (name: nameMatches "patchelf" name) nbiNames;
      hasUdev =
        hasInput "systemd-minimal-libs" || hasInput "systemdLibs" || hasInput "libudev" || hasInput "udev";
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.hardening.qemuGuestAgent.enable == true;
    assert e.config.services.qemuGuest.enable == true;
    assert builtins.elem "multi-user.target" (
      e.config.systemd.services.qemu-guest-agent.wantedBy or [ ]
    );
    assert lib.assertMsg hasPatchelf
      "enabled qemu-ga package nativeBuildInputs must include patchelf; names=${builtins.concatStringsSep "," nbiNames}";
    assert lib.assertMsg (hasInput "glibc")
      "enabled qemu-ga package inputs must include glibc; names=${builtins.concatStringsSep "," inputNames}";
    assert lib.assertMsg (hasInput "glib")
      "enabled qemu-ga package inputs must include glib; names=${builtins.concatStringsSep "," inputNames}";
    assert lib.assertMsg (hasInput "numactl")
      "enabled qemu-ga package inputs must include numactl; names=${builtins.concatStringsSep "," inputNames}";
    assert lib.assertMsg (hasInput "liburing")
      "enabled qemu-ga package inputs must include liburing; names=${builtins.concatStringsSep "," inputNames}";
    assert lib.assertMsg hasUdev
      "enabled qemu-ga package inputs must include libudev (systemd-minimal-libs or udev); names=${builtins.concatStringsSep "," inputNames}";
    "t43c-qemu-guest-agent-on-when-enabled-ok";
in
{
  t43-sshd-hostkeys-ed25519-only-when-hardening-on = t43-sshd-hostkeys-ed25519-only-when-hardening-on;
  t43b-qemu-guest-agent-off-by-default = t43b-qemu-guest-agent-off-by-default;
  t43c-qemu-guest-agent-on-when-enabled = t43c-qemu-guest-agent-on-when-enabled;
}
