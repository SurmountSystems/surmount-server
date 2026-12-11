# Inner Nix 2.36.0 pin is not vendor Determinate 3.24.2.
# Eval-only. Imports the shipped pin. Reads the wrap and recipe sources.
# Does not build the mail host and does not call getFlake.
#
#   nix-instantiate --eval --strict --builders '' tests/mail-host-inner-nix.nix
#
# just deploy inner is the 4-step pipeline, not leftover vendor
# run .#deploy-rs-switch.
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

  containsIn =
    needle: hay: builtins.length (builtins.split (escapeRegex needle) hay) > 1;

  splitLines = text: builtins.filter builtins.isString (builtins.split "\n" text);

  startsComment =
    line:
    let
      t = builtins.head (
        builtins.match "[[:space:]]*(.*)" line ++ [ line ]
      );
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
      parts = builtins.split (escapeRegex needle) hay;
    in
    if builtins.length parts == 1 then
      null
    else
      builtins.stringLength (builtins.elemAt parts 0);

  pin = import ../nix/packages/mail-host-nix-pin.nix;
  wrap = builtins.readFile ../nix/packages/surmount-deploy-host.nix;
  deployHostNix = builtins.readFile ../nix/packages/deploy-host-nix.nix;
  rustPin = builtins.readFile ../crates/surmount-deploy-host/src/mail_host_nix_pin.rs;
  toolPath = builtins.readFile ../crates/surmount-deploy-host/src/tool_path.rs;
  recipes = builtins.readFile ../nix/just-recipe-apps.nix;
  justfile = builtins.readFile ../justfile;
  pipeline = recipeBody justfile "_deploy-pipeline extra_deploy_flag *args:";
  pipelineCmd = commandLinesOf pipeline;
  deployRecipe = recipeBody justfile "deploy *args:";
  dryRecipe = recipeBody justfile "deploy-dry-run *args:";
  vendorStore = "/mnt/hdd/projects/server/vendor/nix-store";
  sshNgSignStore = "ssh-ng://root@surmount-1?remote-store=" + vendorStore;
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

  literalSurmountNix = "--set SURMOUNT_NIX $" + "{pin.nix}";

  iBuild = indexOf activatable pipelineCmd;
  iRehearse = indexOf "deploy-copy-rehearsal" pipelineCmd;
  iSign = indexOf "store sign" pipelineCmd;
  iDaemon = indexOf "--to daemon" pipelineCmd;
  iRemote = indexOf "--remote-build" pipelineCmd;
in
assert builtins.isString pin.storeDir;
assert builtins.isString pin.nix;
assert hasInfix "-nix-2.36.0" pin.storeDir;
assert pin.nix == (pin.storeDir + "/bin/nix");
assert !(hasInfix "determinate" pin.storeDir);
assert !(hasInfix "8aks5953ia2xq173x9mbplnahbzlmxdn" pin.nix);
assert rustStoreDir == pin.storeDir;
assert hasInfix "mail-host-nix-pin.nix" wrap;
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
assert hasInfix "mail-host-nix-pin.nix" deployHostNix;
assert hasInfix "2.36.0" deployHostNix;
assert !(hasInfix "8aks5953ia2xq173x9mbplnahbzlmxdn" wrap);
assert !(hasInfix "8aks5953ia2xq173x9mbplnahbzlmxdn" deployHostNix);
assert hasInfix "pinned_nix_executable" toolPath;
assert hasInfix "is_determinate_nix_path" toolPath;
assert hasInfix "\"deploy-dry-run\"" recipes;
assert hasInfix "surmount-deploy-host" recipes;
assert hasInfix "/bin/surmount-deploy-host" recipes;
assert !(hasInfix "/bin/deploy-rs" recipes);
assert !(containsIn "nix run .#deploy-dry-run -- \"$@\"" justfile);
assert !(containsIn "nix run .#deploy -- \"$@\"" justfile);
assert pipeline != "" || throw "_deploy-pipeline extra_deploy_flag *args: is missing";
assert
  containsIn "_deploy-pipeline" deployRecipe
  || throw "just deploy must call _deploy-pipeline";
assert
  containsIn "_deploy-pipeline" dryRecipe
  || throw "just deploy-dry-run must call _deploy-pipeline";
assert
  containsIn "--dry-run" dryRecipe
  || throw "just deploy-dry-run must pass --dry-run into _deploy-pipeline";
assert
  !(containsIn "--dry-run" deployRecipe)
  || throw "just deploy must not pass --dry-run into _deploy-pipeline";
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
  containsIn "deploy-copy-rehearsal" pipelineCmd
  || throw "just deploy step 2 must run deploy-copy-rehearsal before --to daemon";
assert
  containsIn "store sign" pipelineCmd && containsIn sshNgSignStore pipelineCmd
  || throw "just deploy step 3 must nix store sign via ssh-ng://root@surmount-1?remote-store=vendor";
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
assert
  !(containsIn "ForwardAgent" pipelineCmd)
  || throw "just deploy must not use ForwardAgent";
assert
  !(containsIn "/root/keys" pipelineCmd)
  || throw "sign is on horizon, not /root/keys";
assert
  !(containsIn "require-sigs" pipelineCmd)
  || throw "do not set require-sigs false";
assert
  !(containsIn "path:/mnt/hdd/projects/server" pipelineCmd)
  || throw "forbidden vendor checkout flake ref path:/mnt/hdd/projects/server";
assert
  iBuild != null
  && iRehearse != null
  && iSign != null
  && iDaemon != null
  && iRemote != null
  && iBuild < iRehearse
  && iRehearse < iSign
  && iSign < iDaemon
  && iDaemon < iRemote
  || throw "just deploy 4-step order must be vendor-store build, rehearsal, ssh-ng store sign, --to daemon, then --remote-build";
assert !(containsIn ".grok-scratch" justfile);
assert !(containsIn "vendor-deploy-dry-run-systemd.sh" justfile);
assert !(containsIn "script/vendor-deploy.sh" justfile);
assert !(builtins.pathExists ../script/vendor-deploy.sh);
assert containsIn "IdentityFile" justfile;
{
  ok = "inner-nix-pinned-not-determinate";
  inherit (pin) nix storeDir;
}
