# just deploy / just deploy-dry-run parity. Both recipes are one
# `nix run --builders '' .#<name> -- "$@"` line onto surmount-deploy-host,
# which runs the same Rust run_pipeline
# (crates/surmount-deploy-host/src/deploy_pipeline.rs). The dry run differs
# only in deploy-rs --dry-activate. Eval-only. Does not copy, sign, or
# activate.
#
#   nix-instantiate --eval --strict --builders '' -A ok tests/deploy-dry-run-parity.nix
#
# Throws on a bash pipeline in the justfile, a shell driver in flake.nix,
# a step that branches on the mode, a missing step, or a weakened check.
let
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;

  # Offset of the first literal NEEDLE in HAY, or null (no regex, no
  # per-character recursion).
  mark = "SURMOUNTPARITYMARK";
  indexOf =
    needle: hay:
    let
      parts = builtins.split mark (builtins.replaceStrings [ needle ] [ mark ] hay);
    in
    if builtins.length parts == 1 then null else builtins.stringLength (builtins.head parts);

  countOf =
    needle: hay:
    (builtins.length (builtins.split mark (builtins.replaceStrings [ needle ] [ mark ] hay)) - 1) / 2;

  just = builtins.readFile ../justfile;
  flake = builtins.readFile ../flake.nix;
  apps = builtins.readFile ../nix/just-recipe-apps.nix;
  batch02 = builtins.readFile ../crates/surmount-deploy-host/src/recipe_batch_02.rs;
  node = builtins.readFile ../nix/deploy-node.nix;
  stagingExcludes = builtins.readFile ../nix/path-flake-rsync-excludes.txt;
  surmount2 = builtins.readFile ../crates/surmount-deploy-host/src/deploy_surmount_2.rs;
  # Production half of deploy_pipeline.rs (before the unit tests).
  pipeline = builtins.head (
    builtins.split "#[[]cfg[(]test[)][]]" (
      builtins.readFile ../crates/surmount-deploy-host/src/deploy_pipeline.rs
    )
  );
  runPipeline = builtins.elemAt (builtins.split "pub fn run_pipeline[(]" pipeline) 2;
  rsArgs = builtins.elemAt (builtins.split "pub fn deploy_rs_args[(]" pipeline) 2;

  need =
    blob: needle: msg:
    if hasInfix needle blob then [ ] else [ msg ];
  forbid =
    blob: needle: msg:
    if hasInfix needle blob then [ msg ] else [ ];

  recipeProblems =
    need just "deploy *args:\n    nix run --builders '' .#deploy -- \"$@\"\n"
      "just deploy must be one nix run --builders '' .#deploy line"
    ++
      need just "deploy-dry-run *args:\n    nix run --builders '' .#deploy-dry-run -- \"$@\"\n"
        "just deploy-dry-run must be one nix run --builders '' .#deploy-dry-run line"
    ++ forbid just "_deploy-pipeline" "justfile must not keep the bash _deploy-pipeline"
    ++ forbid just "#!/usr/bin/env bash" "justfile must not carry a bash shebang recipe"
    ++
      need batch02 "\"deploy\" => run_deploy(DeployMode::Deploy, args)"
        "just deploy must run DeployMode::Deploy"
    ++
      need batch02 "\"deploy-dry-run\" => run_deploy(DeployMode::DryRun, args)"
        "just deploy-dry-run must run DeployMode::DryRun"
    ++
      need batch02 "deploy_pipeline::run_pipeline(&mut RealExec, &cfg, mode)"
        "both modes must call the one run_pipeline";

  flakeProblems =
    forbid flake "deploy-dry-run-horizon.nix"
      "flake.nix must not import the deleted horizon shell driver"
    ++
      forbid flake "deploy-copy-rehearsal.nix"
        "flake.nix must not import the deleted rehearsal shell app"
    ++ need apps "    \"deploy\"\n" "apps.deploy must be the surmount-deploy-host recipe app"
    ++
      need apps "    \"deploy-dry-run\"\n"
        "apps.deploy-dry-run must be the surmount-deploy-host recipe app"
    ++
      need apps "    \"deploy-copy-rehearsal\"\n"
        "apps.deploy-copy-rehearsal must be the surmount-deploy-host recipe app"
    ++ (
      if builtins.pathExists ../nix/deploy-preflight.sh then
        [ "nix/deploy-preflight.sh must be deleted (preflight is Rust)" ]
      else
        [ ]
    )
    ++ (
      if builtins.pathExists ../nix/deploy-dry-run-horizon.nix then
        [ "nix/deploy-dry-run-horizon.nix must be deleted" ]
      else
        [ ]
    );

  parityProblems =
    (
      if countOf "\"--dry-activate\"" pipeline == 1 then
        [ ]
      else
        [ "--dry-activate must appear exactly once (deploy_rs_args)" ]
    )
    ++ (
      if countOf "mode ==" pipeline == 1 then [ ] else [ "only deploy_rs_args may branch on DeployMode" ]
    )
    ++
      need rsArgs "if mode == DeployMode::DryRun {\n        args.push(\"--dry-activate\".to_string());"
        "the dry run must add only deploy-rs --dry-activate"
    ++ forbid runPipeline "DeployMode::DryRun" "run_pipeline must not branch on the dry run"
    ++ forbid runPipeline "DeployMode::Deploy" "run_pipeline must not branch on deploy";

  steps = [
    "validate_local(cfg)?"
    "require_clean_branch(exec, &cfg.repo)?"
    "sync_host_local(exec, cfg)?"
    "sync_vendor_checkout("
    "vendor_build(exec, t)?"
    "copy_rehearsal(exec, t, VENDOR_STORE, &activatable)?"
    "require_headroom(exec, t, &activatable)?"
    "store sign -r --key-file"
    "--to daemon"
    "preflight(exec, t, &activatable)?"
    "remote eval"
    "vendor_rev != head"
    "stage_path_flake_script("
    "horizon eval"
    "build deploy-rs"
    "deploy_rs_args(mode, t, &stage, &cfg.extra)"
    "exec.stream(&run)?"
  ];
  positions = map (s: indexOf s runPipeline) steps;
  ordered =
    let
      go =
        prev: rest:
        if rest == [ ] then
          true
        else
          let
            p = builtins.head rest;
          in
          p != null && p > prev && go p (builtins.tail rest);
    in
    go (-1) positions;

  pipelineProblems =
    (
      if ordered then
        [ ]
      else
        [ "run_pipeline must keep every step in order: ${builtins.concatStringsSep " -> " steps}" ]
    )
    ++ (
      if countOf "require_idle(exec, t)?" runPipeline == 3 then
        [ ]
      else
        [ "vendor occupancy COUNT=0 must be checked before host-local, build and sign" ]
    )
    ++ need pipeline "VENDOR_STORE_FLAG" "pipeline must build in the vendor --store"
    ++ need pipeline "ionice -c 3 nice -n 19" "vendor build must ionice -c 3 nice -n 19"
    ++ need pipeline "unset NIX_STORE" "vendor build must unset NIX_STORE"
    ++
      need pipeline ".local/share/surmount/host-local"
        "host-local source is HOME/.local/share/surmount/host-local"
    ++
      need pipeline "/root/surmount-server/host-local"
        "host-local destination is /root/surmount-server/host-local"
    ++
      need pipeline "\"rsync\", &[\"-a\", \"--delete\""
        "host-local must exact-sync with rsync -a --delete"
    ++
      need pipeline "rsync -a --no-owner --no-group --delete --delete-excluded"
        "path-flake staging rsync must drop owner/group and delete excluded leftovers"
    ++
      need pipeline "--exclude-from=\"$excludes\""
        "path-flake staging must use the shared rsync exclude list"
    ++
      need pipeline "--exclude /host-local/"
        "path-flake staging must not copy the vendor checkout's host-local"
    ++
      need pipeline "cp -a --no-preserve=ownership \"$host_local\" \"$staging/host-local\""
        "path-flake staging must copy canonical host-local into the staged tree"
    ++
      need pipeline "path-flake-rsync-excludes.txt"
        "path-flake staging must load nix/path-flake-rsync-excludes.txt"
    ++ need stagingExcludes "vendor/" "shared rsync exclude list must drop vendor/"
    ++
      need pipeline "host-local exact-sync failed; stray files remain"
        "host-local exact-sync must be verified"
    ++ need pipeline "ssh-ng://{}?remote-store={VENDOR_STORE}" "sign via ssh-ng remote-store"
    ++ need pipeline "NIX_SSHOPTS" "sign must pass NIX_SSHOPTS"
    ++ need pipeline "extra-trusted-public-keys" "--to daemon must trust the builder key only if needed"
    ++
      need pipeline "surmount-builder-1:2wSqYlhUy5k5Sd7qixG6sHxkOt6CU3IIL8Ty3ZKC01I="
        "builder public key drifted"
    ++
      need pipeline "short of NAR size plus 10 percent margin"
        "/nix headroom must be NAR size plus 10 percent"
    ++ need pipeline "would NOT restart" "preflight must parse would NOT restart"
    ++ need pipeline "sshd.service" "preflight must gate SSH-class path changes on sshd.service"
    ++ need pipeline "cannot be reactivated" "preflight must check the rollback target is reactivatable"
    ++
      need pipeline "format!(\"path:{stage_s}#packages.{nix_system}.deploy-rs\")"
        "deploy-rs is realized on horizon from the staged path flake"
    ++ need rsArgs "\"--temp-path\"" "deploy_rs_args must pass --temp-path"
    ++ need rsArgs "\"/run/deploy-rs\"" "deploy_rs_args must pass /run/deploy-rs"
    ++ forbid rsArgs "\"/tmp\"" "deploy_rs_args must not default temp-path to /tmp"
    ++ need pipeline "mkdir -p -- /run/deploy-rs" "pipeline must mkdir /run/deploy-rs before deploy-rs"
    ++
      need pipeline "(\"NIX_CONFIG\".into(), \"builders =\".into())"
        "deploy-rs runs with builders = (no offload)"
    ++ need pipeline "IdentityFile=" "ssh must pass IdentityFile"
    ++ need pipeline "BatchMode=yes" "ssh must pass BatchMode=yes"
    ++ need pipeline "IdentitiesOnly=yes" "ssh must pass IdentitiesOnly=yes"
    ++ forbid pipeline "copy --to ssh://" "deploy-rs must never be copied onto the host"
    ++ forbid pipeline "--no-check-sigs" "never --no-check-sigs"
    ++ forbid pipeline "require-sigs" "never touch require-sigs"
    ++ forbid pipeline "run .#deploy-rs-switch" "never the retired vendor switcher"
    ++ forbid pipeline "path:/mnt/hdd/projects/server" "never a path flake of the vendor checkout"
    ++ forbid pipeline "/home/hunter" "never hardcode /home/hunter"
    ++ forbid pipeline "ForwardAgent" "never forward the agent";

  # Every deploy-rs node (mail-vps, surmount-2, ...) sets autoRollback and
  # magicRollback twice: on the node and on profiles.system.
  nodeCount = countOf "nodes." node;

  rollbackProblems =
    (if nodeCount > 0 then [ ] else [ "nix/deploy-node.nix must define a deploy-rs node" ])
    ++ (
      if
        countOf "autoRollback = true" node == 2 * nodeCount && countOf "autoRollback = false" node == 0
      then
        [ ]
      else
        [ "autoRollback must stay true" ]
    )
    ++ (
      if
        countOf "magicRollback = true" node == 2 * nodeCount && countOf "magicRollback = false" node == 0
      then
        [ ]
      else
        [ "magicRollback must stay true" ]
    );

  # dest-eval of deploy_surmount_2.rs: rsync probe, GNU tar fallback on the
  # shared exclude list, host-local excludes. Mail-vps pipeline rsync strings
  # in deploy_pipeline.rs stay as-is.
  surmount2Problems =
    need surmount2 "command -v rsync" "surmount-2 staging must probe rsync before invoking it"
    ++
      need surmount2 "tar -C \"$src\" --exclude-from="
        "surmount-2 staging GNU tar fallback must use the shared exclude list"
    ++
      need surmount2 "--exclude=host-local --exclude=host-local-surmount-2"
        "surmount-2 staging tar fallback must exclude host-local and host-local-surmount-2"
    ++ need surmount2 "--exclude /host-local/" "surmount-2 staging rsync must not copy host-local"
    ++
      need surmount2 "--exclude /host-local-surmount-2/"
        "surmount-2 staging rsync must not copy host-local-surmount-2"
    ++
      need surmount2 "set -o pipefail"
        "surmount-2 staging must fail closed on a GNU tar pipeline error"
    ++
      need surmount2 "path-flake-rsync-excludes.txt"
        "surmount-2 staging must load nix/path-flake-rsync-excludes.txt";

  problems =
    recipeProblems
    ++ flakeProblems
    ++ parityProblems
    ++ pipelineProblems
    ++ rollbackProblems
    ++ surmount2Problems;
in
{
  ok = if problems == [ ] then "ok" else throw (builtins.concatStringsSep "; " problems);
}
