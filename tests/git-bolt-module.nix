# Eval-only contracts for modules/git-bolt.nix.
# Named dest dest-eval tokens from spec 6.5 that belong to the Nix module:
#   git_closure_at_least_2_54
# Also eval-asserts socket path and fail-closed:
#   bolt_verify_socket_path
#   bolt_fail_closed_if_verifier_unavailable
# Crate tests bolt_strict_requires_complete_stamp, bolt_tag_move_rejected,
# bolt_pin_mismatch_rejected, bolt_receipt_persisted_both_hosts,
# bolt_read_api_is_read_only, bolt_upstream_vectors,
# bolt_carbonado_blob_integrity belong to L3-verifier, not this file.
#
# Call from flake (T13):
#   import ./tests/git-bolt-module.nix { inherit pkgs lib; }
# Returns { ok = [ "git_bolt_..." ... ]; } or throws on a failed assert.
#
# Standalone from a checkout that has a flake at ../. :
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/git-bolt-module.nix
#
# Dest t5 (functor; pkgs from dest-parallel flake):
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --impure --expr '
#     let
#       flake = builtins.getFlake "git+file:///home/nixbuilder/surmount-server-dest-parallel";
#       pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
#       inherit (flake.inputs.nixpkgs) lib;
#     in builtins.concatStringsSep "\n"
#       ((import /home/nixbuilder/surmount-server-dest-parallel/t5/tests/git-bolt-module.nix)
#         { inherit pkgs lib; }).ok
#   '
#
# Dest copy /home/nixbuilder/surmount-server-dest-parallel/t5/.
# CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t5 never /dev/shm.
# Dest file lock /tmp/grok-oss-builder.lock. Horizon never runs cargo.
# No cargo. No Python. Package is a writeText stand-in (eval strings only).

