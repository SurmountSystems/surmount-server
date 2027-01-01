# Fail closed unless the mail-vps deploy-rs profile asks for rollback,
# its activate path is a derivation, and leftover vendor wrap execs
# deploy-rs. just deploy and just deploy-dry-run run the shared Rust
# pipeline (crates/surmount-deploy-host/src/deploy_pipeline.rs), not
# leftover vendor run .#deploy-rs-switch. A missing flag throws. Refuses
# check-jsonschema and deployChecks.
#
#   nix-instantiate --eval --strict --builders '' tests/deploy-rs-rollback.nix
#
# The flake check calls this file with { lib, deploy }. That call runs
# the same source checks plus the evaluated node. Standalone eval does
# not build deploy-rs and does not activate a profile.
let
  nodeText = builtins.readFile ../nix/deploy-node.nix;
  # Split the node file per deploy-rs node so each node's rollback flags
  # are counted on their own (mail-vps and surmount-2, two flags each).
  nodeParts = builtins.filter builtins.isString (builtins.split "\n  nodes\." ("\n" + nodeText));
  nodeBlock =
    name:
    builtins.concatStringsSep "\n" (
      builtins.filter (
        part: builtins.substring 0 (builtins.stringLength name + 3) part == name + " = "
      ) nodeParts
    );
  mailNodeText = nodeBlock "mail-vps";
  s2NodeText = nodeBlock "surmount-2";
  appText = builtins.readFile ../nix/deploy-app.nix;
  appsText = builtins.readFile ../nix/just-recipe-apps.nix;
  flakeText = builtins.readFile ../flake.nix;
  justText = builtins.readFile ../justfile;
  # Production half of deploy_pipeline.rs (before the unit tests).
  pipelineCmd = builtins.head (
    builtins.split "#[[]cfg[(]test[)][]]" (
      builtins.readFile ../crates/surmount-deploy-host/src/deploy_pipeline.rs
    )
  );
  runPipeline = builtins.elemAt (builtins.split "pub fn run_pipeline[(]" pipelineCmd) 2;
  # Literal infix on large text (no regex).
  textHas = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;

  splitLines = text: builtins.filter builtins.isString (builtins.split "\n" text);

  # Line match, not a per-character walk. flake.nix is too long for that walk.
  escapeRegex =
    needle:
    let
      nlen = builtins.stringLength needle;
      special = [
        "."
        "*"
        "+"
        "?"
        "["
        "]"
        "("
        ")"
        "{"
        "}"
        "|"
        "^"
        "$"
        "\\"
      ];
      go =
        i:
        if i >= nlen then
          ""
        else
          let
            c = builtins.substring i 1 needle;
            esc = if builtins.elem c special then "\\${c}" else c;
          in
          esc + go (i + 1);
    in
    go 0;

  lineHas = needle: line: builtins.match (".*" + escapeRegex needle + ".*") line != null;

  hasInfix = needle: text: builtins.any (lineHas needle) (splitLines text);

  countInfix = needle: text: builtins.length (builtins.filter (lineHas needle) (splitLines text));

  hasLine = needle: builtins.any (line: line == needle) (splitLines justText);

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
            if line == header then take true acc rest' else take false acc rest'
          else if line == "" || first == " " || first == "\t" then
            take true (acc ++ [ line ]) rest'
          else
            acc;
    in
    builtins.concatStringsSep "\n" (take false [ ] lines);

  indexOf =
    needle: hay:
    let
      parts = builtins.split (escapeRegex needle) hay;
    in
    if builtins.length parts == 1 then null else builtins.stringLength (builtins.elemAt parts 0);

  deployBody = recipeBody justText "deploy *args:";
  dryBody = recipeBody justText "deploy-dry-run *args:";
  vendorStore = "/mnt/hdd/projects/server/vendor/nix-store";
  sshNgSignStore = "ssh-ng://{}?remote-store={VENDOR_STORE}";
  activatable = "deploy.nodes.mail-vps.profiles.system.path";
  iBuild = indexOf "vendor_build(exec, t)?" runPipeline;
  iRehearse = indexOf "copy_rehearsal(" runPipeline;
  iSign = indexOf "store sign" runPipeline;
  iDaemon = indexOf "--to daemon" runPipeline;
  iRemote = indexOf "deploy_rs_args(mode" runPipeline;

  sourceProblems =
    if hasInfix "check-jsonschema" nodeText || hasInfix "deployChecks" nodeText then
      "nix/deploy-node.nix must not reference check-jsonschema or deployChecks"
    else if hasInfix "check-jsonschema" appText || hasInfix "deployChecks" appText then
      "nix/deploy-app.nix must not reference check-jsonschema or deployChecks"
    else if hasInfix "surmount-deploy-host" appText then
      "nix/deploy-app.nix must not exec surmount-deploy-host"
    else if
      countInfix "autoRollback = true" mailNodeText != 2
      || countInfix "autoRollback = true" s2NodeText != 2
      || countInfix "autoRollback = false" nodeText != 0
    then
      "nodes.mail-vps and profiles.system autoRollback must both be true"
    else if
      countInfix "magicRollback = true" mailNodeText != 2
      || countInfix "magicRollback = true" s2NodeText != 2
      || countInfix "magicRollback = false" nodeText != 0
    then
      "nodes.mail-vps and profiles.system magicRollback must both be true"
    else if countInfix ''tempPath = "/run/deploy-rs"'' mailNodeText != 1 then
      "nodes.mail-vps must set tempPath = \"/run/deploy-rs\" once"
    else if countInfix ''tempPath = "/run/deploy-rs"'' s2NodeText != 1 then
      "nodes.surmount-2 must set tempPath = \"/run/deploy-rs\" once"
    else if !hasInfix "nodes.mail-vps" nodeText then
      "deploy.nodes.mail-vps is absent"
    else if !hasInfix ''hostname = "surmount-1"'' nodeText then
      "nodes.mail-vps.hostname must be surmount-1"
    else if !hasInfix ''sshUser = "root"'' nodeText then
      "nodes.mail-vps.sshUser must be root"
    else if !hasInfix "deploy-rs.lib.x86_64-linux.activate.nixos" nodeText then
      "profiles.system.path must use deploy-rs.lib.x86_64-linux.activate.nixos"
    else if !hasInfix "deploy-rs.packages." appText then
      "deploy app does not reference deploy-rs"
    else if !hasInfix "/bin/deploy" appText then
      "deploy app does not exec the deploy-rs deploy binary"
    else if
      !hasInfix ''nodeArg = "path:'' appText
      || !hasInfix ''#mail-vps";'' appText
      || !hasInfix ''stagingDir = "/root/surmount-path-flake"'' appText
    then
      "deploy app must select node mail-vps from the path: flake staging directory /root/surmount-path-flake (git+file: drops host-local)"
    else if
      hasInfix ''nodeArg = ".#mail-vps"'' appText
      || hasInfix ''nodeArg = "git+file:'' appText
      || hasInfix ''nodeArg = "path:/mnt/hdd/projects/server'' appText
      || hasInfix "'path:/mnt/hdd/projects/server" appText
    then
      "deploy app must not evaluate a git+file: or path: flake of the vendor checkout"
    else if !hasInfix "exec " appText then
      "deploy app does not exec deploy-rs"
    else if !hasInfix "--skip-checks" appText then
      "deploy app does not pass --skip-checks"
    else if !hasInfix "--dry-activate" appText then
      "deploy-app.nix must map approved inner --dry-run to deploy-rs --dry-activate"
    else if hasInfix "deploy = import ./nix/deploy-app.nix" flakeText then
      "horizon apps.deploy must not interpolate nix/deploy-app.nix"
    else if !hasInfix "deploy-rs-switch = import ./nix/deploy-app.nix" flakeText then
      "leftover vendor tool flake apps.deploy-rs-switch must import nix/deploy-app.nix; not just deploy inner"
    else if textHas "deploy-dry-run-horizon.nix" flakeText then
      "flake.nix must not override apps.deploy or apps.deploy-dry-run with the deleted shell driver"
    else if !hasInfix ''"deploy"'' appsText then
      "nix run .#deploy must be the surmount-deploy-host recipe app (deploy_pipeline.rs)"
    else if !hasInfix ''"deploy-dry-run"'' appsText then
      "deploy-dry-run left the surmount-deploy-host app farm"
    else if !hasLine "deploy *args:" then
      "just deploy recipe is missing"
    else if !hasLine "deploy-dry-run *args:" then
      "just deploy-dry-run recipe is missing"
    else if textHas "_deploy-pipeline" justText then
      "justfile must not keep the bash _deploy-pipeline"
    else if commandLinesOf deployBody != "    nix run --builders '' .#deploy -- \"$@\"" then
      "just deploy must be one nix run --builders '' .#deploy line"
    else if commandLinesOf dryBody != "    nix run --builders '' .#deploy-dry-run -- \"$@\"" then
      "just deploy-dry-run must be one nix run --builders '' .#deploy-dry-run line"
    else if
      !textHas "if mode == DeployMode::DryRun {\n        args.push(\"--dry-activate\".to_string());" pipelineCmd
    then
      "the dry run must differ from deploy only in deploy-rs --dry-activate"
    else if textHas "run .#deploy-rs-switch" pipelineCmd then
      "just deploy inner must not be leftover vendor run .#deploy-rs-switch"
    else if !textHas activatable pipelineCmd then
      "just deploy must vendor-store build deploy.nodes.mail-vps.profiles.system.path"
    else if !textHas ("--store " + vendorStore) pipelineCmd then
      "just deploy must use vendor --store"
    else if !textHas "copy_rehearsal(exec, t, VENDOR_STORE, &activatable)?" pipelineCmd then
      "just deploy must run the copy rehearsal before --to daemon"
    else if !textHas "store sign" pipelineCmd || !textHas sshNgSignStore pipelineCmd then
      "just deploy must nix store sign via ssh-ng://HOST?remote-store=vendor"
    else if !textHas "SURMOUNT_BUILDER_SECRET_KEY_FILE" pipelineCmd then
      "just deploy must sign with the builder key file (SURMOUNT_BUILDER_SECRET_KEY_FILE override)"
    else if !textHas "--to daemon" pipelineCmd then
      "just deploy must --to daemon before horizon deploy-rs"
    else if !textHas "\"--skip-checks\"" pipelineCmd || !textHas "\"--remote-build\"" pipelineCmd then
      "just deploy must run horizon deploy-rs --skip-checks --remote-build"
    else if !textHas "IdentityFile" pipelineCmd then
      "just deploy occupancy IdentityFile lives on horizon"
    else if textHas "ForwardAgent" pipelineCmd then
      "just deploy must not use ForwardAgent"
    else if textHas "/root/keys" pipelineCmd then
      "sign is on horizon, not /root/keys"
    else if textHas "require-sigs" pipelineCmd then
      "do not set require-sigs false"
    else if textHas "path:/mnt/hdd/projects/server" pipelineCmd then
      "forbidden vendor checkout flake ref path:/mnt/hdd/projects/server"
    else if
      iBuild == null
      || iRehearse == null
      || iSign == null
      || iDaemon == null
      || iRemote == null
      || !(iBuild < iRehearse && iRehearse < iSign && iSign < iDaemon && iDaemon < iRemote)
    then
      "just deploy order must be vendor-store build, rehearsal, ssh-ng store sign, --to daemon, then deploy-rs"
    else if
      hasInfix ".grok-scratch" justText
      || hasInfix "vendor-deploy-dry-run-systemd.sh" justText
      || hasInfix "script/vendor-deploy.sh" justText
    then
      "just deploy must not call grok-scratch or script/vendor-deploy.sh"
    else if builtins.pathExists ../script/vendor-deploy.sh then
      "naive script/vendor-deploy.sh must not be the product helper"
    else if !(builtins.pathExists ../nix/patches/deploy-rs-reactivate-fallback.patch) then
      "missing nix/patches/deploy-rs-reactivate-fallback.patch"
    else if
      let
        patchText = builtins.readFile ../nix/patches/deploy-rs-reactivate-fallback.patch;
      in
      !hasInfix "switch-to-configuration" patchText || !hasInfix "deploy-rs-activate" patchText
    then
      "patch must run deploy-rs-activate if present, else switch-to-configuration"
    else if !hasInfix "deploy-rs-reactivate-fallback.patch" flakeText then
      "flake.nix must apply nix/patches/deploy-rs-reactivate-fallback.patch"
    else if !hasInfix "deployRs = patched.packages" flakeText then
      "mail-vm-test must pass deployRs = patched.packages.\${system}.deploy-rs"
    else if !hasInfix "deploy-rs = patched.packages" flakeText then
      "packages must export patched.packages.\${system}.deploy-rs as deploy-rs"
    else if !hasInfix "deploy-rs = patched;" flakeText then
      "deploy-node must receive the patched deploy-rs attr"
    else if textHas "github:serokell/deploy-rs/" pipelineCmd then
      "horizon must not realize github:serokell/deploy-rs; use the staged path flake"
    else if !textHas "format!(\"path:{stage_s}#packages.{nix_system}.deploy-rs\")" pipelineCmd then
      "horizon must realize patched deploy-rs from path:{stage}#packages.{system}.deploy-rs"
    else
      null;

  tokens = [
    "deploy-rs-rollback-ok"
    "deploy-app-references-deploy-rs"
    "deploy-dry-run-realizes-deploy-rs-vendor"
  ];

  textOk = if sourceProblems == null then tokens else throw ("deploy-rs-rollback: " + sourceProblems);

  structural =
    { lib, deploy }:
    let
      node = deploy.nodes.mail-vps or (throw "deploy.nodes.mail-vps is absent");
      profile = node.profiles.system or (throw "profiles.system is absent");
      magicRollback =
        if profile ? magicRollback then
          profile.magicRollback
        else
          throw "profiles.system.magicRollback is absent";
      autoRollback =
        if profile ? autoRollback then
          profile.autoRollback
        else
          throw "profiles.system.autoRollback is absent";
      path = if profile ? path then profile.path else throw "profiles.system.path is absent";
      nodeMagic =
        if node ? magicRollback then node.magicRollback else throw "nodes.mail-vps.magicRollback is absent";
      nodeAuto =
        if node ? autoRollback then node.autoRollback else throw "nodes.mail-vps.autoRollback is absent";
      # Node tempPath only. Do not force profiles.system.path.
      nodeTemp = if node ? tempPath then node.tempPath else throw "nodes.mail-vps.tempPath is absent";
      s2 = deploy.nodes.surmount-2 or (throw "deploy.nodes.surmount-2 is absent");
      s2Temp = if s2 ? tempPath then s2.tempPath else throw "nodes.surmount-2.tempPath is absent";
    in
    if magicRollback != true then
      throw "profiles.system.magicRollback must be true"
    else if autoRollback != true then
      throw "profiles.system.autoRollback must be true"
    else if nodeMagic != true then
      throw "nodes.mail-vps.magicRollback must be true"
    else if nodeAuto != true then
      throw "nodes.mail-vps.autoRollback must be true"
    else if nodeTemp != "/run/deploy-rs" then
      throw "nodes.mail-vps.tempPath must be /run/deploy-rs"
    else if s2Temp != "/run/deploy-rs" then
      throw "nodes.surmount-2.tempPath must be /run/deploy-rs"
    else if node.hostname or "" != "surmount-1" then
      throw "nodes.mail-vps.hostname must be surmount-1"
    else if node.sshUser or "" != "root" then
      throw "nodes.mail-vps.sshUser must be root"
    else if profile.user or "" != "root" then
      throw "profiles.system.user must be root"
    else if !(lib.isDerivation path) then
      throw "profiles.system.path must be a derivation"
    else
      textOk;
in
{
  ok = textOk;
  __functor = self: args: {
    ok = structural args;
  };
}
