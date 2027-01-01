# Dest-eval gate: import dest-eval files once and concatenate tokens.
# One dest nix build: .#checks.x86_64-linux.dest-eval-contracts
# Do not dest-eval module-eval-contract separately.
# Optional dest-evals use pathExists so this file does not wait on
# other writers. Existing siblings are required toToken loads.
# tests/surmount-2-nix-hdd.nix is a required toToken load, not optionalToken.
# tests/nix-mount-preflight.nix is a required toToken load, not optionalToken.
# tests/runtime-headless-zero.nix is a required toToken load, not optionalToken.
# tests/surmount-2-ssd-layout.nix is a required toToken load, not optionalToken.
# tests/surmount-2-nix-store-signing.nix is optionalToken (pathExists).
# When that file exists, load it. A throw is a red dest-eval (TDD until
# dest signing product lands). Do not tryEval-swallow.
# tests/bus-relay-surmount-2.nix is a required toToken load.
# Named dest dest-eval token:
# bus-relay-surmount-2-ok webhook-key default HMAC
# tests/bus-relay-surmount-2-host-local.nix is a required toToken load.
# Named dest dest-eval token:
# bus-relay-surmount-2-host-local-ok webhook-key default HMAC
# tests/bus-relay-admin-socket-dest-eval.nix is optionalToken (pathExists).
# Named dest dest-eval contract:
# bus-relay-admin-socket-ok
# tests/fleet-scanner-timer.nix is optionalToken (pathExists).
# Named dest dest-eval tokens:
# fleet-scanner-timer-default-off
# fleet-scanner-timer-oncalendar-when-enabled
# fleet-scanner-timer-no-network-listener
# fleet-scanner-package-attr-present (optional inside that file until CLI overlay)
# tests/deploy-rs-temp-path.nix is a required toToken load, not optionalToken.
# tests/yanked-crate-dest-gate.nix is a required toToken load, not optionalToken.
# tests/rustc-floor-identity-1.101.0.nix is a required toToken load.
# tests/horizon-rust-1.101.0-overlay-dest-eval.nix is a required toToken load.
# tests/horizon-rust-1.101.0-overlay-tests-dest-eval.nix is a required toToken load.
# tests/horizon-rust-1.101.0-overlay-test-shim-dest-eval.nix is a required toToken load.
# tests/official-dist-rustc-1.101.0-dest-eval.nix is a required toToken load.
# tests/official-dist-cargo-1.101.0-dest-eval.nix is a required toToken load.
# tests/official-dist-clippy-1.101.0-dest-eval.nix is a required toToken load.
# tests/official-dist-rustfmt-1.101.0-dest-eval.nix is a required toToken load.
# tests/switch-to-configuration-ng-rust-1.101.0-dest-eval.nix is a required toToken load, not optionalToken.
# dest-eval-contracts stays instantiate-only.
# Named dest dest-eval token: switch-to-configuration-ng-rust-1.101.0-ok
# Named dest dest-eval file: tests/switch-to-configuration-ng-rust-1.101.0-dest-eval.nix
# This load does not nix build switch-to-configuration-ng.
# tests/surmount-1-modernize-dest-eval.nix is a required toToken load, not optionalToken.
# Named dest dest-eval token: surmount-1-modernize-ok
# Named dest dest-eval file: tests/surmount-1-modernize-dest-eval.nix
# tests/cargo-llvm-cov-check-overlay.nix is a required toToken load, not optionalToken.
# dest-eval-contracts stays instantiate-only.
# Named dest dest-eval token: cargo-llvm-cov-check-overlay-ok
# Named dest dest-eval file: tests/cargo-llvm-cov-check-overlay.nix
# This load does not nix build cargo-llvm-cov.
# tests/splora-web-wasm32-std.nix is a required toToken load, not optionalToken.
# dest-eval-contracts stays instantiate-only.
# Named dest dest-eval token: splora-web-wasm32-std-ok
# Named dest dest-eval file: tests/splora-web-wasm32-std.nix
# This load does not nix build splora-web or dest dest-nix mail-vps.
# tests/sshguard-check-overlay.nix is a required toToken load, not optionalToken.
# dest-eval-contracts stays instantiate-only.
# Named dest dest-eval token: sshguard-check-overlay-ok
# Named dest dest-eval file: tests/sshguard-check-overlay.nix
# This load does not nix build sshguard.
# tests/bitcoind-32.2.nix is a required toToken load, not optionalToken.
# dest-eval-contracts stays instantiate-only.
# Named dest dest-eval token: bitcoind-32.2-ok
# Named dest dest-eval file: tests/bitcoind-32.2.nix
# This load does not nix build bitcoind.
# tests/stalwart-rustversion-unit-graph.nix is a required toToken load, not optionalToken.
# dest-eval-contracts stays instantiate-only.
# Named dest dest-eval token: stalwart-rustversion-unit-graph-ok
# Named dest dest-eval file: tests/stalwart-rustversion-unit-graph.nix
# This load does not nix build stalwart-mail.
# Contract: no custom bash rustc wrapper, no NIX_LDFLAGS forcing
# libjemalloc.so (DF_STATIC_TLS) onto proc-macros, rustc 1.101.0 overlay
# floor, doCheck=true, JEMALLOC_OVERRIDE via tikv-jemalloc-sys. mill wrap
# leftover strings fail dest dest-eval.
# tests/fetchzip-fetchpatch-fod.nix is a required toToken load, not optionalToken.
# dest-eval-contracts stays instantiate-only.
# Named dest dest-eval token: fetchzip-fetchpatch-fod-ok
# Named dest dest-eval file: tests/fetchzip-fetchpatch-fod.nix
# This load inspects fetchzip and fetchpatch drv attributes at eval
# (outputHashMode, builder, unpack, postFetch). It does not realize FODs.
# Success token is context-free (wrapBoot bash builder is labeled without
# derivation context) so dest-eval-contracts builtins.toFile can nix
# build at dest client 0.
# Named dest dest-eval contract in tests/surmount-2-nix-store-signing.nix:
# surmount_2_nix_store_signing_ok_dest_secret_key_files_host_path
# Named dest dest-eval contracts in tests/deploy-rs-temp-path.nix:
# deploy_rs_temp_path_ok_mail_vps_is_run_deploy_rs
# deploy_rs_temp_path_ok_surmount_2_is_run_deploy_rs
# deploy_rs_temp_path_ok_public_dest_fs_does_not_shadow
# deploy_rs_temp_path_ok_tmp_var_fixture_does_not_shadow
# Named dest dest-eval contracts in tests/switch-to-configuration-ng-rust-1.101.0-dest-eval.nix:
# switch_to_configuration_ng_rustc_cargo_are_1_101_0
# dest-eval-contracts stays instantiate-only. This load does not nix build
# switch-to-configuration-ng.
# Named dest dest-eval contracts in tests/surmount-1-modernize-dest-eval.nix:
# shared_host_base_imported_by_mail_vps_and_surmount_2
# shared_host_base_imports_four_disable_modules
# mail_vps_cpu_is_x86_64_v3
# surmount_2_cpu_is_x86_64_v4
# pre_switch_check_disabled_on_surmount_2_only
# stalwart_webui_is_2_3_0
# stalwart_cold_backup_tool_present
# Named dest dest-eval token in tests/cargo-llvm-cov-check-overlay.nix:
# cargo-llvm-cov-check-overlay-ok
# Named dest dest-eval token in tests/splora-web-wasm32-std.nix:
# splora-web-wasm32-std-ok
# Named dest dest-eval token in tests/sshguard-check-overlay.nix:
# sshguard-check-overlay-ok
# Named dest dest-eval token in tests/bitcoind-32.2.nix:
# bitcoind-32.2-ok
# Named dest dest-eval token in tests/stalwart-rustversion-unit-graph.nix:
# stalwart-rustversion-unit-graph-ok
# dest-eval-contracts still proves rustc 1.101.0 floor, doCheck=true,
# no custom bash rustc wrapper, and no NIX_LDFLAGS forcing libjemalloc.so
# onto proc-macros. mill wrap leftover strings fail dest dest-eval.
# Named dest dest-eval contracts in tests/nix-mount-preflight.nix:
# nix_mount_preflight_ok_public_config_skips_when_no_nix
# nix_mount_preflight_ok_rejects_bind_alias_fixture
# nix_mount_preflight_ok_passes_dedicated_uuid_fixture
# Named dest dest-eval contracts in tests/surmount-2-ssd-layout.nix:
# surmount_2_ssd_layout_ok_public_config_skips_home_var
# surmount_2_ssd_layout_ok_fixture_bind_depends
# surmount_2_ssd_layout_ok_throws_when_depends_omits_parent
# surmount_2_ssd_layout_ok_throws_when_var_tmp_lacks_needed_for_boot
# Named dest dest-eval contracts in tests/surmount-2-nix-hdd.nix:
# surmount_2_nix_hdd_ok_tmpdir_is_nix_tmp
# Named dest dest-eval contracts in tests/runtime-headless-zero.nix:
# runtime_headless_zero_ok_clean_dest
# runtime_headless_zero_throws_on_injected_python3
# runtime_headless_zero_throws_on_injected_ghc
# runtime_headless_zero_throws_on_injected_shared_mime_info
# Named dest dest-eval contracts in tests/yanked-crate-dest-gate.nix:
# yanked_crate_dest_gate_ok_deny_toml_yanked_deny
# yanked_crate_dest_gate_ok_ignore_is_only_rustsec_2024_0436
# yanked_crate_dest_gate_ok_dest_audit_does_not_disable_yanked
# yanked_crate_dest_gate_ok_dest_eval_contracts_loads_this
# tests/mail-vps-rustc-floor-pinned-drv.nix is a required toToken load, not optionalToken.
# dest-eval-contracts stays instantiate-only and does not nix build the compilers.
# Named dest dest-eval token: mail-vps-rustc-floor-pinned-drv-ok
# Named dest dest-eval file: tests/mail-vps-rustc-floor-pinned-drv.nix
# dest-eval-contracts throws when dest-eval tokens name below-floor rustc:
# rustc-1.99.1
# rustc-wrapper-1.99.1
# rustc-1.100.1
# rustc-wrapper-1.100.1
# Named dest dest-eval token: dest-eval-contracts-below-floor-rustc-names-ok
# dest-eval-contracts stays instantiate-only. This check does not nix
# build rustc and does not instantiate dest system.build.toplevel.
# tests/ha-service-backends.nix is a required toToken load, not optionalToken.
# Named dest dest-eval tokens (2E CONDITIONAL PASS):
# backends_blue_green_units_exist
# backends_inactive_slot_receives_no_ingress
# web_legacy_unit_disabled_when_ha_enabled
# backends_ha_enable_without_packages_fails_eval
# tests/ha-certificates-dns.nix is a required toToken load, not optionalToken.
# Named dest dest-eval tokens:
# certs_independent_dns01_per_host
# certs_private_keys_never_leave_host
# dkim_selectors_independent
# dns_update_is_idempotent
# tests/ha-resources.nix is a required toToken load, not optionalToken.
# Named dest dest-eval tokens:
# dest_cpu_quota_and_affinity_applied
# dest_iouring_sqpoll_and_idle_poll_applied
# dest_memory_high_and_swap_disabled
# dest_lake_mounts_and_scheduler
# tests/arti-isolated.nix is a required toToken load, not optionalToken.
# Named dest dest-eval tokens:
# arti_each_service_has_distinct_daemon_user_and_paths
# arti_catalog_exposes_only_declared_ports
# arti_private_services_require_restricted_discovery
# arti_package_enables_restricted_discovery
# arti_module_contains_no_shell_helpers
# arti_launch_never_regenerates_missing_identity
# tests/stalwart-pg-ha.nix is a required toToken load, not optionalToken.
# Named dest dest-eval token: stalwart_pg_options_render
# tests/splora-pg-metadata-dest-eval.nix is a required toToken load, not optionalToken.
# Named dest dest-eval tokens:
# splora_hosts_independent_chain_sources
# splora_pg_metadata_ownership_no_secrets
# tests/management-ui-pg.nix is a required toToken load, not optionalToken.
# Named dest dest-eval token: management-ui-pg-ok
# Dest-eval of T7 crate tests (Heartwood 7.3 names; dest cargo owns green):
# ui_accounts_and_bans_migrate
# ui_nwc_encrypted_at_rest
# ui_session_cross_host_verify
# ui_replay_rejected_across_hosts
# ui_rate_limit_global
# Keep start_onion_discovery and start_ha_status.
# nix/ha/{hosts,witness,packages,checks}.nix are required dest dest-eval loads.
# Named dest dest-eval tokens:
# ha-hosts-ok
# ha-witness-ok
# ha-packages-ok
# ha-checks-ok
# tests/vaultwarden-pg.nix is a required toToken load, not optionalToken.
# Named dest dest-eval tokens:
# vaultwarden_enabled_requires_postgres
# vaultwarden_database_url_not_in_store
# vaultwarden_per_host_tokens
# vaultwarden_package_pin
# A red sibling dest-eval throws. Do not tryEval-swallow.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 build .#checks.x86_64-linux.dest-eval-contracts
#
# Instantiate only. Do not just deploy.
{
  flake ? builtins.getFlake (toString ./..),
  # flake.nix dest-eval-contracts passes nixpkgs.lib (mail-vps nixosSystem).
  # Default flake.inputs.nixpkgs.lib can be the unextended tree lib.
  # pkgs.lib has no nixosSystem.
  lib ? flake.inputs.nixpkgs.lib,
  nixosSystem ? null,
}:
let
  pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
  # Functors (ha-service-backends, ha-resources, arti-isolated, splora-ha)
  # call lib.nixosSystem. Overlay flake nixosSystem when the passed lib
  # is pkgs.lib or the unextended nixpkgs tree lib.
  baseLib = if builtins.isAttrs lib then lib else import (flake.inputs.nixpkgs + "/lib");
  resolvedNixosSystem =
    if nixosSystem != null then
      nixosSystem
    else if baseLib ? nixosSystem then
      baseLib.nixosSystem
    else
      args:
      import (flake.inputs.nixpkgs + "/nixos/lib/eval-config.nix") (
        {
          lib = baseLib;
          system = args.system or null;
        }
        // args
      );
  libWithNixos =
    if baseLib ? nixosSystem then baseLib else baseLib // { nixosSystem = resolvedNixosSystem; };
  flakeForLoad = flake // {
    inputs = flake.inputs // {
      nixpkgs = flake.inputs.nixpkgs // {
        lib = libWithNixos;
      };
    };
  };

  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;

  belowFloorRustcNames = [
    "rustc-1.99.1"
    "rustc-wrapper-1.99.1"
    "rustc-1.100.1"
    "rustc-wrapper-1.100.1"
  ];

  belowFloorHits = text: builtins.filter (n: hasInfix n text) belowFloorRustcNames;

  refuseBelowFloor =
    label: text:
    let
      hits = belowFloorHits text;
    in
    if hits != [ ] then
      throw (
        "dest-eval-contracts: "
        + label
        + " names below-floor rustc: "
        + builtins.concatStringsSep " "
        hits
      )
    else
      text;

  toToken =
    value:
    if builtins.isString value then
      refuseBelowFloor "dest-eval token" value
    else if builtins.isList value then
      builtins.concatStringsSep " " (map toToken value)
    else if builtins.isAttrs value && value ? ok then
      toToken value.ok
    else if builtins.isAttrs value && value ? binaryTarball then
      "nix-pin-ok"
    else if builtins.isAttrs value && value ? destHostAware then
      "gccarch-host-aware-ok"
    else if builtins.isAttrs value && (value.type or null) == "derivation" then
      refuseBelowFloor "dest-eval derivation" (value.name or "")
    else if builtins.isAttrs value then
      throw "dest-eval-contracts: dest-eval attrset has no token"
    else
      throw "dest-eval-contracts: dest-eval did not return a token";

  load =
    path:
    let
      # Sibling dest-evals call getFlake on toString ./.. of the flake
      # store copy (unlocked). Pass the in-eval flake. currentSystem is
      # missing in pure dest-eval; dest is x86_64-linux.
      raw = builtins.scopedImport {
        builtins = builtins // {
          getFlake = _: flake;
          currentSystem = "x86_64-linux";
        };
      } path;
      # scram takes { self, pkgs, lib }. { flake }: files reject extra
      # attrs. Pass only formals from the richer set.
      callArgs = {
        flake = flakeForLoad;
        inherit pkgs;
        lib = libWithNixos;
        self = flakeForLoad;
      };
    in
    if builtins.isFunction raw then
      raw (builtins.intersectAttrs (builtins.functionArgs raw) callArgs)
    else
      raw;

  optionalToken = rel: if !(builtins.pathExists rel) then "" else toToken (load rel);

  pin = toToken (load ./nix-pin.nix);
  identity = toToken (load ./rustc-floor-identity-1.101.0.nix);
  identityA1 =
    let
      r = builtins.tryEval (load ./rustc-floor-identity-1.99.1.nix);
    in
    if r.success then
      throw "tests/rustc-floor-identity-1.99.1.nix must throw"
    else
      "rustc-floor-identity-a1-throws";
  testdata = toToken (load ./surmount-rustc-floor-check-src-testdata.nix);
  package = toToken (load ./surmount-2-rustc-floor-check-package.nix);
  lzbt = toToken (load ./lzbt-systemd-rustc-1.101.0.nix);
  busRelay = toToken (load ./bus-relay-surmount-2.nix);
  busRelayHostLocal = toToken (load ./bus-relay-surmount-2-host-local.nix);
  busRelayAdmin = optionalToken ./bus-relay-admin-socket-dest-eval.nix;
  storeMigrate = toToken (load ./stalwart-store-migrate.nix);
  overlayDest = toToken (load ./horizon-rust-1.101.0-overlay-dest-eval.nix);
  fetchzipFetchpatchFod = toToken (load ./fetchzip-fetchpatch-fod.nix);
  overlayTests = toToken (load ./horizon-rust-1.101.0-overlay-tests-dest-eval.nix);
  overlayShim = toToken (load ./horizon-rust-1.101.0-overlay-test-shim-dest-eval.nix);
  officialRustc = toToken (load ./official-dist-rustc-1.101.0-dest-eval.nix);
  officialCargo = toToken (load ./official-dist-cargo-1.101.0-dest-eval.nix);
  officialClippy = toToken (load ./official-dist-clippy-1.101.0-dest-eval.nix);
  officialRustfmt = toToken (load ./official-dist-rustfmt-1.101.0-dest-eval.nix);
  yanked = toToken (load ./yanked-crate-dest-gate.nix);
  mkpkgsbare = toToken (load ./mkpkgsbare-no-rust-overlay.nix);
  gccarch = optionalToken ./gccarch-host-aware.nix;
  scram = optionalToken ./scram-avail-floor.nix;
  wraps = optionalToken ./make-binary-wrapper.nix;
  pythonZero = optionalToken ./runtime-python-zero.nix;
  nixMount = toToken (load ./nix-mount-preflight.nix);
  nixHdd = toToken (load ./surmount-2-nix-hdd.nix);
  ssdLayout = toToken (load ./surmount-2-ssd-layout.nix);
  headlessZero = toToken (load ./runtime-headless-zero.nix);
  storeSigning = optionalToken ./surmount-2-nix-store-signing.nix;
  # Named dest dest-eval tokens from tests/fleet-scanner-timer.nix.
  # optionalToken pathExists so dest-eval does not wait on the CLI overlay.
  fleetScannerTimer = optionalToken ./fleet-scanner-timer.nix;
  deployRsTempPath = toToken (load ./deploy-rs-temp-path.nix);
  # dest-eval-contracts stays instantiate-only.
  # Named dest dest-eval token: switch-to-configuration-ng-rust-1.101.0-ok
  # Named dest dest-eval file: tests/switch-to-configuration-ng-rust-1.101.0-dest-eval.nix
  # This load does not nix build switch-to-configuration-ng.
  switchToConfigurationNgRust = toToken (
    load ./switch-to-configuration-ng-rust-1.101.0-dest-eval.nix
  );
  # Named dest dest-eval token: surmount-1-modernize-ok
  # Named dest dest-eval file: tests/surmount-1-modernize-dest-eval.nix
  surmount1Modernize = toToken (load ./surmount-1-modernize-dest-eval.nix);
  # Named dest dest-eval token: cargo-llvm-cov-check-overlay-ok
  # Named dest dest-eval file: tests/cargo-llvm-cov-check-overlay.nix
  # dest-eval-contracts stays instantiate-only. This load does not nix
  # build cargo-llvm-cov.
  cargoLlvmCov = toToken (load ./cargo-llvm-cov-check-overlay.nix);
  # Named dest dest-eval token: splora-web-wasm32-std-ok
  # Named dest dest-eval file: tests/splora-web-wasm32-std.nix
  # dest-eval-contracts stays instantiate-only. This load does not nix
  # build splora-web and does not dest dest-nix mail-vps.
  sploraWebWasm32Std = toToken (load ./splora-web-wasm32-std.nix);
  # Named dest dest-eval token: sshguard-check-overlay-ok
  # Named dest dest-eval file: tests/sshguard-check-overlay.nix
  # dest-eval-contracts stays instantiate-only. This load does not nix
  # build sshguard.
  sshguardCheckOverlay = toToken (load ./sshguard-check-overlay.nix);
  # Named dest dest-eval token: bitcoind-32.2-ok
  # Named dest dest-eval file: tests/bitcoind-32.2.nix
  # dest-eval-contracts stays instantiate-only. This load does not nix
  # build bitcoind.
  bitcoind322 = toToken (load ./bitcoind-32.2.nix);
  # Named dest dest-eval token: stalwart-rustversion-unit-graph-ok
  # Named dest dest-eval file: tests/stalwart-rustversion-unit-graph.nix
  # dest-eval-contracts stays instantiate-only. This load does not nix
  # build stalwart-mail. Contract: no custom bash rustc wrapper,
  # no NIX_LDFLAGS forcing libjemalloc.so (DF_STATIC_TLS) onto
  # proc-macros, rustc 1.101.0 overlay floor, doCheck=true,
  # JEMALLOC_OVERRIDE via tikv-jemalloc-sys. mill wrap leftover strings
  # fail dest dest-eval.
  stalwartRustversionUnitGraph = toToken (load ./stalwart-rustversion-unit-graph.nix);
  # Named dest dest-eval token: mail-vps-rustc-floor-pinned-drv-ok
  # Named dest dest-eval file: tests/mail-vps-rustc-floor-pinned-drv.nix
  # dest-eval-contracts stays instantiate-only. This load does not nix
  # build rustc, cargo, clippy, or rustfmt.
  mailVpsRustcFloor = toToken (load ./mail-vps-rustc-floor-pinned-drv.nix);
  # Named dest dest-eval tokens from tests/ha-service-backends.nix.
  # Functor plus { ok = [ ... ]; }. Do not optionalToken-swallow.
  haServiceBackends =
    let
      raw = load ./ha-service-backends.nix;
    in
    toToken (raw {
      inherit pkgs;
      lib = libWithNixos;
    });
  # Named dest dest-eval tokens from tests/ha-certificates-dns.nix.
  # Functor plus ok string. Do not optionalToken-swallow.
  haCertificatesDns =
    let
      raw = load ./ha-certificates-dns.nix;
    in
    toToken (raw {
      inherit pkgs;
      lib = libWithNixos;
    });
  # Named dest dest-eval tokens from tests/ha-resources.nix.
  # Functor plus { ok = [ ... ]; }. Do not optionalToken-swallow.
  haResources =
    let
      raw = load ./ha-resources.nix;
    in
    toToken (raw {
      inherit pkgs;
      lib = libWithNixos;
    });
  # Named dest dest-eval tokens from tests/arti-isolated.nix.
  # Functor plus { ok = [ ... ]; }. Do not optionalToken-swallow.
  artiIsolated =
    let
      raw = load ./arti-isolated.nix;
    in
    toToken (raw {
      inherit pkgs;
      lib = libWithNixos;
    });
  # Named dest dest-eval token from tests/stalwart-pg-ha.nix.
  # Function plus { ok = "stalwart_pg_options_render"; }. Do not optionalToken-swallow.
  # dest-eval-contracts lib is flake.nix nixpkgs.lib (mail-vps nixosSystem).
  # pkgs.lib has no nixosSystem. Sibling HA functors inherit libWithNixos.
  # this file is { flake, pkgs, lib }: and load already applies it.
  stalwartPgHa = toToken (load ./stalwart-pg-ha.nix);
  # nix/ha manifests are attrsets with no `ok`. Seq named fields, then tokens.
  haHosts = builtins.seq (import ../nix/ha/hosts.nix).nodes "ha-hosts-ok";
  haWitness = builtins.seq (import ../nix/ha/witness.nix).node "ha-witness-ok";
  haPackages = builtins.seq (import ../nix/ha/packages.nix).crates "ha-packages-ok";
  haChecks = builtins.seq (import ../nix/ha/checks.nix).destEvalFiles "ha-checks-ok";
  # Named dest dest-eval tokens from tests/splora-ha.nix (T9):
  # splora_dual_indexers_per_host splora_hosts_independent
  # splora_rpc_never_published. Functor plus { ok = [ ... ]; }.
  # pathExists so a dest copy without the file still evals.
  sploraHa =
    if !(builtins.pathExists ./splora-ha.nix) then
      ""
    else
      toToken (
        (load ./splora-ha.nix) {
          inherit pkgs;
          lib = libWithNixos;
        }
      );
  # Named dest dest-eval tokens from tests/splora-pg-metadata-dest-eval.nix (T9):
  # splora_hosts_independent_chain_sources
  # splora_pg_metadata_ownership_no_secrets. Functor plus { ok = [ ... ]; }.
  # Do not optionalToken-swallow. Required toToken load. Pass flake so
  # nixosSystem uses flake.nix nixpkgs.lib (pkgs.lib has no nixosSystem).
  sploraPgMetadata =
    let
      raw = load ./splora-pg-metadata-dest-eval.nix;
    in
    toToken (raw {
      flake = flakeForLoad;
      inherit pkgs;
      lib = libWithNixos;
    });
  # Named dest dest-eval token from tests/management-ui-pg.nix (T7):
  # management-ui-pg-ok. Function returns that string. Dest-eval of T7
  # crate tests in heartwood_t7.rs plus start_ha_status and
  # start_onion_discovery in main.rs. load already applies { flake, pkgs, lib }.
  # Do not optionalToken-swallow. Required toToken load. Pass flake so
  # nixosSystem uses flake.nix nixpkgs.lib (pkgs.lib has no nixosSystem).
  managementUiPg = toToken (load ./management-ui-pg.nix);
  # Named dest dest-eval tokens from tests/vaultwarden-pg.nix (T10):
  # vaultwarden_enabled_requires_postgres
  # vaultwarden_database_url_not_in_store
  # vaultwarden_per_host_tokens
  # vaultwarden_package_pin. Function plus { ok = "..."; }.
  # Do not optionalToken-swallow. Required toToken load. Pass flake so
  # nixosSystem uses flake.nix nixpkgs.lib (pkgs.lib has no nixosSystem).
  # load already applies { flake, pkgs, lib }. Dest-eval imports
  # nix/packages/vaultwarden.nix with { inherit lib; } (pin, not drv).
  # This load does not dest cargo and does not copy rsa_key.
  vaultwardenPg = toToken (load ./vaultwarden-pg.nix);
  # SER-44: Anthropic/Claude egress block (hosts sinkhole + iptables OUTPUT DROP)
  # on both mail-vps (surmount-1) and surmount-2. Instantiate-only.
  # Named dest dest-eval token: anthropic-egress-block-ok
  anthropicEgressBlock =
    let
      domains = [
        "anthropic.com"
        "www.anthropic.com"
        "api.anthropic.com"
        "console.anthropic.com"
        "docs.anthropic.com"
        "support.anthropic.com"
        "privacy.anthropic.com"
        "s-cdn.anthropic.com"
        "statsig.anthropic.com"
        "sentry.anthropic.com"
        "claude.ai"
        "www.claude.ai"
        "support.claude.com"
        "api.claude.ai"
        "claude.com"
        "www.claude.com"
        "platform.claude.com"
        "console.claude.com"
        "assets-proxy.anthropic.com"
        "claudeusercontent.com"
        "www.claudeusercontent.com"
        "docs.claude.com"
        "code.claude.com"
      ];
      ipv4Cidrs = [
        "160.79.104.0/21"
        "153.61.208.0/20"
        "153.61.224.0/22"
        "216.73.216.0/22"
      ];
      ipv6Cidrs = [
        "2607:6bc0::/48"
        "2607:6bc0:11::/48"
      ];
      mkDropRule =
        bin: cidr:
        "while ${bin} -w -D OUTPUT -d ${cidr} -j DROP 2>/dev/null; do :; done; ${bin} -w -I OUTPUT 1 -d ${cidr} -j DROP";
      mkStopRule =
        bin: cidr: "while ${bin} -w -D OUTPUT -d ${cidr} -j DROP 2>/dev/null; do :; done || true";
      expectedHostLines =
        [
          "# BEGIN ANTHROPIC BLACKLIST"
          "# END ANTHROPIC BLACKLIST"
        ]
        ++ builtins.concatLists (
          map (d: [
            "0.0.0.0 ${d}"
            ":: ${d}"
          ]) domains
        );
      expectedFwRules =
        map (mkDropRule "iptables") ipv4Cidrs ++ map (mkDropRule "ip6tables") ipv6Cidrs;
      expectedStopRules =
        map (mkStopRule "iptables") ipv4Cidrs ++ map (mkStopRule "ip6tables") ipv6Cidrs;
      forbiddenCidrs = [
        "209.249.57.0/24"
        "34.162."
      ];
      checkHost =
        hostName: cfg:
        let
          extraHosts = cfg.networking.extraHosts or "";
          hostLines = builtins.filter builtins.isString (builtins.split "\n" extraHosts);
          missingHosts = builtins.filter (line: !(builtins.elem line hostLines)) expectedHostLines;
          fwEnable = cfg.networking.firewall.enable or false;
          extraCommands = cfg.networking.firewall.extraCommands or "";
          stopCommands = cfg.networking.firewall.extraStopCommands or "";
          missingFw = builtins.filter (rule: !(hasInfix rule extraCommands)) expectedFwRules;
          missingStop = builtins.filter (rule: !(hasInfix rule stopCommands)) expectedStopRules;
          badCidrs = builtins.filter (cidr: hasInfix cidr extraCommands) forbiddenCidrs;
        in
        if fwEnable != true then
          throw "anthropic-egress-block: ${hostName} networking.firewall.enable must be true"
        else if missingHosts != [ ] then
          throw (
            "anthropic-egress-block: ${hostName} networking.extraHosts missing: "
            + builtins.concatStringsSep ", " missingHosts
          )
        else if missingFw != [ ] then
          throw (
            "anthropic-egress-block: ${hostName} networking.firewall.extraCommands missing: "
            + builtins.concatStringsSep " | " missingFw
          )
        else if missingStop != [ ] then
          throw (
            "anthropic-egress-block: ${hostName} networking.firewall.extraStopCommands missing: "
            + builtins.concatStringsSep " | " missingStop
          )
        else if badCidrs != [ ] then
          throw (
            "anthropic-egress-block: ${hostName} extraCommands must not block: "
            + builtins.concatStringsSep ", " badCidrs
          )
        else
          true;
      mailVpsOk = checkHost "mail-vps" flake.nixosConfigurations.mail-vps.config;
      surmount2Ok = checkHost "surmount-2" flake.nixosConfigurations.surmount-2.config;
    in
    assert mailVpsOk;
    assert surmount2Ok;
    "anthropic-egress-block-ok";
  # SER-46 contract: Linux 6.18.71 modDirVersion must be regenerated in the
  # kernel derivation on both mail-vps (surmount-1) and surmount-2. This
  # contract fails if the kernel override goes back to overrideAttrs or
  # otherwise leaves 6.18.67 baked into the kernel derivation.
  # Named dest dest-eval token: kernel-6.18.71-moddirversion-ok
  kernel61871ModDirVersion =
    let
      checkHost =
        hostName: cfg:
        let
          kernel = cfg.boot.kernelPackages.kernel;
          version = kernel.version or null;
          modDirVersion = kernel.modDirVersion or null;
          passthruModDirVersion = kernel.passthru.modDirVersion or null;
          drvText = builtins.toJSON kernel.drvAttrs;
        in
        if version != "6.18.71" then
          throw (
            "kernel-6.18.71-moddirversion: ${hostName} boot.kernelPackages.kernel.version must be 6.18.71, got "
            + builtins.toJSON version
          )
        else if modDirVersion != "6.18.71" then
          throw (
            "kernel-6.18.71-moddirversion: ${hostName} boot.kernelPackages.kernel.modDirVersion must be 6.18.71, got "
            + builtins.toJSON modDirVersion
          )
        else if passthruModDirVersion != "6.18.71" then
          throw (
            "kernel-6.18.71-moddirversion: ${hostName} boot.kernelPackages.kernel.passthru.modDirVersion must be 6.18.71, got "
            + builtins.toJSON passthruModDirVersion
          )
        else if hasInfix "6.18.67" drvText then
          throw "kernel-6.18.71-moddirversion: ${hostName} kernel .drv still contains 6.18.67"
        else if !(hasInfix "lib/modules/6.18.71" drvText) then
          throw "kernel-6.18.71-moddirversion: ${hostName} kernel .drv is missing lib/modules/6.18.71"
        else
          true;
      mailVpsOk = checkHost "mail-vps" flake.nixosConfigurations.mail-vps.config;
      surmount2Ok = checkHost "surmount-2" flake.nixosConfigurations.surmount-2.config;
    in
    assert mailVpsOk;
    assert surmount2Ok;
    "kernel-6.18.71-moddirversion-ok";
  # Pure-Nix automated storage hygiene contract on both mail-vps (surmount-1)
  # and surmount-2: automatic daily GC (>14d), automatic store optimisation,
  # min-free >= 100 GiB, and max-free >= min-free. Instantiate-only.
  # Named dest dest-eval token: storage-hygiene-ok
  storageHygiene =
    let
      minFreeFloor = 100 * 1024 * 1024 * 1024;
      checkHost =
        hostName: cfg:
        let
          gcAuto = cfg.nix.gc.automatic or false;
          gcOptions = cfg.nix.gc.options or "";
          optimiseAuto = cfg.nix.optimise.automatic or false;
          minFree = cfg.nix.settings.min-free or null;
          maxFree = cfg.nix.settings.max-free or null;
        in
        if gcAuto != true then
          throw "storage-hygiene: ${hostName} nix.gc.automatic must be true"
        else if !(hasInfix "--delete-older-than 14d" gcOptions) then
          throw (
            "storage-hygiene: ${hostName} nix.gc.options must contain --delete-older-than 14d, got "
            + builtins.toJSON gcOptions
          )
        else if optimiseAuto != true then
          throw "storage-hygiene: ${hostName} nix.optimise.automatic must be true"
        else if !(builtins.isInt minFree) || minFree < minFreeFloor then
          throw (
            "storage-hygiene: ${hostName} nix.settings.min-free must be >= ${toString minFreeFloor} (100 GiB), got "
            + builtins.toJSON minFree
          )
        else if !(builtins.isInt maxFree) || maxFree < minFree then
          throw (
            "storage-hygiene: ${hostName} nix.settings.max-free must be >= nix.settings.min-free (${toString minFree}), got "
            + builtins.toJSON maxFree
          )
        else
          true;
      mailVpsOk = checkHost "mail-vps" flake.nixosConfigurations.mail-vps.config;
      surmount2Ok = checkHost "surmount-2" flake.nixosConfigurations.surmount-2.config;
    in
    assert mailVpsOk;
    assert surmount2Ok;
    "storage-hygiene-ok";
  # SER-40 pure-Nix activation preflight contract: every Surmount-owned
  # system.activationScripts.* on mail-vps and surmount-2 must be in the
  # audited set, enabled bus-relay must expose both HMAC and Ed25519
  # activation scripts, and surmount-deploy-host must wire both
  # bus_relay_key_preflight (HMAC + Ed25519) and
  # activation_secrets_preflight on both hosts. Instantiate-only.
  # Named dest dest-eval token: activation-preflight-contract-ok
  activationPreflightContract =
    let
      audited = [
        "surmountBusRelayKey"
        "surmountBusRelayEd25519"
        "surmountDeploySecrets"
        "surmount-mail-tls-copy"
        "surmount-mail-hint"
      ];
      isSurmountScript = name: builtins.substring 0 8 name == "surmount";
      checkHost =
        hostName: cfg:
        let
          scriptNames = builtins.attrNames (cfg.system.activationScripts or { });
          surmountScripts = builtins.filter isSurmountScript scriptNames;
          unaudited = builtins.filter (n: !(builtins.elem n audited)) surmountScripts;
          busEnabled = cfg.surmount.busRelay.enable or false;
          reqDeploy = cfg.surmount.secrets.requireDeployMaterial or false;
          reqPaths = cfg.surmount.secrets.requiredHostPaths or [ ];
        in
        if unaudited != [ ] then
          throw (
            "activation-preflight-contract: ${hostName} has unaudited Surmount activationScripts: "
            + builtins.concatStringsSep ", " unaudited
          )
        else if busEnabled && !(builtins.elem "surmountBusRelayKey" scriptNames) then
          throw "activation-preflight-contract: ${hostName} busRelay enabled without surmountBusRelayKey activation script"
        else if busEnabled && !(builtins.elem "surmountBusRelayEd25519" scriptNames) then
          throw "activation-preflight-contract: ${hostName} busRelay enabled without surmountBusRelayEd25519 activation script"
        else if
          reqDeploy && reqPaths != [ ] && !(builtins.elem "surmountDeploySecrets" scriptNames)
        then
          throw "activation-preflight-contract: ${hostName} requireDeployMaterial without surmountDeploySecrets activation script"
        else
          true;
      deploySrc = ../crates/surmount-deploy-host/src;
      preflightSrc = builtins.readFile (deploySrc + "/bus_relay_key_preflight.rs");
      surmount2Src = builtins.readFile (deploySrc + "/deploy_surmount_2.rs");
      pipelineSrc = builtins.readFile (deploySrc + "/deploy_pipeline.rs");
      mailVpsOk = checkHost "mail-vps" flake.nixosConfigurations.mail-vps.config;
      surmount2Ok = checkHost "surmount-2" flake.nixosConfigurations.surmount-2.config;
    in
    assert mailVpsOk;
    assert surmount2Ok;
    if !(hasInfix "surmount-bus-relay.webhook.sec" preflightSrc) then
      throw "activation-preflight-contract: bus_relay_key_preflight.rs missing surmount-bus-relay.webhook.sec"
    else if !(hasInfix "surmount-bus-relay.ed25519" preflightSrc) then
      throw "activation-preflight-contract: bus_relay_key_preflight.rs missing surmount-bus-relay.ed25519"
    else if !(hasInfix "init-key" preflightSrc) || !(hasInfix "init-ed25519" preflightSrc) then
      throw "activation-preflight-contract: bus_relay_key_preflight.rs missing init-key / init-ed25519 commands"
    else if !(hasInfix "pub fn activation_secrets_preflight_script(" preflightSrc) then
      throw "activation-preflight-contract: bus_relay_key_preflight.rs missing activation_secrets_preflight_script"
    else if
      !(hasInfix "surmountDeploySecrets" preflightSrc)
      || !(hasInfix "surmount-mail-tls-copy" preflightSrc)
      || !(hasInfix "LoadCredential=" preflightSrc)
      || !(hasInfix "EnvironmentFile=" preflightSrc)
      || !(hasInfix "surmount-heartwood-ops init-key" preflightSrc)
    then
      throw "activation-preflight-contract: activation_secrets_preflight_script missing audited checks"
    else if
      !(hasInfix "bus_relay_key_preflight(exec, t, REMOTE_TOPLEVEL_ROOT)?" surmount2Src)
      || !(hasInfix "activation_secrets_preflight(exec, t, REMOTE_TOPLEVEL_ROOT)?" surmount2Src)
    then
      throw "activation-preflight-contract: deploy_surmount_2.rs must run bus_relay_key_preflight and activation_secrets_preflight"
    else if
      !(hasInfix "bus_relay_key_preflight(exec, t, &activatable)?" pipelineSrc)
      || !(hasInfix "activation_secrets_preflight(exec, t, &activatable)?" pipelineSrc)
    then
      throw "activation-preflight-contract: deploy_pipeline.rs (mail-vps) must run bus_relay_key_preflight and activation_secrets_preflight"
    else
      "activation-preflight-contract-ok";
  parts = builtins.filter (p: p != "") [
    pin
    identity
    identityA1
    testdata
    package
    lzbt
    busRelay
    busRelayHostLocal
    busRelayAdmin
    storeMigrate
    overlayDest
    fetchzipFetchpatchFod
    overlayTests
    overlayShim
    officialRustc
    officialCargo
    officialClippy
    officialRustfmt
    yanked
    mkpkgsbare
    gccarch
    scram
    wraps
    pythonZero
    nixMount
    nixHdd
    ssdLayout
    headlessZero
    storeSigning
    fleetScannerTimer
    deployRsTempPath
    switchToConfigurationNgRust
    surmount1Modernize
    cargoLlvmCov
    sploraWebWasm32Std
    sshguardCheckOverlay
    bitcoind322
    stalwartRustversionUnitGraph
    mailVpsRustcFloor
    haServiceBackends
    haCertificatesDns
    haResources
    artiIsolated
    stalwartPgHa
    haHosts
    haWitness
    haPackages
    haChecks
    sploraHa
    sploraPgMetadata
    managementUiPg
    vaultwardenPg
    anthropicEgressBlock
    kernel61871ModDirVersion
    storageHygiene
    activationPreflightContract
  ];
  joined = builtins.concatStringsSep " " parts;
in
(refuseBelowFloor "dest-eval tokens" joined)
+ " dest-eval-contracts-below-floor-rustc-names-ok"
