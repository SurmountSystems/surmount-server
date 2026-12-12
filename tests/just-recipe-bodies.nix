# Contract: every just recipe is one nix run line, or a dependency list,
# except _deploy-pipeline (four-step helper), deploy and deploy-dry-run
# (call that helper; only --dry-run differs). A laptop nix run of
# deploy or deploy-dry-run fails this file. deploy-copy-rehearsal is one
# nix run line onto apps.deploy-copy-rehearsal (nix/deploy-copy-rehearsal.nix,
# mkPkgsBare writeShellApplication, host parameter, jq over
# path-info --json --json-format 2). Occupancy serialized: do not overlap
# vendor --store clients.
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
  rehearsalApp = builtins.readFile ../nix/deploy-copy-rehearsal.nix;
  rehearsalScript = builtins.readFile ../nix/deploy-copy-rehearsal.sh;
  horizonHelper = builtins.readFile ../nix/deploy-dry-run-horizon.nix;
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
              || !(lib.hasInfix "just deploy-copy-rehearsal --host \"\${target#root@}\" \"$activatable\"" pipelineBlob)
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
          bodyProblem =
            if body.cmds == [ ] then
              if h.deps == "" then "recipe ${h.name} has an empty body" else null
            else if !(builtins.elem h.name pipelineRecipes) && builtins.length body.cmds != 1 then
              "recipe ${h.name} has ${toString (builtins.length body.cmds)} command lines"
            else if builtins.elem h.name thinSshRecipes then
              thinSshProblem
            else if builtins.elem h.name pipelineRecipes then
              pipelineProblem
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
    ++ rehearsalProblems
    ++ (
      if builtins.pathExists ../script/vendor-deploy.sh then
        [ "naive script/vendor-deploy.sh must not be the product helper" ]
      else
        [ ]
    );

  # apps.deploy-copy-rehearsal: mkPkgsBare writeShellApplication (no crane,
  # no surmount-deploy-host, no unsigned vendor cargo on the laptop store),
  # host parameter, jq over live path-info --json --json-format 2.
  need = hay: needle: msg: lib.optional (!(lib.hasInfix needle hay)) msg;
  forbid = hay: needle: msg: lib.optional (lib.hasInfix needle hay) msg;
  rehearsalProblems =
    need flake ''
      deploy-copy-rehearsal = import ./nix/deploy-copy-rehearsal.nix {
                  pkgs = mkPkgsBare system;'' "flake.nix apps.deploy-copy-rehearsal must import nix/deploy-copy-rehearsal.nix with mkPkgsBare"
    ++ forbid apps "\"deploy-copy-rehearsal\"" "deploy-copy-rehearsal must not be a surmount-deploy-host recipe app (crane on the laptop store)"
    ++ need rehearsalApp "pkgs.writeShellApplication" "deploy-copy-rehearsal app must be a writeShellApplication (shellcheck)"
    ++ need rehearsalApp "builtins.readFile ./deploy-copy-rehearsal.sh" "deploy-copy-rehearsal app body must be nix/deploy-copy-rehearsal.sh"
    ++ need rehearsalApp "pkgs.jq" "deploy-copy-rehearsal app must put jq on PATH"
    ++ forbid rehearsalApp "crane" "deploy-copy-rehearsal app must not use crane"
    ++ forbid rehearsalApp "surmount-deploy-host" "deploy-copy-rehearsal app must not reference surmount-deploy-host"
    ++ forbid rehearsalApp "pkgs.openssh" "deploy-copy-rehearsal app must use the caller's ssh"
    ++ forbid rehearsalApp "self." "deploy-copy-rehearsal app must not reference self"
    ++ need rehearsalScript "host=surmount-1" "deploy-copy-rehearsal default host must be surmount-1"
    ++ need rehearsalScript "--host)" "deploy-copy-rehearsal must take --host"
    ++ need rehearsalScript "\"root@$host\"" "deploy-copy-rehearsal must ssh to root@$host"
    ++ forbid rehearsalScript "root@surmount-1" "deploy-copy-rehearsal must not hardcode root@surmount-1"
    ++ need rehearsalScript "vendor_store=/mnt/hdd/projects/server/vendor/nix-store" "deploy-copy-rehearsal default vendor store drifted"
    ++ need rehearsalScript "--store $(printf '%q' \"$vendor_store\") path-info -r" "deploy-copy-rehearsal must list the closure from the vendor --store"
    ++ need rehearsalScript "path-info --stdin --json --json-format 2" "deploy-copy-rehearsal must read live path-info --stdin --json --json-format 2"
    ++ need rehearsalScript ".version == 2" "deploy-copy-rehearsal must reject non --json-format 2 output"
    ++ need rehearsalScript "jq -r --arg vendor" "deploy-copy-rehearsal must parse path-info JSON with jq"
    ++ forbid rehearsalScript "grep" "deploy-copy-rehearsal must not grep JSON"
    ++ need rehearsalScript "IdentityFile=\"$ssh_key\"" "deploy-copy-rehearsal must pass IdentityFile"
    ++ need rehearsalScript "SURMOUNT_SSH_KEY:-$HOME/.ssh/id_ed25519" "deploy-copy-rehearsal key must default to HOME/.ssh/id_ed25519"
    ++ need rehearsalScript "BatchMode=yes" "deploy-copy-rehearsal must use BatchMode=yes"
    ++ need rehearsalScript "IdentitiesOnly=yes" "deploy-copy-rehearsal must use IdentitiesOnly=yes"
    ++ need rehearsalScript "/nix/store/*) ;;" "deploy-copy-rehearsal must require a /nix/store toplevel"
    ++ need rehearsalScript "already-present: " "deploy-copy-rehearsal must print already-present"
    ++ need rehearsalScript "would-copy: " "deploy-copy-rehearsal must print would-copy"
    ++ forbid rehearsalScript "nix copy" "deploy-copy-rehearsal must not copy"
    ++ forbid rehearsalScript "ForwardAgent" "deploy-copy-rehearsal must not forward the agent"
    ++ forbid rehearsalScript "nsenter" "deploy-copy-rehearsal must not nsenter"
    ++ forbid rehearsalScript "deploy-rs-switch" "deploy-copy-rehearsal must not call deploy-rs-switch"
    ++ forbid rehearsalScript "switch-to-configuration" "deploy-copy-rehearsal must not switch"
    ++ forbid rehearsalScript "/home/hunter" "deploy-copy-rehearsal must not hardcode /home/hunter"
    ++ need horizonHelper "just deploy-copy-rehearsal --host \"''\${target#root@}\" \"$activatable\"" "horizon helper must pass --host from target to deploy-copy-rehearsal";

  problems = bodyProblems ++ headerProblem ++ appProblems ++ replaceProblems ++ fileProblems;
in
{
  ok =
    if problems == [ ] then
      "just-recipe-bodies-ok"
    else
      throw "just-recipe-bodies:\n${lib.concatStringsSep "\n" problems}";
}
