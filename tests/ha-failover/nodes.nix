# Disposable HA drill NixOS guests. Not live surmount-1 or live surmount-2.
# Spec section 8: four VMs, QEMU via QMP/monitor/serial/disks/network.
# No Python. No NixOS python driver.
# crates/surmount-ha-drill (L3 4-2) launches qemu_kvm from qemuArgv.

{
  lib,
  fixtures ? import ./fixtures.nix { inherit lib; },
}:
let
  inherit (lib)
    mapAttrs
    optional
    optionals
    ;

  inherit (fixtures)
    catalog
    dns
    fence
    keyPaths
    networks
    nodes
    paths
    postgres
    qemu
    socketTemplates
    sockets
    splora
    v4SlotManifestReject
    wg
    ;

  haIf = "ethha";
  pubIf = "ethpub";

  hostsByIp = lib.foldlAttrs (
    acc: name: ip:
    acc
    // {
      ${ip} = (acc.${ip} or [ ]) ++ [ name ];
    }
  ) { } dns.recordsAtStart;

  nodeJson = node: {
    inherit (node)
      name
      role
      aliases
      hostname
      cpuArch
      vcpus
      ipv4
      mac
      publicServices
      wireguard
      postgresql
      writerAtStart
      ;
    domain = node.domain;
    disposable = true;
    productionHosts = false;
  };

  sploraOnionDeny = {
    inherit (splora) rpcBind rpcPort rpcOnion onionNever;
    httpSocket = splora.httpSocket;
    queueSocket = splora.queueSocket;
  };

  qemuNetdevHa =
    "-netdev socket,id=${networks.ha.qemuNetdevId},mcast=${networks.ha.mcastGroup}:$MCAST_HA_PORT";
  qemuNetdevPub =
    "-netdev socket,id=${networks.public.qemuNetdevId},mcast=${networks.public.mcastGroup}:$MCAST_PUB_PORT";

  qemuArgvFor =
    node:
    [
      "-enable-kvm"
      "-cpu"
      qemu.cpuHost
      "-machine"
      qemu.machine
      "-smp"
      (toString node.vcpus)
      "-m"
      (toString node.memoryMiB)
      "-nographic"
      "-nodefaults"
      "-qmp"
      "unix:${sockets.${node.name}.qmp},server=on,wait=off"
      "-monitor"
      "unix:${sockets.${node.name}.monitor},server=on,wait=off"
      "-chardev"
      "socket,id=serial0,path=${sockets.${node.name}.serial},server=on,wait=off"
      "-serial"
      "chardev:serial0"
      "-chardev"
      "socket,id=virtio0,path=${sockets.${node.name}.virtioSerial},server=on,wait=off"
      "-device"
      "virtio-serial-pci"
      "-device"
      "virtserialport,chardev=virtio0,name=${socketTemplates.virtioPortName}"
      "-drive"
      "file=${sockets.${node.name}.disk},if=virtio,format=qcow2,id=disk0,cache=writeback"
      qemuNetdevHa
      "-device"
      "virtio-net-pci,netdev=${networks.ha.qemuNetdevId},mac=${node.mac.ha},id=${networks.ha.qemuNetdevId}"
      qemuNetdevPub
      "-device"
      "virtio-net-pci,netdev=${networks.public.qemuNetdevId},mac=${node.mac.public},id=${networks.public.qemuNetdevId}"
      "-kernel"
      "$KERNEL"
      "-initrd"
      "$INITRD"
      "-append"
      "console=ttyS0 panic=1"
    ];

  qemuExposureFor = node: {
    inherit (node) name role cpuArch vcpus memoryMiB diskSizeMB mac ipv4;
    qmpSocket = sockets.${node.name}.qmp;
    monitorSocket = sockets.${node.name}.monitor;
    serialSocket = sockets.${node.name}.serial;
    virtioSerialSocket = sockets.${node.name}.virtioSerial;
    virtioPortName = socketTemplates.virtioPortName;
    virtioPortDev = socketTemplates.virtioPortDev;
    diskImage = sockets.${node.name}.disk;
    kvmDevice = qemu.kvmDevice;
    enableKvm = qemu.enableKvm;
    machine = qemu.machine;
    qemuSystem = qemu.system;
    packageAttr = qemu.packageAttr;
    graphics = qemu.graphics;
    bootLoader = qemu.bootLoader;
    netdevKind = qemu.netdevKind;
    networks = {
      ha = {
        inherit (networks.ha)
          id
          cidr
          qemuNetdevId
          mcastGroup
          mcastPortBase
          socketName
          ;
        mac = node.mac.ha;
        ipv4 = node.ipv4.ha;
        guestIf = haIf;
      };
      public = {
        inherit (networks.public)
          id
          cidr
          qemuNetdevId
          mcastGroup
          mcastPortBase
          socketName
          ;
        mac = node.mac.public;
        ipv4 = node.ipv4.public;
        guestIf = pubIf;
      };
    };
    qmpCommands = {
      poweroff = {
        execute = fence.qmpPoweroff;
      };
      quit = {
        execute = fence.qmpQuit;
      };
      isolateHa = fence.qmpSetLinkOff;
    };
    qemuArgv = qemuArgvFor node;
  };

  # qemu-vm.nix options. Import that module only when realizing a VM.
  # Dest-eval must not import qemu-vm.nix (would pull QEMU).
  qemuVmModule =
    node:
    { lib, ... }:
    {
      virtualisation = {
        memorySize = node.memoryMiB;
        cores = node.vcpus;
        diskSize = node.diskSizeMB;
        graphics = qemu.graphics;
        useBootLoader = qemu.bootLoader;
        qemu.options = qemuArgvFor node;
        qemu.networkingOptions = [ ];
      };
    };

  haBackendsModule = ../../modules/ha-service-backends.nix;

  guestModule =
    node:
    {
      config,
      lib,
      pkgs,
      ...
    }:
    {
      networking.hostName = node.hostname;
      networking.domain = node.domain;
      networking.useDHCP = false;
      networking.useNetworkd = true;
      networking.firewall.enable = true;
      networking.nftables.enable = true;
      networking.hosts = hostsByIp;

      systemd.network.enable = true;
      systemd.network.links."10-${haIf}" = {
        matchConfig.MACAddress = node.mac.ha;
        linkConfig.Name = haIf;
      };
      systemd.network.links."10-${pubIf}" = {
        matchConfig.MACAddress = node.mac.public;
        linkConfig.Name = pubIf;
      };
      systemd.network.networks."10-${haIf}" = {
        matchConfig.Name = haIf;
        address = [ "${node.ipv4.ha}/24" ];
        networkConfig.ConfigureWithoutCarrier = true;
      };
      systemd.network.networks."10-${pubIf}" = {
        matchConfig.Name = pubIf;
        address = [ "${node.ipv4.public}/24" ];
        gateway = optional (node.role != "client-router") dns.nameserver;
        networkConfig.ConfigureWithoutCarrier = true;
      };

      networking.wireguard.enable = node.wireguard;
      networking.wireguard.interfaces = lib.optionalAttrs node.wireguard {
        ${wg.interface} = {
          ips = [ "${node.ipv4.wg}/24" ];
          listenPort = wg.listenPort;
          privateKeyFile = keyPaths.wgPrivate;
          generatePrivateKeyFile = true;
          peers = [ ];
        };
      };

      services.postgresql = lib.mkIf node.postgresql {
        enable = true;
        enableTCPIP = true;
        initdbArgs = postgres.initdbArgs;
        settings = postgres.settings // {
          listen_addresses =
            if node.ipv4.wg != null then "127.0.0.1,${node.ipv4.wg}" else "127.0.0.1";
          port = postgres.port;
        };
        ensureDatabases = [ postgres.database ];
        authentication = lib.mkForce ''
          local all all peer
          host ${postgres.database} ${postgres.replicator} ${postgres.overlayCidr} cert
          host replication ${postgres.replicator} ${postgres.overlayCidr} cert
          host all all 127.0.0.1/32 ident
        '';
      };

      systemd.tmpfiles.rules = [
        "d /var/lib/surmount 0755 root root -"
        "d /var/lib/surmount/secrets 0700 root root -"
        "d /var/lib/surmount/arti 0700 root root -"
        "d /var/lib/surmount/secrets/ha 0700 root root -"
        "d /var/lib/surmount/secrets/ha/tls 0700 root root -"
        "d /var/lib/surmount/ha-drill 0755 root root -"
        "d ${paths.runHa} 0755 root root -"
        "d ${paths.runSlots} 0755 root root -"
        "d ${paths.runSplora} 0755 root root -"
        "d /etc/surmount-ha-drill 0755 root root -"
      ];

      environment.etc."surmount-ha-drill/node.json".text = builtins.toJSON (nodeJson node);
      environment.etc."surmount-ha-drill/promote-requires-fence".text =
        if fence.requireFenceBeforePromote then "1\n" else "0\n";
      environment.etc."surmount-ha-drill/splora-onion-deny.json".text = builtins.toJSON sploraOnionDeny;
      environment.etc."surmount-ha-drill/v4-slot-manifest-reject.json".text =
        if node.name == v4SlotManifestReject.rejectOnNode then
          builtins.toJSON v4SlotManifestReject
        else
          builtins.toJSON { skip = true; };
      environment.etc."surmount-ha-drill/catalog.json".text = builtins.toJSON catalog;
      environment.etc."surmount-ha-drill/key-policy.json".text = builtins.toJSON {
        inherit (keyPaths)
          privateDirs
          privateModeDir
          privateModeFile
          fingerprints
          wgPrivate
          neverShareVia9p
          neverCopyBetweenVms
          ;
      };

      # Drill-only. Never import this guestModule into a production mail-host.
      # Dest-eval pkgs has no overlay, so pkgs.surmount-ha-drill is absent and
      # ExecStart is /bin/surmount-ha-drill (dest tiny-initrd). A writeShellScriptBin
      # stub is not enough for dest QEMU. node.json already names this guest.
      systemd.services.surmount-ha-drill-guest-agent =
        let
          drillBin =
            if pkgs ? surmount-ha-drill then
              "${pkgs.surmount-ha-drill}/bin/surmount-ha-drill"
            else
              "/bin/surmount-ha-drill";
        in
        {
          description = "Disposable HA drill guest agent. Not a production mail-host unit.";
          wantedBy = [ "multi-user.target" ];
          unitConfig.ConditionPathExists = socketTemplates.virtioPortDev;
          environment.SURMOUNT_HA_DRILL_NODE = node.name;
          serviceConfig = {
            Type = "simple";
            ExecStart = "${drillBin} guest-agent";
          };
        };

      assertions = [
        {
          assertion = !(lib.hasInfix "surmount.systems" config.networking.hostName);
          message = "HA drill guest hostname must not be a live production name.";
        }
        {
          assertion = !(lib.hasInfix "surmount.systems" (config.networking.domain or ""));
          message = "HA drill guest domain must be ha-drill.test, not a live domain.";
        }
        {
          assertion = keyPaths.neverCopyBetweenVms && keyPaths.neverShareVia9p;
          message = "HA drill guests must mint keys in-VM and never share them via 9p.";
        }
      ];
    };

  guestModulesFor =
    node:
    [
      (guestModule node)
      {
        system.stateVersion = "26.05";
        fileSystems."/" = {
          device = "nodev";
          fsType = "ext4";
        };
        boot.loader.grub.enable = false;
      }
    ]
    ++ optionals node.publicServices [
      haBackendsModule
      (
        { pkgs, ... }:
        let
          # Dummy slot bins for dest-eval. Matches 2E: ExecStart is this bin,
          # not coreutils true. Type is types.nullOr types.package.
          dummySlot = pkgs.writeShellScriptBin "surmount-ha-slot" ''
            exec true
          '';
        in
        {
          surmount.ha.enable = true;
          surmount.ha.activeSlot = if node.writerAtStart then "blue" else "blue";
          surmount.ha.services = lib.genAttrs [
            "mail-smtp"
            "mail-client"
            "mail-jmap"
            "splora-mainnet"
            "splora-testnet3"
            "splora-testnet4"
            "splora-mutinynet"
            "splora-liquid"
            "management-admin"
          ] (_: {
            bluePackage = dummySlot;
            greenPackage = dummySlot;
          });
        }
      )
    ];

  evalGuest =
    {
      pkgs,
      extraModules ? [ ],
    }:
    node:
    lib.nixosSystem {
      system = "x86_64-linux";
      modules = (guestModulesFor node) ++ extraModules;
    };

  qemuExposures = mapAttrs (_: qemuExposureFor) nodes;
  guests = mapAttrs (_: guestModule) nodes;
