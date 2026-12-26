# Grok OSS session bus relay

The elephant webhook relay. grok-oss on **horizon** (this laptop) holds
no webhook key and runs no bus daemon. It SSHes to the ingest host as
**nixbuilder** and writes one JSON event per stdin line. The ingest
binary validates the line and hands it to `surmount-bus-relay` over a
Unix socket. The relay queues the event on disk, routes it, and POSTs
the raw line to the elephant webhook with an HMAC-SHA256 signature.

On **surmount-1** (the mail host) that SSH target is `surmount-1`. On
**surmount-2**, ingest uses the same binary after the private overlay
enables the relay.

**Last updated:** 2026-12-25 (dynamic routes: SSH add/list/remove by
session_title or session_id on surmount-2; no rebuild for ordinary
add/remove).
Prior 2026-12-22 (`init-key` mints 32 CSPRNG bytes as 64
lowercase hex through `install_key`; `rotate-key` stays stdin-only; no
systemd oneshot writes a key on enable; HMAC-SHA256 RFC 2104 / RFC 4231
over `"<unix>.<raw_body>"`; outbound HTTPS is reqwest -> tokio-rustls
-> rustls -> aws-lc-rs; entropy is Linux kernel ChaCha20 CSPRNG via
`getrandom(2)` seeded by `tpm-rng-0` on surmount-2).
Prior 2026-12-20 (surmount-2 host-local overlay sets
`busRelay.enable = true`; git flake eval stays false; Grok OSS
`sessionTitle`-only slot; dry-run key preflight fail-closed).
Prior 2026-12-15 (living operator doc for SER-19 Group E).
**Module:** [`modules/bus-relay.nix`](../modules/bus-relay.nix).
**Crate:** [`crates/surmount-bus-relay`](../crates/surmount-bus-relay)
(bins `surmount-bus-ingest` and `surmount-bus-relay`).
**Companions:** [SECRETS.md](SECRETS.md), [DATASTORES.md](DATASTORES.md),
[STACK.md](STACK.md), [TEST-AND-DEPLOY.md](TEST-AND-DEPLOY.md),
[COMPACTION-PIN.md](COMPACTION-PIN.md),
[deploy-host-local.md](deploy-host-local.md).

Default off. Git flake eval of `nixosConfigurations.surmount-2` has
`surmount.busRelay.enable == false`. The option exists after Wire-2
imports the module list. The private overlay on horizon sets
`busRelay.enable = true` for surmount-2.
Enable from that overlay after the signing key is on disk as
`root:root` mode `0400`. Routes hold webhook URLs. URLs are not
secrets.

---

## 1. Who may ingest

Only **nixbuilder** may ingest. grok-oss on horizon runs this command
with one JSON object per stdin line:

```bash
ssh surmount-1 surmount-bus-ingest
```

That is the existing nixbuilder SSH identity. The ingest user is
`surmount.busRelay.ingestUser`, which defaults to
`config.surmount.remoteBuilder.user` (`nixbuilder`). The socket unit
makes `/run/surmount-bus-relay/ingest.sock` `root:surmount-bus-ingest`
mode `0660`. nixbuilder is the only member of `surmount-bus-ingest`.
The relay system user is not in that group. Root is not an ingest user.

`surmount-bus-ingest` never reads the signing key. It prints exactly one
answer line per input line: `ok <dedupe_key>`, `dup <dedupe_key>`, or
`err <reason>`. Exit 0 when every line got `ok`, `dup`, or a schema
`err`. Exit 1 when a valid line could not be queued (`err
relay-unavailable` or `err queue-io`); resend that line.

---

## 2. Socket

| Fact | Value |
|------|-------|
| Path | `/run/surmount-bus-relay/ingest.sock` |
| Constant | `DEFAULT_INGEST_SOCKET` in `crates/surmount-bus-relay/src/lib.rs` |
| ListenStream | `modules/bus-relay.nix` `socketPath` |
| Owner:group | `root:surmount-bus-ingest` |
| Mode | `0660` |
| RuntimeDirectory | `surmount-bus-relay` under `/run` |
| RemoveOnStop | true |

The unit is `surmount-bus-relay.socket`, wanted by `sockets.target`. The
service is also wanted by `multi-user.target` so queued retries resume
at boot without waiting for the next ingest connection.

---

## 3. Event line

One compact JSON object per line. Unknown fields are refused. The line
itself is the webhook body, byte for byte, so the signature covers
exactly what grok-oss sent.

Required fields (`crates/surmount-bus-relay/src/event.rs`):

1. `v` is `1`.
2. `session_id` and `turn_id` are short ASCII tokens.
3. `session_title`, `state`, and `prev_state` are free text without
   control characters.