let
  call =
    {
      pkgs,
      lib,
    }:
    let
      fakePkg = pkgs.writeText "surmount-git-bolt-verifier-fake" "";
      fakeGit = pkgs.writeText "surmount-git-fake" "" // {
        version = "2.54";
      };
      oldGit = pkgs.writeText "surmount-git-old" "" // {
        version = "2.53";
      };
      defaultStateDir = "/var/lib/surmount-git-bolt";
      defaultReceiptKeyFile = "/var/lib/surmount-git-bolt/receipt.key";
      defaultVerifySocket = "/run/surmount-git-bolt/verify.sock";
      defaultReadSocket = "/run/surmount-git-bolt/read.sock";
      storeStateDir = "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-git-bolt-state";
      storeReceiptKeyFile = "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-git-bolt-receipt.key";
      moduleText = builtins.readFile ../modules/git-bolt.nix;
      packageText = builtins.readFile ../nix/packages/git-bolt.nix;
      docsText = builtins.readFile ../docs/GIT-BOLT.md;
      pkgFn = import ../nix/packages/git-bolt.nix;

      evalGitBoltAt =
        {
          surmountEnable ? true,
          gitBolt ? { },
        }:
        lib.nixosSystem {
          system = pkgs.stdenv.hostPlatform.system;
          modules = [
            ../modules/options.nix
            ../modules/git-bolt.nix
            {
              system.stateVersion = "26.05";
              networking.hostName = "git-bolt-eval";
              fileSystems."/" = {
                device = "nodev";
                fsType = "ext4";
              };
              boot.loader.grub.enable = false;
              users.groups.nixbuilder = { };
              users.users.nixbuilder = {
                isNormalUser = true;
                group = "nixbuilder";
              };
              surmount = {
                enable = surmountEnable;
                gitBolt = {
                  package = fakePkg;
                  git = fakeGit;
                }
                // gitBolt;
              };
            }
          ];
        };

      evalGitBolt = gitBolt: evalGitBoltAt { inherit gitBolt; };

      failedMessages = e: map (a: a.message) (builtins.filter (a: !a.assertion) e.config.assertions);
      refusedWith = e: needle: builtins.any (m: lib.hasInfix needle m) (failedMessages e);

      unitPresent = e: e.config.systemd.services ? surmount-git-bolt;
      readUnitPresent = e: e.config.systemd.services ? surmount-git-bolt-read;
      socketPresent = e: e.config.systemd.sockets ? surmount-git-bolt;
      readSocketPresent = e: e.config.systemd.sockets ? surmount-git-bolt-read;

      off = evalGitBolt { };
      on = evalGitBolt { enable = true; };
      independent = evalGitBoltAt {
        surmountEnable = false;
        gitBolt = {
          enable = true;
        };
      };

      svc = on.config.systemd.services.surmount-git-bolt;
      sc = svc.serviceConfig;
      readSvc = on.config.systemd.services.surmount-git-bolt-read;
      rsc = readSvc.serviceConfig;
      sock = on.config.systemd.sockets.surmount-git-bolt;
      readSock = on.config.systemd.sockets.surmount-git-bolt-read;
      liveUser = on.config.users.users.surmount-git-bolt;
      cfg = on.config.surmount.gitBolt;
      gen = cfg.generatedConfig;

      execStartOf =
        u:
        let
          v = u.serviceConfig.ExecStart or null;
        in
        if v == null then
          [ ]
        else if builtins.isList v then
          v
        else
          [ v ];

      execStartPreOf =
        u:
        let
          v = u.serviceConfig.ExecStartPre or null;
        in
        if v == null then
          [ ]
        else if builtins.isList v then
          v
        else
          [ v ];

      argvOf =
        u: lib.concatStringsSep " " ((execStartOf u) ++ (execStartPreOf u));

      git_bolt_module_default_off =
        assert !(unitPresent off);
        assert !(readUnitPresent off);
        assert !(socketPresent off);
        assert !(readSocketPresent off);
        assert !(off.config.users.users ? surmount-git-bolt);
        assert off.config.surmount.gitBolt.enable == false;
        assert off.config.surmount.gitBolt.stateDir == defaultStateDir;
        assert off.config.surmount.gitBolt.receiptKeyFile == defaultReceiptKeyFile;
        assert off.config.surmount.gitBolt.verifySocket == defaultVerifySocket;
        assert off.config.surmount.gitBolt.readSocket == defaultReadSocket;
        assert off.config.surmount.gitBolt.unavailablePolicy == "fail-closed";
        "git_bolt_module_default_off";

      git_closure_at_least_2_54 =
        let
          old = evalGitBolt {
            enable = true;
            git = oldGit;
          };
          good = on;
          pkgBad = builtins.tryEval (
            (pkgFn {
              inherit lib;
              git = { version = "2.53"; };
            }).surmount-git
          );
          pkgGood = pkgFn {
            inherit lib;
            git = { version = "2.54"; };
          };
          floorBad = builtins.tryEval (pkgGood.gitFloor { version = "2.53"; });
        in
        assert refusedWith old "git_closure_at_least_2_54";
        assert !(pkgBad.success);
        assert !(floorBad.success);
        assert pkgGood.surmount-git.version == "2.54";
        assert pkgGood.minGitVersion == "2.54";
        assert lib.versionAtLeast good.config.surmount.gitBolt.git.version "2.54";
        assert lib.hasInfix "git_closure_at_least_2_54" packageText;
        assert lib.hasInfix "versionAtLeast" packageText;
        assert lib.hasInfix "2.54" packageText;
        assert lib.hasInfix "2.54" moduleText;
        assert pkgGood.pin.doCheck == true;
        assert pkgGood.doCheck == true;
        "git_closure_at_least_2_54";

      bolt_verify_socket_path =
        assert cfg.verifySocket == defaultVerifySocket;
        assert cfg.readSocket == defaultReadSocket;
        assert gen.verify_socket == defaultVerifySocket;
        assert gen.read_socket == defaultReadSocket;
        assert gen.verify_socket_mode == "0660";
        assert sock.socketConfig.ListenStream == defaultVerifySocket;
        assert readSock.socketConfig.ListenStream == defaultReadSocket;
        assert sock.socketConfig.SocketMode == "0660";
        assert readSock.socketConfig.SocketMode == "0660";
        assert sock.socketConfig.RuntimeDirectory == "surmount-git-bolt";
        assert readSock.socketConfig.RuntimeDirectory == "surmount-git-bolt";
        assert sc.RuntimeDirectory == "surmount-git-bolt";
        assert rsc.RuntimeDirectory == "surmount-git-bolt";
        assert sock.socketConfig.SocketGroup == "surmount-heartwood";
        assert lib.hasInfix defaultVerifySocket moduleText;
        assert lib.hasInfix defaultVerifySocket docsText;
        assert lib.hasInfix "T4 calls this socket" docsText;
        "bolt_verify_socket_path";

      bolt_fail_closed_if_verifier_unavailable =
        let
          skipBad = builtins.tryEval (
            (evalGitBolt {
              enable = true;
              unavailablePolicy = "skip";
            }).config.surmount.gitBolt.unavailablePolicy
          );
          openBad = builtins.tryEval (
            (evalGitBolt {
              enable = true;
              unavailablePolicy = "open";
            }).config.surmount.gitBolt.unavailablePolicy
          );
          storeState = evalGitBolt {
            enable = true;
            stateDir = storeStateDir;
          };
          argv = argvOf svc;
          argvRead = argvOf readSvc;
        in
        assert cfg.unavailablePolicy == "fail-closed";
        assert gen.fail_closed == true;
        assert gen.unavailable_policy == "fail-closed";
        assert gen.import_mode == false;
        assert !(skipBad.success);
        assert !(openBad.success);
        assert refusedWith storeState "must not be a /nix/store path";
        assert lib.hasInfix "surmount-git-bolt-verifier" argv;
        assert lib.hasInfix "surmount-git-bolt-verifier" argvRead;
        assert lib.hasInfix "test -x" argv;
        assert lib.hasInfix "--read-only" argvRead;
        assert !(lib.hasInfix "--read-only" argv);
        assert !(lib.hasInfix "/bin/surmount-git-bolt " (argv + " "));
        assert lib.hasInfix "fail closed" (lib.toLower moduleText);
        assert lib.hasInfix "fail closed" (lib.toLower docsText);
        assert lib.hasInfix "fail-closed" moduleText;
        assert lib.hasInfix "T4 calls this socket" moduleText;
        "bolt_fail_closed_if_verifier_unavailable";

      git_bolt_module_units =
        assert unitPresent on;
        assert readUnitPresent on;
        assert socketPresent on;
        assert readSocketPresent on;
        assert on.config.users.users ? surmount-git-bolt;
        assert liveUser.isSystemUser;
        assert liveUser.group == "surmount-git-bolt";
        assert sc.User == "surmount-git-bolt";
        assert sc.Group == "surmount-git-bolt";
        assert sc.StateDirectory == "surmount-git-bolt";
        assert rsc.StateDirectory == "surmount-git-bolt";
        assert gen.bin == "surmount-git-bolt-verifier";
        assert gen.carbonado_namespace == "gitbolt";
        assert gen.runtime_directory == "surmount-git-bolt";
        assert unitPresent independent;
        assert independent.config.surmount.enable == false;
        assert independent.config.surmount.gitBolt.enable == true;
        "git_bolt_module_units";

      git_bolt_package_and_docs_pins =
        assert lib.hasInfix "surmount-git-bolt-verifier" packageText;
        assert lib.hasInfix "a0e48ca07e2f36365f30993f47318be90508fc1b" packageText;
        assert lib.hasInfix "v6.1.0+b3-3enznhvxfgcv3zge9jq2406sm8p9wrs0bkar4pyzad6hxxywatzh" packageText;
        assert lib.hasInfix "ccc7db559bfaa14c9f854a3fcf67cab2f95d270c" packageText;
        assert lib.hasInfix "1.101.0" packageText;
        assert lib.hasInfix "L2-REG" packageText;
        assert lib.hasInfix "SurmountSystems/git-bolt" packageText;
        assert lib.hasInfix "RuntimeDirectory" moduleText;
        assert lib.hasInfix "surmount-git-bolt" moduleText;
        assert !(lib.hasInfix "python3" (lib.toLower packageText));
        assert !(lib.hasInfix "python3" (lib.toLower moduleText));
        assert lib.hasInfix "a0e48ca07e2f36365f30993f47318be90508fc1b" docsText;
        assert lib.hasInfix "T4 calls this socket" docsText;
        assert lib.hasInfix "horizon" docsText;
        assert lib.hasInfix "surmount-1" docsText;
        assert lib.hasInfix "surmount-2" docsText;
        assert lib.hasInfix "file lock" docsText;
        assert lib.hasInfix "CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t5" docsText;
        assert lib.hasInfix "/home/nixbuilder/surmount-server-dest-parallel/t5/" docsText;
        assert lib.hasInfix "modules/default.nix" docsText;
        assert lib.hasInfix "L2-REG" docsText;
        assert !(lib.hasInfix "—" docsText);
        assert !(lib.hasInfix "…" docsText);
        "git_bolt_package_and_docs_pins";

      git_bolt_receipt_key_file =
        let
          storeKey = evalGitBolt {
            enable = true;
            receiptKeyFile = storeReceiptKeyFile;
          };
          customKey = evalGitBolt {
            enable = true;
            receiptKeyFile = "/var/lib/surmount-git-bolt/custom.receipt.key";
          };
          customSvc = customKey.config.systemd.services.surmount-git-bolt;
          envVal = svc.environment.SURMOUNT_GIT_BOLT_RECEIPT_KEY_FILE or "";
          readEnvVal = readSvc.environment.SURMOUNT_GIT_BOLT_RECEIPT_KEY_FILE or "";
          pkgPin = pkgFn {
            inherit lib;
            git = {
              version = "2.54";
            };
          };
        in
        assert off.options.surmount.gitBolt ? receiptKeyFile;
        assert off.config.surmount.gitBolt.receiptKeyFile == defaultReceiptKeyFile;
        assert on.config.surmount.gitBolt.receiptKeyFile == defaultReceiptKeyFile;
        assert cfg.receiptKeyFile == defaultReceiptKeyFile;
        assert builtins.isString cfg.receiptKeyFile;
        assert lib.hasPrefix "/var/lib/" cfg.receiptKeyFile;
        assert !(lib.hasPrefix "/nix/store/" cfg.receiptKeyFile);
        assert gen.receipt_key_file == defaultReceiptKeyFile;
        assert envVal == defaultReceiptKeyFile;
        assert readEnvVal == defaultReceiptKeyFile;
        assert !(lib.hasAttr "RECEIPT_KEY" svc.environment);
        assert !(lib.hasAttr "RECEIPT_KEY" readSvc.environment);
        assert lib.hasInfix "SURMOUNT_GIT_BOLT_RECEIPT_KEY_FILE" moduleText;
        assert lib.hasInfix "receiptKeyFile" moduleText;
        assert lib.hasInfix defaultReceiptKeyFile moduleText;
        assert refusedWith storeKey "host-local path";
        assert customSvc.environment.SURMOUNT_GIT_BOLT_RECEIPT_KEY_FILE
          == "/var/lib/surmount-git-bolt/custom.receipt.key";
        assert pkgPin.pin.doCheck == true;
        assert pkgPin.doCheck == true;
        "git_bolt_receipt_key_file";

      results = [
        git_bolt_module_default_off
        git_closure_at_least_2_54
        bolt_verify_socket_path
        bolt_fail_closed_if_verifier_unavailable
        git_bolt_module_units
        git_bolt_package_and_docs_pins
        git_bolt_receipt_key_file
      ];
    in
    {
      inherit results;
      ok = results;
    };
in
{
  __functor = _: call;
  __toString =
    _:
    let
      flake = builtins.getFlake "git+file://${toString ./..}";
      system = "x86_64-linux";
      pkgs = flake.inputs.nixpkgs.legacyPackages.${system};
      inherit (flake.inputs.nixpkgs) lib;
    in
    builtins.concatStringsSep "\n" (call { inherit pkgs lib; }).ok;
}