in
{
  inherit
    evalGuest
    guestModule
    guestModulesFor
    guests
    haBackendsModule
    haIf
    pubIf
    qemuArgvFor
    qemuExposureFor
    qemuExposures
    qemuVmModule
    ;

  nodeNames = fixtures.nodeNames;
  primaryNode = fixtures.primaryNode;
  secondaryNode = fixtures.secondaryNode;
  witnessNode = fixtures.witnessNode;
  clientNode = fixtures.clientNode;

  qemuVmNixpkgsRelPath = "nixos/modules/virtualisation/qemu-vm.nix";

  # Dest-eval and the crate both consume this. Not a live host inventory.
  cluster = {
    disposable = true;
    productionHosts = false;
    liveHostsForbidden = fixtures.liveHostsForbidden;
    pythonDriver = false;
    testScript = false;
    nixosTest = false;
    nodeNames = fixtures.nodeNames;
    primaryNode = fixtures.primaryNode;
    secondaryNode = fixtures.secondaryNode;
    witnessNode = fixtures.witnessNode;
    clientNode = fixtures.clientNode;
    namedDrills = fixtures.namedDrills;
    injectionScenarios = fixtures.injectionScenarios;
    assertionsAlways = fixtures.assertionsAlways;
    scenarios = fixtures.scenarios;
    scheduler = fixtures.scheduler;
    workload = fixtures.workload;
    qemu = fixtures.qemu;
    fence = fixtures.fence;
    sockets = fixtures.sockets;
    socketTemplates = fixtures.socketTemplates;
    networks = fixtures.networks;
    wg = fixtures.wg;
    vlanSockets = {
      ha = sockets.vlanHa;
      public = sockets.vlanPublic;
    };
    nodes = mapAttrs (_: n: nodeJson n // { qemu = qemuExposureFor n; }) nodes;
  };
}
