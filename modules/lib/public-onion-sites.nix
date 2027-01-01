# Public sites that each get one Arti v3 onion.
# Mail Hosts stay unmapped. www Hosts do not get a second onion.
# Esplora subdomain Hosts do not get an onion. Networks are paths
# on splora.<primary>. HS private keys never appear here.
# No shell helpers. Do not forward consoleNickname into publicHttpHosts.
#
# Console (servicesHostname) keeps artiHiddenService.nickname so the
# already-published management onion identity stays that site unless
# includeServicesHost is false (isolated catalog: console is
# management-admin; no public services onion without a public-safe backend).
# Other Hosts use nickname site-<hostname-with-dots-as-hyphens>.
# Declared onion port is 80 only.

{ lib }:
let
  onionSites = import ./onion-sites.nix { inherit lib; };

  inherit (onionSites)
    nicknameSlug
    publicHttpHosts
    hostToNickname
    siteServiceName
    declaredPublicHttpPorts
    httpListeners
    undeclaredPortAction
    normalizeHost
    ;

  siteNickname =
    {
      host,
      servicesHostname,
      consoleNickname,
    }:
    onionSites.nicknameForHost {
      inherit host servicesHostname consoleNickname;
    };

  publicOnionSites =
    {
      consoleNickname,
      servicesHostname,
      primaryDomain,
      mailHostname,
      extraStaticHosts,
      extraMailHostnames,
      includeServicesHost ? true,
      excludeHosts ? [ ],
    }:
    lib.filter (s: s.nickname != null) (
      map
        (
          host:
          let
            nickname = siteNickname {
              inherit host servicesHostname consoleNickname;
            };
            isConsole =
              includeServicesHost && normalizeHost host == normalizeHost servicesHostname && nickname != null;
          in
          {
            inherit host nickname;
            name = if isConsole then consoleNickname else siteServiceName host;
            virtualPorts = declaredPublicHttpPorts;
            listeners = httpListeners;
            access = "public";
            restrictedDiscovery = false;
            inherit undeclaredPortAction;
          }
        )
        (publicHttpHosts {
          inherit
            primaryDomain
            servicesHostname
            mailHostname
            extraStaticHosts
            extraMailHostnames
            includeServicesHost
            excludeHosts
            ;
        })
    );

  nicknamesJsonMap =
    sites:
    lib.listToAttrs (
      map (s: {
        name = s.host;
        value = s.nickname;
      }) (lib.filter (s: s.nickname != null) sites)
    );
in
{
  inherit
    nicknameSlug
    siteNickname
    publicHttpHosts
    publicOnionSites
    nicknamesJsonMap
    hostToNickname
    siteServiceName
    declaredPublicHttpPorts
    undeclaredPortAction
    ;
}
