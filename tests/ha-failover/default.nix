# HA failover drill check. Spec section 8.
# Dest-eval instantiate only. Disposable QEMU VMs. Rust crate drives QEMU.
# No Python. No NixOS python driver.
# Not live surmount-1. Not live surmount-2.
#
# Named dest dest-eval tokens:
#   ha_failover_four_nodes
#   ha_failover_qemu_qmp_monitor_serial_disks_network
#   ha_failover_no_python_testscript
#   ha_failover_named_drills
#   ha_failover_not_live_hosts
#   ha_failover_keys_never_copied
#   ha_failover_splora_rpc_not_onion
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/ha-failover/default.nix
#
# Flake (L2-0 / L2-REG): import ./tests/ha-failover { inherit pkgs lib; }
# checks.x86_64-linux.ha-failover-drill is registered by L2-0, not this file.
# crates/surmount-ha-drill (L3 4-2) consumes cluster / qemuExposures.

let
  call =
    {
      pkgs,
      lib,
      flake ? null,
    }:
    let
      _flake = flake;
      fixtures = import ./fixtures.nix { inherit lib; };
      nodesLib = import ./nodes.nix { inherit lib fixtures; };

      srcDefault = builtins.readFile ./default.nix;
      srcNodes = builtins.readFile ./nodes.nix;
      srcFixtures = builtins.readFile ./fixtures.nix;
      srcAll = srcDefault + srcNodes + srcFixtures;

      hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;

      # Concatenate so this file can name the refuse list without matching it.
      forbiddenDriverNeedles = [
        ("python" + "3")
        ("testers" + ".nixosTest")
        ("make-test" + "-python")
        ("python" + "TestDriver")
        ("nixos/lib/" + "testing")
        ("driver" + ".py")
      ];

      evalOne =
        name:
        nodesLib.evalGuest { inherit pkgs; } fixtures.nodes.${name};

      evals = lib.genAttrs fixtures.nodeNames evalOne;

      cfg = name: evals.${name}.config;

      qemuNeedles = [
        "qmpSocket"
        "monitorSocket"
        "serialSocket"
        "virtioSerialSocket"
        "diskImage"
      ];

      ha_failover_four_nodes =
        let
          names = fixtures.nodeNames;
          expected = [
            "surmount-1"
            "surmount-2"
            "surmount-witness"
            "client"
          ];
          s1 = cfg "surmount-1";
          s2 = cfg "surmount-2";
          w = cfg "surmount-witness";
          c = cfg "client";
        in
        if names != expected then
          throw "ha_failover_four_nodes: nodeNames must be surmount-1 surmount-2 surmount-witness client"
        else if s1.networking.hostName != "surmount-1" then
          throw "ha_failover_four_nodes: surmount-1 hostname"
        else if s2.networking.hostName != "surmount-2" then
          throw "ha_failover_four_nodes: surmount-2 hostname"
        else if w.networking.hostName != "surmount-witness" then
          throw "ha_failover_four_nodes: surmount-witness hostname"
        else if c.networking.hostName != "client" then
          throw "ha_failover_four_nodes: client hostname"
        else if s1.networking.domain != "ha-drill.test" then
          throw "ha_failover_four_nodes: drill domain"
        else if !s1.services.postgresql.enable then
          throw "ha_failover_four_nodes: surmount-1 postgresql"
        else if !s2.services.postgresql.enable then
          throw "ha_failover_four_nodes: surmount-2 postgresql"
        else if !w.services.postgresql.enable then
          throw "ha_failover_four_nodes: witness postgresql"
        else if c.services.postgresql.enable then
          throw "ha_failover_four_nodes: client must not run postgresql"
        else if !s1.surmount.ha.enable then
          throw "ha_failover_four_nodes: surmount-1 ha slots"
        else if !s2.surmount.ha.enable then
          throw "ha_failover_four_nodes: surmount-2 ha slots"
        else
          "ha_failover_four_nodes";

      ha_failover_qemu_qmp_monitor_serial_disks_network =
        let
          missing =
            lib.concatLists (
              map (
                name:
                let
                  exp = nodesLib.qemuExposures.${name};
                in
                lib.filter (k: !(exp ? ${k}) || exp.${k} == null || exp.${k} == "") qemuNeedles
                ++ lib.optional (!(exp ? qemuArgv) || builtins.length exp.qemuArgv < 8) "qemuArgv"
                ++ lib.optional (!(exp.networks ? ha) || !(exp.networks ? public)) "networks"
              ) fixtures.nodeNames
            );
          argvBlob = lib.concatStringsSep " " (
            lib.concatMap (n: nodesLib.qemuExposures.${n}.qemuArgv) fixtures.nodeNames
          );
        in
        if missing != [ ] then
          throw "ha_failover_qemu_qmp_monitor_serial_disks_network: missing ${lib.concatStringsSep "," missing}"
        else if !hasInfix "-qmp" argvBlob then
          throw "ha_failover_qemu_qmp_monitor_serial_disks_network: QMP missing from qemuArgv"
        else if !hasInfix "-monitor" argvBlob then
          throw "ha_failover_qemu_qmp_monitor_serial_disks_network: monitor missing from qemuArgv"
        else if !hasInfix "serial0" argvBlob then
          throw "ha_failover_qemu_qmp_monitor_serial_disks_network: serial missing from qemuArgv"
        else if !hasInfix "virtio-serial" argvBlob then
          throw "ha_failover_qemu_qmp_monitor_serial_disks_network: virtio-serial missing from qemuArgv"
        else if !hasInfix ".qcow2" argvBlob then
          throw "ha_failover_qemu_qmp_monitor_serial_disks_network: disk missing from qemuArgv"
        else if !hasInfix "mcast=" argvBlob then
          throw "ha_failover_qemu_qmp_monitor_serial_disks_network: mcast network missing from qemuArgv"
        else if !hasInfix "net-ha" argvBlob then
          throw "ha_failover_qemu_qmp_monitor_serial_disks_network: net-ha missing"
        else if !hasInfix "net-pub" argvBlob then
          throw "ha_failover_qemu_qmp_monitor_serial_disks_network: net-pub missing"
        else
          "ha_failover_qemu_qmp_monitor_serial_disks_network";

      ha_failover_no_python_testscript =
        let
          hits = lib.filter (n: hasInfix n srcAll) forbiddenDriverNeedles;
        in
        if hits != [ ] then
          throw "ha_failover_no_python_testscript: forbidden ${lib.concatStringsSep "," hits}"
        else if hasInfix ("test" + "Script = ''") srcAll then
          throw "ha_failover_no_python_testscript: forbidden python test driver body"
        else if !hasInfix "No Python" srcDefault then
          throw "ha_failover_no_python_testscript: default.nix must refuse Python"
        else
          "ha_failover_no_python_testscript";

      ha_failover_named_drills =
        let
          expected = [
            "drill_primary_crash"
            "drill_fence_before_promote"
            "drill_zero_lost_acknowledged_writes"
            "drill_zero_dual_writers"
            "drill_blue_green_drain"
            "drill_keys_never_copied_between_vms"
            "drill_splora_rpc_unreachable_on_onion"
          ];
          missing = lib.filter (n: !(builtins.elem n fixtures.namedDrills)) expected;
          missingScenarios = lib.filter (n: !(fixtures.scenarios ? ${n})) expected;
        in
        if missing != [ ] then
          throw "ha_failover_named_drills: namedDrills missing ${lib.concatStringsSep "," missing}"
        else if missingScenarios != [ ] then
          throw "ha_failover_named_drills: scenarios missing ${lib.concatStringsSep "," missingScenarios}"
        else if fixtures.scenarios.drill_primary_crash.aliasOf != "drill_host_loss" then
          throw "ha_failover_named_drills: drill_primary_crash must alias drill_host_loss"
        else
          "ha_failover_named_drills";

      ha_failover_not_live_hosts =
        let
          liveHits = lib.filter (n: hasInfix n srcAll) [
            "surmount-1.surmount.systems"
            "live-ssh-to-production"
          ];
          hostnames = map (n: (cfg n).networking.hostName) fixtures.nodeNames;
          liveName = lib.filter (h: hasInfix "surmount.systems" h) hostnames;
        in
        if !(builtins.elem "surmount-1.surmount.systems" fixtures.liveHostsForbidden) then
          throw "ha_failover_not_live_hosts: liveHostsForbidden must name the live host"
        else if liveName != [ ] then
          throw "ha_failover_not_live_hosts: guest hostname is a live name"
        else if fixtures.productionHosts then
          throw "ha_failover_not_live_hosts: productionHosts must be false"
        else if !fixtures.disposable then
          throw "ha_failover_not_live_hosts: disposable must be true"
        else
          "ha_failover_not_live_hosts";

      ha_failover_keys_never_copied =
        if !fixtures.keyPaths.neverCopyBetweenVms then
          throw "ha_failover_keys_never_copied: neverCopyBetweenVms"
        else if !fixtures.keyPaths.neverShareVia9p then
          throw "ha_failover_keys_never_copied: neverShareVia9p"
        else if !(cfg "surmount-1").networking.wireguard.interfaces ? ${fixtures.wg.interface} then
          throw "ha_failover_keys_never_copied: surmount-1 WireGuard interface"
        else if
          (cfg "surmount-1").networking.wireguard.interfaces.${fixtures.wg.interface}.generatePrivateKeyFile
          != true
        then
          throw "ha_failover_keys_never_copied: generatePrivateKeyFile must mint the key in-VM"
        else
          "ha_failover_keys_never_copied";

      ha_failover_splora_rpc_not_onion =
        if fixtures.splora.rpcOnion != false then
          throw "ha_failover_splora_rpc_not_onion: rpcOnion must be false"
        else if !(builtins.elem "18332" fixtures.splora.onionNever) then
          throw "ha_failover_splora_rpc_not_onion: 18332 must be in onionNever"
        else if !(builtins.elem "json-rpc" fixtures.splora.onionNever) then
          throw "ha_failover_splora_rpc_not_onion: json-rpc must be in onionNever"
        else
          "ha_failover_splora_rpc_not_onion";

      results = [
        ha_failover_four_nodes
        ha_failover_qemu_qmp_monitor_serial_disks_network
        ha_failover_no_python_testscript
        ha_failover_named_drills
        ha_failover_not_live_hosts
        ha_failover_keys_never_copied
        ha_failover_splora_rpc_not_onion
      ];
    in
    {
      inherit results;
      ok = lib.concatStringsSep " " results;
      inherit (nodesLib)
        cluster
        qemuExposures
        nodeNames
        qemuVmModule
        guestModule
        evalGuest
        ;
      inherit fixtures;
      namedDrills = fixtures.namedDrills;
      pythonDriver = false;
      testScript = false;
      nixosTest = false;
      disposable = true;
      productionHosts = false;
      vmTest = null;
    };
in
{
  __functor = _: call;
  __toString =
    _:
    let
      flake = builtins.getFlake "git+file://${toString ./../..}";
      system = "x86_64-linux";
      pkgs = flake.inputs.nixpkgs.legacyPackages.${system};
      inherit (flake.inputs.nixpkgs) lib;
    in
    (call { inherit pkgs lib flake; }).ok;
}
