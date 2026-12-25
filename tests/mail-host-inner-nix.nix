# Inner Nix 2.36.0 pin is not vendor Determinate 3.24.2.
# Eval-only. Imports the shipped pin. Reads the wrap and recipe sources.
# Does not build the mail host and does not call getFlake.
#
#   nix-instantiate --eval --strict --builders '' tests/mail-host-inner-nix.nix
#
# just deploy and just deploy-dry-run are one nix run --builders '' line
# onto the shared Rust pipeline (crates/surmount-deploy-host/src/
# deploy_pipeline.rs), not leftover vendor run .#deploy-rs-switch.
let
  escapeRegex =
    s:
    builtins.replaceStrings
      [
        "\\"
        "("
        ")"
        "["
        "]"
        "{"
        "}"
        "^"
        "$"
        "."
        "*"
        "+"
        "?"
        "|"
      ]
      [
        "\\\\"
        "\\("
        "\\)"
        "\\["
        "\\]"
        "\\{"
        "\\}"
        "\\^"
        "\\$"
        "\\."
        "\\*"
        "\\+"
        "\\?"
        "\\|"
      ]
      s;

  hasInfix =
    needle: hay:
    let
      n = builtins.stringLength needle;
      h = builtins.stringLength hay;
      go =
        i:
        if i + n > h then
          false
        else if builtins.substring i n hay == needle then
          true
        else
          go (i + 1);
    in
    go 0;

  # Literal infix on large text (no regex, no per-character recursion).
  textHas = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;

  containsIn = needle: hay: builtins.length (builtins.split (escapeRegex needle) hay) > 1;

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

  pin = import ../nix/packages/mail-host-nix-pin.nix;
  wrap = builtins.readFile ../nix/packages/surmount-deploy-host.nix;
  deployHostNix = builtins.readFile ../nix/packages/deploy-host-nix.nix;
  rustPin = builtins.readFile ../crates/surmount-deploy-host/src/mail_host_nix_pin.rs;
  toolPath = builtins.readFile ../crates/surmount-deploy-host/src/tool_path.rs;
  recipes = builtins.readFile ../nix/just-recipe-apps.nix;
  justfile = builtins.readFile ../justfile;
  # Production half of deploy_pipeline.rs (before the unit tests).
  pipelineCmd = builtins.head (
    builtins.split "#[[]cfg[(]test[)][]]" (
      builtins.readFile ../crates/surmount-deploy-host/src/deploy_pipeline.rs
    )
  );
  # Body of run_pipeline, where step order is checked.
  runPipeline = builtins.elemAt (builtins.split "pub fn run_pipeline[(]" pipelineCmd) 2;
  deployRecipe = recipeBody justfile "deploy *args:";
  dryRecipe = recipeBody justfile "deploy-dry-run *args:";
  vendorStore = "/mnt/hdd/projects/server/vendor/nix-store";
  sshNgSignStore = "ssh-ng://{}?remote-store={VENDOR_STORE}";
  activatable = "deploy.nodes.mail-vps.profiles.system.path";

  rustStoreLines = builtins.filter (
    line:
    builtins.match "pub const STORE_DIR: &str = \"/nix/store/[0-9a-z]+-nix-2\\.36\\.0\";" line != null
  ) (splitLines rustPin);
  rustStoreDir =
    let
      line = builtins.head rustStoreLines;
      m = builtins.match "pub const STORE_DIR: &str = \"([^\"]+)\";" line;
    in
    if rustStoreLines == [ ] then
      throw "mail_host_nix_pin.rs STORE_DIR is not a nix-2.36.0 store path"
    else if builtins.length rustStoreLines != 1 then
      throw "mail_host_nix_pin.rs STORE_DIR matched more than once"
    else if m == null then
      throw "mail_host_nix_pin.rs STORE_DIR did not capture"
    else
      builtins.head m;

  literalSurmountNix = "--set SURMOUNT_NIX $" + "{deployHostNix}/bin/nix";

  iSync = indexOf "sync_vendor_checkout(" runPipeline;
  iBuild = indexOf "vendor_build(exec, t)?" runPipeline;
  iRehearse = indexOf "copy_rehearsal(" runPipeline;
  iSign = indexOf "store sign" runPipeline;
  iDaemon = indexOf "--to daemon" runPipeline;
  iRemote = indexOf "deploy_rs_args(mode" runPipeline;
