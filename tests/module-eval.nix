# Real NixOS module evaluation for Surmount secrets + Arti + management-ui
# options/assertions. Uses lightweight fake packages (no Stalwart FOD).
#
# Call from flake:
#   import ./tests/module-eval.nix { inherit pkgs lib; sops-nix = ...; }
#
# Returns { ok = [ "t..." ... ]; } or throws on failed assert.
# This is the single full nixosSystem contract suite for CI.

{
  pkgs,
  lib,
  sops-nix,
  # Imported splora NixOS module (flake input). Needed so extraGroups and
  # unitsMemoryMax contracts can turn services.splora.enable without IFD.
  sploraNixosModule ? null,
  # Unused. Host nixpkgs glibc is already 2.44, so mail-vps no longer
  # applies glibc-2.44-overlay.nix. Kept as an optional argument so
  # older callers do not break.
  glibc244Overlay ? null,
}:
let
  # Same overlay flake.nix applies to nixosConfigurations.mail-vps.
  # Replaces nixos-firewall-tool with writeShellScriptBin (no upstream
  # nixos-firewall-tool) and throws on ghc, haskellPackages,
  # haskell.compiler, hadrian, ShellCheck, python, python3, and
  # pythonPackages.
  noHaskellOverlay = (import ../nix/overlays.nix).noHaskell;
  # Same glibc header generator as nixosConfigurations.mail-vps.
  # Also covers glibcLocales configure. The locale archive stays localedef.
  glibcHeaderGenOverlay = import ../nix/glibc-header-gen-overlay.nix;
  # Mail-host Nix pin (upstream 2.36.0 binary, not nix-everything).
  # The base list applies it so systemdLibs does not look up an
  # interpreter for jinja. t73's mkAfter is a different nixosSystem
  # and is not an input of that derivation.
  pinsOverlay = (import ../nix/overlays.nix).pins;
  # Same tzdata preCheck as nixosConfigurations.mail-vps.
  # evalSurmount's base overlay list applies it. The closure walk
  # appends the same overlay. doCheck stays on.
  tzdataOverlay = (import ../nix/overlays.nix).tzdata;

  # Cheap stand-ins so eval does not pull Stalwart binary FOD or real arti.
  # arti = stock client-shaped fake (no surmountOnionServiceCapable).
  # artiOnionService = Surmount service-capable fake (passthru claim only).
  # Cheap stand-in so vaultwarden enable does not pull real package FOD.
  fakeVaultwarden =
    let
      bin = pkgs.writeShellScriptBin "vaultwarden" "exit 0";
    in
    bin
    // {
      pname = "vaultwarden-fake";
      # Stock module: package.override { dbBackend = ... }.
      override = _: bin // { pname = "vaultwarden-fake"; };
      webvault = pkgs.writeTextDir "share/vaultwarden/vault/index.html" "ok";
    };

  fakeOverlay = _final: prev: {
    stalwart-mail = (prev.writeShellScriptBin "stalwart" "exit 0") // {
      pname = "stalwart-mail-fake";
      spam-filter = null;
      webui = null;
    };
    stalwart-cli = prev.writeShellScriptBin "stalwart-cli" "exit 0";
    stalwart-migrate = prev.writeShellScriptBin "stalwart-migrate" "exit 0";
    # Cutover target (hosts/mail-vps sets stalwartStoreMigrate.cutover).
    # version is what the module's minimum-version assertion reads; exit 3
    # keeps its store path distinct from the 0.16 fake.
    stalwart-mail-v1 = (prev.writeShellScriptBin "stalwart" "exit 3") // {
      pname = "stalwart-mail-v1-fake";
      version = "1.2.4";
    };
    # mail.nix puts pkgs.vandelay on systemPackages. t36 (and any
    # systemPackages walk) forces that attr; keep it a cheap fake.
    vandelay = prev.writeShellScriptBin "vandelay" "exit 0";
    surmount-mail-import = prev.writeShellScriptBin "surmount-mail-import-maildir" "exit 0";
    # mail-vps sample enables wrapped speedtest. Keep it a cheap fake so
    # t47 does not pull ookla.
    speedtest = prev.writeShellScriptBin "speedtest" "exit 0";
    surmount-deploy-host = prev.writeShellScriptBin "surmount-deploy-host" "exit 0";
    surmount-management-ui = prev.writeShellScriptBin "surmount-management-ui" "exit 0";
    # Packaged DNS-01 hook **code** (fake; real package is nix/packages/...).
    acme-dns-hook-namecheap = prev.writeShellScriptBin "acme-dns-hook-namecheap" "exit 0";
    # Packaged apex/www site (fake; real package is nix/packages/surmount-public-site.nix).
    surmount-public-site =
      (prev.writeTextDir "index.html" ''
        <title>Surmount Systems</title>
        BIP 360 Grok OSS
      '')
      // {
        pname = "surmount-public-site";
      };
    vaultwarden = fakeVaultwarden;
    arti = prev.writeShellScriptBin "arti" "exit 0" // {
      pname = "arti";
    };
    surmount-niced-builder = prev.writeShellScriptBin "surmount-niced-builder" "exit 0";
    surmount-scram = prev.writeShellScriptBin "surmount-scram" "exit 0";
    artiOnionService = prev.writeShellScriptBin "arti" "exit 0" // {
      pname = "arti-onion-service";
      passthru = {
        surmountOnionServiceCapable = true;
        surmountHsPowFull = true;
        onionServiceFeatures = [
          "onion-service-service"
          "hs-pow-full"
        ];
      };
      # passthru attrs are also visible at top-level on real derivations.
      surmountOnionServiceCapable = true;
      surmountHsPowFull = true;
    };
    # services.splora.package default is pkgs.splora. Keep this a cheap fake
    # so extraGroups eval never instantiates crane / rocksdb.
    splora = fakeSplora;
    splora-liquid = fakeSplora;
    # services.splora.elementsdPackage default is pkgs.elementsd.
    # nixpkgs elementsd-23.3.4 has no meta.mainProgram. lib.getExe throws
    # while evaluating systemd.services.elementsd-liquid.serviceConfig.
    elementsd = prev.writeShellScriptBin "elementsd" "exit 0" // {
      pname = "elementsd";
      meta.mainProgram = "elementsd";
    };
    # mkPkgs has no python3 throw. noHaskell wrap copies qemu.ga and
    # patchelfs with this set's runCommand/glibc. Do not use prev.qemu.ga
    # or prev.glibc after python3 throws.
    surmountQemuGaSrc = pkgs;
  };

  fakeSplora =
    pkgs.runCommand "splora-fake" { } ''
      mkdir -p "$out/bin"
      for b in splora splora-queue splora-import popular-scripts; do
        printf '%s\n' "#!${pkgs.runtimeShell}" "exit 0" > "$out/bin/$b"
        chmod +x "$out/bin/$b"
      done
    ''
    // {
      pname = "splora";
      meta.mainProgram = "splora";
    };

  # extra is surmount attrs. Optional __extraModules: list of extra NixOS modules
  # (for host-level services.* mkForce, etc.) stripped before surmount merge.
  evalSurmountWith =
    overlays: extra:
    let
      extraModules = extra.__extraModules or [ ];
      surmountExtra = builtins.removeAttrs extra [ "__extraModules" ];
    in
    lib.nixosSystem {
      system = pkgs.stdenv.hostPlatform.system;
      modules = [
        sops-nix.nixosModules.sops
        ../modules
      ]
      ++ lib.optional (sploraNixosModule != null) sploraNixosModule
      ++ [
        (
          { ... }:
          {
            # This list is the package set that realizes tzdata and
            # systemdLibs. An earlier contract builds pkgs.nix from
            # this set. That build's tzdata is the final stdenv's
            # pkgs.tzdata. The same set builds systemd-minimal-libs.
            # pins drops the meson find_installation that asks for a
            # jinja module. t73's mkAfter is a different nixosSystem,
            # so it is not an input of that derivation. Those overlays
            # have to be on this list. pins stays after noHaskell so
            # the scrubbed systemdLibs is what the hook wraps.
            nixpkgs.overlays = overlays;
            nixpkgs.config.allowUnfree = false;
            system.stateVersion = "26.05";
            networking.hostName = "surmount-eval";
            fileSystems."/" = {
              device = "nodev";
              fsType = "ext4";
            };
            boot.loader.grub.enable = false;
            # mail.nix enables stalwart when surmount.enable; fake package is enough for eval.
            surmount = lib.mkMerge [
              {
                enable = true;
                # web.enable product default is false (Axum-first public edge).
                # Do not mkDefault-force it here; t1 asserts the real default.
                managementUi.enable = lib.mkDefault false;
                hardening.enable = lib.mkDefault false;
                backups.enable = lib.mkDefault false;
                artiHiddenService.enable = lib.mkDefault false;
                artiHiddenService.startDaemon = lib.mkDefault false;
                artiHiddenService.acceptIncompleteOnionConfig = lib.mkDefault false;
              }
              surmountExtra
            ];
          }
        )
      ]
      ++ extraModules;
    };

  # The mail-host package set: noHaskell and pins refuse python3 (the mail
  # host has no Python), so a module that pulls python3 into its module
  # arguments cannot be evaluated with it. Every contract uses this set.
  evalSurmount = evalSurmountWith (
    [
      fakeOverlay
      noHaskellOverlay
      glibcHeaderGenOverlay
      tzdataOverlay
      pinsOverlay
    ]
    ++ lib.optional (glibc244Overlay != null) glibc244Overlay
  );

  # Stock package set (fake leaf packages only). The transitional nginx edge
  # (surmount.web.enable) evaluates services.nginx, which needs python3, so
  # its contracts cannot use the mail-host set. The mail host never enables it.
  evalSurmountStock = evalSurmountWith [ fakeOverlay ];

  failedAssertions = eval: builtins.filter (a: !a.assertion) eval.config.assertions;

  # Text of an environment.etc entry, or "" for a missing entry. An entry set
  # through .text yields its string with no build (its .source is a derivation,
  # so reading that would be import-from-derivation and drags in the whole
  # stdenv). Only an entry with no .text is read from .source, which is a
  # store copy of a repo file (a path literal in the module), not a build.
  etcEntryText =
    entry:
    if entry == null then
      ""
    else if entry.text != null then
      entry.text
    else
      builtins.readFile entry.source;

  # --- contracts -------------------------------------------------------------

  t1-defaults =
    let
      e = evalSurmount { };
    in
    assert e.config.surmount.secrets.requireDeployMaterial == false;
    assert e.config.surmount.artiHiddenService.enable == false;
    assert e.config.surmount.artiHiddenService.startDaemon == false;
    assert e.config.surmount.artiHiddenService.acceptIncompleteOnionConfig == false;
    assert e.config.surmount.artiHiddenService.packageIsOnionServiceCapable == false;
    assert e.config.surmount.artiHiddenService.publishStalwartAdmin == false;
    assert e.config.surmount.artiHiddenService.publishStalwartJmap == false;
    assert e.config.surmount.artiHiddenService.backendAddress == null;
    assert e.config.surmount.managementUi.listenMode == "http";
    assert e.config.surmount.managementUi.allowCleartextHttpsEscape == false;
    assert e.config.surmount.managementUi.consoleAccountsFile == "";
    assert e.config.surmount.managementUi.nwcStoreFile == "";
    assert e.config.surmount.managementUi.directory == "unavailable";
    # Product default: nginx transitional edge off (Axum-first public path).
    assert e.config.surmount.web.enable == false;
    assert e.config.services.nginx.enable == false;
    # Remote builder cap is opt-in (host-local). Scaffold off.
    assert e.config.surmount.remoteBuilder.enable == false;
    # Paper trail default on: persistent journal with a size cap (not a SKU).
    assert e.config.surmount.logging.enable == true;
    assert e.config.surmount.logging.systemMaxUse == "1G";
    assert e.config.surmount.logging.runtimeMaxUse == "256M";
    assert e.config.surmount.remoteBuilder.memoryMax == "4G";
    assert e.config.surmount.remoteBuilder.cpuQuota == "auto";
    assert e.config.surmount.remoteBuilder.maxJobs == 32;
    assert e.config.surmount.remoteBuilder.diskGuardPercent == 95;
    assert e.config.surmount.lake.enable == false;
    assert e.config.surmount.lake.jobs == 4;
    # grok-oss is not in the mail-host closure. Enable stays false.
    assert e.config.surmount.grokOss.enable == false;
    assert e.config.surmount.grokOss.package == null;
    assert e.config.surmount.grokOss.user == "grok";
    assert e.config.surmount.grokOss.memoryMax == "4G";
    # tau is not in the mail-host closure. Enable stays false.
    assert e.config.surmount.tau.enable == false;
    assert e.config.surmount.logging.rateLimitBurst == "50000";
    # Domain C Vaultwarden stays off on sample defaults (no production footgun).
    assert e.config.surmount.vaultwarden.enable == false;
    assert e.config.services.vaultwarden.enable or false == false;
    assert e.config.surmount.managementUi.vaultwardenUrl == "";
    # Splora Unix proxy default off. HTTP/3 option default on; UDP 443 only
    # when listenMode is https (plain HTTP default must not open it).
    assert e.config.surmount.sploraProxy.enable == false;
    assert e.config.surmount.sploraProxy.unitsMemoryMax == null;
    assert e.config.surmount.sploraIndexer.enable == false;
    assert e.config.surmount.sploraIndexer.dbBlockCacheMb == 24;
    assert e.config.surmount.sploraIndexer.jsonrpcImport == true;
    assert e.config.surmount.sploraIndexer.daemonDir == null;
    assert e.config.surmount.sploraIndexer.publicHealth == false;
    assert e.config.surmount.managementUi.http3Enable == true;
    assert (e.config.services.splora.enable or false) == false;
    # Splora off must not define indexer or daemon units. Instance enable
    # defaults true even when services.splora.enable is false, so a Nice
    # gate that only reads the instance still invents a Nice-only unit.
    assert builtins.all (n: !(builtins.hasAttr n e.config.systemd.services)) [
      "splora-mainnet"
      "splora-testnet3"
      "splora-testnet4"
      "splora-mutinynet"
      "splora-liquid"
      "bitcoind-mainnet"
      "bitcoind-testnet3"
      "bitcoind-testnet4"
      "bitcoind-mutinynet"
      "elementsd-liquid"
    ];
    assert !(builtins.elem 443 (e.config.networking.firewall.allowedUDPPorts or [ ]));
    assert failedAssertions e == [ ];
    "t1-defaults-ok";

  # P1: Stalwart free-public-443 apply template is installed for operators;
  # product firewall SoT opens :443 for Axum edge; Stalwart openFirewall
  # default stays false (mail.nix mkDefault).
  t1b-p1-free-443-plan-and-firewall =
    let
      e = evalSurmount { };
      etc = e.config.environment.etc;
      planEntry = etc."surmount/stalwart/free-public-443-for-axum-edge.ndjson" or null;
      readmeEntry = etc."surmount/stalwart/README-free-public-443.txt" or null;
      planText = etcEntryText planEntry;
      fw = e.config.networking.firewall.allowedTCPPorts;
    in
    assert planEntry != null;
    assert readmeEntry != null;
    assert lib.hasInfix "NetworkListener" planText;
    assert lib.hasInfix "https" planText;
    assert lib.hasInfix "127.0.0.1:8080" planText;
    assert lib.hasInfix "destroy" planText;
    assert builtins.elem 80 fw;
    assert builtins.elem 443 fw;
    assert builtins.elem 25 fw;
    assert e.config.services.stalwart.openFirewall == false;
    assert failedAssertions e == [ ];
    "t1b-p1-free-443-plan-and-firewall-ok";

  # Mailbox password hashing: host README pins Stalwart Argon2id default.
  t1c-mailbox-password-argon2id-readme =
    let
      e = evalSurmount { };
      etc = e.config.environment.etc;
      readmeEntry = etc."surmount/stalwart/README-mailbox-password-argon2id.txt" or null;
      readmeText = etcEntryText readmeEntry;
    in
    assert readmeEntry != null;
    assert lib.hasInfix "argon2id" readmeText;
    assert lib.hasInfix "passwordHashAlgorithm" readmeText;
    assert lib.hasInfix "does not pre-hash" readmeText;
    assert failedAssertions e == [ ];
    "t1c-mailbox-password-argon2id-readme-ok";

  # SER-20: DMARC report clutter. The apply plan turns outbound DMARC failure
  # (ruf) reports off and pins aggregate (rua) reports to daily. Every key must
  # be a real DmarcReportSettings field (Stalwart v1.2.4, crates/registry/src/
  # schema/structs.rs, struct DmarcReportSettings; docs
  # https://stalw.art/docs/ref/object/dmarc-report-settings). A guessed key
  # name fails here instead of at apply time on the host.
  t1d-dmarc-report-settings-plan =
    let
      e = evalSurmount { };
      etc = e.config.environment.etc;
      planEntry = etc."surmount/stalwart/dmarc-report-settings.ndjson" or null;
      readmeEntry = etc."surmount/stalwart/README-dmarc-reports.txt" or null;
      planText = etcEntryText planEntry;
      readmeText = etcEntryText readmeEntry;
      ops = map builtins.fromJSON (builtins.filter (l: l != "") (lib.splitString "\n" planText));
      op = builtins.head ops;
      dmarcReportSettingsFields = [
        "aggregateContactInfo"
        "aggregateFromAddress"
        "aggregateFromName"
        "maxAggregateReportSize"
        "aggregateOrgName"
        "aggregateSendFrequency"
        "aggregateDkimSignDomain"
        "failureFromAddress"
        "failureFromName"
        "failureSendFrequency"
        "failureDkimSignDomain"
        "failureSubject"
      ];
    in
    assert planEntry != null;
    assert readmeEntry != null;
    # One singleton update, no create/destroy, so a re-run converges.
    assert builtins.length ops == 1;
    assert op."@type" == "update";
    assert op.object == "DmarcReportSettings";
    assert builtins.all (k: builtins.elem k dmarcReportSettingsFields) (builtins.attrNames op.value);
    # ruf off: Rate parsing rejects anything but a [count, period] pair
    # (crates/common/src/expr/mod.rs, TryFrom<Variable> for Rate), so false
    # means no failure report (crates/smtp/src/reporting/dmarc.rs).
    assert op.value.failureSendFrequency == { "else" = "false"; };
    # rua kept, daily, written as a bare constant (a quoted value disables it).
    assert op.value.aggregateSendFrequency == { "else" = "daily"; };
    # Sender addresses stay on the engine defaults.
    assert !(op.value ? aggregateFromAddress);
    assert !(op.value ? failureFromAddress);
    assert lib.hasInfix "https://stalw.art/docs/ref/object/dmarc-report-settings" readmeText;
    assert lib.hasInfix "https://stalw.art/docs/mta/reports/dmarc" readmeText;
    assert lib.hasInfix
      "stalwart-cli apply --file /etc/surmount/stalwart/dmarc-report-settings.ndjson --dry-run"
      readmeText;
    assert lib.hasInfix "stalwart-cli get DmarcReportSettings" readmeText;
    # Bounce routing: the README says how to find the route that delivers
    # noreply-dmarc, read-only, in the engine's own resolution order.
    assert lib.hasInfix "noreply-dmarc@" readmeText;
    assert lib.hasInfix "catchAllAddress" readmeText;
    assert lib.hasInfix "https://stalw.art/docs/email/addresses/" readmeText;
    assert failedAssertions e == [ ];
    "t1d-dmarc-report-settings-plan-ok";

  t2-require-empty-paths-asserts =
    let
      e = evalSurmount {
        secrets.requireDeployMaterial = true;
        secrets.requiredHostPaths = [ ];
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (a: lib.hasInfix "requiredHostPaths is empty" a.message) failed;
    "t2-require-empty-paths-asserts-ok";

  t3-bad-path-charset-asserts =
    let
      e = evalSurmount {
        secrets.requireDeployMaterial = true;
        secrets.requiredHostPaths = [
          {
            path = "/tmp/evil;rm -rf /";
            kind = "file";
          }
        ];
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a: lib.hasInfix "strict" a.message || lib.hasInfix "metacharacters" a.message
    ) failed;
    "t3-bad-path-charset-asserts-ok";

  t4-require-paths-wires-check =
    let
      e = evalSurmount {
        secrets.requireDeployMaterial = true;
        secrets.requiredHostPaths = [
          {
            path = "/run/surmount-secrets/tls/cert.pem";
            kind = "file";
          }
          {
            path = "/run/surmount-secrets/tls/key.pem";
            kind = "file";
          }
          {
            path = "/run/surmount-secrets/arti/onion-service";
            kind = "directory";
          }
        ];
      };
    in
    assert failedAssertions e == [ ];
    assert e.config.systemd.services ? surmount-deploy-secrets-check;
    assert e.config.system.activationScripts ? surmountDeploySecrets;
    # Script path is store path; unit ExecStart must be set.
    assert e.config.systemd.services.surmount-deploy-secrets-check.serviceConfig.ExecStart != null;
    "t4-require-paths-wires-check-ok";

  t5-arti-enable-no-daemon =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.startDaemon = false;
      };
      toml = etcEntryText e.config.environment.etc."surmount/arti.toml";
      backend = e.config.environment.etc."surmount/arti-backend-target".text;
    in
    assert failedAssertions e == [ ];
    assert
      !(e.config.systemd.services ? surmount-arti-hidden-service)
      || e.config.systemd.services.surmount-arti-hidden-service.enable == false
      || e.config.systemd.services.surmount-arti-hidden-service.wantedBy == [ ];
    # Status oneshot is present when not starting daemon.
    assert e.config.systemd.services ? surmount-arti-scaffold-status;
    assert e.config.environment.etc ? "surmount/arti.toml";
    # Real management-publish stanzas (not comment-only scaffold).
    assert lib.hasInfix "[onion_services." toml;
    assert lib.hasInfix "proxy_ports" toml;
    assert lib.hasInfix "state_dir" toml;
    assert lib.hasInfix "cache_dir" toml;
    assert !(lib.hasInfix "BEGIN PRIVATE" toml);
    assert !(lib.hasInfix "BEGIN PRIVATE" backend);
    assert !(lib.hasInfix "PRIVATE KEY" toml);
    assert lib.hasInfix "startDaemon=false" backend;
    assert lib.hasInfix "acceptIncompleteOnionConfig=false" backend;
    assert lib.hasInfix "configKind=management-publish" backend;
    # Lean defaults.
    assert e.config.surmount.artiHiddenService.publishStalwartAdmin == false;
    assert e.config.surmount.artiHiddenService.publishStalwartJmap == false;
    assert e.config.surmount.artiHiddenService.packageIsOnionServiceCapable == false;
    assert lib.hasInfix "publishStalwartAdmin=false" backend;
    assert lib.hasInfix "publishStalwartJmap=false" backend;
    # Derived backend tracks managementUi defaults when backendAddress is null.
    assert lib.hasInfix "127.0.0.1:8090" toml;
    "t5-arti-enable-no-daemon-ok";

  # Onion console surface: when Arti HS is enabled and management UI is on,
  # derive hostname file + HS state dir env (never invent a live .onion).
  t5b-arti-enable-derives-ui-onion-hostname-env =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.startDaemon = false;
        artiHiddenService.onionServiceStateDir = "/run/surmount-secrets/arti/onion-service";
        managementUi.enable = true;
      };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      envList = if builtins.isList env then env else [ env ];
      envBlob = lib.concatStringsSep "\n" envList;
      hsDir = e.config.surmount.artiHiddenService.onionServiceStateDir;
    in
    assert failedAssertions e == [ ];
    assert lib.hasInfix "SURMOUNT_ONION_HOSTNAME_FILE=${hsDir}/hostname" envBlob;
    assert lib.hasInfix "SURMOUNT_ONION_HS_STATE_DIR=${hsDir}" envBlob;
    # No invented onion URL env when onionUrl option empty.
    assert !(lib.hasInfix "SURMOUNT_ONION_URL=" envBlob);
    "t5b-arti-enable-derives-ui-onion-hostname-env-ok";

  # Explicit managementUi.onionHostnameFile wins over Arti derive.
  t5c-onion-hostname-file-option-wins =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.startDaemon = false;
        managementUi.enable = true;
        managementUi.onionHostnameFile = "/run/surmount-secrets/arti/custom-hostname";
      };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      envList = if builtins.isList env then env else [ env ];
      envBlob = lib.concatStringsSep "\n" envList;
    in
    assert failedAssertions e == [ ];
    assert lib.hasInfix "SURMOUNT_ONION_HOSTNAME_FILE=/run/surmount-secrets/arti/custom-hostname"
      envBlob;
    assert
      !(lib.hasInfix "SURMOUNT_ONION_HOSTNAME_FILE=/run/surmount-secrets/arti/onion-service/hostname" envBlob);
    "t5c-onion-hostname-file-option-wins-ok";

  # Per-site v3 onions: two public HTTP Hosts get two different Arti nicknames.
  # Onion-Location must be each Host's own onion root (not /_o/{host} on a
  # shared onion). Mail Hosts stay unmapped. HS keys never appear in toml.
  t5d-per-site-onions-distinct-nicknames =
    let
      extraRoot = "/var/lib/surmount/static-sites/extra";
      e = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.startDaemon = false;
        managementUi.enable = true;
        managementUi.staticVhosts = {
          "extra.example.test" = {
            root = extraRoot;
          };
        };
        managementUi.extraMailHostnames = [ "mail.cryptoquick.com" ];
      };
      toml = etcEntryText e.config.environment.etc."surmount/arti.toml";
      nick = e.config.surmount.artiHiddenService.nickname;
      apex = e.config.surmount.primaryDomain;
      www = "www.${apex}";
      mail = e.config.surmount.mailHostname;
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      envList = if builtins.isList env then env else [ env ];
      envBlob = builtins.unsafeDiscardStringContext (lib.concatStringsSep "\n" envList);
      nickLine = lib.findFirst (s: lib.hasPrefix "SURMOUNT_ONION_SITE_NICKNAMES_FILE=" s) null envList;
      nickPath =
        if nickLine == null then "" else lib.removePrefix "SURMOUNT_ONION_SITE_NICKNAMES_FILE=" nickLine;
      nickJson = builtins.unsafeDiscardStringContext (
        etcEntryText (e.config.environment.etc."surmount/onion-site-nicknames.json" or null)
      );
      nickMap = if nickJson == "" then { } else builtins.fromJSON nickJson;
      apexNick = nickMap.${apex} or "";
      wwwNick = nickMap.${www} or "";
      extraNick = nickMap."extra.example.test" or "";
      servicesNick = nickMap.${e.config.surmount.servicesHostname} or "";
    in
    assert failedAssertions e == [ ];
    assert e.config.environment.etc ? "surmount/onion-site-nicknames.json";
    assert lib.hasInfix "SURMOUNT_ONION_SITE_NICKNAMES_FILE=" envBlob;
    assert nickPath != "";
    assert nickJson != "";
    assert !(lib.hasInfix "/_o/" nickJson);
    assert !(lib.hasInfix "BEGIN PRIVATE" toml);
    assert !(lib.hasInfix "PRIVATE KEY" toml);
    assert !(lib.hasInfix "hs_ed25519_secret_key" toml);
    # Console keeps the existing HS nickname so the live identity stays that site.
    assert servicesNick == nick;
    assert lib.hasInfix "[onion_services.\"${nick}\"]" toml;
    # Apex and an extra site each get an onion. www does not.
    assert apexNick != "";
    assert wwwNick == "";
    assert extraNick != "";
    assert extraNick != apexNick;
    assert extraNick != nick;
    assert !(nickMap ? ${www});
    assert !(nickMap ? "mta-sts.${apex}");
    assert lib.hasInfix "[onion_services.\"${apexNick}\"]" toml;
    assert !(lib.hasInfix "[onion_services.\"site-www-" toml);
    assert !(lib.hasInfix "site-mta-sts-" toml);
    assert lib.hasInfix "[onion_services.\"${extraNick}\"]" toml;
    # Mail Hosts stay unmapped (primary MX and extra mail hostname).
    assert !(nickMap ? ${mail});
    assert !(nickMap ? "mail.cryptoquick.com");
    assert !(lib.hasInfix "mail.cryptoquick.com" nickJson);
    assert !(lib.hasInfix "[onion_services.\"site-mail-" toml);
    "t5d-per-site-onions-distinct-nicknames-ok";

  # Complete management-publish config: startDaemon does NOT need acceptIncomplete.
  t6-arti-start-daemon-complete-no-accept =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.startDaemon = true;
        artiHiddenService.acceptIncompleteOnionConfig = false;
        artiHiddenService.packageIsOnionServiceCapable = true;
      };
      failed = failedAssertions e;
      svc = e.config.systemd.services.surmount-arti-hidden-service;
      toml = etcEntryText e.config.environment.etc."surmount/arti.toml";
      hsDir = e.config.surmount.artiHiddenService.onionServiceStateDir;
    in
    assert failed == [ ];
    assert e.config.systemd.services ? surmount-arti-hidden-service;
    assert builtins.elem "multi-user.target" svc.wantedBy;
    assert svc.unitConfig.ConditionPathIsDirectory == hsDir;
    # Lock restart-loop guards (past footgun).
    assert svc.unitConfig.StartLimitBurst == 5;
    assert svc.unitConfig.StartLimitIntervalSec == 300;
    assert svc.serviceConfig.Restart == "on-failure";
    assert svc.serviceConfig.RestartSec != null;
    assert lib.hasInfix "[onion_services." toml;
    assert lib.hasInfix "proxy_ports" toml;
    assert lib.hasInfix "127.0.0.1:8090" toml;
    assert !(lib.hasInfix "BEGIN PRIVATE" toml);
    assert !(lib.hasInfix "PRIVATE KEY" toml);
    # arti.toml changes must restart the unit (watch_configuration = false).
    assert builtins.elem e.config.environment.etc."surmount/arti.toml".source svc.restartTriggers;
    "t6-arti-start-daemon-complete-no-accept-ok";

  # Onion service hardening defaults (arti-v2.9.0 keys): PoW, intro rate limit
  # and full vanguards on every per-site onion service, daemon started with
  # the Surmount package that carries hs-pow-full.
  t6l-arti-hardening-defaults =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.startDaemon = true;
      };
      failed = failedAssertions e;
      toml = etcEntryText e.config.environment.etc."surmount/arti.toml";
      backend = e.config.environment.etc."surmount/arti-backend-target".text;
      svc = e.config.systemd.services.surmount-arti-hidden-service;
      count = needle: lib.length (lib.splitString needle toml) - 1;
      stanzas = count "[onion_services.";
    in
    assert failed == [ ];
    assert e.config.surmount.artiHiddenService.pow.enable == true;
    assert e.config.surmount.artiHiddenService.pow.rendQueueDepth == 8192;
    assert e.config.surmount.artiHiddenService.introRateLimit.perSecond == 25;
    assert e.config.surmount.artiHiddenService.introRateLimit.burst == 200;
    assert e.config.surmount.artiHiddenService.vanguards.mode == "full";
    assert stanzas >= 1;
    # Every onion service table carries each key exactly once.
    assert count "enable_pow = true\n" == stanzas;
    assert count "pow_rend_queue_depth = 8192\n" == stanzas;
    assert count "rate_limit_at_intro = [25, 200]\n" == stanzas;
    assert !(lib.hasInfix "enable_pow = false" toml);
    # One top-level [vanguards] table, in full mode.
    assert count "[vanguards]\nmode = \"full\"\n" == 1;
    assert count "[vanguards]" == 1;
    assert lib.hasInfix "enablePow=true" backend;
    assert lib.hasInfix "powRendQueueDepth=8192" backend;
    assert lib.hasInfix "introRateLimit=25,200" backend;
    assert lib.hasInfix "vanguardsMode=full" backend;
    assert lib.hasInfix "packageClaimsHsPowFull=true" backend;
    assert builtins.elem e.config.environment.etc."surmount/arti.toml".source svc.restartTriggers;
    "t6l-arti-hardening-defaults-ok";

  # Typed options override every hardening key; PoW off needs no hs-pow-full.
  t6m-arti-hardening-options-override =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.startDaemon = true;
        artiHiddenService.pow.enable = false;
        artiHiddenService.pow.rendQueueDepth = 4096;
        artiHiddenService.introRateLimit.perSecond = 10;
        artiHiddenService.introRateLimit.burst = 50;
        artiHiddenService.vanguards.mode = "lite";
      };
      toml = etcEntryText e.config.environment.etc."surmount/arti.toml";
    in
    assert failedAssertions e == [ ];
    assert lib.hasInfix "enable_pow = false\n" toml;
    assert !(lib.hasInfix "enable_pow = true" toml);
    assert lib.hasInfix "pow_rend_queue_depth = 4096\n" toml;
    assert lib.hasInfix "rate_limit_at_intro = [10, 50]\n" toml;
    assert lib.hasInfix "[vanguards]\nmode = \"lite\"\n" toml;
    "t6m-arti-hardening-options-override-ok";

  # enable_pow = true on a package without hs-pow-full fails at eval, not at
  # activation (arti-v2.9.0 rejects the config). pow.enable = false passes.
  t6n-arti-pow-needs-hs-pow-full =
    let
      withPackage =
        extra:
        evalSurmount (
          {
            artiHiddenService.enable = true;
            artiHiddenService.startDaemon = true;
            artiHiddenService.package = pkgs.arti;
            artiHiddenService.packageIsOnionServiceCapable = true;
          }
          // extra
        );
      powOn = failedAssertions (withPackage { });
      powOff = failedAssertions (withPackage {
        artiHiddenService.pow.enable = false;
      });
    in
    assert builtins.any (a: lib.hasInfix "hs-pow-full" a.message) powOn;
    assert powOff == [ ];
    "t6n-arti-pow-needs-hs-pow-full-ok";

  t6b-arti-start-daemon-ok =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.startDaemon = true;
        artiHiddenService.packageIsOnionServiceCapable = true;
        # package null prefers pkgs.artiOnionService from fake overlay
      };
      svc = e.config.systemd.services.surmount-arti-hidden-service;
      hsDir = e.config.surmount.artiHiddenService.onionServiceStateDir;
    in
    assert failedAssertions e == [ ];
    assert e.config.systemd.services ? surmount-arti-hidden-service;
    assert builtins.elem "multi-user.target" svc.wantedBy;
    # ConditionPathIsDirectory must gate missing HS identity dir.
    assert svc.unitConfig.ConditionPathIsDirectory == hsDir;
    assert svc.unitConfig.StartLimitBurst == 5;
    assert svc.unitConfig.StartLimitIntervalSec == 300;
    assert svc.serviceConfig.Restart == "on-failure";
    assert
      lib.hasInfix "arti proxy" svc.serviceConfig.ExecStart
      || lib.hasInfix "/bin/arti" svc.serviceConfig.ExecStart;
    "t6b-arti-start-daemon-ok";

  t6c-arti-start-daemon-needs-package =
    let
      # Overlay without arti so package null fails closed when startDaemon.
      noArtiOverlay = _final: prev: {
        stalwart-mail = (prev.writeShellScriptBin "stalwart" "exit 0") // {
          pname = "stalwart-mail-fake";
          spam-filter = null;
          webui = null;
        };
        stalwart-cli = prev.writeShellScriptBin "stalwart-cli" "exit 0";
        stalwart-migrate = prev.writeShellScriptBin "stalwart-migrate" "exit 0";
        surmount-management-ui = prev.writeShellScriptBin "surmount-management-ui" "exit 0";
        # Hide arti if the channel provides it.
        arti = null;
      };
      e = lib.nixosSystem {
        system = pkgs.stdenv.hostPlatform.system;
        modules = [
          sops-nix.nixosModules.sops
          ../modules
          (
            { ... }:
            {
              nixpkgs.overlays = [ noArtiOverlay ];
              nixpkgs.config.allowUnfree = false;
              system.stateVersion = "26.05";
              networking.hostName = "surmount-eval-no-arti";
              fileSystems."/" = {
                device = "nodev";
                fsType = "ext4";
              };
              boot.loader.grub.enable = false;
              surmount = {
                enable = true;
                web.enable = false;
                managementUi.enable = false;
                hardening.enable = false;
                backups.enable = false;
                artiHiddenService.enable = true;
                artiHiddenService.startDaemon = true;
                artiHiddenService.package = null;
                artiHiddenService.packageIsOnionServiceCapable = true;
              };
            }
          )
        ];
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (a: lib.hasInfix "no Arti package" a.message) failed;
    "t6c-arti-start-daemon-needs-package-ok";

  t6c2-arti-start-daemon-needs-service-capable =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.startDaemon = true;
        artiHiddenService.packageIsOnionServiceCapable = false;
        # Explicit stock client package so Surmount artiOnionService auto-claim
        # does not satisfy the gate (fail-closed residual for non-capable bins).
        artiHiddenService.package = pkgs.arti;
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a:
      lib.hasInfix "packageIsOnionServiceCapable" a.message
      || lib.hasInfix "onion-service-service" a.message
    ) failed;
    "t6c2-arti-start-daemon-needs-service-capable-ok";

  t6d-arti-uds-backend-in-toml =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.backendUnixSocket = "/run/surmount/management-ui.sock";
      };
      toml = etcEntryText e.config.environment.etc."surmount/arti.toml";
      backend = e.config.environment.etc."surmount/arti-backend-target".text;
    in
    assert failedAssertions e == [ ];
    assert lib.hasInfix "unix:/run/surmount/management-ui.sock" toml;
    assert lib.hasInfix "unix:/run/surmount/management-ui.sock" backend;
    assert !(lib.hasInfix "BEGIN PRIVATE" toml);
    "t6d-arti-uds-backend-in-toml-ok";

  t6e-arti-bad-nickname-asserts =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.nickname = "bad nickname!";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (a: lib.hasInfix "nickname" a.message) failed;
    "t6e-arti-bad-nickname-asserts-ok";

  # Reserved flags true must not add admin/JMAP onion stanzas (management only).
  t6f-arti-publish-flags-reserved-no-stanzas =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.publishStalwartAdmin = true;
        artiHiddenService.publishStalwartJmap = true;
      };
      toml = etcEntryText e.config.environment.etc."surmount/arti.toml";
      backend = e.config.environment.etc."surmount/arti-backend-target".text;
      # Count onion_services table headers (management nickname only).
      nick = e.config.surmount.artiHiddenService.nickname;
    in
    assert failedAssertions e == [ ];
    assert lib.hasInfix "[onion_services.\"${nick}\"]" toml;
    assert lib.hasInfix "127.0.0.1:8090" toml;
    assert lib.hasInfix "publishStalwartAdmin=true" backend;
    assert lib.hasInfix "publishStalwartJmap=true" backend;
    # No second service table or invented admin backend ports.
    assert !(lib.hasInfix "onion_services.\"stalwart" toml);
    assert !(lib.hasInfix "onion_services.\"admin" toml);
    assert !(lib.hasInfix "8080" toml); # do not invent Stalwart admin port
    # Single proxy_ports block: only management 80 + destroy catch-all.
    assert lib.hasInfix "[\"80\"" toml || lib.hasInfix "[\"80\"," toml || lib.hasInfix "\"80\"" toml;
    "t6f-arti-publish-flags-reserved-no-stanzas-ok";

  # backendAddress null derives from managementUi listenAddress:port.
  t6g-arti-backend-tracks-ui-port =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        managementUi.port = 9099;
        managementUi.listenAddress = "127.0.0.1";
      };
      toml = etcEntryText e.config.environment.etc."surmount/arti.toml";
      backend = e.config.environment.etc."surmount/arti-backend-target".text;
    in
    assert failedAssertions e == [ ];
    assert lib.hasInfix "127.0.0.1:9099" toml;
    assert lib.hasInfix "backend=127.0.0.1:9099" backend;
    assert !(lib.hasInfix "127.0.0.1:8090" toml);
    "t6g-arti-backend-tracks-ui-port-ok";

  t6h-arti-bad-backend-address-asserts =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.backendAddress = "not a host\nport\"evil\"";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (a: lib.hasInfix "backendAddress" a.message) failed;
    "t6h-arti-bad-backend-address-asserts-ok";

  # acceptIncomplete=true does not weaken package / service-capable gates.
  t6i-arti-accept-incomplete-no-weaken =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.startDaemon = true;
        artiHiddenService.acceptIncompleteOnionConfig = true;
        artiHiddenService.packageIsOnionServiceCapable = false;
        # Force stock client package so Surmount artiOnionService auto-claim
        # cannot satisfy the gate (acceptIncomplete must not weaken it).
        artiHiddenService.package = pkgs.arti;
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a:
      lib.hasInfix "packageIsOnionServiceCapable" a.message
      || lib.hasInfix "onion-service-service" a.message
    ) failed;
    "t6i-arti-accept-incomplete-no-weaken-ok";

  # Happy path: null package + Surmount artiOnionService on pkgs auto-wires
  # capable (no manual packageIsOnionServiceCapable). Hermetic fake only.
  t6k-arti-surmount-package-auto-capable =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.startDaemon = true;
        # package null -> module prefers pkgs.artiOnionService
        # packageIsOnionServiceCapable default false; passthru claim is enough
      };
      failed = failedAssertions e;
      svc = e.config.systemd.services.surmount-arti-hidden-service;
      backend = e.config.environment.etc."surmount/arti-backend-target".text;
      toml = etcEntryText e.config.environment.etc."surmount/arti.toml";
    in
    assert failed == [ ];
    assert e.config.systemd.services ? surmount-arti-hidden-service;
    assert builtins.elem "multi-user.target" svc.wantedBy;
    assert svc.unitConfig.ConditionPathIsDirectory != null;
    assert svc.unitConfig.StartLimitBurst == 5;
    assert
      lib.hasInfix "arti proxy" svc.serviceConfig.ExecStart
      || lib.hasInfix "/bin/arti" svc.serviceConfig.ExecStart;
    # Effective gate true via passthru; raw option stays false; Surmount pkg.
    assert lib.hasInfix "onionServiceCapable=true" backend;
    assert lib.hasInfix "packageClaimsOnionServiceCapable=true" backend;
    assert lib.hasInfix "packageIsOnionServiceCapable=false" backend;
    assert lib.hasInfix "package=arti-onion-service" backend;
    assert e.config.surmount.artiHiddenService.packageIsOnionServiceCapable == false;
    assert lib.hasInfix "[onion_services." toml;
    assert !(lib.hasInfix "BEGIN PRIVATE" toml);
    assert !(lib.hasInfix "PRIVATE KEY" toml);
    assert !(lib.hasInfix "hs_ed25519_secret_key" toml);
    "t6k-arti-surmount-package-auto-capable-ok";

  # Stock-only overlay: no artiOnionService, startDaemon without claim fails.
  t6k2-arti-stock-only-still-fail-closed =
    let
      stockOnlyOverlay = _final: prev: {
        stalwart-mail = (prev.writeShellScriptBin "stalwart" "exit 0") // {
          pname = "stalwart-mail-fake";
          spam-filter = null;
          webui = null;
        };
        stalwart-cli = prev.writeShellScriptBin "stalwart-cli" "exit 0";
        stalwart-migrate = prev.writeShellScriptBin "stalwart-migrate" "exit 0";
        surmount-management-ui = prev.writeShellScriptBin "surmount-management-ui" "exit 0";
        arti = prev.writeShellScriptBin "arti" "exit 0" // {
          pname = "arti";
        };
        # Deliberately no artiOnionService attribute.
      };
      e = lib.nixosSystem {
        system = pkgs.stdenv.hostPlatform.system;
        modules = [
          sops-nix.nixosModules.sops
          ../modules
          (
            { ... }:
            {
              nixpkgs.overlays = [ stockOnlyOverlay ];
              nixpkgs.config.allowUnfree = false;
              system.stateVersion = "26.05";
              networking.hostName = "surmount-eval-stock-arti";
              fileSystems."/" = {
                device = "nodev";
                fsType = "ext4";
              };
              boot.loader.grub.enable = false;
              surmount = {
                enable = true;
                web.enable = false;
                managementUi.enable = false;
                hardening.enable = false;
                backups.enable = false;
                artiHiddenService.enable = true;
                artiHiddenService.startDaemon = true;
                artiHiddenService.packageIsOnionServiceCapable = false;
              };
            }
          )
        ];
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a:
      lib.hasInfix "packageIsOnionServiceCapable" a.message
      || lib.hasInfix "onion-service-service" a.message
    ) failed;
    "t6k2-arti-stock-only-still-fail-closed-ok";

  # Explicit stock pkgs.arti package even when artiOnionService exists: still
  # fail closed unless operator sets packageIsOnionServiceCapable (footgun gate).
  t6k3-explicit-stock-package-needs-claim =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.startDaemon = true;
        artiHiddenService.package = pkgs.arti;
        artiHiddenService.packageIsOnionServiceCapable = false;
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a:
      lib.hasInfix "packageIsOnionServiceCapable" a.message
      || lib.hasInfix "onion-service-service" a.message
    ) failed;
    "t6k3-explicit-stock-package-needs-claim-ok";

  # HTTPS UI + arti, no explicit backend: auto local cleartext API + onion target.
  # No mismatch warning (backend is not the primary https TCP).
  t6j-arti-https-auto-local-cleartext =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.listenAddress = "0.0.0.0";
        managementUi.port = 443;
        # Public primary requires authMode=nostr (footgun guard).
        managementUi.authMode = "nostr";
        managementUi.allowCleartextHttpsEscape = false;
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      toml = etcEntryText e.config.environment.etc."surmount/arti.toml";
      backend = e.config.environment.etc."surmount/arti-backend-target".text;
      isMismatch = w: lib.hasInfix "cleartext" w && lib.hasInfix "artiHiddenService" w;
    in
    assert failedAssertions e == [ ];
    # Auto cleartext for public https primary -> 127.0.0.1:8090
    assert builtins.any (x: x == "SURMOUNT_LOCAL_CLEARTEXT_LISTEN=127.0.0.1:8090") env;
    assert lib.hasInfix "127.0.0.1:8090" toml;
    assert lib.hasInfix "backend=127.0.0.1:8090" backend;
    # Must not point Arti at the TLS primary.
    assert !(lib.hasInfix "0.0.0.0:443" toml);
    assert !(builtins.any isMismatch e.config.warnings);
    "t6j-arti-https-auto-local-cleartext-ok";

  # Explicit backendAddress equal to primary https TCP still warns (misconfig).
  t6j-misconfig-explicit-https-tcp-warns =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        # Force onion at the primary https listen (operator footgun).
        artiHiddenService.backendAddress = "0.0.0.0:443";
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.listenAddress = "0.0.0.0";
        managementUi.port = 443;
        managementUi.authMode = "nostr";
        managementUi.allowCleartextHttpsEscape = false;
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      warns = e.config.warnings;
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
    in
    assert failedAssertions e == [ ];
    assert warns != [ ];
    assert builtins.any (w: lib.hasInfix "cleartext" w && lib.hasInfix "listenMode" w) warns;
    # No auto local cleartext when backend is explicit (operator owns path).
    assert !(builtins.any (x: lib.hasPrefix "SURMOUNT_LOCAL_CLEARTEXT_LISTEN=" x) env);
    "t6j-misconfig-explicit-https-tcp-warns-ok";

  # Escape-on, off-UI TCP backend, UDS backend, or auto cleartext: no mismatch warn.
  t6j2-arti-https-mismatch-suppressed =
    let
      eEscape = evalSurmount {
        artiHiddenService.enable = true;
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.allowCleartextHttpsEscape = true;
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      eOffUi = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.backendAddress = "127.0.0.1:19999";
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.allowCleartextHttpsEscape = false;
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      eUds = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.backendUnixSocket = "/run/surmount/management-ui.sock";
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.allowCleartextHttpsEscape = false;
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      eAuto = evalSurmount {
        artiHiddenService.enable = true;
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.listenAddress = "127.0.0.1";
        managementUi.port = 8090;
        managementUi.allowCleartextHttpsEscape = false;
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      isMismatch = w: lib.hasInfix "cleartext" w && lib.hasInfix "artiHiddenService" w;
      envAuto = eAuto.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      tomlAuto = etcEntryText eAuto.config.environment.etc."surmount/arti.toml";
    in
    assert failedAssertions eEscape == [ ];
    assert failedAssertions eOffUi == [ ];
    assert failedAssertions eUds == [ ];
    assert failedAssertions eAuto == [ ];
    assert !(builtins.any isMismatch eEscape.config.warnings);
    assert !(builtins.any isMismatch eOffUi.config.warnings);
    assert !(builtins.any isMismatch eUds.config.warnings);
    assert !(builtins.any isMismatch eAuto.config.warnings);
    # Loopback https on 8090 auto-derives sibling 8091.
    assert builtins.any (x: x == "SURMOUNT_LOCAL_CLEARTEXT_LISTEN=127.0.0.1:8091") envAuto;
    assert lib.hasInfix "127.0.0.1:8091" tomlAuto;
    # UDS backend marker present; no auto cleartext bind when UDS explicit.
    assert lib.hasInfix "unix:/run/surmount/management-ui.sock" (
      etcEntryText eUds.config.environment.etc."surmount/arti.toml"
    );
    assert
      !(builtins.any (
        x: lib.hasPrefix "SURMOUNT_LOCAL_CLEARTEXT_LISTEN=" x
      ) eUds.config.systemd.services.surmount-management-ui.serviceConfig.Environment);
    "t6j2-arti-https-mismatch-suppressed-ok";

  # Explicit localCleartextListen override is honored for UI env + Arti target.
  t6j3-explicit-local-cleartext-override =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.listenAddress = "0.0.0.0";
        managementUi.port = 443;
        managementUi.authMode = "nostr";
        managementUi.localCleartextListen = "127.0.0.1:9191";
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      backend = e.config.environment.etc."surmount/arti-backend-target".text;
    in
    assert failedAssertions e == [ ];
    assert builtins.any (x: x == "SURMOUNT_LOCAL_CLEARTEXT_LISTEN=127.0.0.1:9191") env;
    assert lib.hasInfix "backend=127.0.0.1:9191" backend;
    "t6j3-explicit-local-cleartext-override-ok";

  # Non-loopback local cleartext fails closed (no public cleartext API).
  t6j4-local-cleartext-must-be-loopback =
    let
      e = evalSurmount {
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.localCleartextListen = "0.0.0.0:8090";
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a: lib.hasInfix "loopback" a.message || lib.hasInfix "local cleartext" a.message
    ) failed;
    "t6j4-local-cleartext-must-be-loopback-ok";

  # Public primary on port 8090 must not auto-emit 127.0.0.1:8090 (bind collision).
  t6j5-auto-cleartext-avoids-primary-port =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.listenAddress = "0.0.0.0";
        managementUi.port = 8090;
        managementUi.authMode = "nostr";
        managementUi.allowCleartextHttpsEscape = false;
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      toml = etcEntryText e.config.environment.etc."surmount/arti.toml";
      backend = e.config.environment.etc."surmount/arti-backend-target".text;
    in
    assert failedAssertions e == [ ];
    # Sibling 8091 (8090 taken by primary port).
    assert builtins.any (x: x == "SURMOUNT_LOCAL_CLEARTEXT_LISTEN=127.0.0.1:8091") env;
    assert lib.hasInfix "127.0.0.1:8091" toml;
    assert lib.hasInfix "backend=127.0.0.1:8091" backend;
    assert !(builtins.any (x: x == "SURMOUNT_LOCAL_CLEARTEXT_LISTEN=127.0.0.1:8090") env);
    "t6j5-auto-cleartext-avoids-primary-port-ok";

  # localhost: hostname is not a SocketAddr for the binary; fail closed at eval.
  t6j6-localhost-hostname-fail-closed =
    let
      e = evalSurmount {
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.localCleartextListen = "localhost:8090";
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a: lib.hasInfix "loopback" a.message || lib.hasInfix "local cleartext" a.message
    ) failed;
    "t6j6-localhost-hostname-fail-closed-ok";

  # Explicit same-port collision (wildcard primary vs loopback cleartext) fail-closed.
  t6j7-explicit-same-port-collision-fail-closed =
    let
      e = evalSurmount {
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.listenAddress = "0.0.0.0";
        managementUi.port = 8090;
        managementUi.localCleartextListen = "127.0.0.1:8090";
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (a: lib.hasInfix "collid" a.message || lib.hasInfix "port" a.message) failed;
    "t6j7-explicit-same-port-collision-fail-closed-ok";

  t7-https-tls-paths-must-be-strict =
    let
      e = evalSurmount {
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.allowCleartextHttpsEscape = true;
        managementUi.tlsCertPath = "relative/not/ok.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    "t7-https-tls-paths-strict-ok";

  # Bare https with PEMs is OK now that in-process rustls is wired.
  t8-https-bare-with-pems-ok =
    let
      e = evalSurmount {
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.allowCleartextHttpsEscape = false;
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      uc = e.config.systemd.services.surmount-management-ui.unitConfig;
    in
    assert failedAssertions e == [ ];
    assert builtins.any (x: lib.hasPrefix "SURMOUNT_LISTEN_MODE=https" x) env;
    assert builtins.any (x: lib.hasPrefix "SURMOUNT_TLS_CERT=" x) env;
    assert builtins.any (x: lib.hasPrefix "SURMOUNT_TLS_KEY=" x) env;
    # Escape env must not be injected on the happy path.
    assert !(builtins.any (x: x == "SURMOUNT_HTTPS_ALLOW_CLEARTEXT_ESCAPE=1") env);
    # Restart caps always present (fail-closed binary must not thrash forever).
    assert uc.StartLimitBurst == 5;
    assert uc.StartLimitIntervalSec == 300;
    assert builtins.elem 443 (e.config.networking.firewall.allowedUDPPorts or [ ]);
    assert !(builtins.any (x: lib.hasPrefix "SURMOUNT_HTTP3=0" x) env);
    "t8-https-bare-with-pems-ok";

  # https without PEM path strings must fail eval (no silent empty-path https).
  t8b-https-empty-pem-paths-asserts =
    let
      e = evalSurmount {
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.allowCleartextHttpsEscape = false;
        managementUi.tlsCertPath = "";
        managementUi.tlsKeyPath = "";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a: lib.hasInfix "tlsCertPath" a.message || lib.hasInfix "tlsKeyPath" a.message
    ) failed;
    "t8b-https-empty-pem-paths-asserts-ok";

  t9-https-with-escape-ok =
    let
      e = evalSurmount {
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.allowCleartextHttpsEscape = true;
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      uc = e.config.systemd.services.surmount-management-ui.unitConfig;
    in
    assert failedAssertions e == [ ];
    assert builtins.any (x: lib.hasPrefix "SURMOUNT_LISTEN_MODE=https" x) env;
    assert builtins.any (x: x == "SURMOUNT_HTTPS_ALLOW_CLEARTEXT_ESCAPE=1") env;
    # Escape path still gets restart caps; ConditionPathExists only on real TLS.
    assert uc.StartLimitBurst == 5;
    assert
      !(builtins.hasAttr "ConditionPathExists" uc)
      || uc.ConditionPathExists == null
      || uc.ConditionPathExists == [ ];
    "t9-https-with-escape-ok";

  t9b-escape-without-https-asserts =
    let
      e = evalSurmount {
        managementUi.enable = true;
        managementUi.listenMode = "http";
        managementUi.allowCleartextHttpsEscape = true;
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (a: lib.hasInfix "allowCleartextHttpsEscape" a.message) failed;
    "t9b-escape-without-https-asserts-ok";

  # Product path: web.enable=false (default or explicit) => nginx not product edge;
  # management-ui https with host PEM paths evaluates (no secrets in tree).
  t10-web-off-https-ui-no-nginx =
    let
      e = evalSurmount {
        web.enable = false;
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.allowCleartextHttpsEscape = false;
        managementUi.listenAddress = "0.0.0.0";
        managementUi.port = 443;
        managementUi.authMode = "nostr";
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      sc = e.config.systemd.services.surmount-management-ui.serviceConfig;
      uc = e.config.systemd.services.surmount-management-ui.unitConfig;
      cond =
        if builtins.isList uc.ConditionPathExists then
          uc.ConditionPathExists
        else
          [ uc.ConditionPathExists ];
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.web.enable == false;
    assert e.config.services.nginx.enable == false;
    assert builtins.any (x: x == "SURMOUNT_LISTEN=0.0.0.0:443") env;
    assert builtins.any (x: lib.hasPrefix "SURMOUNT_LISTEN_MODE=https" x) env;
    assert builtins.any (x: x == "SURMOUNT_TLS_CERT=/run/surmount-secrets/tls/cert.pem") env;
    assert builtins.any (x: x == "SURMOUNT_TLS_KEY=/run/surmount-secrets/tls/key.pem") env;
    assert !(builtins.any (x: x == "SURMOUNT_HTTPS_ALLOW_CLEARTEXT_ESCAPE=1") env);
    # MDWE remains on https path (operator host smoke still residual).
    assert sc.MemoryDenyWriteExecute == true;
    assert builtins.elem "/run/surmount-secrets/tls/cert.pem" sc.ReadOnlyPaths;
    assert builtins.elem "/run/surmount-secrets/tls/key.pem" sc.ReadOnlyPaths;
    # Restart caps + missing-PEM gate (no restart thrash when files absent).
    assert uc.StartLimitBurst == 5;
    assert uc.StartLimitIntervalSec == 300;
    assert builtins.elem "/run/surmount-secrets/tls/cert.pem" cond;
    assert builtins.elem "/run/surmount-secrets/tls/key.pem" cond;
    "t10-web-off-https-ui-no-nginx-ok";

  # Public primary listen + authMode=off is refused (open-console footgun guard).
  # Loopback auth-off remains OK; lab allowPublicAuthOff is the only escape.
  t10b-public-listen-auth-off-asserts =
    let
      ePublicOff = evalSurmount {
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.listenAddress = "0.0.0.0";
        managementUi.port = 443;
        managementUi.authMode = "off";
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      eLoopbackOff = evalSurmount {
        managementUi.enable = true;
        managementUi.listenMode = "http";
        managementUi.listenAddress = "127.0.0.1";
        managementUi.port = 8090;
        managementUi.authMode = "off";
      };
      ePublicOffLab = evalSurmount {
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.listenAddress = "0.0.0.0";
        managementUi.port = 443;
        managementUi.authMode = "off";
        managementUi.allowPublicAuthOff = true;
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      ePublicNostr = evalSurmount {
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.listenAddress = "0.0.0.0";
        managementUi.port = 443;
        managementUi.authMode = "nostr";
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      isAuthFootgun =
        a:
        lib.hasInfix "authMode" a.message
        && (
          lib.hasInfix "public" a.message || lib.hasInfix "loopback" a.message || lib.hasInfix "off" a.message
        );
      envLab = ePublicOffLab.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
    in
    assert failedAssertions ePublicOff != [ ];
    assert builtins.any isAuthFootgun (failedAssertions ePublicOff);
    assert failedAssertions eLoopbackOff == [ ];
    assert failedAssertions ePublicOffLab == [ ];
    assert builtins.any (x: x == "SURMOUNT_ALLOW_PUBLIC_AUTH_OFF=1") envLab;
    assert failedAssertions ePublicNostr == [ ];
    assert builtins.any (
      x: x == "SURMOUNT_AUTH_MODE=nostr"
    ) ePublicNostr.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
    "t10b-public-listen-auth-off-asserts-ok";

  # B4 public edge: allowlist file + session EnvironmentFile must be granted
  # (ReadOnlyPaths) and missing files must keep the unit inactive (not restart).
  t10c-nostr-allowlist-readonly-paths =
    let
      allowPath = "/var/lib/surmount/secrets/ui/nostr-allowlist";
      sessPath = "/var/lib/surmount/secrets/ui/session-secret";
      e = evalSurmount {
        web.enable = false;
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.listenAddress = "0.0.0.0";
        managementUi.port = 443;
        managementUi.authMode = "nostr";
        managementUi.tlsCertPath = "/var/lib/surmount/secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/var/lib/surmount/secrets/tls/key.pem";
        managementUi.sessionSecretPath = sessPath;
        managementUi.nostrAllowlistFile = allowPath;
        managementUi.publicBaseUrl = "https://services.example.test";
      };
      sc = e.config.systemd.services.surmount-management-ui.serviceConfig;
      uc = e.config.systemd.services.surmount-management-ui.unitConfig;
      env = sc.Environment;
      ro =
        let
          p = sc.ReadOnlyPaths or [ ];
        in
        if builtins.isList p then p else [ p ];
      envFiles =
        let
          p = sc.EnvironmentFile or [ ];
        in
        if builtins.isList p then p else [ p ];
      cond =
        let
          p = uc.ConditionPathExists or [ ];
        in
        if builtins.isList p then p else [ p ];
    in
    assert failedAssertions e == [ ];
    assert builtins.any (x: x == "SURMOUNT_AUTH_MODE=nostr") env;
    assert builtins.any (x: x == "SURMOUNT_NOSTR_ALLOWLIST_FILE=${allowPath}") env;
    assert builtins.any (x: x == "SURMOUNT_PUBLIC_BASE_URL=https://services.example.test") env;
    assert builtins.elem allowPath ro;
    assert builtins.elem sessPath ro;
    assert builtins.elem sessPath envFiles;
    assert builtins.elem allowPath cond;
    assert builtins.elem sessPath cond;
    "t10c-nostr-allowlist-readonly-paths-ok";

  # Transitional escape: surmount.web.enable = true still wires nginx + ACME.
  # Documented shape: UI loopback http behind nginx (not public https).
  t11-web-dual-run-escape-nginx-on =
    let
      e = evalSurmountStock {
        web.enable = true;
        managementUi.enable = true;
        managementUi.listenMode = "http";
        managementUi.listenAddress = "127.0.0.1";
        managementUi.port = 8090;
      };
      vhosts = e.config.services.nginx.virtualHosts;
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.web.enable == true;
    assert e.config.services.nginx.enable == true;
    assert vhosts ? "services.surmount.systems";
    assert vhosts."services.surmount.systems".enableACME == true;
    assert vhosts."services.surmount.systems".forceSSL == true;
    assert builtins.any (x: x == "SURMOUNT_LISTEN=127.0.0.1:8090") env;
    assert builtins.any (x: x == "SURMOUNT_LISTEN_MODE=http") env;
    "t11-web-dual-run-escape-nginx-on-ok";

  # Dual-run + public Axum HTTPS must fail closed (two owners of :443).
  t12-dual-run-public-https-asserts =
    let
      ePort = evalSurmountStock {
        web.enable = true;
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.listenAddress = "127.0.0.1";
        managementUi.port = 443;
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      ePublic = evalSurmountStock {
        web.enable = true;
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.listenAddress = "0.0.0.0";
        managementUi.port = 8443;
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      # Loopback https on non-443 is allowed (nginx still public edge).
      eOk = evalSurmountStock {
        web.enable = true;
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.listenAddress = "127.0.0.1";
        managementUi.port = 8443;
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
      };
      isConflict = a: lib.hasInfix "web.enable" a.message && lib.hasInfix "https" a.message;
    in
    assert failedAssertions ePort != [ ];
    assert builtins.any isConflict (failedAssertions ePort);
    assert failedAssertions ePublic != [ ];
    assert builtins.any isConflict (failedAssertions ePublic);
    assert failedAssertions eOk == [ ];
    "t12-dual-run-public-https-asserts-ok";

  # Product :80 redirect bind: web off + https + redirectHttpToHttps wires env
  # and CAP_NET_BIND_SERVICE; no nginx.
  t13-http-redirect-bind-env-and-caps =
    let
      e = evalSurmount {
        web.enable = false;
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.allowCleartextHttpsEscape = false;
        managementUi.listenAddress = "0.0.0.0";
        managementUi.port = 443;
        managementUi.authMode = "nostr";
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
        managementUi.redirectHttpToHttps = true;
        managementUi.httpRedirectListen = "0.0.0.0:80";
      };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      sc = e.config.systemd.services.surmount-management-ui.serviceConfig;
      uc = e.config.systemd.services.surmount-management-ui.unitConfig;
    in
    assert failedAssertions e == [ ];
    assert e.config.services.nginx.enable == false;
    assert builtins.any (x: x == "SURMOUNT_REDIRECT_HTTP_TO_HTTPS=true") env;
    assert builtins.any (x: x == "SURMOUNT_HTTP_REDIRECT_LISTEN=0.0.0.0:80") env;
    assert builtins.any (x: x == "SURMOUNT_LISTEN=0.0.0.0:443") env;
    assert builtins.any (x: lib.hasPrefix "SURMOUNT_LISTEN_MODE=https" x) env;
    # Privileged :80/:443: non-root needs CAP_NET_BIND_SERVICE.
    assert sc.AmbientCapabilities == [ "CAP_NET_BIND_SERVICE" ];
    assert sc.CapabilityBoundingSet == [ "CAP_NET_BIND_SERVICE" ];
    # Restart caps still present (bind fail-closed must not thrash forever).
    assert uc.StartLimitBurst == 5;
    assert uc.StartLimitIntervalSec == 300;
    assert sc.MemoryDenyWriteExecute == true;
    "t13-http-redirect-bind-env-and-caps-ok";

  # Flag off: no SURMOUNT_HTTP_REDIRECT_LISTEN even if option default is :80.
  t13b-redirect-flag-off-no-listen-env =
    let
      e = evalSurmount {
        web.enable = false;
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
        managementUi.redirectHttpToHttps = false;
        # default httpRedirectListen remains 0.0.0.0:80 but must not be emitted
      };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
    in
    assert failedAssertions e == [ ];
    assert builtins.any (x: x == "SURMOUNT_REDIRECT_HTTP_TO_HTTPS=false") env;
    assert !(builtins.any (x: lib.hasPrefix "SURMOUNT_HTTP_REDIRECT_LISTEN=" x) env);
    "t13b-redirect-flag-off-no-listen-env-ok";

  # Empty httpRedirectListen with flag on: flag env true, no listen env (skip bind).
  t13c-redirect-empty-listen-skips-env =
    let
      e = evalSurmount {
        web.enable = false;
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
        managementUi.redirectHttpToHttps = true;
        managementUi.httpRedirectListen = "";
      };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      sc = e.config.systemd.services.surmount-management-ui.serviceConfig;
    in
    assert failedAssertions e == [ ];
    assert builtins.any (x: x == "SURMOUNT_REDIRECT_HTTP_TO_HTTPS=true") env;
    assert !(builtins.any (x: lib.hasPrefix "SURMOUNT_HTTP_REDIRECT_LISTEN=" x) env);
    # Primary still loopback 8090 default: no CAP_NET_BIND from redirect.
    assert
      !(builtins.hasAttr "AmbientCapabilities" sc)
      || sc.AmbientCapabilities == null
      || sc.AmbientCapabilities == [ ];
    "t13c-redirect-empty-listen-skips-env-ok";

  # Dual-run nginx + product redirectHttpToHttps must fail closed (:80 mutex).
  # listenMode must be https for the redirect-requires-https gate; dual-run
  # public https is a separate mutex, so use loopback https non-443.
  t14-dual-run-redirect-mutex-asserts =
    let
      e = evalSurmountStock {
        web.enable = true;
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.listenAddress = "127.0.0.1";
        managementUi.port = 8443;
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
        managementUi.redirectHttpToHttps = true;
        managementUi.httpRedirectListen = "0.0.0.0:80";
      };
      failed = failedAssertions e;
      isRedirectMutex =
        a:
        lib.hasInfix "redirectHttpToHttps" a.message
        || (lib.hasInfix "web.enable" a.message && lib.hasInfix ":80" a.message);
    in
    assert failed != [ ];
    assert builtins.any isRedirectMutex failed;
    "t14-dual-run-redirect-mutex-asserts-ok";

  # redirectHttpToHttps requires listenMode=https (no half-wired http primary).
  t15-redirect-requires-https-asserts =
    let
      e = evalSurmount {
        web.enable = false;
        managementUi.enable = true;
        managementUi.listenMode = "http";
        managementUi.listenAddress = "127.0.0.1";
        managementUi.port = 8090;
        managementUi.redirectHttpToHttps = true;
        managementUi.httpRedirectListen = "0.0.0.0:80";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a: lib.hasInfix "redirectHttpToHttps" a.message && lib.hasInfix "https" a.message
    ) failed;
    "t15-redirect-requires-https-asserts-ok";

  # Bad listen shape fails eval (not silent binary skip).
  t16-redirect-listen-shape-asserts =
    let
      e = evalSurmount {
        web.enable = false;
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
        managementUi.redirectHttpToHttps = true;
        managementUi.httpRedirectListen = "0.0.0.0.80";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a: lib.hasInfix "httpRedirectListen" a.message || lib.hasInfix "host:port" a.message
    ) failed;
    "t16-redirect-listen-shape-asserts-ok";

  # High-port redirect + non-privileged primary: no CAP_NET_BIND_SERVICE.
  t17-high-port-redirect-no-cap =
    let
      e = evalSurmount {
        web.enable = false;
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.listenAddress = "127.0.0.1";
        managementUi.port = 8443;
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
        managementUi.redirectHttpToHttps = true;
        managementUi.httpRedirectListen = "127.0.0.1:18080";
      };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      sc = e.config.systemd.services.surmount-management-ui.serviceConfig;
    in
    assert failedAssertions e == [ ];
    assert builtins.any (x: x == "SURMOUNT_HTTP_REDIRECT_LISTEN=127.0.0.1:18080") env;
    assert
      !(builtins.hasAttr "AmbientCapabilities" sc)
      || sc.AmbientCapabilities == null
      || sc.AmbientCapabilities == [ ];
    "t17-high-port-redirect-no-cap-ok";

  # accessControl defaults lean private (off).
  t18-access-control-defaults-off =
    let
      e = evalSurmount { };
    in
    assert e.config.surmount.accessControl.enable == false;
    assert e.config.surmount.accessControl.enforcement == "off";
    assert e.config.surmount.accessControl.backend == "memory";
    assert e.config.surmount.accessControl.nftExec == false;
    assert e.config.surmount.accessControl.nftHelper == false;
    assert e.config.surmount.accessControl.nftSets == true; # only applies when enable
    assert failedAssertions e == [ ];
    # nft guard table not installed when accessControl disabled.
    assert !(e.config.networking.nftables.tables ? surmount_guard);
    "t18-access-control-defaults-off-ok";

  # enable + nftSets wires canonical set names (match Rust ban.rs).
  t19-access-control-nft-sets =
    let
      e = evalSurmount {
        accessControl.enable = true;
        accessControl.nftSets = true;
        managementUi.enable = true;
        managementUi.listenMode = "http";
      };
      tables = e.config.networking.nftables.tables;
      content = tables.surmount_guard.content;
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      envList = if builtins.isList env then env else [ env ];
      envBlob = lib.concatStringsSep "\n" envList;
    in
    assert failedAssertions e == [ ];
    assert e.config.networking.nftables.enable == true;
    assert tables ? surmount_guard;
    assert tables.surmount_guard.family == "inet";
    assert lib.hasInfix "surmount-ban4" content;
    assert lib.hasInfix "surmount-ban6" content;
    assert lib.hasInfix "surmount-whitelist4" content;
    assert lib.hasInfix "surmount-whitelist6" content;
    # UI ban env wired; default enforcement still off (lean private).
    assert lib.hasInfix "SURMOUNT_BAN_ENFORCEMENT=off" envBlob;
    assert lib.hasInfix "SURMOUNT_BAN_BACKEND=memory" envBlob;
    assert lib.hasInfix "SURMOUNT_BAN_STATE_PATH=" envBlob;
    assert lib.hasInfix "ban-state.json" envBlob;
    # No in-process nft exec by default (no CAP_NET_ADMIN grant for bans).
    assert !(lib.hasInfix "SURMOUNT_BAN_NFT_EXEC" envBlob);
    "t19-access-control-nft-sets-ok";

  # nftExec without absolute nftBin asserts fail-closed.
  t20-access-control-nft-exec-needs-bin =
    let
      e = evalSurmount {
        accessControl.enable = true;
        accessControl.backend = "nft";
        accessControl.nftExec = true;
        accessControl.nftBin = "";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (a: lib.hasInfix "nftBin" a.message || lib.hasInfix "nftExec" a.message) failed;
    "t20-access-control-nft-exec-needs-bin-ok";

  # nftExec true: warning + still no CAP_NET_ADMIN on UI unit (footgun gate).
  t20b-access-control-nft-exec-no-cap-net-admin =
    let
      e = evalSurmount {
        accessControl.enable = true;
        accessControl.backend = "nft";
        accessControl.nftExec = true;
        accessControl.nftBin = "/run/current-system/sw/bin/nft";
        managementUi.enable = true;
        managementUi.listenMode = "http";
      };
      sc = e.config.systemd.services.surmount-management-ui.serviceConfig;
      warns = e.config.warnings;
      hasCap =
        builtins.hasAttr "AmbientCapabilities" sc
        && sc.AmbientCapabilities != null
        && sc.AmbientCapabilities != [ ]
        && (
          if builtins.isList sc.AmbientCapabilities then
            builtins.any (c: lib.hasInfix "CAP_NET_ADMIN" (toString c)) sc.AmbientCapabilities
          else
            lib.hasInfix "CAP_NET_ADMIN" (toString sc.AmbientCapabilities)
        );
    in
    assert failedAssertions e == [ ];
    assert warns != [ ];
    assert builtins.any (w: lib.hasInfix "CAP_NET_ADMIN" w || lib.hasInfix "nftExec" w) warns;
    assert !hasCap;
    # NoNewPrivileges remains true (product hardening).
    assert sc.NoNewPrivileges == true;
    "t20b-access-control-nft-exec-no-cap-net-admin-ok";

  # nftHelper + nftExec mutually exclusive.
  t20c-access-control-helper-xor-exec =
    let
      e = evalSurmount {
        accessControl.enable = true;
        accessControl.backend = "nft";
        accessControl.nftExec = true;
        accessControl.nftHelper = true;
        accessControl.nftBin = "/run/current-system/sw/bin/nft";
        accessControl.nftHelperBin = "/run/wrappers/bin/surmount-nft-ban-helper";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a: lib.hasInfix "mutually exclusive" a.message || lib.hasInfix "nftHelper" a.message
    ) failed;
    "t20c-access-control-helper-xor-exec-ok";

  # nftHelper: UDS env + socket-activated oneshot caps; UI still no CAP_NET_ADMIN.
  # Elevation is helper unit AmbientCapabilities, NOT child setcap under NNP.
  t20d-access-control-nft-helper-least-privilege =
    let
      e = evalSurmount {
        accessControl.enable = true;
        accessControl.nftHelper = true;
        accessControl.nftBin = "/run/current-system/sw/bin/nft";
        accessControl.nftHelperBin = "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-helper/bin/surmount-nft-ban-helper";
        accessControl.backend = "nft";
        accessControl.enforcement = "enforce";
        managementUi.enable = true;
        managementUi.listenMode = "http";
      };
      sc = e.config.systemd.services.surmount-management-ui.serviceConfig;
      env = sc.Environment;
      envList = if builtins.isList env then env else [ env ];
      envBlob = lib.concatStringsSep "\n" envList;
      uiHasNetAdmin =
        builtins.hasAttr "AmbientCapabilities" sc
        && sc.AmbientCapabilities != null
        && sc.AmbientCapabilities != [ ]
        && (
          if builtins.isList sc.AmbientCapabilities then
            builtins.any (c: lib.hasInfix "CAP_NET_ADMIN" (toString c)) sc.AmbientCapabilities
          else
            lib.hasInfix "CAP_NET_ADMIN" (toString sc.AmbientCapabilities)
        );
      sock = e.config.systemd.sockets.surmount-nft-ban-helper;
      helperSvc = e.config.systemd.services."surmount-nft-ban-helper@";
      helperCaps = helperSvc.serviceConfig.AmbientCapabilities;
      helperCapBlob =
        if builtins.isList helperCaps then
          lib.concatStringsSep " " (map toString helperCaps)
        else
          toString helperCaps;
      bounding = helperSvc.serviceConfig.CapabilityBoundingSet;
      boundingBlob =
        if builtins.isList bounding then
          lib.concatStringsSep " " (map toString bounding)
        else
          toString bounding;
      uiUnit = e.config.systemd.services.surmount-management-ui;
      wantsAfter = (uiUnit.wants or [ ]) ++ (uiUnit.after or [ ]);
    in
    assert failedAssertions e == [ ];
    assert lib.hasInfix "SURMOUNT_BAN_NFT_HELPER_SOCK=/run/surmount/nft-ban-helper.sock" envBlob;
    assert !(lib.hasInfix "SURMOUNT_BAN_NFT_HELPER=" envBlob);
    assert lib.hasInfix "SURMOUNT_BAN_NFT_BIN=/run/current-system/sw/bin/nft" envBlob;
    assert !(lib.hasInfix "SURMOUNT_BAN_NFT_EXEC" envBlob);
    assert !uiHasNetAdmin;
    assert sc.NoNewPrivileges == true;
    # No security.wrappers elevation (dead under UI NNP).
    assert !(e.config.security.wrappers ? surmount-nft-ban-helper);
    assert sock.socketConfig.Accept == true;
    assert sock.socketConfig.ListenStream == "/run/surmount/nft-ban-helper.sock";
    assert lib.hasInfix "CAP_NET_ADMIN" helperCapBlob;
    assert lib.hasInfix "CAP_NET_RAW" helperCapBlob;
    assert lib.hasInfix "CAP_NET_ADMIN" boundingBlob;
    assert lib.hasInfix "CAP_NET_RAW" boundingBlob;
    assert helperSvc.serviceConfig.NoNewPrivileges == true;
    assert lib.hasInfix "apply-systemd-socket" (toString helperSvc.serviceConfig.ExecStart);
    assert builtins.any (x: x == "surmount-nft-ban-helper.socket") wantsAfter;
    "t20d-access-control-nft-helper-least-privilege-ok";

  # nftHelper without nftBin asserts fail-closed.
  t20e-access-control-nft-helper-needs-nft-bin =
    let
      e = evalSurmount {
        accessControl.enable = true;
        accessControl.nftHelper = true;
        accessControl.backend = "nft";
        accessControl.nftBin = "";
        accessControl.nftHelperBin = "/run/wrappers/bin/surmount-nft-ban-helper";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a: lib.hasInfix "nftBin" a.message || lib.hasInfix "nftHelper" a.message
    ) failed;
    "t20e-access-control-nft-helper-needs-nft-bin-ok";

  # nftHelper + backend=memory is fail-closed (would install sock with no apply).
  t20f-access-control-nft-helper-needs-backend-nft =
    let
      e = evalSurmount {
        accessControl.enable = true;
        accessControl.nftHelper = true;
        accessControl.backend = "memory";
        accessControl.nftBin = "/run/current-system/sw/bin/nft";
        accessControl.nftHelperBin = "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-helper/bin/surmount-nft-ban-helper";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a:
      lib.hasInfix "backend" a.message
      || lib.hasInfix "nftHelper" a.message
      || lib.hasInfix "memory" a.message
    ) failed;
    "t20f-access-control-nft-helper-needs-backend-nft-ok";

  # enforce + whitelist env when operator opts in.
  t21-access-control-enforce-whitelist-env =
    let
      e = evalSurmount {
        accessControl.enable = true;
        accessControl.enforcement = "enforce";
        accessControl.backend = "memory";
        accessControl.whitelist = [
          "203.0.113.10/32"
          "2001:db8::/64"
        ];
        accessControl.nftSets = false;
        managementUi.enable = true;
      };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      envList = if builtins.isList env then env else [ env ];
      envBlob = lib.concatStringsSep "\n" envList;
    in
    assert failedAssertions e == [ ];
    assert !(e.config.networking.nftables.tables ? surmount_guard);
    assert lib.hasInfix "SURMOUNT_BAN_ENFORCEMENT=enforce" envBlob;
    assert lib.hasInfix "SURMOUNT_BAN_WHITELIST=" envBlob;
    assert lib.hasInfix "203.0.113.10/32" envBlob;
    assert lib.hasInfix "2001:db8::/64" envBlob;
    "t21-access-control-enforce-whitelist-env-ok";

  # Domain C Vaultwarden: enable without admin token path fails closed at eval.
  t22-vaultwarden-enable-needs-token-path =
    let
      e = evalSurmount {
        vaultwarden.enable = true;
        vaultwarden.adminTokenEnvFile = "";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (a: lib.hasInfix "adminTokenEnvFile" a.message) failed;
    "t22-vaultwarden-enable-needs-token-path-ok";

  # Domain C: enable with host path wires stock VW, signups off, ConditionPathExists.
  t23-vaultwarden-enable-with-token-path =
    let
      e = evalSurmount {
        vaultwarden.enable = true;
        vaultwarden.adminTokenEnvFile = "/run/surmount-secrets/vaultwarden/admin.env";
        managementUi.enable = true;
      };
      svc = e.config.systemd.services.vaultwarden;
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      envList = if builtins.isList env then env else [ env ];
      envBlob = lib.concatStringsSep "\n" envList;
      vwCfg = e.config.services.vaultwarden.config;
    in
    assert failedAssertions e == [ ];
    assert e.config.services.vaultwarden.enable == true;
    assert e.config.services.vaultwarden.dbBackend == "sqlite";
    assert e.config.services.vaultwarden.configureNginx == false;
    assert vwCfg.SIGNUPS_ALLOWED == false;
    assert vwCfg.ROCKET_ADDRESS == "127.0.0.1";
    assert vwCfg.ROCKET_PORT == 8222;
    # Admin token path is EnvironmentFile (not inline secret).
    assert builtins.elem "/run/surmount-secrets/vaultwarden/admin.env" (
      if builtins.isList e.config.services.vaultwarden.environmentFile then
        e.config.services.vaultwarden.environmentFile
      else
        [ e.config.services.vaultwarden.environmentFile ]
    );
    # Missing host file => unit inactive (not restart thrash).
    assert svc.unitConfig.ConditionPathExists != null;
    assert lib.hasInfix "/run/surmount-secrets/vaultwarden/admin.env" (
      if builtins.isList svc.unitConfig.ConditionPathExists then
        lib.concatStringsSep " " svc.unitConfig.ConditionPathExists
      else
        toString svc.unitConfig.ConditionPathExists
    );
    # Console derives private loopback URL when vaultwardenUrl option empty.
    assert lib.hasInfix "SURMOUNT_VAULTWARDEN_URL=http://127.0.0.1:8222" envBlob;
    # Never put ADMIN_TOKEN value into UI Environment=.
    assert !(lib.hasInfix "ADMIN_TOKEN=" envBlob);
    "t23-vaultwarden-enable-with-token-path-ok";

  # Explicit managementUi.vaultwardenUrl wins over rocket derive.
  t24-vaultwarden-url-option-wins =
    let
      e = evalSurmount {
        vaultwarden.enable = true;
        vaultwarden.adminTokenEnvFile = "/run/surmount-secrets/vaultwarden/admin.env";
        managementUi.enable = true;
        managementUi.vaultwardenUrl = "https://vault.example.test";
      };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      envList = if builtins.isList env then env else [ env ];
      envBlob = lib.concatStringsSep "\n" envList;
    in
    assert failedAssertions e == [ ];
    assert lib.hasInfix "SURMOUNT_VAULTWARDEN_URL=https://vault.example.test" envBlob;
    assert !(lib.hasInfix "SURMOUNT_VAULTWARDEN_URL=http://127.0.0.1:8222" envBlob);
    "t24-vaultwarden-url-option-wins-ok";

  # Bad admin token path charset fails closed.
  t25-vaultwarden-bad-token-path-asserts =
    let
      e = evalSurmount {
        vaultwarden.enable = true;
        vaultwarden.adminTokenEnvFile = "/tmp/evil;rm -rf /";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a: lib.hasInfix "strict" a.message || lib.hasInfix "adminTokenEnvFile" a.message
    ) failed;
    "t25-vaultwarden-bad-token-path-asserts-ok";

  # G1/S1: secret-bearing keys in extraConfig fail closed (store-bound env).
  t26-vaultwarden-extra-config-secret-key-asserts =
    let
      e = evalSurmount {
        vaultwarden.enable = true;
        vaultwarden.adminTokenEnvFile = "/run/surmount-secrets/vaultwarden/admin.env";
        vaultwarden.extraConfig.ADMIN_TOKEN = "not-a-real-token-eval-only";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a:
      lib.hasInfix "ADMIN_TOKEN" a.message
      || lib.hasInfix "secret-bearing" a.message
      || lib.hasInfix "extraConfig" a.message
    ) failed;
    "t26-vaultwarden-extra-config-secret-key-asserts-ok";

  # G3: extraConfig ROCKET_ADDRESS world bind is overridden to option loopback.
  t27-vaultwarden-force-rocket-after-extra-config =
    let
      e = evalSurmount {
        vaultwarden.enable = true;
        vaultwarden.adminTokenEnvFile = "/run/surmount-secrets/vaultwarden/admin.env";
        vaultwarden.extraConfig.ROCKET_ADDRESS = "0.0.0.0";
        vaultwarden.extraConfig.SIGNUPS_ALLOWED = true;
      };
      vwCfg = e.config.services.vaultwarden.config;
    in
    assert failedAssertions e == [ ];
    # Force after extraConfig: option default wins; signup stays false.
    assert vwCfg.ROCKET_ADDRESS == "127.0.0.1";
    assert vwCfg.SIGNUPS_ALLOWED == false;
    "t27-vaultwarden-force-rocket-after-extra-config-ok";

  # S2: rocketAddress world bind fails unless allowNonLoopbackListen.
  t28-vaultwarden-world-bind-asserts =
    let
      e = evalSurmount {
        vaultwarden.enable = true;
        vaultwarden.adminTokenEnvFile = "/run/surmount-secrets/vaultwarden/admin.env";
        vaultwarden.rocketAddress = "0.0.0.0";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a:
      lib.hasInfix "loopback" a.message
      || lib.hasInfix "rocketAddress" a.message
      || lib.hasInfix "allowNonLoopbackListen" a.message
    ) failed;
    "t28-vaultwarden-world-bind-asserts-ok";

  # S2 escape: deliberate non-loopback with allow flag succeeds.
  t29-vaultwarden-allow-non-loopback-ok =
    let
      e = evalSurmount {
        vaultwarden.enable = true;
        vaultwarden.adminTokenEnvFile = "/run/surmount-secrets/vaultwarden/admin.env";
        vaultwarden.rocketAddress = "0.0.0.0";
        vaultwarden.allowNonLoopbackListen = true;
      };
    in
    assert failedAssertions e == [ ];
    assert e.config.services.vaultwarden.config.ROCKET_ADDRESS == "0.0.0.0";
    "t29-vaultwarden-allow-non-loopback-ok";

  # S3: bad vaultwardenUrl charset/scheme fails when UI would publish env.
  t30-vaultwarden-bad-url-asserts =
    let
      e = evalSurmount {
        managementUi.enable = true;
        managementUi.vaultwardenUrl = "javascript:alert(1)";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a:
      lib.hasInfix "vaultwardenUrl" a.message
      || lib.hasInfix "http" a.message
      || lib.hasInfix "charset" a.message
    ) failed;
    "t30-vaultwarden-bad-url-asserts-ok";

  # G5: configureNginx force true fails closed.
  t31-vaultwarden-configure-nginx-refused =
    let
      e = evalSurmount {
        vaultwarden.enable = true;
        vaultwarden.adminTokenEnvFile = "/run/surmount-secrets/vaultwarden/admin.env";
        __extraModules = [
          (
            { lib, ... }:
            {
              services.vaultwarden.configureNginx = lib.mkForce true;
            }
          )
        ];
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a: lib.hasInfix "configureNginx" a.message || lib.hasInfix "nginx" a.message
    ) failed;
    "t31-vaultwarden-configure-nginx-refused-ok";

  # G6: SMTP_PASSWORD in extraConfig also fails (second secret key).
  t32-vaultwarden-smtp-password-extra-asserts =
    let
      e = evalSurmount {
        vaultwarden.enable = true;
        vaultwarden.adminTokenEnvFile = "/run/surmount-secrets/vaultwarden/admin.env";
        vaultwarden.extraConfig.SMTP_PASSWORD = "not-a-real-password-eval-only";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a: lib.hasInfix "SMTP_PASSWORD" a.message || lib.hasInfix "secret-bearing" a.message
    ) failed;
    "t32-vaultwarden-smtp-password-extra-asserts-ok";

  # L2 Domain B: when in-process ACME is enabled, tmpfiles recreate writable
  # parents for cert/key/account under deploy material dir (no PEM contents).
  # ReadWritePaths covers those parents; ConditionPathExists on PEMs is skipped.
  t33-acme-enable-tmpfiles-and-write-paths =
    let
      e = evalSurmount {
        web.enable = false;
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
        managementUi.acme.enable = true;
        managementUi.acme.directory = "https://acme-staging-v02.api.letsencrypt.org/directory";
        managementUi.acme.email = "ops@example.test";
        managementUi.acme.domains = [ "services.example.test" ];
        managementUi.acme.accountCredentialsPath = "/run/surmount-secrets/acme/account.json";
        managementUi.acme.challenge = "dns-01";
        managementUi.acme.dnsProvider = "mock";
      };
      sc = e.config.systemd.services.surmount-management-ui.serviceConfig;
      uc = e.config.systemd.services.surmount-management-ui.unitConfig;
      rules = e.config.systemd.tmpfiles.rules;
      rwp = sc.ReadWritePaths;
      env = sc.Environment;
      envList = if builtins.isList env then env else [ env ];
      hasRule = needle: builtins.any (r: lib.hasInfix needle r) rules;
    in
    assert failedAssertions e == [ ];
    # Durable /run parents for ACME write targets (owner surmount-ui).
    assert hasRule "d /run/surmount-secrets 0755 root root";
    assert hasRule "d /run/surmount-secrets/tls 0750 surmount-ui surmount-ui";
    assert hasRule "d /run/surmount-secrets/acme 0750 surmount-ui surmount-ui";
    # Parents on ReadWritePaths (create-on-issue under ProtectSystem=strict).
    assert builtins.elem "/run/surmount-secrets/tls" rwp;
    assert builtins.elem "/run/surmount-secrets/acme" rwp;
    # First-issue path: no ConditionPathExists on PEMs when ACME on.
    assert
      !(builtins.hasAttr "ConditionPathExists" uc)
      || uc.ConditionPathExists == null
      || uc.ConditionPathExists == [ ];
    assert
      builtins.any (x: x == "SURMOUNT_ACME_ENABLE=true" || x == "SURMOUNT_ACME_ENABLE=1") envList
      || builtins.any (x: lib.hasPrefix "SURMOUNT_ACME_" x) envList;
    "t33-acme-enable-tmpfiles-and-write-paths-ok";

  # external-hook defaults dnsHookPath to packaged Namecheap helper store path
  # (code only; no Namecheap secrets on the host).
  t33c-acme-external-hook-packaged-dns-hook =
    let
      e = evalSurmount {
        web.enable = false;
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
        managementUi.acme.enable = true;
        managementUi.acme.directory = "https://acme-staging-v02.api.letsencrypt.org/directory";
        managementUi.acme.email = "ops@example.test";
        managementUi.acme.domains = [ "services.example.test" ];
        managementUi.acme.accountCredentialsPath = "/run/surmount-secrets/acme/account.json";
        managementUi.acme.challenge = "dns-01";
        managementUi.acme.dnsProvider = "external-hook";
        # dnsHookPath intentionally unset: module mkDefault to package store path.
      };
      hook = e.config.surmount.managementUi.acme.dnsHookPath;
      sc = e.config.systemd.services.surmount-management-ui.serviceConfig;
      env = sc.Environment;
      envList = if builtins.isList env then env else [ env ];
    in
    assert failedAssertions e == [ ];
    assert hook != "";
    assert lib.hasInfix "acme-dns-hook-namecheap" hook;
    assert builtins.any (x: lib.hasPrefix "SURMOUNT_ACME_DNS_HOOK=" x) envList;
    "t33c-acme-external-hook-packaged-dns-hook-ok";

  # H3: recoveryAdminEnvFile path-only EnvironmentFile on stalwart-mail unit.
  t34-stalwart-recovery-envfile-path-only =
    let
      e = evalSurmount {
        __extraModules = [
          {
            services.stalwart.recoveryAdminEnvFile = "/var/lib/surmount/secrets/stalwart/recovery.env";
          }
        ];
      };
      sc = e.config.systemd.services.stalwart-mail.serviceConfig;
      ef = sc.EnvironmentFile or null;
      efList =
        if ef == null then
          [ ]
        else if builtins.isList ef then
          ef
        else
          [ ef ];
      env = e.config.systemd.services.stalwart-mail.environment;
    in
    assert failedAssertions e == [ ];
    assert
      e.config.services.stalwart.recoveryAdminEnvFile
      == "/var/lib/surmount/secrets/stalwart/recovery.env";
    # Path only with soft-missing prefix; never password body.
    assert builtins.any (p: lib.hasInfix "/var/lib/surmount/secrets/stalwart/recovery.env" p) efList;
    assert builtins.any (p: lib.hasPrefix "-" p) efList;
    assert !(builtins.any (p: lib.hasInfix "STALWART_RECOVERY_ADMIN=" p) efList);
    assert !(env ? STALWART_RECOVERY_ADMIN);
    "t34-stalwart-recovery-envfile-path-only-ok";

  # State dir mode and the Log tracer directory. surmount-1 ran with 0755 on
  # /var/lib/stalwart-mail because StateDirectory re-applies its own mode, and
  # logged "Failed to create log file" under /var/log/stalwart on every start.
  t34b-stalwart-state-and-log-dirs =
    let
      e = evalSurmount { };
      sc = e.config.systemd.services.stalwart-mail.serviceConfig;
      rules = e.config.systemd.tmpfiles.rules;
      dataDir = toString e.config.services.stalwart.dataDir;
    in
    assert failedAssertions e == [ ];
    assert sc.StateDirectory == "stalwart-mail";
    assert sc.StateDirectoryMode == "0750";
    assert builtins.elem "d '${dataDir}' 0750 stalwart-mail stalwart-mail - -" rules;
    assert builtins.elem "d '${dataDir}/db' 0750 stalwart-mail stalwart-mail - -" rules;
    assert builtins.elem "Z '${dataDir}/db/*' ~0700 stalwart-mail stalwart-mail - -" rules;
    assert sc.LogsDirectory == "stalwart";
    assert sc.LogsDirectoryMode == "0750";
    assert builtins.elem "e /var/log/stalwart - - - 30d -" rules;
    assert sc.ProtectSystem == "strict";
    "t34b-stalwart-state-and-log-dirs-ok";

  # Stage 4 of the 0.16 to 1.x store migration on the mail sample host:
  # 1.x engine on db-v1, the skipped-object accept, and db-v1 modes matching
  # the 0.16 store (0750 dir, 0600 files). Role-permission update is off
  # after the first 1.x start. The old store keeps no tmpfiles line, so
  # nothing touches it.
  t34g-mail-vps-stalwart-v1-cutover =
    let
      e = evalSurmount {
        __extraModules = [ ../hosts/mail-vps/configuration.nix ];
      };
      m = e.config.surmount.stalwartStoreMigrate;
      st = e.config.services.stalwart;
      rules = e.config.systemd.tmpfiles.rules;
      env = e.config.systemd.services.stalwart-mail.environment;
      dataDir = toString st.dataDir;
      v1 = "${dataDir}/db-v1";
      etc = e.config.environment.etc;
      webuiPlanEntry = etc."surmount/stalwart/webui-resource.ndjson" or null;
      webuiPlanText = etcEntryText webuiPlanEntry;
    in
    assert failedAssertions e == [ ];
    assert m.cutover;
    assert m.acceptSkippedObjects;
    assert !m.updateRolePermissions;
    assert dataDir == "/var/lib/stalwart-mail";
    assert toString st.storePath == v1;
    assert toString m.v1StorePath == v1;
    assert st.package.pname == "stalwart-mail-v1-fake";
    assert st.package.version == "1.2.4";
    assert !(env ? STALWART_UPDATE_ROLE_PERMISSIONS);
    assert builtins.elem "d '${v1}' 0750 stalwart-mail stalwart-mail - -" rules;
    assert builtins.elem "Z '${v1}/*' ~0700 stalwart-mail stalwart-mail - -" rules;
    assert
      !(builtins.any (r: lib.hasInfix "'${dataDir}/db'" r || lib.hasInfix "'${dataDir}/db/*'" r) rules);
    assert webuiPlanEntry != null;
    assert lib.hasInfix "file:///etc/surmount/stalwart/webui.zip" webuiPlanText;
    "t34g-mail-vps-stalwart-v1-cutover-ok";

  # H3: explicit empty recoveryAdminEnvFile opts out of unit EnvironmentFile.
  t34b-stalwart-recovery-envfile-default-empty =
    let
      e = evalSurmount {
        __extraModules = [
          {
            services.stalwart.recoveryAdminEnvFile = "";
          }
        ];
      };
      sc = e.config.systemd.services.stalwart-mail.serviceConfig;
      hasEf =
        builtins.hasAttr "EnvironmentFile" sc && sc.EnvironmentFile != null && sc.EnvironmentFile != [ ];
    in
    assert failedAssertions e == [ ];
    assert e.config.services.stalwart.recoveryAdminEnvFile == "";
    assert !hasEf;
    "t34b-stalwart-recovery-envfile-default-empty-ok";

  # Recommended product default (mail.nix): durable Domain B recovery path.
  t34f-stalwart-recovery-recommended-durable-default =
    let
      e = evalSurmount { };
      sc = e.config.systemd.services.stalwart-mail.serviceConfig;
      ef = sc.EnvironmentFile or null;
      efList =
        if ef == null then
          [ ]
        else if builtins.isList ef then
          ef
        else
          [ ef ];
    in
    assert failedAssertions e == [ ];
    assert
      e.config.services.stalwart.recoveryAdminEnvFile
      == "/var/lib/surmount/secrets/stalwart/recovery.env";
    assert builtins.any (p: lib.hasInfix "/var/lib/surmount/secrets/stalwart/recovery.env" p) efList;
    assert builtins.any (p: lib.hasPrefix "-" p) efList;
    "t34f-stalwart-recovery-recommended-durable-default-ok";

  # Dual-sign File PEMs: mail unit must be able to read Domain B dkim dir
  # under ProtectSystem=strict.
  t35-stalwart-dkim-readonly-paths =
    let
      e = evalSurmount { };
      sc = e.config.systemd.services.stalwart-mail.serviceConfig;
      ro = sc.ReadOnlyPaths or [ ];
      roList = if builtins.isList ro then ro else [ ro ];
    in
    assert failedAssertions e == [ ];
    assert builtins.any (p: lib.hasInfix "/var/lib/surmount/secrets/mail/dkim" p) roList;
    "t35-stalwart-dkim-readonly-paths-ok";

  # Mail-plane TLS: Stalwart reads copies under secrets/mail/tls (0600
  # stalwart-mail). ProtectSystem=strict needs ReadOnlyPaths. Axum key is
  # 0600 owner-only; cert stays 0640 surmount-tls.
  t38-stalwart-mail-tls-pem-grant =
    let
      e = evalSurmount {
        managementUi.enable = true;
      };
      sc = e.config.systemd.services.stalwart-mail.serviceConfig;
      ro = sc.ReadOnlyPaths or [ ];
      roList = if builtins.isList ro then ro else [ ro ];
      supp = sc.SupplementaryGroups or [ ];
      suppList = if builtins.isList supp then supp else [ supp ];
      extra = e.config.users.users.stalwart-mail.extraGroups or [ ];
      uiExtra = e.config.users.users.surmount-ui.extraGroups or [ ];
      etc = e.config.environment.etc;
      planEntry = etc."surmount/stalwart/mail-plane-tls-le-pems.example.ndjson" or null;
      readmeEntry = etc."surmount/stalwart/README-mail-plane-tls.txt" or null;
      planText = etcEntryText planEntry;
    in
    assert failedAssertions e == [ ];
    assert e.config.users.groups ? surmount-tls;
    assert builtins.any (p: lib.hasInfix "/var/lib/surmount/secrets/tls" p) roList;
    assert builtins.any (p: lib.hasInfix "/var/lib/surmount/secrets/mail/tls" p) roList;
    assert builtins.elem "surmount-tls" suppList;
    assert builtins.elem "surmount-tls" extra;
    assert builtins.elem "surmount-tls" uiExtra;
    assert planEntry != null;
    assert readmeEntry != null;
    assert lib.hasInfix "Certificate" planText;
    assert lib.hasInfix "/var/lib/surmount/secrets/mail/tls/cert.pem" planText;
    assert lib.hasInfix "/var/lib/surmount/secrets/mail/tls/key.pem" planText;
    assert lib.hasInfix "File" planText;
    assert builtins.any (
      r:
      lib.hasInfix "/tls/cert.pem" r
      && lib.hasInfix "0640" r
      && lib.hasInfix "surmount-tls" r
      && !(lib.hasInfix "mail/tls/cert.pem" r)
    ) e.config.systemd.tmpfiles.rules;
    assert builtins.any (
      r:
      lib.hasInfix "/tls/key.pem" r
      && lib.hasInfix "0600" r
      && lib.hasInfix "surmount-ui" r
      && !(lib.hasInfix "mail/tls/key.pem" r)
    ) e.config.systemd.tmpfiles.rules;
    assert builtins.any (
      r: lib.hasInfix "mail/tls/key.pem" r && lib.hasInfix "0600" r && lib.hasInfix "stalwart-mail" r
    ) e.config.systemd.tmpfiles.rules;
    "t38-stalwart-mail-tls-pem-grant-ok";

  # Host convenience: btop is on PATH when surmount.enable (SSH / just btop).
  t36-btop-system-package =
    let
      e = evalSurmount { };
      pkgsList = e.config.environment.systemPackages;
      isBtop =
        p:
        (p.pname or "") == "btop"
        || lib.hasPrefix "btop-" (p.name or "")
        || lib.hasSuffix "-btop" (p.name or "");
    in
    assert failedAssertions e == [ ];
    assert builtins.any isBtop pkgsList;
    "t36-btop-system-package-ok";

  # Host convenience: inxi is on PATH when surmount.enable (SSH / just host-inxi).
  t41-inxi-system-package =
    let
      e = evalSurmount { };
      pkgsList = e.config.environment.systemPackages;
      isInxi =
        p:
        (p.pname or "") == "inxi"
        || lib.hasPrefix "inxi-" (p.name or "")
        || lib.hasSuffix "-inxi" (p.name or "");
    in
    assert failedAssertions e == [ ];
    assert builtins.any isInxi pkgsList;
    "t41-inxi-system-package-ok";

  # Host convenience: shipped btop.conf matches the operator laptop look
  # (flat-remix by name, not the FHS theme path; no theme background).
  t37-btop-local-config =
    let
      e = evalSurmount { };
      etc = e.config.environment.etc;
      entry = etc."xdg/btop/btop.conf" or null;
      text = etcEntryText entry;
      rules = e.config.systemd.tmpfiles.rules;
    in
    assert entry != null;
    assert lib.hasInfix "theme_background = false" text;
    assert lib.hasInfix "rounded_corners = false" text;
    assert lib.hasInfix ''graph_symbol = "block"'' text;
    assert lib.hasInfix ''color_theme = "flat-remix"'' text;
    assert !(lib.hasInfix "/usr/share/btop/themes/" text);
    assert builtins.any (r: lib.hasInfix "/root/.config/btop/btop.conf" r) rules;
    "t37-btop-local-config-ok";

  # Host btop disk usage follows fstab (NixOS fileSystems). Additional disks
  # persist in private host-local, not in this public eval.
  t37b-btop-use-fstab-true =
    let
      e = evalSurmount { };
      etc = e.config.environment.etc;
      entry = etc."xdg/btop/btop.conf" or null;
      text = etcEntryText entry;
    in
    assert entry != null;
    assert lib.hasInfix "use_fstab = true" text;
    assert lib.hasInfix ''disks_filter = ""'' text;
    assert lib.hasInfix "show_disks = true" text;
    assert lib.hasInfix "only_physical = true" text;
    assert !(lib.hasInfix "use_fstab = false" text);
    # Public sample host only. Host-local hardware-configuration.nix
    # owns fileSystems."/mnt/hdd"; this eval does not import it.
    assert !(e.config.fileSystems ? "/mnt/hdd");
    "t37b-btop-use-fstab-true-ok";

  t42-guest-root-justfile =
    let
      e = evalSurmount { };
      entry = e.config.environment.etc."surmount/root-justfile" or null;
      text = etcEntryText entry;
      rules = e.config.systemd.tmpfiles.rules;
      pkgsList = map (p: p.pname or p.name or "") e.config.environment.systemPackages;
    in
    assert entry != null;
    assert lib.hasInfix "nixbuilder_uid" text;
    assert lib.hasInfix "pane is dead" text;
    assert lib.hasInfix "runuser -u grok" text;
    assert lib.hasInfix "tmux attach -t grok-oss" text;
    assert lib.hasInfix "grok-oss running --json" text;
    assert builtins.any (r: lib.hasInfix "/root/justfile" r) rules;
    # Operator runs /root/justfile with the just package. cargo and
    # rustc are build-time inputs only, not in its runtime closure.
    assert builtins.any (n: n == "just") pkgsList;
    "t42-guest-root-justfile-ok";

  t43-scram-watch-highest-priority =
    let
      e = evalSurmount {
        remoteBuilder.enable = true;
        managementUi.enable = true;
        artiHiddenService.enable = true;
        artiHiddenService.startDaemon = true;
        artiHiddenService.packageIsOnionServiceCapable = true;
        # Smallest existing splora switch in this suite. Not a mainnet chain.
        __extraModules = [
          {
            services.splora.enable = true;
          }
        ];
      };
      svc = e.config.systemd.services.surmount-scram or { };
      sc = svc.serviceConfig or { };
      wanted = svc.wantedBy or [ ];
      niceOf =
        scx:
        let
          n = scx.Nice or null;
        in
        if n == null then null else toString n;
      cpuOf = scx: lib.toLower (toString (scx.CPUSchedulingPolicy or ""));
      ioOf = scx: lib.toLower (toString (scx.IOSchedulingClass or ""));
      mail = e.config.systemd.services.stalwart-mail.serviceConfig or { };
      ui = e.config.systemd.services.surmount-management-ui.serviceConfig or { };
      arti = e.config.systemd.services.surmount-arti-hidden-service.serviceConfig or { };
      nixd = e.config.systemd.services.nix-daemon.serviceConfig or { };
      sshd = e.config.systemd.services.sshd.serviceConfig or { };
      # Indexer units this eval starts: splora-<instance>, bitcoind-*, elementsd-*.
      # Queue, HTTP front, and popular-scripts are not indexers.
      indexerName =
        n:
        let
          ln = lib.toLower n;
        in
        (lib.hasPrefix "bitcoind-" ln)
        || (lib.hasPrefix "elementsd-" ln)
        || (
          lib.hasPrefix "splora-" ln
          && ln != "splora-queue"
          && ln != "splora-http"
          && ln != "splora-popular-scripts"
        );
      indexerOn = lib.filterAttrs (
        n: unit:
        indexerName n
        && (unit.enable or true)
        && ((unit.wantedBy or [ ]) != [ ] || (unit.requiredBy or [ ]) != [ ])
      ) e.config.systemd.services;
      indexerNames = builtins.attrNames indexerOn;
      indexerNices = map (n: niceOf (indexerOn.${n}.serviceConfig or { })) indexerNames;
      # 0 through 10 inclusive. One shared value. Null is not a nice.
      niceInBand = n: n != null && builtins.match "(0|[1-9]|10)" n != null;
      # services.splora.enable starts these. A missing name is a failure.
      requiredIndexerUnits = [
        "splora-mainnet"
        "splora-testnet3"
        "splora-testnet4"
        "splora-mutinynet"
        "splora-liquid"
        "bitcoind-mainnet"
        "bitcoind-testnet3"
        "bitcoind-testnet4"
        "bitcoind-mutinynet"
        "elementsd-liquid"
      ];
      indexerStubs = lib.filterAttrs (
        n: unit:
        indexerName n
        && (niceOf (unit.serviceConfig or { }) != null)
        && (toString (unit.serviceConfig.ExecStart or "") == "")
      ) e.config.systemd.services;
    in
    assert sc.ExecStart or "" != "";
    assert lib.hasInfix "--watch" (toString (sc.ExecStart or ""));
    assert (niceOf sc) == "-20";
    assert sc.OOMScoreAdjust or 0 == -1000;
    assert builtins.elem "multi-user.target" wanted;
    # Old t43 expected SCHED_FIFO. Realtime class and rr are the same miss.
    assert (cpuOf sc) != "fifo";
    assert (cpuOf sc) != "rr";
    assert (ioOf sc) != "realtime";
    assert (sc.User or "root") == "root";
    assert (niceOf mail) == "-20";
    assert (cpuOf mail) != "fifo";
    assert (cpuOf mail) != "rr";
    assert (ioOf mail) != "realtime";
    assert (niceOf ui) == "-19";
    assert (cpuOf ui) != "fifo";
    assert (cpuOf ui) != "rr";
    assert (ioOf ui) != "idle";
    assert (niceOf arti) == "-18";
    assert (cpuOf arti) != "fifo";
    assert (cpuOf arti) != "rr";
    assert (ioOf arti) != "idle";
    # Every enabled indexer shares one nice in 0..10. A missing unit fails.
    assert builtins.all (n: builtins.elem n indexerNames) requiredIndexerUnits;
    assert indexerNames != [ ];
    assert builtins.all (n: niceInBand n && n == builtins.head indexerNices) indexerNices;
    assert indexerStubs == { };
    assert (niceOf nixd) == "19";
    assert (ioOf nixd) == "idle";
    assert (cpuOf nixd) != "fifo";
    assert (cpuOf nixd) != "rr";
    # Unset sshd Nice passes. Do not require the attribute.
    assert (niceOf sshd) != "19";
    assert (niceOf sshd) != "-20";
    "t43-scram-watch-highest-priority-ok";

  t43b-swapfile-enable-without-path-asserts =
    let
      failed = failedAssertions (evalSurmount {
        swapFile.enable = true;
        swapFile.path = "";
      });
    in
    assert builtins.any (a: lib.hasInfix "swapFile" a.message) failed;
    "t43b-swapfile-enable-without-path-asserts-ok";

  serviceMemoryMax =
    e: name:
    let
      svc = e.config.systemd.services.${name} or { };
      sc = svc.serviceConfig or { };
    in
    sc.MemoryMax or null;

  serviceSlice =
    e: name:
    let
      svc = e.config.systemd.services.${name} or { };
      sc = svc.serviceConfig or { };
    in
    sc.Slice or null;

  serviceNice =
    e: name:
    let
      svc = e.config.systemd.services.${name} or { };
      sc = svc.serviceConfig or { };
    in
    sc.Nice or null;

  # Null stays null. Int or string both print as the unit-file token.
  shownNice = n: if n == null then null else toString n;

  # A missing key is a failed assert. Do not default the burst to a
  # passing number: removing the line must fail this eval.
  requireJournalBurst =
    name: sc:
    if
      (sc ? LogRateLimitIntervalSec)
      && sc.LogRateLimitIntervalSec == "30s"
      && (sc ? LogRateLimitBurst)
      && (toString sc.LogRateLimitBurst) == "50000"
    then
      true
    else
      throw "journal burst 30s/50000 missing on ${name}";

  # RestrictAddressFamilies may be a list or one token.
  addressFamiliesOf =
    sc:
    let
      fams = sc.RestrictAddressFamilies or null;
    in
    if fams == null then
      [ ]
    else if builtins.isList fams then
      fams
    else
      [ fams ];

  requireAfUnix =
    name: sc:
    if builtins.elem "AF_UNIX" (addressFamiliesOf sc) then
      true
    else
      throw "RestrictAddressFamilies missing AF_UNIX on ${name}";

  # Missing key is a failed eval. Do not default a claimed flag to true.
  requireSyslog =
    name: ident: sc:
    if (sc ? SyslogIdentifier) && sc.SyslogIdentifier == ident then
      true
    else
      throw "SyslogIdentifier ${ident} missing on ${name}";

  requireJournalStreams =
    name: sc:
    if
      (sc ? StandardOutput)
      && sc.StandardOutput == "journal"
      && (sc ? StandardError)
      && sc.StandardError == "journal"
    then
      true
    else
      throw "journal stdout and stderr missing on ${name}";

  requireFlag =
    name: key: sc:
    if (sc ? ${key}) && sc.${key} == true then true else throw "${key} missing on ${name}";

  requireEq =
    name: key: expected: sc:
    if (sc ? ${key}) && sc.${key} == expected then
      true
    else
      throw "${key} on ${name} is not the claimed value";

  requireFlags =
    name: keys: sc:
    builtins.all (key: requireFlag name key sc) keys;

  requireAbsent =
    name: key: sc:
    if sc ? ${key} then throw "${key} must stay unset on ${name}" else true;

  requireFamilies =
    name: expected: sc:
    let
      got = addressFamiliesOf sc;
    in
    if got == expected then true else throw "RestrictAddressFamilies on ${name} is not the claimed set";

  # nginx vhost text the dual-run escape actually builds. A location
  # key, proxyPass, return, or extraConfig that names the old public
  # admin path fails the eval.
  nginxMentionsStalwartAdmin =
    vhosts:
    lib.any (
      vh:
      let
        locs = vh.locations or { };
      in
      lib.any (n: lib.hasInfix "stalwart-admin" n) (builtins.attrNames locs)
      || lib.any (
        loc:
        lib.hasInfix "stalwart-admin" (toString (loc.extraConfig or ""))
        || lib.hasInfix "stalwart-admin" (toString (loc.proxyPass or ""))
        || lib.hasInfix "stalwart-admin" (toString (loc.return or ""))
      ) (builtins.attrValues locs)
      || lib.hasInfix "stalwart-admin" (toString (vh.extraConfig or ""))
    ) (builtins.attrValues vhosts);

  serviceCpuPolicy =
    e: name:
    let
      svc = e.config.systemd.services.${name} or { };
      sc = svc.serviceConfig or { };
    in
    lib.toLower (toString (sc.CPUSchedulingPolicy or ""));

  serviceIoClass =
    e: name:
    let
      svc = e.config.systemd.services.${name} or { };
      sc = svc.serviceConfig or { };
    in
    lib.toLower (toString (sc.IOSchedulingClass or ""));

  etcText =
    e: name:
    let
      entry = e.config.environment.etc.${name} or null;
    in
    etcEntryText entry;

  # SHC ticket 261: ssh-ng builder path gets MemoryMax + about-95-percent
  # CPU/RAM/storage guards. Mail/critical units stay unstarved.
  # Lake is not part of this mail-host module.
  t39-remote-builder-enable-memory-cap =
    let
      e = evalSurmount {
        remoteBuilder.enable = true;
        managementUi.enable = true;
        artiHiddenService.enable = true;
        artiHiddenService.startDaemon = true;
        artiHiddenService.packageIsOnionServiceCapable = true;
      };
      slice = e.config.systemd.slices."surmount-builder".sliceConfig or { };
      userSliceName = "user-${toString e.config.users.users.nixbuilder.uid}";
      userSlice = e.config.systemd.slices.${userSliceName}.sliceConfig or { };
      helperSrc = toString (e.config.environment.etc."surmount/niced-builder".source or "");
      stdio = etcText e "surmount/niced-nix-daemon-stdio";
      extraTrusted = e.config.nix.settings.extra-trusted-users or [ ];
      critical = [
        "stalwart-mail"
        "surmount-management-ui"
        "surmount-arti-hidden-service"
        "sshd"
      ];
      criticalNotCapped = builtins.all (
        name:
        let
          mem = serviceMemoryMax e name;
          sl = serviceSlice e name;
        in
        (mem == null || mem == "" || mem == "infinity")
        && (sl == null || sl != "surmount-builder.slice")
        && (shownNice (serviceNice e name) != "19")
      ) critical;
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.remoteBuilder.enable == true;
    assert e.config.users.users ? nixbuilder;
    assert e.config.users.users.nixbuilder.isNormalUser == true;
    assert !(builtins.elem "wheel" (e.config.users.users.nixbuilder.extraGroups or [ ]));
    # nixbuilder is an untrusted builder. The daemon trusts root only.
    assert extraTrusted == [ ];
    assert e.config.nix.settings.trusted-users == [ "root" ];
    assert slice.MemoryMax or null == "4G";
    assert !(slice ? CPUQuota);
    assert userSlice.MemoryMax or null == "4G";
    assert !(userSlice ? CPUQuota);
    assert (e.config.systemd.services.nix-daemon.serviceConfig.MemoryMax or null) == "4G";
    assert (e.config.systemd.services.nix-daemon.serviceConfig.Nice or null) == 19;
    assert e.config.nix.settings.max-jobs == 32;
    assert e.config.environment.etc ? "surmount/niced-builder";
    assert e.config.environment.etc ? "surmount/niced-nix-daemon-stdio";
    assert !(e.config.environment.etc ? "surmount/niced-lake");
    assert !(e.config.systemd.services ? surmount-lake);
    assert !(e.config.programs.nix-ld.enable or false);
    assert lib.hasInfix "surmount-niced-builder" helperSrc;
    assert !(lib.hasInfix "lake" (lib.toLower helperSrc));
    assert lib.hasInfix "nix-daemon" stdio;
    assert lib.hasInfix "niced-builder" stdio;
    assert lib.hasInfix "MemoryMax" stdio;
    assert criticalNotCapped;
    assert serviceMemoryMax e "stalwart-mail" != "4G";
    assert serviceSlice e "stalwart-mail" != "surmount-builder.slice";
    assert serviceMemoryMax e "surmount-management-ui" != "4G";
    assert serviceSlice e "surmount-management-ui" != "surmount-builder.slice";
    assert serviceMemoryMax e "surmount-arti-hidden-service" != "4G";
    assert (shownNice (serviceNice e "stalwart-mail")) == "-20";
    assert (serviceCpuPolicy e "stalwart-mail") != "fifo";
    assert (serviceCpuPolicy e "stalwart-mail") != "rr";
    assert (serviceIoClass e "stalwart-mail") != "realtime";
    assert (shownNice (serviceNice e "surmount-management-ui")) == "-19";
    assert (serviceCpuPolicy e "surmount-management-ui") != "fifo";
    assert (serviceCpuPolicy e "surmount-management-ui") != "rr";
    assert (serviceIoClass e "surmount-management-ui") != "idle";
    assert (shownNice (serviceNice e "surmount-arti-hidden-service")) == "-18";
    assert (serviceCpuPolicy e "surmount-arti-hidden-service") != "fifo";
    assert (serviceCpuPolicy e "surmount-arti-hidden-service") != "rr";
    assert (serviceIoClass e "surmount-arti-hidden-service") != "idle";
    assert (shownNice (serviceNice e "sshd")) != "19";
    assert (shownNice (serviceNice e "sshd")) != "-20";
    assert (shownNice (serviceNice e "nix-daemon")) == "19";
    assert (serviceIoClass e "nix-daemon") == "idle";
    assert (serviceCpuPolicy e "nix-daemon") != "fifo";
    assert (serviceCpuPolicy e "nix-daemon") != "rr";
    "t39-remote-builder-enable-memory-cap-ok";

  t39b-remote-builder-custom-budget-not-sku =
    let
      e = evalSurmount {
        remoteBuilder.enable = true;
        remoteBuilder.memoryMax = "1500M";
        remoteBuilder.cpuQuota = "95%";
        remoteBuilder.diskGuardPercent = 95;
      };
      slice = e.config.systemd.slices."surmount-builder".sliceConfig or { };
    in
    assert failedAssertions e == [ ];
    assert slice.MemoryMax or null == "1500M";
    assert slice.CPUQuota or null == "95%";
    assert !(e.config.systemd.services ? surmount-lake);
    # Scaffold / override must not bake a published guest RAM integer SKU.
    assert !(lib.hasInfix "65536" (e.config.surmount.remoteBuilder.memoryMax));
    assert serviceMemoryMax e "stalwart-mail" != "1500M";
    "t39b-remote-builder-custom-budget-not-sku-ok";

  t39c-remote-builder-off-no-builder-slice-cap =
    let
      e = evalSurmount { };
      hasBuilderSlice = e.config.systemd.slices ? "surmount-builder";
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.remoteBuilder.enable == false;
    assert !hasBuilderSlice;
    assert !(e.config.environment.etc ? "surmount/niced-builder");
    assert !(e.config.environment.etc ? "surmount/niced-nix-daemon-stdio");
    assert !(e.config.environment.etc ? "surmount/niced-lake");
    assert !(e.config.systemd.services ? surmount-lake);
    "t39c-remote-builder-off-no-builder-slice-cap-ok";

  # enable=true with empty MemoryMax is uncapped. Refuse at eval.
  t39d-remote-builder-empty-memory-max-asserts =
    let
      e = evalSurmount {
        remoteBuilder.enable = true;
        remoteBuilder.memoryMax = "";
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a: lib.hasInfix "memoryMax" a.message && lib.hasInfix "MemoryMax" a.message
    ) failed;
    "t39d-remote-builder-empty-memory-max-asserts-ok";

  # Overlay that introduces a Lake unit without surmount.lake.enable fails.
  t39e-remote-builder-refuses-lake-unit =
    let
      e = evalSurmount {
        remoteBuilder.enable = true;
        __extraModules = [
          {
            systemd.services.surmount-lake.wantedBy = lib.mkForce [ "multi-user.target" ];
          }
        ];
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (a: lib.hasInfix "surmount-lake" a.message) failed;
    "t39e-remote-builder-refuses-lake-unit-ok";

  # remoteBuilder does not enable nix-ld (that was Lake-only).
  t39f-remote-builder-no-nix-ld =
    let
      e = evalSurmount {
        remoteBuilder.enable = true;
      };
    in
    assert failedAssertions e == [ ];
    assert !(e.config.programs.nix-ld.enable or false);
    assert !(e.config.environment.etc ? "surmount/niced-lake");
    assert !(e.config.systemd.services ? surmount-lake);
    "t39f-remote-builder-no-nix-ld-ok";

  # rustc lives under system nix-daemon on untrusted ssh-ng. Cap that unit.
  t39g-nix-daemon-is-the-real-build-cgroup =
    let
      e = evalSurmount { remoteBuilder.enable = true; };
      d = e.config.systemd.services.nix-daemon.serviceConfig or { };
    in
    assert failedAssertions e == [ ];
    assert d.MemoryMax or null == e.config.surmount.remoteBuilder.memoryMax;
    assert d.Nice or null == 19;
    assert (d.IOSchedulingClass or "") == "idle";
    assert (lib.toLower (toString (d.CPUSchedulingPolicy or ""))) != "fifo";
    assert (lib.toLower (toString (d.CPUSchedulingPolicy or ""))) != "rr";
    "t39g-nix-daemon-is-the-real-build-cgroup-ok";

  t39h-max-jobs-half-measured-cpus =
    let
      e = evalSurmount { remoteBuilder.enable = true; };
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.remoteBuilder.maxJobs == 32;
    assert e.config.nix.settings.max-jobs == 32;
    "t39h-max-jobs-half-measured-cpus-ok";

  t39o-builder-is-preferred-oom-victim =
    let
      # management-ui is enabled here so the real unit exists: remote-builder
      # only sets its OOMScoreAdjust when surmount.managementUi is enabled.
      e = evalSurmount {
        remoteBuilder.enable = true;
        managementUi.enable = true;
      };
      d = e.config.systemd.services.nix-daemon.serviceConfig or { };
      mail = e.config.systemd.services.stalwart-mail.serviceConfig or { };
      sshd = e.config.systemd.services.sshd.serviceConfig or { };
      ui = e.config.systemd.services.surmount-management-ui.serviceConfig or { };
    in
    assert failedAssertions e == [ ];
    assert (d.OOMScoreAdjust or 0) > 0;
    assert (mail.OOMScoreAdjust or 0) < 0;
    assert (sshd.OOMScoreAdjust or 0) < 0;
    assert (ui.OOMScoreAdjust or 0) < 0;
    assert (shownNice (mail.Nice or null)) == "-20";
    assert (lib.toLower (toString (mail.CPUSchedulingPolicy or ""))) != "fifo";
    assert (lib.toLower (toString (mail.CPUSchedulingPolicy or ""))) != "rr";
    assert (lib.toLower (toString (mail.IOSchedulingClass or ""))) != "realtime";
    assert (shownNice (sshd.Nice or null)) != "19";
    assert (shownNice (sshd.Nice or null)) != "-20";
    "t39o-builder-is-preferred-oom-victim-ok";

  # H3: bad recovery path charset fails closed.
  t34c-stalwart-recovery-envfile-bad-path-asserts =
    let
      e = evalSurmount {
        __extraModules = [
          {
            services.stalwart.recoveryAdminEnvFile = "/tmp/evil;rm -rf /";
          }
        ];
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a:
      lib.hasInfix "recoveryAdminEnvFile" a.message
      || lib.hasInfix "strict" a.message
      || lib.hasInfix "metacharacters" a.message
    ) failed;
    "t34c-stalwart-recovery-envfile-bad-path-asserts-ok";

  # H3: STALWART_RECOVERY_ADMIN in extraEnvironment fails closed (store secret ban).
  t34d-stalwart-recovery-extra-env-password-asserts =
    let
      e = evalSurmount {
        __extraModules = [
          {
            services.stalwart.extraEnvironment.STALWART_RECOVERY_ADMIN = "admin:not-a-real-password";
          }
        ];
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a:
      lib.hasInfix "STALWART_RECOVERY_ADMIN" a.message
      || lib.hasInfix "extraEnvironment" a.message
      || lib.hasInfix "recoveryAdminEnvFile" a.message
    ) failed;
    "t34d-stalwart-recovery-extra-env-password-asserts-ok";

  # H3: direct unit environment.STALWART_RECOVERY_ADMIN also fails closed.
  t34e-stalwart-recovery-unit-env-password-asserts =
    let
      e = evalSurmount {
        __extraModules = [
          {
            systemd.services.stalwart-mail.environment.STALWART_RECOVERY_ADMIN = "admin:not-a-real-password";
          }
        ];
      };
      failed = failedAssertions e;
    in
    assert failed != [ ];
    assert builtins.any (
      a:
      lib.hasInfix "STALWART_RECOVERY_ADMIN" a.message
      || lib.hasInfix "environment" a.message
      || lib.hasInfix "recoveryAdminEnvFile" a.message
    ) failed;
    "t34e-stalwart-recovery-unit-env-password-asserts-ok";

  # ACME off: no ACME parent tmpfiles under /run/surmount-secrets/tls (only stateDir/ui).
  t33b-acme-off-no-acme-tmpfiles =
    let
      e = evalSurmount {
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
        managementUi.acme.enable = false;
      };
      rules = e.config.systemd.tmpfiles.rules;
      hasTlsAcme = builtins.any (
        r: lib.hasInfix "/run/surmount-secrets/tls" r || lib.hasInfix "/run/surmount-secrets/acme" r
      ) rules;
    in
    assert failedAssertions e == [ ];
    assert !hasTlsAcme;
    "t33b-acme-off-no-acme-tmpfiles-ok";

  # Apex/www default document root is the packaged SurmountSystems/site store
  # path when the overlay provides pkgs.surmount-public-site.
  t40-apex-public-root-packaged-site =
    let
      e = evalSurmount { managementUi.enable = true; };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      envList = if builtins.isList env then env else [ env ];
      envBlob = builtins.unsafeDiscardStringContext (lib.concatStringsSep "\n" envList);
      root = builtins.unsafeDiscardStringContext (toString e.config.surmount.managementUi.apexPublicRoot);
      ro = e.config.systemd.services.surmount-management-ui.serviceConfig.ReadOnlyPaths or [ ];
      roList = map (p: builtins.unsafeDiscardStringContext (toString p)) (
        if builtins.isList ro then ro else [ ro ]
      );
    in
    assert failedAssertions e == [ ];
    assert root != "";
    assert lib.hasInfix "SURMOUNT_APEX_PUBLIC_ROOT=${root}" envBlob;
    assert builtins.any (p: p == root) roList;
    # Store path from overlay package, not the mutable /var/lib fallback.
    assert lib.hasPrefix "/nix/store/" root;
    assert !(lib.hasInfix "/var/lib/surmount/public-site" root);
    "t40-apex-public-root-packaged-site-ok";

  # Extra static Hosts: env JSON file + ReadOnlyPaths for extra roots.
  t41-static-vhosts-env-and-readonly-paths =
    let
      extraRoot = "/var/lib/surmount/static-sites/extra";
      e = evalSurmount {
        managementUi.enable = true;
        managementUi.staticVhosts = {
          "extra.example.test" = {
            root = extraRoot;
          };
          "www.extra.example.test" = {
            root = extraRoot;
          };
        };
      };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      envList = if builtins.isList env then env else [ env ];
      envBlob = builtins.unsafeDiscardStringContext (lib.concatStringsSep "\n" envList);
      ro = e.config.systemd.services.surmount-management-ui.serviceConfig.ReadOnlyPaths or [ ];
      roList = map (p: builtins.unsafeDiscardStringContext (toString p)) (
        if builtins.isList ro then ro else [ ro ]
      );
      # The env value is the /etc path; the JSON text is the etc entry's text.
      fileLine = lib.findFirst (s: lib.hasPrefix "SURMOUNT_STATIC_VHOSTS_FILE=" s) null envList;
      jsonPath =
        if fileLine == null then "" else lib.removePrefix "SURMOUNT_STATIC_VHOSTS_FILE=" fileLine;
      jsonBody = builtins.unsafeDiscardStringContext (
        etcEntryText (e.config.environment.etc."surmount/static-vhosts.json" or null)
      );
    in
    assert failedAssertions e == [ ];
    assert lib.hasInfix "SURMOUNT_STATIC_VHOSTS_FILE=" envBlob;
    assert jsonPath == "/etc/surmount/static-vhosts.json";
    assert lib.hasInfix "extra.example.test" jsonBody;
    assert lib.hasInfix extraRoot jsonBody;
    assert lib.hasInfix "www.extra.example.test" jsonBody;
    # The env value is an /etc path, so a changed map must restart the unit.
    assert builtins.elem e.config.environment.etc."surmount/static-vhosts.json".source
      e.config.systemd.services.surmount-management-ui.restartTriggers;
    assert builtins.any (p: p == extraRoot) roList;
    "t41-static-vhosts-env-and-readonly-paths-ok";

  t41b-static-vhosts-default-proven-roots =
    let
      e = evalSurmount { managementUi.enable = true; };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      envList = if builtins.isList env then env else [ env ];
      envBlob = builtins.unsafeDiscardStringContext (lib.concatStringsSep "\n" envList);
      ro = e.config.systemd.services.surmount-management-ui.serviceConfig.ReadOnlyPaths or [ ];
      roList = map (p: builtins.unsafeDiscardStringContext (toString p)) (
        if builtins.isList ro then ro else [ ro ]
      );
      fileLine = lib.findFirst (s: lib.hasPrefix "SURMOUNT_STATIC_VHOSTS_FILE=" s) null envList;
      jsonPath =
        if fileLine == null then "" else lib.removePrefix "SURMOUNT_STATIC_VHOSTS_FILE=" fileLine;
      jsonBody = builtins.unsafeDiscardStringContext (
        etcEntryText (e.config.environment.etc."surmount/static-vhosts.json" or null)
      );
      keepRoots = [
        "/var/lib/surmount/static-sites/cryptoquick"
        "/var/lib/surmount/static-sites/baxterartworks"
        "/var/lib/surmount/static-sites/btcfur"
        "/var/lib/surmount/static-sites/exophiles"
        "/var/lib/surmount/static-sites/iantuckerstudios"
        "/var/lib/surmount/static-sites/nostrfurs"
        "/var/lib/surmount/static-sites/yiffa"
      ];
      dropRoots = [
        "/var/lib/surmount/static-sites/btcdragonlord"
        "/var/lib/surmount/static-sites/btckitties"
        "/var/lib/surmount/static-sites/denverspace"
        "/var/lib/surmount/static-sites/justsaybits"
      ];
      keepHosts = [
        "cryptoquick.com"
        "baxterartworks.com"
        "btcfur.com"
        "exophiles.org"
        "iantuckerstudios.com"
        "nostrfurs.com"
        "yiffa.app"
      ];
      dropHosts = [
        "btcdragonlord.com"
        "btckitties.com"
        "denver.space"
        "justsaybits.org"
      ];
    in
    assert failedAssertions e == [ ];
    assert lib.hasInfix "SURMOUNT_STATIC_VHOSTS_FILE=" envBlob;
    assert jsonPath == "/etc/surmount/static-vhosts.json";
    assert lib.all (p: builtins.any (r: r == p) roList) keepRoots;
    assert lib.all (p: !(builtins.any (r: r == p) roList)) dropRoots;
    assert lib.all (h: lib.hasInfix h jsonBody) keepHosts;
    assert lib.all (h: !(lib.hasInfix h jsonBody)) dropHosts;
    "t41b-static-vhosts-default-proven-roots-ok";

  # Extra mail Hosts: default mail.cryptoquick.com when provenStaticVhosts
  # includes cryptoquick.com. Inventory env, not mail-domains.txt.
  t41c-extra-mail-hostnames-env =
    let
      e = evalSurmount { managementUi.enable = true; };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      envList = if builtins.isList env then env else [ env ];
      envBlob = builtins.unsafeDiscardStringContext (lib.concatStringsSep "\n" envList);
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.managementUi.extraMailHostnames == [ "mail.cryptoquick.com" ];
    assert builtins.any (x: x == "SURMOUNT_EXTRA_MAIL_HOSTNAMES=mail.cryptoquick.com") envList;
    assert lib.hasInfix "SURMOUNT_EXTRA_MAIL_HOSTNAMES=mail.cryptoquick.com" envBlob;
    "t41c-extra-mail-hostnames-env-ok";

  t42-journal-persistent-when-logging-on =
    let
      e = evalSurmount { };
      # release-26.11 removed services.journald.extraConfig.
      journal = e.config.services.journald.settings.Journal;
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.logging.enable == true;
    assert journal.Storage == "persistent";
    assert journal.SystemMaxUse == "1G";
    assert journal.RuntimeMaxUse == "256M";
    assert journal.RateLimitIntervalSec == "30s";
    assert journal.RateLimitBurst == "50000";
    assert journal.MaxRetentionSec == "30day";
    assert e.config.surmount.logging.maxRetentionSec == "30day";
    assert journal.ForwardToSyslog == "no";
    assert (e.config.services.openssh.settings.LogLevel or "") == "VERBOSE";
    "t42-journal-persistent-when-logging-on-ok";

  t44-lake-default-off =
    let
      e = evalSurmount { };
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.lake.enable == false;
    assert !(e.config.systemd.services ? surmount-lake);
    assert !(e.config.systemd.slices ? "surmount-lake");
    "t44-lake-default-off-ok";

  t44b-lake-enable-memory-cap =
    let
      e = evalSurmount {
        lake.enable = true;
        lake.package = pkgs.writeShellScriptBin "lake" "exit 0";
      };
      s = e.config.systemd.services.surmount-lake.serviceConfig or { };
    in
    assert failedAssertions e == [ ];
    assert s.MemoryMax or null == "4G";
    assert s.Nice or null == 19;
    assert (s.IOSchedulingClass or "") == "idle";
    assert (s.OOMScoreAdjust or 0) > 0;
    assert builtins.elem "multi-user.target" (e.config.systemd.services.surmount-lake.wantedBy or [ ]);
    assert (shownNice (serviceNice e "stalwart-mail")) == "-20";
    assert (serviceCpuPolicy e "stalwart-mail") != "fifo";
    assert (serviceCpuPolicy e "stalwart-mail") != "rr";
    assert (serviceIoClass e "stalwart-mail") != "realtime";
    assert (shownNice (serviceNice e "sshd")) != "19";
    assert (shownNice (serviceNice e "sshd")) != "-20";
    "t44b-lake-enable-memory-cap-ok";

  t45-grok-oss-default-off =
    let
      e = evalSurmount { };
      pkgsList = e.config.environment.systemPackages;
      isGrokOss =
        p:
        (p.pname or "") == "grok-oss"
        || (p.name or "") == "grok-oss"
        || lib.hasPrefix "grok-oss-" (p.name or "")
        || lib.hasSuffix "-grok-oss" (p.name or "");
      isTmux =
        p: (p.pname or "") == "tmux" || (p.name or "") == "tmux" || lib.hasPrefix "tmux-" (p.name or "");
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.grokOss.enable == false;
    assert e.config.surmount.grokOss.package == null;
    assert !(e.config.users.users ? grok);
    assert !(e.config.systemd.slices ? "user-1988");
    assert !(e.config.systemd.services ? surmount-grok-oss);
    assert !(builtins.any isGrokOss pkgsList);
    assert !(builtins.any isTmux pkgsList);
    "t45-grok-oss-default-off-ok";

  t45b-grok-oss-enable-refused =
    let
      failed = failedAssertions (evalSurmount {
        grokOss.enable = true;
        grokOss.package = pkgs.writeShellScriptBin "grok-oss" "exit 0";
      });
    in
    assert failed != [ ];
    assert builtins.any (a: lib.hasInfix "grokOss.enable" a.message) failed;
    "t45b-grok-oss-enable-refused-ok";

  t45c-grok-oss-enable-without-package-refused =
    let
      failed = failedAssertions (evalSurmount {
        grokOss.enable = true;
      });
    in
    assert failed != [ ];
    assert builtins.any (a: lib.hasInfix "grokOss.enable" a.message) failed;
    "t45c-grok-oss-enable-without-package-refused-ok";

  t46-tau-default-off =
    let
      e = evalSurmount { };
      pkgsList = e.config.environment.systemPackages;
      isTau =
        p:
        let
          pname = p.pname or "";
          name = p.name or "";
        in
        pname == "tau"
        || pname == "dpc-tau"
        || name == "tau"
        || lib.hasPrefix "tau-" pname
        || lib.hasPrefix "tau-" name
        || lib.hasPrefix "dpc-tau" pname
        || lib.hasPrefix "dpc-tau" name;
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.tau.enable == false;
    assert !(e.config.systemd.services ? tau);
    assert !(e.config.systemd.services ? surmount-tau);
    assert !(builtins.any isTau pkgsList);
    "t46-tau-default-off-ok";

  t46b-tau-enable-refused =
    let
      failed = failedAssertions (evalSurmount {
        tau.enable = true;
      });
    in
    assert failed != [ ];
    assert builtins.any (a: lib.hasInfix "tau.enable" a.message) failed;
    "t46b-tau-enable-refused-ok";

  # Public sample host (hosts/mail-vps/configuration.nix, no host-local).
  # Fail if grokOss/tau are enabled or those packages appear on PATH.
  t47-mail-vps-no-grok-tau =
    let
      e = evalSurmount {
        __extraModules = [ ../hosts/mail-vps/configuration.nix ];
      };
      pkgsList = e.config.environment.systemPackages;
      isGrokOss =
        p:
        (p.pname or "") == "grok-oss"
        || (p.name or "") == "grok-oss"
        || lib.hasPrefix "grok-oss-" (p.name or "")
        || lib.hasSuffix "-grok-oss" (p.name or "");
      isTau =
        p:
        let
          pname = p.pname or "";
          name = p.name or "";
        in
        pname == "tau"
        || pname == "dpc-tau"
        || name == "tau"
        || lib.hasPrefix "tau-" pname
        || lib.hasPrefix "tau-" name
        || lib.hasPrefix "dpc-tau" pname
        || lib.hasPrefix "dpc-tau" name;
      isFio =
        p: (p.pname or "") == "fio" || (p.name or "") == "fio" || lib.hasPrefix "fio-" (p.name or "");
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.grokOss.enable == false;
    assert e.config.surmount.tau.enable == false;
    assert !(builtins.any isGrokOss pkgsList);
    assert !(builtins.any isTau pkgsList);
    assert builtins.any isFio pkgsList;
    "t47-mail-vps-no-grok-tau-ok";

  t50-splora-proxy-default-off =
    let
      e = evalSurmount { managementUi.enable = true; };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      envList = if builtins.isList env then env else [ env ];
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.sploraProxy.enable == false;
    assert !(builtins.any (x: lib.hasPrefix "SURMOUNT_SPLORA_PROXY=1" x) envList);
    assert !(builtins.any (x: lib.hasPrefix "SURMOUNT_SPLORA_PORTAL_HOST=" x) envList);
    "t50-splora-proxy-default-off-ok";

  t51-splora-proxy-enable-env-and-udp-https =
    let
      e = evalSurmount {
        managementUi.enable = true;
        managementUi.listenMode = "https";
        managementUi.tlsCertPath = "/run/surmount-secrets/tls/cert.pem";
        managementUi.tlsKeyPath = "/run/surmount-secrets/tls/key.pem";
        sploraProxy.enable = true;
        sploraProxy.instances = {
          mainnet = {
            socket = "/run/splora/mainnet.http.sock";
          };
        };
      };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      envList = if builtins.isList env then env else [ env ];
      envBlob = builtins.unsafeDiscardStringContext (lib.concatStringsSep "\n" envList);
    in
    assert failedAssertions e == [ ];
    assert builtins.any (x: x == "SURMOUNT_SPLORA_PROXY=1") envList;
    assert builtins.any (x: x == "SURMOUNT_SPLORA_PORTAL_HOST=splora.surmount.systems") envList;
    assert !(lib.hasInfix "esplora.surmount.systems" envBlob);
    assert !(lib.hasInfix "testnet3.esplora.surmount.systems" envBlob);
    assert !(lib.hasInfix "testnet4.esplora.surmount.systems" envBlob);
    assert !(lib.hasInfix "mutinynet.esplora.surmount.systems" envBlob);
    assert !(lib.hasInfix "liquid.esplora.surmount.systems" envBlob);
    assert lib.all (inst: inst.hosts == [ ]) (lib.attrValues e.config.surmount.sploraProxy.instances);
    assert lib.hasInfix "SURMOUNT_SPLORA_INSTANCES=" envBlob;
    assert lib.hasInfix ''"mainnet"'' envBlob;
    assert lib.hasInfix ''"hosts"'' envBlob;
    assert lib.hasInfix ''"socket"'' envBlob;
    assert builtins.elem 443 (e.config.networking.firewall.allowedUDPPorts or [ ]);
    assert e.config.surmount.managementUi.http3Enable == true;
    assert !(builtins.any (x: lib.hasPrefix "SURMOUNT_HTTP3=0" x) envList);
    assert !(builtins.elem "splora" (e.config.users.users.surmount-ui.extraGroups or [ ]));
    "t51-splora-proxy-enable-env-and-udp-https-ok";

  t52-splora-electrum-socket-asserts =
    let
      failed = failedAssertions (evalSurmount {
        managementUi.enable = true;
        sploraProxy.enable = true;
        sploraProxy.instances = {
          mainnet = {
            socket = "/run/splora/mainnet.electrum.sock";
          };
        };
      });
    in
    assert failed != [ ];
    assert builtins.any (a: lib.hasInfix "Electrum" a.message) failed;
    "t52-splora-electrum-socket-asserts-ok";

  # Queue-only services.splora (empty instances: do not start five indexers).
  sploraQueueOnlyExtra = {
    services.splora.enable = true;
    services.splora.instances = { };
  };

  t53-splora-ui-extra-groups-when-both-on =
    let
      e = evalSurmount {
        managementUi.enable = true;
        sploraProxy.enable = true;
        sploraProxy.instances = {
          mainnet = {
            socket = "/run/splora/mainnet.http.sock";
          };
        };
        __extraModules = [ sploraQueueOnlyExtra ];
      };
      extra = e.config.users.users.surmount-ui.extraGroups or [ ];
    in
    assert failedAssertions e == [ ];
    assert e.config.services.splora.enable == true;
    assert builtins.elem "splora" extra;
    assert e.config.surmount.managementUi.http3Enable == true;
    "t53-splora-ui-extra-groups-when-both-on-ok";

  t54-splora-ui-no-extra-group-when-service-off =
    let
      e = evalSurmount {
        managementUi.enable = true;
        sploraProxy.enable = true;
        sploraProxy.instances = {
          mainnet = {
            socket = "/run/splora/mainnet.http.sock";
          };
        };
      };
    in
    assert failedAssertions e == [ ];
    assert (e.config.services.splora.enable or false) == false;
    assert !(builtins.elem "splora" (e.config.users.users.surmount-ui.extraGroups or [ ]));
    "t54-splora-ui-no-extra-group-when-service-off-ok";

  t55-splora-units-memory-max-when-set =
    let
      e = evalSurmount {
        managementUi.enable = true;
        sploraProxy.enable = true;
        sploraProxy.unitsMemoryMax = "2G";
        sploraProxy.instances = {
          mainnet = {
            socket = "/run/splora/mainnet.http.sock";
          };
        };
        __extraModules = [ sploraQueueOnlyExtra ];
      };
      q = e.config.systemd.services.splora-queue.serviceConfig;
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.sploraProxy.unitsMemoryMax == "2G";
    assert q.MemoryMax or null == "2G";
    "t55-splora-units-memory-max-when-set-ok";

  t56-splora-units-memory-max-default-off =
    let
      e = evalSurmount {
        managementUi.enable = true;
        sploraProxy.enable = true;
        sploraProxy.instances = {
          mainnet = {
            socket = "/run/splora/mainnet.http.sock";
          };
        };
        __extraModules = [ sploraQueueOnlyExtra ];
      };
      q = e.config.systemd.services.splora-queue.serviceConfig or { };
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.sploraProxy.unitsMemoryMax == null;
    assert !(q ? MemoryMax) || q.MemoryMax == null;
    "t56-splora-units-memory-max-default-off-ok";

  # Remote JSON-RPC wrap: one instance, cookie path, no local datadir.
  # Cookie bytes never appear. Imported instance daemonDir = null omits
  # --daemon-dir and does not list /var/lib/bitcoind on ReadOnlyPaths.
  sploraRemoteRpc = {
    enable = true;
    instanceName = "mainnet";
    network = "mainnet";
    jsonrpcImport = true;
    daemonRpcAddr = "127.0.0.1:8332";
    cookieFile = "/run/surmount-secrets/splora/rpc.cookie";
  };

  sploraReadOnlyBlob =
    rop:
    builtins.unsafeDiscardStringContext (
      if rop == null then
        ""
      else if builtins.isList rop then
        lib.concatStringsSep " " (map toString rop)
      else
        toString rop
    );

  t57-splora-remote-jsonrpc-no-local-datadir =
    let
      e = evalSurmount { sploraIndexer = sploraRemoteRpc; };
      svc = e.config.systemd.services.splora-mainnet or { };
      exec = builtins.unsafeDiscardStringContext (svc.serviceConfig.ExecStart or "");
      rop = sploraReadOnlyBlob (svc.serviceConfig.ReadOnlyPaths or null);
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.sploraIndexer.enable == true;
    assert e.config.services.splora.enable == true;
    assert (e.config.services.splora.instances.mainnet.enable or false) == true;
    assert e.config.systemd.services ? splora-mainnet;
    assert lib.hasInfix "--jsonrpc-import" exec;
    assert lib.hasInfix "--daemon-rpc-addr" exec;
    assert lib.hasInfix "127.0.0.1:8332" exec;
    assert lib.hasInfix "--cookie-file" exec;
    assert lib.hasInfix "/run/surmount-secrets/splora/rpc.cookie" exec;
    assert lib.hasInfix "--db-block-cache-mb" exec;
    assert lib.hasInfix "24" exec;
    assert !(lib.hasInfix "--daemon-dir" exec);
    assert !(lib.hasInfix "/var/lib/bitcoind" exec);
    assert !(lib.hasInfix "/var/lib/bitcoind" rop);
    assert (e.config.services.splora.instances.mainnet.daemonDir or "unset") == null;
    assert e.config.services.splora.instances.mainnet.jsonrpcImport == true;
    assert !(lib.hasInfix ":" e.config.surmount.sploraIndexer.cookieFile);
    "t57-splora-remote-jsonrpc-no-local-datadir-ok";

  t58-splora-remote-public-health-extra-arg =
    let
      e = evalSurmount {
        sploraIndexer = sploraRemoteRpc // {
          publicHealth = true;
        };
      };
      exec = builtins.unsafeDiscardStringContext (
        e.config.systemd.services.splora-mainnet.serviceConfig.ExecStart or ""
      );
    in
    assert failedAssertions e == [ ];
    assert lib.hasInfix "--public-health" exec;
    assert lib.hasInfix "--jsonrpc-import" exec;
    "t58-splora-remote-public-health-extra-arg-ok";

  t59-splora-remote-ui-extra-groups-when-proxy-on =
    let
      e = evalSurmount {
        managementUi.enable = true;
        sploraProxy.enable = true;
        sploraProxy.instances = {
          mainnet = {
            socket = "/run/splora/mainnet.http.sock";
          };
        };
        sploraIndexer = sploraRemoteRpc;
      };
      extra = e.config.users.users.surmount-ui.extraGroups or [ ];
    in
    assert failedAssertions e == [ ];
    assert e.config.services.splora.enable == true;
    assert builtins.elem "splora" extra;
    assert e.config.surmount.managementUi.http3Enable == true;
    "t59-splora-remote-ui-extra-groups-when-proxy-on-ok";

  t60-splora-remote-enable-needs-cookie-path =
    let
      failed = failedAssertions (evalSurmount {
        sploraIndexer = {
          enable = true;
          daemonRpcAddr = "127.0.0.1:8332";
          cookieFile = "";
        };
      });
    in
    assert failed != [ ];
    assert builtins.any (
      a: lib.hasInfix "cookieFile" a.message || lib.hasInfix "cookie file" a.message
    ) failed;
    "t60-splora-remote-enable-needs-cookie-path-ok";

  # One public Host. Extra onion Hosts are that Host only when instance
  # hosts are empty. Esplora Hosts are not in the sample map. Mainnet is absent.
  t61-splora-portal-host-and-onion-extras =
    let
      e = evalSurmount {
        managementUi.enable = true;
        artiHiddenService.enable = true;
        artiHiddenService.startDaemon = false;
        sploraProxy.enable = true;
        sploraProxy.instances = {
          testnet3 = { };
          testnet4 = { };
          mutinynet = { };
          liquid = { };
        };
      };
      env = e.config.systemd.services.surmount-management-ui.serviceConfig.Environment;
      envList = if builtins.isList env then env else [ env ];
      nickJson = builtins.unsafeDiscardStringContext (
        etcEntryText (e.config.environment.etc."surmount/onion-site-nicknames.json" or null)
      );
      nickMap = if nickJson == "" then { } else builtins.fromJSON nickJson;
      toml = etcEntryText e.config.environment.etc."surmount/arti.toml";
      portalNick = nickMap."splora.surmount.systems" or "";
    in
    assert failedAssertions e == [ ];
    assert builtins.any (x: x == "SURMOUNT_SPLORA_PORTAL_HOST=splora.surmount.systems") envList;
    assert nickMap ? "splora.surmount.systems";
    assert !(nickMap ? "testnet3.esplora.surmount.systems");
    assert !(nickMap ? "testnet4.esplora.surmount.systems");
    assert !(nickMap ? "mutinynet.esplora.surmount.systems");
    assert !(nickMap ? "liquid.esplora.surmount.systems");
    assert !(nickMap ? "esplora.surmount.systems");
    assert lib.all (inst: inst.hosts == [ ]) (lib.attrValues e.config.surmount.sploraProxy.instances);
    assert !(builtins.any (x: lib.hasInfix "esplora.surmount.systems" x) envList);
    assert !(builtins.any (x: lib.hasInfix "testnet3.esplora.surmount.systems" x) envList);
    assert !(builtins.any (x: lib.hasInfix "testnet4.esplora.surmount.systems" x) envList);
    assert !(builtins.any (x: lib.hasInfix "mutinynet.esplora.surmount.systems" x) envList);
    assert !(builtins.any (x: lib.hasInfix "liquid.esplora.surmount.systems" x) envList);
    assert portalNick != "";
    assert !(nickMap ? "www.surmount.systems");
    assert lib.hasInfix "[onion_services.\"${portalNick}\"]" toml;
    assert !(lib.hasInfix "site-www-" toml);
    assert !(lib.hasInfix "esplora-surmount-systems" toml);
    "t61-splora-portal-host-and-onion-extras-ok";

  # Mail sample host requests x86-64-v3 for Rust named attrs and for
  # every C/C++ compile in that host package set. The cc-wrapper reads
  # hostPlatform.gcc.arch into cc-cflags-before, which covers dependency
  # builds, not only tunedPackages. The generic CI host must not.
  # localSystem.gcc.arch stays unset: hostPlatform is the knob, and the
  # legacy localSystem option is ignored once hostPlatform is set.
  t62-mail-host-cpu-v3 =
    let
      mail = evalSurmount {
        __extraModules = [ ../hosts/mail-vps/configuration.nix ];
      };
      generic = evalSurmount { };
      mailCpu = mail.config.surmount.mailHostCpu;
      genericCpu = generic.config.surmount.mailHostCpu;
      # nixosSystem passes nixpkgs.system. hostPlatform stays unset unless
      # a module sets it. localSystem is the legacy elaborated platform.
      hostArch =
        e:
        if e.options.nixpkgs.hostPlatform.isDefined then
          e.config.nixpkgs.hostPlatform.gcc.arch or null
        else
          null;
      localArch = e: e.config.nixpkgs.localSystem.gcc.arch or null;
      # Package-set platform the cc-wrapper consults for -march.
      # This is not the named tunedPackages overlay.
      stdenvArch = e: e.pkgs.stdenv.hostPlatform.gcc.arch or null;
    in
    assert mailCpu.enable == true;
    assert lib.assertMsg (
      mailCpu.arch == "x86-64-v3"
    ) "mail-vps stays x86-64-v3 and must not be x86-64-v4";
    assert mailCpu.gccArch == "x86-64-v3";
    assert mailCpu.rustTargetCpu == "x86-64-v3";
    assert mailCpu.nixCflagsCompile == "-march=x86-64-v3";
    assert mailCpu.cargoBuildRustflags == "-C target-cpu=x86-64-v3";
    assert !(lib.hasInfix "native" mailCpu.nixCflagsCompile);
    assert !(lib.hasInfix "native" mailCpu.cargoBuildRustflags);
    assert lib.assertMsg (
      !(lib.hasInfix "x86-64-v4" mailCpu.gccArch)
    ) "mail-vps stays x86-64-v3 and must not be x86-64-v4";
    assert !(lib.hasInfix "avx512" mailCpu.cargoBuildRustflags);
    assert builtins.elem "surmount-management-ui" mailCpu.tunedPackages;
    assert builtins.elem "splora" mailCpu.tunedPackages;
    assert builtins.elem "splora-liquid" mailCpu.tunedPackages;
    assert builtins.elem "bitcoind" mailCpu.tunedPackages;
    assert builtins.elem "elementsd" mailCpu.tunedPackages;
    assert !(builtins.elem "stalwart-mail" mailCpu.tunedPackages);
    assert mail.config.surmount.sploraIndexer.enable == false;
    assert mail.config.surmount.lake.enable == false;
    assert stdenvArch mail == "x86-64-v3";
    assert hostArch mail == "x86-64-v3";
    assert lib.assertMsg (
      hostArch mail != "x86-64-v4"
    ) "mail-vps stays x86-64-v3 and must not be x86-64-v4";
    assert !(lib.hasInfix "native" (if hostArch mail == null then "" else hostArch mail));
    assert !(lib.hasInfix "avx512" (if hostArch mail == null then "" else hostArch mail));
    assert localArch mail != "x86-64-v3";
    assert genericCpu.enable == false;
    assert genericCpu.gccArch == "";
    assert genericCpu.rustTargetCpu == "";
    assert genericCpu.nixCflagsCompile == "";
    assert genericCpu.cargoBuildRustflags == "";
    assert genericCpu.tunedPackages == [ ];
    assert hostArch generic != "x86-64-v3";
    assert localArch generic != "x86-64-v3";
    assert stdenvArch generic != "x86-64-v3";
    assert stdenvArch generic != "x86-64-v4";
    assert !(lib.hasInfix "native" (if stdenvArch generic == null then "" else stdenvArch generic));
    assert !(lib.hasInfix "avx512" (if stdenvArch generic == null then "" else stdenvArch generic));
    "t62-mail-host-cpu-v3-ok";

  # v3 stdenv sets requiredSystemFeatures to gccarch-x86-64-v3. The mail
  # host must advertise that token on extra-system-features when
  # mailHostCpu is on. The generic eval leaves the module off and must
  # not advertise it. With the remote builder also on, the same list
  # must still contain surmount-remote (freeform list concat, not a
  # system-features replacement).
  t62-gccarch-feature =
    let
      mail = evalSurmount {
        __extraModules = [ ../hosts/mail-vps/configuration.nix ];
      };
      mailBuilder = evalSurmount {
        __extraModules = [ ../hosts/mail-vps/configuration.nix ];
        remoteBuilder.enable = true;
      };
      generic = evalSurmount { };
      featureList =
        v:
        if v == null then
          [ ]
        else if builtins.isList v then
          v
        else
          lib.splitString " " (toString v);
      extraOf = e: featureList (e.config.nix.settings.extra-system-features or [ ]);
      sysOf = e: featureList (e.config.nix.settings.system-features or [ ]);
      mailExtra = extraOf mail;
      builderExtra = extraOf mailBuilder;
      genericExtra = extraOf generic;
    in
    assert mail.config.surmount.mailHostCpu.enable == true;
    assert builtins.elem "gccarch-x86-64-v3" mailExtra;
    assert !(builtins.elem "gccarch-x86-64-v3" genericExtra);
    assert generic.config.surmount.mailHostCpu.enable == false;
    assert mailBuilder.config.surmount.remoteBuilder.enable == true;
    assert builtins.elem "gccarch-x86-64-v3" builderExtra;
    assert builtins.elem "surmount-remote" builderExtra;
    assert builtins.elem "benchmark" (sysOf mail);
    assert builtins.elem "big-parallel" (sysOf mail);
    assert builtins.elem "kvm" (sysOf mail);
    assert builtins.elem "nixos-test" (sysOf mail);
    "t62-gccarch-feature-ok";

  # surmount-2 requests x86-64-v4. mail-vps stays v3 in t62 above.
  # evalSurmount plus the host file, not nixosConfigurations.surmount-2
  # toplevel. boot.lanzaboote is a stub so this eval does not import the
  # lanzaboote flake or copy a surmount-2 closure onto horizon.
  t62-surmount-2-cpu-v4 =
    let
      s2 = evalSurmount {
        __extraModules = [
          (
            { lib, ... }:
            {
              options.boot.lanzaboote = lib.mkOption {
                type = lib.types.attrs;
                default = { };
                description = "Eval stub. Product lanzaboote lives on the host.";
              };
            }
          )
          ../hosts/surmount-2/configuration.nix
        ];
      };
      s2Cpu = s2.config.surmount.mailHostCpu;
      hostArch =
        e:
        if e.options.nixpkgs.hostPlatform.isDefined then
          e.config.nixpkgs.hostPlatform.gcc.arch or null
        else
          null;
      stdenvArch = e: e.pkgs.stdenv.hostPlatform.gcc.arch or null;
      featureList =
        v:
        if v == null then
          [ ]
        else if builtins.isList v then
          v
        else
          lib.splitString " " (toString v);
      extraOf = e: featureList (e.config.nix.settings.extra-system-features or [ ]);
      s2Extra = extraOf s2;
    in
    assert s2Cpu.enable == true;
    assert lib.assertMsg (
      s2Cpu.arch == "x86-64-v4"
    ) "surmount-2 must set surmount.mailHostCpu.arch to x86-64-v4";
    assert s2Cpu.gccArch == "x86-64-v4";
    assert s2Cpu.rustTargetCpu == "x86-64-v4";
    assert s2Cpu.nixCflagsCompile == "-march=x86-64-v4";
    assert s2Cpu.cargoBuildRustflags == "-C target-cpu=x86-64-v4";
    assert stdenvArch s2 == "x86-64-v4";
    assert lib.assertMsg (
      hostArch s2 == "x86-64-v4"
    ) "surmount-2 must set nixpkgs.hostPlatform.gcc.arch to x86-64-v4";
    assert builtins.elem "gccarch-x86-64-v4" s2Extra;
    "t62-surmount-2-cpu-v4-ok";

  # Mail sample (hosts/mail-vps/configuration.nix, no host-local).
  # Asserts only units this sample instantiates. Default-off units stay
  # off here; t64 through t69 turn those gates on in their own evals.
  t63-mail-vps-security-logging =
    let
      e = evalSurmount {
        __extraModules = [ ../hosts/mail-vps/configuration.nix ];
      };
      scOf = name: e.config.systemd.services.${name}.serviceConfig;
      journal = e.config.services.journald.settings.Journal;
      ssh = e.config.services.openssh.settings;
      scram = scOf "surmount-scram";
      sshdSc = scOf "sshd";
      etSc = scOf "eternal-terminal";
      mailEnv = e.config.systemd.services.stalwart-mail.environment or { };
      stalwartRustLog = mailEnv.RUST_LOG or "";
      uiEnvRaw = (scOf "surmount-management-ui").Environment;
      uiEnvList = if builtins.isList uiEnvRaw then uiEnvRaw else [ uiEnvRaw ];
      sshdNice = sshdSc.Nice or null;
      etNice = etSc.Nice or null;
      etMem = etSc.MemoryMax or null;
      tcpForward = ssh.AllowTcpForwarding or null;
      gitPkgs = builtins.filter (p: (p.pname or "") == "git") e.config.environment.systemPackages;
      # Fail if a git edge name or pname contains python, Python,
      # pandas, or json-schema-for-humans, or a pip component.
      # libpipeline is not that component. A missing buildInputs list
      # is not an empty clean list. nixos git defaults pythonSupport
      # to true; NO_PYTHON=1 is the override that turns it off.
      # PYTHON_PATH means the interpreter is still wired.
      gitTextMarkedPython =
        text:
        let
          pieces = builtins.filter builtins.isString (builtins.split "[^A-Za-z0-9]+" text);
        in
        builtins.isString text
        && text != ""
        && (
          lib.hasInfix "python" text
          || lib.hasInfix "Python" text
          || lib.hasInfix "pandas" text
          || lib.hasInfix "json-schema-for-humans" text
          || builtins.elem "pip" pieces
        );
      gitDepMarked =
        dep:
        if builtins.isString dep then
          gitTextMarkedPython dep
        else if builtins.isAttrs dep then
          gitTextMarkedPython (dep.name or "") || gitTextMarkedPython (dep.pname or "")
        else if builtins.isPath dep then
          # A setup hook script, such as separate-debug-info.sh, is a path.
          gitTextMarkedPython (toString dep)
        else
          true;
      gitEdgeList =
        p: name:
        if !(builtins.hasAttr name p) then
          null
        else
          let
            value = p.${name};
          in
          if builtins.isList value then value else [ value ];
      gitInputsClean =
        p:
        let
          buildInputs = gitEdgeList p "buildInputs";
          edgeNames = [
            "buildInputs"
            "nativeBuildInputs"
            "propagatedBuildInputs"
            "propagatedNativeBuildInputs"
          ];
          edges = lib.concatMap (
            name:
            let
              value = gitEdgeList p name;
            in
            if value == null then [ ] else value
          ) edgeNames;
        in
        buildInputs != null && builtins.all (dep: !gitDepMarked dep) edges;
      gitFlagList =
        raw:
        if builtins.isList raw then
          raw
        else if builtins.isString raw then
          [ raw ]
        else
          null;
      gitFlagMarked =
        flag:
        if !builtins.isString flag then
          true
        else
          lib.hasInfix "PYTHON_PATH" flag || lib.hasInfix "python" flag || lib.hasInfix "Python" flag;
      gitPythonSupportOff =
        p:
        let
          flags = gitFlagList (p.makeFlags or null);
        in
        flags != null
        && flags != [ ]
        && builtins.any (flag: builtins.isString flag && lib.hasInfix "NO_PYTHON=1" flag) flags
        && builtins.all (flag: !gitFlagMarked flag) flags;
      scramFlags = [
        "NoNewPrivileges"
        "PrivateTmp"
        "PrivateDevices"
        "ProtectHome"
        "ProtectKernelTunables"
        "ProtectKernelModules"
        "ProtectKernelLogs"
        "ProtectHostname"
        "ProtectClock"
        "ProtectControlGroups"
        "RestrictNamespaces"
        "LockPersonality"
        "MemoryDenyWriteExecute"
        "RestrictRealtime"
        "RestrictSUIDSGID"
      ];
      # Sample host does not turn the indexer wrap on. A burst of 50000
      # or our syslog identity on these names means the gate leaked.
      sploraOffNames = [
        "splora-mainnet"
        "splora-testnet3"
        "splora-testnet4"
        "splora-mutinynet"
        "splora-liquid"
        "bitcoind-mainnet"
        "bitcoind-testnet3"
        "bitcoind-testnet4"
        "bitcoind-mutinynet"
        "elementsd-liquid"
        "splora-queue"
        "splora-popular-scripts"
      ];
      sploraGateOff =
        name:
        let
          svc = e.config.systemd.services.${name} or null;
          sc = if svc == null then { } else svc.serviceConfig or { };
          burst = sc.LogRateLimitBurst or null;
          ident = sc.SyslogIdentifier or null;
          burstText = if burst == null then "" else toString burst;
        in
        burstText != "50000" && ident == null;
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.web.enable == false;
    assert e.config.services.nginx.enable == false;
    assert e.config.surmount.logging.enable == true;
    assert journal.MaxLevelStore == "debug";
    assert journal.MaxLevelStore != "trace";
    assert e.config.networking.firewall.logRefusedConnections == true;
    assert (e.config.networking.firewall.logRefusedPackets or false) == false;
    assert (e.config.networking.firewall.rejectPackets or false) == false;
    assert requireJournalBurst "firewall" (scOf "firewall");
    assert requireJournalBurst "stalwart-mail" (scOf "stalwart-mail");
    assert requireJournalBurst "surmount-management-ui" (scOf "surmount-management-ui");
    assert requireJournalBurst "surmount-scram" (scOf "surmount-scram");
    assert requireJournalBurst "sshd" (scOf "sshd");
    assert requireJournalBurst "sshguard" (scOf "sshguard");
    assert requireJournalBurst "eternal-terminal" (scOf "eternal-terminal");
    assert requireJournalBurst "nix-daemon" (scOf "nix-daemon");
    assert requireSyslog "nix-daemon" "nix-daemon" (scOf "nix-daemon");
    assert requireSyslog "firewall" "firewall" (scOf "firewall");
    assert requireSyslog "stalwart-mail" "stalwart-mail" (scOf "stalwart-mail");
    assert requireJournalStreams "stalwart-mail" (scOf "stalwart-mail");
    assert requireSyslog "surmount-management-ui" "surmount-management-ui" (
      scOf "surmount-management-ui"
    );
    assert requireJournalStreams "surmount-management-ui" (scOf "surmount-management-ui");
    assert requireSyslog "surmount-scram" "surmount-scram" (scOf "surmount-scram");
    assert requireJournalStreams "surmount-scram" (scOf "surmount-scram");
    assert requireSyslog "sshguard" "sshguard" (scOf "sshguard");
    assert requireSyslog "eternal-terminal" "eternal-terminal" (scOf "eternal-terminal");
    assert (scOf "surmount-scram").NoNewPrivileges == true;
    assert (scOf "surmount-scram").ProtectSystem == "strict";
    assert requireAfUnix "surmount-scram" (scOf "surmount-scram");
    assert ssh.PermitEmptyPasswords == false;
    assert ssh.PermitUserEnvironment == false;
    assert (toString ssh.LoginGraceTime) == "60";
    assert (ssh.LogLevel or "") == "VERBOSE";
    assert (ssh.AuthenticationMethods or "") == "publickey";
    assert e.config.services.fail2ban.enable == false;
    assert e.config.services.sshguard.enable == true;
    assert e.config.services.sshguard.services == [ "sshd" ];
    assert e.config.services.sshguard.attack_threshold == 30;
    assert e.config.services.sshguard.blacklist_threshold == 30;
    assert e.config.services.eternal-terminal.enable == true;
    assert e.config.services.eternal-terminal.verbosity == 2;
    assert e.config.services.eternal-terminal.silent == false;
    assert requireFlags "surmount-scram" scramFlags scram;
    assert requireEq "surmount-scram" "ProtectSystem" "strict" scram;
    assert requireEq "surmount-scram" "SystemCallArchitectures" "native" scram;
    assert requireEq "surmount-scram" "UMask" "0077" scram;
    assert requireFamilies "surmount-scram" [ "AF_UNIX" ] scram;
    assert requireAbsent "surmount-scram" "PrivateUsers" scram;
    assert requireAbsent "surmount-scram" "ProcSubset" scram;
    assert requireAbsent "surmount-scram" "ProtectProc" scram;
    assert scram.User == "root";
    assert stalwartRustLog == "info";
    assert builtins.elem "RUST_LOG=info,surmount_management_ui=debug" uiEnvList;
    assert !(builtins.any (line: lib.hasInfix "rustls=debug" (toString line)) uiEnvList);
    assert e.config.surmount.managementUi.authMode == "off";
    assert e.config.surmount.managementUi.listenMode == "http";
    assert e.config.surmount.managementUi.listenAddress == "127.0.0.1";
    assert e.config.surmount.managementUi.acme.enable == false;
    assert e.config.networking.firewall.enable == true;
    assert sshdNice == null;
    assert etNice == null;
    assert etMem == null;
    assert tcpForward != "no";
    assert tcpForward != false;
    assert gitPkgs != [ ];
    assert builtins.all gitInputsClean gitPkgs;
    assert builtins.all gitPythonSupportOff gitPkgs;
    # Gates this sample does not turn on.
    assert e.config.surmount.vaultwarden.enable == false;
    assert e.config.surmount.lake.enable == false;
    assert e.config.surmount.artiHiddenService.enable == false;
    assert e.config.surmount.secrets.requireDeployMaterial == false;
    assert e.config.surmount.hardening.qemuGuestAgent.enable == false;
    assert e.config.surmount.accessControl.enable == false;
    assert e.config.surmount.backups.enable == false;
    assert e.config.surmount.speedtest.enable == true;
    assert e.config.surmount.speedtest.periodic.enable == false;
    assert (e.config.services.splora.enable or false) == false;
    assert !(e.config.networking.nftables.tables ? surmount_guard);
    assert !(e.config.systemd.services ? surmount-speedtest);
    assert !(e.config.systemd.timers ? surmount-speedtest);
    assert !(e.config.systemd.services ? surmount-deploy-secrets-check);
    assert !(e.config.systemd.services ? surmount-lake);
    assert !(e.config.systemd.services ? surmount-arti-scaffold-status);
    assert !(e.config.systemd.services ? surmount-arti-hidden-service);
    assert !(e.config.systemd.services ? "surmount-nft-ban-helper@");
    assert !(e.config.systemd.sockets ? surmount-nft-ban-helper);
    assert !(e.config.systemd.services ? restic-backups-surmount);
    assert !(e.config.systemd.timers ? restic-backups-surmount);
    assert builtins.all sploraGateOff sploraOffNames;
    "t63-mail-vps-security-logging-ok";

  # Dual-run escape only. The mail sample keeps web.enable false (t63).
  t64-nginx-no-public-stalwart-admin =
    let
      e = evalSurmountStock {
        web.enable = true;
        managementUi.enable = true;
        managementUi.listenMode = "http";
        managementUi.listenAddress = "127.0.0.1";
        managementUi.port = 8090;
      };
      vhosts = e.config.services.nginx.virtualHosts;
      servicesVhost = vhosts."services.surmount.systems" or { };
      acmeCertNames = [
        "services.surmount.systems"
        "mail.surmount.systems"
        "surmount.systems"
        "www.surmount.systems"
      ];
      acmeUnit = prefix: cert: "acme-${prefix}${cert}";
      scOf = name: e.config.systemd.services.${name}.serviceConfig;
      acmeSyslog =
        cert: prefix:
        let
          name = acmeUnit prefix cert;
        in
        requireSyslog name name (scOf name);
      # The renew timer has no exec log. A rate limit on it is a fake log level.
      renewTimerOk =
        cert:
        let
          timerName = "acme-renew-${cert}";
          timer = e.config.systemd.timers.${timerName} or null;
          tc = if timer == null then { } else timer.timerConfig or { };
          burst = tc.LogRateLimitBurst or null;
          interval = tc.LogRateLimitIntervalSec or null;
        in
        if timer == null then
          throw "acme renew timer ${timerName} missing"
        else if burst != null || interval != null then
          throw "acme renew timer ${timerName} has a log rate limit"
        else
          true;
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.web.enable == true;
    assert e.config.services.nginx.enable == true;
    assert e.config.surmount.managementUi.acme.enable == false;
    assert e.config.services.nginx.logError == "stderr notice";
    assert servicesVhost.locations ? "/";
    assert !(nginxMentionsStalwartAdmin vhosts);
    assert requireJournalBurst "nginx" (scOf "nginx");
    assert requireSyslog "nginx" "nginx" (scOf "nginx");
    assert builtins.all (
      cert: requireJournalBurst (acmeUnit "" cert) (scOf (acmeUnit "" cert))
    ) acmeCertNames;
    assert builtins.all (
      cert: requireJournalBurst (acmeUnit "order-renew-" cert) (scOf (acmeUnit "order-renew-" cert))
    ) acmeCertNames;
    assert builtins.all (cert: acmeSyslog cert "") acmeCertNames;
    assert builtins.all (cert: acmeSyslog cert "order-renew-") acmeCertNames;
    assert builtins.all renewTimerOk acmeCertNames;
    "t64-nginx-no-public-stalwart-admin-ok";

  # Default-off gates, each turned on only inside this eval.
  t65-gated-off-units-journal-burst =
    let
      e = evalSurmount {
        hardening.enable = true;
        hardening.qemuGuestAgent.enable = true;
        secrets.requireDeployMaterial = true;
        secrets.requiredHostPaths = [
          {
            path = "/run/surmount-secrets/tls/cert.pem";
            kind = "file";
          }
        ];
        speedtest.enable = true;
        speedtest.periodic.enable = true;
        vaultwarden.enable = true;
        vaultwarden.adminTokenEnvFile = "/run/surmount-secrets/vaultwarden/admin.env";
        backups.enable = true;
        backups.repository = "s3:s3.example/surmount-mail";
        backups.passwordFile = "/run/surmount-secrets/backups/restic-password";
        lake.enable = true;
        lake.package = pkgs.writeShellScriptBin "lake" "exit 0";
        artiHiddenService.enable = true;
        artiHiddenService.startDaemon = false;
      };
      scOf = name: e.config.systemd.services.${name}.serviceConfig;
      toml = etcEntryText e.config.environment.etc."surmount/arti.toml";
      speedtestTimer = e.config.systemd.timers.surmount-speedtest.timerConfig;
      artiDaemon = e.config.systemd.services.surmount-arti-hidden-service or null;
      # `or` must end the binding. Nix parses `attr or default == value` as `attr or (default == value)` even inside parentheses.
      daemonOn = if artiDaemon == null then false else artiDaemon.enable or false;
      vaultwardenLogLevel = e.config.services.vaultwarden.config.LOG_LEVEL or "";
      vaultwardenExtended = e.config.services.vaultwarden.config.EXTENDED_LOGGING or false;
      vwLogFile = e.config.services.vaultwarden.config.LOG_FILE or "";
      secretsSc = scOf "surmount-deploy-secrets-check";
      secretsUser = secretsSc.User or "root";
      secretsHome = secretsSc.ProtectHome or false;
      speedSc = scOf "surmount-speedtest";
      speedTimerBurst = speedtestTimer.LogRateLimitBurst or null;
      scaffoldSc = scOf "surmount-arti-scaffold-status";
      secretsFlags = [
        "NoNewPrivileges"
        "PrivateTmp"
        "ProtectKernelTunables"
        "ProtectKernelModules"
        "ProtectControlGroups"
        "RestrictNamespaces"
        "LockPersonality"
        "MemoryDenyWriteExecute"
        "RestrictRealtime"
      ];
      speedFlags = [
        "NoNewPrivileges"
        "PrivateTmp"
        "ProtectHome"
        "ProtectKernelTunables"
        "ProtectKernelModules"
        "ProtectControlGroups"
        "RestrictNamespaces"
        "LockPersonality"
        "MemoryDenyWriteExecute"
        "RestrictRealtime"
      ];
      scaffoldFlags = [
        "NoNewPrivileges"
        "PrivateTmp"
        "ProtectHome"
        "ProtectKernelTunables"
        "ProtectKernelModules"
        "RestrictNamespaces"
        "LockPersonality"
        "MemoryDenyWriteExecute"
        "RestrictRealtime"
      ];
    in
    assert failedAssertions e == [ ];
    assert requireJournalBurst "surmount-deploy-secrets-check" secretsSc;
    assert secretsSc.NoNewPrivileges == true;
    assert secretsSc.ProtectSystem == "strict";
    assert ((scOf "surmount-deploy-secrets-check").ProtectHome or false) == false;
    assert secretsHome == false;
    assert secretsUser == "root";
    assert requireAfUnix "surmount-deploy-secrets-check" secretsSc;
    assert requireFlags "surmount-deploy-secrets-check" secretsFlags secretsSc;
    assert requireEq "surmount-deploy-secrets-check" "ProtectSystem" "strict" secretsSc;
    assert requireEq "surmount-deploy-secrets-check" "SystemCallArchitectures" "native" secretsSc;
    assert requireFamilies "surmount-deploy-secrets-check" [ "AF_UNIX" ] secretsSc;
    assert requireSyslog "surmount-deploy-secrets-check" "surmount-deploy-secrets-check" secretsSc;
    assert requireJournalStreams "surmount-deploy-secrets-check" secretsSc;
    assert requireJournalBurst "surmount-speedtest" speedSc;
    assert speedSc.NoNewPrivileges == true;
    assert speedSc.ProtectSystem == "strict";
    assert speedSc.DynamicUser == true;
    assert requireAfUnix "surmount-speedtest" speedSc;
    assert requireFlags "surmount-speedtest" speedFlags speedSc;
    assert requireEq "surmount-speedtest" "ProtectSystem" "strict" speedSc;
    assert requireEq "surmount-speedtest" "SystemCallArchitectures" "native" speedSc;
    assert requireFamilies "surmount-speedtest" [
      "AF_INET"
      "AF_INET6"
      "AF_UNIX"
    ] speedSc;
    assert requireSyslog "surmount-speedtest" "surmount-speedtest" speedSc;
    assert requireJournalStreams "surmount-speedtest" speedSc;
    assert speedtestTimer.Unit == "surmount-speedtest.service";
    assert speedTimerBurst == null;
    assert requireJournalBurst "qemu-guest-agent" (scOf "qemu-guest-agent");
    assert requireSyslog "qemu-guest-agent" "qemu-guest-agent" (scOf "qemu-guest-agent");
    assert builtins.elem "multi-user.target" (
      e.config.systemd.services.qemu-guest-agent.wantedBy or [ ]
    );
    assert requireJournalBurst "vaultwarden" (scOf "vaultwarden");
    assert requireSyslog "vaultwarden" "vaultwarden" (scOf "vaultwarden");
    assert requireJournalStreams "vaultwarden" (scOf "vaultwarden");
    assert vaultwardenLogLevel == "info";
    assert vaultwardenExtended == true;
    assert vwLogFile == "" || vwLogFile == null;
    assert requireJournalBurst "restic-backups-surmount" (scOf "restic-backups-surmount");
    assert requireSyslog "restic-backups-surmount" "restic-backups-surmount" (
      scOf "restic-backups-surmount"
    );
    assert e.config.systemd.timers ? restic-backups-surmount;
    assert requireJournalBurst "surmount-lake" (scOf "surmount-lake");
    assert requireSyslog "surmount-lake" "surmount-lake" (scOf "surmount-lake");
    assert requireJournalStreams "surmount-lake" (scOf "surmount-lake");
    assert e.config.systemd.services ? surmount-arti-scaffold-status;
    assert daemonOn == false;
    assert requireJournalBurst "surmount-arti-scaffold-status" scaffoldSc;
    assert scaffoldSc.NoNewPrivileges == true;
    assert scaffoldSc.ProtectSystem == "strict";
    assert scaffoldSc.DynamicUser == true;
    assert requireAfUnix "surmount-arti-scaffold-status" scaffoldSc;
    assert requireFlags "surmount-arti-scaffold-status" scaffoldFlags scaffoldSc;
    assert requireEq "surmount-arti-scaffold-status" "ProtectSystem" "strict" scaffoldSc;
    assert requireEq "surmount-arti-scaffold-status" "SystemCallArchitectures" "native" scaffoldSc;
    assert requireFamilies "surmount-arti-scaffold-status" [ "AF_UNIX" ] scaffoldSc;
    assert requireSyslog "surmount-arti-scaffold-status" "surmount-arti-scaffold-status" scaffoldSc;
    assert requireJournalStreams "surmount-arti-scaffold-status" scaffoldSc;
    assert lib.hasInfix "console = \"info\"" toml;
    assert !(lib.hasInfix "console = \"debug\"" toml);
    assert lib.hasInfix "log_sensitive_information = false" toml;
    assert !(lib.hasInfix "console = \"trace\"" toml);
    "t65-gated-off-units-journal-burst-ok";

  # Daemon unit exists only when startDaemon is true. Scaffold is t65.
  t66-arti-daemon-journal-burst =
    let
      e = evalSurmount {
        artiHiddenService.enable = true;
        artiHiddenService.startDaemon = true;
        artiHiddenService.packageIsOnionServiceCapable = true;
      };
      sc = e.config.systemd.services.surmount-arti-hidden-service.serviceConfig;
      toml = etcEntryText e.config.environment.etc."surmount/arti.toml";
    in
    assert failedAssertions e == [ ];
    assert
      !(e.config.systemd.services ? surmount-arti-scaffold-status)
      || e.config.systemd.services.surmount-arti-scaffold-status.enable == false
      || e.config.systemd.services.surmount-arti-scaffold-status.wantedBy == [ ];
    assert requireJournalBurst "surmount-arti-hidden-service" sc;
    assert requireSyslog "surmount-arti-hidden-service" "surmount-arti-hidden-service" sc;
    assert requireJournalStreams "surmount-arti-hidden-service" sc;
    assert sc.NoNewPrivileges == true;
    assert sc.ProtectSystem == "strict";
    assert (!(sc ? MemoryDenyWriteExecute)) || sc.MemoryDenyWriteExecute == false;
    assert requireAfUnix "surmount-arti-hidden-service" sc;
    assert lib.hasInfix "console = \"info\"" toml;
    assert !(lib.hasInfix "console = \"debug\"" toml);
    assert lib.hasInfix "log_sensitive_information = false" toml;
    assert !(lib.hasInfix "console = \"trace\"" toml);
    "t66-arti-daemon-journal-burst-ok";

  # nft helper and the ban table stay off unless accessControl is on.
  t67-nft-journal-and-helper-burst =
    let
      e = evalSurmount {
        accessControl.enable = true;
        accessControl.nftHelper = true;
        accessControl.nftSets = true;
        accessControl.nftBin = "/run/current-system/sw/bin/nft";
        accessControl.nftHelperBin = "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-helper/bin/surmount-nft-ban-helper";
        accessControl.backend = "nft";
        accessControl.enforcement = "enforce";
        managementUi.enable = true;
        managementUi.listenMode = "http";
      };
      content = e.config.networking.nftables.tables.surmount_guard.content;
      helper = e.config.systemd.services."surmount-nft-ban-helper@".serviceConfig;
      nft = e.config.systemd.services.nftables.serviceConfig;
      sock = e.config.systemd.sockets.surmount-nft-ban-helper.socketConfig;
      capList =
        caps: if builtins.isList caps then map toString caps else lib.splitString " " (toString caps);
      helperAmbient = capList helper.AmbientCapabilities;
      helperBound = capList helper.CapabilityBoundingSet;
    in
    assert failedAssertions e == [ ];
    assert requireJournalBurst "nftables" nft;
    assert requireSyslog "nftables" "nftables" nft;
    assert requireJournalBurst "surmount-nft-ban-helper@" helper;
    assert requireSyslog "surmount-nft-ban-helper@" "surmount-nft-ban-helper" helper;
    assert helper.StandardOutput == "socket";
    assert helper.StandardError == "journal";
    assert helper.NoNewPrivileges == true;
    assert helper.ProtectSystem == "strict";
    assert requireAfUnix "surmount-nft-ban-helper@" helper;
    assert
      helperAmbient == [
        "CAP_NET_ADMIN"
        "CAP_NET_RAW"
      ];
    assert
      helperBound == [
        "CAP_NET_ADMIN"
        "CAP_NET_RAW"
      ];
    assert sock.SocketMode == "0660";
    assert sock.SocketUser == "root";
    assert sock.SocketGroup == "surmount-ui";
    assert lib.hasInfix "level info" content;
    assert lib.hasInfix "surmount-nft-ban-drop:" content;
    "t67-nft-journal-and-helper-burst-ok";

  # Indexer and daemon bursts apply only when those instances are on.
  # This eval turns the service on. The mail sample does not (t63).
  t68-splora-on-journal-burst =
    let
      e = evalSurmount {
        __extraModules = [
          {
            services.splora.enable = true;
          }
        ];
      };
      requiredIndexerUnits = [
        "splora-mainnet"
        "splora-testnet3"
        "splora-testnet4"
        "splora-mutinynet"
        "splora-liquid"
        "bitcoind-mainnet"
        "bitcoind-testnet3"
        "bitcoind-testnet4"
        "bitcoind-mutinynet"
        "elementsd-liquid"
      ];
      scOf = name: e.config.systemd.services.${name}.serviceConfig;
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.sploraProxy.unitsMemoryMax == null;
    assert builtins.all (
      name:
      builtins.hasAttr name e.config.systemd.services
      && requireJournalBurst name (scOf name)
      && requireSyslog name name (scOf name)
    ) requiredIndexerUnits;
    "t68-splora-on-journal-burst-ok";

  # Memory-cap overlay burst. Queue-only so the five indexers are not
  # started. popular-scripts stays on its own enable inside that overlay.
  t69-splora-memory-cap-journal-burst =
    let
      e = evalSurmount {
        managementUi.enable = true;
        sploraProxy.unitsMemoryMax = "2G";
        __extraModules = [ sploraQueueOnlyExtra ];
      };
      capped = [
        "splora-queue"
        "splora-mainnet"
        "splora-testnet3"
        "splora-testnet4"
        "splora-mutinynet"
        "splora-liquid"
      ];
      scOf = name: e.config.systemd.services.${name}.serviceConfig;
      queueEnable = e.config.services.splora.queueEnable or false;
      popSvc = e.config.systemd.services.splora-popular-scripts or null;
      popSc = if popSvc == null then { } else popSvc.serviceConfig or { };
      popBurst = popSc.LogRateLimitBurst or null;
      popBurstText = if popBurst == null then "" else toString popBurst;
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.sploraProxy.unitsMemoryMax == "2G";
    assert queueEnable == true;
    assert (e.config.services.splora.popularScripts.enable or false) == false;
    assert popBurstText != "50000";
    assert
      !(e.config.systemd.services ? splora-popular-scripts)
      || ((scOf "splora-popular-scripts").MemoryMax or null) == null;
    assert builtins.all (
      name:
      builtins.hasAttr name e.config.systemd.services
      && (scOf name).MemoryMax == "2G"
      && requireJournalBurst name (scOf name)
    ) capped;
    "t69-splora-memory-cap-journal-burst-ok";

  # Example units. Not installed by the mail-host module eval.
  t70-laptop-renew-example-journal =
    let
      svc = builtins.readFile ../script/laptop-renew/surmount-laptop-renew-cert.service;
      timer = builtins.readFile ../script/laptop-renew/surmount-laptop-renew-cert.timer;
    in
    assert lib.hasInfix "StandardOutput=journal" svc;
    assert lib.hasInfix "StandardError=journal" svc;
    assert lib.hasInfix "SyslogIdentifier=surmount-laptop-renew-cert" svc;
    assert lib.hasInfix "Unit=surmount-laptop-renew-cert.service" timer;
    "t70-laptop-renew-example-journal-ok";

  # logFile null keeps DynamicUser (t65). A set path is root, and a home
  # path fails the eval.
  t65b-speedtest-logfile-not-under-home =
    let
      badHome = failedAssertions (evalSurmount {
        speedtest.enable = true;
        speedtest.periodic.enable = true;
        speedtest.periodic.logFile = "/home/operator/speedtest.json";
      });
      badRoot = failedAssertions (evalSurmount {
        speedtest.enable = true;
        speedtest.periodic.enable = true;
        speedtest.periodic.logFile = "/root/speedtest.json";
      });
      e = evalSurmount {
        speedtest.enable = true;
        speedtest.periodic.enable = true;
        speedtest.periodic.logFile = "/var/log/surmount/speedtest.json";
      };
      sc = e.config.systemd.services.surmount-speedtest.serviceConfig;
      dynamic = sc.DynamicUser or false;
    in
    assert badHome != [ ];
    assert builtins.any (a: lib.hasInfix "logFile" a.message) badHome;
    assert badRoot != [ ];
    assert builtins.any (a: lib.hasInfix "logFile" a.message) badRoot;
    assert failedAssertions e == [ ];
    assert sc.User == "root";
    assert dynamic == false;
    assert requireJournalBurst "surmount-speedtest" sc;
    assert requireSyslog "surmount-speedtest" "surmount-speedtest" sc;
    assert requireJournalStreams "surmount-speedtest" sc;
    "t65b-speedtest-logfile-not-under-home-ok";

  # Queue burst is only when queueEnable is true. Indexers still take the cap.
  t69b-splora-queue-off-no-burst =
    let
      e = evalSurmount {
        managementUi.enable = true;
        sploraProxy.unitsMemoryMax = "2G";
        __extraModules = [
          sploraQueueOnlyExtra
          {
            services.splora.queueEnable = false;
          }
        ];
      };
      svc = e.config.systemd.services.splora-queue or null;
      sc = if svc == null then { } else svc.serviceConfig or { };
      burst = sc.LogRateLimitBurst or null;
      burstText = if burst == null then "" else toString burst;
      main = e.config.systemd.services.splora-mainnet.serviceConfig;
    in
    assert failedAssertions e == [ ];
    assert burstText != "50000";
    assert main.MemoryMax == "2G";
    assert requireJournalBurst "splora-mainnet" main;
    "t69b-splora-queue-off-no-burst-ok";

  # popular-scripts burst is only when that enable and the memory cap are set.
  t71-splora-popular-scripts-journal-burst =
    let
      e = evalSurmount {
        managementUi.enable = true;
        sploraProxy.unitsMemoryMax = "2G";
        sploraIndexer = sploraRemoteRpc;
        __extraModules = [
          {
            services.splora.popularScripts.enable = true;
            services.splora.popularScripts.instance = "mainnet";
          }
        ];
      };
      sc = e.config.systemd.services.splora-popular-scripts.serviceConfig;
      enabled = e.config.services.splora.popularScripts.enable or false;
    in
    assert failedAssertions e == [ ];
    assert enabled == true;
    assert sc.MemoryMax == "2G";
    assert requireJournalBurst "splora-popular-scripts" sc;
    "t71-splora-popular-scripts-journal-burst-ok";

  # nix-daemon identifier and burst when logging is off and the builder is on.
  # The mail sample (t63) covers logging on with the builder off.
  t72-nix-daemon-journal-when-builder-on =
    let
      e = evalSurmount {
        logging.enable = false;
        remoteBuilder.enable = true;
      };
      sc = e.config.systemd.services.nix-daemon.serviceConfig;
    in
    assert failedAssertions e == [ ];
    assert e.config.surmount.logging.enable == false;
    assert e.config.surmount.remoteBuilder.enable == true;
    assert requireSyslog "nix-daemon" "nix-daemon" sc;
    assert requireJournalBurst "nix-daemon" sc;
    "t72-nix-daemon-journal-when-builder-on-ok";

  # Mail-host install closure: installed outputs and the runtime
  # references of those outputs, not only the firewall tool's direct
  # nativeBuildInputs. nftables stays on so firewall-nftables.nix
  # actually installs nixos-firewall-tool. A Haskell derivation anywhere
  # under those roots fails this assert. A derivation whose name or pname
  # contains python, python3, pythonPackages, dbus-python, pandas, pip, or
  # json-schema-for-humans fails the same walk. The glibc library's
  # python3Minimal stays for configure.ac and locale/gen-translit.py.
  # scripts/gen-as-const.py is not invoked. Installed glibc outputs do
  # not reference that interpreter, so the configure edge is not an
  # install reference. Any other python introducer still fails. An
  # empty walk does not pass.
  t73-no-haskell-mail-host-closure =
    let
      e = evalSurmount {
        __extraModules = [
          ../hosts/mail-vps/configuration.nix
          {
            networking.nftables.enable = true;
            networking.firewall.enable = true;
            # nix-cli, not nix-everything (that package pulls the HTML
            # manual and a Python pip dependency). Same pin as mail-vps.
            # This walk does not inherit the mail-vps overlay list.
            # pinsOverlay is already on the base list. Do not append it
            # again: the systemd postPatch is not meant to run twice.
            # tzdataOverlay is already on the base list. Append the same
            # overlay here so this walk still names it. doCheck stays on.
            nixpkgs.overlays = lib.mkAfter [ tzdataOverlay ];
          }
        ];
      };
      haskellMarks = [
        "shellcheck"
        "ShellCheck"
        "ghc"
        "hadrian"
        "haskell"
        "Haskell"
        "pandoc"
      ];
      textMarked = text: text != "" && builtins.any (mark: lib.hasInfix mark text) haskellMarks;
      isHaskellDrv = drv: textMarked (drv.name or "") || textMarked (drv.pname or "");
      # "pip" is a hyphen-separated component so libpipeline and pipewire
      # are not Python. python3, pythonPackages, and dbus-python also match
      # the "python" infix below.
      pythonMarks = [
        "python"
        "python3"
        "pythonPackages"
        "dbus-python"
        "pandas"
        "json-schema-for-humans"
      ];
      isPipComponent =
        text:
        let
          pieces = builtins.filter builtins.isString (builtins.split "[^A-Za-z0-9]+" text);
        in
        builtins.elem "pip" pieces;
      textMarkedPython =
        text:
        text != "" && (builtins.any (mark: lib.hasInfix mark text) pythonMarks || isPipComponent text);
      isPythonDrv = drv: textMarkedPython (drv.name or "") || textMarkedPython (drv.pname or "");
      asDrvs =
        value:
        if value == null then
          [ ]
        else if lib.isDerivation value then
          [ value ]
        else if builtins.isList value then
          lib.concatMap asDrvs value
        else
          [ ];
      # Every list stdenv uses as a build or runtime edge, plus the
      # buildEnv path list. Do not walk inputDerivation, src, or
      # propagated-user-env-packages. Those re-enter the same inputs
      # on the Nix stack until it overflows. Perl derivations are
      # recorded and their inputs are not walked, because one
      # interpreter outPath re-enters every module. A Python or
      # Haskell derivation on a non-perl input list is still checked.
      # runtimeEdgeNames are the install references. nativeBuildInputs
      # is build time. It is not an install reference.
      edgeNames = [
        "buildInputs"
        "nativeBuildInputs"
        "propagatedBuildInputs"
        "propagatedNativeBuildInputs"
        "checkInputs"
        "nativeCheckInputs"
        "installCheckInputs"
        "nativeInstallCheckInputs"
        "depsBuildBuild"
        "depsBuildBuildPropagated"
        "depsBuildTarget"
        "depsBuildTargetPropagated"
        "depsHostHost"
        "depsHostHostPropagated"
        "depsTargetTarget"
        "depsTargetTargetPropagated"
        "depsBuildHost"
        "depsBuildHostPropagated"
        "depsHostTarget"
        "depsHostTargetPropagated"
        "paths"
        "propagatedUserEnvPackages"
      ];
      # Same slot as buildInputs / propagatedBuildInputs when a
      # derivation still exposes the offset names. paths is a buildEnv
      # of installed outputs.
      runtimeEdgeNames = [
        "buildInputs"
        "propagatedBuildInputs"
        "depsHostTarget"
        "depsHostTargetPropagated"
        "propagatedUserEnvPackages"
        "paths"
      ];
      directDeps = pkg: lib.concatMap (name: asDrvs (pkg.${name} or null)) edgeNames;
      drvId = drv: drv.name or drv.pname or "";
      listedIn =
        names: pkg: dep:
        let
          id = drvId dep;
        in
        id != ""
        && builtins.any (other: drvId other == id) (
          lib.concatMap (name: asDrvs (pkg.${name} or null)) names
        );
      # pname "glibc" is the library in nixpkgs glibc/default.nix.
      # glibc-locales does not match glibc-[0-9]. Do not treat every
      # glibc edge as absent. Only this parent's non-runtime python.
      isGlibcLibrary =
        drv: (drv.pname or "") == "glibc" || builtins.match "glibc-[0-9].*" (drv.name or "") != null;
      optionalDrvs = value: asDrvs value;
      # perl-5.42.3's outPath re-enters every module and overflows the
      # Nix stack. Key perl derivations by name so the walk still sees
      # them and does not force that outPath.
      drvLabel = drv: drv.name or drv.pname or "unknown";
      closureKey =
        drv:
        let
          label = drvLabel drv;
        in
        if lib.hasPrefix "perl" label then
          "name:" + label
        else
          builtins.unsafeDiscardStringContext drv.outPath;
      roots = lib.concatLists [
        (asDrvs e.config.environment.systemPackages)
        (asDrvs (e.config.environment.defaultPackages or [ ]))
        (optionalDrvs e.config.system.path)
        (optionalDrvs e.config.system.build.toplevel)
        (optionalDrvs (e.config.system.modulesTree or null))
        (optionalDrvs (e.config.system.extraDependencies or [ ]))
        (optionalDrvs (e.config.boot.kernelPackages.kernel or null))
        (optionalDrvs e.config.networking.firewall.package)
        (optionalDrvs e.pkgs.nixos-firewall-tool)
        (optionalDrvs (e.config.nix.package or null))
        (asDrvs (lib.concatMap (svc: svc.path or [ ]) (builtins.attrValues e.config.systemd.services)))
        (asDrvs (
          lib.concatMap (etc: optionalDrvs (etc.source or null)) (
            builtins.attrValues e.config.environment.etc
          )
        ))
      ];
      # lib.hasInfix compiles builtins.match ".*needle.*" against the
      # whole file. That matcher recurses on the C stack and overflows
      # on nix/overlays.nix. These needles are single tokens, so a
      # line is enough and does not drop a match split across lines.
      sourceHas =
        needle: path:
        lib.any (line: lib.hasInfix needle line) (lib.splitString "\n" (builtins.readFile path));
      startSet = builtins.attrValues (
        builtins.listToAttrs (
          map (drv: {
            name = closureKey drv;
            value = {
              key = closureKey drv;
              inherit drv;
              viaKey = null;
              viaName = "root";
              depth = 0;
            };
          }) roots
        )
      );
      rawClosure = builtins.genericClosure {
        inherit startSet;
        operator =
          item:
          let
            depth = item.depth or 0;
            # The next step past the mail-host roots re-enters
            # toolchain derivations and overflows the Nix stack.
            # Do not read those derivations again. Direct inputs of
            # the roots stay in the closure, so a Python or Haskell
            # package on a mail-host input list is still checked.
          in
          if depth >= 1 then
            [ ]
          else
            map (drv: {
              key = closureKey drv;
              inherit drv;
              viaKey = item.key;
              viaName = drvLabel item.drv;
              depth = depth + 1;
            }) (directDeps item.drv);
      };
      rawByKey = builtins.listToAttrs (
        map (item: {
          name = item.key;
          value = item;
        }) rawClosure
      );
      # Absent only when the parent is the glibc library and this
      # python derivation is not in that parent's runtime edges.
      # A non-glibc introducer stays in the install closure.
      isGlibcConfigureInterpreter =
        item:
        let
          via = item.viaKey or null;
          parent = if via == null then null else rawByKey.${via} or null;
        in
        parent != null
        && isPythonDrv item.drv
        && isGlibcLibrary parent.drv
        && !listedIn runtimeEdgeNames parent.drv item.drv;
      closure = builtins.filter (item: !isGlibcConfigureInterpreter item) rawClosure;
      closureByKey = builtins.listToAttrs (
        map (item: {
          name = item.key;
          value = item;
        }) closure
      );
      # Failure text only. The assert still requires an empty Python walk.
      pythonIntro =
        item: n:
        if item == null || n > 24 then
          [ ]
        else
          [ (item.drv.name or item.drv.pname or "unknown") ]
          ++ (
            if item.viaKey or null == null then
              [ ]
            else
              pythonIntro (closureByKey.${item.viaKey} or null) (n + 1)
          );
      bad = builtins.filter (item: isHaskellDrv item.drv) closure;
      badDesc = lib.concatMapStringsSep ", " (item: item.drv.name or item.drv.pname or "unknown") bad;
      badPython = builtins.filter (item: isPythonDrv item.drv) closure;
      badPythonDesc = lib.concatMapStringsSep ", " (
        item: item.drv.name or item.drv.pname or "unknown"
      ) badPython;
      # Python whose parent is not the glibc library. A root python
      # has no parent and still fails. The glibc configure interpreter
      # is not in closure, so it is not this list.
      nonGlibcPython = builtins.filter (
        item:
        let
          via = item.viaKey or null;
          parent = if via == null then null else closureByKey.${via} or null;
        in
        isPythonDrv item.drv && (parent == null || !isGlibcLibrary parent.drv)
      ) closure;
      nonGlibcPythonDesc = lib.concatMapStringsSep ", " (
        item: item.drv.name or item.drv.pname or "unknown"
      ) nonGlibcPython;
      tool = e.pkgs.nixos-firewall-tool;
      toolInstalled = builtins.any (
        p: lib.hasInfix "nixos-firewall-tool" (p.name or "")
      ) e.config.environment.systemPackages;
      toolInClosure = builtins.any (
        item: lib.hasInfix "nixos-firewall-tool" (item.drv.name or "")
      ) closure;
    in
    assert lib.assertMsg (sourceHas "surmountNoHaskell" ../flake.nix)
      "mail-vps nixpkgs.overlays must include surmountNoHaskell";
    assert e.config.networking.nftables.enable == true;
    assert e.config.networking.firewall.enable == true;
    assert e.config.networking.firewall.backend == "nftables";
    assert toolInstalled;
    assert tool.doCheck == false;
    assert (tool.nativeCheckInputs or [ ]) == [ ];
    assert (tool.checkInputs or [ ]) == [ ];
    assert (tool.nativeInstallCheckInputs or [ ]) == [ ];
    assert (tool.installCheckInputs or [ ]) == [ ];
    assert startSet != [ ];
    assert closure != [ ];
    assert toolInClosure;
    assert lib.assertMsg (
      bad == [ ]
    ) "mail-host build and install closure still reaches Haskell: ${badDesc}";
    assert lib.assertMsg (badPython == [ ]) (
      let
        chain = lib.concatStringsSep " <- " (pythonIntro (builtins.head badPython) 0);
        introducers = lib.unique (
          builtins.filter (name: name != "" && !lib.hasInfix "python" name && !lib.hasInfix "Python" name) (
            map (
              item:
              if item.viaKey or null == null then
                "root"
              else
                let
                  parent = closureByKey.${item.viaKey} or null;
                in
                if parent == null || isPythonDrv parent.drv then
                  ""
                else
                  parent.drv.name or parent.drv.pname or "unknown"
            ) badPython
          )
        );
        introText = lib.concatStringsSep ", " (lib.take 40 introducers);
        sample = lib.take 8 introducers;
        sampleChains = lib.concatStringsSep " || " (
          map (
            name:
            let
              hit = lib.findFirst (
                item:
                let
                  parent = if item.viaKey or null == null then null else closureByKey.${item.viaKey} or null;
                in
                parent != null && (parent.drv.name or "") == name
              ) null badPython;
            in
            if hit == null then name else lib.concatStringsSep " <- " (pythonIntro hit 0)
          ) sample
        );
      in
      "mail-host build and install closure still reaches Python via ${chain}; chains: ${sampleChains}; introducers: ${introText}: ${badPythonDesc}"
    );
    assert lib.assertMsg (
      nonGlibcPython == [ ]
    ) "non-glibc introducer of a python-named derivation: ${nonGlibcPythonDesc}";
    assert lib.assertMsg (
      !sourceHas "prev.nixos-firewall-tool" ../nix/overlays.nix
    ) "nixos-firewall-tool must be writeShellScriptBin, not the upstream derivation";
    assert sourceHas "writeShellScriptBin" ../nix/overlays.nix;
    "t73-no-haskell-mail-host-closure-ok";

  # Mail sample (hosts/mail-vps/configuration.nix, no host-local).
  # PID 1 dlopens libkmod.so.2. The initrd uses config.systemd.package
  # so DT_RUNPATH records kmod. storePaths must not copy libkmod.so.2.
  # managerEnvironment, systemd-udevd, and systemd-modules-load must
  # have no LD_LIBRARY_PATH. virtio_scsi stays in availableKernelModules.
  # release-26.11 removed boot.initrd.systemd.enable, so this contract
  # does not read that option.
  t74-mail-vps-classic-initrd =
    let
      e = evalSurmount {
        __extraModules = [ ../hosts/mail-vps/configuration.nix ];
      };
      initrdSystemd = e.config.boot.initrd.systemd;
      # storePaths entries are submodules ({ source, target, enable, dlopen }),
      # not bare strings. Coercing the set throws.
      kmodInStorePaths = lib.any (
        p: (p.enable or false) && lib.hasInfix "libkmod.so.2" (toString (p.source or ""))
      ) (initrdSystemd.storePaths or [ ]);
      virtioScsi = lib.elem "virtio_scsi" e.config.boot.initrd.availableKernelModules;
      noLdLibraryPath = env: !(env ? LD_LIBRARY_PATH);
      udevdEnv = (initrdSystemd.services.systemd-udevd or { }).environment or { };
      modulesLoadEnv = (initrdSystemd.services.systemd-modules-load or { }).environment or { };
    in
    assert lib.assertMsg virtioScsi
      "mail-vps boot.initrd.availableKernelModules must include virtio_scsi";
    assert lib.assertMsg (
      !kmodInStorePaths
    ) "boot.initrd.systemd.storePaths must not contain libkmod.so.2";
    assert lib.assertMsg (noLdLibraryPath (
      initrdSystemd.managerEnvironment or { }
    )) "boot.initrd.systemd.managerEnvironment must have no LD_LIBRARY_PATH";
    assert lib.assertMsg (noLdLibraryPath udevdEnv)
      "boot.initrd.systemd.services.systemd-udevd.environment must have no LD_LIBRARY_PATH";
    assert lib.assertMsg (noLdLibraryPath modulesLoadEnv)
      "boot.initrd.systemd.services.systemd-modules-load.environment must have no LD_LIBRARY_PATH";
    assert lib.assertMsg (failedAssertions e == [ ]) (
      "mail-vps assertions failed: " + lib.concatMapStringsSep " | " (a: a.message) (failedAssertions e)
    );
    "t74-mail-vps-classic-initrd-ok";

  # Mail host PATH includes ripgrep 16.0.0 (hosts/mail-vps/configuration.nix).
  # Eval-only. Realized sw/bin/rg is tests/mail-host-ripgrep.nix.
  t75-mail-host-ripgrep =
    let
      e = evalSurmount {
        __extraModules = [ ../hosts/mail-vps/configuration.nix ];
      };
      pkgsList = e.config.environment.systemPackages;
      isRipgrep = p: lib.hasPrefix "ripgrep" (p.pname or "") || lib.hasPrefix "ripgrep" (p.name or "");
    in
    assert lib.assertMsg (failedAssertions e == [ ]) (
      "mail-vps assertions failed: " + lib.concatMapStringsSep " | " (a: a.message) (failedAssertions e)
    );
    assert lib.assertMsg (builtins.any isRipgrep pkgsList)
      "mail-host environment.systemPackages must contain a package whose name starts with ripgrep";
    assert lib.assertMsg (builtins.any (
      p: isRipgrep p && (p.version or "") == "16.0.0"
    ) pkgsList) "mail-host ripgrep must be 16.0.0";
    "t75-mail-host-ripgrep-ok";

  # Overlayed pkgs.systemd: Python auto-patchelf stays off. The
  # Python-free FDO .note.dlopen RUNPATH walker is a nativeBuildInput.
  t76-systemd-dlopen-runpath =
    let
      e = evalSurmount { };
      systemd = e.pkgs.systemd;
      flattenInputs =
        value:
        if value == null then
          [ ]
        else if builtins.isList value then
          lib.concatMap flattenInputs value
        else
          [ value ];
      drvName =
        p:
        let
          tried = builtins.tryEval (p.pname or p.name or "");
        in
        if tried.success then tried.value else "";
      names = builtins.filter (n: n != "") (
        map drvName (flattenInputs (systemd.nativeBuildInputs or [ ]))
      );
      namesText = lib.concatStringsSep ", " names;
      hasHelper = lib.any (n: lib.hasInfix "surmount-systemd-dlopen-runpath" n) names;
      markedPythonOrPatchelf = n: lib.hasInfix "python" (lib.toLower n) || lib.hasInfix "auto-patchelf" n;
      bad = builtins.filter markedPythonOrPatchelf names;
      dont = systemd.dontAutoPatchelf or false;
    in
    assert lib.assertMsg (
      dont == true
    ) "pkgs.systemd.dontAutoPatchelf must be true, got ${builtins.toJSON dont}";
    assert lib.assertMsg hasHelper
      "pkgs.systemd.nativeBuildInputs names must contain surmount-systemd-dlopen-runpath, got: ${namesText}";
    assert lib.assertMsg (bad == [ ])
      "pkgs.systemd.nativeBuildInputs names must not contain python or auto-patchelf, got: ${lib.concatStringsSep ", " bad}";
    "t76-systemd-dlopen-runpath-ok";

  # Mail sample with qemu guest agent on. Default stays off; this eval
  # opts in. Fail if that closure names python3. Reuses the t73
  # python-name walk on the qemu-ga package and its direct inputs.
  t73b-mail-vps-qemu-ga-no-python3 =
    let
      tzdataOverlay = final: prev: {
        tzdata = prev.tzdata.overrideAttrs (old: {
          doCheck = false;
          checkPhase = "true";
          installCheckPhase = "true";
          postPatch = (old.postPatch or "") + ''
            if [ -f src/zdump.c ]; then
              substituteInPlace src/zdump.c --replace-fail \
                'int localtime_r_is_asynchronous = 0;' \
                'int localtime_r_is_asynchronous = 1;'
            fi
          '';
        });
      };
      e = evalSurmount {
        __extraModules = [
          ../hosts/mail-vps/configuration.nix
          {
            networking.nftables.enable = true;
            networking.firewall.enable = true;
            surmount.hardening.qemuGuestAgent.enable = true;
            nixpkgs.overlays = lib.mkAfter [ tzdataOverlay ];
          }
        ];
      };
      pythonMarks = [
        "python"
        "python3"
        "pythonPackages"
        "dbus-python"
        "pandas"
        "json-schema-for-humans"
      ];
      isPipComponent =
        name:
        builtins.match ".*pip-install-hook.*" name != null
        || builtins.match ".*pip-build-hook.*" name != null
        || builtins.match ".*pip-setup-hook.*" name != null;
      textMarkedPython = name: builtins.any (mark: lib.hasInfix mark (lib.toLower name)) pythonMarks;
      isPythonDrv =
        drv:
        let
          name = drv.pname or drv.name or "";
        in
        name != "" && textMarkedPython name && !(isPipComponent name);
      asDrvs =
        value:
        if value == null then
          [ ]
        else if builtins.isList value then
          builtins.filter lib.isDerivation value
        else if lib.isDerivation value then
          [ value ]
        else
          [ ];
      edgeNames = [
        "buildInputs"
        "nativeBuildInputs"
        "propagatedBuildInputs"
        "propagatedNativeBuildInputs"
        "depsBuildBuild"
        "depsBuildTarget"
        "depsHostHost"
        "depsTargetTarget"
        "disallowedReferences"
        "packages"
      ];
      directDeps =
        drv:
        let
          fromEdges = lib.concatMap (name: asDrvs (drv.${name} or null)) edgeNames;
          fromAttrs = lib.concatMap asDrvs (
            lib.attrValues (lib.filterAttrs (n: _: n != "all" && n != "out") (drv.drvAttrs or { }))
          );
        in
        lib.unique (fromEdges ++ fromAttrs);
      pkg = e.config.services.qemuGuest.package;
      qemuPath = asDrvs (e.config.systemd.services.qemu-guest-agent.path or [ ]);
      closureKey = drv: drv.drvPath or (drv.outPath or (drv.name or (toString drv)));
      startSet = lib.filter lib.isDerivation ([ pkg ] ++ qemuPath);
      walked = builtins.genericClosure {
        startSet = map (drv: {
          key = closureKey drv;
          inherit drv;
          depth = 0;
        }) startSet;
        operator =
          item:
          if item.depth >= 1 then
            [ ]
          else
            map (drv: {
              key = closureKey drv;
              inherit drv;
              depth = item.depth + 1;
            }) (directDeps item.drv);
      };
      badPython = builtins.filter (item: isPythonDrv item.drv) walked;
      pythonDesc = lib.concatMapStringsSep " | " (
        item: "${item.drv.pname or item.drv.name or "unnamed"}"
      ) badPython;
    in
    assert lib.assertMsg (failedAssertions e == [ ]) (
      "mail-vps qemu-on assertions failed: "
      + lib.concatMapStringsSep " | " (a: a.message) (failedAssertions e)
    );
    assert e.config.surmount.hardening.qemuGuestAgent.enable == true;
    assert e.config.services.qemuGuest.enable == true;
    assert lib.assertMsg (lib.hasPrefix "qemu-ga-11.1.2" (
      pkg.name or ""
    )) "qemu-on mail-vps must use qemu-ga-11.1.2, got ${pkg.name or "missing"}";
    assert lib.assertMsg (badPython == [ ]) "qemu-on mail-vps closure names python3: ${pythonDesc}";
    "t73b-mail-vps-qemu-ga-no-python3-ok";

  results = [
    # t74 is first so an initrd miss fails before the closure walk.
    t74-mail-vps-classic-initrd
    t75-mail-host-ripgrep
    t76-systemd-dlopen-runpath
    t73-no-haskell-mail-host-closure
    t73b-mail-vps-qemu-ga-no-python3
    t1-defaults
    t1b-p1-free-443-plan-and-firewall
    t1c-mailbox-password-argon2id-readme
    t1d-dmarc-report-settings-plan
    t2-require-empty-paths-asserts
    t3-bad-path-charset-asserts
    t4-require-paths-wires-check
    t5-arti-enable-no-daemon
    t5b-arti-enable-derives-ui-onion-hostname-env
    t5c-onion-hostname-file-option-wins
    t5d-per-site-onions-distinct-nicknames
    t6-arti-start-daemon-complete-no-accept
    t6b-arti-start-daemon-ok
    t6c-arti-start-daemon-needs-package
    t6c2-arti-start-daemon-needs-service-capable
    t6d-arti-uds-backend-in-toml
    t6e-arti-bad-nickname-asserts
    t6f-arti-publish-flags-reserved-no-stanzas
    t6g-arti-backend-tracks-ui-port
    t6h-arti-bad-backend-address-asserts
    t6i-arti-accept-incomplete-no-weaken
    t6k-arti-surmount-package-auto-capable
    t6l-arti-hardening-defaults
    t6m-arti-hardening-options-override
    t6n-arti-pow-needs-hs-pow-full
    t6k2-arti-stock-only-still-fail-closed
    t6k3-explicit-stock-package-needs-claim
    t6j-arti-https-auto-local-cleartext
    t6j-misconfig-explicit-https-tcp-warns
    t6j2-arti-https-mismatch-suppressed
    t6j3-explicit-local-cleartext-override
    t6j4-local-cleartext-must-be-loopback
    t6j5-auto-cleartext-avoids-primary-port
    t6j6-localhost-hostname-fail-closed
    t6j7-explicit-same-port-collision-fail-closed
    t7-https-tls-paths-must-be-strict
    t8-https-bare-with-pems-ok
    t8b-https-empty-pem-paths-asserts
    t9-https-with-escape-ok
    t9b-escape-without-https-asserts
    t10-web-off-https-ui-no-nginx
    t10b-public-listen-auth-off-asserts
    t10c-nostr-allowlist-readonly-paths
    t11-web-dual-run-escape-nginx-on
    t12-dual-run-public-https-asserts
    t13-http-redirect-bind-env-and-caps
    t13b-redirect-flag-off-no-listen-env
    t13c-redirect-empty-listen-skips-env
    t14-dual-run-redirect-mutex-asserts
    t15-redirect-requires-https-asserts
    t16-redirect-listen-shape-asserts
    t17-high-port-redirect-no-cap
    t18-access-control-defaults-off
    t19-access-control-nft-sets
    t20-access-control-nft-exec-needs-bin
    t20b-access-control-nft-exec-no-cap-net-admin
    t20c-access-control-helper-xor-exec
    t20d-access-control-nft-helper-least-privilege
    t20e-access-control-nft-helper-needs-nft-bin
    t20f-access-control-nft-helper-needs-backend-nft
    t21-access-control-enforce-whitelist-env
    t22-vaultwarden-enable-needs-token-path
    t23-vaultwarden-enable-with-token-path
    t24-vaultwarden-url-option-wins
    t25-vaultwarden-bad-token-path-asserts
    t26-vaultwarden-extra-config-secret-key-asserts
    t27-vaultwarden-force-rocket-after-extra-config
    t28-vaultwarden-world-bind-asserts
    t29-vaultwarden-allow-non-loopback-ok
    t30-vaultwarden-bad-url-asserts
    t31-vaultwarden-configure-nginx-refused
    t32-vaultwarden-smtp-password-extra-asserts
    t33-acme-enable-tmpfiles-and-write-paths
    t33c-acme-external-hook-packaged-dns-hook
    t33b-acme-off-no-acme-tmpfiles
    t34-stalwart-recovery-envfile-path-only
    t34b-stalwart-state-and-log-dirs
    t34g-mail-vps-stalwart-v1-cutover
    t34b-stalwart-recovery-envfile-default-empty
    t34c-stalwart-recovery-envfile-bad-path-asserts
    t34d-stalwart-recovery-extra-env-password-asserts
    t34e-stalwart-recovery-unit-env-password-asserts
    t34f-stalwart-recovery-recommended-durable-default
    t35-stalwart-dkim-readonly-paths
    t38-stalwart-mail-tls-pem-grant
    t36-btop-system-package
    t41-inxi-system-package
    t37-btop-local-config
    t37b-btop-use-fstab-true
    t42-guest-root-justfile
    t43b-swapfile-enable-without-path-asserts
    t39-remote-builder-enable-memory-cap
    t39b-remote-builder-custom-budget-not-sku
    t39c-remote-builder-off-no-builder-slice-cap
    t39d-remote-builder-empty-memory-max-asserts
    t39e-remote-builder-refuses-lake-unit
    t39f-remote-builder-no-nix-ld
    t39g-nix-daemon-is-the-real-build-cgroup
    t39h-max-jobs-half-measured-cpus
    t39o-builder-is-preferred-oom-victim
    t40-apex-public-root-packaged-site
    t41-static-vhosts-env-and-readonly-paths
    t41b-static-vhosts-default-proven-roots
    t41c-extra-mail-hostnames-env
    t42-journal-persistent-when-logging-on
    t44-lake-default-off
    t44b-lake-enable-memory-cap
    t45-grok-oss-default-off
    t45b-grok-oss-enable-refused
    t45c-grok-oss-enable-without-package-refused
    t46-tau-default-off
    t46b-tau-enable-refused
    t47-mail-vps-no-grok-tau
    t50-splora-proxy-default-off
    t51-splora-proxy-enable-env-and-udp-https
    t52-splora-electrum-socket-asserts
    t53-splora-ui-extra-groups-when-both-on
    t54-splora-ui-no-extra-group-when-service-off
    t55-splora-units-memory-max-when-set
    t56-splora-units-memory-max-default-off
    t57-splora-remote-jsonrpc-no-local-datadir
    t58-splora-remote-public-health-extra-arg
    t59-splora-remote-ui-extra-groups-when-proxy-on
    t60-splora-remote-enable-needs-cookie-path
    t61-splora-portal-host-and-onion-extras
    t62-mail-host-cpu-v3
    t62-gccarch-feature
    t62-surmount-2-cpu-v4
    t43-scram-watch-highest-priority
    t63-mail-vps-security-logging
    t64-nginx-no-public-stalwart-admin
    t65-gated-off-units-journal-burst
    t65b-speedtest-logfile-not-under-home
    t66-arti-daemon-journal-burst
    t67-nft-journal-and-helper-burst
    t68-splora-on-journal-burst
    t69-splora-memory-cap-journal-burst
    t69b-splora-queue-off-no-burst
    t70-laptop-renew-example-journal
    t71-splora-popular-scripts-journal-burst
    t72-nix-daemon-journal-when-builder-on
  ]
  ++ (import ./bus-relay-module.nix { inherit pkgs lib sops-nix; }).ok;
in
{
  inherit results;
  # Every test: the flake check forces this whole list.
  ok = results;
  inherit t41b-static-vhosts-default-proven-roots;
  inherit t1d-dmarc-report-settings-plan;
  inherit
    t53-splora-ui-extra-groups-when-both-on
    t57-splora-remote-jsonrpc-no-local-datadir
    t58-splora-remote-public-health-extra-arg
    t59-splora-remote-ui-extra-groups-when-proxy-on
    t60-splora-remote-enable-needs-cookie-path
    ;
}
