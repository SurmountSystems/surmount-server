# Sample host config for surmount.systems (flake #mail-vps).
#
# OS hostname default: mail-vps (lib.mkDefault). Operators set the real
# hostname on the machine or via a local overlay; do not commit first-deploy
# box names into this public tree.
# Flake primary attr: mail-vps. Alias: surmount-mail (same config).
# Host channel: release-26.11. stateVersion stays 26.05.
#
# Host-local overlay contract (hardware, SSH keys, net, real hostname, PEMs):
#   docs/deploy-host-local.md  -- private ./host-local at flake root; gitignored;
#   flake auto-imports when present (path: rebuild after deploy-host rsync).
#   Never copy into this tracked hosts/ path.
# Operator deploy driver (public rsync + host-local + path: rebuild; not CI):
#   nix run .#surmount-deploy-host / just deploy-host
# Security ladder B0-B7 (host-gated; leave https/Arti/ban commented here):
#   docs/deploy-host-local.md section 6
#
# First-deploy checklist (operator; do not invent material in git):
#   Private keys, PEMs, age identities, real public IPs, and long SSH pubs:
#   paste on the HOST only. Never commit them. Pre-commit scans patterns via
#   surmount-private-data (see docs/hygiene.md).
#   1. Generate hardware-configuration.nix on the real machine (or disko) and
#      import it (prefer host-local overlay; do not commit hardware-config here);
#      replace install-time placeholders below (qemu-guest, GRUB device, root
#      by-label). LUKS day-one vs plain disk is Q-HOST-2 open.
#   2. Paste SSH public keys for root and/or user surmount BEFORE switch with
#      password auth off (hardening default). Empty keys = lockout risk.
#      deploy-host fails loud if host-local authorized_keys is empty.
#   3. Set real public IPv4/IPv6 and DNS when known (docs/DNS.md). No invented IPs.
#   4. Install age key at /var/lib/sops-nix/key.txt (or rely on SSH host key).
#
#   --- (A) Product public edge (default: web.enable false) ---
#   P1: Axum (management-ui) owns public :80 and :443. Stalwart is backend
#   mail only; do not leave Stalwart as permanent product clearnet HTTPS.
#   5. After Stalwart first boot, free engine HTTPS :443 if present:
#      query NetworkListener; apply
#      /etc/surmount/stalwart/free-public-443-for-axum-edge.ndjson
#      (or WebUI). Rebind HTTP management to 127.0.0.1:8080. See
#      nix/stalwart/README.md and docs/EDGE_AND_TLS.md.
#   6. Place TLS PEMs on the HOST only (never in git), e.g.
#      /run/surmount-secrets/tls/{cert,key}.pem (key mode 0600).
#   7. Uncomment managementUi listenMode=https + public bind + PEM paths below
#      (port 443; redirectHttpToHttps for product :80).
#   7b. B4 BEFORE treating public services as production-safe: private
#      host-local authMode = "nostr" + sessionSecretPath + nostrAllowlistFile
#      + publicBaseUrl. Install Domain B session-secret (EnvironmentFile
#      SURMOUNT_SESSION_SECRET=...) and nostr-allowlist (npubs only). Default
#      authMode=off in this sample is loopback/lab only, NOT public-safe.
#      Never bake secrets or real npubs into this public file. See docs/OPS.md
#      (B4) and managementUi comments below.
#   8. Set surmount.secrets.requireDeployMaterial = true and list PEM (and
#      Arti) paths in requiredHostPaths (loud activation gate). Unit also
#      uses ConditionPathExists on PEMs for https and restart caps.
#   9. Host smoke: RESIDUAL.md highest-value next / Validation SoT
#      (`nix run .#e2e-host` / just e2e-host with SURMOUNT_E2E_HOST=1): MDWE, curl /health over
#      TLS, nginx inactive when web off, UI no CAP_NET_ADMIN, Stalwart not
#      holding product :443. After B4: anonymous console gated (OPS proof curls).
#
#   --- (B) Dual-run escape only (transitional nginx) ---
#  10. Set surmount.web.enable = true; keep managementUi listenMode=http
#      on loopback (module asserts against dual-run + public UI https).
#  11. Point ACME DNS A/AAAA at services/mail/apex for nginx vhosts.
#
#  12. Import Maildir via surmount-mail-import-maildir / Vandelay (docs/MIGRATION.md).
#  13. Mail-plane TLS: after deploy-host (ReadOnlyPaths + surmount-tls) and
#      a production leaf that names mail.<apex>, run
#      `just point-stalwart-mail-tls -- --live --restart` on the host.
#      Same durable PEMs as Axum. Not product browser :443.
#  14. Review sshguard bans and SSH exposure; lock SSH to admin nets if possible.
#  15. Enable surmount.artiHiddenService when HS identity is on host (later).
#      With https UI, leave arti backendAddress null so the module auto-
#      binds loopback cleartext API for the onion reverse-proxy (or set
#      managementUi.localCleartextListen / explicit backend).
#
# Apply (on the host, after first boot with nixos-anywhere / manual install):
#   nixos-rebuild switch --flake github:SurmountSystems/surmount-server#mail-vps
#   # path flake (includes untracked host-local; preferred on deploy checkout):
#   nixos-rebuild switch --flake path:/root/surmount-server#mail-vps
#   # alias (same config): #surmount-mail
#   # or operator driver (host-local checks + public sync + path: switch):
#   nix run .#surmount-deploy-host -- --target root@YOUR_HOST --host-local /path/to/host-local
#   # hang on "reloading user units for root": docs/deploy-host-local.md section 5

