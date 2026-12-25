# Contract: every just recipe is one nix run line, or a dependency list.
# deploy, deploy-dry-run and deploy-copy-rehearsal are one
# `nix run --builders '' .#<name> -- "$@"` line onto surmount-deploy-host
# recipe apps (crates/surmount-deploy-host/src/deploy_pipeline.rs):
# deploy and deploy-dry-run share run_pipeline and differ only in deploy-rs
# --dry-activate; the rehearsal takes --host and reads
# path-info --json --json-format 2 with serde_json. --builders '' keeps the
# surmount-deploy-host build on horizon. Occupancy serialized: do not
# overlap vendor --store clients.
# setup-git-hook and check-private-data use the same
# `nix run --builders '' .#<name> -- "$@"` line so horizon never
# offloads the crane/surmount-private-data build to surmount-1
# (the guest daemon refuses horizon's unsigned surmount-rust).
{
  lib ? rec {
    inherit (builtins) concatStringsSep filter;
    hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
    hasPrefix = prefix: s: builtins.substring 0 (builtins.stringLength prefix) s == prefix;
    splitString = sep: s: builtins.filter builtins.isString (builtins.split sep s);
    concatMap = f: xs: builtins.concatLists (map f xs);
    optional = b: x: if b then [ x ] else [ ];
    trim =
      s:
      let
        isSpace = c: c == " " || c == "\t" || c == "\r";
        dropLeft =
          t:
          if t == "" then
            t
          else if isSpace (builtins.substring 0 1 t) then
            dropLeft (builtins.substring 1 (builtins.stringLength t - 1) t)
          else
            t;
        dropRight =
          t:
          let
            n = builtins.stringLength t;
          in
          if t == "" then
            t
          else if isSpace (builtins.substring (n - 1) 1 t) then
            dropRight (builtins.substring 0 (n - 1) t)
          else
            t;
      in
      dropRight (dropLeft s);
  },
}:
let
  just = builtins.readFile ../justfile;
  apps = builtins.readFile ../nix/just-recipe-apps.nix;
  flake = builtins.readFile ../flake.nix;
  # Production half of deploy_pipeline.rs (before the unit tests).
  pipelineSrc = builtins.head (
    builtins.split "#[[]cfg[(]test[)][]]" (
      builtins.readFile ../crates/surmount-deploy-host/src/deploy_pipeline.rs
    )
  );
  batch02 = builtins.readFile ../crates/surmount-deploy-host/src/recipe_batch_02.rs;
  doc = builtins.readFile ../docs/TEST-AND-DEPLOY.md;
  updater = builtins.readFile ../crates/surmount-deploy-host/src/update_maintenance.rs;
  lines = lib.splitString "\n" just;

  expected = [
    "default:"
    "check: fmt clippy test"
    "ci:"
    "check-remote:"
    "audit-remote:"
    "remote-nix-build installable label:"
    "audit:"
    "deny:"
    "check-ci: ci"
    "dest-eval-contracts *args:"
    "dest-nix-hdd-cutover *args:"
    "fmt:"
    "fmt-write:"
    "test:"
    "clippy:"
    "dev:"
    "e2e:"
    "e2e-host:"
    "publish *args:"
    "deploy *args:"
    "deploy-dry-run *args:"
    "deploy-copy-rehearsal *args:"
    "deploy-host *args:"
    "btop *args:"
    "host-inxi *args:"
    "et *args:"
    "grok-oss *args:"
    "grok-oss-running *args:"
    "host-logs *args:"
    "host-status *args:"
    "scram *args:"
    "test-logging-eval:"
    "test-sshd-hostkeys-eval:"
    "test-eternal-terminal-eval:"
    "test-inxi-eval:"
    "test-btop-eval:"
    "test-perf-tools-eval:"
    "test-remote-builder-eval:"
    "check-private-data *args:"
    "setup-git-hook *args:"
    "check-leftover-agent-homes *args:"
    "check-tls-hybrid:"
    "secrets-prompt *args:"
    "rekey *args:"
    "diskstation-afp-mount *args:"
    "diskstation-discover *args:"
    "sync-static-sites-from-ds3018xs *args:"
    "mailplus-copy-uid *args:"
    "add-stalwart-token *args:"
    "bootstrap-stalwart-token *args:"
    "stalwart-recovery-unlock *args:"
    "fix-public-dashboard *args:"
    "secrets-install-host *args:"
    "secrets-export-bw-to-staging *args:"
    "host-cutover *args:"
    "cutover-step step *args:"
    "render-host-profile-acme *args:"
    "domain-audit *args:"
    "dns-zone-namecheap *args:"
    "rdns-shc *args:"
    "free-stalwart-public-443 *args:"
    "register-dkim *args:"
    "point-stalwart-mail-tls *args:"
    "laptop-renew-cert *args:"
    "check-heavy:"
    "vendor:"
    "update-flakes:"
    "update-software:"
  ];

  # These flake apps already exec their own binaries. Replacing them with
  # surmount-deploy-host would call nix run of the same name again.
  directApps = [
    "e2e"
    "e2e-host"
    "dest-eval-contracts"
    "dest-nix-hdd-cutover"
    "setup-git-hook"
    "add-stalwart-token"
    "stalwart-recovery-unlock"
    "secrets-install-host"
    "secrets-export-bw-to-staging"
    "register-dkim"
    "free-stalwart-public-443"
    "point-stalwart-mail-tls"
  ];

  recurseIfReplaced = [
    "e2e"
    "e2e-host"
    "setup-git-hook"
    "register-dkim"
    "free-stalwart-public-443"
    "point-stalwart-mail-tls"
  ];

  # Deploy recipes run nix run --builders '' so horizon never offloads the
  # surmount-deploy-host build to surmount-1.
  deployRecipes = [
    "deploy"
    "deploy-dry-run"
    "deploy-copy-rehearsal"
  ];

  # Horizon-local crane apps. Same exact body as deploy recipes.
  # Without --builders '', Nix follows builders = @~/.config/nix/machines
  # and ships the unsigned surmount-rust input to surmount-1.
  horizonBuildersEmptyRecipes = [
    "setup-git-hook"
    "check-private-data"
  ];

  skipLine =
    line:
    let
      t = lib.trim line;
    in
    t == ""
    || lib.hasPrefix "#" t
    || lib.hasPrefix "set " t
    || lib.hasPrefix "export " t
    || lib.hasPrefix "alias " t
    || lib.hasPrefix "[" t
    || lib.hasInfix ":=" t;

  recipeLine =
    line:
    (!skipLine line)
    && builtins.match "[A-Za-z_][A-Za-z0-9_-]*.*" line != null
    && lib.hasInfix ":" line;

  headerOf =
    line:
    let
      parts = lib.splitString ":" line;
      left = builtins.head parts;
      words = lib.filter (w: w != "") (lib.splitString " " left);
      name = builtins.head words;
      deps = lib.trim (lib.concatStringsSep ":" (builtins.tail parts));
    in
    {
      inherit name deps;
      header = lib.trim line;
    };

  takeBody =
    i:
    if i >= builtins.length lines then
      {
        cmds = [ ];
        next = i;
      }
    else
      let
        line = builtins.elemAt lines i;
        indented = lib.hasPrefix " " line || lib.hasPrefix "\t" line;
      in
      if !indented then
        {
          cmds = [ ];
          next = i;
        }
      else
        let
          rest = takeBody (i + 1);
          t = lib.trim line;
          keep = t != "" && !lib.hasPrefix "#" t;
        in
        {
          cmds = (if keep then [ t ] else [ ]) ++ rest.cmds;
          next = rest.next;
        };

  walk =
    i: acc:
    if i >= builtins.length lines then
      acc
    else
      let
        line = builtins.elemAt lines i;
      in
      if !recipeLine line then
        if skipLine line then walk (i + 1) acc else walk (i + 1) (acc ++ [ "unparsed line: ${line}" ])
      else
        let
          h = headerOf line;
          body = takeBody (i + 1);
          want =
            if builtins.elem h.name deployRecipes || builtins.elem h.name horizonBuildersEmptyRecipes then
              "nix run --builders '' .#${h.name} -- \"$@\""
            else
              "nix run .#${h.name} -- \"$@\"";
          cmd = if body.cmds == [ ] then "" else builtins.head body.cmds;
          bodyProblem =
            if body.cmds == [ ] then
              if h.deps == "" then "recipe ${h.name} has an empty body" else null
            else if builtins.length body.cmds != 1 then
              "recipe ${h.name} has ${toString (builtins.length body.cmds)} command lines"
            else if cmd != want then
              "recipe ${h.name} body is not one nix run line: ${cmd}"
            else
              null;
          acc2 = acc ++ [ h ] ++ (if bodyProblem == null then [ ] else [ bodyProblem ]);
        in
        walk body.next acc2;

  walked = walk 0 [ ];
  recipes = builtins.filter (x: builtins.isAttrs x) walked;
  bodyProblems = builtins.filter (x: builtins.isString x) walked;
  headers = map (r: r.header) recipes;
  names = map (r: r.name) recipes;

  headerProblem =
    if headers == expected then
      [ ]
    else
      [
        "recipe headers drifted (${toString (builtins.length headers)} parsed, ${toString (builtins.length expected)} expected)"
      ];

  appProblems = lib.concatMap (
    name:
    let
      quoted = "\"${name}\"";
      inApps = lib.hasInfix quoted apps;
      direct = builtins.elem name directApps;
    in
    if direct then
      [ ]
    else if lib.hasPrefix "_" name then
      [ ]
    else if inApps then
      [ ]
    else
      [ "flake app missing for recipe ${name}" ]
  ) names;

  replaceProblems = lib.concatMap (
    name:
    if lib.hasInfix "\"${name}\"" apps then
      [ "flake app ${name} would recurse into nix run of the same name" ]
    else
      [ ]
  ) recurseIfReplaced;

  fileProblems =
    (if lib.hasInfix "#!/usr/bin/env bash" just then [ ] else [ ])
    ++ (
      if lib.hasInfix "/root/keys" just then
        [ "justfile must not put /root/keys on the remote SSH payload" ]
      else
        [ ]
    )
    ++ (if lib.hasInfix "/home/hunter" just then [ "justfile must not hardcode /home/hunter" ] else [ ])
    ++ (
      if lib.hasInfix "alias private-data := check-private-data" just then
        [ ]
      else
        [ "private-data alias missing" ]
    )
    ++ (
      if lib.hasInfix "import ./nix/just-recipe-apps.nix" flake then
        [ ]
      else
        [ "flake.nix does not import just-recipe-apps.nix" ]
    )
    ++ (
      if lib.hasInfix "nix run .#update-flakes" doc then
        [ ]
      else
        [ "TEST-AND-DEPLOY.md missing nix run .#update-flakes" ]
    )
    ++ (
      if lib.hasInfix "nix run .#update-software" doc then
        [ ]
      else
        [ "TEST-AND-DEPLOY.md missing nix run .#update-software" ]
    )
    ++ (if lib.hasInfix "just deploy" doc then [ ] else [ "TEST-AND-DEPLOY.md missing just deploy" ])
    ++ (
      if lib.hasInfix "\"--update-input\"" updater then
        [ ]
      else
        [ "updater missing nix flake lock --update-input" ]
    )
    ++ (if lib.hasInfix "cargo-audit" updater then [ ] else [ "updater missing hermetic cargo-audit" ])
    ++ (
      if lib.hasInfix "fn walk_flakes" updater then [ ] else [ "updater does not walk flake.nix files" ]
    )
    ++ (
      if lib.hasInfix "#!/" apps || lib.hasInfix "writeShell" apps || lib.hasInfix "meson" apps then
        [ "just-recipe-apps.nix has shell or meson text" ]
      else
        [ ]
    )
    ++ (
      if lib.hasInfix "_deploy-pipeline" just then
        [ "justfile must not keep the bash _deploy-pipeline" ]
      else
        [ ]
    )
    ++
      need just "nix run --builders '' .#setup-git-hook -- \"$@\""
        "setup-git-hook must be nix run --builders '' .#setup-git-hook -- \"$@\""
    ++
      need just "nix run --builders '' .#check-private-data -- \"$@\""
        "check-private-data must be nix run --builders '' .#check-private-data -- \"$@\""
    ++
      lib.concatMap
        (
          f:
          if builtins.pathExists (../nix + "/${f}") then
            [ "nix/${f} must be deleted; the deploy pipeline is deploy_pipeline.rs" ]
          else
            [ ]
        )
        [
          "deploy-dry-run-horizon.nix"
          "deploy-copy-rehearsal.nix"
          "deploy-copy-rehearsal.sh"
          "deploy-preflight.sh"
        ]
    ++ rehearsalProblems
    ++ (
      if builtins.pathExists ../script/vendor-deploy.sh then
        [ "naive script/vendor-deploy.sh must not be the product helper" ]
      else
        [ ]
    );

  # apps.deploy, apps.deploy-dry-run and apps.deploy-copy-rehearsal are
  # surmount-deploy-host recipe apps over deploy_pipeline.rs.
  need =
    hay: needle: msg:
    lib.optional (!(lib.hasInfix needle hay)) msg;
  forbid =
    hay: needle: msg:
    lib.optional (lib.hasInfix needle hay) msg;
  rehearsalProblems =
    lib.concatMap (
      name:
      need apps "    \"${name}\"\n" "apps.${name} must be a surmount-deploy-host recipe app"
      ++ forbid flake "          ${name} = import" "flake.nix must not override apps.${name}"
      ++ need batch02 "\"${name}\" =>" "recipe_batch_02.rs must dispatch ${name}"
    ) deployRecipes
    ++
      need batch02 "\"deploy\" => run_deploy(DeployMode::Deploy, args)"
        "just deploy must run DeployMode::Deploy"
    ++
      need batch02 "\"deploy-dry-run\" => run_deploy(DeployMode::DryRun, args)"
        "just deploy-dry-run must run DeployMode::DryRun"
    ++
      need pipelineSrc "pub const DEFAULT_HOST: &str = \"surmount-1\";"
        "default host must be surmount-1"
    ++ need pipelineSrc "\"--host\"" "pipeline and rehearsal must take --host"
    ++ need pipelineSrc "\"--vendor-store\"" "rehearsal must take --vendor-store"
    ++
      need pipelineSrc "path-info --stdin --json --json-format 2"
        "rehearsal must read live path-info --stdin --json --json-format 2"
    ++ need pipelineSrc "serde_json::from_str" "rehearsal must parse path-info JSON with serde_json"
    ++ need pipelineSrc "is not --json-format 2" "rehearsal must reject non --json-format 2 output"
    ++ need pipelineSrc "already-present: " "rehearsal must print already-present"
    ++ need pipelineSrc "would-copy: " "rehearsal must print would-copy"
    ++ need pipelineSrc "VENDOR_STORE_FLAG" "pipeline must build in the vendor --store"
    ++ need pipelineSrc "store sign -r --key-file" "pipeline must sign on horizon"
    ++
      need pipelineSrc "ssh-ng://{}?remote-store={VENDOR_STORE}"
        "pipeline must sign via ssh-ng remote-store"
    ++ need pipelineSrc "--to daemon" "pipeline must import --to daemon"
    ++ need pipelineSrc "extra-trusted-public-keys" "pipeline must gate extra-trusted-public-keys"
    ++ need pipelineSrc "\"--remote-build\"" "deploy-rs must run with --remote-build"
    ++
      need pipelineSrc "format!(\"{deploy_bin}/bin/deploy\")"
        "deploy-rs runs on horizon from the realized path"
    ++ need pipelineSrc "IdentitiesOnly=yes" "ssh must pass IdentitiesOnly=yes"
    ++ need pipelineSrc "BatchMode=yes" "ssh must pass BatchMode=yes"
    ++ need pipelineSrc "IdentityFile=" "ssh must pass IdentityFile"
    ++ need pipelineSrc ".ssh/id_ed25519" "ssh key must default to HOME/.ssh/id_ed25519"
    ++ forbid pipelineSrc "copy --to ssh://" "deploy-rs must never be copied onto the host via ssh://"
    ++ forbid pipelineSrc "run .#deploy-rs-switch" "pipeline must not call deploy-rs-switch"
    ++ forbid pipelineSrc "path:/mnt/hdd/projects/server" "never a path flake of the vendor checkout"
    ++ forbid pipelineSrc "/root/keys" "signing is on horizon, not /root/keys"
    ++ forbid pipelineSrc ".grok-scratch" "pipeline must not call agent scratch"
    ++ forbid pipelineSrc "ForwardAgent" "pipeline must not forward the agent"
    ++ forbid pipelineSrc "nsenter" "pipeline must not nsenter"
    ++ forbid pipelineSrc "root@surmount-1" "pipeline must not hardcode root@surmount-1"
    ++ forbid pipelineSrc "/home/hunter" "pipeline must not hardcode /home/hunter";

  problems = bodyProblems ++ headerProblem ++ appProblems ++ replaceProblems ++ fileProblems;
in
{
  ok =
    if problems == [ ] then
      "just-recipe-bodies-ok"
    else
      throw "just-recipe-bodies:\n${lib.concatStringsSep "\n" problems}";
}
