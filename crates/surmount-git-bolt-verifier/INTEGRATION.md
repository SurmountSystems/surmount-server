# surmount-git-bolt-verifier (T5)

Crate name: `surmount-git-bolt-verifier`

Do not enroll a crate named `surmount-git-bolt`. The systemd unit and
runtime user are `surmount-git-bolt`. The process bin is
`surmount-git-bolt-verifier`.

## Socket T4 calls

Path: `/run/surmount-git-bolt/verify.sock`

Mode: 0660. Callers: Unix users `surmount-heartwood`,
`surmount-git-bolt`, and root. The verifier checks `SO_PEERCRED`.

T4 sends one UTF-8 JSON object, then a newline, then reads one UTF-8
JSON object and a newline, then closes the connection.

Request:

```
{"version":1,"rid":"<radicle id>","quarantine_id":"<id>","ref_name":"<git ref>","old_oid":"<40 hex or zeros>","new_oid":"<40 hex>"}
```

Success receipt:

```
{"version":1,"ok":true,"receipt_id":"<id>","rid":"<rid>","ref_name":"<git ref>","old_oid":"<hex>","new_oid":"<hex>","canonical_digest":"<git-bolt digest>","epoch":<u64>,"host":"<hostname>","signature":"<hex>"}
```

Failure body:

```
{"version":1,"ok":false,"error":"<reason>"}
```

## Fail closed

Missing socket, connect fail, incomplete JSON line, parse error,
`version` is not 1, `ok` false, receipt `rid` / `ref_name` / `old_oid`
/ `new_oid` mismatch, signature check fail, or timeout is not
verified. There is no skip, SQLite, local-JSON, plaintext, or
async-commit fallback.

T4 calls this socket. T4 must not use `/run/surmount-git-bolt/read.sock`
for the ref gate. The read API is GET/HEAD only.

## git-bolt pin

`a0e48ca07e2f36365f30993f47318be90508fc1b`

Required path dependency `git-bolt` is
`/home/nixbuilder/forks/git-bolt` (horizon checkout
`/home/hunter/Projects/surmount/forks/git-bolt`). Dest cargo compiles
that path. Named tests call `chain::Verifier`,
`refs::verify_repository`, `tag::verify_tag_named`, and
`pins::verify_pins`. SO_PEERCRED admits root, Heartwood, and the
verifier uid only. There is no `SURMOUNT_GIT_BOLT_SKIP_PEERCRED`.

Minimum git in the product closure is 2.54 (`git_closure_at_least_2_54`).

Horizon checkout: `/home/hunter/Projects/surmount/forks/git-bolt`.
Dest checkout: `/home/nixbuilder/forks/git-bolt`.
