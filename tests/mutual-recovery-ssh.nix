# Dest-eval: both hosts wire disjoint mutual recovery SSH.
# dest (surmount-2) can recover mail (surmount-1 / mail-vps) and mail can
# recover dest. Per-machine identity paths are distinct host strings, never
# /nix/store, never shared. Does not instantiate system.build.toplevel.
# Standalone dest-eval (do not edit tests/dest-eval-contracts.nix):
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/mutual-recovery-ssh.nix
#
# Named dest dest-eval token: mutual-recovery-ssh-ok
# extraConfig host strings, knownHosts peer hostNames, authorizedKeysFiles
# as host strings, three distinct host paths never /nix/store. Does not
# require programs.ssh.knownHosts.*.publicKeyFile on a dest secret path.
# Throws until modules/mutual-recovery-ssh.nix is imported on dest
# (nix/surmount-2-nixos-modules.nix) and on mail (modules/default.nix).
# Option names live in that module file, not modules/options.nix:
#   surmount.mutualRecoverySsh.enable
#   surmount.mutualRecoverySsh.identityFile
#   surmount.mutualRecoverySsh.peerPublicKeyFile
#   surmount.mutualRecoverySsh.peerHost
#   surmount.mutualRecoverySsh.peerKnownHostsFile
# Optional (default root when absent):
#   surmount.mutualRecoverySsh.authorizedUser
#
# Instantiate only. Do not dest-build dest ci. Do not just deploy.
# --file dest-eval must return a string token or throw, not a function
# (nix eval --raw cannot coerce a lambda). dest-eval-contracts can still
# load this file as a non-function.
let
  flake = builtins.getFlake (toString ./..);
  inherit (flake.inputs.nixpkgs) lib;
  hostPaths = import ../modules/lib/host-paths.nix { inherit lib; };
  dest = flake.nixosConfigurations.surmount-2;
  mail = flake.nixosConfigurations.mail-vps;
  destCfg = dest.config;
  mailCfg = mail.config;
  destOpts = dest.options;
  mailOpts = mail.options;

  sshHas = opts: name: opts.programs.ssh ? ${name};

  asStr = v: if v == null then "" else toString v;

  asStrList =
    v:
    if v == null then
      [ ]
    else if builtins.isList v then
      map toString v
    else
      [ (toString v) ];

  storePrefix =
    p:
    let
      s = toString p;
    in
    lib.hasPrefix "/nix/store/" s || lib.hasPrefix (builtins.storeDir + "/") s || s == builtins.storeDir;

  isHostString =
    v:
    builtins.typeOf v == "string"
    && v != ""
    && !(builtins.isPath v)
    && hostPaths.strictHostPath v
    && !storePrefix v;

  namesPeer =
    peer: s:
    let
      t = asStr s;
    in
    t != "" && (t == peer || lib.hasInfix peer t);

  sshBlocks =
    cfg: opts:
    if sshHas opts "matchBlocks" then cfg.programs.ssh.matchBlocks or { } else { };

  extraConfig = cfg: asStr (cfg.programs.ssh.extraConfig or "");

  extraConfigHasHostPath =
    extra: key: path:
    path != "" && lib.hasInfix ("${key} ${path}") extra;

  knownHosts = cfg: cfg.programs.ssh.knownHosts or { };

  blockTargetsPeer =
    peer: block:
    namesPeer peer (block.host or "")
    || namesPeer peer (block.hostname or "")
    || namesPeer peer (block.match or "");

  matchTargetsPeer =
    peer: blocks:
    let
      attrs = if builtins.isAttrs blocks then blocks else { };
    in
    builtins.any (n: namesPeer peer n) (builtins.attrNames attrs)
    || lib.any (blockTargetsPeer peer) (builtins.attrValues attrs);

  extraTargetsPeer =
    peer: extra:
    lib.hasInfix ("Host " + peer) extra || lib.hasInfix ("HostName " + peer) extra;

  sshTargetsPeer =
    cfg: opts: peer:
    matchTargetsPeer peer (sshBlocks cfg opts) || extraTargetsPeer peer (extraConfig cfg);

  matchIdentityFiles =
    blocks:
    let
      attrs = if builtins.isAttrs blocks then blocks else { };
    in
    lib.concatMap (b: asStrList (b.identityFile or [ ])) (builtins.attrValues attrs);

  knownHostsTargetsPeer =
    peer: kh:
    let
      attrs = if builtins.isAttrs kh then kh else { };
    in
    builtins.any (n: namesPeer peer n) (builtins.attrNames attrs)
    || lib.any (
      e: lib.any (namesPeer peer) (asStrList (e.hostNames or [ ]) ++ asStrList (e.extraHostNames or [ ]))
    ) (builtins.attrValues attrs);

  knownHostsPublicKeyFiles =
    kh:
    let
      attrs = if builtins.isAttrs kh then kh else { };
    in
    lib.concatMap (e: asStrList (e.publicKeyFile or [ ])) (builtins.attrValues attrs);

  userKeyFiles =
    cfg: user:
    if !(cfg.users.users ? ${user}) then
      [ ]
    else
      asStrList (cfg.users.users.${user}.openssh.authorizedKeys.keyFiles or [ ]);

  sshdKeyFiles = cfg: asStrList (cfg.services.openssh.authorizedKeysFiles or [ ]);

  recoveryKeyFiles =
    cfg: mrs:
    let
      authUser = asStr (mrs.authorizedUser or "root");
      users = lib.unique (
        [
          "root"
          authUser
          "surmount"
          "nixbuilder"
        ]
        ++ lib.optional (authUser != "") authUser
      );
    in
    lib.concatMap (userKeyFiles cfg) users ++ sshdKeyFiles cfg;

  keyFilesHas = files: path: builtins.elem path files;

  destHasMrs = destOpts.surmount ? mutualRecoverySsh;
  mailHasMrs = mailOpts.surmount ? mutualRecoverySsh;
  destMrs = if destHasMrs then destCfg.surmount.mutualRecoverySsh else { };
  mailMrs = if mailHasMrs then mailCfg.surmount.mutualRecoverySsh else { };

  destEnable = destMrs.enable or false;
  mailEnable = mailMrs.enable or false;
  destId = destMrs.identityFile or "";
  mailId = mailMrs.identityFile or "";
  destPeerPub = destMrs.peerPublicKeyFile or "";
  mailPeerPub = mailMrs.peerPublicKeyFile or "";
  destPeerHost = asStr (destMrs.peerHost or "");
  mailPeerHost = asStr (mailMrs.peerHost or "");
  destPeerKh = destMrs.peerKnownHostsFile or "";
  mailPeerKh = mailMrs.peerKnownHostsFile or "";
  destWantedPeer = asStr destCfg.networking.hostName;
  mailWantedPeer = asStr mailCfg.networking.hostName;

  destKeys = recoveryKeyFiles destCfg destMrs;
  mailKeys = recoveryKeyFiles mailCfg mailMrs;
  destSshd = sshdKeyFiles destCfg;
  mailSshd = sshdKeyFiles mailCfg;
  destExtra = extraConfig destCfg;
  mailExtra = extraConfig mailCfg;
  destKhFiles = knownHostsPublicKeyFiles (knownHosts destCfg);
  mailKhFiles = knownHostsPublicKeyFiles (knownHosts mailCfg);
  destMatchIds = matchIdentityFiles (sshBlocks destCfg destOpts);
  mailMatchIds = matchIdentityFiles (sshBlocks mailCfg mailOpts);

  destSshOn =
    if sshHas destOpts "enable" then destCfg.programs.ssh.enable or false else null;
  mailSshOn =
    if sshHas mailOpts "enable" then mailCfg.programs.ssh.enable or false else null;

  destPathsDistinct =
    destId != destPeerPub && destId != destPeerKh && destPeerPub != destPeerKh;
  mailPathsDistinct =
    mailId != mailPeerPub && mailId != mailPeerKh && mailPeerPub != mailPeerKh;
