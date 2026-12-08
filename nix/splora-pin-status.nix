# Splora git pin the systems status surface must observe.
# The management UI unit exports environment. Host status and the
# systems dashboard read that same string. The locked flake input rev
# has to match expected or this file throws.
{ lib, sploraRev }:
let
  expected = "308112069a95a23c7130a2e74ee667616643be06";
in
if !lib.isString sploraRev || sploraRev != expected then
  throw "splora status pin is ${toString sploraRev}, expected ${expected}"
else
  {
    rev = sploraRev;
    environment = "SURMOUNT_SPLORA_REV=${sploraRev}";
  }
