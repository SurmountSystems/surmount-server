# Grok OSS session bus relay

The surmount-1 side of the elephant webhook. grok-oss on **horizon** (this
laptop) holds no webhook key and runs no bus daemon. It SSHes to
**surmount-1** (the mail host) as **nixbuilder** and writes one JSON event
per stdin line. The ingest binary validates the line and hands it to
`surmount-bus-relay` over a Unix socket. The relay queues the event on
disk, routes it, and POSTs the raw line to the elephant webhook with an
HMAC-SHA256 signature.

**Last updated:** 2026-12-15 (living operator doc for SER-19 Group E).
**Module:** [`modules/bus-relay.nix`](../modules/bus-relay.nix).
**Crate:** [`crates/surmount-bus-relay`](../crates/surmount-bus-relay)
(bins `surmount-bus-ingest` and `surmount-bus-relay`).
**Companions:** [SECRETS.md](SECRETS.md), [DATASTORES.md](DATASTORES.md),
[STACK.md](STACK.md), [TEST-AND-DEPLOY.md](TEST-AND-DEPLOY.md),
[COMPACTION-PIN.md](COMPACTION-PIN.md),
[deploy-host-local.md](deploy-host-local.md).

Default off. Enable from the private overlay after the signing key is on
disk as `root:root` mode `0400`. Routes hold webhook URLs. URLs are not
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

That Cursor webhook URL is not a secret. Do not invent a different URL
in docs or host-local unless the operator changes the route.

---

## 5. Signature

The relay POSTs the raw event line as `Content-Type: application/json`
with header `X-Grok-Oss-Signature`. The header value is:

```text
t=<unix>,v1=<hex HMAC-SHA256 of "<t>.<raw body>">
```

`t` is Unix seconds. `v1` is lowercase hex HMAC-SHA256 of the
concatenation of that decimal `t`, a literal `.`, and the raw body
bytes. The key is the key file contents with trailing whitespace
trimmed. Constants live in
`crates/surmount-bus-relay/src/signature.rs` (`SIGNATURE_HEADER`).

---

## 6. Signing key

| Fact | Value |
|------|-------|
| Default path | `/var/lib/surmount/secrets/surmount-bus-relay.webhook.sec` |
| Option | `surmount.busRelay.keyFile` (string, never a Nix path literal) |
| Owner:group | `root:root` |
| Mode | `0400` |
| How the unit reads it | systemd `LoadCredential=webhook-key:<keyFile>` only |

The webhook HMAC key never goes in git and never lands in `/nix/store`.
Eval refuses a store path and a non-strict host path (charset
`/[A-Za-z0-9._/-]+`, no `..` or `//`). `serve` requires
`CREDENTIALS_DIRECTORY` and reads credential name `webhook-key`. The
unit must not read the key from a world-readable path. The generated
relay JSON names the credential. It does not inline key bytes.

`check-key-file` fails closed when the file is missing, not a regular
file (symlinks are refused), not `root:root`, not mode `0400`, empty,
or larger than 4096 bytes. Activation
(`system.activationScripts.surmountBusRelayKey`) and `ExecStartPre`
(the `+` prefix so the gate runs as root) both run:

```text
surmount-bus-relay check-key-file --path /var/lib/surmount/secrets/surmount-bus-relay.webhook.sec
```

The same path is listed in `surmount.secrets.requiredHostPaths` when
the unit is enabled.

---

## 7. Rotate the key

New key on stdin. Run as root on **surmount-1**. The path is a host
file on the mail host. Horizon holds no webhook key. Do not run
rotate-key on this laptop.

The flake app (same binary as `bin/surmount-bus-relay`):

```bash
nix run .#surmount-bus-relay -- rotate-key --path /var/lib/surmount/secrets/surmount-bus-relay.webhook.sec
```

After the unit is enabled, the package is on PATH on surmount-1:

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

## 8. Enable from private host-local

`surmount.busRelay.enable` defaults to false. The socket and service
exist only when both `surmount.enable` and `surmount.busRelay.enable`
are true.

Place the key on surmount-1 first. Then set enable in the private
overlay on **horizon** at `~/.local/share/surmount/host-local/`
(directory, not a hostname). Deploy copies that directory to
`/root/surmount-server/host-local/` on **surmount-1**. Do not paste
host-local contents into this tree, this doc, or chat.

A public-tree example of the option (not a host-local dump):

```nix
surmount.busRelay.enable = true;
```

Do not enable until `check-key-file` would pass. A missing key, a
wrong owner, a wrong group, or a wrong mode fails the switch and
fails `ExecStartPre`.

---

## 9. Durable queue (not a Stalwart store)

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

## 10. Niceness and the unit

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

## 11. Fail-closed summary

1. Missing key file: activation and `ExecStartPre` fail.
2. Not a regular file, including a symlink: `check-key-file` fails.
3. Owner or group is not `root:root`: `check-key-file` fails.
4. Mode is not `0400`: `check-key-file` fails.
5. Empty or larger than 4096 bytes: `check-key-file` fails.
6. `keyFile` is a `/nix/store` path: eval assertion fails.
7. `serve` without `LoadCredential`: `CREDENTIALS_DIRECTORY` unset,
   the process exits.
8. Default `enable` is false until host-local turns it on after the
   key is on disk.
