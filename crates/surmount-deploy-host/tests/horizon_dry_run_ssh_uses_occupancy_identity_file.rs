//! Horizon rsync/ssh branch of `nix/deploy-dry-run-horizon.nix` must
//! pass occupancy IdentityFile, BatchMode, and IdentitiesOnly on the
//! argv that talks to `root@surmount-1`.
//!
//! Unique remaining this dest-contract would have caught (quoted horizon
//! `just deploy-dry-run` instantiate then rsync EXIT=255
//! START=`2026-12-08T08:05:14Z` END=`2026-12-08T08:05:20Z`): rsync/ssh
//! publickey because the writeTextFile driver did not pass occupancy
//! IdentityFile `/home/hunter/.ssh/id_ed25519`, `BatchMode=yes`, and
//! `IdentitiesOnly=yes`. Substring `ssh` alone is not enough.
//!
//! Occupancy SSH that works: `ssh -i /home/hunter/.ssh/id_ed25519
//! -o BatchMode=yes -o IdentitiesOnly=yes root@surmount-1`. Product
//! rsync `-e` and `exec ssh` must carry those occupancy flags. A scratch
//! PATH ssh wrap is not product.
//!
//! Do not set `require-sigs` false. Do not wrap `pkgs.openssh`. Do not
//! nest extra-disk `--store`. Do not use flake ref
//! `path:/mnt/hdd/projects/server`.

const UNIQUE_REMAINING: &str = concat!(
    "rsync/ssh publickey: writeTextFile rsync/ssh argv to root@surmount-1 ",
    "must pass IdentityFile id_ed25519, BatchMode=yes, IdentitiesOnly=yes; ",
    "substring ssh is not enough"
);

const TEXT_OPEN: &str = "text = ''";
const RSYNC: &str = "rsync -a --delete";
const EXEC_SSH: &str = "exec ssh";
const TARGET_LET: &str = "target = \"root@surmount-1\"";
const IDENTITY_FILE: &str = "IdentityFile";
const ID_ED25519: &str = "id_ed25519";
const BATCH_MODE: &str = "BatchMode=yes";
const IDENTITIES_ONLY: &str = "IdentitiesOnly=yes";

fn driver_text() -> &'static str {
    include_str!("../../../nix/deploy-dry-run-horizon.nix")
}

/// Body of the writeTextFile indented string (`text = '' ... '';`).
fn write_text_indented_body(src: &str) -> &str {
    let open = src.find(TEXT_OPEN).unwrap_or_else(|| {
        panic!("writeTextFile `{TEXT_OPEN}` missing; unique remaining {UNIQUE_REMAINING}")
    });
    let after_open = &src[open + TEXT_OPEN.len()..];
    let close = after_open.find("\n    '';").unwrap_or_else(|| {
        panic!("writeTextFile indented-string closer missing; unique remaining {UNIQUE_REMAINING}")
    });
    &after_open[..close]
}

fn rsync_ssh_branch(body: &str) -> &str {
    let start = body.find(RSYNC).unwrap_or_else(|| {
        panic!("rsync/ssh branch `{RSYNC}` missing; unique remaining {UNIQUE_REMAINING}")
    });
    &body[start..]
}

/// rsync transport argv, from `rsync -a --delete` through dest
/// `"${target}:$checkout/"`.
fn rsync_invocation(branch: &str) -> &str {
    let dest = "\"${target}:$checkout/\"";
    let end = branch.find(dest).unwrap_or_else(|| {
        panic!("rsync dest `{dest}` missing; unique remaining {UNIQUE_REMAINING}")
    });
    &branch[..end + dest.len()]
}

/// `exec ssh` argv that talks to `"${target}"`.
fn ssh_invocation(branch: &str) -> &str {
    let start = branch
        .find(EXEC_SSH)
        .unwrap_or_else(|| panic!("`{EXEC_SSH}` missing; unique remaining {UNIQUE_REMAINING}"));
    &branch[start..]
}

fn occupancy_identity_flags_present(argv: &str) -> bool {
    argv.contains(IDENTITY_FILE)
        && argv.contains(ID_ED25519)
        && argv.contains(BATCH_MODE)
        && argv.contains(IDENTITIES_ONLY)
}

fn assert_occupancy_identity_flags(argv: &str, which: &str) {
    assert!(
        argv.contains("ssh"),
        "{which} must still invoke ssh to {TARGET_LET}; unique remaining {UNIQUE_REMAINING}: {argv}"
    );
    assert!(
        occupancy_identity_flags_present(argv),
        "{which} argv to root@surmount-1 must contain {IDENTITY_FILE} {ID_ED25519}, {BATCH_MODE}, and {IDENTITIES_ONLY} (substring ssh is not enough); unique remaining {UNIQUE_REMAINING}: {argv}"
    );
}

#[test]
fn horizon_dry_run_ssh_uses_occupancy_identity_file() {
    let src = driver_text();
    assert!(
        src.contains(TARGET_LET),
        "horizon driver must still target root@surmount-1; unique remaining {UNIQUE_REMAINING}"
    );
    let body = write_text_indented_body(src);
    let branch = rsync_ssh_branch(body);
    assert!(
        branch.contains("run .#surmount-deploy-host"),
        "rsync/ssh branch must still extra-disk --store run .#surmount-deploy-host; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        branch.contains("--dry-run"),
        "rsync/ssh branch must still pass --dry-run; unique remaining {UNIQUE_REMAINING}"
    );

    let rsync_argv = rsync_invocation(branch);
    let ssh_argv = ssh_invocation(branch);
    assert!(
        rsync_argv.contains("${target}"),
        "rsync dest must still talk to ${{target}} root@surmount-1; unique remaining {UNIQUE_REMAINING}: {rsync_argv}"
    );
    assert!(
        ssh_argv.contains("\"${target}\""),
        "exec ssh must still talk to ${{target}} root@surmount-1; unique remaining {UNIQUE_REMAINING}: {ssh_argv}"
    );

    assert_occupancy_identity_flags(rsync_argv, "rsync -e ssh");
    assert_occupancy_identity_flags(ssh_argv, "exec ssh");

    assert!(
        !src.contains("require-sigs"),
        "do not set require-sigs false: unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !src.contains("pkgs.openssh"),
        "do not wrap pkgs.openssh: unique remaining {UNIQUE_REMAINING}"
    );
}
