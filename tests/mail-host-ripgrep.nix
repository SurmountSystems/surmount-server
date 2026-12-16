# Realized mail-vps PATH has rg. t75 in module-eval.nix is eval-only
# (environment.systemPackages name). This check instantiates the mail-vps
# toplevel so vendor store gets nixos-system-*/sw/bin/rg.
#
# Call from flake.nix:
#   import ./tests/mail-host-ripgrep.nix {
#     inherit pkgs;
#     toplevel = self.nixosConfigurations.mail-vps.config.system.build.toplevel;
#   }
{ pkgs, toplevel }:
pkgs.runCommand "t75-mail-host-ripgrep" { } ''
  set -euo pipefail
  test -x ${toplevel}/sw/bin/rg
  ${toplevel}/sw/bin/rg --version
  ${toplevel}/sw/bin/rg --version | grep -F '16.0.0'
  mkdir -p "$out"
  echo t75-mail-host-ripgrep-ok > "$out/ok"
''
