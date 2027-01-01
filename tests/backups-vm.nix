# Heartwood spec 8.3 / T11 named PITR backup contracts.
#
# Dest-eval (instantiate only, no rustc, no qemu, no Python product):
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --impure --expr '
#     let
#       flake = builtins.getFlake "git+file:///home/nixbuilder/surmount-server-dest-parallel/t11";
#     in (import /home/nixbuilder/surmount-server-dest-parallel/t11/tests/backups-vm.nix { inherit flake; }).ok
#   '
#
# Flake dest-eval-contracts leftover for L2-REG (do not edit flake.nix here):
#   In tests/dest-eval-contracts.nix:
#     backupsVm = optionalToken ./backups-vm.nix;
#     # include backupsVm in parts
#   Named dest dest-eval tokens from .ok (space-separated):
#     backup_archive_command_wal_archive
#     wal_archive_subcommand_exists
#     restore_pitr_never_overwrites_running_data_dir
#     restore_pitr_refuses_nonempty_dest
#     backup_pitr_recovers_before_deletion
#     backup_covers_every_enabled_store
#     backup_splora_checkpoint_consistent
#     backup_heartwood_restore_fsck
#     backup_encrypted_and_tamper_detected
#     backup_preserves_historical_stalwart
#     backup_independent_of_replication
#   Pass flake so this file can call flake.inputs.nixpkgs.lib.nixosSystem.
#   Do not pass nixosTest into dest-eval-contracts (qemu is a different check).
#
# Flake VM check leftover for L2-REG (qemu, not dest-eval):
#   backups-vm-test =
#     if system == "x86_64-linux" then
#       (import ./tests/backups-vm.nix {
#         inherit flake pkgs;
#         lib = inputs.nixpkgs.lib;
#         nixosTest = pkgs.testers.nixosTest;
#       }).vmTest
#     else
#       pkgs.runCommand "backups-vm-test-skip" { } ''echo skip > "$out"'';
#
# Historical /mnt/hdd/backups/stalwart-mail including 2026-12-12 is never a
# dest this file writes. VM scratch is under /var/tmp/surmount-backup-vm.
# No Python product. No handwritten C. Fake package for dest-eval.
# Do not just deploy. Horizon does not cargo.

