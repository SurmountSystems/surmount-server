# Carbonado object store

Replicated encrypted object layer for Git objects, verified blobs, mail
bodies, Splora snapshots, Vaultwarden attachments, and backups. PostgreSQL
keeps transactions, leases, queues, and indexes. Carbonado stores complete
objects on each host.

**Module:** [`modules/carbonado.nix`](../modules/carbonado.nix).
**Package pins:** [`nix/packages/carbonado.nix`](../nix/packages/carbonado.nix).
**Eval tests:** [`tests/carbonado-module.nix`](../tests/carbonado-module.nix).
**Crate:** `crates/surmount-carbonado` (L3-crate owns that tree; this module
does not edit it).

Default off. Git flake eval stays disabled until L2-REG enrolls the module
and a private host-local overlay sets `surmount.carbonado.enable = true`
after host keys exist on that machine.

---

## 1. Pins

| Crate | Version | Fork | Revision | Ref | Tag |
|---|---|---|---|---|---|
| carbonado | 0.7.2 | https://github.com/SurmountSystems/carbonado | `9f3746ca5f37451fbaff52aadff90863d143530b` | HB-1 | none |
| carbonado-node | 0.1.0 | https://github.com/SurmountSystems/carbonado-node | `698fcd7e3582bf008da57c86d678d964593ab519` | HB/update-2026 | none (not on crates.io) |

Rust 1.101.0 wrapRustcWith for every workspace, fork, and Nix closure.
L2-REG enrolls `pkgs.surmount-carbonado` from `nix/packages/carbonado.nix`.
T1 does not edit `flake.nix`.

Existing `CARBONADO20` archives still decode. New objects use the
`SURMOUNT-COBJ1` envelope. Live writes use zstd level 3. Backup copies use
zstd level 20. Compression is always explicit.

---

## 2. Machines and keys

**horizon** is this laptop. It is not a Carbonado host. It never holds
surmount-1 or surmount-2 private keys.

**surmount-1** (mail-vps) and **surmount-2** (dest) each generate their own
long-lived keys on that machine through `surmount-host-keys` (T2):

1. Ed25519 for online requests and receipts.
2. SLH-DSA-SHA2-128s for durable manifests and backup roots.
3. ML-KEM-768 and X25519 for receiving sealed content keys.

Host private keys stay on the machine that generated them. Never copy them
to horizon, never copy them between surmount-1 and surmount-2, never put
them in git or `/nix/store`.

Only public keys are exchanged in Nix (`surmount.carbonado.peerPublicKeys`
and `recoveryPublicKey`). The module refuses a `/nix/store` `keyDir`,
refuses empty `recoveryPublicKey` when enabled, and refuses peer values
that look like private material.

The offline recovery private key is generated on Hunter's offline recovery
device and stays offline. It is used only for disaster recovery onto a
replacement machine, which then generates its own new host keys.

---

## 3. Per-object content keys

For every object, the writer generates a random 32-byte content key from
the OS CSPRNG (`getrandom`). The payload is encoded as encrypted Carbonado
with that key. The content key is then wrapped independently for
surmount-1, surmount-2, and the offline recovery public key (hybrid
ML-KEM-768 + X25519, HKDF-SHA-512, ChaCha20-Poly1305). Associated data
binds namespace, object kind, format version, writer host, epoch, and
recipient key ID.

Only wrapped per-object content keys travel with the ciphertext. That is
what lets surmount-2 serve data after failover without ever receiving the
other host's private key. Removing a recipient requires re-encrypting
affected objects under new content keys.

Production services use systemd `LoadCredential` (`host-mlkem` from
`/var/lib/surmount/secrets/carbonado/mlkem-768.priv`). Keys are never
passed on argv. CLI master-key flags are refused. The all-zero key is
refused for encrypted objects.

---

## 4. Nix options

```nix
surmount.carbonado = {
  enable = true;
  package = pkgs.surmount-carbonado;
  dataDir = "/var/lib/surmount-carbonado";
  socket = "/run/surmount-carbonado/api.sock";
  keyDir = "/var/lib/surmount/secrets/carbonado";
  peerPublicKeys = {
    surmount-1 = "..."; # public only
    surmount-2 = "..."; # public only
  };
  recoveryPublicKey = "..."; # public only
  replication = "both-hosts";
  scrubSchedule = "daily";
};
```

`replication` is the enum `both-hosts` only. `local-only` and `async` fail
evaluation. Normal-mode `put` does not return until both hosts have
fsynced (`put_ack = "both-hosts-fsync"`). Replication uses
`/run/surmount-interlink/carbonado.sock` (T2 tunnel).

The module is independent of `surmount.enable`: `surmount.carbonado.enable`
starts the units even when the rest of the mail stack is off.

---

## 5. Units, users, and paths

| Unit | User | Paths |
|---|---|---|
| `surmount-carbonadod.service` plus socket | `surmount-carbonado` | live dir `/var/lib/surmount-carbonado/live`, socket `/run/surmount-carbonado/api.sock` |
| `surmount-carbonado-backup.service` | `surmount-carbonado-backup` | `/var/lib/surmount-carbonado/backup` |
| `surmount-carbonado-scrub.timer` | live user | daily `carbonado::scrub` |

Socket group `surmount-carbonado-clients`, mode `0660`. Callers are
authenticated with `SO_PEERCRED` and mapped to namespaces.

Live data: `/var/lib/surmount-carbonado/live/<namespace>/objects/...`.
The live unit's `ReadWritePaths` is the live tree only. Live replication
deletions never delete backup copies.

Namespaces: `heartwood`, `gitbolt`, `mail`, `splora`, `vaultwarden`,
`backup`. The Splora Unix user can read the `splora` namespace and cannot
read `mail` or `vaultwarden`. Deduplication is within one namespace only.

Garbage collection is mark-and-sweep from PostgreSQL references, signed
manifests, and retained backup roots. Generated config sets
`gc.respect_pins`, `gc.respect_backup_retained`, and
`gc.live_never_deletes_backup`.

---

## 6. Operator commands

The package bins are `surmount-carbonadod` (daemon) and `surmount-carbonado`
(CLI): `put`, `get`, `verify`, `scrub`, `replicate`, `gc --dry-run`,
`rewrap`. Place host keys with T2 `surmount-host-keys ensure`. Do not
invent a second key tool. Do not run `just deploy` from this track.

Dest-eval (surmount-2, dest client 0):

```
nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --impure --expr '
  let
    flake = builtins.getFlake "git+file:///home/nixbuilder/surmount-server-dest-parallel";
    pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
    inherit (flake.inputs.nixpkgs) lib;
  in builtins.concatStringsSep "\n"
    ((import /home/nixbuilder/surmount-server-dest-parallel/t1/tests/carbonado-module.nix)
      { inherit pkgs lib; }).ok
'
```

Named dest-eval tokens: `carbonado_put_requires_peer_ack`,
`carbonado_namespace_acl`, `carbonado_no_key_export`,
`carbonado_gc_respects_pins`. Crate tokens
`carbonado_roundtrip_existing_v2`, `carbonado_two_recipients`,
`carbonado_tamper_rejected`, `carbonado_rs_repairs_corruption` belong to
L3-crate.

Zero Python at runtime. No handwritten C.