in
if !destHasMrs then
  throw "mutual-recovery-ssh: dest options.surmount.mutualRecoverySsh is missing (import modules/mutual-recovery-ssh.nix from nix/surmount-2-nixos-modules.nix)"
else if !mailHasMrs then
  throw "mutual-recovery-ssh: mail-vps options.surmount.mutualRecoverySsh is missing (import modules/mutual-recovery-ssh.nix from modules/default.nix)"
else if destEnable != true then
  throw "mutual-recovery-ssh: dest surmount.mutualRecoverySsh.enable must be true"
else if mailEnable != true then
  throw "mutual-recovery-ssh: mail-vps surmount.mutualRecoverySsh.enable must be true"
else if destId == "" then
  throw "mutual-recovery-ssh: dest identityFile is missing (empty string is a miss)"
else if mailId == "" then
  throw "mutual-recovery-ssh: mail-vps identityFile is missing (empty string is a miss)"
else if !isHostString destId then
  throw "mutual-recovery-ssh: dest identityFile must be an absolute host string /[A-Za-z0-9._/-]+, not a store path"
else if !isHostString mailId then
  throw "mutual-recovery-ssh: mail-vps identityFile must be an absolute host string /[A-Za-z0-9._/-]+, not a store path"
else if destId == mailId then
  throw "mutual-recovery-ssh: dest and mail-vps identityFile paths must be distinct per-machine keys"
