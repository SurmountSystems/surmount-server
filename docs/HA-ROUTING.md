# HA routing (operator)

How public traffic, DNS, and fenced promote work across surmount-1 and
surmount-2. Slot adapters listen on loopback only. The ingress crate owns
the public sockets. Private keys stay on the host that generated them.

**Last updated:** 2026-12-26 (Track 2a-4: `surmount-ingress-router`,
`modules/ha-ingress.nix`, `modules/ha-link.nix`. Default quorum mode is
manual-fenced. Drain is 60 seconds. DNS failover TTL is 60 seconds.
Primary failback needs 120 seconds healthy. Overlay is `smha0` UDP 51871.)

## Roles

surmount-1 is the primary. Ingress prefers it when both hosts are healthy.
surmount-2 is the secondary. It may take public traffic only after a fenced
promote. A witness node is optional and unnamed by default.

## Public path

1. Clearnet 80 and 443, plus mail 25, 465, 587, 993, and 4190, bind on
   `surmount-ingress-router` when `surmount.ha.enable` is true.
2. SNI or Host (HTTP) and the bound port (mail TCP) select the catalog
   service. The in-memory route table names the active node and slot.
3. The crate forwards to `127.31.<index>.1` (blue) or `127.32.<index>.1`
   (green) on the mapped port. virtualPort >= 1024 is used as-is;
   otherwise the mapped port is 10000 + virtualPort.
4. Mail TCP carries PROXY v2 so the slot still sees the client address.
5. Onion Alt-Svc advertises only port 80, never 443. Restricted catalog
   names (`management-admin`, `replication`, `probes`) stay out of the
   public onion directory.

## Slots

Blue is the default active color. Green is the standby color on the same
host. Only the active color may receive ingress. The other color stays up
for readiness checks and does not take public writes. Slot systemd units
live in `modules/ha-service-backends.nix`. nftables on the host drops
non-root, non-ingress connections to `127.31.0.0/16` and `127.32.0.0/16`.

## Overlay and mTLS

The HA link is WireGuard `smha0` on UDP 51871. Overlay addresses are
host-local: `10.77.0.1/32`, `10.77.0.2/32`, `10.77.0.3/32`. Each peer
`allowedIPs` is that peer `/32`. The firewall accepts UDP 51871 only from
`surmount.ha.link.allowedPeerAddresses`.

Each host generates its own keys:

```
surmount-ingress-router keys init --node surmount-1 --secrets-dir /var/lib/surmount/secrets/ha
```

That command prints the public bundle only. Do not copy private keys.
Do not put key files in git or `/nix/store`. Inter-node TLS is 1.3 with
ALPN `surmount-ha/1` and mutual Ed25519.

## Quorum and promote

Default `surmount.ha.quorum.mode` is `manual-fenced`. A promote in that
mode requires a host-local fence-proof file that is not serialized on the
control socket:

```
surmount-ingress-router promote --fence-proof /var/lib/surmount/secrets/ha/fence-proof --target surmount-2
```

The proof is a signed statement that the old writer is powered off (or
equivalent). The crate rejects content that looks like a private key.
Witness mode stays in the types and is valid only when a named
`surmount-witness` peer exists.

Required order is preflight, state-sync, monotonic fence, atomic switch,
then a 60 second drain. Failback to surmount-1 waits until the primary
has been healthy for 120 seconds.

## DNS

Each host signs its own DNSSEC records. There is no shared TSIG. The
failover TTL is 60 seconds. The ingress crate journals NS, A/AAAA, MX,
and TLSA updates; it does not print private DNSSEC keys.

## Control socket

Path: `/run/surmount-ingress/control.sock`. Mode 0660, group
`surmount-ha-control`. Newline-delimited JSON, maximum 1 MiB. Mutating
commands need root (or an allowed UID). Monitoring may call `get_status`
only. Host private keys never appear on this socket.

## What this is not

This is not a live cutover runbook for production `surmount-1` /
`surmount-2` until L2-REG enrolls the crate and operator rehearsal is
done. Dest `cargo test` is not a deploy. Do not `just deploy` from this
track.
