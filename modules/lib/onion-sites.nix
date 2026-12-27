# Shared public/private onion site helpers for the isolated Arti catalog.
# Generic sites exclude mail Hosts, www Hosts, mta-sts Hosts, and esplora Hosts.
# Declared public HTTP onion port is 80 only. HS keys never appear here.
# No shell helpers.

{ lib }:
let
  inherit (lib)
    filter
    hasInfix
    hasPrefix
    stringLength
    toLower
    unique
    ;

  declaredPublicHttpPorts = [ 80 ];

  undeclaredPortAction = "destroy";

  # Private/admin/replication/probes: restricted-discovery required.
  restrictedDiscoveryNames = [
    "management-admin"
    "replication"
    "probes"
  ];

  # Linux user arti-<name>: name is lowercase [a-z0-9-], starts with a letter,
  # at most 24 characters (spec 4.1).
  maxServiceNameLength = 24;

  normalizeHost = h: toLower (lib.removeSuffix "." (lib.trim h));

  nicknameCharsetOk = n: builtins.match "[A-Za-z0-9][A-Za-z0-9_-]*" n != null;

  serviceNameCharsetOk = n: builtins.match "[a-z][a-z0-9-]{0,23}" n != null;

  isRestrictedDiscoveryRequired = name: builtins.elem name restrictedDiscoveryNames;

  restrictedDiscoveryOk =
    name: svc:
    let
      required = isRestrictedDiscoveryRequired name;
      access = svc.access or "public";
      flag = svc.restrictedDiscovery or false;
    in
    flag == required && access == (if required then "restricted" else "public");

  mkListener = virtualPort: protocol: {
    inherit virtualPort protocol;
    targetPort = virtualPort;
  };

  httpListeners = map (p: mkListener p "http") declaredPublicHttpPorts;

  trimTrailingHyphens =
    s:
    let
      n = stringLength s;
    in
    if n == 0 then
      s
    else if builtins.substring (n - 1) 1 s == "-" then
      trimTrailingHyphens (builtins.substring 0 (n - 1) s)
    else
      s;

  nicknameSlug = host: builtins.replaceStrings [ "." ] [ "-" ] (normalizeHost host);

  hostToNickname =
    host:
    let
      raw = "site-${nicknameSlug host}";
    in
    if nicknameCharsetOk raw && stringLength raw <= 96 then raw else null;

  siteServiceName =
    host:
    let
      slug = nicknameSlug host;
      raw = "site-${slug}";
    in
    if serviceNameCharsetOk raw && stringLength raw <= maxServiceNameLength then
      raw
    else
      let
        prefixBudget = maxServiceNameLength - 5 - 1 - 8;
        prefix = trimTrailingHyphens (
          if stringLength slug <= prefixBudget then slug else builtins.substring 0 prefixBudget slug
        );
        hash8 = builtins.substring 0 8 (builtins.hashString "sha256" slug);
        candidate = if prefix == "" then "site-${hash8}" else "site-${prefix}-${hash8}";
      in
      if serviceNameCharsetOk candidate && stringLength candidate <= maxServiceNameLength then
        candidate
      else
        "site-${hash8}";

  isMailHost =
    {
      host,
      primaryDomain,
      mailHostname,
      extraMailHostnames,
    }:
    let
      h = normalizeHost host;
      primary = normalizeHost primaryDomain;
      mail = normalizeHost mailHostname;
      extras = map normalizeHost extraMailHostnames;
    in
    (h != "" && h == mail) || (primary != "" && h == "mail.${primary}") || builtins.elem h extras;

  isWwwHost = host: hasPrefix "www." (normalizeHost host);

  isMtaStsHost =
    {
      host,
      primaryDomain,
    }:
    let
      h = normalizeHost host;
      primary = normalizeHost primaryDomain;
    in
    (hasPrefix "mta-sts." h) || (primary != "" && h == "mta-sts.${primary}");

  isEsploraHost =
    host:
    let
      h = normalizeHost host;
    in
    hasInfix ".esplora." h || hasPrefix "esplora." h;

  skipGenericSite =
    {
      host,
      primaryDomain,
      mailHostname,
      extraMailHostnames,
      servicesHostname,
      includeServicesHost,
      excludeHosts,
    }:
    let
      h = normalizeHost host;
      services = normalizeHost servicesHostname;
      excluded = map normalizeHost excludeHosts;
    in
    h == ""
    || hasPrefix "." h
    || isMailHost {
      inherit
        host
        primaryDomain
        mailHostname
        extraMailHostnames
        ;
    }
    || isWwwHost host
    || isMtaStsHost { inherit host primaryDomain; }
    || isEsploraHost host
    || (!includeServicesHost && services != "" && h == services)
    || builtins.elem h excluded;

  # extraStaticHosts and staticVhostHosts are aliases; default both empty so
  # passing only extraStaticHosts does not duplicate the list.
  publicHttpHosts =
    {
      primaryDomain,
      servicesHostname,
      mailHostname,
      extraMailHostnames ? [ ],
      extraStaticHosts ? [ ],
      staticVhostHosts ? [ ],
      includeServicesHost ? true,
      excludeHosts ? [ ],
    }:
    let
      primary = normalizeHost primaryDomain;
      services = normalizeHost servicesHostname;
      skip =
        h:
        skipGenericSite {
          host = h;
          inherit
            primaryDomain
            mailHostname
            extraMailHostnames
            servicesHostname
            includeServicesHost
            excludeHosts
            ;
        };
      apex = if primary == "" then [ ] else [ primary ];
      svc = if includeServicesHost && services != "" then [ services ] else [ ];
      extras = map normalizeHost (extraStaticHosts ++ staticVhostHosts);
      ordered = apex ++ svc ++ extras;
      cleaned = filter (h: h != "" && !(skip h)) ordered;
    in
    unique cleaned;

  # Services console keeps artiHiddenService.nickname (existing HS identity)
  # when includeServicesHost is true. Catalog site generation does not.
  nicknameForHost =
    {
      host,
      servicesHostname,
      consoleNickname,
    }:
    let
      h = normalizeHost host;
      services = normalizeHost servicesHostname;
    in
    if h != "" && h == services then consoleNickname else hostToNickname h;

  virtualPortsOf = listeners: map (l: l.virtualPort) listeners;

  listenersExposeOnlyDeclaredPorts =
    {
      listeners,
      declaredPorts,
    }:
    let
      virtual = virtualPortsOf listeners;
    in
    virtual == declaredPorts
    && lib.all (p: builtins.elem p declaredPorts) virtual
    && lib.all (l: l.targetPort == l.virtualPort) listeners;

  # Stalwart admin, Bitcoin RPC, and TLS must never be onion virtual ports.
  neverExposePorts = [
    443
    8080
    8332
    18332
    18333
    18443
    18891
  ];

  hasForbiddenPort = ports: lib.any (p: builtins.elem p neverExposePorts) ports;

  declaredPortsOnlyOk =
    svc:
    listenersExposeOnlyDeclaredPorts {
      inherit (svc) listeners;
      declaredPorts = svc.declaredPorts;
    }
    && !(hasForbiddenPort svc.declaredPorts)
    && !(hasForbiddenPort (virtualPortsOf svc.listeners))
    && (svc.undeclaredPortAction or undeclaredPortAction) == "destroy";
in
{
  inherit
    declaredPublicHttpPorts
    undeclaredPortAction
    restrictedDiscoveryNames
    maxServiceNameLength
    normalizeHost
    nicknameCharsetOk
    serviceNameCharsetOk
    isRestrictedDiscoveryRequired
    restrictedDiscoveryOk
    mkListener
    httpListeners
    nicknameSlug
    hostToNickname
    siteServiceName
    isMailHost
    isWwwHost
    isMtaStsHost
    isEsploraHost
    skipGenericSite
    publicHttpHosts
    nicknameForHost
    virtualPortsOf
    listenersExposeOnlyDeclaredPorts
    neverExposePorts
    hasForbiddenPort
    declaredPortsOnlyOk
    ;
}