else if destPeerPub == "" then
  throw "mutual-recovery-ssh: dest peerPublicKeyFile is missing (empty string is a miss)"
else if mailPeerPub == "" then
  throw "mutual-recovery-ssh: mail-vps peerPublicKeyFile is missing (empty string is a miss)"
else if !isHostString destPeerPub then
  throw "mutual-recovery-ssh: dest peerPublicKeyFile must be an absolute host string, not a store path"
else if !isHostString mailPeerPub then
  throw "mutual-recovery-ssh: mail-vps peerPublicKeyFile must be an absolute host string, not a store path"
else if destPeerPub == destId then
  throw "mutual-recovery-ssh: dest peerPublicKeyFile must not equal dest identityFile"
else if mailPeerPub == mailId then
  throw "mutual-recovery-ssh: mail-vps peerPublicKeyFile must not equal mail-vps identityFile"
else if destPeerPub == mailPeerPub then
  throw "mutual-recovery-ssh: dest and mail-vps peerPublicKeyFile paths must be distinct"
else if destPeerPub == mailId then
  throw "mutual-recovery-ssh: dest must not take mail-vps identityFile as peerPublicKeyFile"
else if mailPeerPub == destId then
  throw "mutual-recovery-ssh: mail-vps must not take dest identityFile as peerPublicKeyFile"
else if destPeerHost == "" then
  throw "mutual-recovery-ssh: dest peerHost is missing (empty string is a miss)"
else if mailPeerHost == "" then
  throw "mutual-recovery-ssh: mail-vps peerHost is missing (empty string is a miss)"
else if destPeerHost != mailWantedPeer then
  throw "mutual-recovery-ssh: dest peerHost must be the mail-vps networking.hostName (${mailWantedPeer})"
else if mailPeerHost != destWantedPeer then
  throw "mutual-recovery-ssh: mail-vps peerHost must be the dest networking.hostName (${destWantedPeer})"
else if destPeerKh == "" then
  throw "mutual-recovery-ssh: dest peerKnownHostsFile is missing (empty string is a miss)"
else if mailPeerKh == "" then
  throw "mutual-recovery-ssh: mail-vps peerKnownHostsFile is missing (empty string is a miss)"
else if !isHostString destPeerKh then
  throw "mutual-recovery-ssh: dest peerKnownHostsFile must be an absolute host string, not a store path"
else if !isHostString mailPeerKh then
  throw "mutual-recovery-ssh: mail-vps peerKnownHostsFile must be an absolute host string, not a store path"
else if !destPathsDistinct then
  throw "mutual-recovery-ssh: dest identityFile, peerPublicKeyFile, and peerKnownHostsFile must be three distinct host paths"
else if !mailPathsDistinct then
  throw "mutual-recovery-ssh: mail-vps identityFile, peerPublicKeyFile, and peerKnownHostsFile must be three distinct host paths"
else if destSshOn != null && destSshOn != true then
  throw "mutual-recovery-ssh: dest programs.ssh.enable must be true so recovery matchBlocks apply"
else if mailSshOn != null && mailSshOn != true then
  throw "mutual-recovery-ssh: mail-vps programs.ssh.enable must be true so recovery matchBlocks apply"
else if !(sshTargetsPeer destCfg destOpts destPeerHost) then
  throw "mutual-recovery-ssh: dest programs.ssh matchBlocks or extraConfig must target peer ${destPeerHost}"
else if !(sshTargetsPeer mailCfg mailOpts mailPeerHost) then
  throw "mutual-recovery-ssh: mail-vps programs.ssh matchBlocks or extraConfig must target peer ${mailPeerHost}"
else if builtins.elem mailId destMatchIds then
  throw "mutual-recovery-ssh: dest matchBlocks must not use mail-vps identityFile"
