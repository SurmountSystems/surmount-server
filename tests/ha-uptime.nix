# Dest-eval: public status replaces the shared Arti unit when HA is enabled.
# Named dest dest-eval token (L2-3 3c, spec section 6):
#   status_replaces_legacy_arti_unit_when_ha_enabled
#
# Reads crates/management-ui/src/status.rs only. Does not import flake.nix
# or tests/module-eval.nix. Zero Python. Instantiate only.
#
# Standalone:
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/ha-uptime.nix
#
# Call from flake (L2-0 dest-eval-contracts):
#   import ./tests/ha-uptime.nix { inherit pkgs lib; }
# Returns { ok = [ "status_replaces_legacy_arti_unit_when_ha_enabled" ]; }
# or throws on a failed assert.
#
# Spec 6: "Replace the fixed legacy Arti entry in DASHBOARD_UNITS with
# dynamically discovered per-service units when HA is enabled."
# The shared unit is surmount-arti-hidden-service. Isolated units are
# surmount-arti-<name>.service from the catalog.

let
  call =
    {
      flake ? null,
      ...
    }:
    let
      _flake = flake;
      hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
      statusSrc = builtins.readFile ../crates/management-ui/src/status.rs;

      status_replaces_legacy_arti_unit_when_ha_enabled =
        if !hasInfix "fn dashboard_units" statusSrc then
          throw "status_replaces_legacy_arti_unit_when_ha_enabled: dashboard_units missing"
        else if !hasInfix "fn start_ha_status" statusSrc then
          throw "status_replaces_legacy_arti_unit_when_ha_enabled: start_ha_status missing"
        else if !hasInfix "LEGACY_ARTI_UNIT" statusSrc then
          throw "status_replaces_legacy_arti_unit_when_ha_enabled: LEGACY_ARTI_UNIT missing"
        else if !hasInfix "surmount-arti-hidden-service.service" statusSrc then
          throw "status_replaces_legacy_arti_unit_when_ha_enabled: shared Arti unit string missing"
        else if !hasInfix "HA_ARTI_DASHBOARD_UNITS" statusSrc then
          throw "status_replaces_legacy_arti_unit_when_ha_enabled: HA_ARTI_DASHBOARD_UNITS missing"
        else if !hasInfix "surmount-arti-mail-smtp.service" statusSrc then
          throw "status_replaces_legacy_arti_unit_when_ha_enabled: isolated catalog unit surmount-arti-mail-smtp.service missing"
        else if !hasInfix ".filter(|u| *u != LEGACY_ARTI_UNIT)" statusSrc then
          throw "status_replaces_legacy_arti_unit_when_ha_enabled: dashboard_units must drop LEGACY_ARTI_UNIT when HA is enabled"
        else if !hasInfix "items.retain(|i| i.unit != Some(LEGACY_ARTI_UNIT))" statusSrc then
          throw "status_replaces_legacy_arti_unit_when_ha_enabled: inventory must drop the shared Arti row when HA is enabled"
        else if !hasInfix "chain(HA_ARTI_DASHBOARD_UNITS" statusSrc then
          throw "status_replaces_legacy_arti_unit_when_ha_enabled: HA probes must chain isolated catalog units"
        else
          "status_replaces_legacy_arti_unit_when_ha_enabled";

      results = [ status_replaces_legacy_arti_unit_when_ha_enabled ];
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
    builtins.concatStringsSep "\n" (call { }).ok;
}
