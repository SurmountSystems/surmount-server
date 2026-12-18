# Stalwart Mail Server wiring for Surmount (engine 0.16+).
#
# Module path: services.stalwart (Surmount-owned in modules/stalwart-service.nix;
# both stock paths dual-disabled there: stalwart-mail.nix + stalwart.nix).
# Option name matches stock nixpkgs 26.05; Surmount still owns 0.16 config.json
# (not the stock TOML module body). Unit remains stalwart-mail.service.
#
# Stalwart owns SMTP/IMAP/JMAP/ManageSieve (and collab protocols). We do not
# reimplement an MTA. Management UI and operator tooling live in the Rust crate
# + docs + stalwart-cli.
#
# P1 product edge (operator lock): public clearnet :80/:443 belong to
# management-ui (Axum rustls), not Stalwart. Stalwart first-boot may still
# insert HTTPS :443; free it with the apply plan under /etc/surmount/stalwart/
# (nix/stalwart/) before public B1. Mail ports stay on Stalwart.
# See docs/EDGE_AND_TLS.md, docs/OPS.md.
#
# 0.16 config model (read UPGRADING notes in the pinned tag):
#   - On disk: only config.json describing the DataStore (here: RocksDB path).
#   - Everything else (listeners, domains, accounts, spam, TLS, webui URL)
#     lives in the datastore as JMAP objects. First boot with an empty store
#     inserts upstream safe defaults (SMTP :25, submissions :465, IMAPS :993,
#     ManageSieve :4190, HTTP :8080, HTTPS :443, POP3S :995).
#   - Day-2 config: WebUI or `stalwart-cli apply` (declarative plan files).
#   - Docs: https://stalw.art/docs/  and tag UPGRADING/v0_16.md
#
# Store layout (Surmount provisional choice, not "because nixpkgs said so"):
#   docs/DATASTORES.md  - four-store model, RocksDB ops, backup consistency
#   One RocksDB at ${mailDataDir}/db for data+blob+fts+lookup roles.
# Override storePath / configFile only with a DATASTORES update the same turn.
#
# Spam-filter and WebUI FODs are packaged under pkgs.stalwart-mail.spam-filter
# and pkgs.stalwart-mail.webui. Upstream first-boot defaults may still try
# GitHub for webui.zip / spam rules until you point Application.resource_url
# and spam rules at file:// paths via apply. See .grok/joins/stalwart-current.md.

