# Mutual recovery SSH. Each machine has its own identityFile (private host
# path, never /nix/store). The peer public key is authorized for
# authorizedUser. Operator leftover: generate two strictly separate
# per-machine ed25519 keypairs on the machines (root custody). Install each
# private key only on that machine at identityFile. Place the peer public
# key at peerPublicKeyFile and the peer SSH host key at peerKnownHostsFile.
# This module does not mint keys. /var/lib/surmount/secrets is root:root.
{
  config,
  lib,
  ...
}:
let
  inherit (lib)
    mkEnableOption
    mkOption
    mkIf
    mkDefault
    mkMerge
    mkForce
    types
    ;
  cfg = config.surmount.mutualRecoverySsh;
  hostName = config.networking.hostName;
  hostPaths = import ./lib/host-paths.nix { inherit lib; };
  destIdentity = "/var/lib/surmount/secrets/mutual-recovery-ssh/surmount-2-id_ed25519";
  mailIdentity = "/var/lib/surmount/secrets/mutual-recovery-ssh/surmount-1-id_ed25519";
  destPeerPub = "/var/lib/surmount/secrets/mutual-recovery-ssh/surmount-1.pub";
  mailPeerPub = "/var/lib/surmount/secrets/mutual-recovery-ssh/surmount-2.pub";
  destPeerKh = "/var/lib/surmount/secrets/mutual-recovery-ssh/surmount-1-host.pub";
  mailPeerKh = "/var/lib/surmount/secrets/mutual-recovery-ssh/surmount-2-host.pub";
  isDest = hostName == "surmount-2";
  # Dest-eval mail-vps networking.hostName is surmount-1 (public default is
  # mail-vps). Empty identityFile/peerHost is a miss.
  isMail = hostName == "mail-vps" || hostName == "surmount-1";
in
{
  options.surmount.mutualRecoverySsh = {
    enable = mkEnableOption "disjoint mutual recovery SSH" // {
      default = true;
    };
    identityFile = mkOption {
      type = types.str;
      default = if isDest then destIdentity else if isMail then mailIdentity else "";
      description = "Private recovery identity on this machine. Host path string, not a store path.";
    };
    peerPublicKeyFile = mkOption {
      type = types.str;
      default = if isDest then destPeerPub else if isMail then mailPeerPub else "";
      description = "Peer recovery public key authorized on this machine. Host path string.";
    };
    peerHost = mkOption {
      type = types.str;
      default = if isDest then "surmount-1" else if isMail then "surmount-2" else "";
      description = "Peer networking.hostName for recovery SSH.";
    };
    peerKnownHostsFile = mkOption {
      type = types.str;
      default = if isDest then destPeerKh else if isMail then mailPeerKh else "";
      description = "Peer SSH host public key file. Host path string, not a private key.";
    };
    authorizedUser = mkOption {
      type = types.str;
      default = "root";
      description = "Local user that accepts the peer recovery public key.";
    };
  };

  config = mkIf cfg.enable {
    assertions = [
      {
        assertion = hostPaths.strictHostPath cfg.identityFile;
        message = "surmount.mutualRecoverySsh.identityFile must be an absolute host path";
      }
      {
        assertion = hostPaths.strictHostPath cfg.peerPublicKeyFile;
        message = "surmount.mutualRecoverySsh.peerPublicKeyFile must be an absolute host path";
      }
      {
        assertion = hostPaths.strictHostPath cfg.peerKnownHostsFile;
        message = "surmount.mutualRecoverySsh.peerKnownHostsFile must be an absolute host path";
      }
      {
        assertion = cfg.peerHost != "";
        message = "surmount.mutualRecoverySsh.peerHost must be set";
      }
      {
        assertion = cfg.identityFile != cfg.peerPublicKeyFile && cfg.identityFile != cfg.peerKnownHostsFile && cfg.peerPublicKeyFile != cfg.peerKnownHostsFile;
        message = "surmount.mutualRecoverySsh identity, peer public, and peer known_hosts paths must be distinct";
      }
    ];

    # Dest nixpkgs programs.ssh has extraConfig, knownHosts, startAgent,
    # hosts. It has no enable and no matchBlocks (home-manager names).
    # extraConfig Host/HostName/User/IdentityFile is the client wiring.
    # nixpkgs programs.ssh.knownHosts.<name>.publicKeyFile is
    # lib.types.nullOr lib.types.path. Assigning a dest secret host path
    # there Nix-reads /var/lib/surmount/secrets at eval (knownHostsText
    # builtins.readFile into environment.etc."ssh/ssh_known_hosts").
    # knownHosts records the peer hostname. publicKey is a dummy string
    # so nixpkgs either-or does not require publicKeyFile. Do not assign
    # publicKeyFile. Do not assign knownHostsFiles (listOf path,
    # copyPathToStore). ssh reads peer host keys at runtime from
    # extraConfig string paths. Forced-empty ssh_known_hosts keeps dest
    # dest-eval dest dest-eval-contracts from baking knownHostsText.
    programs.ssh = {
      extraConfig = ''
        Host ${cfg.peerHost}
          HostName ${cfg.peerHost}
          User ${cfg.authorizedUser}
          IdentityFile ${cfg.identityFile}
          IdentitiesOnly yes
          UserKnownHostsFile ${cfg.peerKnownHostsFile}
          GlobalKnownHostsFile ${cfg.peerKnownHostsFile}
      '';
      knownHosts.${cfg.peerHost} = {
        hostNames = [ cfg.peerHost ];
        publicKey = "placeholder-not-a-host-key";
      };
    };

    environment.etc."ssh/ssh_known_hosts".text = mkForce "";

    # sshd reads peerPublicKeyFile at runtime via authorizedKeysFiles (a
    # types.str host path). Do not set users.users.*.openssh.authorizedKeys.keyFiles:
    # NixOS copies those files at eval and dest-eval forbids the host path.
    services.openssh.authorizedKeysFiles = [
      cfg.peerPublicKeyFile
    ];
  };
}