4. `event` is one of `plan_ready`, `idle`, `pending_approval`,
   `session_end`.
5. `ts` is UTC ISO 8601 with `Z` only.
6. `dedupe_key` is `session_id:turn_id:event`.
7. Optional `plan_path` and `pending_approval`.

A `ts` older than the seven-day window is `stale-ts`. A `ts` more than
300 seconds in the future is `future-ts`.

---

## 4. Routing

`RelayConfig::resolve` in `crates/surmount-bus-relay/src/config.rs`
checks in this order:

1. Exact `session_id` match. These win over every `session_title` route.
2. Exact `session_title` match.
3. Optional `surmount.busRelay.fallbackUrl` (Chief of Staff). Default
   is null.
4. If nothing matches, the relay logs `route=none result=dropped` and
   drops the event. It does not POST.

Each route sets exactly one of `sessionId` or `sessionTitle`. The URL
must be `https://` with no whitespace. Journal lines name a route
label (`session_id#N`, `session_title#N`, or `fallback`). They never
print the URL, the body, or the key.

Public default first route, quoted from `modules/bus-relay.nix`
`surmount.busRelay.routes`:

```nix
{
  sessionTitle = "Server";
  url = "https://api2.cursor.sh/automations/webhook/e9753a0d-5379-53f3-a042-7c8c74757959";
}
```

That Server route is `sessionTitle`-only. Do not set `sessionId` on
that route. That Cursor webhook URL is not a secret. Do not invent a
different URL in docs or host-local unless the operator changes the
route.

The Grok OSS slot is also `sessionTitle`-only. Do not invent a URL
for that slot. Do not set `sessionId` on that same route. When
Surmount supplies the webhook URL, the private overlay comment is
`{ sessionTitle = "Grok OSS"; url = "https://..."; }` only. That
placeholder is not a real URL.

---

## 4.1 Dynamic routes

After the one-time **surmount-2** deploy that ships this binary and the
admin socket unit, add, list, and remove are:

```bash
ssh surmount-2 surmount-bus-relay route add --session-title <title> --url <https-url>
ssh surmount-2 surmount-bus-relay route add --session-id <id> --url <https-url>
ssh surmount-2 surmount-bus-relay route list
ssh surmount-2 surmount-bus-relay route remove --session-title <title>
ssh surmount-2 surmount-bus-relay route remove --session-id <id>
```

Ordinary add and remove need no NixOS rebuild, no host-local edit, and
no service restart. Remove is by `session_title` or `session_id`.

Resolve order:

1. Dynamic session_id
2. Static Nix session_id
3. Dynamic session_title
4. Static Nix session_title
5. Nix fallback_url only

Who can register: uid 0, the relay euid, or a member of
`surmount-bus-ingest` (primary gid or supplementary `gr_mem`).
`nixbuilder` is in that group, so the SSH command works.
Unauthenticated or wrong-peer callers are rejected. An allowed peer
that sends no request, an empty line, or a request before the peer
check completes does not change routes.

Allowlist: `surmount.busRelay.dynamicRouteUrlPrefixes` (`https://`
only). Default in Nix is
`[ "https://api2.cursor.sh/automations/webhook/" ]`. Adding a route
never changes the allowlist. Changing the allowlist is still a Nix
rebuild. Empty still means no dynamic URL is accepted if someone sets
it empty.

Optional `--secret-stdin` sets a per-route HMAC key from stdin, never
argv. Omit uses the shared LoadCredential key. Secret bytes never go
in `dynamic-routes.json`. `route list` reports `has_secret` as a
boolean. `--admin-socket` overrides the admin socket for tests.

A failed admin write keeps the last good in-memory table. Ingest keeps
serving.

Cap 256 dynamic routes. Admin socket
`/run/surmount-bus-relay/admin.sock`, `FileDescriptorName=admin`, same
RuntimeDirectory as ingest, DirectoryMode 0755. `LISTEN_FDS=1` with
only the ingest socket still serves ingest. No public TCP. No
management token.

---

## 5. Signature

The relay POSTs the raw event line as `Content-Type: application/json`
with header `X-Grok-Oss-Signature`. The MAC is HMAC-SHA256 per
[RFC 2104](https://www.rfc-editor.org/rfc/rfc2104) (accessed:
2026-12-22) with SHA-256 test vectors in
[RFC 4231](https://www.rfc-editor.org/rfc/rfc4231) (accessed:
2026-12-22). The signed message is `"<unix>.<raw_body>"` (decimal Unix
seconds, a literal `.`, then the raw body bytes). The header value is:

```text
t=<unix>,v1=<hex HMAC-SHA256 of "<unix>.<raw_body>">
```

`t` is Unix seconds. `v1` is lowercase hex. The key is the key file
contents with trailing whitespace trimmed. Constants live in
`crates/surmount-bus-relay/src/signature.rs` (`SIGNATURE_HEADER`).

