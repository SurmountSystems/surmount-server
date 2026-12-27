# Arti hidden-service blue/green HA

Operator-facing map for isolated Arti onion/hidden services, blue and
green slots, and failover between the mail host and dest. This document
does not deploy anything. Agents do not switch live hosts. Live Stalwart
on the mail host stays **1.2.4**. The live mail store stays untouched.

This work is **proposed**. It is not live. Tests and dry-runs belong on
**surmount-2** (dest). **horizon** is this laptop. Horizon is never a
remote builder.

HS private keys stay on the machine that generated them. They are never
in git, never in `/nix/store`, and never copied between hosts.

Companion inventory: [DATASTORES.md](DATASTORES.md). Live onion module
today: [EDGE_AND_TLS.md](EDGE_AND_TLS.md). Secrets law:
[SECRETS.md](SECRETS.md). Compaction reload:
[COMPACTION-PIN.md](COMPACTION-PIN.md) section 7.

---

## 1. Machines

| Name | Role |
|------|------|
| **horizon** | Operator laptop. Source checkout and signing. Never a remote builder. Never holds surmount-1 or surmount-2 hidden-service private keys. |
| **surmount-1** | Mail host (`mail-vps`). Preferred writer for public traffic. |
| **surmount-2** | Dest. Standby writer. Builds and tests for this work run here. |
| **surmount-witness** | Proposed third NixOS node in a separate failure domain. Votes in the control quorum, holds a third synchronous copy of the HA database, and runs external uptime checks. It never serves public production traffic. No witness host is live until the operator names one. |

Two nodes cannot tell a dead peer from a network partition. Automatic
promotion therefore needs the witness. Until that machine exists, HA
quorum mode is `manual-fenced`. Detection and alerts still run. Stateful
promotion then needs the operator command
`surmount-ingress-router promote --fence-proof <file>`, where the file
is a signed statement from the operator key that the old writer is
powered off or otherwise unable to write. Do not enable unfenced
automatic promotion.

Routing priority (operator 2026-12-26): send service traffic to
**surmount-1** unless surmount-1 is down. Then **surmount-2** steps in.
Return to surmount-1 only after it is healthy and fully caught up.

Clearnet clients follow DNS to the active ingress. Onion clients reach
the per-node, per-service Arti daemon on that host. Both nodes keep
their onions published. The standby forwards to the active writer over
the encrypted inter-node link. Clients try surmount-1 first unless a
valid directory or a failed connection points at surmount-2.

---

## 2. Isolated Arti hidden services

Today one shared `surmount-arti-hidden-service` unit publishes onions.
The proposed shape is one Arti daemon per service, each with its own
Linux user, HOME, cache, and keystore. `/run` is not a durable identity
location.

Per-service paths (proposed, not live):

| Resource | Path |
|----------|------|
| State and keystore | `/var/lib/surmount/secrets/arti-services/<name>/state` (keystore under `state/keystore`) |
| Cache | `/var/lib/surmount/arti-services/<name>/cache` |
| HOME | `/var/lib/surmount/arti-services/<name>/home` |
| Public metadata | `/var/lib/surmount/onion-public/nodes/<name>/record.json` |
| Restricted metadata | `/var/lib/surmount/onion-private/nodes/<name>/record.json` |
| Combined public bundle | `/var/lib/surmount/onion-public/directory.json` |
| Restricted directory | `/var/lib/surmount/onion-private/directory.json` |

The public bundle is served at `/.well-known/surmount-onions.json` on
the directory onion and on public HTTPS. Restricted onion addresses stay
in the private directory. They are not in the public bundle.

Each host generates its own onion identities. Do not copy hidden-service
keys from surmount-1 to surmount-2. A same-host migration on surmount-1
moves existing identities into the new per-service keystores and checks
that the onion address did not change. systemd startup verifies an
existing identity. It does not generate one. First-time generation is an
explicit `init` command.

Restricted services use Arti restricted discovery. Each client generates
its own X25519 discovery key locally and exchanges only the public key.
An empty authorized-client set is an evaluation error.

---

## 3. Blue and green slots

Each HA service has two slot units on a host: blue and green. One slot
is active. The other is the candidate. Public ingress points at exactly
one slot at a time. Concurrent requests see either the complete old
route or the complete new route, not a mix.

Blue and green listen on distinct loopback addresses (or, for Splora,
distinct Unix sockets under `/run/surmount-slots/`). Both hosts build
from the **same signed commit**. surmount-1 artifacts are x86-64-v3.
surmount-2 artifacts are x86-64-v4. Never activate a v4 artifact on
surmount-1.

Local switch, operator-readable:

1. Verify the signed commit, CPU architecture, and readiness of the
   inactive slot. Do not send it public writes yet.
2. For stateless services, switch the local route and drain the old slot
   for 60 seconds.
3. For single-writer services, stop new writes, prove the replica has
   every acknowledged transaction, install a new fence, raise the epoch,
   then switch.
4. If the candidate is unhealthy, keep the active slot. Do not promote
   a failed candidate.

Update the standby host first, then the active host. If surmount-2 is
already the writer during an outage, do not force traffic back to
surmount-1 merely to deploy.

A dry run changes no slots, no keys, and no DNS.

---

## 4. Epoch, fence, and route table

An **epoch** is a monotonic counter. Every write and every published
directory carries the current epoch. A stale epoch cannot write and
cannot deliver outbound side effects.

A **fence** names the current writer, slot, epoch, and lease. Installing
a new fence is how promotion makes the old writer unable to write. A
restarted old writer always boots fenced. It must learn the current
epoch before it may write again. The database rejects writes from a
fenced node.

