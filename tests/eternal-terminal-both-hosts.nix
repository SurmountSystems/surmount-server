# Dest-eval: mail-vps and dest both enable stock nixpkgs
# services.eternal-terminal (TCP 2022). --file against the dest working
# tree. Not git+file of HEAD (unsigned dest host import is invisible to
# git+file of HEAD). Not a path: flake of this checkout as a named
# flake URI. Does not instantiate system.build.toplevel. Does not
# evaluate systemd.services.eternal-terminal.serviceConfig (that forces
# pkgs.eternal-terminal). Nice/MemoryMax are module-text, matching
# tests/eternal-terminal-contract.nix dummy-pkgs eval.
#
# Analog: tests/bus-relay-surmount-2.nix (standalone dest-eval --file)
# and tests/surmount-2-nix-store-signing.nix (both host configs).
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/eternal-terminal-both-hosts.nix
#
# Throws until dest imports modules/eternal-terminal.nix and dest stops
# forcing surmount.hardening.eternalTerminal.enable = false. Mail-vps
# already enables via modules/default.nix. Do not instantiate toplevel.
# Do not just deploy.
let
  flake = builtins.getFlake (toString ./..);
  mailCfg = flake.nixosConfigurations.mail-vps.config;
  destCfg = flake.nixosConfigurations.surmount-2.config;
  mailEt = mailCfg.services.eternal-terminal;
  destEt = destCfg.services.eternal-terminal;
  moduleText = builtins.readFile ../modules/eternal-terminal.nix;
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
in
if mailEt.enable != true then
  throw "eternal-terminal-both-hosts: mail-vps services.eternal-terminal.enable must be true"
else if mailEt.port != 2022 then
  throw "eternal-terminal-both-hosts: mail-vps services.eternal-terminal.port must be 2022"
else if destEt.enable != true then
  throw "eternal-terminal-both-hosts: surmount-2 services.eternal-terminal.enable must be true"
else if destCfg.surmount.hardening.eternalTerminal.enable != true then
  throw "eternal-terminal-both-hosts: surmount-2 surmount.hardening.eternalTerminal.enable must be true"
else if destEt.port != 2022 then
  throw "eternal-terminal-both-hosts: surmount-2 services.eternal-terminal.port must be 2022"
else if destEt.silent != false then
  throw "eternal-terminal-both-hosts: surmount-2 services.eternal-terminal.silent must be false"
else if !(builtins.elem 2022 destCfg.networking.firewall.allowedTCPPorts) then
  throw "eternal-terminal-both-hosts: surmount-2 networking.firewall.allowedTCPPorts must contain 2022"
else if hasInfix "Nice =" moduleText then
  throw "eternal-terminal-both-hosts: modules/eternal-terminal.nix must not set Nice"
else if hasInfix "MemoryMax =" moduleText then
  throw "eternal-terminal-both-hosts: modules/eternal-terminal.nix must not set MemoryMax"
else
  "eternal-terminal-both-hosts-ok"
