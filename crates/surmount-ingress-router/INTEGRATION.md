# surmount-ingress-router leftover (L2-REG)

This crate is isolated. Enrollment is L2-REG. Do not add it to
`modules/default.nix` or `nix/surmount-2-nixos-modules.nix` here.

Leftover status is 4/7:

4. When `crates/surmount-ha-contracts` exists, this crate already takes a
   path dependency (`../surmount-ha-contracts`). Dest copy of that crate
   must sit next to this crate. That dest copy is not a 1A type rewrite.
   Local fixtures in `src/types.rs` stay outside this slice.
7. Prefer `surmount-ha-contracts` `Router` / `RouteTable` types in
   `src/router.rs` so the binary no longer maps fixture types onto a
   second `NodeId` in that module. Router stays in this crate. Outside
   this slice.

Default quorum is `manual-fenced`. Dest copy stays on dest. Host private
keys never move.

## Spec section 10 names (track 2A)

The nine names from spec section 10 are:

1. `ingress_prefers_surmount_1_when_healthy`
2. `ingress_fails_over_to_surmount_2_only_when_primary_down`
3. `ingress_partition_without_quorum_never_promotes`
4. `ingress_rejects_stale_epoch_writes`
5. `ingress_blue_green_switch_is_atomic`
6. `ingress_drain_closes_http2_websocket_smtp_imap`
7. `ingress_failback_waits_for_reverse_sync`
8. `ingress_peer_link_requires_pinned_mutual_tls`
9. `ingress_switch_journal_recovers_partial_dns_failure`

This slice lands 8 and 9. The other seven names stay with their slices.

## Dest copy

Dest copy: `/home/nixbuilder/surmount-server-dest-parallel/2a`. Dest cargo
of this crate is not a deploy. Copy `crates/surmount-ha-contracts` beside
this crate on dest. Do not rewrite 1A types.

## Remaining L2-REG leftovers

1. Overlay enrollment: `nix/packages/surmount-ingress-router.nix` into
   `nix/overlay.nix`. Isolated `Cargo.toml` versions stay until then.
2. Workspace: add this crate to `[workspace.members]` after overlay
   enrollment. Isolated `Cargo.toml` is not a second workspace.
3. Import `modules/ha-ingress.nix` and `modules/ha-link.nix` from
   `modules/default.nix` and `nix/surmount-2-nixos-modules.nix`. Do not
   redeclare `surmount.ha.enable`, `surmount.ha.activeSlot`, or
   `surmount.ha.services`.
4. When `crates/surmount-ha-contracts` exists, replace the local fixtures
   in `src/types.rs` with a path dependency. Do not invent a second
   contracts crate. Path dep is present in this crate `Cargo.toml`.
5. Host-local must set `surmount.ha.node`, overlay addresses
   (`10.77.0.1/32`, `10.77.0.2/32`, `10.77.0.3/32`), WireGuard peer
   endpoints, and `surmount.ha.link.allowedPeerAddresses`. Those values
   are not in git.
6. When `surmount.ha.enable` is true, the mail track must not bind public
   25, 465, 587, 993, or 4190; those sockets belong to
   `surmount-ingress-router`. Slot adapters listen on `127.31.<index>.1`
   (blue) and `127.32.<index>.1` (green) only.
7. Prefer `surmount-ha-contracts` `Router` / `RouteTable` types in
   `src/router.rs` so the binary no longer maps fixture types onto a
   second `NodeId` in that module.
8. Register flake `packages` / `apps` / dest checks for this crate after
   overlay enrollment. Dest `cargo test` of this crate is not a deploy.
9. `src/status.rs` is owned by another track. Do not merge a second
   status writer here.
10. Do not add this crate to live hosts until L2-REG and operator fence
    rehearsal are done. Live `surmount-1` and `surmount-2` stay untouched.
    `crates/surmount-ha-ingress` is not created.