The **route table** is the operator-visible map of which node and which
slot is active for each service. Ingress swaps the whole table at once.
DNS, onion publication, and the in-memory table are not one distributed
transaction. A durable switch journal records the intended epoch and
retries onion and DNS publication until they match. Partial convergence
that lasts more than 60 seconds is an alert.

Failover order: preflight, prove the target has all acknowledged data,
raise the epoch and install the fence, switch ingress plus DNS plus the
onion directory, drain for 60 seconds, then (on failback) reverse-sync
to surmount-1 and switch back only after it is healthy and fully caught
up. Isolation without quorum never promotes.

---

## 5. Frozen types

Shared contracts live in `crates/surmount-ha-contracts`. These ten
types are frozen by name. Do not invent extra types in operator docs.

| Type | Operator meaning |
|------|------------------|
| **NodeId** | Which machine: `surmount-1`, `surmount-2`, or `surmount-witness`. |
| **SlotColor** | Which slot on that machine: `blue` or `green`. |
| **Epoch** | Monotonic generation of the writer lease. Higher wins. Lower is stale. |
| **FenceToken** | The current writer lease: epoch, writer NodeId, SlotColor, and lease id. |
| **HaPhase** | Where failover is: `StablePrimary` (surmount-1 active), `Preflight`, `VerifyingSync`, `Fencing`, `Switching`, `Draining`, `StableSecondary` (surmount-2 active), `ReverseSync`, `Failback`, `Fenced` (this node may not write), `Blocked` (a safety check failed; no promotion). |
| **RouteTable** | Active node, epoch, generation, and per-service routes (node, slot, epoch, signed commit). |
| **SignedEnvelope** | Ed25519-signed JSON payload with node, sequence, epoch, and expiry. Used for directories and votes. |
| **OnionDirectoryBundle** | Signed per-node onion records plus a signed routing envelope for the active writer. |
| **ProbeSample** | One uptime observation: observer, node, service, path (direct, onion, external-clearnet, external-onion), ok or not, optional epoch and slot. |
| **TrustStore** | Pinned **public** directory-signing keys used to verify a SignedEnvelope and an OnionDirectoryBundle. It does not hold private keys. |

Verification rejects unknown keys, a key not pinned to the claimed node,
expired envelopes, and lower epochs. A node may sign only its own node
directory. The routing envelope must be signed by the writer for that
epoch, or carried with a quorum certificate when the previous writer is
dead. In `manual-fenced` mode that certificate is the new writer's vote
plus a vote signed by the pinned operator public key.

---

## 6. Keys, files, and filesystem rules

TLS, DKIM, onion, directory-signing, WireGuard, and inter-node private
keys are generated on the machine that uses them. Only public keys and
public certificates are exchanged. Never copy private keys between
horizon, surmount-1, surmount-2, or a witness.

Certificate hostnames (the names on each host's certificate, not a
storage area network) cover the shared service names and that host's
own names. Each host issues and renews independently. Edge TLS and
Stalwart TLS use separate private keys on the same host. Proposed
paths: `/var/lib/surmount/secrets/ha/tls/<host>/edge-key.pem` and
`mail-key.pem` beside it.

DKIM selectors are distinct per host. Each Stalwart instance signs only
with keys generated on that host. Do not copy old DKIM private keys.

If authoritative DNS moves off the current registrar-hosted arrangement,
each DNS server generates its own DNSSEC signing key locally. Publish
the matching parent DNSSEC record (Delegation Signer, the DNSSEC parent
record, not DiskStation) before nameserver changes. No DNSSEC private
key is shared.

Filesystem rules for this land:

1. Private directories are mode 0700. Private files are mode 0600,
   owned by the service user. Public metadata directories are 0755.
   Public files are 0644.
2. Writes create a temporary file in the destination directory, fsync
   the file, rename, and fsync the directory. Followed symlinks are
   refused.
3. Concurrent writers take an exclusive **file lock** on a separate
   lock file. Do not treat a rename alone as enough.
4. No private key in git, `/nix/store`, logs, command-line arguments,
   or environment variables. No command exports a private key to
   another host.

---

## 7. HA database (proposed)

PostgreSQL is the proposed HA database: one instance on each of
surmount-1, surmount-2, and the witness. Patroni is Python and is not
used. A Rust controller manages promotion.

A write is acknowledged only after at least one other node has durably
applied it. If the writer loses both synchronous standbys, it stops
acknowledging writes. It does not silently switch to asynchronous
commit.

Least-privilege databases and roles named by the spec: `stalwart`,
`heartwood`, `git_bolt`, `surmount_control`, `management_ui`,
`bus_relay`, `splora_meta`, `vaultwarden`, `uptime`. Local services use
peer authentication over Unix sockets. Remote replication uses each
host's own client certificate. Do not create shared database passwords.

This does not migrate the live Stalwart 1.2.4 RocksDB directory on
surmount-1. Historical cold backups under
`/mnt/hdd/backups/stalwart-mail` (including dated snapshots) stay on
disk. The live-store backup path stays
`/mnt/hdd/backups/stalwart-mail/live-store`. Do not retarget those
trees. Inventory: [DATASTORES.md](DATASTORES.md) section 7.4.
PITR map: [BACKUPS-HA.md](BACKUPS-HA.md).

---

## 8. What this document is not

- It is not permission to run `just deploy` or to switch the live mail
  host.
- It is not a live Stalwart upgrade. Live 1.2.4 stays.
- It is not a leftover click list. DNS, Namecheap, and mailbox passwords
  stay in [DNS.md](DNS.md) and the private operator facts file.
- It does not invent frozen types beyond the ten named above.
- Horizon still does not run cargo, rustc, or heavy Nix builds.
