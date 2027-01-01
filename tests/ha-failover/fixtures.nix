# Disposable HA drill topology. Not live surmount-1 or surmount-2.
# Overlay addresses and drainSeconds come from spec section 5 / 8.
# Underlay 10.99.0.0/16 is drill-only (never a production prefix).
# Drill VM memory and disk sizes are QEMU parameters, not live host SKUs.

{ lib }:
let
  inherit (lib)
    mapAttrs
    ;

  nodeNames = [
    "surmount-1"
    "surmount-2"
    "surmount-witness"
    "client"
  ];

  drainSeconds = 60;

  wg = {
    interface = "smha0";
    listenPort = 51871;
    prefix = "10.77.0.0/24";
  };

  networks = {
    ha = {
      id = "vlan-ha";
      cidr = "10.99.1.0/24";
      gateway = "10.99.1.1";
      qemuNetdevId = "net-ha";
      mcastGroup = "239.99.1.1";
      mcastPortBase = 18000;
      socketName = "vlan-ha.sock";
    };
    public = {
      id = "vlan-public";
      cidr = "10.99.2.0/24";
      gateway = "10.99.2.1";
      qemuNetdevId = "net-pub";
      mcastGroup = "239.99.2.1";
      mcastPortBase = 18001;
      socketName = "vlan-public.sock";
    };
  };

  # Placeholders stay unsubstituted in Nix. The crate fills SOCKDIR and node.
  socketTemplates = {
    dirPlaceholder = "$SOCKDIR";
    workdirPlaceholder = "$WORKDIR";
    scenarioPlaceholder = "$SCENARIO";
    qmpSuffix = ".qmp.sock";
    monitorSuffix = ".monitor.sock";
    serialSuffix = ".serial.sock";
    virtioSerialSuffix = ".virtio-serial.sock";
    virtioPortName = "org.surmount.ha-drill";
    virtioPortDev = "/dev/virtio-ports/org.surmount.ha-drill";
    diskSuffix = ".qcow2";
  };

  nodes = {
    surmount-1 = {
      name = "surmount-1";
      role = "primary";
      aliases = [ ];
      hostname = "surmount-1";
      domain = "ha-drill.test";
      cpuArch = "x86-64-v3";
      vcpus = 2;
      memoryMiB = 1536;
      diskSizeMB = 4096;
      publicServices = true;
      wireguard = true;
      postgresql = true;
      writerAtStart = true;
      ipv4 = {
        ha = "10.99.1.11";
        public = "10.99.2.11";
        wg = "10.77.0.1";
      };
      mac = {
        ha = "52:54:00:01:01:01";
        public = "52:54:00:01:02:01";
      };
    };
    surmount-2 = {
      name = "surmount-2";
      role = "secondary";
      aliases = [ ];
      hostname = "surmount-2";
      domain = "ha-drill.test";
      cpuArch = "x86-64-v4";
      vcpus = 2;
      memoryMiB = 1536;
      diskSizeMB = 4096;
      publicServices = true;
      wireguard = true;
      postgresql = true;
      writerAtStart = false;
      ipv4 = {
        ha = "10.99.1.12";
        public = "10.99.2.12";
        wg = "10.77.0.2";
      };
      mac = {
        ha = "52:54:00:01:01:02";
        public = "52:54:00:01:02:02";
      };
    };
    surmount-witness = {
      name = "surmount-witness";
      role = "witness";
      aliases = [ ];
      hostname = "surmount-witness";
      domain = "ha-drill.test";
      cpuArch = "x86-64-v3";
      vcpus = 2;
      memoryMiB = 1536;
      diskSizeMB = 4096;
      publicServices = false;
      wireguard = true;
      postgresql = true;
      writerAtStart = false;
      ipv4 = {
        ha = "10.99.1.13";
        public = "10.99.2.13";
        wg = "10.77.0.3";
      };
      mac = {
        ha = "52:54:00:01:01:03";
        public = "52:54:00:01:02:03";
      };
    };
    client = {
      name = "client";
      role = "client-router";
      aliases = [ "router" ];
      hostname = "client";
      domain = "ha-drill.test";
      cpuArch = "x86-64-v3";
      vcpus = 2;
      memoryMiB = 768;
      diskSizeMB = 2048;
      publicServices = false;
      wireguard = false;
      postgresql = false;
      writerAtStart = false;
      ipv4 = {
        ha = "10.99.1.1";
        public = "10.99.2.1";
        wg = null;
      };
      mac = {
        ha = "52:54:00:01:01:0a";
        public = "52:54:00:01:02:0a";
      };
    };
  };

  # Per-node Unix sockets and qcow2 paths. Placeholders stay unsubstituted.
  sockets =
    (mapAttrs (
      name: _: {
        qmp = "${socketTemplates.dirPlaceholder}/${name}${socketTemplates.qmpSuffix}";
        monitor = "${socketTemplates.dirPlaceholder}/${name}${socketTemplates.monitorSuffix}";
        serial = "${socketTemplates.dirPlaceholder}/${name}${socketTemplates.serialSuffix}";
        virtioSerial = "${socketTemplates.dirPlaceholder}/${name}${socketTemplates.virtioSerialSuffix}";
        disk = "${socketTemplates.workdirPlaceholder}/${name}${socketTemplates.diskSuffix}";
      }
    ) nodes)
    // {
      vlanHa = "${socketTemplates.dirPlaceholder}/${networks.ha.socketName}";
      vlanPublic = "${socketTemplates.dirPlaceholder}/${networks.public.socketName}";
    };

  catalog = {
    management-ui = {
      index = 1;
      kind = "stateless";
      blueLoopback = "127.31.1.1";
      greenLoopback = "127.32.1.1";
      onion = true;
    };
    mail = {
      index = 2;
      kind = "single-writer";
      blueLoopback = "127.31.2.1";
      greenLoopback = "127.32.2.1";
      onion = true;
    };
    uptime-monitor = {
      index = 12;
      kind = "stateless";
      blueLoopback = "127.31.12.1";
      greenLoopback = "127.32.12.1";
      onion = true;
    };
    splora-http = {
      index = 7;
      kind = "replicated-index";
      unixSocketBlue = "/run/surmount-slots/splora-http-blue.sock";
      unixSocketGreen = "/run/surmount-slots/splora-http-green.sock";
      onion = true;
      rpcOnion = false;
    };
  };

  splora = {
    httpSocket = "/run/splora/mutinynet.http.sock";
    queueSocket = "/run/splora/queue.sock";
    rpcBind = "127.0.0.1";
    rpcPort = 18332;
    rpcOnion = false;
    onionNever = [
      "daemonRpcAddr"
      "cookieFile"
      "json-rpc"
      "18332"
      "/run/splora/queue.sock"
    ];
  };

  keyPaths = {
    privateDirs = [
      "/var/lib/surmount/secrets"
      "/var/lib/surmount/arti"
      "/var/lib/surmount/secrets/ha/tls"
      "/var/lib/postgresql"
    ];
    privateModeDir = "0700";
    privateModeFile = "0600";
    fingerprints = "/var/lib/surmount/ha-drill/key-fingerprints.json";
    wgPrivate = "/var/lib/surmount/secrets/wg-ha.private";
    neverShareVia9p = true;
    neverCopyBetweenVms = true;
  };

  fence = {
    tokenPath = "/run/surmount-ha/fence-token";
    writerGrantPath = "/run/surmount-ha/writer-grant";
    epochPath = "/run/surmount-ha/epoch";
    requireFenceBeforePromote = true;
    qmpPoweroff = "system_powerdown";
    qmpQuit = "quit";
    qmpSetLinkOff = {
      execute = "set_link";
      arguments = {
        name = "net-ha";
        up = false;
      };
    };
  };

  postgres = {
    listenOnWgAndLoopbackOnly = true;
    initdbArgs = [ "--data-checksums" ];
    settings = {
      fsync = "on";
      full_page_writes = "on";
      synchronous_commit = "remote_apply";
      wal_level = "replica";
      max_wal_senders = 10;
      hot_standby = "on";
    };
    database = "surmount_control";
    replicator = "replicator";
    applicationNames = {
      surmount-1 = "surmount_1";
      surmount-2 = "surmount_2";
      surmount-witness = "surmount_witness";
    };
    primary = "surmount-1";
    overlayCidr = "10.77.0.0/24";
    port = 5432;
  };

  qemu = {
    system = "x86_64";
    machine = "q35";
    packageAttr = "qemu_kvm";
    enableKvm = true;
    kvmDevice = "/dev/kvm";
    netdevKind = "mcast-socket";
    netdevKindAlt = "unix-socket-p2p";
    graphics = false;
    bootLoader = false;
    cpuHost = "host";
    v4GuestRequiresHostFeature = "x86-64-v4";
    v4GuestNode = "surmount-2";
    v3RejectsV4ArtifactNode = "surmount-1";
  };

  scheduler = {
    defaultConcurrentScenarios = 6;
    vcpusPerScenario = 8;
    totalVcpusDefault = 48;
    configurable = true;
    builderSlice = true;
  };

  workload = {
    seed = 20261226;
    uniqueNumberedWrites = true;
    ackLog = "/var/lib/surmount/ha-drill/acks.jsonl";
    commitLog = "/var/lib/surmount/ha-drill/commits.jsonl";
  };

  dns = {
    zone = "ha-drill.test";
    ttlPrimary = 5;
    nameserver = "10.99.2.1";
    primaryName = "primary.ha-drill.test";
    recordsAtStart = {
      "surmount-1.ha-drill.test" = "10.99.2.11";
      "surmount-2.ha-drill.test" = "10.99.2.12";
      "surmount-witness.ha-drill.test" = "10.99.2.13";
      "client.ha-drill.test" = "10.99.2.1";
      "primary.ha-drill.test" = "10.99.2.11";
    };
  };

  liveHostsForbidden = [
    "surmount-1.surmount.systems"
    "live-ssh-to-production"
  ];

  v4SlotManifestReject = {
    schema = 1;
    service = "management-ui";
    slot = "green";
    cpu_arch = "x86-64-v4";
    package = "surmount-management-ui";
    derivation = "fixture-v4-artifact-not-a-store-path";
    hash = "sha256:0000000000000000000000000000000000000000000000000000000000000000";
    commit = "0000000000000000000000000000000000000000";
    rejectOnNode = "surmount-1";
  };

  assertionsAlways = [
    "drill_zero_lost_acknowledged_writes"
    "drill_zero_dual_writers"
    "drill_fence_before_promote"
    "drill_keys_never_copied_between_vms"
    "drill_splora_rpc_unreachable_on_onion"
    "failback_to_surmount-1"
  ];

  scenarios = {
    drill_process_kill = {
      kind = "injection";
      inject = "kill-active-service-then-arti-and-ingress";
      target = "surmount-1";
      qmp = null;
      required = "recover-or-failover; no acknowledged write disappears";
    };
    drill_host_loss = {
      kind = "injection";
      inject = "qmp-poweroff-surmount-1";
      target = "surmount-1";
      qmp = {
        execute = "system_powerdown";
      };
      required = "surmount-2 promotes; DNS and signed directory name surmount-2; fenced rejoin and failback";
      aliases = [ "drill_primary_crash" ];
    };
    drill_primary_crash = {
      kind = "alias";
      aliasOf = "drill_host_loss";
    };
    drill_partition_minority = {
      kind = "injection";
      inject = "isolate-surmount-1-ha-nic";
      target = "surmount-1";
      qmp = {
        execute = "set_link";
        arguments = {
          name = "net-ha";
          up = false;
        };
      };
      required = "surmount-1 self-fences; surmount-2 and witness promote surmount-2";
    };
    drill_partition_secondary = {
      kind = "injection";
      inject = "isolate-surmount-2-ha-nic";
      target = "surmount-2";
      qmp = {
        execute = "set_link";
        arguments = {
          name = "net-ha";
          up = false;
        };
      };
      required = "surmount-1 remains primary with witness; surmount-2 cannot write";
    };
    drill_replication_lag = {
      kind = "injection";
      inject = "netem-delay-then-stop-replication";
      target = "surmount-2";
      qmp = null;
      tc = {
        interface = "smha0";
        netem = "delay 500ms";
      };
      required = "planned promotion refuses unsafe lag; no ack of missing data";
    };
    drill_health_failure = {
      kind = "injection";
      inject = "protocol-check-fail-host-up";
      target = "surmount-1";
      qmp = null;
      required = "failed candidate never receives traffic; unhealthy primary fails over only after fencing";
    };
    drill_blue_green_drain = {
      kind = "injection";
      inject = "blue-to-green-with-live-sessions";
      target = "surmount-1";
      qmp = null;
      drainSeconds = drainSeconds;
      required = "new connections use green; drain signals; remainder close at 60 seconds";
    };
    drill_fence_before_promote = {
      kind = "assertion";
      inject = "promote-without-fence-must-fail";
      target = "surmount-2";
      qmp = null;
      required = "writer grant needs fence token; QMP fence of old writer happens first";
    };
    drill_zero_lost_acknowledged_writes = {
      kind = "assertion";
      appliesTo = "all";
      required = "every acknowledged numbered write is present on the final primary and replicas";
    };
    drill_zero_dual_writers = {
      kind = "assertion";
      appliesTo = "all";
      required = "no overlapping writer intervals; stale-epoch writes rejected";
    };
    drill_keys_never_copied_between_vms = {
      kind = "assertion";
      appliesTo = "all";
      required = "private key bytes generated in one VM never appear in another";
    };
    drill_splora_rpc_unreachable_on_onion = {
      kind = "assertion";
      appliesTo = "all";
      required = "no Splora RPC endpoint is reachable through any onion listener";
    };
  };

  namedDrills = [
    "drill_primary_crash"
    "drill_fence_before_promote"
    "drill_zero_lost_acknowledged_writes"
    "drill_zero_dual_writers"
    "drill_blue_green_drain"
    "drill_keys_never_copied_between_vms"
    "drill_splora_rpc_unreachable_on_onion"
  ];

  injectionScenarios = [
    "drill_process_kill"
    "drill_host_loss"
    "drill_partition_minority"
    "drill_partition_secondary"
    "drill_replication_lag"
    "drill_health_failure"
    "drill_blue_green_drain"
  ];

  liveOnion = {
    checkName = "ha-failover-live-onion";
    hermetic = false;
    reportSeparately = true;
  };

  paths = {
    nodeIdentity = "/etc/surmount-ha-drill/node.json";
    promoteRequiresFence = "/etc/surmount-ha-drill/promote-requires-fence";
    sploraOnionDeny = "/etc/surmount-ha-drill/splora-onion-deny.json";
    v4RejectManifest = "/etc/surmount-ha-drill/v4-slot-manifest-reject.json";
    runHa = "/run/surmount-ha";
    runSlots = "/run/surmount-slots";
    runSplora = "/run/splora";
  };
