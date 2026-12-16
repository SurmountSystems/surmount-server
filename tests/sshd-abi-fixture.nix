# Hermetic old-sshd versus new-sshd plus in-tree PAM probe for tests/mail.nix.
# Same pkgs. No second nixpkgs input. No 26.05 fetch. No glibc tarball.
# The probe is a std-only Rust cdylib (same rustc pattern as filesystem-sets-gen).
# Handwritten C is forbidden: no .c/.h file and no C program in this Nix file.

{
  pkgs,
  lib,
}:

let
  # Stock openssh is the old node. OpenSSH 10.6 execs sshd-session from the
  # compiled-in store path, so a copied sshd ELF still PAM-loads stock session.
  # Rebuild with a new pname so /proc/self/exe of sshd-session is distinct.
  oldOpenssh = pkgs.openssh;
  newOpenssh = pkgs.openssh.overrideAttrs (_old: {
    pname = "openssh-abi-new";
  });

  pamProbeSrc = pkgs.writeText "sshd_abi_pam_probe.rs" ''
    // PAM probe: constructor fails unless /proc/self/exe is the new sshd tree.
    // Old sshd (stock) therefore fails. Std only. No crates.

    const PAM_SUCCESS: i32 = 0;
    const PAM_AUTH_ERR: i32 = 7;
    const NEW_MARK: &str = "openssh-abi-new";

    fn exe_is_new_sshd() -> bool {
        match std::fs::read_link("/proc/self/exe") {
            Ok(p) => p.to_string_lossy().contains(NEW_MARK),
            Err(_) => false,
        }
    }

    extern "C" fn ctor() {
        if !exe_is_new_sshd() {
            std::process::abort();
        }
    }

    #[used]
    #[link_section = ".init_array"]
    static INIT: [extern "C" fn(); 1] = [ctor];

    fn pam_result() -> i32 {
        if exe_is_new_sshd() {
            PAM_SUCCESS
        } else {
            PAM_AUTH_ERR
        }
    }

    #[no_mangle]
    pub extern "C" fn pam_sm_authenticate(
        _pamh: *mut u8,
        _flags: i32,
        _argc: i32,
        _argv: *const *const u8,
    ) -> i32 {
        pam_result()
    }

    #[no_mangle]
    pub extern "C" fn pam_sm_setcred(
        _pamh: *mut u8,
        _flags: i32,
        _argc: i32,
        _argv: *const *const u8,
    ) -> i32 {
        PAM_SUCCESS
    }

    #[no_mangle]
    pub extern "C" fn pam_sm_acct_mgmt(
        _pamh: *mut u8,
        _flags: i32,
        _argc: i32,
        _argv: *const *const u8,
    ) -> i32 {
        pam_result()
    }

    #[no_mangle]
    pub extern "C" fn pam_sm_open_session(
        _pamh: *mut u8,
        _flags: i32,
        _argc: i32,
        _argv: *const *const u8,
    ) -> i32 {
        pam_result()
    }

    #[no_mangle]
    pub extern "C" fn pam_sm_close_session(
        _pamh: *mut u8,
        _flags: i32,
        _argc: i32,
        _argv: *const *const u8,
    ) -> i32 {
        PAM_SUCCESS
    }

    #[no_mangle]
    pub extern "C" fn pam_sm_chauthtok(
        _pamh: *mut u8,
        _flags: i32,
        _argc: i32,
        _argv: *const *const u8,
    ) -> i32 {
        PAM_SUCCESS
    }
  '';

  pamProbe = pkgs.stdenv.mkDerivation {
    name = "sshd-abi-pam-probe";
    src = pamProbeSrc;
    nativeBuildInputs = [ pkgs.rustc ];
    dontUnpack = true;
    dontConfigure = true;
    buildPhase = ''
      runHook preBuild
      rustc --edition 2021 --crate-type cdylib --crate-name pam_probe \
        -C opt-level=2 -o pam_probe.so "$src"
      runHook postBuild
    '';
    installPhase = ''
      runHook preInstall
      install -Dm555 pam_probe.so "$out/lib/security/pam_probe.so"
      runHook postInstall
    '';
  };

  linuxPam = pkgs.linux-pam;

  # New PAM: load the probe before permit. Constructor abort()s unless new sshd.
  pamSshdText = ''
    #%PAM-1.0
    auth      requisite  ${pamProbe}/lib/security/pam_probe.so
    auth      sufficient ${linuxPam}/lib/security/pam_permit.so
    account   requisite  ${pamProbe}/lib/security/pam_probe.so
    account   sufficient ${linuxPam}/lib/security/pam_permit.so
    password  sufficient ${linuxPam}/lib/security/pam_permit.so
    session   requisite  ${pamProbe}/lib/security/pam_probe.so
    session   sufficient ${linuxPam}/lib/security/pam_permit.so
  '';

  snakeoil =
    pkgs.runCommand "sshd-abi-snakeoil"
      {
        nativeBuildInputs = [ pkgs.openssh ];
      }
      ''
        mkdir -p "$out"
        ssh-keygen -q -t ed25519 -N "" -C sshd-abi -f "$out/id_ed25519"
      '';

in
rec {
  inherit
    oldOpenssh
    newOpenssh
    pamProbe
    pamSshdText
    snakeoil
    ;

  pamForce = {
    security.pam.services.sshd = lib.mkForce { text = pamSshdText; };
  };

  # Second SSH client. This is not the QEMU test-driver session.
  clientModule = {
    environment.systemPackages = [ pkgs.openssh ];
    environment.etc."ssh-abi/id_ed25519" = {
      source = "${snakeoil}/id_ed25519";
      mode = "0600";
    };
  };

  # Old sshd, no probe, restartIfChanged false. A new SSH login works.
  serverBaseModule = {
    system.stateVersion = "26.11";
    services.openssh.enable = true;
    services.openssh.package = oldOpenssh;
    services.openssh.settings = {
      PermitRootLogin = "prohibit-password";
      PasswordAuthentication = false;
      KbdInteractiveAuthentication = false;
      # Constructor abort is the TDD signal. Do not keep a 90s source penalty.
      PerSourcePenalties = "no";
    };
    systemd.services.sshd.stopIfChanged = false;
    systemd.services.sshd.restartIfChanged = false;
    services.fail2ban.enable = false;
    services.sshguard.enable = true;
    # Reference the generated public key by store path instead of reading it
    # at eval time (authorizedKeys.keys/keyFiles both readFile it, which is
    # import-from-derivation and breaks `nix flake check --no-build`).
    environment.etc."ssh-abi/authorized_keys" = {
      source = "${snakeoil}/id_ed25519.pub";
      mode = "0444";
    };
    services.openssh.authorizedKeysFiles = [ "/etc/ssh-abi/authorized_keys" ];
    environment.systemPackages = [
      pkgs.nix
      pkgs.openssh
    ];
    virtualisation.useBootLoader = true;
  };

  # New PAM, keep the running old sshd. A new SSH login must fail.
  keepSpecialisationModule = {
    systemd.services.sshd.restartIfChanged = lib.mkForce false;
    systemd.services.sshd.stopIfChanged = lib.mkForce false;
    services.openssh.package = lib.mkForce oldOpenssh;
  }
  // pamForce;

  # Product policy: restartIfChanged true and new openssh. A new SSH login works.
  restartSpecialisationModule = {
    systemd.services.sshd.restartIfChanged = lib.mkForce true;
    systemd.services.sshd.stopIfChanged = lib.mkForce false;
    services.openssh.package = lib.mkForce newOpenssh;
  }
  // pamForce;
}