{
  config,
  lib,
  pkgs,
  modulesPath,
  ...
}:
{
  imports = [
    # Uncomment when you have hardware-configuration from nixos-generate-config:
    # ./hardware-configuration.nix
    # Install-time placeholder profile (qemu-guest). Replace with real host
    # profile / hardware-config after install; do not invent disks or LUKS here.
    (modulesPath + "/profiles/qemu-guest.nix")
    # release-26.11 module-list.nix always imports toothspin.nix, which
    # assigns hardware.bluetooth. Drop that module. Do not restore
    # services/hardware/bluetooth.nix.
    ../../nix/mail-vps-disable-toothspin.nix
    ../../nix/mail-vps-disable-home-assistant.nix
  ];

  # nixos/lib/eval-config.nix imports nixos/modules/module-list.nix, and
  # that list imports services/hardware/bluetooth.nix. The dry-run throws
  # "mail-host eval refuses python3" while evaluating that module's pkgs
  # argument. This mail host has no Bluetooth radio. Drop the module.
  # The same throw names services/torrent/transmission.nix while evaluating
  # pkgs for services.transmission.settings. This mail host does not run
  # Transmission. Drop that module too.
  # The next dry-run names services/networking/harmonia.nix while evaluating
  # the module argument pkgs. This mail host does not run Harmonia.
  # Drop that module too.
  # The dry-run after that names services/web-apps/mattermost.nix while
  # evaluating the module argument pkgs. This mail host does not run
  # Mattermost. Drop that module too. Do not rebind python3.
  # The next dry-run names services/networking/pdns-recursor.nix while
  # evaluating the module argument pkgs. This mail host resolves DNS as
  # a client. It does not run the PowerDNS recursor service. Drop that
  # module too. Do not rebind python3.
  # The dry-run after that names
  # services/monitoring/prometheus/xmpp-alerts.nix while evaluating the
  # module argument pkgs. This mail host does not run Prometheus XMPP
  # alerts. Drop that module too. Do not rebind python3.
  # The dry-run after that says the option hardware.bluetooth does not
  # exist. The definition is upstream
  # services/desktop-managers/gnome.nix line
  # `hardware.bluetooth.enable = mkDefault true` inside
  # `lib.mkIf serviceCfg.core-os-services.enable`. This mail host does
  # not run a GNOME desktop. services.desktopManager.gnome.enable is
  # not set true (upstream default false). Drop that module. Do not
  # restore services/hardware/bluetooth.nix.
  # The next dry-run names the same missing option, and the first
  # definition Nix prints is services/desktop-managers/cosmic.nix
  # (`hardware.bluetooth.enable = lib.mkDefault true` inside
  # `lib.mkIf cfg.enable`). lib/modules.nix shows only
  # `head merged.unmatchedDefns`, so the other always-imported
  # assigners are not printed yet. Each enable below defaults false
  # and this host does not set it true. Drop those modules too.
  # Do not restore services/hardware/bluetooth.nix.
  # system/boot/kexec.nix stays disabled. nixpkgs kexec.nix sets
  # boot.kexec.enable's default to
  # lib.meta.availableOn pkgs.stdenv.hostPlatform pkgs.kexec-tools.
  # This host does not set boot.kexec.enable = true.
  # release-26.11 programs/wayland/noctalia.nix assigns
  # hardware.bluetooth.enable inside mkIf
  # programs.noctalia.recommendedServices.enable. That enable is not
  # set true. The option hardware.bluetooth still has to exist for the
  # definition to type-check. Drop noctalia. Do not restore
  # services/hardware/bluetooth.nix.
  # systemd-logind stays enabled. switch-to-configuration-ng calls
  # logind.list_users() on every switch.
  disabledModules = [
    "services/hardware/bluetooth.nix" # No Bluetooth radio. hardware.bluetooth.enable is not set true.
    "services/torrent/transmission.nix" # No BitTorrent client. services.transmission.enable is not set true.
    "services/networking/harmonia.nix" # No Nix binary cache. services.harmonia.cache.enable is not set true.
    "services/web-apps/mattermost.nix" # No chat server. services.mattermost.enable is not set true.
    "services/networking/pdns-recursor.nix" # DNS client only. services.pdns-recursor.enable is not set true.
    "services/monitoring/prometheus/xmpp-alerts.nix" # No Alertmanager XMPP hook. services.prometheus.xmpp-alerts.enable is not set true.
    "services/desktop-managers/gnome.nix" # No GNOME desktop. services.desktopManager.gnome.enable is not set true.
    "services/desktop-managers/cosmic.nix" # No COSMIC desktop. services.desktopManager.cosmic.enable is not set true.
    "services/desktop-managers/budgie.nix" # No Budgie desktop. services.desktopManager.budgie.enable is not set true.
    "services/desktop-managers/pantheon.nix" # No Pantheon desktop. services.desktopManager.pantheon.enable is not set true.
    "services/desktop-managers/lomiri.nix" # No Lomiri shell. services.desktopManager.lomiri.enable is not set true.
    "services/x11/desktop-managers/cinnamon.nix" # No Cinnamon desktop. services.xserver.desktopManager.cinnamon.enable is not set true.
    "hardware/xpadneo.nix" # No Xbox controller. hardware.xpadneo.enable is not set true.
    "hardware/facter/bluetooth.nix" # No Facter Bluetooth probe. hardware.facter.detected.bluetooth.enable is not set true.
    "programs/gpaste.nix" # No clipboard manager. programs.gpaste.enable is not set true.
    "programs/wayland/noctalia.nix" # No Wayland shell. programs.noctalia.enable is not set true.
    "services/x11/display-managers/lightdm-greeters/lomiri.nix" # No LightDM. services.xserver.displayManager.lightdm.greeters.lomiri.enable is not set true.
    # nixos-26.05 still imports this path. Disabling only the 26.11 path
    # leaves this file loaded, and it assigns services.gnome.core-os-services
    # after gnome.nix (which declares that option) is dropped.
    "services/x11/desktop-managers/phosh.nix" # No phone shell. services.xserver.desktopManager.phosh.enable is not set true.
    "services/desktop-managers/phosh.nix" # No phone shell. services.desktopManager.phosh.enable is not set true. The module moved out of services/x11 on release-26.11 and assigns services.gnome.core-os-services.
    "services/networking/ncdns.nix" # No Namecoin DNS bridge. services.ncdns.enable is not set true.
    "system/boot/systemd/tpm2.nix" # No TPM2 measured boot. systemd.tpm2.enable is not set true.
    "system/boot/kexec.nix" # No kexec reboot. boot.kexec.enable is not set true, and the default evaluates pkgs.kexec-tools.
  ];

  # ---- Surmount stack ------------------------------------------------------
  surmount = {
    enable = true;
    # Measured guest CPU is x86-64-v3 (no avx512). Source builds only.
    # Flake packages.* and the generic CI host stay untuned.
    mailHostCpu.enable = true;
    primaryDomain = "surmount.systems";
    mailHostname = "mail.surmount.systems";
    servicesHostname = "services.surmount.systems";
    acmeEmail = "admin@surmount.systems";

    # Stalwart 0.16 to 1.x store cutover (modules/stalwart-store-migrate.nix,
    # runbook in docs/MIGRATION.md). Deploy this only after the final
    # stalwart-migrate run --final into /var/lib/stalwart-mail/db-v1 with
    # stalwart-mail stopped; the switch starts the 1.x engine on that store.
    # acceptSkippedObjects: the final report was read (2 x:SpamTrainingSample
    # objects whose blobs are missing in the 0.16 store, 21 unreadable 0.16
    # settings objects). updateRolePermissions is for the first 1.x start
    # only; remove it in the next deploy.
    stalwartStoreMigrate = {
      cutover = true;
      acceptSkippedObjects = true;
      updateRolePermissions = true;
    };

    # Legacy / extra domains (SPF/DKIM/DMARC each).
    additionalDomains = [
      # "old-brand.example"
    ];

    mailAccounts = [
      {
        localPart = "admin";
        displayName = "Admin";
        # passwordSecret = "mail/accounts/admin"; # after sops is wired
      }
      {
        localPart = "postmaster";
        displayName = "Postmaster";
      }
    ];

    managementUi = {
      enable = true;
      # P1 product public edge (web.enable default false): Axum owns :80/:443.
      # Stalwart must not permanently bind public :443 (free via
      # /etc/surmount/stalwart/free-public-443-for-axum-edge.ndjson after first
      # boot). Place PEMs on the HOST only (never in git), then uncomment:
      #   listenMode = "https";
      #   listenAddress = "0.0.0.0";  # or the public address
      #   port = 443;
      #   tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
      #   tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      #   redirectHttpToHttps = true;  # plain HTTP redirect-only (default :80)
      #   # httpRedirectListen = "0.0.0.0:80";  # default; empty skips bind
      # When https + arti enable and backendAddress null, module auto-binds
      # loopback cleartext full API for onion rproxy (default 127.0.0.1:8090
      # when primary is public :443). Optional override:
      #   localCleartextListen = "127.0.0.1:8090";
      # Redirect-only :80 is NOT the cleartext API (no ACME product invent).
      # Until PEMs exist, leave listenMode=http (loopback) and use SSH tunnel.
      # Unit: StartLimitBurst/Interval + ConditionPathExists on PEMs (https);
      # CAP_NET_BIND_SERVICE when :80/:443. ACME HTTP-01 on product :80 parked.
      #
      # ---- B4 / public edge auth (REQUIRED when public HTTPS is live) ----
      # Default authMode = "off" is LOOPBACK / LAB ONLY. With mode off the
      # middleware does not gate routes: anonymous visitors get the full
      # operator console on the services Host. That is NOT public-safe.
      # Public product edge (listenMode=https on non-loopback / :443) MUST
      # use authMode = "nostr" plus host-local secret paths. Do NOT bake
      # secrets, real npubs, or nsec into this public sample. Put B4 knobs
      # in PRIVATE host-local only (gitignored). See docs/OPS.md (B4),
      # docs/SECRETS.md (session-secret + nostr-allowlist), docs/SECURITY.md,
      # docs/EDGE_AND_TLS.md.
      #
      # Private host-local fragment example (placeholders only; never commit):
      #   authMode = "nostr";
      #   # EnvironmentFile body must be: SURMOUNT_SESSION_SECRET=<hex>
      #   sessionSecretPath = "/var/lib/surmount/secrets/ui/session-secret";
      #   nostrAllowlistFile = "/var/lib/surmount/secrets/ui/nostr-allowlist";
      #   publicBaseUrl = "https://services.example.test";
      # Install kinds: session-secret (wrap generate as KEY=value),
      # nostr-allowlist (npub/hex lines only; never nsec).
      #
      # Dual-run escape (transitional nginx owns public :80/:443):
      #   listenMode = "http";  # loopback only -- not public https
      #   redirectHttpToHttps = false;  # required; eval fails if true with web
      #   # and set surmount.web.enable = true below
      # Eval fails if web.enable && https on :443 or non-loopback, or
      # web.enable && redirectHttpToHttps.
    };
    # Product default false (Axum-first). Escape while migrating:
    #   web.enable = true;
    hardening.enable = true;

    # Access control / kernel firewall ban sets (scaffold; Q-ACL policy open).
    # Default off. When ready for host lab enforce + helper:
    # accessControl = {
    #   enable = true;
    #   enforcement = "enforce";  # or "dry-run" first
    #   backend = "nft";
    #   nftHelper = true;         # UDS helper; UI keeps no CAP_NET_ADMIN
    #   # nftBin = "${pkgs.nftables}/bin/nft";  # if not defaulted by module
    #   # whitelist = [ "203.0.113.10/32" ];    # never ban operator nets
    # };
    # Lab cleanup after membership probe (host): helper remove-ban is idempotent
    # when the element is already absent:
    #   surmount-nft-ban-helper remove-ban 203.0.113.50
    # Live traffic drop remains operator residual (ban_drop=UNPROVEN in e2e-host).

    # Deploy secrets: production loud gate once material is on host.
    # Prefer requireDeployMaterial + PEM paths together with listenMode=https.
    # secrets.requireDeployMaterial = true;
    # secrets.requiredHostPaths = [
    #   { path = "/run/surmount-secrets/tls/cert.pem"; kind = "file"; }
    #   { path = "/run/surmount-secrets/tls/key.pem"; kind = "file"; }
    #   { path = "/run/surmount-secrets/arti/onion-service"; kind = "directory"; }
    # ];

    # Arti HS required product surface; enable when host HS state exists (later).
    # Happy path: enable + host HS dir (owned 0750 surmount-arti:surmount-arti) +
    # startDaemon. package null uses pkgs.artiOnionService from surmountOverlay
    # (onion-service-service; passthru capable claim). Do not set
    # packageIsOnionServiceCapable unless pointing package at a non-Surmount
    # binary (footgun if claimed true on stock client arti). Unit active !=
    # onion published (live Tor verify residual).
    # With managementUi listenMode=https, leave backendAddress/backendUnixSocket
    # null so the module auto-points onion rproxy at local cleartext API
    # (see managementUi.localCleartextListen notes above). Explicit plain-HTTP
    # backendAddress or unix: UDS also OK; do not point at the https primary TCP.
    # artiHiddenService.enable = true;
    # artiHiddenService.onionServiceStateDir = "/run/surmount-secrets/arti/onion-service";
    # artiHiddenService.startDaemon = true;
    # # artiHiddenService.backendAddress = "127.0.0.1:8090";  # only if overriding auto
    # # artiHiddenService.backendUnixSocket = "/run/surmount/management-ui.sock";

    # backups.enable = true;
    # backups.repository = "s3:s3.example/surmount-mail";
    # backups.passwordFile = config.sops.secrets."backups/restic_password".path;

    # ---- Domain C Vaultwarden (human vault; S7a offline module shipped) ----
    # Default off. Not deploy-secret activation for other units; not Bitwarden
    # Secrets Manager API. When ready on a real host (S7b / with S6 material):
    #   1. Generate ADMIN_TOKEN offline; store in Secret Service / staging.
    #   2. Install host EnvironmentFile (mode 0600), e.g.
    #        /run/surmount-secrets/vaultwarden/admin.env
    #      with a line ADMIN_TOKEN=... (never commit; use nix run .#secrets-install-host).
    #   3. Uncomment enable + adminTokenEnvFile below. Optional domain for
    #      client base URL; optional managementUi.vaultwardenUrl for console
    #      link (else UI derives http://127.0.0.1:8222 when VW enable is true).
    #   4. Optional Axum path proxy (no nginx, no new subdomain): after public
    #      https edge is real, set managementUi.vaultwardenProxyEnable = true
    #      so /vault/ reverse-proxies to loopback Rocket. DOMAIN / console URL
    #      default to https://{servicesHostname}/vault when unset.
    #   5. Include /var/lib/vaultwarden in restic paths when live.
    #   6. First admin account: VW admin UI after unit is active (signups off).
    # vaultwarden = {
    #   enable = true;
    #   adminTokenEnvFile = "/run/surmount-secrets/vaultwarden/admin.env";
    #   # rocketAddress = "127.0.0.1";  # default loopback
    #   # rocketPort = 8222;
    #   # domain = "https://services.surmount.systems/vault";  # or leave empty when proxy on
    # };
    # managementUi.vaultwardenUrl = "http://127.0.0.1:8222";  # or public URL
    # managementUi.vaultwardenProxyEnable = true;  # /vault/ on Axum edge

    # ssh-ng hard memory cap (SHC 261). Default off. Enable from private
    # host-local only. Scaffold memoryMax 4G is not guest RAM. Lake is not
    # part of this mail-host module. See docs/OPS.md.
    # remoteBuilder.enable = true;
    # remoteBuilder.memoryMax = "4G";
  };

  # ---- Base system ---------------------------------------------------------
  # Generic sample short name only. Operators set the real OS hostname on the
  # machine or via a higher-priority local module (lib.mkDefault). Do not
  # commit first-deploy box names into this public tree.
  # Product FQDNs stay in surmount.* domain options.
  networking.hostName = lib.mkDefault "mail-vps";
  # New installs track the flake host channel (release-26.11).
  # Do not change stateVersion on a live box without reading NixOS release notes.
  system.stateVersion = "26.05";

  # Install-time bootloader placeholder. Replace after real disks are known.
  boot.loader.grub = {
    # Common cloud / VPS default. Adjust for your hoster once hardware is real.
    device = lib.mkDefault "/dev/sda";
    # Keep only a few boot menu entries. Every past generation copies a
    # kernel and initrd onto the boot partition, and that partition filled
    # up and rejected the switch.
    configurationLimit = 3;
  };

  # PID 1 dlopens libkmod.so.2. nixpkgs release-26.11 does not copy
  # that library onto the initrd search path. Copy the kmod lib output
  # and set LD_LIBRARY_PATH for PID 1, systemd-udevd, and
  # systemd-modules-load. release-26.11 removed
  # boot.initrd.systemd.enable, so this file does not set it.
  boot.initrd.systemd =
    let
      kmodLib = "${lib.getLib config.boot.initrd.systemd.package.kmod}/lib";
    in
    {
      storePaths = [ "${kmodLib}/libkmod.so.2" ];
      managerEnvironment.LD_LIBRARY_PATH = kmodLib;
      services.systemd-udevd.environment.LD_LIBRARY_PATH = kmodLib;
      services.systemd-modules-load.environment.LD_LIBRARY_PATH = kmodLib;
    };

  # kernel.nix default availableKernelModules does not name virtio_scsi.
  boot.initrd.availableKernelModules = [ "virtio_scsi" ];

  # Install-time root FS placeholder. Replace with nixos-generate-config /
  # disko output for real disks. Do not invent LUKS layout here (Q-HOST-2).
  fileSystems."/" = lib.mkDefault {
    device = "/dev/disk/by-label/nixos";
    fsType = "ext4";
  };

  time.timeZone = "America/Denver";
  i18n.defaultLocale = "en_US.UTF-8";

  # ---- Networking (provider-specific) --------------------------------------
  # TODO: set the public address your MX/A records will point at.
  # Do not invent provider names, SKUs, or addresses in this tree.
  # networking.interfaces.eth0.ipv4.addresses = [{
  #   address = "203.0.113.10";
  #   prefixLength = 24;
  # }];
  # networking.defaultGateway = "203.0.113.1";
  networking.useDHCP = lib.mkDefault true;

  # ---- Users / SSH ---------------------------------------------------------
  users.users.root.openssh.authorizedKeys.keys = [
    # TODO: "ssh-ed25519 AAAA... you@workstation"
  ];

  users.users.surmount = {
    isNormalUser = true;
    extraGroups = [ "wheel" ];
    openssh.authorizedKeys.keys = [
      # TODO: "ssh-ed25519 AAAA... you@workstation"
    ];
  };

  # Fish 4 is the Rust rewrite. usePython stays off so the mail-host
  # closure does not gain a Python build for man pages.
  programs.fish.enable = true;
  programs.fish.generateCompletions = false;
  programs.fish.package = pkgs.fish.override { usePython = false; };
  users.users.root.shell = config.programs.fish.package;

  # nixpkgs nixos/modules/programs/fish.nix (release-26.11, rev 823a281)
  # lines 244-245 set documentation.man.cache.enable and
  # documentation.man.cache.generateAtRuntime to mkDefault true when fish
  # is enabled. The comment there is "Required for man completions".
  # That starts systemd.services.mandb. man-db.nix line 125 interpolates
  # manualPages, a buildEnv of every system package. The failed toplevel
  # named vala-0.56.19 while evaluating that script. A full trace of the
  # script reaches gtk-doc and gi-docgen, which take python3. Completions
  # are already off. This host does not run the man-page cache. A plain
  # false beats fish's mkDefault. Do not rebind python3.
  documentation.man.cache.enable = false;
  documentation.man.cache.generateAtRuntime = false;

  # ---- Nix -----------------------------------------------------------------
  nix.settings = {
    experimental-features = [
      "nix-command"
      "flakes"
    ];
    # Root only. No @wheel and no extra-trusted-users (nixbuilder is an
    # untrusted builder). mkForce replaces the NixOS default list
    # instead of merging with it. modules/hardening.nix asserts this.
    trusted-users = lib.mkForce [ "root" ];
    # host-local/host-local-nixbuilder.nix still sets
    # extra-trusted-users = [ "nixbuilder" ]. mkForce empties it here
    # so host-local cannot widen daemon trust.
    extra-trusted-users = lib.mkForce [ ];
    # Prefer binary caches; avoid impure substitutes surprises in prod.
    substituters = [
      "https://cache.nixos.org"
    ];
    trusted-public-keys = [
      "cache.nixos.org-1:6NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY="
      "surmount-builder-1:2wSqYlhUy5k5Sd7qixG6sHxkOt6CU3IIL8Ty3ZKC01I="
    ];
  };

  nixpkgs.config.allowUnfree = false;

  # nixos-render-docs is a Python application. The mail host does not
  # install the NixOS HTML manual or the configuration man page that
  # renderer builds. nftables and the firewall stay enabled.
  documentation.nixos.enable = false;

  # The mail host has no font package. Fontconfig 2.17.1 configure
  # probes Python.
  fonts.fontconfig.enable = false;

  # ---- Minimal conveniences ------------------------------------------------
  environment.systemPackages = with pkgs; [
    # This nixpkgs vim is the small editor. It does not take an
    # interpreter-feature argument. vim-full is the package that
    # defaults that feature on, and this host does not install it.
    vim
    curl
    dig
    tcpdump
    # nixos-26.05 git defaults pythonSupport to true, which installs
    # the interpreter. rustSupport pulls cargo, and cargo's build
    # input is that same interpreter. The mail host still has git.
    # Both flags stay off. The manual stays off in the pins overlay.
    (git.override {
      pythonSupport = false;
      rustSupport = false;
    })
    # Rust line counter. Replaces scc (Go). btop is already installed
    # by modules/btop.nix when surmount.enable is true.
    tokei
    fio
    sysstat
  ];

  # Wrapped Ookla CLI on PATH. Periodic JSON timer stays off.
  surmount.speedtest.enable = true;

  # Journal persistence + size cap live in modules/logging.nix
  # (surmount.logging; Storage=persistent, SystemMaxUse scaffold 1G).
  # Do not duplicate extraConfig here.
}
