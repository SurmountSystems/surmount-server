# Four-step just deploy / just deploy-dry-run share one helper.
# Dry-run only adds --dry-run on the recipe, mapped to --dry-activate
# for deploy-rs. Eval-only. Does not copy, sign, or activate.
#
#   nix-instantiate --eval --strict --builders '' tests/deploy-dry-run-parity.nix
#   nix-instantiate --eval --strict --builders '' -A ok tests/deploy-dry-run-parity.nix
#
# Today's leftover vendor inner is run .#deploy-rs-switch. This file
# must throw on that inner and return ok on the four-step law.
let
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;

  splitLines = text: builtins.filter builtins.isString (builtins.split "\n" text);

  startsComment =
    line:
    let
      t = builtins.head (builtins.match "[[:space:]]*(.*)" line ++ [ line ]);
    in
    t != "" && builtins.substring 0 1 t == "#";

  commandLinesOf =
    text:
    builtins.concatStringsSep "\n" (
      builtins.filter (line: line != "" && !(startsComment line)) (splitLines text)
    );

  recipeBody =
    just: header:
    let
      lines = splitLines just;
      take =
        found: acc: rest:
        if rest == [ ] then
          acc
        else
          let
            line = builtins.head rest;
            rest' = builtins.tail rest;
            first = if line == "" then "" else builtins.substring 0 1 line;
          in
          if !found then
            if line == header then
              take true acc rest'
            else
              take false acc rest'
          else if line == "" || first == " " || first == "\t" then
            take true (acc ++ [ line ]) rest'
          else
            acc;
    in
    builtins.concatStringsSep "\n" (take false [ ] lines);

  indexOf =
    needle: hay:
    let
      n = builtins.stringLength needle;
      h = builtins.stringLength hay;
      go =
        i:
        if i + n > h then
          null
        else if builtins.substring i n hay == needle then
          i
        else
          go (i + 1);
    in
    go 0;

  just = builtins.readFile ../justfile;
  horizon = builtins.readFile ../nix/deploy-dry-run-horizon.nix;
  flake = builtins.readFile ../flake.nix;
  app = builtins.readFile ../nix/deploy-app.nix;
  preflight = builtins.readFile ../nix/deploy-preflight.sh;
  pipeline = recipeBody just "_deploy-pipeline extra_deploy_flag *args:";
  pipelineCmd = commandLinesOf pipeline;
  horizonCmd = commandLinesOf horizon;
  deployRecipe = recipeBody just "deploy *args:";
  dryRecipe = recipeBody just "deploy-dry-run *args:";
  vendorStore = "/mnt/hdd/projects/server/vendor/nix-store";
  sshNgSignStore = "ssh-ng://root@surmount-1?remote-store=" + vendorStore;
  builderKey = "surmount-builder-1:2wSqYlhUy5k5Sd7qixG6sHxkOt6CU3IIL8Ty3ZKC01I=";
  stagedJust = "path:\${horizon_stage}#packages.\${nix_system}.deploy-rs";
  stagedHorizon = "path:''\${horizon_stage}#packages.''\${nix_system}.deploy-rs";
  activatable = "deploy.nodes.mail-vps.profiles.system.path";
  hostLocalSrc = ".local/share/surmount/host-local";
  hostLocalDst = "/root/surmount-server/host-local";

  iBuild = indexOf activatable pipelineCmd;
  iRehearse = indexOf "deploy-copy-rehearsal" pipelineCmd;
  iSign = indexOf "store sign" pipelineCmd;
  iDaemon = indexOf "--to daemon" pipelineCmd;
  iPreflight = indexOf "deploy-preflight.sh" pipelineCmd;
  iRemote = indexOf "--remote-build" pipelineCmd;

  need =
    blob: needle: msg:
    if hasInfix needle blob then [ ] else [ msg ];

  forbid =
    blob: needle: msg:
    if hasInfix needle blob then [ msg ] else [ ];

  pipelineProblems =
    need pipelineCmd "NIX_SSHOPTS" "shared pipeline must export NIX_SSHOPTS"
    ++ need pipelineCmd "IdentityFile" "shared pipeline must set IdentityFile"
    ++ need pipelineCmd "BatchMode=yes" "shared pipeline must set BatchMode=yes"
    ++ need pipelineCmd "IdentitiesOnly=yes" "shared pipeline must set IdentitiesOnly=yes"
    ++ need pipelineCmd "COUNT=0" "shared pipeline must wait for vendor occupancy COUNT=0"
    ++ need pipelineCmd "ionice -c 3" "shared pipeline step 1 must ionice -c 3"
    ++ need pipelineCmd "nice -n 19" "shared pipeline step 1 must nice -n 19"
    ++ need pipelineCmd "unset NIX_STORE" "shared pipeline step 1 must unset NIX_STORE"
    ++ need pipelineCmd hostLocalSrc "shared pipeline must exact-sync horizon ~/.local/share/surmount/host-local"
    ++ need pipelineCmd hostLocalDst "shared pipeline must exact-sync onto /root/surmount-server/host-local"
    ++ need pipelineCmd "rsync" "shared pipeline must rsync host-local"
    ++ need pipelineCmd "--delete" "shared pipeline host-local rsync must --delete so stray files fail closed"
    ++ need pipelineCmd activatable "shared pipeline step 1 must realize deploy.nodes.mail-vps.profiles.system.path"
    ++ need pipelineCmd ("--store " + vendorStore) "shared pipeline step 1 must use vendor --store"
    ++ need pipelineCmd "deploy-copy-rehearsal" "shared pipeline step 2 must run deploy-copy-rehearsal before --to daemon"
    ++ need pipelineCmd "path-info -S" "shared pipeline step 2 must compare live /nix headroom to NAR size"
    ++ need pipelineCmd "store sign" "shared pipeline step 3 must nix store sign"
    ++ need pipelineCmd sshNgSignStore "shared pipeline step 3 must sign via ssh-ng://root@surmount-1?remote-store=vendor"
    ++ need pipelineCmd "SURMOUNT_BUILDER_SECRET_KEY_FILE" "shared pipeline step 3 must sign with SURMOUNT_BUILDER_SECRET_KEY_FILE"
    ++ need pipelineCmd ".ssh/surmount-builder-1.nix-signing.sec" "shared pipeline step 3 must default the signing key to home_directory()/.ssh/surmount-builder-1.nix-signing.sec"
    ++ need pipelineCmd "home_directory()" "shared pipeline must resolve the key default from home_directory()"
    ++ need pipelineCmd ''"$builder_key_file"'' "shared pipeline step 3 must sign with the resolved builder_key_file"
    ++ forbid pipelineCmd ''--key-file "$SURMOUNT_BUILDER_SECRET_KEY_FILE"'' "shared pipeline must not read the signing key path straight from an exported env var"
    ++ need pipelineCmd "--to daemon" "shared pipeline step 4 must nix copy --to daemon"
    ++ need pipelineCmd "deploy-preflight.sh" "shared pipeline must invoke deploy-preflight.sh after --to daemon"
    ++ need pipelineCmd ''deploy-preflight.sh") }} "$activatable"'' "shared pipeline must pass the activatable path as argv1 to deploy-preflight.sh"
    ++ need pipelineCmd "extra-trusted-public-keys" "shared pipeline step 4 must gate extra-trusted-public-keys"
    ++ need pipelineCmd "trusted-public-keys" "shared pipeline step 4 must read live nix config show trusted-public-keys"
    ++ need pipelineCmd builderKey "shared pipeline step 4 must use the surmount-builder-1 public key"
    ++ need pipelineCmd "--skip-checks" "shared pipeline step 4 must pass --skip-checks"
    ++ need pipelineCmd "--remote-build" "shared pipeline step 4 must pass --remote-build"
    ++ need pipelineCmd stagedJust "shared pipeline must realize deploy-rs from path:\${horizon_stage}#packages.\${nix_system}.deploy-rs"
    ++ forbid pipelineCmd "github:serokell/deploy-rs/34e1c589" "shared pipeline must not realize github:serokell/deploy-rs"
    ++ need pipelineCmd "--builders ''" "shared pipeline step 4 must realize deploy-rs with --builders ''"
    ++ need pipelineCmd "evaluated" "shared pipeline must assert evaluated profile path equals activatable"
    ++ need pipelineCmd "--dry-activate" "shared pipeline must map dry-run onto deploy-rs --dry-activate"
    ++ need pipelineCmd ''"$deploy_bin/bin/deploy"'' "shared pipeline step 4 must run the realized deploy-rs binary on horizon"
    ++ forbid pipelineCmd ''copy --to ssh://root@surmount-1 "$deploy_bin"'' "shared pipeline must not copy deploy-rs onto surmount-1 via ssh://"
    ++ forbid pipelineCmd ''"$target" -- "$deploy_bin/bin/deploy"'' "shared pipeline must not SSH-exec deploy-rs on surmount-1"
    ++ forbid pipelineCmd "run .#deploy-rs-switch" "just deploy inner must not call leftover vendor run .#deploy-rs-switch"
    ++ forbid pipelineCmd "ForwardAgent" "shared pipeline must not use ForwardAgent"
    ++ forbid pipelineCmd "ssh -A" "shared pipeline must not ssh -A"
    ++ forbid pipelineCmd "--no-check-sigs" "shared pipeline must not pass --no-check-sigs"
    ++ forbid pipelineCmd "require-sigs" "shared pipeline must not set require-sigs"
    ++ forbid pipelineCmd "/root/keys" "sign is on horizon, not /root/keys"
    ++ forbid pipelineCmd "path:/mnt/hdd/projects/server" "forbidden vendor checkout flake ref path:/mnt/hdd/projects/server"
    ++ forbid pipelineCmd "/mnt/hdd/projects/server/host-local" "host-local dest is /root/surmount-server/host-local, not the vendor checkout"
    ++ forbid pipelineCmd "/home/hunter" "do not hardcode /home/hunter; use SURMOUNT_SSH_KEY or home_directory()"
    ++ forbid pipelineCmd ".grok-scratch" "shared pipeline must not call grok-scratch"
    ++ (
      if
        iBuild != null
        && iRehearse != null
        && iSign != null
        && iDaemon != null
        && iPreflight != null
        && iRemote != null
        && iBuild < iRehearse
        && iRehearse < iSign
        && iSign < iDaemon
        && iDaemon < iPreflight
        && iPreflight < iRemote
      then
        [ ]
      else
        [
          "just deploy 4-step order must be vendor-store build, rehearsal, ssh-ng store sign, --to daemon, deploy-preflight.sh, then --remote-build"
        ]
    );

  recipeProblems =
    (
      if pipeline == "" then
        [ "justfile is missing _deploy-pipeline extra_deploy_flag *args:" ]
      else
        [ ]
    )
    ++ (
      if hasInfix "_deploy-pipeline" deployRecipe then
        [ ]
      else
        [ "just deploy must call _deploy-pipeline" ]
    )
    ++ (
      if hasInfix "_deploy-pipeline" dryRecipe then
        [ ]
      else
        [ "just deploy-dry-run must call _deploy-pipeline" ]
    )
    ++ (
      if hasInfix "--dry-run" dryRecipe then
        [ ]
      else
        [ "just deploy-dry-run must pass --dry-run into _deploy-pipeline" ]
    )
    ++ (
      if hasInfix "--dry-run" deployRecipe then
        [ "just deploy must not pass --dry-run into _deploy-pipeline" ]
      else
        [ ]
    )
    ++ (
      if hasInfix "home_directory()" just then
        [ ]
      else
        [ "justfile must use home_directory() not a hardcoded home path" ]
    );

  horizonProblems =
    need horizon "NIX_SSHOPTS" "horizon helper must export NIX_SSHOPTS"
    ++ need horizon "IdentityFile" "horizon helper must set IdentityFile"
    ++ need horizon "COUNT=0" "horizon helper must wait for vendor occupancy COUNT=0"
    ++ need horizon hostLocalSrc "horizon helper must exact-sync horizon host-local"
    ++ need horizon hostLocalDst "horizon helper must exact-sync onto /root/surmount-server/host-local"
    ++ need horizon activatable "horizon helper step 1 must realize deploy.nodes.mail-vps.profiles.system.path"
    ++ need horizon ("--store " + vendorStore) "horizon helper step 1 must use vendor --store"
    ++ need horizon "deploy-copy-rehearsal" "horizon helper step 2 must run deploy-copy-rehearsal"
    ++ need horizon "store sign" "horizon helper step 3 must nix store sign"
    ++ need horizon ".ssh/surmount-builder-1.nix-signing.sec" "horizon helper must default the signing key to HOME/.ssh/surmount-builder-1.nix-signing.sec"
    ++ need horizon ''"$builder_key_file"'' "horizon helper step 3 must sign with the resolved builder_key_file"
    ++ forbid horizon ''--key-file "$SURMOUNT_BUILDER_SECRET_KEY_FILE"'' "horizon helper must not read the signing key path straight from an exported env var"
    ++ need horizon sshNgSignStore "horizon helper step 3 must sign via ssh-ng remote-store"
    ++ need horizon "--to daemon" "horizon helper step 4 must nix copy --to daemon"
    ++ need horizon "deploy-preflight.sh" "horizon helper must invoke deploy-preflight.sh after --to daemon"
    ++ need horizon ''./nix/deploy-preflight.sh "$activatable"'' "horizon helper must pass the activatable path as argv1 to deploy-preflight.sh"
    ++ need horizon "extra-trusted-public-keys" "horizon helper must gate extra-trusted-public-keys"
    ++ need horizon builderKey "horizon helper must use the surmount-builder-1 public key"
    ++ need horizon "--skip-checks" "horizon helper must pass --skip-checks"
    ++ need horizon "--remote-build" "horizon helper must pass --remote-build"
    ++ need horizon stagedHorizon "horizon helper must realize deploy-rs from path:''\${horizon_stage}#packages.''\${nix_system}.deploy-rs"
    ++ forbid horizonCmd "github:serokell/deploy-rs/34e1c589" "horizon helper must not realize github:serokell/deploy-rs"
    ++ need horizon "--builders ''" "horizon helper must realize deploy-rs with --builders ''"
    ++ need horizon "evaluated" "horizon helper must assert evaluated profile path equals activatable"
    ++ need horizon "--dry-activate" "horizon helper must map dry-run onto --dry-activate"
    ++ need horizon ''"$deploy_bin/bin/deploy"'' "horizon helper step 4 must run the realized deploy-rs binary on horizon"
    ++ need horizon "run .#deploy-rs-switch" "leftover horizon nix run .#deploy driver may mention leftover vendor run .#deploy-rs-switch; just deploy inner must not"
    ++ forbid horizon ''copy --to ssh://root@surmount-1 "$deploy_bin"'' "horizon helper must not copy deploy-rs onto surmount-1 via ssh://"
    ++ forbid horizon ''"$target" -- "$deploy_bin/bin/deploy"'' "horizon helper must not SSH-exec deploy-rs on surmount-1"
    ++ forbid horizon "ForwardAgent" "horizon helper must not use ForwardAgent"
    ++ forbid horizon "ssh -A" "horizon helper must not ssh -A"
    ++ forbid horizon "--no-check-sigs" "horizon helper must not pass --no-check-sigs"
    ++ forbid horizon "path:/mnt/hdd/projects/server" "horizon helper must not use path:/mnt/hdd/projects/server"
    ++ forbid horizon "/home/hunter" "horizon helper must not hardcode /home/hunter"
    ++ forbid horizon "deploy-rs.packages" "horizon helper must not interpolate deploy-rs.packages";

  flakeProblems =
    (
      if hasInfix "deploy = import ./nix/deploy-app.nix" flake then
        [ "horizon apps.deploy must not interpolate nix/deploy-app.nix" ]
      else
        [ ]
    )
    ++ (
      if hasInfix "deploy = import ./nix/deploy-dry-run-horizon.nix" flake then
        [ ]
      else
        [ "horizon apps.deploy must import nix/deploy-dry-run-horizon.nix" ]
    )
    ++ (
      if hasInfix "pkgs = mkPkgsBare system" flake then
        [ ]
      else
        [ "horizon apps.deploy must use mkPkgsBare so it does not interpolate unsigned vendor cargo" ]
    )
    ++ (
      if hasInfix "deploy-rs-switch = import ./nix/deploy-app.nix" flake then
        [ ]
      else
        [ "leftover vendor tool flake apps.deploy-rs-switch may remain; just deploy must not call it" ]
    )
    ++ forbid app "--no-check-sigs" "nix/deploy-app.nix must not wrap --no-check-sigs"
    ++ (
      if hasInfix "--checksigs" app then
        [ ]
      else
        [ "leftover vendor deploy-rs-switch wrap must keep --checksigs" ]
    );

  preflightProblems =
    need preflight "would restart" "deploy-preflight.sh must parse would restart"
    ++ need preflight "would NOT restart" "deploy-preflight.sh must parse would NOT restart"
    ++ need preflight "would NOT stop" "deploy-preflight.sh must skip would NOT stop instead of failing on it"
    ++ need preflight "sshd.service" "deploy-preflight.sh must gate SSH-class path-diff on sshd.service"
    ++ forbid (commandLinesOf preflight) "--no-check-sigs" "deploy-preflight.sh must not pass --no-check-sigs"
    ++ forbid preflight "/home/hunter" "deploy-preflight.sh must not hardcode /home/hunter";

  problems = pipelineProblems ++ recipeProblems ++ horizonProblems ++ flakeProblems ++ preflightProblems;
in
{
  ok =
    if problems == [ ] then
      "ok"
    else
      throw (builtins.concatStringsSep "; " problems);
}
