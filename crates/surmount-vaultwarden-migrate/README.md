# surmount-vaultwarden-migrate

Operator helper for Vaultwarden: copy a consistent SQLite snapshot into
PostgreSQL with explicit boolean, timestamp, binary, and sequence handling,
and keep per-host RSA token keys from being copied between hosts.

SQLite is not an enabled production store. `DATABASE_URL` is a runtime secret
from the environment or `--database-url-file`. This crate never writes that
URL into a Nix store path. The tool does not use pgloader.

```
surmount-vaultwarden-migrate migrate --sqlite /var/lib/vaultwarden/db.sqlite3 --database-url-file /run/vaultwarden/database.url
surmount-vaultwarden-migrate verify --sqlite /var/lib/vaultwarden/db.sqlite3 --database-url-file /run/vaultwarden/database.url
surmount-vaultwarden-migrate init-host-token-key --data-dir /var/lib/vaultwarden --host-id surmount-1
surmount-vaultwarden-migrate publish-token-public-key --from /var/lib/vaultwarden --keyring /var/lib/vaultwarden/token-keyring
```

`copy-rsa-key` and `reuse-rsa-key` exist only to fail closed.

Workspace membership is T13 work: add this crate to the repo workspace
members list and remove the crate-local `[workspace]` table.
