# Contract: every just recipe is one nix run line, or a dependency list,
# except _deploy-pipeline (four-step helper), deploy and deploy-dry-run
# (call that helper; only --dry-run differs), and deploy-copy-rehearsal
# (thin SSH with bulk live path-info --stdin). A laptop nix run of those
# names fails this file. Occupancy serialized: do not overlap vendor
# --store clients.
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
    "fmt:"
    "fmt-write:"
    "test:"
    "clippy:"
    "dev:"
    "e2e:"
    "e2e-host:"
    "publish *args:"
    "_deploy-pipeline extra_deploy_flag *args:"
    "deploy *args:"
    "deploy-dry-run *args:"
    "deploy-copy-rehearsal toplevel:"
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
  # deploy execs deploy-rs for node mail-vps (nix/deploy-app.nix).
  directApps = [
    "deploy"
    "deploy-copy-rehearsal"
    "e2e"
    "e2e-host"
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
    "register-dkim"
    "free-stalwart-public-443"
    "point-stalwart-mail-tls"
  ];

  thinSshRecipes = [
    "deploy"
    "deploy-dry-run"
  ];
  pipelineRecipes = [
    "_deploy-pipeline"
  ];
  copyRehearsalRecipes = [ "deploy-copy-rehearsal" ];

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
          want = "nix run .#${h.name} -- \"$@\"";
          isCommentCmd =
            line:
            let
              t = lib.trim line;
            in
            t == "" || lib.hasPrefix "#" t;
          pipelineBlob = builtins.concatStringsSep "\n" (
            builtins.filter (c: !(isCommentCmd c)) body.cmds
          );
          cmd = if body.cmds == [ ] then "" else builtins.head body.cmds;
          thinSshProblem =
            if lib.hasInfix "nix run .#" cmd then
              "recipe ${h.name} must not be a laptop nix run: ${cmd}"
            else if !(lib.hasInfix "_deploy-pipeline" cmd) then
              "recipe ${h.name} must call _deploy-pipeline: ${cmd}"
            else if h.name == "deploy-dry-run" && !(lib.hasInfix "--dry-run" cmd) then
              "recipe deploy-dry-run must pass --dry-run to _deploy-pipeline: ${cmd}"
            else if h.name == "deploy" && lib.hasInfix "--dry-run" cmd then
              "recipe deploy must not pass --dry-run: ${cmd}"
            else
              null;
          pipelineProblem =
            if
              !(lib.hasInfix "ssh" pipelineBlob)
              || !(lib.hasInfix "IdentityFile" pipelineBlob)
              || !(lib.hasInfix "id_ed25519" pipelineBlob)
              || !(lib.hasInfix "BatchMode=yes" pipelineBlob)
              || !(lib.hasInfix "IdentitiesOnly=yes" pipelineBlob)
              || !(lib.hasInfix "--store /mnt/hdd/projects/server/vendor/nix-store" pipelineBlob)
              || !(lib.hasInfix "store sign" pipelineBlob)
              || !(lib.hasInfix "ssh-ng://root@surmount-1?remote-store=" pipelineBlob)
              || !(lib.hasInfix "deploy-copy-rehearsal" pipelineBlob)
              || !(lib.hasInfix "--to daemon" pipelineBlob)
              || !(lib.hasInfix "--remote-build" pipelineBlob)
              || !(lib.hasInfix "extra-trusted-public-keys" pipelineBlob)
              || !(lib.hasInfix ''"$deploy_bin/bin/deploy"'' pipelineBlob)
              || lib.hasInfix ''copy --to ssh://root@surmount-1 "$deploy_bin"'' pipelineBlob
              || lib.hasInfix ''"$target" -- "$deploy_bin/bin/deploy"'' pipelineBlob
              || lib.hasInfix "run .#deploy-rs-switch" pipelineBlob
              || lib.hasInfix "path:/mnt/hdd/projects/server" pipelineBlob
              || lib.hasInfix "/root/keys" pipelineBlob
              || lib.hasInfix ".grok-scratch" pipelineBlob
              || lib.hasInfix "vendor-deploy-dry-run-systemd.sh" pipelineBlob
              || lib.hasInfix "script/vendor-deploy.sh" pipelineBlob
            then
              "recipe ${h.name} must be the four-step helper, not /root/keys, not grok-scratch, not a leftover vendor switcher"
            else if lib.hasInfix "nix run .#" pipelineBlob then
              "recipe ${h.name} must not be a laptop nix run"
            else
              null;
          copyRehearsalProblem =
            if
              !(lib.hasInfix "ssh" cmd)
              || !(lib.hasInfix "IdentityFile=" cmd)
              || !(lib.hasInfix "id_ed25519" cmd)
              || !(lib.hasInfix "BatchMode=yes" cmd)
              || !(lib.hasInfix "IdentitiesOnly=yes" cmd)
              || !(lib.hasInfix "path-info --stdin" cmd)
              || !(lib.hasInfix "--store /mnt/hdd/projects/server/vendor/nix-store" cmd)
              || !(lib.hasInfix "toplevel" cmd)
              || lib.hasInfix "nix run" cmd
              || lib.hasInfix "deploy-rs-switch" cmd
              || lib.hasInfix "nsenter" cmd
            then
              "recipe deploy-copy-rehearsal must be thin SSH with path-info --stdin, vendor --store, and toplevel, not nix run, not deploy-rs-switch, not nsenter: ${cmd}"
            else
              null;
          bodyProblem =
            if body.cmds == [ ] then
              if h.deps == "" then "recipe ${h.name} has an empty body" else null
            else if !(builtins.elem h.name pipelineRecipes) && builtins.length body.cmds != 1 then
              "recipe ${h.name} has ${toString (builtins.length body.cmds)} command lines"
            else if builtins.elem h.name thinSshRecipes then
              thinSshProblem
            else if builtins.elem h.name pipelineRecipes then
              pipelineProblem
            else if builtins.elem h.name copyRehearsalRecipes then
              copyRehearsalProblem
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
    ++ (
      if lib.hasInfix "/home/hunter" just then
        [ "justfile must not hardcode /home/hunter" ]
      else
        [ ]
    )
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
      if lib.hasInfix "nix run .#deploy -- \"$@\"" just then
        [ "just deploy must not be a laptop nix run of .#deploy" ]
      else
        [ ]
    )
    ++ (
      if lib.hasInfix "nix run .#deploy-dry-run -- \"$@\"" just then
        [ "just deploy-dry-run must not be a laptop nix run of .#deploy-dry-run" ]
      else
        [ ]
    )
    ++ (
      if lib.hasInfix "nix run .#deploy-copy-rehearsal -- \"$@\"" just then
        [ "just deploy-copy-rehearsal must not be a laptop nix run of .#deploy-copy-rehearsal" ]
      else
        [ ]
    )
    ++ (
      if builtins.pathExists ../script/vendor-deploy.sh then
        [ "naive script/vendor-deploy.sh must not be the product helper" ]
      else
        [ ]
    );

  problems = bodyProblems ++ headerProblem ++ appProblems ++ replaceProblems ++ fileProblems;
in
{
  ok =
    if problems == [ ] then
      "just-recipe-bodies-ok"
    else
      throw "just-recipe-bodies:\n${lib.concatStringsSep "\n" problems}";
}