Outbound HTTPS is reqwest -> tokio-rustls -> rustls -> aws-lc-rs.
Libraries: hmac, sha2, getrandom, reqwest, rustls, aws-lc-rs.

---

## 6. Signing key

| Fact | Value |
|------|-------|
| Default path | `/var/lib/surmount/secrets/surmount-bus-relay.webhook.sec` |
| Option | `surmount.busRelay.keyFile` (string, never a Nix path literal) |
| `/var/lib/surmount` | `0755` |
| `/var/lib/surmount/secrets` | `0700` |
| Owner:group | `root:root` |
| Mode | `0400` |
| File type | regular file; no symlinks |
| How the unit reads it | systemd `LoadCredential=webhook-key:<path>` only |

The webhook HMAC key never goes in git and never lands in `/nix/store`.
Eval refuses a store path and a non-strict host path (charset
`/[A-Za-z0-9._/-]+`, no `..` or `//`). `serve` requires
`CREDENTIALS_DIRECTORY` and reads credential name `webhook-key`. The
unit must not read the key from a world-readable path. The generated
relay JSON names the credential. It does not inline key bytes.

There is no systemd oneshot that writes a key on enable. Enabling the
unit does not mint a key. `check-key-file` stays fail-closed until the
file exists as a regular file (symlinks are refused), `root:root`,
mode `0400`. It also fails closed when the file is empty or larger
than 4096 bytes. Activation
(`system.activationScripts.surmountBusRelayKey`) and `ExecStartPre`
(the `+` prefix so the gate runs as root) both run:

```text
surmount-bus-relay check-key-file --path /var/lib/surmount/secrets/surmount-bus-relay.webhook.sec
```

The same path is listed in `surmount.secrets.requiredHostPaths` when
the unit is enabled.

`just deploy-dry-run surmount-2` runs `bus_relay_key_preflight` in
the same class as the bootloader and unit preflights. Agents do not
run that recipe. It is operator residual. If the rooted toplevel has
no `surmount-bus-relay.service`, that preflight prints a skip line
and exits 0. If the unit is present, the preflight fails closed when
the key file is missing, the owner is not root, or the mode is not
`0400` (the named tests include mode `0644`). The required live mode
is `0400` (`root:root`). Dry-run does not run activation or
`ExecStartPre`.

---

## 7. Mint the key (init-key)

The first key is minted on the host that holds the file. Run as root
(**surmount-2** when that overlay enables the relay; **surmount-1**
if that host runs the unit). Horizon holds no webhook key. Do not run
`init-key` on this laptop.

Explicit root command (`crates/surmount-bus-relay/src/keyfile.rs`
`init_key` then `install_key`):

```bash
surmount-bus-relay init-key --path /var/lib/surmount/secrets/surmount-bus-relay.webhook.sec
```

`--force` overwrites an existing file through the same `install_key`
path:

```bash
surmount-bus-relay init-key --path /var/lib/surmount/secrets/surmount-bus-relay.webhook.sec --force
```

`init-key` mints 32 CSPRNG bytes as 64 lowercase hex through
`install_key`. It creates `/var/lib/surmount` at `0755` and
`/var/lib/surmount/secrets` at `0700` when those parents are missing.
It refuses to write if `secrets` is more open than `0700`. Without
`--force` it refuses to overwrite.

Entropy is the Linux kernel ChaCha20 CSPRNG via `getrandom(2)`, seeded
by hardware TPM RNG `tpm-rng-0` on **surmount-2**.

There is no systemd oneshot that writes a key on enable. Enabling the
unit does not mint a key. `check-key-file` stays fail-closed until the
file exists as a regular file, `root:root`, mode `0400`.

The flake app form is:

```bash
nix run .#surmount-bus-relay -- init-key --path /var/lib/surmount/secrets/surmount-bus-relay.webhook.sec
```

There is no just recipe for `init-key`. The justfile stays thin.

---

## 8. Rotate the key

`rotate-key` stays stdin-only. New key on stdin. Run as root on the
host that holds the file (**surmount-1** today; **surmount-2** when
that overlay enables the relay). Horizon holds no webhook key. Do not
run rotate-key on this laptop.

The flake app (same binary as `bin/surmount-bus-relay`):

```bash
nix run .#surmount-bus-relay -- rotate-key --path /var/lib/surmount/secrets/surmount-bus-relay.webhook.sec
```

After the unit is enabled, the package is on PATH on that host:

```bash
surmount-bus-relay rotate-key --path /var/lib/surmount/secrets/surmount-bus-relay.webhook.sec
```

Stdin protocol (`crates/surmount-bus-relay/src/keyfile.rs`
`install_key`):

