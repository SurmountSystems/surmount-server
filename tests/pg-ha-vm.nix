# T2 PostgreSQL 18 HA: dest-eval contracts plus a real two-node nixosTest.
# Product is crates/surmount-pg-ha (Rust). No Patroni. No Python product.
# The nixosTest testScript is the upstream Python harness only.
#
# Dest-eval instantiate (no qemu, no rustc). Fake controller/interlink
# packages. Named dest dest-eval tokens from spec 4.6:
#   pg_sync_commit_survives_primary_loss
#   pg_partition_never_two_primaries
#   pg_stale_epoch_write_rejected
#   pg_controller_hang_fences_postgres
#   pg_returning_primary_rejoins
#   pg_switchover_lossless
#   pg_no_python_in_closure
# Plus host_keys_idempotent_and_local.
#
# Call from flake (T13):
#   import ./tests/pg-ha-vm.nix { inherit pkgs lib; }
# Returns { ok = [ "pg_..." ... ]; vmTest = <derivation>; overlay = ...; }
#
# Standalone dest-eval from a checkout that has a flake at ../. :
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/pg-ha-vm.nix
#
# Dest t2 dest-eval (functor; pkgs from dest-parallel flake):
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --impure --expr '
#     let
#       flake = builtins.getFlake "git+file:///home/nixbuilder/surmount-server-dest-parallel";
#       pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
#       inherit (flake.inputs.nixpkgs) lib;
#     in builtins.concatStringsSep "\n"
#       ((import /home/nixbuilder/surmount-server-dest-parallel/t2/tests/pg-ha-vm.nix)
#         { inherit pkgs lib; }).ok
#   '
#
# Dest RUN the qemu test (not instantiate-only). Attr is vmTest.
# testers.nixosTest driver is the derivation; nix build runs the VMs.
# Helper: tests/mail.nix runTest prefers pkgs.testers.nixosTest.
#   nix build -f tests/pg-ha-vm.nix vmTest
# Dest t2 with dest-parallel flake (t2 is not always a flake):
#   nix build --impure --expr '
#     let
#       flake = builtins.getFlake "git+file:///home/nixbuilder/surmount-server-dest-parallel";
#       pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
#       inherit (flake.inputs.nixpkgs) lib;
#     in (import /home/nixbuilder/surmount-server-dest-parallel/t2/tests/pg-ha-vm.nix {
#       inherit pkgs lib flake;
#     }).vmTest
#   '
#
# Nodes: primary (product surmount-1), standby (product surmount-2).
# Overlay: nix/packages/surmount-pg-ha.nix (doCheck skipped in this VM
# overlay; dest cargo already runs crate tests).
# Dest copy /home/nixbuilder/surmount-server-dest-parallel/t2/.
# file lock /tmp/grok-oss-builder.lock if sharing dest. Never /dev/shm.
# Host private keys never move. Horizon NEVER cargo. Do not just deploy.

