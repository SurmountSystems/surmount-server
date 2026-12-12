//! Every transport in the horizon-driven pipeline
//! (`nix/deploy-dry-run-horizon.nix`) must pass occupancy IdentityFile,
//! BatchMode, and IdentitiesOnly on the argv that talks to
//! `root@surmount-1`: the ssh base array, rsync `-e`, `NIX_SSHOPTS` for
//! nix, and deploy-rs `--ssh-opts`. No agent forwarding.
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
//! nest vendor `--store`. Do not use flake ref
//! `path:/mnt/hdd/projects/server`.

const UNIQUE_REMAINING: &str = concat!(
    "rsync/ssh publickey: writeTextFile rsync/ssh argv to root@surmount-1 ",
    "must pass IdentityFile id_ed25519, BatchMode=yes, IdentitiesOnly=yes; ",
    "substring ssh is not enough"
);

const RSYNC: &str = "rsync -a --delete";
const TARGET: &str = "target=root@surmount-1";
const IDENTITY_FILE: &str = "IdentityFile";
const ID_ED25519: &str = "id_ed25519";
const BATCH_MODE: &str = "BatchMode=yes";
const IDENTITIES_ONLY: &str = "IdentitiesOnly=yes";

fn driver_text() -> &'static str {
    include_str!("../../../nix/deploy-dry-run-horizon.nix")
}

/// First non-comment line that contains `needle`.
fn line_with<'a>(src: &'a str, needle: &str) -> &'a str {
    src.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .find(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("`{needle}` missing; unique remaining {UNIQUE_REMAINING}"))
}

fn occupancy_identity_flags_present(argv: &str) -> bool {
    argv.contains(IDENTITY_FILE) && argv.contains(BATCH_MODE) && argv.contains(IDENTITIES_ONLY)
}

fn assert_occupancy_identity_flags(argv: &str, which: &str) {
    assert!(
        occupancy_identity_flags_present(argv),
        "{which} argv to root@surmount-1 must contain {IDENTITY_FILE}, {BATCH_MODE}, and {IDENTITIES_ONLY} (substring ssh is not enough); unique remaining {UNIQUE_REMAINING}: {argv}"
    );
}

#[test]
fn horizon_dry_run_ssh_uses_occupancy_identity_file() {
    let src = driver_text();
    assert!(
        src.contains(TARGET),
        "horizon driver must still target root@surmount-1; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        src.contains(ID_ED25519) && src.contains("SURMOUNT_SSH_KEY"),
        "horizon driver must default the ssh key to ~/.ssh/{ID_ED25519} and honor SURMOUNT_SSH_KEY; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        src.contains("--dry-run") && src.contains("--dry-activate"),
        "horizon driver must keep --dry-run mapped to --dry-activate; unique remaining {UNIQUE_REMAINING}"
    );

    assert_occupancy_identity_flags(line_with(src, "ssh_base=("), "ssh base array");
    assert_occupancy_identity_flags(line_with(src, RSYNC), "rsync -e ssh");
    assert_occupancy_identity_flags(line_with(src, "export NIX_SSHOPTS="), "NIX_SSHOPTS");
    assert_occupancy_identity_flags(
        line_with(src, "\"$deploy_bin/bin/deploy\""),
        "deploy-rs --ssh-opts",
    );

    assert!(
        !src.contains("ssh -A")
            && !src.contains("ForwardAgent=yes")
            && !src.contains("SSH_AUTH_SOCK"),
        "no ssh agent forwarding or agent socket in the horizon driver; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !src.contains("require-sigs"),
        "do not set require-sigs false: unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !src.contains("pkgs.openssh"),
        "do not wrap pkgs.openssh: unique remaining {UNIQUE_REMAINING}"
    );
}