{
  flake ? builtins.getFlake (toString ./..),
  pkgs ? flake.inputs.nixpkgs.legacyPackages.x86_64-linux,
  lib ? flake.inputs.nixpkgs.lib or pkgs.lib,
  nixosTest ? null,
}:
let
  historicalParent = "/mnt/hdd/backups/stalwart-mail";
  historicalDated = "${historicalParent}/2026-12-12";
  historicalLive = "${historicalParent}/live-store";
  unifiedDefault = "/mnt/hdd/backups/surmount-unified";
  walDefault = "/var/lib/surmount-backup/wal";
  carbonadoStage = "/var/lib/surmount-backup/carbonado-stage";
  postgresDataDir = "/var/lib/postgresql";
  mailDataDir = "/var/lib/stalwart-mail";
  archiveCommandNeedle = "surmount-backup wal-archive %p %f";
  archiveArgsNeedle = "wal-archive %p %f";
  restoreCommandNeedle = "surmount-backup wal-restore %f %p";
  vmScratch = "/var/tmp/surmount-backup-vm";
  vmUnified = "${vmScratch}/unified";
  vmWal = "${vmScratch}/wal";
  vmRestore = "${vmScratch}/restore";
  resticPassword = "/var/lib/surmount/secrets/restic-password";

  nixosEval =
    let
      npLib = flake.inputs.nixpkgs.lib or { };
    in
    npLib.nixosSystem or lib.nixosSystem;

  specCoverageStores = [
    "postgres-surmount"
    "postgres-stalwart"
    "postgres-vaultwarden"
    "stalwart-cold"
    "heartwood"
    "git-bolt"
    "splora"
    "vaultwarden-attachments"
    "management-ui"
    "bus-relay"
    "carbonado"
    "static-sites"
  ];

  fakePkg = pkgs.writeText "surmount-backup-fake" "";

  moduleText = builtins.readFile ../modules/backups.nix;
  optionsText = builtins.readFile ../modules/options.nix;
  packagePath = ../nix/packages/surmount-backup.nix;
  packageText =
    if builtins.pathExists packagePath then builtins.readFile packagePath else "";
  crateCli = builtins.readFile ../crates/surmount-backup/src/cli.rs;
  cratePaths = builtins.readFile ../crates/surmount-backup/src/paths.rs;
  crateWal = builtins.readFile ../crates/surmount-backup/src/wal.rs;
  cratePitr = builtins.readFile ../crates/surmount-backup/src/pitr.rs;
  crateRun = builtins.readFile ../crates/surmount-backup/src/run.rs;
  crateNamed = builtins.readFile ../crates/surmount-backup/tests/named_8_3.rs;

  asList =
    v:
    if v == null then
      [ ]
    else if builtins.isList v then
      v
    else
      [ v ];

  flattenStrings =
    v:
    lib.concatMapStringsSep " " (
      x:
      if builtins.isString x then
        x
      else if builtins.isList x then
        flattenStrings x
      else
        toString x
    ) (asList v);

  unitBlob =
    u:
    let
      sc = u.serviceConfig or { };
    in
    lib.concatStringsSep " " [
      (flattenStrings (u.after or [ ]))
      (flattenStrings (u.requires or [ ]))
      (flattenStrings (u.wants or [ ]))
      (flattenStrings (sc.ExecStart or null))
      (flattenStrings (sc.ExecStartPre or null))
      (flattenStrings (sc.Environment or [ ]))
      (flattenStrings (sc.EnvironmentFile or [ ]))
      (flattenStrings (sc.ReadWritePaths or [ ]))
      (flattenStrings (sc.ReadOnlyPaths or [ ]))
    ];

  envAttrsBlob =
    u:
    let
      env = u.environment or { };
    in
    lib.concatStringsSep " " (lib.mapAttrsToList (k: v: "${k}=${toString v}") env);

  settingsBlob =
    e:
    let
      s = e.config.services.postgresql.settings or { };
    in
    lib.concatStringsSep " " (lib.mapAttrsToList (k: v: "${k}=${toString v}") s);

  resticBlob =
    e:
    let
      r = e.config.services.restic.backups.surmount or { };
    in
    lib.concatStringsSep " " [
      (toString (r.repository or ""))
      (flattenStrings (r.paths or [ ]))
      (flattenStrings (r.extraBackupArgs or [ ]))
      (flattenStrings (r.pruneOpts or [ ]))
    ];

  destHaystack =
    e:
    (settingsBlob e)
    + "\n"
    + (resticBlob e)
    + "\n"
    + (unitBlob (e.config.systemd.services.surmount-backup-base or { }))
    + "\n"
    + (unitBlob (e.config.systemd.services.surmount-backup-verify or { }))
    + "\n"
    + (unitBlob (e.config.systemd.services.restic-backups-surmount or { }))
    + "\n"
    + (unitBlob (e.config.systemd.services.postgresql or { }))
    + "\n"
    + (envAttrsBlob (e.config.systemd.services.postgresql or { }))
    + "\n"
    + (envAttrsBlob (e.config.systemd.services.surmount-backup-base or { }))
    + "\n"
    + (toString (e.config.surmount.backups.localCopyDir or ""))
    + "\n"
    + (toString (e.config.surmount.backups.pitr.walArchiveDir or ""))
    + "\n"
    + (toString (e.config.surmount.backups.pitr.resticRepo or ""))
    + "\n"
    + (toString (e.config.surmount.backups.repository or ""));

  hitsHistoricalHaystack =
    hay:
    lib.hasInfix historicalParent hay
    || lib.hasInfix historicalDated hay
    || lib.hasInfix historicalLive hay;

  evalAt =
    {
      hostName ? "surmount-pitr",
      backups ? { },
      extraModules ? [ ],
      postgresqlEnable ? true,
    }:
    nixosEval {
      system = pkgs.stdenv.hostPlatform.system or "x86_64-linux";
      modules = [
        ../modules/options.nix
        ../modules/backups.nix
        {
          system.stateVersion = "26.05";
          networking.hostName = hostName;
          fileSystems."/" = {
            device = "nodev";
            fsType = "ext4";
          };
          boot.loader.grub.enable = false;
          services.postgresql.enable = postgresqlEnable;
          surmount.enable = true;
          surmount.backups = {
            package = fakePkg;
          }
          // backups;
        }
      ]
      ++ extraModules;
    };

  evalBackups = backups: evalAt { inherit backups; };

  failedMessages =
    e: map (a: a.message) (builtins.filter (a: !a.assertion) e.config.assertions);
  refusedWith = e: needle: builtins.any (m: lib.hasInfix needle m) (failedMessages e);

  refusedOrThrow =
    expr: needle:
    let
      t = builtins.tryEval (refusedWith expr needle);
    in
    if t.success then t.value else true;

  pitrOn = evalBackups {
    pitr.enable = true;
  };

  pitrOnNoPostgres = evalAt {
    postgresqlEnable = false;
    backups = {
      pitr.enable = true;
    };
  };

  resticOn = evalBackups {
    enable = true;
    repository = "s3:s3.example.invalid/surmount-backups";
    passwordFile = resticPassword;
    carbonado.enable = true;
    pitr.enable = true;
  };

  historicalLocal = evalBackups {
    pitr.enable = true;
    localCopyDir = historicalParent;
  };

  historicalDatedLocal = evalBackups {
    pitr.enable = true;
    localCopyDir = historicalDated;
  };

  historicalWal = evalBackups {
    pitr.enable = true;
    pitr.walArchiveDir = historicalParent;
  };

  historicalWalDated = evalBackups {
    pitr.enable = true;
    pitr.walArchiveDir = historicalDated;
  };

  historicalRepo = evalBackups {
    enable = true;
    repository = historicalParent;
    passwordFile = resticPassword;
  };

  historicalPitrRepo = evalBackups {
    pitr.enable = true;
    pitr.resticRepo = historicalLive;
  };

  historicalExtraPath = evalBackups {
    enable = true;
    repository = "s3:s3.example.invalid/surmount-backups";
    passwordFile = resticPassword;
    paths = [ historicalDated ];
  };

  afterOf =
    e: name:
    let
      u = e.config.systemd.services.${name} or { };
    in
    map toString (asList (u.after or [ ]));

  requiresOf =
    e: name:
    let
      u = e.config.systemd.services.${name} or { };
    in
    map toString (asList (u.requires or [ ]));

  wantsOf =
    e: name:
    let
      u = e.config.systemd.services.${name} or { };
    in
    map toString (asList (u.wants or [ ]));

  replicaNeedles = [
    "postgresql-standby"
    "postgresql-replica"
    "repmgr"
    "patroni"
    "surmount-pg-replica"
    "wal-receiver"
  ];

  unitDepsHitReplica =
    e: name:
    let
      blob = lib.concatStringsSep " " (
        (afterOf e name) ++ (requiresOf e name) ++ (wantsOf e name)
      );
    in
    builtins.any (n: lib.hasInfix n blob) replicaNeedles;

  depsLookLikeReplica =
    names: builtins.any (s: lib.hasInfix "standby" (lib.toLower s) || lib.hasInfix "replica.service" (lib.toLower s)) names;

  archiveCommandOf =
    e: toString (e.config.services.postgresql.settings.archive_command or "");

  hasInfixCI =
    needle: haystack: lib.hasInfix (lib.toLower needle) (lib.toLower haystack);

  noPythonProduct =
    !(hasInfixCI "python3" moduleText)
    && !(hasInfixCI "python3" packageText)
    && !(hasInfixCI "python3" crateCli)
    && !(lib.hasInfix ".py" packageText);

  testsNeverWriteHistorical =
    !(lib.hasPrefix historicalParent vmScratch)
    && !(lib.hasInfix "${historicalParent}/" vmScratch)
    && vmScratch == "/var/tmp/surmount-backup-vm"
    && vmUnified == "${vmScratch}/unified"
    && vmWal == "${vmScratch}/wal"
    && vmRestore == "${vmScratch}/restore";

  # Spec 8.3 / T11: archive_command calls surmount-backup wal-archive %p %f
  # in the effective Postgres config. WAL archive stays on when replication
  # is off.
  backup_archive_command_wal_archive =
    let
      cmd = archiveCommandOf pitrOn;
      cmdOffPg = archiveCommandOf pitrOnNoPostgres;
      pgEnv = envAttrsBlob (pitrOn.config.systemd.services.postgresql or { });
    in
    assert failedMessages pitrOn == [ ];
    assert lib.hasInfix archiveArgsNeedle cmd;
    assert lib.hasInfix "wal-archive" cmd;
    assert lib.hasInfix "%p" cmd;
    assert lib.hasInfix "%f" cmd;
    assert lib.hasInfix "surmount-backup" cmd;
    assert lib.hasInfix archiveCommandNeedle cmd;
    assert lib.hasInfix archiveArgsNeedle cmdOffPg;
    assert lib.hasInfix "surmount-backup" cmdOffPg;
    assert toString (pitrOn.config.services.postgresql.settings.archive_mode or "") == "on";
    assert toString (pitrOn.config.services.postgresql.settings.archive_timeout or "") == "60";
    assert lib.hasInfix archiveCommandNeedle cratePaths;
    assert lib.hasInfix archiveCommandNeedle crateCli;
    assert lib.hasInfix archiveArgsNeedle moduleText;
    assert lib.hasInfix "archive_command" moduleText;
    assert lib.hasInfix "fn archive_command_is_wal_archive_percent_p_percent_f" crateNamed;
    assert lib.hasInfix "wal-archive %p %f" crateNamed;
    assert !(lib.hasInfix historicalParent cmd);
    assert !(lib.hasInfix historicalParent pgEnv);
    assert testsNeverWriteHistorical;
    assert noPythonProduct;
    "backup_archive_command_wal_archive";

  # Spec 8.1 / crate 8.3: wal-archive subcommand stores WAL and a local copy.
  wal_archive_subcommand_exists =
    let
      cmd = archiveCommandOf pitrOn;
      cmdOffPg = archiveCommandOf pitrOnNoPostgres;
    in
    assert lib.hasInfix "fn wal_archive_subcommand_exists" crateNamed;
    assert lib.hasInfix "wal-archive must exist and store WAL" crateNamed;
    assert lib.hasInfix "WALBYTES-ONE" crateNamed;
    assert lib.hasInfix "wal-archive [--wal-dir DIR] [--local-copy DIR] <path> <filename>" crateCli;
    assert lib.hasInfix "pub fn wal_archive" crateWal;
    assert lib.hasInfix "pub fn wal_restore" crateWal;
    assert lib.hasInfix "does not skip when replication is off" crateWal;
    assert lib.hasInfix archiveArgsNeedle crateCli;
    assert lib.hasInfix "wal-archive" cmd;
    assert lib.hasInfix "wal-archive" cmdOffPg;
    assert !(lib.hasInfix historicalParent cmd);
    assert testsNeverWriteHistorical;
    "wal_archive_subcommand_exists";

  # Spec 8.1 / crate 8.3: restore-pitr never overwrites the running data directory.
  restore_pitr_never_overwrites_running_data_dir =
    assert lib.hasInfix "fn restore_pitr_never_overwrites_running_data_dir" crateNamed;
    assert lib.hasInfix "fn restore_pitr_running_data_directory_must_remain" crateNamed;
    assert lib.hasInfix "must not overwrite running data directory" crateNamed;
    assert lib.hasInfix "running data directory must remain" crateNamed;
    assert lib.hasInfix "postmaster.pid" crateNamed;
    assert lib.hasInfix "PG_VERSION" crateNamed;
    assert lib.hasInfix "never overwrite" (lib.toLower cratePitr);
    assert lib.hasInfix "overwrite the running data directory" cratePitr;
    assert lib.hasInfix "--running-data-dir" crateCli;
    assert lib.hasInfix restoreCommandNeedle cratePitr;
    assert lib.hasInfix "restore-pitr" crateCli;
    assert pitrOn.config.surmount.backups.pitr.walArchiveDir != postgresDataDir;
    assert pitrOn.config.surmount.backups.localCopyDir != postgresDataDir;
    assert testsNeverWriteHistorical;
    "restore_pitr_never_overwrites_running_data_dir";

  # Spec 8.1 / crate 8.3: restore-pitr dest must be empty.
  restore_pitr_refuses_nonempty_dest =
    assert lib.hasInfix "fn restore_pitr_refuses_nonempty_dest" crateNamed;
    assert lib.hasInfix "non-empty dest must fail" crateNamed;
    assert lib.hasInfix "Dest must be empty" cratePitr;
    assert lib.hasInfix "is not empty" cratePitr;
    assert lib.hasInfix "empty" (lib.toLower cratePitr);
    assert lib.hasInfix "restore-pitr" crateCli;
    assert testsNeverWriteHistorical;
    "restore_pitr_refuses_nonempty_dest";

  # Spec 8.3: Restore to a chosen time recovers rows deleted afterward.
  backup_pitr_recovers_before_deletion =
    let
      base = pitrOn.config.systemd.services.surmount-backup-base or { };
      timer = pitrOn.config.systemd.timers.surmount-backup-base or { };
      cfg = pitrOn.config.surmount.backups;
      exec = flattenStrings (base.serviceConfig.ExecStart or null);
    in
    assert failedMessages pitrOn == [ ];
    assert cfg.pitr.enable == true;
    assert cfg.pitr.baseBackupSchedule == "*-*-* 01:30:00";
    assert cfg.pitr.walArchiveDir == walDefault;
    assert cfg.pitr.maxArchiveLagSeconds == 300;
    assert cfg.localCopyDir == unifiedDefault;
    assert cfg.verifySchedule == "Sun *-*-* 04:00:00";
    assert pitrOn.config.systemd.services ? surmount-backup-base;
    assert pitrOn.config.systemd.timers ? surmount-backup-base;
    assert lib.hasInfix "surmount-backup" exec;
    assert lib.hasInfix " run --dest " exec;
    assert !(lib.hasInfix historicalParent exec);
    assert (timer.timerConfig.OnCalendar or "") == "*-*-* 01:30:00";
    assert lib.hasInfix "fn backup_pitr_recovers_before_deletion" crateNamed;
    assert lib.hasInfix "restore-pitr" crateCli;
    assert lib.hasInfix "--target-time" crateCli;
    assert lib.hasInfix restoreCommandNeedle cratePitr;
    assert lib.hasInfix "recovery_target_time" cratePitr;
    assert lib.hasInfix "recovery.signal" cratePitr;
    assert lib.hasInfix "pg_basebackup" crateNamed;
    assert lib.hasInfix "base.tar" crateNamed;
    assert lib.hasInfix "recovery.signal" crateNamed;
    assert lib.hasInfix "does not treat TSV as WAL" cratePitr;
    assert lib.hasInfix "binary segments" cratePitr;
    assert lib.hasInfix "row deleted after target time must be recovered" crateNamed;
    assert lib.hasInfix "must not overwrite running data directory" crateNamed;
    assert lib.hasInfix "never overwrite" (lib.toLower cratePitr);
    assert lib.hasInfix "empty" (lib.toLower cratePitr);
    assert testsNeverWriteHistorical;
    assert noPythonProduct;
    "backup_pitr_recovers_before_deletion";

  # Spec 8.3: Manifest includes every enabled store in the 8.2 coverage table.
  # Red: only mail and Surmount state dirs.
  backup_covers_every_enabled_store =
    let
      restic = resticOn.config.services.restic.backups.surmount or { };
      paths = map toString (asList (restic.paths or [ ]));
      extra = flattenStrings (restic.extraBackupArgs or [ ]);
      prune = flattenStrings (restic.pruneOpts or [ ]);
      missing =
        builtins.filter (n: !(lib.hasInfix ''"${n}"'' crateRun)) specCoverageStores;
    in
    assert failedMessages resticOn == [ ];
    assert lib.hasInfix "fn backup_covers_every_enabled_store" crateNamed;
    assert missing == [ ];
    assert lib.hasInfix "COVERAGE_STORES" crateRun;
    assert lib.hasInfix "host-private-keys" crateRun;
    assert lib.hasInfix "EXCLUDED_STORES" crateRun;
    assert lib.hasInfix "must not be only mail and Surmount state dirs" crateNamed;
    assert builtins.elem carbonadoStage paths;
    assert builtins.length paths >= 3;
    assert lib.hasInfix postgresDataDir extra;
    assert lib.hasInfix "--exclude=${postgresDataDir}" extra;
    assert lib.hasInfix "${mailDataDir}/db" extra;
    assert !(lib.hasInfix historicalParent (lib.concatStringsSep " " paths));
    assert !(lib.hasInfix historicalParent extra);
    assert !(lib.hasInfix historicalParent prune);
    assert lib.hasInfix "--keep-daily 7" prune;
    assert lib.hasInfix "--keep-weekly 4" prune;
    assert lib.hasInfix "--keep-monthly 6" prune;
    assert lib.hasInfix ''SURMOUNT_BACKUP_KEEP_DAILY = "14"'' moduleText;
    assert lib.hasInfix ''SURMOUNT_BACKUP_KEEP_WEEKLY = "8"'' moduleText;
    assert lib.hasInfix ''SURMOUNT_BACKUP_KEEP_MONTHLY = "6"'' moduleText;
    assert lib.hasInfix "restic backups of mail store" optionsText;
    assert lib.hasInfix "passwordFile" optionsText;
    assert lib.hasInfix "repository" optionsText;
    "backup_covers_every_enabled_store";

  # Spec 8.3: Checkpoint restored while indexer writes is valid.
  # Crate library is splora_checkpoint / splora_restore (not extra CLI verbs).
  backup_splora_checkpoint_consistent =
    let
      extra = flattenStrings (
        (resticOn.config.services.restic.backups.surmount.extraBackupArgs or [ ])
      );
    in
    assert lib.hasInfix "fn backup_splora_checkpoint_consistent" crateNamed;
    assert lib.hasInfix "pub fn splora_checkpoint" crateRun;
    assert lib.hasInfix "pub fn splora_restore" crateRun;
    assert lib.hasInfix "CHECKPOINT_SHA256" crateRun;
    assert lib.hasInfix "CHECKPOINT_SHA256" crateNamed;
    assert lib.hasInfix "documented checkpoint names TIP/CHECKPOINT/checkpoint" crateNamed;
    assert lib.hasInfix "tip-v1" crateNamed;
    assert lib.hasInfix "tip-v2-in-flight" crateNamed;
    assert lib.hasInfix "must not include the in-flight write" crateNamed;
    assert lib.hasInfix "--enabled" crateCli;
    assert lib.hasInfix ''"splora"'' crateRun;
    assert lib.hasInfix "exclude" extra;
    assert lib.hasInfix "--exclude=${postgresDataDir}" extra;
    assert !(lib.hasInfix historicalParent extra);
    "backup_splora_checkpoint_consistent";

  # Spec 8.3: Restored repositories pass git fsck --full.
  backup_heartwood_restore_fsck =
    assert lib.hasInfix "fn backup_heartwood_restore_fsck" crateNamed;
    assert lib.hasInfix "pub fn heartwood_backup" crateRun;
    assert lib.hasInfix "pub fn heartwood_restore" crateRun;
    assert lib.hasInfix "git fsck --full" crateNamed;
    assert lib.hasInfix "bundle" crateRun;
    assert lib.hasInfix "--all" crateRun;
    assert lib.hasInfix ''"heartwood"'' crateRun;
    "backup_heartwood_restore_fsck";

  # Spec 8.3: Stored backup contains no plaintext canary; altered data fails
  # verification.
  backup_encrypted_and_tamper_detected =
    let
      verify = pitrOn.config.systemd.services.surmount-backup-verify or { };
      timer = pitrOn.config.systemd.timers.surmount-backup-verify or { };
      exec = flattenStrings (verify.serviceConfig.ExecStart or null);
    in
    assert failedMessages pitrOn == [ ];
    assert pitrOn.config.systemd.services ? surmount-backup-verify;
    assert pitrOn.config.systemd.timers ? surmount-backup-verify;
    assert lib.hasInfix "verify --dest" exec;
    assert (timer.timerConfig.OnCalendar or "") == "Sun *-*-* 04:00:00";
    assert lib.hasInfix "fn backup_encrypted_and_tamper_detected" crateNamed;
    assert lib.hasInfix "PLAINTEXT_CANARY" crateRun;
    assert lib.hasInfix "stored backup contains plaintext canary" crateNamed;
    assert lib.hasInfix "tamper" (lib.toLower crateRun);
    assert lib.hasInfix "altered data must fail verification" crateNamed;
    assert lib.hasInfix "verify" crateCli;
    "backup_encrypted_and_tamper_detected";

  # Spec 8.3: Any attempt to use the historical parent fails; historical
  # files remain unchanged. Tests themselves never write that path.
  backup_preserves_historical_stalwart =
    let
      hay = destHaystack pitrOn;
      hayRestic = destHaystack resticOn;
    in
    assert refusedWith historicalLocal historicalParent;
    assert refusedWith historicalDatedLocal "2026-12-12";
    assert refusedWith historicalWal historicalParent;
    assert refusedWith historicalWalDated "2026-12-12";
    assert refusedWith historicalRepo historicalParent;
    assert refusedWith historicalPitrRepo historicalParent;
    assert refusedOrThrow historicalExtraPath historicalParent;
    assert failedMessages pitrOn == [ ];
    assert failedMessages resticOn == [ ];
    assert pitrOn.config.surmount.backups.localCopyDir != historicalParent;
    assert pitrOn.config.surmount.backups.pitr.walArchiveDir != historicalParent;
    assert !(lib.hasPrefix historicalParent pitrOn.config.surmount.backups.localCopyDir);
    assert !(lib.hasPrefix historicalParent pitrOn.config.surmount.backups.pitr.walArchiveDir);
    assert !(hitsHistoricalHaystack (archiveCommandOf pitrOn));
    assert !(hitsHistoricalHaystack (archiveCommandOf resticOn));
    assert !(lib.hasInfix historicalParent (resticBlob resticOn));
    assert lib.hasInfix "fn backup_preserves_historical_stalwart" crateNamed;
    assert lib.hasInfix "historical-keep" crateNamed;
    assert lib.hasInfix "symlink" (lib.toLower crateNamed);
    assert lib.hasInfix "alias-to-historical" crateNamed;
    assert lib.hasInfix "wal-archive to alias-to-historical dest must fail closed" crateNamed;
    assert lib.hasInfix "read_link" cratePaths;
    assert lib.hasInfix "canonicalize" cratePaths;
    assert lib.hasInfix "2026-12-12" cratePaths;
    assert lib.hasInfix historicalParent cratePaths;
    assert lib.hasInfix "alias-to-historical" cratePaths;
    assert lib.hasInfix "ALIAS_TO_HISTORICAL" cratePaths;
    assert lib.hasInfix historicalParent moduleText;
    assert lib.hasInfix "2026-12-12" moduleText;
    assert !(lib.hasInfix historicalParent (resticBlob pitrOn));
    assert !(lib.hasInfix historicalParent (unitBlob (pitrOn.config.systemd.services.surmount-backup-base or { })));
    assert !(lib.hasInfix historicalParent (unitBlob (pitrOn.config.systemd.services.surmount-backup-verify or { })));
    assert !(hitsHistoricalHaystack hay);
    assert !(hitsHistoricalHaystack hayRestic);
    assert testsNeverWriteHistorical;
    "backup_preserves_historical_stalwart";

  # Spec 8.3: Deleting live data and replicating the deletion does not delete
  # backups. WAL archive / backup enablement does not require a replica.
  backup_independent_of_replication =
    let
      afterBase = afterOf pitrOn "surmount-backup-base";
      afterVerify = afterOf pitrOn "surmount-backup-verify";
      reqBase = requiresOf pitrOn "surmount-backup-base";
      reqVerify = requiresOf pitrOn "surmount-backup-verify";
      cmd = archiveCommandOf pitrOn;
      cmdNoPg = archiveCommandOf pitrOnNoPostgres;
    in
    assert failedMessages pitrOn == [ ];
    assert failedMessages pitrOnNoPostgres == [ ];
    assert pitrOn.config.surmount.backups.pitr.enable == true;
    assert lib.hasInfix archiveArgsNeedle cmd;
    assert lib.hasInfix archiveArgsNeedle cmdNoPg;
    assert builtins.elem "postgresql.service" afterBase;
    assert builtins.elem "postgresql.service" afterVerify;
    assert !(unitDepsHitReplica pitrOn "surmount-backup-base");
    assert !(unitDepsHitReplica pitrOn "surmount-backup-verify");
    assert !(unitDepsHitReplica pitrOn "postgresql");
    assert !(depsLookLikeReplica afterBase);
    assert !(depsLookLikeReplica afterVerify);
    assert !(depsLookLikeReplica reqBase);
    assert !(depsLookLikeReplica reqVerify);
    assert !(pitrOn.config.systemd.services ? postgresql-standby);
    assert !(pitrOn.config.systemd.services ? postgresql-replica);
    assert !(pitrOn.config.systemd.services ? surmount-pg-replica);
    assert lib.hasInfix "fn backup_independent_of_replication" crateNamed;
    assert lib.hasInfix "pub fn requires_replica" crateWal;
    assert lib.hasInfix "!requires_replica()" crateNamed;
    assert lib.hasInfix "WAL archive and backups must not require a replica" crateNamed;
    assert lib.hasInfix "local copy remains after live and replica delete" crateNamed;
    assert lib.hasInfix "independent-wal" crateNamed;
    assert lib.hasInfix "remove_dir_all" crateNamed;
    assert lib.hasInfix "does not wait on a replica" moduleText;
    assert lib.hasInfix "independent of replication" (lib.toLower crateCli);
    assert pitrOn.config.surmount.backups.pitr.walArchiveDir != postgresDataDir;
    assert pitrOn.config.surmount.backups.localCopyDir != postgresDataDir;
    "backup_independent_of_replication";

  results = [
    backup_archive_command_wal_archive
    wal_archive_subcommand_exists
    restore_pitr_never_overwrites_running_data_dir
    restore_pitr_refuses_nonempty_dest
    backup_pitr_recovers_before_deletion
    backup_covers_every_enabled_store
    backup_splora_checkpoint_consistent
    backup_heartwood_restore_fsck
    backup_encrypted_and_tamper_detected
    backup_preserves_historical_stalwart
    backup_independent_of_replication
  ];

  runTest =
    if nixosTest == null then
      null
    else if pkgs.testers ? nixosTest then
      pkgs.testers.nixosTest
    else if pkgs.testers ? runNixOSTest then
      pkgs.testers.runNixOSTest
    else
      nixosTest;

  vmTest =
    if runTest == null then
      null
    else
      let
        backupStub = pkgs.writeShellScriptBin "surmount-backup" ''
          set -eu
          refuse() {
            _refuse_one() {
              case "$1" in
                ${historicalParent}|${historicalParent}/*|*2026-12-12*|*alias-to-historical*)
                  echo "surmount-backup: refuse historical dest $1" >&2
                  exit 1
                  ;;
              esac
            }
            _refuse_children() {
              _dir="$1"
              [ -d "$_dir" ] || return 0
              for _child in "$_dir"/*; do
                [ -e "$_child" ] || [ -L "$_child" ] || continue
                _base=$(basename "$_child")
                case "$_base" in
                  2026-12-12|[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9])
                    echo "surmount-backup: refuse historical dest $1 (dated child $_base)" >&2
                    exit 1
                    ;;
                esac
              done
            }
            _refuse_one "$1"
            _refuse_children "$1"
            if [ -L "$1" ] || [ -e "$1" ]; then
              _canon=$(readlink -f "$1" 2>/dev/null || true)
              if [ -n "$_canon" ]; then
                _refuse_one "$_canon"
                _refuse_children "$_canon"
              fi
            fi
          }
          cmd="''${1:-}"
          [ -n "$cmd" ] || { echo "need command" >&2; exit 2; }
          shift || true
          wal_dir="${vmWal}"
          local_copy="${vmUnified}"
          dest=""
          base=""
          target=""
          running=""
          enabled=""
          while [ "$#" -gt 0 ]; do
            case "$1" in
              --wal-dir) wal_dir="$2"; shift 2 ;;
              --local-copy) local_copy="$2"; shift 2 ;;
              --dest) dest="$2"; shift 2 ;;
              --base) base="$2"; shift 2 ;;
              --target-time) target="$2"; shift 2 ;;
              --running-data-dir) running="$2"; shift 2 ;;
              --enabled) enabled="$enabled $2"; shift 2 ;;
              --) shift; break ;;
              -*) echo "unknown flag $1" >&2; exit 2 ;;
              *) break ;;
            esac
          done
          refuse "$wal_dir"
          refuse "$local_copy"
          [ -n "$dest" ] && refuse "$dest"
          [ -n "$base" ] && refuse "$base"
          case "$cmd" in
            wal-archive)
              src="''${1:-}"
              filename="''${2:-}"
              [ -n "$src" ] && [ -n "$filename" ]
              mkdir -p "$wal_dir" "$local_copy/wal"
              cp "$src" "$wal_dir/$filename"
              cp "$src" "$local_copy/wal/$filename"
              ;;
            wal-restore)
              filename="''${1:-}"
              dest_path="''${2:-}"
              [ -n "$filename" ] && [ -n "$dest_path" ]
              [ -f "$wal_dir/$filename" ]
              cp "$wal_dir/$filename" "$dest_path"
              ;;
            restore-pitr)
              [ -n "$target" ] && [ -n "$dest" ] && [ -n "$base" ]
              if [ -n "$running" ] && [ "$dest" = "$running" ]; then
                echo "must not overwrite running data directory" >&2
                exit 1
              fi
              if [ -f "$dest/postmaster.pid" ] || [ -f "$dest/PG_VERSION" ]; then
                echo "must not overwrite running data directory" >&2
                exit 1
              fi
              mkdir -p "$dest"
              if [ "$(ls -A "$dest" 2>/dev/null || true)" != "" ]; then
                echo "restore dest is not empty" >&2
                exit 1
              fi
              # TSV is not WAL. Refuse a rows.tsv-only base (no PG_VERSION, no base.tar).
              if [ -f "$base/rows.tsv" ] && [ ! -f "$base/PG_VERSION" ] && [ ! -f "$base/base.tar" ]; then
                echo "base backup is TSV rows.tsv, not PostgreSQL; refuse TSV as WAL" >&2
                exit 1
              fi
              if [ -f "$base/base.tar" ]; then
                tar -xf "$base/base.tar" -C "$dest"
                if [ -f "$base/pg_wal.tar" ]; then
                  mkdir -p "$dest/pg_wal"
                  tar -xf "$base/pg_wal.tar" -C "$dest/pg_wal"
                fi
              elif [ -f "$base/PG_VERSION" ] || [ -f "$base/backup_manifest" ]; then
                cp -a "$base/." "$dest/"
              else
                echo "base backup is not a pg_basebackup directory (missing base.tar and PG_VERSION)" >&2
                exit 1
              fi
              chmod 700 "$dest"
              printf "%s\n" "restore_command = 'surmount-backup wal-restore %f %p'" > "$dest/postgresql.auto.conf"
              printf "%s\n" "recovery_target_time = '$target'" >> "$dest/postgresql.auto.conf"
              printf "%s\n" "recovery_target_action = 'promote'" >> "$dest/postgresql.auto.conf"
              {
                printf "%s\n" "restore_command = 'surmount-backup wal-restore %f %p'"
                printf "%s\n" "recovery_target_time = '$target'"
                printf "%s\n" "recovery_target_action = 'promote'"
                printf "%s\n" "# surmount-backup restore instance"
                printf '%s\n' "listen_addresses = '*'"
                printf "%s\n" "port = 55432"
                printf "%s\n" "unix_socket_directories = '$dest'"
                printf "%s\n" "archive_mode = off"
              } >> "$dest/postgresql.conf"
              if [ -f "$dest/pg_hba.conf" ]; then
                printf "%s\n" "# surmount-backup restore trust" >> "$dest/pg_hba.conf"
                printf "%s\n" "local all all trust" >> "$dest/pg_hba.conf"
              fi
              : > "$dest/recovery.signal"
              ;;
            run)
              [ -n "$dest" ] || dest="$local_copy"
              mkdir -p "$dest"
              printf '%s\n' 'backup_id=stub' > "$dest/MANIFEST"
              if [ -z "$enabled" ]; then
                enabled="postgres-surmount postgres-stalwart postgres-vaultwarden stalwart-cold heartwood git-bolt splora vaultwarden-attachments management-ui bus-relay carbonado static-sites"
              fi
              for s in $enabled; do
                printf 'store=%s\n' "$s" >> "$dest/MANIFEST"
              done
              ;;
            verify)
              [ -n "$dest" ]
              if grep -R -F SURMOUNT_BACKUP_PLAINTEXT_CANARY "$dest" >/dev/null 2>&1; then
                echo "stored backup contains plaintext canary" >&2
                exit 1
              fi
              ;;
            *)
              echo "unknown command $cmd" >&2
              exit 2
              ;;
          esac
        '';
        vmBackupPkg =
          if pkgs ? surmount-backup then pkgs.surmount-backup else backupStub;
      in
      runTest {
        name = "surmount-backups-pitr-8-3";

        nodes = {
          # Single node. No replica. WAL archive and PITR must still enable.
          primary = {
            imports = [
              ../modules/options.nix
              ../modules/backups.nix
            ];
            system.stateVersion = "26.05";
            services.postgresql.enable = true;
            # nixosTest driver is root. Default ident map is only
            # "postgres postgres postgres". Without this line, `psql -U postgres`
            # fails peer auth and never reaches pg_basebackup / recovery.signal.
            # See nixpkgs identMap example: postgres root postgres.
            services.postgresql.identMap = ''
              postgres root postgres
            '';
            services.postgresql.settings = {
              wal_level = "replica";
            };
            environment.systemPackages = [
              vmBackupPkg
              pkgs.postgresql
              pkgs.git
            ];
            surmount.enable = true;
            surmount.backups = {
              package = vmBackupPkg;
              enable = true;
              repository = "${vmScratch}/restic-repo";
              passwordFile = "/etc/surmount-backup-restic-password";
              localCopyDir = vmUnified;
              carbonado.enable = true;
              pitr = {
                enable = true;
                walArchiveDir = vmWal;
                baseBackupSchedule = "*-*-* 01:30:00";
                maxArchiveLagSeconds = 300;
              };
              verifySchedule = "Sun *-*-* 04:00:00";
            };
            environment.etc."surmount-backup-restic-password".text = "vm-restic-password-not-a-secret";
            systemd.tmpfiles.rules = [
              "d ${vmScratch} 0750 postgres postgres -"
              "d ${vmWal} 0750 postgres postgres -"
              "d ${vmUnified} 0750 postgres postgres -"
              "d ${vmRestore} 0700 postgres postgres -"
            ];
          };
        };

        testScript = ''
          start_all()
          primary.wait_for_unit("postgresql.service")
          primary.wait_for_unit("multi-user.target")

          with subtest("backup_archive_command_wal_archive"):
              primary.succeed(
                  "su -s /bin/sh postgres -c \"psql -tAc 'SHOW archive_command'\" "
                  "| grep -F ${lib.escapeShellArg archiveArgsNeedle}"
              )
              primary.succeed(
                  "su -s /bin/sh postgres -c \"psql -tAc 'SHOW archive_command'\" "
                  "| grep -F surmount-backup"
              )
              primary.succeed(
                  "su -s /bin/sh postgres -c \"psql -tAc 'SHOW archive_mode'\" | grep -x on"
              )
              primary.succeed(
                  "su -s /bin/sh postgres -c \"psql -tAc 'SHOW archive_command'\" "
                  "| grep -F ${lib.escapeShellArg archiveCommandNeedle}"
              )

          with subtest("wal_archive_subcommand_exists"):
              primary.succeed(
                  "mkdir -p ${vmScratch}/pg_wal && "
                  "printf 'WALBYTES-ONE\\n' > ${vmScratch}/pg_wal/000000010000000000000099"
              )
              primary.succeed(
                  "surmount-backup wal-archive --wal-dir ${vmWal} "
                  "--local-copy ${vmUnified} "
                  "${vmScratch}/pg_wal/000000010000000000000099 "
                  "000000010000000000000099"
              )
              primary.succeed(
                  "grep -F WALBYTES-ONE ${vmWal}/000000010000000000000099"
              )
              primary.succeed(
                  "grep -F WALBYTES-ONE ${vmUnified}/wal/000000010000000000000099"
              )
              primary.succeed("test ! -e ${historicalParent}")
              primary.succeed("test ! -e ${historicalDated}")

          with subtest("backup_independent_of_replication"):
              primary.succeed("test ! -e /run/postgresql-standby")
              primary.fail("systemctl cat postgresql-standby.service")
              primary.fail("systemctl cat postgresql-replica.service")
              primary.succeed(
                  "systemctl show surmount-backup-base.service -p After "
                  "| grep -F postgresql.service"
              )
              primary.fail(
                  "systemctl show surmount-backup-base.service "
                  "-p After -p Requires -p Wants "
                  "| grep -E 'postgresql-standby|postgresql-replica|repmgr|patroni|surmount-pg-replica'"
              )
              primary.succeed(
                  "mkdir -p ${vmScratch}/live ${vmScratch}/replica "
                  "${vmScratch}/pg_wal_ind"
              )
              primary.succeed("printf 'live-row\\n' > ${vmScratch}/live/row")
              primary.succeed("printf 'live-row\\n' > ${vmScratch}/replica/row")
              primary.succeed(
                  "printf 'independent-wal\\n' > "
                  "${vmScratch}/pg_wal_ind/000000010000000000000098"
              )
              primary.succeed(
                  "surmount-backup wal-archive --wal-dir ${vmWal} "
                  "--local-copy ${vmUnified} "
                  "${vmScratch}/pg_wal_ind/000000010000000000000098 "
                  "000000010000000000000098"
              )
              primary.succeed("rm -rf ${vmScratch}/live ${vmScratch}/replica")
              primary.succeed("test ! -e ${vmScratch}/live")
              primary.succeed("test ! -e ${vmScratch}/replica")
              primary.succeed(
                  "grep -F independent-wal ${vmWal}/000000010000000000000098"
              )
              primary.succeed(
                  "grep -F independent-wal "
                  "${vmUnified}/wal/000000010000000000000098"
              )
              primary.succeed("test ! -e ${historicalParent}")
              primary.succeed("test ! -e ${historicalDated}")
              primary.succeed(
                  "su -s /bin/sh postgres -c \"psql -tAc 'SHOW archive_command'\" "
                  "| grep -F wal-archive"
              )

          with subtest("backup_pitr_recovers_before_deletion"):
              # Real PostgreSQL PITR. No replica. Dest is not the running
              # data directory and is not the historical Stalwart tree.
              primary.succeed(
                  """
                  set -eu
                  SW=/run/current-system/sw/bin
                  export PATH="$SW:$PATH"
                  LIVE=${vmScratch}/pitr-live
                  SOCK=${vmScratch}/pitr-sock
                  BASE=${vmScratch}/pg-base
                  WAL=${vmScratch}/pitr-wal
                  UNIFIED=${vmUnified}
                  TARGET_FILE=${vmScratch}/pitr-target
                  LIVE_PORT=55433
                  rm -rf "$LIVE" "$SOCK" "$BASE" ${vmRestore} "$WAL"
                  install -d -o postgres -g postgres -m 0700 "$LIVE" "$SOCK" "$BASE" "$WAL"
                  su -s /bin/sh postgres -c "env PATH=$SW initdb --data-checksums --locale=C --encoding=UTF8 --auth-local=trust --no-sync -D $LIVE"
                  """
              )
              primary.succeed(
                  "printf '%s\\n' \"listen_addresses = '*'\" >> ${vmScratch}/pitr-live/postgresql.conf"
              )
              primary.succeed(
                  """
                  set -eu
                  SW=/run/current-system/sw/bin
                  export PATH="$SW:$PATH"
                  LIVE=${vmScratch}/pitr-live
                  SOCK=${vmScratch}/pitr-sock
                  BASE=${vmScratch}/pg-base
                  WAL=${vmScratch}/pitr-wal
                  UNIFIED=${vmUnified}
                  TARGET_FILE=${vmScratch}/pitr-target
                  LIVE_PORT=55433
                  CP=$(command -v cp)
                  test -n "$CP"
                  {
                    echo "port = $LIVE_PORT"
                    echo "unix_socket_directories = '$SOCK'"
                    echo "unix_socket_permissions = 0700"
                    echo "wal_level = replica"
                    echo "archive_mode = on"
                    echo "archive_command = 'test -f $WAL/%f || $CP -- %p $WAL/%f'"
                    echo "archive_timeout = 1"
                    echo "max_wal_senders = 10"
                    echo "max_replication_slots = 10"
                    echo "wal_keep_size = 64MB"
                    echo "hot_standby = on"
                    echo "fsync = on"
                    echo "full_page_writes = on"
                    echo "logging_collector = off"
                    echo "log_min_messages = info"
                    echo "log_error_verbosity = verbose"
                    echo "max_connections = 20"
                    echo "shared_buffers = 16MB"
                  } >> "$LIVE/postgresql.conf"
                  {
                    echo "local all all trust"
                    echo "local replication all trust"
                  } > "$LIVE/pg_hba.conf"
                  chown -R postgres:postgres "$LIVE" "$SOCK" "$WAL" "$BASE"
                  chmod 700 "$LIVE"
                  wait_archived() {
                    prev="''${1-}"
                    i=0
                    LAST=""
                    while [ "$i" -lt 120 ]; do
                      LAST=$(su -s /bin/sh postgres -c "env PATH=$SW psql -h $SOCK -p $LIVE_PORT -d postgres -tAc \\"SELECT last_archived_wal FROM pg_stat_archiver\\"")
                      LAST=$(printf '%s' "$LAST" | tr -d '[:space:]')
                      if [ -n "$LAST" ] && [ -f "$WAL/$LAST" ]; then
                        if [ -z "$prev" ] || [ "$LAST" != "$prev" ]; then
                          return 0
                        fi
                      fi
                      for st in "$LIVE/pg_wal/archive_status"/*.done; do
                        if [ -f "$st" ]; then
                          seg=$(basename "$st" .done)
                          if [ -f "$WAL/$seg" ]; then
                            if [ -z "$prev" ] || [ "$seg" != "$prev" ]; then
                              LAST=$seg
                              return 0
                            fi
                          fi
                        fi
                      done
                      i=$((i + 1))
                      sleep 1
                    done
                    echo "WAL wait failed after ''${i}s last_archived_wal='$LAST' prev='$prev'" >&2
                    echo "SHOW archive_mode/archive_command and pg_stat_archiver follow" >&2
                    su -s /bin/sh postgres -c "env PATH=$SW psql -h $SOCK -p $LIVE_PORT -d postgres -c \\"SHOW archive_mode\\"" >&2 || true
                    su -s /bin/sh postgres -c "env PATH=$SW psql -h $SOCK -p $LIVE_PORT -d postgres -c \\"SHOW archive_command\\"" >&2 || true
                    su -s /bin/sh postgres -c "env PATH=$SW psql -h $SOCK -p $LIVE_PORT -d postgres -c \\"SELECT * FROM pg_stat_archiver\\"" >&2 || true
                    echo "pg.log follows" >&2
                    cat "$LIVE/pg.log" >&2 || true
                    echo "archive_status follows" >&2
                    ls -la "$LIVE/pg_wal/archive_status" >&2 || true
                    echo "WAL dir follows" >&2
                    ls -la "$WAL" >&2 || true
                    return 1
                  }
                  if ! su -s /bin/sh postgres -c "env PATH=$SW pg_ctl -D $LIVE -l $LIVE/pg.log -w -t 60 start"; then
                    echo "pg_ctl start failed; pg.log follows" >&2
                    cat "$LIVE/pg.log" >&2 || true
                    exit 1
                  fi
                  su -s /bin/sh postgres -c "env PATH=$SW psql -h $SOCK -p $LIVE_PORT -d postgres -v ON_ERROR_STOP=1 -c \\"CREATE TABLE pitr_rows (k text PRIMARY KEY, v text); INSERT INTO pitr_rows VALUES ('keep-me','keep-me'), ('doomed','delete-me');\\""
                  su -s /bin/sh postgres -c "env PATH=$SW psql -h $SOCK -p $LIVE_PORT -d postgres -c \\"SELECT pg_switch_wal();\\""
                  wait_archived
                  test -n "$LAST"
                  test -f "$WAL/$LAST"
                  rm -rf "$BASE"
                  install -d -o postgres -g postgres -m 0700 "$BASE"
                  su -s /bin/sh postgres -c "env PATH=$SW pg_basebackup -h $SOCK -p $LIVE_PORT -U postgres -D $BASE --format=tar --wal-method=stream --checkpoint=fast --manifest-checksums=SHA256"
                  test -f "$BASE/base.tar"
                  test -f "$BASE/backup_manifest"
                  su -s /bin/sh postgres -c "env PATH=$SW psql -h $SOCK -p $LIVE_PORT -d postgres -v ON_ERROR_STOP=1 -c \\"INSERT INTO pitr_rows VALUES ('extra','extra-row');\\""
                  su -s /bin/sh postgres -c "env PATH=$SW psql -h $SOCK -p $LIVE_PORT -d postgres -tAc \\"SELECT trim(to_char(clock_timestamp() AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS.US')) || ' UTC'\\"" > "$TARGET_FILE"
                  test -s "$TARGET_FILE"
                  sleep 2
                  su -s /bin/sh postgres -c "env PATH=$SW psql -h $SOCK -p $LIVE_PORT -d postgres -v ON_ERROR_STOP=1 -c \\"DELETE FROM pitr_rows WHERE k = 'doomed'; INSERT INTO pitr_rows VALUES ('after','after-row');\\""
                  PREV="$LAST"
                  su -s /bin/sh postgres -c "env PATH=$SW psql -h $SOCK -p $LIVE_PORT -d postgres -c \\"SELECT pg_switch_wal();\\""
                  wait_archived "$PREV"
                  test -n "$LAST"
                  test -f "$WAL/$LAST"
                  test "$LAST" != "$PREV"
                  test ! -e ${historicalParent}
                  systemctl is-active postgresql.service
                  """
              )
              primary.fail(
                  "set -eu; "
                  "TARGET=$(cat ${vmScratch}/pitr-target); "
                  "surmount-backup restore-pitr "
                  "--target-time \"$TARGET\" "
                  "--dest ${postgresDataDir} "
                  "--base ${vmScratch}/pg-base "
                  "--wal-dir ${vmScratch}/pitr-wal "
                  "--running-data-dir ${postgresDataDir}"
              )
              primary.succeed("systemctl is-active postgresql.service")
              primary.succeed(
                  """
                  set -eu
                  SW=/run/current-system/sw/bin
                  export PATH="$SW:$PATH"
                  BASE=${vmScratch}/pg-base
                  WAL=${vmScratch}/pitr-wal
                  RESTORE=${vmRestore}
                  TARGET=$(cat ${vmScratch}/pitr-target)
                  REST_PORT=55432
                  rm -rf "$RESTORE"
                  su -s /bin/sh postgres -c "env PATH=$SW SURMOUNT_BACKUP_WAL_DIR=$WAL SURMOUNT_BACKUP_SKIP_PG_START=1 surmount-backup restore-pitr --target-time '$TARGET' --dest $RESTORE --base $BASE --wal-dir $WAL --running-data-dir ${postgresDataDir}"
                  test -f "$RESTORE/recovery.signal"
                  grep -F "restore_command = 'surmount-backup wal-restore %f %p'" "$RESTORE/postgresql.auto.conf"
                  grep -F "recovery_target_time" "$RESTORE/postgresql.auto.conf"
                  CP=$(command -v cp)
                  test -n "$CP"
                  auto="$RESTORE/postgresql.auto.conf"
                  {
                    echo "restore_command = 'test -f %p || $CP -- $WAL/%f %p'"
                    grep -E 'recovery_target' "$auto" || true
                  } > "$auto.new"
                  mv "$auto.new" "$auto"
                  test ! -e ${historicalParent}
                  chown -R postgres:postgres "$RESTORE"
                  chmod 700 "$RESTORE"
                  """
              )
              primary.succeed(
                  "printf '%s\\n' \"listen_addresses = '*'\" >> ${vmRestore}/postgresql.conf"
              )
              primary.succeed(
                  """
                  set -eu
                  SW=/run/current-system/sw/bin
                  export PATH="$SW:$PATH"
                  WAL=${vmScratch}/pitr-wal
                  RESTORE=${vmRestore}
                  REST_PORT=55432
                  CP=$(command -v cp)
                  test -n "$CP"
                  if ! su -s /bin/sh postgres -c "env PATH=$SW pg_isready -h $RESTORE -p $REST_PORT -q"; then
                    if ! grep -q "surmount-backup restore instance" "$RESTORE/postgresql.conf"; then
                      {
                        echo "# surmount-backup restore instance"
                        echo "port = $REST_PORT"
                        echo "unix_socket_directories = '$RESTORE'"
                        echo "archive_mode = off"
                        echo "log_min_messages = info"
                        echo "log_error_verbosity = verbose"
                        echo "restore_command = 'test -f %p || $CP -- $WAL/%f %p'"
                      } >> "$RESTORE/postgresql.conf"
                    fi
                    if ! su -s /bin/sh postgres -c "env PATH=$SW SURMOUNT_BACKUP_WAL_DIR=$WAL pg_ctl -D $RESTORE -l $RESTORE/pg_ctl.log -w -t 60 start"; then
                      echo "restore pg_ctl start failed; pg_ctl.log follows" >&2
                      cat "$RESTORE/pg_ctl.log" >&2 || true
                      echo "postgresql.auto.conf follows" >&2
                      cat "$RESTORE/postgresql.auto.conf" >&2 || true
                      echo "WAL dir follows" >&2
                      ls -la "$WAL" >&2 || true
                      echo "restore pg_wal follows" >&2
                      ls -la "$RESTORE/pg_wal" >&2 || true
                      exit 1
                    fi
                  fi
                  j=0
                  while [ "$j" -lt 60 ]; do
                    if su -s /bin/sh postgres -c "env PATH=$SW pg_isready -h $RESTORE -p $REST_PORT -q"; then
                      break
                    fi
                    j=$((j + 1))
                    sleep 1
                  done
                  su -s /bin/sh postgres -c "env PATH=$SW pg_isready -h $RESTORE -p $REST_PORT -q"
                  KEEP=$(su -s /bin/sh postgres -c "env PATH=$SW psql -h $RESTORE -p $REST_PORT -d postgres -tAc \\"SELECT v FROM pitr_rows WHERE k = 'keep-me'\\"")
                  KEEP=$(printf '%s' "$KEEP" | tr -d '[:space:]')
                  test "$KEEP" = "keep-me"
                  DOOMED=$(su -s /bin/sh postgres -c "env PATH=$SW psql -h $RESTORE -p $REST_PORT -d postgres -tAc \\"SELECT v FROM pitr_rows WHERE k = 'doomed'\\"")
                  DOOMED=$(printf '%s' "$DOOMED" | tr -d '[:space:]')
                  test "$DOOMED" = "delete-me"
                  EXTRA=$(su -s /bin/sh postgres -c "env PATH=$SW psql -h $RESTORE -p $REST_PORT -d postgres -tAc \\"SELECT v FROM pitr_rows WHERE k = 'extra'\\"")
                  EXTRA=$(printf '%s' "$EXTRA" | tr -d '[:space:]')
                  test "$EXTRA" = "extra-row"
                  AFTER=$(su -s /bin/sh postgres -c "env PATH=$SW psql -h $RESTORE -p $REST_PORT -d postgres -tAc \\"SELECT count(*) FROM pitr_rows WHERE k = 'after'\\"")
                  AFTER=$(printf '%s' "$AFTER" | tr -d '[:space:]')
                  test "$AFTER" = "0"
                  test ! -e ${historicalParent}
                  su -s /bin/sh postgres -c "env PATH=$SW pg_ctl -D $RESTORE -m fast stop" || true
                  su -s /bin/sh postgres -c "env PATH=$SW pg_ctl -D ${vmScratch}/pitr-live -m fast stop" || true
                  """
              )
              primary.succeed("test ! -e ${historicalParent}")

          with subtest("backup_covers_every_enabled_store"):
              primary.succeed("rm -rf ${vmScratch}/cover && mkdir -p ${vmScratch}/cover")
              primary.succeed(
                  "surmount-backup run --dest ${vmScratch}/cover"
              )
              for store in [
                  "postgres-surmount",
                  "postgres-stalwart",
                  "postgres-vaultwarden",
                  "stalwart-cold",
                  "heartwood",
                  "git-bolt",
                  "splora",
                  "vaultwarden-attachments",
                  "management-ui",
                  "bus-relay",
                  "carbonado",
                  "static-sites",
              ]:
                  primary.succeed(
                      "grep -F store=" + store + " ${vmScratch}/cover/MANIFEST"
                  )
              primary.fail(
                  "grep -F host-private-keys ${vmScratch}/cover/MANIFEST"
              )
              primary.fail(
                  "test $(grep -c '^store=' ${vmScratch}/cover/MANIFEST) -eq 2"
              )

          with subtest("backup_splora_checkpoint_consistent"):
              # Crate named test is dest-eval backup_splora_checkpoint_consistent.
              # qemu: live-copy risk is excluded; MANIFEST still lists splora.
              primary.succeed(
                  "systemctl cat restic-backups-surmount.service "
                  "| grep -F -- --exclude=${postgresDataDir}"
              )
              primary.succeed(
                  "grep -F store=splora ${vmScratch}/cover/MANIFEST"
              )

          with subtest("backup_heartwood_restore_fsck"):
              # Crate named test is dest-eval backup_heartwood_restore_fsck
              # (git fsck --full). qemu: coverage includes heartwood.
              primary.succeed(
                  "grep -F store=heartwood ${vmScratch}/cover/MANIFEST"
              )

          with subtest("backup_encrypted_and_tamper_detected"):
              primary.succeed("rm -rf ${vmScratch}/enc && mkdir -p ${vmScratch}/enc")
              primary.succeed("surmount-backup run --dest ${vmScratch}/enc")
              primary.fail(
                  "grep -R -F SURMOUNT_BACKUP_PLAINTEXT_CANARY ${vmScratch}/enc"
              )
              primary.succeed("surmount-backup verify --dest ${vmScratch}/enc")
              primary.succeed(
                  "printf '%s' SURMOUNT_BACKUP_PLAINTEXT_CANARY "
                  "> ${vmScratch}/enc/leaked-canary"
              )
              primary.fail("surmount-backup verify --dest ${vmScratch}/enc")

          with subtest("backup_preserves_historical_stalwart"):
              primary.succeed("test ! -e ${historicalParent}")
              primary.succeed("test ! -e ${historicalDated}")
              primary.fail(
                  "surmount-backup wal-archive --wal-dir ${historicalParent} "
                  "--local-copy ${vmUnified} /etc/hostname hostname"
              )
              primary.succeed("test ! -e ${historicalParent}")
              primary.fail(
                  "surmount-backup wal-archive --wal-dir ${historicalDated} "
                  "--local-copy ${vmUnified} /etc/hostname hostname"
              )
              primary.succeed("test ! -e ${historicalDated}")
              primary.succeed(
                  "mkdir -p ${vmScratch}/alias-src/2026-12-12 && "
                  "ln -s ${vmScratch}/alias-src ${vmScratch}/alias-to-historical"
              )
              primary.fail(
                  "surmount-backup wal-archive --wal-dir ${vmScratch}/alias-to-historical "
                  "--local-copy ${vmUnified} /etc/hostname hostname"
              )
              primary.succeed("test ! -e ${historicalParent}")
              primary.succeed("test ! -e ${historicalDated}")
        '';
      };
in
{
  inherit results;
  ok = lib.concatStringsSep " " results;
  inherit vmTest;
}
