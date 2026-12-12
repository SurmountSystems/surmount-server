# Pure arti.toml text for onion service hardening (arti-v2.9.0 schema).
#
# Keys checked against arti-v2.9.0 crates/arti/src/arti-example-config.toml
# and crates/tor-hsservice/src/config.rs:
#   [onion_services."<nickname>"] enable_pow (bool), pow_rend_queue_depth
#   (usize), rate_limit_at_intro = [rate per second, burst], and the
#   top-level [vanguards] mode ("auto" | "full" | "lite" | "disabled").
# enable_pow = true is a config error on an Arti built without the
# hs-pow-full cargo feature. No key material here.
#
# Returned strings start at column 0 with no trailing newline so callers can
# interpolate them into an indented Nix string.

{ lib }:
{
  # Lines that follow proxy_ports inside one [onion_services."<nickname>"].
  onionServiceHardeningKeys =
    { pow, introRateLimit }:
    lib.concatStringsSep "\n" [
      "enable_pow = ${lib.boolToString pow.enable}"
      "pow_rend_queue_depth = ${toString pow.rendQueueDepth}"
      "rate_limit_at_intro = [${toString introRateLimit.perSecond}, ${toString introRateLimit.burst}]"
    ];

  # Top-level table for onion service circuits.
  vanguardsTable =
    { mode }:
    lib.concatStringsSep "\n" [
      "[vanguards]"
      "mode = \"${mode}\""
    ];
}