else if builtins.elem destId mailMatchIds then
  throw "mutual-recovery-ssh: mail-vps matchBlocks must not use dest identityFile"
else if !(knownHostsTargetsPeer destPeerHost (knownHosts destCfg)) then
  throw "mutual-recovery-ssh: dest programs.ssh.knownHosts must record peer ${destPeerHost}"
else if !(knownHostsTargetsPeer mailPeerHost (knownHosts mailCfg)) then
  throw "mutual-recovery-ssh: mail-vps programs.ssh.knownHosts must record peer ${mailPeerHost}"
else if !(extraConfigHasHostPath destExtra "IdentityFile" destId) then
  throw "mutual-recovery-ssh: dest extraConfig IdentityFile must be dest identityFile as a host string"
else if !(extraConfigHasHostPath mailExtra "IdentityFile" mailId) then
  throw "mutual-recovery-ssh: mail-vps extraConfig IdentityFile must be mail-vps identityFile as a host string"
else if !(extraConfigHasHostPath destExtra "UserKnownHostsFile" destPeerKh) then
  throw "mutual-recovery-ssh: dest extraConfig UserKnownHostsFile must be dest peerKnownHostsFile as a host string"
else if !(extraConfigHasHostPath mailExtra "UserKnownHostsFile" mailPeerKh) then
  throw "mutual-recovery-ssh: mail-vps extraConfig UserKnownHostsFile must be mail-vps peerKnownHostsFile as a host string"
else if !(extraConfigHasHostPath destExtra "GlobalKnownHostsFile" destPeerKh) then
  throw "mutual-recovery-ssh: dest extraConfig GlobalKnownHostsFile must be dest peerKnownHostsFile as a host string"
else if !(extraConfigHasHostPath mailExtra "GlobalKnownHostsFile" mailPeerKh) then
  throw "mutual-recovery-ssh: mail-vps extraConfig GlobalKnownHostsFile must be mail-vps peerKnownHostsFile as a host string"
else if lib.hasInfix "/nix/store/" destExtra then
  throw "mutual-recovery-ssh: dest extraConfig must not name a /nix/store path"
else if lib.hasInfix "/nix/store/" mailExtra then
  throw "mutual-recovery-ssh: mail-vps extraConfig must not name a /nix/store path"
else if keyFilesHas destKhFiles destId then
  throw "mutual-recovery-ssh: dest knownHosts must not name dest identityFile (private)"
else if keyFilesHas mailKhFiles mailId then
  throw "mutual-recovery-ssh: mail-vps knownHosts must not name mail-vps identityFile (private)"
else if keyFilesHas destKhFiles destPeerKh then
  throw "mutual-recovery-ssh: dest knownHosts must not set publicKeyFile to dest peerKnownHostsFile (dest secret host path)"
else if keyFilesHas mailKhFiles mailPeerKh then
  throw "mutual-recovery-ssh: mail-vps knownHosts must not set publicKeyFile to mail-vps peerKnownHostsFile (dest secret host path)"
else if !(keyFilesHas destSshd destPeerPub) then
  throw "mutual-recovery-ssh: dest authorizedKeysFiles must include dest peerPublicKeyFile as a host string"
else if !(keyFilesHas mailSshd mailPeerPub) then
  throw "mutual-recovery-ssh: mail-vps authorizedKeysFiles must include mail-vps peerPublicKeyFile as a host string"
else if storePrefix destPeerPub || !(isHostString destPeerPub) then
  throw "mutual-recovery-ssh: dest authorizedKeysFiles peerPublicKeyFile must be a host string, never /nix/store"
else if storePrefix mailPeerPub || !(isHostString mailPeerPub) then
  throw "mutual-recovery-ssh: mail-vps authorizedKeysFiles peerPublicKeyFile must be a host string, never /nix/store"
else if keyFilesHas destKeys destId then
  throw "mutual-recovery-ssh: dest authorizedKeys must not include dest identityFile (private)"
else if keyFilesHas mailKeys mailId then
  throw "mutual-recovery-ssh: mail-vps authorizedKeys must not include mail-vps identityFile (private)"
else if keyFilesHas destKeys mailId then
  throw "mutual-recovery-ssh: dest must not take mail-vps identityFile (private) in authorizedKeys"
else if keyFilesHas mailKeys destId then
  throw "mutual-recovery-ssh: mail-vps must not take dest identityFile (private) in authorizedKeys"
else
  "mutual-recovery-ssh-ok"