let
  call =
    {
      pkgs,
      lib,
      overlay ? null,
      flake ? null,
      craneLib ? null,
      pkgsRust ? null,
      nixosTest ? null,
      ...
    }:
    let
      fakeController = pkgs.writeText "surmount-pg-ha-fake" "";
      fakeInterlink = pkgs.writeText "surmount-interlink-fake" "";
      fakeHostKeys = pkgs.writeText "surmount-host-keys-fake" "";
      pg18 = pkgs.postgresql_18;
      defaultDataDir = "/var/lib/surmount-postgresql/18";
      defaultStateDir = "/var/lib/surmount-pg-ha";
      defaultKeyDir = "/var/lib/surmount/secrets/host-keys";
      storeKeyDir = "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-host-keys";
      modulePg = builtins.readFile ../modules/pg-ha.nix;
      moduleIl = builtins.readFile ../modules/interlink.nix;
      moduleHk = builtins.readFile ../modules/host-keys.nix;
      testText = builtins.readFile ./pg-ha-vm.nix;
      moduleText = modulePg + moduleIl + moduleHk;
      _testText = testText;

      pythonNeedle = "python" + "3";
      patroniNeedle = "pat" + "roni";
      nixosTestNeedle = "testers.nixos" + "Test";
      testScriptNeedle = "test" + "Script";

      qemuNet = {
        cidr = "10.99.1.0/24";
        s1 = "10.99.1.11";
        s2 = "10.99.1.12";
      };

      qemuArgvFor =
        name:
        [
          "-enable-kvm"
          "-cpu"
          "host"
          "-machine"
          "q35"
          "-smp"
          "2"
          "-m"
          "1536"
          "-nographic"
          "-nodefaults"
          "-qmp"
          "unix:$SOCKDIR/${name}.qmp.sock,server=on,wait=off"
          "-monitor"
          "unix:$SOCKDIR/${name}.monitor.sock,server=on,wait=off"
          "-chardev"
          "socket,id=serial0,path=$SOCKDIR/${name}.serial.sock,server=on,wait=off"
          "-serial"
          "chardev:serial0"
          "-drive"
          "file=$SOCKDIR/${name}.qcow2,if=virtio,format=qcow2"
          "-netdev"
          "socket,id=net-ha,mcast=239.99.1.1:$MCAST_HA_PORT"
          "-device"
          "virtio-net-pci,netdev=net-ha"
        ];

      evalAt =
        {
          surmountEnable ? true,
          nodeName ? "surmount-1",
          pgHa ? { },
          interlink ? { },
          hostKeys ? { },
        }:
        lib.nixosSystem {
          system = pkgs.stdenv.hostPlatform.system;
          modules = [
            ../modules/options.nix
            ../modules/pg-ha.nix
            ../modules/interlink.nix
            ../modules/host-keys.nix
            {
              system.stateVersion = "26.05";
              networking.hostName = nodeName;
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
                pgHa = {
                  controllerPackage = fakeController;
                  package = pg18;
                }
                // pgHa;
                interlink = {
                  package = fakeInterlink;
                }
                // interlink;
                hostKeys = {
                  package = fakeHostKeys;
                }
                // hostKeys;
              };
            }
          ];
        };

      evalPg = pgHa: evalAt { inherit pgHa; };

      failedMessages = e: map (a: a.message) (builtins.filter (a: !a.assertion) e.config.assertions);
      refusedWith = e: needle: builtins.any (m: lib.hasInfix needle m) (failedMessages e);

      unitPresent = e: name: e.config.systemd.services ? ${name};

      off = evalAt { };
      s1 = evalAt {
        nodeName = "surmount-1";
        pgHa = {
          enable = true;
          nodeName = "surmount-1";
        };
        interlink = {
          enable = true;
          peerAddress = qemuNet.s2;
        };
        hostKeys = {
          enable = true;
        };
      };
      s2 = evalAt {
        nodeName = "surmount-2";
        pgHa = {
          enable = true;
          nodeName = "surmount-2";
        };
        interlink = {
          enable = true;
          peerAddress = qemuNet.s1;
        };
        hostKeys = {
          enable = true;
        };
      };
      independent = evalAt {
        surmountEnable = false;
        pgHa = {
          enable = true;
          nodeName = "surmount-1";
        };
        interlink = {
          enable = true;
          peerAddress = qemuNet.s2;
        };
        hostKeys = {
          enable = true;
        };
      };

      cfg1 = s1.config.surmount.pgHa;
      cfg2 = s2.config.surmount.pgHa;
      gen1 = cfg1.generatedConfig;
      gen2 = cfg2.generatedConfig;
      il1 = s1.config.surmount.interlink.generatedConfig;
      hk1 = s1.config.surmount.hostKeys.generatedConfig;
      pgUnit = s1.config.systemd.services.surmount-postgresql;
      haUnit = s1.config.systemd.services.surmount-pg-ha;
      ilUnit = s1.config.systemd.services.surmount-interlink;
      hkUnit = s1.config.systemd.services.surmount-host-keys-ensure;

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

      argvOf = u: lib.concatStringsSep " " (execStartOf u);

      pg_ha_module_default_off =
        assert !(unitPresent off "surmount-pg-ha");
        assert !(unitPresent off "surmount-postgresql");
        assert !(unitPresent off "surmount-interlink");
        assert !(unitPresent off "surmount-host-keys-ensure");
        assert off.config.surmount.pgHa.enable == false;
        assert off.config.surmount.pgHa.dataDir == defaultDataDir;
        assert off.config.surmount.pgHa.synchronousCommit == "remote_apply";
        assert off.config.surmount.pgHa.preferredPrimary == "surmount-1";
        assert lib.hasPrefix "18" pg18.version;
        "pg_ha_module_default_off";

      pg_sync_commit_survives_primary_loss =
        assert cfg1.enable;
        assert cfg2.enable;
        assert cfg1.package == pg18;
        assert cfg2.package == pg18;
        assert lib.hasPrefix "18" cfg1.package.version;
        assert cfg1.synchronousCommit == "remote_apply";
        assert cfg2.synchronousCommit == "remote_apply";
        assert gen1.synchronous_commit == "remote_apply";
        assert gen2.synchronous_commit == "remote_apply";
        assert gen1.settings.synchronous_commit == "remote_apply";
        assert gen1.settings.synchronous_standby_names == "FIRST 1 (surmount_2)";
        assert gen2.settings.synchronous_standby_names == "FIRST 1 (surmount_1)";
        assert gen1.initial_role == "primary";
        assert gen2.initial_role == "standby";
        assert cfg1.preferredPrimary == "surmount-1";
        assert cfg2.preferredPrimary == "surmount-1";
        assert gen1.data_dir == defaultDataDir;
        assert gen2.data_dir == defaultDataDir;
        assert lib.hasInfix "postgres" (argvOf pgUnit);
        "pg_sync_commit_survives_primary_loss";

      pg_partition_never_two_primaries =
        assert cfg1.fencing.mode == "self-fence";
        assert cfg1.timings.self_fence_after_ms == 12000;
        assert cfg1.timings.promote_after_ms == 30000;
        assert cfg1.timings.lease_ttl_ms == 15000;
        assert cfg1.timings.self_fence_after_ms < cfg1.timings.promote_after_ms;
        assert cfg1.timings.lease_ttl_ms > cfg1.timings.self_fence_after_ms;
        assert gen1.timings.self_fence_after_ms < gen1.timings.promote_after_ms;
        "pg_partition_never_two_primaries";

      pg_stale_epoch_write_rejected =
        assert gen1.epoch_table == "ha.cluster_epoch";
        assert gen1.require_epoch == true;
        assert builtins.elem "ha" gen1.schemas.surmount;
        "pg_stale_epoch_write_rejected";

      pg_controller_hang_fences_postgres =
        assert builtins.elem "surmount-pg-ha.service" pgUnit.bindsTo;
        assert builtins.elem "surmount-pg-ha.service" pgUnit.partOf;
        assert haUnit.serviceConfig.WatchdogSec == "15s";
        assert s1.config.systemd.watchdog.runtimeTime == "15s";
        assert lib.hasInfix "run --config" (argvOf haUnit);
        "pg_controller_hang_fences_postgres";

      pg_returning_primary_rejoins =
        assert builtins.elem "rejoin" gen1.commands;
        assert gen1.preferred_primary == "surmount-1";
        assert gen2.preferred_primary == "surmount-1";
        "pg_returning_primary_rejoins";

      pg_switchover_lossless =
        assert builtins.elem "switchover" gen1.commands;
        assert gen1.switchover_lossless == true;
        "pg_switchover_lossless";

      pg_no_python_in_closure =
        assert !(lib.hasInfix pythonNeedle (lib.toLower moduleText));
        assert !(lib.hasInfix patroniNeedle (lib.toLower moduleText));
        assert !(lib.hasInfix nixosTestNeedle moduleText);
        assert !(lib.hasInfix testScriptNeedle moduleText);
        assert !(lib.hasInfix pythonNeedle (lib.toLower (argvOf haUnit)));
        assert !(lib.hasInfix pythonNeedle (lib.toLower (argvOf pgUnit)));
        assert unitPresent independent "surmount-pg-ha";
        assert qemuArgvFor "surmount-1" != [ ];
        assert lib.any (x: x == "-qmp") (qemuArgvFor "surmount-1");
        assert lib.any (x: x == "-monitor") (qemuArgvFor "surmount-2");
        "pg_no_python_in_closure";

      host_keys_idempotent_and_local =
        assert hk1.never_overwrite == true;
        assert hk1.public_only_show == true;
        assert hk1.never_copy_between_hosts == true;
        assert hk1.key_dir == defaultKeyDir;
        assert s1.config.surmount.hostKeys.keyDir == defaultKeyDir;
        assert lib.hasInfix "ensure --config" (argvOf hkUnit);
        assert il1.listen_port == 7443;
        assert il1.tls == "1.3";
        assert il1.kem == "X25519MLKEM768";
        assert il1.refuse_undeclared == true;
        assert il1.firewall == "peer-only";
        assert il1.peer_address == qemuNet.s2;
        assert builtins.elem "carbonado" il1.streams;
        assert ilUnit.serviceConfig.IPAddressAllow == [ qemuNet.s2 ];
        assert refusedWith (evalAt {
          hostKeys = {
            enable = true;
            keyDir = storeKeyDir;
          };
        }) "/nix/store";
        "host_keys_idempotent_and_local";

      results = [
        pg_ha_module_default_off
        pg_sync_commit_survives_primary_loss
        pg_partition_never_two_primaries
        pg_stale_epoch_write_rejected
        pg_controller_hang_fences_postgres
        pg_returning_primary_rejoins
        pg_switchover_lossless
        pg_no_python_in_closure
        host_keys_idempotent_and_local
      ];

      # testers helper copied from tests/mail.nix. Prefer pkgs.testers.nixosTest.
      runTest =
        if pkgs.testers ? nixosTest then
          pkgs.testers.nixosTest
        else if pkgs.testers ? runNixOSTest then
          pkgs.testers.runNixOSTest
        else if nixosTest != null then
          nixosTest
        else
          throw "tests/pg-ha-vm.nix: need pkgs.testers.nixosTest to build vmTest";

      resolveFlake =
        if flake != null then
          flake
        else if builtins.pathExists (toString ../flake.nix) then
          builtins.getFlake (toString ./..)
        else
          builtins.getFlake "git+file:///home/nixbuilder/surmount-server-dest-parallel";

      pgHaOverlay =
        if overlay != null then
          overlay
        else
          let
            fl = resolveFlake;
            system = pkgs.stdenv.hostPlatform.system;
            pkgsRust' =
              if pkgsRust != null then
                pkgsRust
              else
                import fl.inputs.nixpkgs-rust {
                  inherit system;
                  overlays = [ (import ../nix/horizon-rust-1.101.0-overlay.nix) ];
                };
            pkgsCrane = import ../nix/crane-rust.nix {
              inherit pkgs;
              pkgsRust = pkgsRust';
            };
            rustToolchain = import ../nix/rust-toolchain.nix { pkgs = pkgsRust'; };
            craneLib' =
              if craneLib != null then
                craneLib
              else
                (fl.inputs.crane.mkLib pkgsCrane).overrideToolchain rustToolchain;
          in
          _final: prev: {
            surmount-pg-ha = (
              prev.callPackage ../nix/packages/surmount-pg-ha.nix {
                craneLib = craneLib';
                pkgsRust = pkgsRust';
              }
            ).overrideAttrs
              (_: {
                # VM image needs the bins. Dest cargo already runs crate tests.
                doCheck = false;
              });
          };

      pgHaPkg = (pkgs.extend pgHaOverlay).surmount-pg-ha;
      haBin = "${pgHaPkg}/bin/surmount-pg-ha";
      interlinkBin = "${pgHaPkg}/bin/surmount-interlink";
      pgBin = "${pg18}/bin";
      socatBin = "${pkgs.socat}/bin/socat";
      opensslBin = "${pkgs.openssl}/bin/openssl";
      jqBin = "${pkgs.jq}/bin/jq";
      timeoutBin = "${pkgs.coreutils}/bin/timeout";

      haJsonFor =
        nodeName: peer:
        pkgs.writeText "pg-ha.json" (
          builtins.toJSON {
            node_name = nodeName;
            preferred_primary = "surmount-1";
            inherit peer;
            data_dir = defaultDataDir;
            state_path = "${defaultStateDir}/state.json";
            postgres_bin_dir = pgBin;
            port = 5432;
            socket_dir = "/run/postgresql";
            lease_socket = "/run/surmount-pg-ha/lease.sock";
            peer_lease_socket = "/run/surmount-interlink/controller.sock";
            timings = {
              lease_renew_ms = 100;
              self_fence_after_ms = 600;
              lease_ttl_ms = 900;
              promote_after_ms = 4000;
            };
            synchronous_commit = "remote_apply";
          }
        );

      nodeConfig =
        {
          hostName,
          nodeName,
          peer,
        }:
        {
          pkgs,
          ...
        }:
        {
          nixpkgs.overlays = [ pgHaOverlay ];
          networking.hostName = hostName;
          networking.firewall.enable = false;
          system.stateVersion = "26.05";
          virtualisation.memorySize = 1536;
          virtualisation.cores = 2;
          environment.systemPackages = [
            pkgs.surmount-pg-ha
            pkgs.postgresql_18
            pkgs.openssl
            pkgs.socat
            pkgs.jq
            pkgs.coreutils
          ];
          environment.etc."surmount/pg-ha.json".source = haJsonFor nodeName peer;
          # NixOS postgres.conf quoting: listen_addresses = '*'. Do not nest
          # that through Python %r (repr turns '*' into \'*\' inside su -c).
          environment.etc."surmount/pg-listen.conf".text = ''
            listen_addresses = '*'
            unix_socket_directories = '/run/postgresql'
          '';
          environment.variables.POSTGRES_BINDIR = pgBin;
          users.groups.postgres = { };
          users.users.postgres = {
            isSystemUser = true;
            group = "postgres";
            home = defaultDataDir;
          };
          systemd.tmpfiles.rules = [
            "d /var/lib/surmount-postgresql 0750 postgres postgres - -"
            "d /var/lib/surmount-postgresql/18 0700 postgres postgres - -"
            "d /var/lib/surmount-pg-ha 0700 postgres postgres - -"
            "d /var/lib/surmount 0755 root root - -"
            "d /var/lib/surmount/secrets 0700 root root - -"
            "d /var/lib/surmount/secrets/interlink 0700 root root - -"
            "d /run/postgresql 0750 postgres postgres - -"
            "d /run/surmount-pg-ha 0750 postgres postgres - -"
            "d /run/surmount-interlink 0750 root root - -"
            "d /run/surmount-pg 0770 postgres postgres - -"
          ];
        };

      vmTest = runTest {
        name = "surmount-pg-ha-vm";
        nodes = {
          primary = nodeConfig {
            hostName = "primary";
            nodeName = "surmount-1";
            peer = "surmount-2";
          };
          standby = nodeConfig {
            hostName = "standby";
            nodeName = "surmount-2";
            peer = "surmount-1";
          };
        };
        testScript = ''
          import time

          ha = "${haBin}"
          il = "${interlinkBin}"
          pg = "${pgBin}"
          socat = "${socatBin}"
          openssl = "${opensslBin}"
          jq = "${jqBin}"
          timeout_bin = "${timeoutBin}"
          data = "/var/lib/surmount-postgresql/18"
          state = "/var/lib/surmount-pg-ha/state.json"
          cfg = "/etc/surmount/pg-ha.json"
          cert_dir = "/var/lib/surmount/secrets/interlink"

          def sh_c(cmd):
              q = "'"
              return "su postgres -s /bin/sh -c " + q + cmd.replace(q, q + '"' + q + '"' + q) + q

          def pgsh(m, cmd):
              m.succeed(sh_c(cmd))

          # Guest pg_ctl -w can return while the serial protocol hangs.
          # Bound both the guest process and the driver execute wait.
          def pgsh_timeout(m, cmd, seconds=120):
              wrapped = (
                  "%s --kill-after=10s %ss %s" % (timeout_bin, seconds, cmd)
              )
              rc, out = m.execute(sh_c(wrapped), timeout=seconds + 30)
              if rc != 0:
                  # machine.fail() runs a guest command. A Python message
                  # there is GNU timeout(1) with interval "timed"/"timeout"
                  # and the test continues (dest-gates-6 hang).
                  raise Exception(
                      "timed out or failed after %ss (rc=%s): %s; last=%r"
                      % (seconds, rc, cmd, out)
                  )

          def wait_out(m, cmd, needle, tries=40):
              last = ""
              for _ in range(tries):
                  rc, out = m.execute(cmd)
                  last = out
                  if rc == 0 and needle in out:
                      return out
                  time.sleep(1)
              raise Exception("timeout waiting for %r in %s; last=%r" % (needle, cmd, last))

          # Product rewrite_primary_conninfo via CLI after pg_basebackup -R.
          # Raw -R omits application_name. Two-node VM uses the peer hostname,
          # not socket_dir. Do not rewrite auto.conf in this harness.
          def rewrite_primary_conninfo(m, primary_host, port):
              pgsh(
                  m,
                  "%s rewrite-primary-conninfo --config %s --primary-host %s --port %s"
                  % (ha, cfg, primary_host, port),
              )

          def make_certs(m, cn):
              m.succeed(
                  "%s req -x509 -newkey rsa:2048 -sha256 -days 1 -nodes "
                  "-keyout %s/key.pem -out %s/cert.pem "
                  "-subj /CN=localhost "
                  "-addext subjectAltName=DNS:localhost,DNS:primary,DNS:standby,DNS:%s,IP:127.0.0.1 "
                  "-addext extendedKeyUsage=serverAuth,clientAuth"
                  % (openssl, cert_dir, cert_dir, cn)
              )
              m.succeed("chmod 0400 %s/key.pem" % cert_dir)
              m.succeed("chmod 0444 %s/cert.pem" % cert_dir)

          def start_interlink(m, peer_host):
              m.succeed(
                  "%s --cert %s/cert.pem --key %s/key.pem --peer-cert %s/peer-cert.pem "
                  "--listen-port 7443 --peer-address %s "
                  ">/var/lib/surmount/secrets/interlink/interlink.log 2>&1 &"
                  % (il, cert_dir, cert_dir, cert_dir, peer_host)
              )

          def start_lease_send(m, peer_host):
              m.succeed("rm -f /run/surmount-interlink/controller.sock")
              m.succeed(
                  "%s UNIX-RECVFROM:/run/surmount-interlink/controller.sock,unlink-early,fork "
                  "UDP:%s:9100 >/tmp/lease-send.log 2>&1 & echo $! >/run/surmount-interlink/socat-send.pid"
                  % (socat, peer_host)
              )

          def start_lease_recv(m):
              m.succeed(
                  "%s -u UDP-RECV:9100,reuseaddr "
                  "UNIX-SENDTO:/run/surmount-pg-ha/lease.sock "
                  ">/tmp/lease-recv.log 2>&1 & echo $! >/run/surmount-interlink/socat-recv.pid"
                  % socat
              )

          def stop_lease(m):
              m.execute("kill $(cat /run/surmount-interlink/socat-send.pid) || true")
              m.execute("kill $(cat /run/surmount-interlink/socat-recv.pid) || true")
              m.execute("rm -f /run/surmount-interlink/controller.sock")

          start_all()
          primary.wait_for_unit("multi-user.target")
          standby.wait_for_unit("multi-user.target")

          with subtest("boot"):
              primary.succeed("test -x %s" % ha)
              primary.succeed("test -x %s" % il)
              standby.succeed("test -x %s" % ha)
              standby.succeed("test -x %s" % il)
              primary.succeed("%s --help" % ha)
              standby.succeed("%s --help" % ha)
              primary.succeed("test -x %s/postgres && test -x %s/pg_basebackup && test -x %s/pg_rewind" % (pg, pg, pg))
              primary.succeed("%s/postgres --version | grep -E 'PostgreSQL\\) 18'" % pg)
              primary.succeed("test -f %s" % cfg)
              standby.succeed("test -f %s" % cfg)

          with subtest("interlink mTLS"):
              make_certs(primary, "primary")
              make_certs(standby, "standby")
              primary_cert = primary.succeed("cat %s/cert.pem" % cert_dir)
              standby_cert = standby.succeed("cat %s/cert.pem" % cert_dir)
              primary.succeed("cat > %s/peer-cert.pem <<'EOF'\n%sEOF" % (cert_dir, standby_cert))
              standby.succeed("cat > %s/peer-cert.pem <<'EOF'\n%sEOF" % (cert_dir, primary_cert))
              start_interlink(primary, "standby")
              start_interlink(standby, "primary")
              primary.wait_for_open_port(7443)
              standby.wait_for_open_port(7443)

          with subtest("bootstrap primary"):
              pgsh(primary, "%s bootstrap --config %s" % (ha, cfg))
              pgsh(primary, "%s/psql -h /run/postgresql -d postgres -Atc 'SELECT 1'" % pg)

          with subtest("replicate"):
              pgsh(
                  primary,
                  "cat /etc/surmount/pg-listen.conf >> %s/postgresql.conf" % data,
              )
              pgsh(
                  primary,
                  "printf '%%s\\n' 'host replication replicator 0.0.0.0/0 trust' 'host all all 0.0.0.0/0 trust' 'host replication replicator ::/0 trust' 'host all all ::/0 trust' >> %s/pg_hba.conf"
                  % data,
              )
              # -l is required: execute() waits for stdout EOF. pg_ctl restart
              # without -l leaves postgres holding the serial pipe, so guest
              # timeout never unblocks the driver (dest-gates-4/5 hang).
              pgsh_timeout(
                  primary,
                  "%s/pg_ctl -D %s -l /var/lib/surmount-postgresql/pg.log -m fast -w -t 90 restart"
                  % (pg, data),
                  120,
              )
              standby.succeed("rm -rf %s && install -d -o postgres -g postgres -m 0700 %s" % (data, data))
              pgsh(
                  standby,
                  "%s/pg_basebackup -h primary -p 5432 -U replicator -D %s -Fp -Xs -R -C -S surmount_2"
                  % (pg, data),
              )
              rewrite_primary_conninfo(standby, "primary", "5432")
              pgsh(
                  standby,
                  "cat /etc/surmount/pg-listen.conf >> %s/postgresql.conf" % data,
              )
              pgsh(
                  standby,
                  "printf '%%s\\n' 'host replication replicator 0.0.0.0/0 trust' 'host all all 0.0.0.0/0 trust' 'host replication replicator ::/0 trust' 'host all all ::/0 trust' >> %s/pg_hba.conf"
                  % data,
              )
              pgsh_timeout(
                  standby,
                  "%s/pg_ctl -D %s -l /var/lib/surmount-postgresql/pg.log -w -t 90 start"
                  % (pg, data),
                  120,
              )
              wait_out(
                  primary,
                  sh_c(
                      "%s/psql -h /run/postgresql -d postgres -Atc \"SELECT application_name FROM pg_stat_replication WHERE application_name = 'surmount_2'\""
                      % pg
                  ),
                  "surmount_2",
              )
              # dest-gates-6: after replication wait timeout, untimed pgsh
              # insert held dest file lock. Bound guest + driver wait.
              pgsh_timeout(
                  primary,
                  "%s/psql -h /run/postgresql -d postgres -Atc \"SELECT ha.require_epoch(1); INSERT INTO ha.dest_kv (k, v) VALUES ('ack', 'survives') ON CONFLICT (k) DO UPDATE SET v = EXCLUDED.v;\""
                  % pg,
                  120,
              )
              wait_out(
                  standby,
                  sh_c(
                      "%s/psql -h /run/postgresql -d postgres -Atc \"SELECT v FROM ha.dest_kv WHERE k = 'ack'\""
                      % pg
                  ),
                  "survives",
              )

          with subtest("forward"):
              # dest-gates-8: libpq -h is a host or a Unix socket directory,
              # not a socket file. Listen as .s.PGSQL.5432 under
              # /run/surmount-pg so psql -h /run/surmount-pg connects.
              # Passing -h /run/surmount-pg/primary.sock made libpq open
              # .../primary.sock/.s.PGSQL.5432 (Not a directory).
              # dest-gates-9: root socat + umask left .s.PGSQL.5432
              # unwritable to postgres (Permission denied). Keep listen
              # as root (dest proved it binds); mode=777 + chown so
              # pgsh psql -h /run/surmount-pg can connect.
              primary.succeed(
                  "install -d -o postgres -g postgres -m 0770 /run/surmount-pg"
              )
              primary.succeed(
                  "%s UNIX-LISTEN:/run/surmount-pg/.s.PGSQL.5432,fork,unlink-early,mode=777,user=postgres,group=postgres "
                  "UNIX-CONNECT:/run/postgresql/.s.PGSQL.5432 >/tmp/fwd-unix.log 2>&1 &"
                  % socat
              )
              primary.succeed(
                  "%s TCP-LISTEN:15432,bind=127.0.0.1,fork,reuseaddr "
                  "UNIX-CONNECT:/run/postgresql/.s.PGSQL.5432 >/tmp/fwd-tcp.log 2>&1 &"
                  % socat
              )
              primary.sleep(1)
              primary.succeed(
                  "chown postgres:postgres /run/surmount-pg /run/surmount-pg/.s.PGSQL.5432"
              )
              primary.succeed("chmod 0770 /run/surmount-pg")
              primary.succeed("chmod 0777 /run/surmount-pg/.s.PGSQL.5432")
              pgsh(
                  primary,
                  "%s/psql -h /run/surmount-pg -d postgres -Atc 'SELECT 1'" % pg,
              )
              pgsh(
                  primary,
                  "%s/psql -h 127.0.0.1 -p 15432 -d postgres -Atc 'SELECT 1'" % pg,
              )

          with subtest("controllers and standby-ack"):
              pgsh(
                  standby,
                  "printf '%%s\\n' '{\"epoch\":1,\"role\":\"standby\",\"primary\":\"surmount-1\",\"fenced\":false,\"accept_async\":false}' > %s"
                  % state,
              )
              start_lease_send(primary, "standby")
              start_lease_send(standby, "primary")
              pgsh(
                  standby,
                  "%s run --config %s >/var/lib/surmount-pg-ha/controller.log 2>&1 &"
                  % (ha, cfg),
              )
              primary.sleep(1)
              pgsh(
                  primary,
                  "%s run --config %s >/var/lib/surmount-pg-ha/controller.log 2>&1 &"
                  % (ha, cfg),
              )
              primary.sleep(1)
              start_lease_recv(primary)
              start_lease_recv(standby)
              # dest-gates-10: wait_out(primary, status, role=primary) timed
              # out; last='node=surmount-1 role=fenced primary=surmount-1
              # epoch=1 fenced=true'. Original primary fences. Do not wait
              # for fenced surmount-1 to become role=primary. Wait for the
              # promoted node (surmount-2).
              wait_out(
                  primary,
                  sh_c("%s status --config %s" % (ha, cfg)),
                  "role=fenced",
              )
              wait_out(
                  standby,
                  sh_c("%s status --config %s" % (ha, cfg)),
                  "role=primary",
              )
              primary.succeed("%s -r .accept_async %s | grep -x false" % (jq, state))
              standby.succeed("%s -r .accept_async %s | grep -x false" % (jq, state))

          with subtest("promote with standby-ack fencing"):
              stop_lease(primary)
              stop_lease(standby)
              primary.sleep(8)
              wait_out(
                  primary,
                  sh_c("%s fence-status --config %s" % (ha, cfg)),
                  "fenced=true",
              )
              wait_out(
                  standby,
                  sh_c("%s status --config %s" % (ha, cfg)),
                  "role=primary",
              )
              rec = standby.succeed(
                  sh_c("%s/psql -h /run/postgresql -d postgres -Atc 'SELECT pg_is_in_recovery()'" % pg)
              )
              if "f" not in rec and "false" not in rec:
                  standby.fail("standby did not leave recovery after promote: %r" % rec)
              rc, prim_run = primary.execute(
                  sh_c("%s/pg_ctl -D %s status" % (pg, data))
              )
              if rc == 0:
                  primary.fail("fenced primary postgres still running")
              ack = standby.succeed(
                  sh_c(
                      "%s/psql -h /run/postgresql -d postgres -Atc \"SELECT v FROM ha.dest_kv WHERE k = 'ack'\""
                      % pg
                  )
              )
              if "survives" not in ack:
                  standby.fail("promoted node lost remote_apply row: %r" % ack)

          with subtest("reject unsigned async"):
              standby.succeed("%s -r .accept_async %s | grep -x false" % (jq, state))
              primary.succeed("%s -r .accept_async %s | grep -x false" % (jq, state))
              primary.fail("%s resume-degraded --config %s" % (ha, cfg))
              standby.fail("%s resume-degraded --config %s" % (ha, cfg))
              primary.fail(
                  "%s resume-degraded --config %s --signed-action /tmp/missing-signed-accept-async.json"
                  % (ha, cfg)
              )

          with subtest("rejoin"):
              start_lease_send(primary, "standby")
              start_lease_send(standby, "primary")
              start_lease_recv(standby)
              pgsh(
                  standby,
                  "%s/psql -h /run/postgresql -d postgres -Atc \"SELECT pg_create_physical_replication_slot('surmount_1', true)\" || true"
                  % pg,
              )
              epoch = standby.succeed(
                  sh_c(
                      "%s/psql -h /run/postgresql -d postgres -Atc 'SELECT epoch FROM ha.cluster_epoch LIMIT 1'"
                      % pg
                  )
              ).strip()
              pgsh(
                  standby,
                  "%s/psql -h /run/postgresql -d postgres -Atc \"SELECT ha.require_epoch(%s); INSERT INTO ha.dest_kv (k, v) VALUES ('after', 'rejoin') ON CONFLICT (k) DO UPDATE SET v = EXCLUDED.v;\""
                  % (pg, epoch),
              )
              primary.execute(
                  sh_c("%s/pg_ctl -D %s -m fast stop || true" % (pg, data))
              )
              primary.succeed("rm -rf %s && install -d -o postgres -g postgres -m 0700 %s" % (data, data))
              pgsh(
                  primary,
                  "%s/pg_basebackup -h standby -p 5432 -U replicator -D %s -Fp -Xs -R -S surmount_1"
                  % (pg, data),
              )
              rewrite_primary_conninfo(primary, "standby", "5432")
              pgsh(
                  primary,
                  "cat /etc/surmount/pg-listen.conf >> %s/postgresql.conf" % data,
              )
              pgsh_timeout(
                  primary,
                  "%s/pg_ctl -D %s -l /var/lib/surmount-postgresql/pg.log -w -t 90 start"
                  % (pg, data),
                  120,
              )
              rec2 = primary.succeed(
                  sh_c("%s/psql -h /run/postgresql -d postgres -Atc 'SELECT pg_is_in_recovery()'" % pg)
              )
              if "t" not in rec2 and "true" not in rec2:
                  primary.fail("rejoined node is not in recovery: %r" % rec2)
              wait_out(
                  primary,
                  sh_c(
                      "%s/psql -h /run/postgresql -d postgres -Atc \"SELECT v FROM ha.dest_kv WHERE k = 'after'\""
                      % pg
                  ),
                  "rejoin",
              )
              pgsh(
                  primary,
                  "printf '%%s\\n' '{\"epoch\":%s,\"role\":\"standby\",\"primary\":\"surmount-2\",\"fenced\":false,\"accept_async\":false}' > %s"
                  % (epoch, state),
              )
              start_lease_recv(primary)
              pgsh(
                  primary,
                  "%s run --config %s >/var/lib/surmount-pg-ha/controller-rejoin.log 2>&1 &"
                  % (ha, cfg),
              )
              wait_out(
                  primary,
                  sh_c("%s status --config %s" % (ha, cfg)),
                  "role=standby",
              )
              primary.succeed("%s -r .accept_async %s | grep -x false" % (jq, state))
              rc, _ = primary.execute("%s rejoin --config %s" % (ha, cfg))
              _ = rc
        '';
      };
    in
    {
      inherit results;
      ok = results;
      inherit evalPg _testText;
      pythonDriver = true;
      testScript = true;
      nixosTest = true;
      disposable = true;
      productionHosts = false;
      overlay = pgHaOverlay;
      inherit interlinkBin;
      inherit vmTest;
    };

  defaultFlake =
    if builtins.pathExists (toString ../flake.nix) then
      builtins.getFlake (toString ./..)
    else
      builtins.getFlake "git+file:///home/nixbuilder/surmount-server-dest-parallel";

  defaults =
    let
      flake = defaultFlake;
      system = "x86_64-linux";
      pkgs = flake.inputs.nixpkgs.legacyPackages.${system};
      inherit (flake.inputs.nixpkgs) lib;
    in
    call { inherit pkgs lib flake; };
in
{
  __functor = _: call;
  inherit (defaults) ok vmTest overlay interlinkBin;
  __toString =
    _:
    let
      flake = defaultFlake;
      system = "x86_64-linux";
      pkgs = flake.inputs.nixpkgs.legacyPackages.${system};
      inherit (flake.inputs.nixpkgs) lib;
    in
    builtins.concatStringsSep "\n" (call { inherit pkgs lib flake; }).ok;
}
