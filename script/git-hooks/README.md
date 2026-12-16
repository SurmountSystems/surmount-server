# Project git hooks

| Path | Role |
|------|------|
| `pre-commit` | Tiny exec shim. Git needs a shebang file. Probes PATH with bare `surmount-private-data --git-hook`. Current binary: execs `--git-hook` plus the hook basename. Older PATH binary that prints `unknown argument: --git-hook`: warns that the older scanner is running without the new pattern classes, names `docs/hygiene.md` and `just setup-git-hook` from the repo, then execs `--staged`. Stamp matching still lives in the crate GitHook path and refuses a stamp mismatch before scanning. Missing PATH binary names `docs/hygiene.md` and exits 1; the hook does not skip the scan. |
| `pre-push` | Symlink to `pre-commit`. Two names because the shim picks its mode from its own basename. Current binary: `--git-hook pre-push` (basename). That mode reads stdin lines `<local ref> SP <local sha> SP <remote ref> SP <remote sha> LF`. A new branch has a 40-zero remote sha and those commits are scanned. A delete has a 40-zero local sha and is not scanned as a blob. Older PATH binary that prints `unknown argument: --git-hook`: refuse (names `docs/hygiene.md` and `just setup-git-hook`; does not run `--unpushed` or `--staged`). |

## How it runs

Contributor setup is `just setup-git-hook` from the repo root. That
recipe wires repo-local Git 2.54 config-based hooks. See
[git-hook](https://git-scm.com/docs/git-hook/2.54.0) (accessed: 2026-12-15).
It never sets `core.hooksPath` and never runs `git config --global`. Do
not set `core.hooksPath` to enable these shims. Leave `hook.<name>.enabled`
at the Git default. Do not document disabling it.

1. `hook.surmount-private-data-pre-commit.command` is
   `<repo>/script/git-hooks/pre-commit` with `.event=pre-commit`.
2. `hook.surmount-private-data-pre-push.command` is
   `<repo>/script/git-hooks/pre-push` with `.event=pre-push`.

Two names because the shim picks its mode from its own basename
(`pre-commit` versus `pre-push`).

A global `core.hooksPath` setup keeps working. Configured hooks and
`core.hooksPath` hooks both run.

On horizon, `~/.git-hooks` has `pre-commit` and `post-commit` only.
There is no `pre-push` there. With `core.hooksPath=~/.git-hooks`, the
repo's strict pre-push never runs until `just setup-git-hook`
wires `hook.surmount-private-data-pre-push` (command
`<repo>/script/git-hooks/pre-push`). Do not add a `pre-push` under
`~/.git-hooks`. `post-commit` is unrelated and stays untouched.

If a global `pre-commit` already chains `$repo/script/git-hooks/pre-commit`,
setup prints that file and the matching line (double scan). Hunter may
edit his own `~/.git-hooks`. Agents never edit `~/.git-hooks`.

When a global `pre-commit` chains after GPG checks:

```text
~/.git-hooks/pre-commit  ->  $repo/script/git-hooks/pre-commit
  -> probe PATH: surmount-private-data --git-hook (no hook name)
     Current binary: --git-hook requires pre-commit or pre-push, then
     exec --git-hook pre-commit. Stamp is derived at build time from crate
     sources (build.rs). GitHook / --require-current-stamp recomputes that
     hash. A mismatch is stale-scanner-binary.
     Older PATH binary: unknown argument: --git-hook. Warn (older scanner
     running without the new pattern classes; docs/hygiene.md; just
     setup-git-hook from the repo) then
     exec --staged.
     A missing PATH binary names docs/hygiene.md.
     The hook does not search crates/target, does not start a build, and
     does not retry a missing ELF interpreter. There is no handwritten
     source-stamp.txt. Install: just setup-git-hook from the repo.
There is no ~/.git-hooks/pre-push. Pre-push on horizon is
hook.surmount-private-data-pre-push -> $repo/script/git-hooks/pre-push
  -> same probe. Current binary: --git-hook pre-push, stdin refs (not --unpushed).
     Older PATH binary: refuse (docs/hygiene.md; just setup-git-hook).
```

## Manual runs

These commands are not the commit hook. `git commit` does not run them.

```bash
surmount-private-data --staged
surmount-private-data --tree
surmount-private-data --unpushed
surmount-private-data --source-stamp
surmount-private-data --require-current-stamp
surmount-private-data --git-hook pre-commit
surmount-private-data --git-hook pre-push
```

## Rules

- **Patterns only.** Never put real IPs, keys, tokens, or screenshot contents
  into hooks, fixtures, docs, residual, or reports.
- On hit the scanner prints **class + file path** only (not the secret line).
- Fix: remove material from the index; keep PEMs, age identities, SSH material,
  and real public host addresses on the **host** only.
- Synthetic detector fixtures live under `script/testdata/private-data/` and are
  excluded from `--tree` / `--staged`.

Detail: [docs/hygiene.md](../../docs/hygiene.md) (pre-commit private-data scan).
