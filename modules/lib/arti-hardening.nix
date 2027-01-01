# Pure arti.toml text for onion service hardening (arti-v2.9.0 schema).
#
# Keys checked against arti-v2.9.0 crates/arti/src/arti-example-config.toml
# and crates/tor-hsservice/src/config.rs:
#   [onion_services."<nickname>"] enable_pow (bool), pow_rend_queue_depth
#   (usize), rate_limit_at_intro = [rate per second, burst], and the
#   top-level [vanguards] mode ("auto" | "full" | "lite" | "disabled").
# Isolated daemons also render restricted_discovery (enabled plus
# static_keys) when access is restricted, and always for catalog names
# that require restricted discovery. enable_pow = true is a config
# error on an Arti built without the hs-pow-full cargo feature. Restricted
# discovery needs the restricted-discovery cargo feature (1a-3 package).
# No key material here.
#
# Returned strings start at column 0 with no trailing newline so callers can
# interpolate them into an indented Nix string.

{ lib }:
let
  inherit (lib)
    attrNames
    concatMapStrings
    concatMapStringsSep
    concatStringsSep
    ;
  onionSites = import ./onion-sites.nix { inherit lib; };

  mappedIngressPort = virtualPort: if virtualPort >= 1024 then virtualPort else 10000 + virtualPort;

  ingressHost = index: "127.30.${toString index}.1";

  ingressTarget =
    index: virtualPort: "${ingressHost index}:${toString (mappedIngressPort virtualPort)}";

  # Linux user suffix: lowercase [a-z0-9-], starts with a letter, at most 24.
  serviceNameOk = n: builtins.match "[a-z][a-z0-9-]{0,23}" n != null;

  authorizedClientValueOk = v: builtins.match "descriptor:x25519:[A-Z2-7]+" v != null;

  durableIdentityPathOk =
    p: p != "" && builtins.match "/[A-Za-z0-9._/-]+" p != null && !(lib.hasPrefix "/run/" p);

  isolatedPaths = name: {
    user = "arti-${name}";
    group = "arti-${name}";
    unit = "surmount-arti-${name}";
    configEtc = "surmount/arti/${name}.toml";
    runJsonEtc = "surmount/arti/${name}.run.json";
    stateDir = "/var/lib/surmount/secrets/arti-services/${name}/state";
    keystoreDir = "/var/lib/surmount/secrets/arti-services/${name}/state/keystore";
    cacheDir = "/var/lib/surmount/arti-services/${name}/cache";
    homeDir = "/var/lib/surmount/arti-services/${name}/home";
    xdgCacheHome = "/var/lib/surmount/arti-services/${name}/cache";
    xdgDataHome = "/var/lib/surmount/arti-services/${name}/home/share";
    xdgConfigHome = "/var/lib/surmount/arti-services/${name}/home/config";
  };

  clientPaths = name: {
    user = "arti-client-${name}";
    group = "arti-client-${name}";
    unit = "surmount-arti-client-${name}";
    configEtc = "surmount/arti/client-${name}.toml";
    cacheDir = "/var/lib/surmount/arti-clients/${name}/cache";
    homeDir = "/var/lib/surmount/arti-clients/${name}/home";
    stateDir = "/var/lib/surmount/secrets/arti-clients/${name}/state";
    socksDir = "/run/surmount/arti-client-${name}";
    socksPath = "/run/surmount/arti-client-${name}/socks.sock";
  };

  onionServiceHardeningKeys =
    { pow, introRateLimit }:
    concatStringsSep "\n" [
      "enable_pow = ${lib.boolToString pow.enable}"
      "pow_rend_queue_depth = ${toString pow.rendQueueDepth}"
      "rate_limit_at_intro = [${toString introRateLimit.perSecond}, ${toString introRateLimit.burst}]"
    ];

  vanguardsTable =
    { mode }:
    concatStringsSep "\n" [
      "[vanguards]"
      "mode = \"${mode}\""
    ];

  restrictedDiscoveryStanza =
    { nickname, authorizedClients }:
    let
      names = lib.sort (a: b: a < b) (attrNames authorizedClients);
      keys = concatMapStrings (n: "${n} = \"${authorizedClients.${n}}\"\n") names;
    in
    concatStringsSep "\n" [
      "[onion_services.\"${nickname}\".restricted_discovery]"
      "enabled = true"
      ""
      "[onion_services.\"${nickname}\".restricted_discovery.static_keys]"
      (lib.removeSuffix "\n" keys)
    ];

  virtualPortsOfListeners =
    listeners: map (l: l.virtualPort) (if listeners == null then [ ] else listeners);

  # Merged listener virtual ports must equal catalog declaredPorts and must
  # not include never-expose ports. Extra names pass declaredPorts = [] and fail.
  listenersAllowed =
    { listeners, declaredPorts }:
    let
      virtual = virtualPortsOfListeners listeners;
    in
    virtual == declaredPorts && !(onionSites.hasForbiddenPort virtual);

  proxyPortsLines =
    { index, listeners }:
    let
      rows = map (
        l: "        [\"${toString l.virtualPort}\", \"${ingressTarget index l.virtualPort}\"],"
      ) listeners;
    in
    concatStringsSep "\n" (
      [ "    proxy_ports = [" ]
      ++ rows
      ++ [
        "        [\"*\", \"destroy\"]"
        "    ]"
      ]
    );

  isolatedServiceToml =
    {
      name,
      svc,
      cacheDir,
      stateDir,
    }:
    let
      restrictedRequired = onionSites.isRestrictedDiscoveryRequired name;
      restricted =
        if svc.access == "restricted" || restrictedRequired then
          "\n"
          + restrictedDiscoveryStanza {
            nickname = svc.nickname;
            inherit (svc) authorizedClients;
          }
        else
          "";
    in
    ''
      # Isolated Arti onion for ${name}. No private keys in this file.
      # Identity is required-existing. This process must not create keys.
      # No generic control socket. socks_listen = 0.

      [application]
      watch_configuration = false

      [proxy]
      socks_listen = 0

      [storage]
      cache_dir = "${cacheDir}"
      state_dir = "${stateDir}"

      [storage.permissions]
      trust_user = ":current"

      [logging]
      console = "info"
      log_sensitive_information = false

      ${vanguardsTable { mode = "full"; }}

      [onion_services."${svc.nickname}"]
      ${proxyPortsLines {
        index = svc.index;
        inherit (svc) listeners;
      }}
      ${onionServiceHardeningKeys { inherit (svc) pow introRateLimit; }}${restricted}
    '';

  isolatedClientToml =
    {
      cacheDir,
      stateDir,
      socksPath,
    }:
    ''
      # Outbound Arti client. SOCKS is this daemon's own socket, not a
      # generic control socket. Server daemons do not provide SOCKS.

      [application]
      watch_configuration = false

      [proxy]
      socks_listen = "${socksPath}"

      [storage]
      cache_dir = "${cacheDir}"
      state_dir = "${stateDir}"

      [storage.permissions]
      trust_user = ":current"

      [logging]
      console = "info"
      log_sensitive_information = false
    '';

  nftablesOutputContent =
    services:
    let
      ruleFor =
        name: svc:
        concatMapStrings (
          l:
          let
            host = ingressHost svc.index;
            port = toString (mappedIngressPort l.virtualPort);
            user = "arti-${name}";
          in
          ''
            ip daddr ${host} tcp dport ${port} skuid 0 accept
            ip daddr ${host} tcp dport ${port} skuid ${user} accept
            ip daddr ${host} tcp dport ${port} drop
          ''
        ) svc.listeners;
      body = concatMapStringsSep "\n" (n: ruleFor n services.${n}) (attrNames services);
    in
    ''
      chain output {
        type filter hook output priority 0; policy accept;
      ${body}  }
    '';

  isolatedServiceConfigExtras = {
    PrivateDevices = true;
    ProtectKernelTunables = true;
    ProtectKernelModules = true;
    ProtectControlGroups = true;
    RestrictSUIDSGID = true;
    CapabilityBoundingSet = "";
    UMask = "0077";
    MemoryDenyWriteExecute = true;
    RestrictNamespaces = true;
    LockPersonality = true;
    RestrictRealtime = true;
  };
in
{
  inherit
    mappedIngressPort
    ingressHost
    ingressTarget
    serviceNameOk
    authorizedClientValueOk
    durableIdentityPathOk
    isolatedPaths
    clientPaths
    onionServiceHardeningKeys
    vanguardsTable
    restrictedDiscoveryStanza
    proxyPortsLines
    isolatedServiceToml
    isolatedClientToml
    nftablesOutputContent
    isolatedServiceConfigExtras
    virtualPortsOfListeners
    listenersAllowed
    ;
}
