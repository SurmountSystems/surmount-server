# Dest-eval: per-host DNS-01, no private-key copy, independent DKIM, idempotent DNS.
# Named dest dest-eval contracts:
# certs_independent_dns01_per_host
# certs_private_keys_never_leave_host
# dkim_selectors_independent
# dns_update_is_idempotent
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/ha-certificates-dns.nix
#
# Instantiate only. Do not nix build. Do not just deploy. No live Namecheap.
# No tokens. L2-REG wires this into dest-eval-contracts / flake checks.
# dest-eval-contracts: function, so load() calls it. Standalone --file uses
# __toString (sibling tests/ha-service-backends.nix).
let
  call =
    {
      flake ? null,
      ...
    }:
    let
      _flake = flake;
      hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
      crate = ../crates/surmount-ha-dns;
      libSrc = builtins.readFile (crate + "/src/lib.rs");
      identitySrc = builtins.readFile (crate + "/src/identity.rs");
      dns01Src = builtins.readFile (crate + "/src/dns01.rs");
      dkimSrc = builtins.readFile (crate + "/src/dkim.rs");
      switcherSrc = builtins.readFile (crate + "/src/switcher.rs");
      testsSrc = builtins.readFile (crate + "/tests/ha_dns_contracts.rs");
      pkgSrc = builtins.readFile ../nix/packages/surmount-ha-dns.nix;
      all = libSrc + identitySrc + dns01Src + dkimSrc + switcherSrc + testsSrc + pkgSrc;

      certs_independent_dns01_per_host =
        if !hasInfix "fn certs_independent_dns01_per_host" testsSrc then
          throw "certs_independent_dns01_per_host: crate test missing"
        else if !hasInfix "insert_challenge_txt" dns01Src then
          throw "certs_independent_dns01_per_host: insert_challenge_txt missing"
        else if !hasInfix "remove_challenge_txt" dns01Src then
          throw "certs_independent_dns01_per_host: remove_challenge_txt missing"
        else if !hasInfix "_acme-challenge" dns01Src then
          throw "certs_independent_dns01_per_host: ACME challenge host missing"
        else if !hasInfix "r.value == value" dns01Src then
          throw "certs_independent_dns01_per_host: DNS-01 must add and remove only that TXT value"
        else
          true;

      certs_private_keys_never_leave_host =
        if !hasInfix "fn certs_private_keys_never_leave_host" testsSrc then
          throw "certs_private_keys_never_leave_host: crate test missing"
        else if hasInfix "copy_private_key_to_peer" all then
          throw "certs_private_keys_never_leave_host: copy_private_key_to_peer is forbidden"
        else if !hasInfix "/var/lib/surmount/secrets/ha/tls" identitySrc then
          throw "certs_private_keys_never_leave_host: TLS_KEY_ROOT missing"
        else if !hasInfix "/var/lib/surmount/secrets/ha/dkim" identitySrc then
          throw "certs_private_keys_never_leave_host: DKIM_KEY_ROOT missing"
        else if !hasInfix ".join(host)" identitySrc then
          throw "certs_private_keys_never_leave_host: private key path must join the host name"
        else if hasInfix ".join(\"shared\")" identitySrc then
          throw "certs_private_keys_never_leave_host: shared private key path across hosts"
        else
          true;

      dkim_selectors_independent =
        if !hasInfix "fn dkim_selectors_independent" testsSrc then
          throw "dkim_selectors_independent: crate test missing"
        else if !hasInfix "surmount-1-ed25519-1" dkimSrc then
          throw "dkim_selectors_independent: surmount-1-ed25519-1 missing"
        else if !hasInfix "surmount-1-rsa-1" dkimSrc then
          throw "dkim_selectors_independent: surmount-1-rsa-1 missing"
        else if !hasInfix "surmount-2-ed25519-1" dkimSrc then
          throw "dkim_selectors_independent: surmount-2-ed25519-1 missing"
        else if !hasInfix "surmount-2-rsa-1" dkimSrc then
          throw "dkim_selectors_independent: surmount-2-rsa-1 missing"
        else
          true;

      dns_update_is_idempotent =
        if !hasInfix "fn dns_update_is_idempotent" testsSrc then
          throw "dns_update_is_idempotent: crate test missing"
        else if !hasInfix "same_rr" switcherSrc then
          throw "dns_update_is_idempotent: apply must skip records already present (same_rr)"
        else if !hasInfix "stale epoch" switcherSrc then
          throw "dns_update_is_idempotent: apply must refuse a stale epoch"
        else
          true;

      pkg_ok =
        if !hasInfix "pname = \"surmount-ha-dns\"" pkgSrc then
          throw "ha-certificates-dns: nix package pname is not surmount-ha-dns"
        else
          true;
    in
    if !certs_independent_dns01_per_host then
      throw "certs_independent_dns01_per_host"
    else if !certs_private_keys_never_leave_host then
      throw "certs_private_keys_never_leave_host"
    else if !dkim_selectors_independent then
      throw "dkim_selectors_independent"
    else if !dns_update_is_idempotent then
      throw "dns_update_is_idempotent"
    else if !pkg_ok then
      throw "ha-certificates-dns: package contract failed"
    else
      "certs_independent_dns01_per_host certs_private_keys_never_leave_host dkim_selectors_independent dns_update_is_idempotent";
in
{
  __functor = _: call;
  __toString = _: call { };
  ok = call { };
}
