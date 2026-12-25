# Realized generic mkPkgsBare PATH has rg 16.0.0. t75 in module-eval.nix
# is eval-only (environment.systemPackages name). This check does not
# take config.system.build.toplevel. ci inspects named derivations.
# mail-vps.pkgs.ripgrep.version is eval-only (not toplevel).
#
# Call from flake.nix:
#   import ./tests/mail-host-ripgrep.nix {
#     inherit pkgs;
#     ripgrep = (mkPkgsBare system).ripgrep;
#     mailVpsRipgrepVersion = self.nixosConfigurations.mail-vps.pkgs.ripgrep.version;
#   }
{
  pkgs,
  ripgrep,
  mailVpsRipgrepVersion,
}:
if mailVpsRipgrepVersion != "16.0.0" then
  throw ("mail-vps.pkgs.ripgrep.version is not 16.0.0: " + mailVpsRipgrepVersion)
else
  pkgs.runCommand "t75-mail-host-ripgrep" { } ''
    set -euo pipefail
    test -x ${ripgrep}/bin/rg
    ${ripgrep}/bin/rg --version
    ${ripgrep}/bin/rg --version | grep -F '16.0.0'
    mkdir -p "$out"
    echo t75-mail-host-ripgrep-ok > "$out/ok"
  ''