{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.surmount;
  inherit (lib) mkIf mkMerge concatMapStringsSep;
  allDomains = [ cfg.primaryDomain ] ++ cfg.additionalDomains;

  spamFilter = config.services.stalwart.package.spam-filter or null;
  webui = config.services.stalwart.package.webui or null;

  # Google's published mail netblocks (SPF records _netblocks.google.com and
  # _netblocks2.google.com, read 2026-12-07). Gmail forwarding for
  # cryptoquick.com arrives from these. Stalwart 0.16 keeps its ban list and
  # allow list in the datastore, so Nix cannot set them directly. This list is
  # rendered into an `apply` plan under /etc/surmount/stalwart/ for the
  # operator to run. Public provider CIDRs only, never host or client IPs.
  # Docs: https://stalw.art/docs/server/auto-ban/ (Exemptions)
  googleMailNetblocks = [
    "74.125.0.0/16" # _netblocks.google.com
    "209.85.128.0/17" # _netblocks.google.com
    "2001:4860:4000::/36" # _netblocks2.google.com
    "2404:6800:4000::/36" # _netblocks2.google.com
    "2607:f8b0:4000::/36" # _netblocks2.google.com
    "2800:3f0:4000::/36" # _netblocks2.google.com
    "2a00:1450:4000::/36" # _netblocks2.google.com
    "2c0f:fb50:4000::/36" # _netblocks2.google.com
  ];
  googleMailAllowPlan =
    builtins.toJSON {
      "@type" = "upsert";
      object = "AllowedIp";
      matchOn = [ "address" ];
      value = builtins.listToAttrs (
        map (cidr: {
          name = "google-" + builtins.replaceStrings [ "." "/" ":" ] [ "-" "-" "-" ] cidr;
          value = {
            address = cidr;
            reason = "Google mail netblock (Gmail forwarding); never auto-ban";
          };
        }) googleMailNetblocks
      );
    }
    + "\n";

  # Outbound DMARC reports (SER-20). One singleton update, so a re-run
  # converges. Inline text so flake eval does not depend on a new untracked
  # source file. Operator-run, not auto-applied (needs an admin token).
  # failureSendFrequency "false" turns ruf (failure) reports off. Aggregate
  # (rua) reports stay daily; the constant is bare, not quoted. Both are
  # DmarcReportSettings fields in Stalwart 1.2.4. See README-dmarc-reports.txt.
  # Docs: https://stalw.art/docs/ref/object/dmarc-report-settings
  #       https://stalw.art/docs/mta/reports/dmarc
  dmarcReportSettingsPlan =
    builtins.toJSON {
      "@type" = "update";
      object = "DmarcReportSettings";
      value = {
        failureSendFrequency."else" = "false";
        aggregateSendFrequency."else" = "daily";
      };
    }
    + "\n";

  # pkgs/build-support/trivial-builders/default.nix reads
  # shellcheck-minimal.compiler inside writeShellApplication. The
  # pre-switch option default calls that helper. This script does not.
  preSwitchCheckScript = lib.concatLines (
    lib.mapAttrsToList (name: text: ''
      # pre-switch check ${name}
      set +e
      (
        set -e
        ${text}
      ) >&2
      _rc=$?
      set -e
      if [ "$_rc" -ne 0 ]; then
        echo "Pre-switch check '${name}' failed" >&2
        exit 1
      fi
    '') config.system.preSwitchChecks
  );
in
{
  # nixos/modules/system/activation/pre-switch-check.nix
  disabledModules = [
    "system/activation/pre-switch-check.nix"
  ];

  options.system.preSwitchChecks = lib.mkOption {
    default = { };
    type = lib.types.attrsOf lib.types.str;
    description = ''
      Shell fragments run before a switch to this system. A failing
      fragment aborts the switch. The new configuration path and the
      switch action are the first and second arguments.
    '';
  };

  options.system.preSwitchChecksScript = lib.mkOption {
    type = lib.types.pathInStore;
    internal = true;
    readOnly = true;
    default = lib.getExe (pkgs.writeShellScriptBin "pre-switch-checks" preSwitchCheckScript);
  };

  config = mkIf cfg.enable (mkMerge [
    {
      services.stalwart = {
        enable = true;
        # Prefer Surmount networking.nix as firewall SoT (mail + Axum edge).
        # openFirewall never includes product :443 (mail-plane only if forced).
        openFirewall = lib.mkDefault false;
        dataDir = cfg.mailDataDir;
        storeType = "RocksDb";
        # mkDefault: surmount.stalwartStoreMigrate.cutover retargets this to the
        # migrated v1 store (modules/stalwart-store-migrate.nix).
        storePath = lib.mkDefault "${cfg.mailDataDir}/db";

        # Hostname for logs / defaults. Public URL can be set later.
        extraEnvironment = {
          STALWART_HOSTNAME = cfg.mailHostname;
        };

        # Recommended default: durable recovery EnvironmentFile (path only).
        # Unit uses EnvironmentFile=-path so a missing file after strip does
        # not fail start. Operator can set "" in host-local to opt out.
        # Password body never enters Nix. See docs/OPS.md.
        recoveryAdminEnvFile = lib.mkDefault "/var/lib/surmount/secrets/stalwart/recovery.env";

        # settings is accepted-and-ignored (0.16 has no TOML). Kept empty so
        # greps for server.listener in this repo do not pretend we still
        # declaratively pin binds here; defaults come from first-boot JMAP.
      };

      # ProtectSystem=strict only grants dataDir write. Dual-sign File PEMs
      # live under Domain B /var/lib/surmount/secrets/mail/dkim/. Mail-plane
      # TLS File PEMs are copies under secrets/mail/tls (Axum keeps
      # secrets/tls, key 0600). Missing path is ignored by systemd
      # ReadOnlyPaths.
      systemd.services.stalwart-mail.serviceConfig.ReadOnlyPaths = [
        "/var/lib/surmount/secrets/mail/dkim"
        "/var/lib/surmount/secrets/mail/tls"
        "/var/lib/surmount/secrets/tls"
      ];

      # Axum TLS key is 0600 surmount-ui (owner-only). Stalwart reads copies
      # under secrets/mail/tls (0600 stalwart-mail). Group surmount-tls remains
      # for the public cert leaf (0640). Do not put PEM bodies in Nix.
      users.groups.surmount-tls = { };
      users.users.stalwart-mail.extraGroups = [ "surmount-tls" ];
      systemd.services.stalwart-mail.serviceConfig.SupplementaryGroups = [ "surmount-tls" ];
      systemd.services.surmount-management-ui.serviceConfig.SupplementaryGroups =
        lib.mkIf cfg.managementUi.enable
          [ "surmount-tls" ];

      # Binary + CLI + official 0.16 Maildir importer (Vandelay) + wrapper.
      environment.systemPackages = [
        config.services.stalwart.package
        pkgs.stalwart-cli
        pkgs.vandelay
        pkgs.surmount-mail-import
        # Post-switch smoke + deploy bins on PATH after this generation.
        pkgs.surmount-deploy-host
      ];

      # Drop hermetic resource paths for operators (not auto-consumed by 0.16
      # until pointed at via apply / WebUI). P1 free-:443 apply plan is
      # operator-run after first boot (not auto-applied; needs admin token).
      environment.etc = lib.mkMerge [
        {
          "surmount/mail-domains.txt".text = concatMapStringsSep "\n" (d: d) allDomains + "\n";
          "surmount/stalwart/free-public-443-for-axum-edge.ndjson".source =
            ../nix/stalwart/free-public-443-for-axum-edge.ndjson;
          # 1.x store after stalwart-migrate has no 'report' delivery schedule
          # (the 0.16 MtaDeliverySchedule singleton was unreadable). Without it
          # every DMARC/TLS report logs "Strategy not found" and is never sent.
          "surmount/stalwart/report-delivery-schedule.ndjson".source =
            ../nix/stalwart/report-delivery-schedule.ndjson;
          # 1.x Application resourceUrl must stay on the Nix-managed zip.
          "surmount/stalwart/webui-resource.ndjson".source = ../nix/stalwart/webui-resource.ndjson;
          "surmount/stalwart/README-free-public-443.txt".source = ../nix/stalwart/README-free-public-443.txt;
          # DKIM Day-1: Ed25519 example apply plan + host runbook (operator
          # applies after valid stalwart-token). Private key is Domain B path,
          # never in git.
          "surmount/stalwart/dkim-signature-ed25519-stalwart.example.ndjson".source =
            ../nix/stalwart/dkim-signature-ed25519-stalwart.example.ndjson;
          "surmount/stalwart/dkim-signature-rsa-stalwart.example.ndjson".source =
            ../nix/stalwart/dkim-signature-rsa-stalwart.example.ndjson;
          "surmount/stalwart/README-dkim-surmount-systems.txt".source =
            ../nix/stalwart/README-dkim-surmount-systems.txt;
          "surmount/stalwart/mail-plane-tls-le-pems.example.ndjson".source =
            ../nix/stalwart/mail-plane-tls-le-pems.example.ndjson;
          "surmount/stalwart/README-mail-plane-tls.txt".source = ../nix/stalwart/README-mail-plane-tls.txt;
          # Inline text so flake eval does not depend on a new untracked source
          # file. Default is already Argon2id; this is a host-visible pin.
          "surmount/stalwart/README-mailbox-password-argon2id.txt".text = ''
            Mailbox password hashing (Stalwart 0.16.15)

            The services console POST /api/v1/accounts/password sends the plaintext
            password over the authenticated operator session to loopback Stalwart.
            The engine hashes it. Surmount does not pre-hash in the browser or Axum.

            Stalwart Authentication.passwordHashAlgorithm default is argon2id.
            That is the 0.16.15 source default (PasswordHashAlgorithm::Argon2id)
            and the public docs default.

            Existing empty mailbox credentials stay empty until you set a password
            on /mail. Changing the algorithm does not rewrite stored hashes.

            Verify (on the host, with a Stalwart-accepted token):

              stalwart-cli get Authentication

            Optional pin (only if the field is not already argon2id):

              stalwart-cli update Authentication --field passwordHashAlgorithm=argon2id

            Docs: https://stalw.art/docs/auth/authentication/password/
                  https://stalw.art/docs/ref/object/authentication/#passwordhashalgorithm
                  (accessed: 2026-08-14)
                  docs/SECURITY.md (Mailbox password hashing)
          '';
          "surmount/stalwart/README-imap-timeout-anonymous.txt".text = ''
            IMAP unauthenticated timeout (Stalwart Imap singleton)

            Stalwart ends an IMAP session that is still NotAuthenticated when
            the next client read waits longer than timeoutAnonymous. The server
            writes: * BYE Connection timed out.

            Evolution shows that BYE as Failed to authenticate even when the
            mailbox password is already set. A first open of a large imported
            mailbox (cert exception, extra IMAP connections, folder scan) can
            sit longer than the engine default of 60000 ms (one minute).

            Product pin for this host: timeoutAnonymous = 1800000 (30 minutes),
            matching timeoutAuthenticated. Datastore field; survives deploy.
            First-boot empty store still starts at 60000 until this is applied.

            Verify (on the host, with a Stalwart-accepted token):

              stalwart-cli get Imap --fields timeoutAnonymous,timeoutAuthenticated --json

            Optional pin (only if timeoutAnonymous is still 60000):

              stalwart-cli update Imap --field timeoutAnonymous=1800000

            Docs: https://stalw.art/docs/email/settings/imap/
                  https://stalw.art/docs/ref/object/imap#timeoutanonymous
                  (accessed: 2026-08-14)
          '';
          # Inline text so flake eval does not depend on a new untracked source
          # file. Operator-run, not auto-applied (needs an admin token).
          "surmount/stalwart/allowed-ip-google-mail.ndjson".text = googleMailAllowPlan;
          "surmount/stalwart/README-allowed-ip-google-mail.txt".text = ''
            Stop Stalwart auto-ban from blocking Gmail forwarders (AllowedIp)

            Stalwart 0.16 bans an address by writing a BlockedIp object to the
            datastore. Allowed addresses and networks (AllowedIp objects) are
            never banned or blocked. Bans are permanent unless a ban period is
            set. config.json cannot hold either list, so apply this plan by hand:

              export STALWART_URL=http://127.0.0.1:8080
              stalwart-cli apply --file /etc/surmount/stalwart/allowed-ip-google-mail.ndjson --dry-run
              stalwart-cli apply --file /etc/surmount/stalwart/allowed-ip-google-mail.ndjson
              stalwart-cli create Action/ReloadSettings

            The allow list only takes effect after ReloadSettings or a restart
            (upstream issue stalwartlabs/stalwart#3208 reports it can need a
            restart on 0.16.11). Allowed addresses are never blocked, so this
            also lifts existing bans on those addresses. To tidy the ban list:

              stalwart-cli query BlockedIp --where address=209.85
              stalwart-cli delete BlockedIp --ids <id> ...
              stalwart-cli create Action/ReloadBlockedIps

            Check which category banned them (reason field) before deleting.

            Docs: https://stalw.art/docs/server/auto-ban/
                  https://stalw.art/docs/ref/object/allowed-ip/
                  https://stalw.art/docs/faq/networking/
                  (accessed: 2026-12-07)
          '';
          # Operator-run, not auto-applied (needs an admin token). Keys are the
          # DmarcReportSettings fields of Stalwart 1.2.4 (see the README below).
          "surmount/stalwart/dmarc-report-settings.ndjson".text = dmarcReportSettingsPlan;
          "surmount/stalwart/README-dmarc-reports.txt".text = ''
            DMARC report clutter at noreply-dmarc (SER-20)

            Problem (read 2026-12-16 from DNS and the Stalwart 1.2.4 source):
            Stalwart sends DMARC failure (ruf) reports and aggregate (rua) reports
            from noreply-dmarc@ the report domain. Popmenu publishes
            p=reject; ruf=mailto:dmarc@popmenu.com; fo=1 and that mailbox is full
            (554 5.2.2), so each failure report bounces back to noreply-dmarc@.

            What the plan changes (DmarcReportSettings singleton, one update):

              failureSendFrequency   {"else":"false"}   no ruf reports at all
              aggregateSendFrequency {"else":"daily"}   rua reports kept, daily

            Why these values:
              - failureSendFrequency: the docs say "false disables failure
                reports". In v1.2.4 the field is parsed as a Rate, and only a
                [count, period] pair parses (crates/common/src/expr/mod.rs,
                TryFrom<Variable> for Rate), and the failure branch needs that
                Rate (crates/smtp/src/reporting/dmarc.rs, send_dmarc_report).
              - aggregateSendFrequency: constants are written bare. A quoted
                value is not a valid frequency and silently disables reports.
              - Aggregate reports cannot be limited to mail that passed SPF or
                DKIM. The field is evaluated per received message with only
                session variables (sender, sender_domain, rcpt, rcpt_domain,
                remote_ip, listener, asn, country and similar), never an SPF,
                DKIM or DMARC result, and v1.2.4 records every message that asks
                for reports. There is no setting for it.

            Docs: https://stalw.art/docs/ref/object/dmarc-report-settings
                  https://stalw.art/docs/mta/reports/dmarc
                  https://stalw.art/docs/mta/reports/overview
                  Source tag v1.2.4 (efe45e298babd96a7c20118bdb465990ff73a754),
                  mail-auth 0.17.x failure_report() for the fo= logic
                  (accessed: 2026-12-16)

            Apply (operator, on the host, with a Stalwart-accepted token):

              export STALWART_URL=http://127.0.0.1:8080
              stalwart-cli apply --file /etc/surmount/stalwart/dmarc-report-settings.ndjson --dry-run
              stalwart-cli apply --file /etc/surmount/stalwart/dmarc-report-settings.ndjson
              stalwart-cli create Action/ReloadSettings
              stalwart-cli get DmarcReportSettings --fields failureSendFrequency,aggregateSendFrequency --json

            Bounces already addressed to noreply-dmarc@:
            A failed report makes Stalwart build a DSN to the report's return path,
            noreply-dmarc@ the report domain. The DSN recipient goes through the
            same resolution as inbound mail (crates/smtp/src/queue/spool.rs,
            expand_and_add_recipient calls rcpt_resolve with catch-all allowed).
            The order is: account address or alias, mailing list, then the
            domain catchAllAddress, then unknown (dropped as a double bounce).
            So a bounce can only reach a mailbox through one of the first three.
            The registry is not in this repo, so find which one on the host
            (read-only):

              stalwart-cli query Domain --fields id,name,catchAllAddress --json
              stalwart-cli query Account --fields id,name,aliases --json
              stalwart-cli query MailingList --fields id,name,aliases,recipients --json

            Look for noreply-dmarc in any aliases, and for a non-empty
            catchAllAddress on the report domain. Remove that alias or list. If
            it is the catch-all, every unknown local address lands there, so
            clearing it is a policy choice for the operator, not a default.
            Once ruf is off, only aggregate reports to rua addresses that reject
            or no longer exist can still bounce. The other report senders use
            noreply-dkim@, noreply-spf@ and noreply-tls@ with the same routing
            and are unchanged here.

            Docs: https://stalw.art/docs/email/addresses/
                  (accessed: 2026-12-16)
          '';
        }
        (lib.mkIf (spamFilter != null) {
          # spam-filter 3.0.3 and later publish only the rules archive.
          "surmount/stalwart/spam-filter-rules.json.gz".source = "${spamFilter}/spam-filter-rules.json.gz";
        })
        (lib.mkIf (webui != null) {
          "surmount/stalwart/webui.zip".source = "${webui}/webui.zip";
        })
      ];

      # Staging area for operator-copied Maildir trees (not auto-imported).
      # z heals durable Axum TLS leaves (cert 0640, key 0600 owner-only) and
      # Stalwart copies under mail/tls.
      systemd.tmpfiles.rules = [
        "d ${cfg.stateDir} 0750 root root - -"
        "d ${cfg.stateDir}/import 0750 root root - -"
        "d ${cfg.stateDir}/import/maildir 0700 root root - -"
        "d ${cfg.stateDir}/import/vandelay 0700 root root - -"
        "d ${cfg.secrets.durableMaterialDir}/mail/tls 0750 stalwart-mail stalwart-mail -"
        "z ${cfg.secrets.durableMaterialDir}/tls/cert.pem 0640 surmount-ui surmount-tls -"
        "z ${cfg.secrets.durableMaterialDir}/tls/key.pem 0600 surmount-ui surmount-tls -"
        "z ${cfg.secrets.durableMaterialDir}/mail/tls/cert.pem 0640 stalwart-mail stalwart-mail -"
        "z ${cfg.secrets.durableMaterialDir}/mail/tls/key.pem 0600 stalwart-mail stalwart-mail -"
      ];

      system.activationScripts.surmount-mail-tls-copy = {
        deps = [
          "users"
          "groups"
        ];
        text = ''
          srcCert="${cfg.secrets.durableMaterialDir}/tls/cert.pem"
          srcKey="${cfg.secrets.durableMaterialDir}/tls/key.pem"
          dst="${cfg.secrets.durableMaterialDir}/mail/tls"
          if [ -f "$srcCert" ] && [ -f "$srcKey" ]; then
            mkdir -p "$dst"
            chmod 0750 "$dst"
            chown stalwart-mail:stalwart-mail "$dst"
            install -o stalwart-mail -g stalwart-mail -m 0640 "$srcCert" "$dst/cert.pem"
            install -o stalwart-mail -g stalwart-mail -m 0600 "$srcKey" "$dst/key.pem"
          fi
        '';
      };
    }

    {
      system.activationScripts.surmount-mail-hint.text = ''
        echo "surmount: mail domains -> /etc/surmount/mail-domains.txt"
        echo "surmount: import helper -> surmount-mail-import-maildir"
        echo "surmount: Stalwart 0.16 config.json (DataStore only); management on :8080 after first-boot defaults"
        echo "surmount: hermetic FODs (wire via apply/WebUI) -> /etc/surmount/stalwart/"
        echo "surmount: P1 free public :443 for Axum -> /etc/surmount/stalwart/free-public-443-for-axum-edge.ndjson"
        echo "surmount: product clearnet HTTPS is management-ui, not Stalwart :443"
      '';
    }
  ]);
}
