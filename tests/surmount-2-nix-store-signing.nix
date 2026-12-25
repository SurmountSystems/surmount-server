# Dest-eval: dest nix-daemon signs with a dest host path, not a store
# path. mail-vps does not take the dest secret. Does not instantiate dest
# system.build.toplevel. Does not read ExecStart (that would force-realize
# a crane package).
# optionalToken-load from dest-eval-contracts. When this file exists, a
# throw is a red dest-eval (TDD until dest signing product lands).
# Named dest dest-eval contract:
# surmount_2_nix_store_signing_ok_dest_secret_key_files_host_path
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 build .#checks.x86_64-linux.dest-eval-contracts
#
# Instantiate only. Do not dest-build dest ci. Do not just deploy.
{
  flake ? builtins.getFlake (toString ./..),
  ...
}:
let
  inherit (flake.inputs.nixpkgs) lib;
  destCfg = flake.nixosConfigurations.surmount-2.config;
  mailCfg = flake.nixosConfigurations.mail-vps.config;
  destSigningPath = "/var/lib/surmount/secrets/surmount-builder-2.sec";
  destKeys = destCfg.nix.settings.secret-key-files or null;
  mailKeys = mailCfg.nix.settings.secret-key-files or [ ];
  rules = destCfg.systemd.tmpfiles.rules or [ ];
  keyName = "surmount-nix-store-signing-key";
  keyExists = destCfg.systemd.services ? surmount-nix-store-signing-key;
  daemonSvc = destCfg.systemd.services.nix-daemon;

  asStrList =
    v:
    if v == null then
      [ ]
    else if builtins.isList v then
      map toString v
    else
      lib.splitString " " (toString v);

  # Inspect Type, Before, after, requires. Never ExecStart.
  keyType =
    if !keyExists then
      null
    else
      destCfg.systemd.services.surmount-nix-store-signing-key.serviceConfig.Type or null;
  keyBefore =
    if !keyExists then
      [ ]
    else
      asStrList (destCfg.systemd.services.surmount-nix-store-signing-key.before or [ ])
      ++ asStrList (destCfg.systemd.services.surmount-nix-store-signing-key.unitConfig.Before or null);
  keyRequires =
    if !keyExists then
      [ ]
    else
      asStrList (destCfg.systemd.services.surmount-nix-store-signing-key.requires or [ ]);
  daemonAfter = asStrList (daemonSvc.after or [ ]);
  daemonRequires = asStrList (daemonSvc.requires or [ ]);
  _inspectedRequires = keyRequires ++ daemonRequires;

  entryIsHostString =
    v:
    builtins.typeOf v == "string"
    && !(lib.hasPrefix "/nix/store" v)
    && v != builtins.storeDir
    && !(lib.hasPrefix (builtins.storeDir + "/") v);

  destSigningLike =
    if builtins.isList destKeys then
      builtins.filter (e: e == destSigningPath || lib.hasInfix "surmount-builder-2" e) destKeys
    else
      [ ];

  mailHasDestPath =
    if builtins.isList mailKeys then
      builtins.any (e: toString e == destSigningPath) mailKeys
    else
      lib.hasInfix destSigningPath (toString mailKeys);

  surmount_2_nix_store_signing_ok_dest_secret_key_files_host_path =
    if !builtins.isList destKeys then
      throw "surmount-2-nix-store-signing: dest nix.settings.secret-key-files must be a list"
    else if !builtins.all entryIsHostString destKeys then
      throw "surmount-2-nix-store-signing: dest secret-key-files entries must be host strings, not Nix paths or store paths"
    else if destSigningLike == [ ] || !builtins.all (e: e == destSigningPath) destSigningLike then
      throw "surmount-2-nix-store-signing: dest secret-key-files dest signing path must be ${destSigningPath}"
    else if !(builtins.any (r: lib.hasInfix "d /var/lib/surmount/secrets 0700" (toString r)) rules) then
      throw "surmount-2-nix-store-signing: dest tmpfiles.rules must include d /var/lib/surmount/secrets 0700"
    else if !keyExists then
      throw "surmount-2-nix-store-signing: dest systemd.services.surmount-nix-store-signing-key is missing"
    else if keyType != "oneshot" then
      throw "surmount-2-nix-store-signing: dest ${keyName} Type must be oneshot"
    else if !(builtins.elem "nix-daemon.service" keyBefore) then
      throw "surmount-2-nix-store-signing: dest ${keyName} Before must contain nix-daemon.service (requires=${builtins.toJSON _inspectedRequires})"
    else if !(builtins.elem "surmount-nix-store-signing-key.service" daemonAfter) then
      throw "surmount-2-nix-store-signing: dest nix-daemon.after must contain surmount-nix-store-signing-key.service"
    else if mailHasDestPath then
      throw "surmount-2-nix-store-signing: mail-vps nix.settings.secret-key-files must not contain ${destSigningPath}"
    else
      true;
in
assert surmount_2_nix_store_signing_ok_dest_secret_key_files_host_path;
"surmount-2-nix-store-signing-ok"
