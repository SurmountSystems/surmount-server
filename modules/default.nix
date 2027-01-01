# Import all Surmount NixOS modules.
# Host configurations should import this file (or the flake nixosModule).

{
  imports = [
    ./options.nix
    ./secrets.nix
    ./networking.nix
    ./hardening.nix
    # Disjoint mutual recovery SSH (host-path identity, never store keys).
    ./mutual-recovery-ssh.nix
    # Eternal Terminal (etserver) for reconnecting operator SSH.
    ./eternal-terminal.nix
    # Persistent size-capped journald paper trail (sshd VERBOSE, journal group).
    ./logging.nix
    # Surmount 0.16+ service (dual-disables stock stalwart-mail.nix +
    # stalwart.nix; owns services.stalwart). Before mail.nix.
    ./stalwart-service.nix
    ./mail.nix
    # Cutover gate. Default off. Does not set the Stalwart data directory.
    ./stalwart-store-migrate.nix
    ./web.nix
    ./management-ui.nix
    # One remote JSON-RPC Splora indexer (wraps imported services.splora).
    ./splora-indexer.nix
    # Arti onion/hidden service (REQUIRED product surface; management-publish).
    ./arti-hidden-service.nix
    # Domain C human vault (Vaultwarden; sample host stays enable=false).
    ./vaultwarden.nix
    ./backups.nix
    # Operator host console: pkgs.btop (Eternal Terminal / just btop).
    ./btop.nix
    # Guest /root/justfile (diagnose). Same file on every replica after switch.
    ./operator-justfile.nix
    # Last-line RAM defense (surmount-scram --watch). Highest priority.
    ./scram.nix
    # Optional swap file (path from host-local).
    ./swapfile.nix
    # Operator host hardware probe: pkgs.inxi (SSH / just host-inxi; no sudo).
    ./inxi.nix
    # ssh-ng remote builder + MemoryMax on nix-daemon (opt-in).
    ./remote-builder.nix
    # Optional Lean/Lake: default off, niced, MemoryMax on the lake unit.
    ./lake.nix
    # Optional Grok OSS: default off, user grok, MemoryMax, no boot TUI.
    ./grok-oss.nix
    # Grok OSS session bus relay: socket ingest, default off.
    ./bus-relay.nix
    # Mutual and witness uptime probes. Default off. Overlay
    # pkgs.surmount-uptime-monitor. Do not set enable = true here.
    ./uptime-monitor.nix
    # Optional Tau coding agent: default off, no daemon, no extensions.
    ./tau.nix
    # Wrapped Ookla Speedtest CLI. Mail host enables the package; timer stays off.
    ./speedtest.nix
    # fleet-scanner: ingest stored fleet-probe rows. Default off.
    ./fleet-scanner.nix
    # Flexible I/O tester (fio) for operator HDD sequential vs random probes.
    ./perf-tools.nix
    # Mail-host source builds: x86-64-v3. Default off (CI / generic).
    ./mail-host-cpu.nix
    ./mail-host-rust-cpu.nix
    ./systemd-mount-namespace-off.nix
    ./deploy-rs-run-dir.nix
    # Per-host DNS-01 TLS and DKIM. Default off. Overlay
    # pkgs.surmount-host-identity before enable = true.
    ./ha-certificates.nix
  ];
}