in
assert builtins.isString pin.storeDir;
assert builtins.isString pin.nix;
assert hasInfix "-nix-2.36.0" pin.storeDir;
assert pin.nix == (pin.storeDir + "/bin/nix");
assert !(hasInfix "determinate" pin.storeDir);
assert !(hasInfix "8aks5953ia2xq173x9mbplnahbzlmxdn" pin.nix);
assert rustStoreDir == pin.storeDir;
assert !(hasInfix "mail-host-nix-pin.nix" wrap);
assert !(hasInfix "pin.storeDir" wrap);
assert hasInfix literalSurmountNix wrap;
assert hasInfix "pkgs.jq" wrap;
assert hasInfix "pkgs.gnutar" wrap;
assert hasInfix "pkgs.bash" wrap;
assert hasInfix "pkgs.coreutils" wrap;
assert hasInfix "pkgs.gnused" wrap;
assert hasInfix "pkgs.gnugrep" wrap;
assert hasInfix "pkgs.util-linux" wrap;
assert hasInfix "pkgs.systemd" wrap;
assert !(hasInfix "pkgs.openssh" wrap);
assert hasInfix "pkgs.nixVersions.nix_2_36" deployHostNix;
assert !(hasInfix "installPhase" deployHostNix);
assert hasInfix "2.36.0" deployHostNix;
assert !(hasInfix "8aks5953ia2xq173x9mbplnahbzlmxdn" wrap);
assert !(hasInfix "8aks5953ia2xq173x9mbplnahbzlmxdn" deployHostNix);
assert hasInfix "pinned_nix_executable" toolPath;
assert hasInfix "is_determinate_nix_path" toolPath;
assert hasInfix "\"deploy-dry-run\"" recipes;
assert hasInfix "surmount-deploy-host" recipes;
assert hasInfix "/bin/surmount-deploy-host" recipes;
assert !(hasInfix "/bin/deploy-rs" recipes);
assert hasInfix "\"deploy\"" recipes;
assert hasInfix "\"deploy-copy-rehearsal\"" recipes;
assert
  !(containsIn "_deploy-pipeline" justfile)
  || throw "justfile must not keep the bash _deploy-pipeline";
assert
  commandLinesOf deployRecipe == "    nix run --builders '' .#deploy -- \"$@\""
  || throw "just deploy must be one nix run --builders '' line";
assert
  commandLinesOf dryRecipe == "    nix run --builders '' .#deploy-dry-run -- \"$@\""
  || throw "just deploy-dry-run must be one nix run --builders '' line";
assert
  textHas "if mode == DeployMode::DryRun {" pipelineCmd
  && containsIn "args.push(\"--dry-activate\".to_string());" pipelineCmd
  || throw "the dry run must differ from deploy only in deploy-rs --dry-activate";
assert
  !(containsIn "run .#deploy-rs-switch" pipelineCmd)
  || throw "just deploy inner must not be leftover vendor run .#deploy-rs-switch";
assert
  containsIn activatable pipelineCmd
  || throw "just deploy step 1 must vendor-store build deploy.nodes.mail-vps.profiles.system.path";
assert
  containsIn ("--store " + vendorStore) pipelineCmd
  || throw "just deploy step 1 must use vendor --store";
assert
  containsIn "copy_rehearsal(exec, t, VENDOR_STORE, &activatable)?" pipelineCmd
  || throw "just deploy must run the copy rehearsal before --to daemon";
assert
  containsIn "store sign" pipelineCmd && textHas sshNgSignStore pipelineCmd
  || throw "just deploy must nix store sign via ssh-ng://HOST?remote-store=vendor";
assert
  containsIn "SURMOUNT_BUILDER_SECRET_KEY_FILE" pipelineCmd
  || throw "just deploy step 3 must sign with SURMOUNT_BUILDER_SECRET_KEY_FILE";
assert
  containsIn "NIX_SSHOPTS" pipelineCmd
  || throw "just deploy step 3 must use NIX_SSHOPTS for ssh-ng remote-store sign";
assert
  containsIn "--to daemon" pipelineCmd
  || throw "just deploy step 4 must --to daemon before horizon deploy-rs";
assert
  containsIn "--skip-checks" pipelineCmd && containsIn "--remote-build" pipelineCmd
  || throw "just deploy step 4 must run horizon deploy-rs --skip-checks --remote-build from the flake input";
assert
  containsIn "IdentityFile" pipelineCmd
  || throw "just deploy occupancy IdentityFile lives on horizon";
assert !(containsIn "ForwardAgent" pipelineCmd) || throw "just deploy must not use ForwardAgent";
assert !(containsIn "/root/keys" pipelineCmd) || throw "sign is on horizon, not /root/keys";
assert !(containsIn "require-sigs" pipelineCmd) || throw "do not set require-sigs false";
assert
  !(containsIn "path:/mnt/hdd/projects/server" pipelineCmd)
  || throw "forbidden vendor checkout flake ref path:/mnt/hdd/projects/server";
assert
  iSync != null
  && iBuild != null
  && iRehearse != null
  && iSign != null
  && iDaemon != null
  && iRemote != null
  && iSync < iBuild
  && iBuild < iRehearse
  && iRehearse < iSign
  && iSign < iDaemon
  && iDaemon < iRemote
  || throw "just deploy order must be vendor sync, vendor-store build, rehearsal, ssh-ng store sign, --to daemon, then deploy-rs";
assert !(containsIn ".grok-scratch" justfile);
assert !(containsIn "vendor-deploy-dry-run-systemd.sh" justfile);
assert !(containsIn "script/vendor-deploy.sh" justfile);
assert !(builtins.pathExists ../script/vendor-deploy.sh);
assert !(containsIn "/home/hunter" pipelineCmd);
{
  ok = "inner-nix-pinned-not-determinate";
  inherit (pin) nix storeDir;
}
