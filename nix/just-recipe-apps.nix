# Flake apps for just recipes. Each program is a symlink whose file name
# is the recipe. surmount-deploy-host reads argv0 and runs that recipe.
# Names that already point at another package stay in flake.nix so this
# file does not replace them.
# deploy, deploy-dry-run and deploy-copy-rehearsal run
# crates/surmount-deploy-host/src/deploy_pipeline.rs. deploy and
# deploy-dry-run share run_pipeline and differ only in deploy-rs
# --dry-activate. just runs them with nix run --builders '' so horizon
# builds surmount-deploy-host itself from signed inputs (cache.nixos.org
# plus local builds) and never offloads it to surmount-1. Leftover
# vendor nix run .#deploy-rs-switch is nix/deploy-app.nix.
{ self, system }:
let
  bin = "${self.packages.${system}.surmount-deploy-host}/bin/surmount-deploy-host";
  linkFarm = self.inputs.nixpkgs.legacyPackages.${system}.linkFarm;
  names = [
    "default"
    "check"
    "ci"
    "check-remote"
    "audit-remote"
    "remote-nix-build"
    "audit"
    "deny"
    "check-ci"
    "fmt"
    "fmt-write"
    "test"
    "clippy"
    "dev"
    "publish"
    "deploy"
    "deploy-dry-run"
    "deploy-copy-rehearsal"
    "deploy-host"
    "btop"
    "host-inxi"
    "et"
    "grok-oss"
    "grok-oss-running"
    "host-logs"
    "host-status"
    "scram"
    "test-logging-eval"
    "test-sshd-hostkeys-eval"
    "test-eternal-terminal-eval"
    "test-inxi-eval"
    "test-btop-eval"
    "test-perf-tools-eval"
    "test-remote-builder-eval"
    "check-private-data"
    "check-leftover-agent-homes"
    "check-tls-hybrid"
    "secrets-prompt"
    "rekey"
    "diskstation-afp-mount"
    "diskstation-discover"
    "sync-static-sites-from-ds3018xs"
    "mailplus-copy-uid"
    "bootstrap-stalwart-token"
    "fix-public-dashboard"
    "host-cutover"
    "cutover-step"
    "render-host-profile-acme"
    "domain-audit"
    "dns-zone-namecheap"
    "rdns-shc"
    "laptop-renew-cert"
    "check-heavy"
    "vendor"
    "update-flakes"
    "update-software"
  ];
  farm = linkFarm "surmount-just-recipe-apps" (
    map (name: {
      name = name;
      path = bin;
    }) names
  );
  # Evaluating deploy-dry-run.program forces withFlake self .ok.
  # The passed app is the symlink. The check does not import this file
  # on that path, and it does not call getFlake.
  appFor =
    name:
    let
      plain = {
        type = "app";
        program = "${farm}/${name}";
      };
    in
    if name == "deploy-dry-run" then
      (import ./deploy-dry-run-check.nix {
        inherit self system;
        app = plain;
      }).deploy-dry-run
    else
      plain;
in
builtins.listToAttrs (
  map (name: {
    inherit name;
    value = appFor name;
  }) names
)
// {
  # Dest store wrap. Not the deploy-host farm. ELF PATH is dest rsync
  # and dest systemctl from nix/packages/surmount-nix-hdd-cutover.nix.
  dest-nix-hdd-cutover = {
    type = "app";
    program = "${self.packages.${system}.surmount-nix-hdd-cutover}/bin/dest-nix-hdd-cutover";
  };
}