1. Trailing whitespace is trimmed.
2. The remaining bytes must be at least 32 and at most 4096.
3. Control bytes are refused.
4. The write is a temp file mode `0400`, fsync, rename, directory
   fsync, then `check-key-file`.
5. Restart `surmount-bus-relay.service` so `LoadCredential` picks up
   the new file.

There is no just recipe for rotate-key. The justfile stays thin.

---

## 9. Enable from private host-local

`surmount.busRelay.enable` defaults to false.
`services.surmount-bus-relay` is enabled when
`config.surmount.busRelay.enable` is true (`enabled = relay.enable`).
The relay can enable with `surmount.enable = false`.

Git flake eval of `nixosConfigurations.surmount-2` has
`busRelay.enable == false`. The option exists after Wire-2 imports
the module list. The private overlay on **horizon** sets
`busRelay.enable = true` for **surmount-2**. That overlay is not in
git. Git flake evaluations do not include it. Do not paste
host-local contents into this tree, this doc, or chat.

That overlay keeps
`users.users.nixbuilder.openssh.authorizedKeys.keyFiles = [ ./nixbuilder.pub ];`.

For **surmount-1**, mint the key on the mail host first with
`init-key`. Then set enable in the private overlay on **horizon** at
`~/.local/share/surmount/host-local/` (directory, not a hostname).
Deploy copies that directory to `/root/surmount-server/host-local/`
on **surmount-1**.

A public-tree example of the option (not a host-local dump):

```nix
surmount.busRelay.enable = true;
```

A missing key, a wrong owner, a wrong group, or a mode that is not
`0400` fails the switch and fails `ExecStartPre`. The same class of
failure closes `bus_relay_key_preflight` on `just deploy-dry-run
surmount-2` when the unit is present. Agents do not run that recipe.

---

## 10. Durable queue (not a Stalwart store)

systemd `StateDirectory=surmount-bus-relay` mode `0700` is
`/var/lib/surmount-bus-relay`. Layout from
`crates/surmount-bus-relay/src/store.rs`:

| Subdir | Holds |
|--------|-------|
| `queue/` | Pending delivery JSON, named `sha256(dedupe_key).json` |
| `seen/` | Dedupe markers with first-seen Unix ms; 7-day window |
| `dead/` | Records that exhausted the retry window |

This is not a Stalwart store. Do not point Stalwart at it. Do not
read it from management-ui. Admission is durable (temp file, fsync,
rename, directory fsync) before `ok` is printed. Seen markers older
than seven days (`DEDUPE_WINDOW_SECS = 7 * 86400`) are pruned hourly.
Retry uses exponential backoff (first delay 5 s, cap 1 h) for 24 h,
then the record moves to `dead/`.

---

## 11. Niceness and the unit

`Nice=` is unset on `surmount-bus-relay.service`. Do not set Nice on
this unit. Mail stays nice -20. The builder stays nice 19. This relay
is neither.

The service user is `surmount-bus-relay` (system user, nologin, home
`/var/empty`). Hardening includes `ProtectSystem=strict`,
`ProtectHome`, `PrivateTmp`, `MemoryDenyWriteExecute`, empty
capability bounding set, and `RestrictAddressFamilies` of `AF_UNIX`,
`AF_INET`, and `AF_INET6`. Journal identifier is
`surmount-bus-relay`. One line per delivery attempt.

---

## 12. Fail-closed summary

1. Missing key file: activation and `ExecStartPre` fail.
   `check-key-file` stays fail-closed until the file exists as a
   regular file, `root:root`, mode `0400`.
2. Not a regular file, including a symlink: `check-key-file` fails.
3. Owner or group is not `root:root`: `check-key-file` fails.
4. Mode is not `0400`: `check-key-file` fails.
5. Empty or larger than 4096 bytes: `check-key-file` fails.
6. `keyFile` is a `/nix/store` path: eval assertion fails.
7. `serve` without `LoadCredential`: `CREDENTIALS_DIRECTORY` unset,
   the process exits.
8. Default `enable` is false until host-local turns it on after the
   key is on disk. There is no systemd oneshot that writes a key on
   enable.
9. Git flake eval of `nixosConfigurations.surmount-2` keeps
   `busRelay.enable` false until the overlay turns it on. The
   option exists after Wire-2 imports the module list.
10. `bus_relay_key_preflight` on `just deploy-dry-run surmount-2`:
    missing file, owner not root, or mode not `0400` fails closed
    (named tests include mode `0644`). Absent unit skips with exit
    0. Agents do not run that recipe.
11. That dry-run preflight is the same class as the bootloader and
    unit preflights.
12. `init-key` without `--force` refuses to overwrite an existing
    file. `rotate-key` stays stdin-only.
