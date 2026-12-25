# deploy-rs magic-rollback canary lives under /run/deploy-rs, not /tmp.
# Imported from dest (nix/surmount-2-nixos-modules.nix) and mail-vps
# (modules/default.nix). Dest must not import whole modules/.

{
  systemd.tmpfiles.rules = [ "d /run/deploy-rs 0700 root root -" ];
}
