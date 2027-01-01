# HA dest-eval names. tests/dest-eval-contracts.nix is the gate. This file does not nix build.
{
  destEvalFiles = [
    "tests/ha-service-backends.nix"
    "tests/ha-certificates-dns.nix"
    "tests/mail-vps-rustc-floor-pinned-drv.nix"
  ];
}