in
{
  inherit
    nodeNames
    nodes
    networks
    wg
    drainSeconds
    sockets
    socketTemplates
    catalog
    splora
    keyPaths
    fence
    postgres
    qemu
    scheduler
    workload
    dns
    liveHostsForbidden
    v4SlotManifestReject
    assertionsAlways
    scenarios
    namedDrills
    injectionScenarios
    liveOnion
    paths
    ;

  disposable = true;
  productionHosts = false;
  primaryNode = "surmount-1";
  secondaryNode = "surmount-2";
  witnessNode = "surmount-witness";
  clientNode = "client";

  qemuArgvHints = {
    enableKvm = [ "-enable-kvm" ];
    cpuHost = [
      "-cpu"
      "host"
    ];
    machine = [
      "-machine"
      "q35"
    ];
    nographic = [ "-nographic" ];
    qmp = [
      "-qmp"
      "unix:$SOCKDIR/<node>.qmp.sock,server=on,wait=off"
    ];
    monitor = [
      "-monitor"
      "unix:$SOCKDIR/<node>.monitor.sock,server=on,wait=off"
    ];
    serial = [
      "-chardev"
      "socket,id=serial0,path=$SOCKDIR/<node>.serial.sock,server=on,wait=off"
      "-serial"
      "chardev:serial0"
    ];
    virtioSerial = [
      "-chardev"
      "socket,id=virtio0,path=$SOCKDIR/<node>.virtio-serial.sock,server=on,wait=off"
      "-device"
      "virtio-serial-pci"
      "-device"
      "virtserialport,chardev=virtio0,name=org.surmount.ha-drill"
    ];
    netHa = [
      "-netdev"
      "socket,id=net-ha,mcast=239.99.1.1:$MCAST_HA_PORT"
      "-device"
      "virtio-net-pci,netdev=net-ha,mac=<mac-ha>,id=net-ha"
    ];
    netPub = [
      "-netdev"
      "socket,id=net-pub,mcast=239.99.2.1:$MCAST_PUB_PORT"
      "-device"
      "virtio-net-pci,netdev=net-pub,mac=<mac-pub>,id=net-pub"
    ];
  };

  nodePublicView = mapAttrs (
    _: n:
    {
      inherit (n)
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
    }
  ) nodes;
}
