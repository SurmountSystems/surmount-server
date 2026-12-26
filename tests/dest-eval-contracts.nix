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
# tests/bus-relay-admin-socket-dest-eval.nix is optionalToken (pathExists).
# Named dest dest-eval contract:
# bus-relay-admin-socket-ok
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
# A red sibling dest-eval throws. Do not tryEval-swallow.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 build .#checks.x86_64-linux.dest-eval-contracts
#
# Instantiate only. Do not just deploy.
{
  flake ? builtins.getFlake (toString ./..),
}:
let
  pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
  lib = pkgs.lib;

  toToken =
    value:
    if builtins.isString value then
      value
    else if builtins.isAttrs value && value ? ok then
      value.ok
    else if builtins.isAttrs value && value ? binaryTarball then
      "nix-pin-ok"
    else if builtins.isAttrs value && value ? destHostAware then
      "gccarch-host-aware-ok"
    else if builtins.isAttrs value && (value.type or null) == "derivation" then
      value.name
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
        inherit flake pkgs lib;
        self = flake;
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
  busRelayAdmin = optionalToken ./bus-relay-admin-socket-dest-eval.nix;
  storeMigrate = toToken (load ./stalwart-store-migrate.nix);
  overlayDest = toToken (load ./horizon-rust-1.101.0-overlay-dest-eval.nix);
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
  parts = builtins.filter (p: p != "") [
    pin
    identity
    identityA1
    testdata
    package
    lzbt
    busRelay
    busRelayAdmin
    storeMigrate
    overlayDest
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
    deployRsTempPath
    switchToConfigurationNgRust
    surmount1Modernize
    cargoLlvmCov
  ];
in
builtins.concatStringsSep " " parts
