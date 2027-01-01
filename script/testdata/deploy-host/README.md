# Deploy-host driver fixtures (synthetic only)

Fixtures for `nix run .#surmount-deploy-host` crate tests.

| Path | Role |
|------|------|
| `good-host-local/` | Minimal host-local with a **synthetic** usable-key line (type plus 40+ lowercase blob, not a live AAAA key) |
| `empty-keys-host-local/` | authorized_keys with comments only (must fail lockout check) |
| `short-placeholder-keys-host-local/` | Non-comment short `AAAA...` placeholder (must fail usable-key check) |

**Never** replace these with real host keys, IPs, PEMs, or production identity.
The synthetic pubkey is a dest-test usable-key placeholder, not a scanner-matching AAAA blob.
