# Dest-eval: dest yanked gates stay on. Token yanked-crate-dest-gate-ok.
# Named dest dest-eval contracts:
# yanked_crate_dest_gate_ok_deny_toml_yanked_deny
# yanked_crate_dest_gate_ok_ignore_is_only_rustsec_2024_0436
# yanked_crate_dest_gate_ok_dest_audit_does_not_disable_yanked
# yanked_crate_dest_gate_ok_dest_eval_contracts_loads_this
#
# Live dest Check is dest cargo deny check plus dest cargo audit --deny
# warnings with yanked on. This dest-eval checks dest Check config text.
# It does not require flake.nix sandbox yanked.enabled = false (that
# sandbox has no crates.io index). Do not inject a yanked crate into
# Cargo.lock.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/yanked-crate-dest-gate.nix
#
# Instantiate only. Do not dest-build dest ci. Do not just deploy.
{
  flake ? builtins.getFlake (toString ./..),
  ...
}:
let
  _flake = flake;
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;

  denyText = builtins.readFile ../deny.toml;
  deny = builtins.fromTOML denyText;
  auditText = builtins.readFile ../.cargo/audit.toml;
  audit = builtins.fromTOML auditText;
  destEvalContractsText = builtins.readFile ./dest-eval-contracts.nix;
  justText = builtins.readFile ../justfile;
  destHostText = builtins.readFile ../hosts/surmount-2/configuration.nix;

  yanked = deny.advisories.yanked or null;
  ignore = deny.advisories.ignore or null;
  ignoreList =
    if ignore == null then
      [ ]
    else if builtins.isList ignore then
      ignore
    else
      [ ignore ];

  yanked_crate_dest_gate_ok_deny_toml_yanked_deny =
    if yanked == null then
      throw "yanked_crate_dest_gate_ok_deny_toml_yanked_deny: deny.toml missing yanked key"
    else if yanked == "allow" then
      throw "yanked_crate_dest_gate_ok_deny_toml_yanked_deny: deny.toml yanked is allow"
    else if yanked != "deny" then
      throw (
        "yanked_crate_dest_gate_ok_deny_toml_yanked_deny: deny.toml yanked is not deny: "
        + (toString yanked)
      )
    else
      true;

  yanked_crate_dest_gate_ok_ignore_is_only_rustsec_2024_0436 =
    if ignoreList != [ "RUSTSEC-2024-0436" ] then
      throw (
        "yanked_crate_dest_gate_ok_ignore_is_only_rustsec_2024_0436: deny.toml ignore is not only RUSTSEC-2024-0436: "
        + builtins.concatStringsSep "," ignoreList
      )
    else
      true;

  auditYankedEnabled = (audit.yanked or { }).enabled or true;
  destCheckDisablesYanked =
    auditYankedEnabled == false
    || hasInfix "yanked.enabled = false" auditText
    || hasInfix "[yanked]" auditText
    || hasInfix "--no-yanked" justText
    || hasInfix "yanked.enabled = false" destHostText
    || hasInfix "yanked.enabled = false" destEvalContractsText;

  yanked_crate_dest_gate_ok_dest_audit_does_not_disable_yanked =
    if destCheckDisablesYanked then
      throw "yanked_crate_dest_gate_ok_dest_audit_does_not_disable_yanked: dest Check path or .cargo/audit.toml sets yanked.enabled = false"
    else
      true;

  yanked_crate_dest_gate_ok_dest_eval_contracts_loads_this =
    if !hasInfix "yanked-crate-dest-gate.nix" destEvalContractsText then
      throw "yanked_crate_dest_gate_ok_dest_eval_contracts_loads_this: dest-eval-contracts.nix must load tests/yanked-crate-dest-gate.nix"
    else
      true;
in
if !yanked_crate_dest_gate_ok_deny_toml_yanked_deny then
  throw "yanked-crate-dest-gate: deny.toml yanked contract failed"
else if !yanked_crate_dest_gate_ok_ignore_is_only_rustsec_2024_0436 then
  throw "yanked-crate-dest-gate: deny.toml ignore contract failed"
else if !yanked_crate_dest_gate_ok_dest_audit_does_not_disable_yanked then
  throw "yanked-crate-dest-gate: dest audit yanked-off contract failed"
else if !yanked_crate_dest_gate_ok_dest_eval_contracts_loads_this then
  throw "yanked-crate-dest-gate: dest-eval-contracts load contract failed"
else
  "yanked-crate-dest-gate-ok"
