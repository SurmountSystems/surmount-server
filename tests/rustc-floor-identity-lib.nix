# Pure Nix store-path identity for floor dest-evals.
# Exact `/nix/store/<hash>-<name>`, or prefix/equal of an allowed pin.
# Pass/fail does not parse version strings. Not bash-in-nix.
rec {
  storePrefix = "/nix/store/";
  hashLen = 32;
  nameChars = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789+-._?=";

  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;

  afterFirst =
    marker: text:
    let
      parts = builtins.split marker text;
    in
    if builtins.length parts >= 3 && builtins.isString (builtins.elemAt parts 2) then
      builtins.elemAt parts 2
    else
      "";

  beforeFirst =
    marker: text:
    let
      parts = builtins.split marker text;
    in
    if builtins.length parts >= 1 && builtins.isString (builtins.head parts) then
      builtins.head parts
    else
      "";

  hasPrefix = pre: s: builtins.substring 0 (builtins.stringLength pre) s == pre;

  isNameChar = c: hasInfix c nameChars;

  takeName =
    s: start:
    let
      len = builtins.stringLength s;
      go =
        i:
        if i >= len then
          i
        else if isNameChar (builtins.substring i 1 s) then
          go (i + 1)
        else
          i;
    in
    go start;

  storePathsIn =
    text:
    let
      parts = builtins.filter builtins.isString (builtins.split storePrefix text);
      rest = if builtins.length parts <= 1 then [ ] else builtins.tail parts;
      parse =
        chunk:
        let
          hash = builtins.substring 0 hashLen chunk;
          dash = builtins.substring hashLen 1 chunk;
          after = builtins.substring (hashLen + 1) (builtins.stringLength chunk) chunk;
          nameEnd = takeName after 0;
          name = builtins.substring 0 nameEnd after;
        in
        if builtins.stringLength chunk > hashLen && dash == "-" && nameEnd > 0 then
          storePrefix + hash + "-" + name
        else
          null;
    in
    builtins.filter (p: p != null) (builtins.map parse rest);

  startsDigit = s: s != "" && builtins.match "[0-9].*" s != null;

  # Mirror of TOOL_PREFIXES in the floor ELF, longest prefix first. A
  # trailing .drv is stripped so build-time .drv graph names classify too.
  toolPrefixes = [
    {
      prefix = "auditable-cargo-bootstrap-";
      tool = "auditable-cargo";
    }
    {
      prefix = "rustc-bootstrap-wrapper-";
      tool = "rustc-wrapper";
    }
    {
      prefix = "auditable-cargo-";
      tool = "auditable-cargo";
    }
    {
      prefix = "rustc-bootstrap-";
      tool = "rustc";
    }
    {
      prefix = "cargo-bootstrap-";
      tool = "cargo";
    }
    {
      prefix = "rustc-wrapper-";
      tool = "rustc-wrapper";
    }
    {
      prefix = "rustfmt-";
      tool = "rustfmt";
    }
    {
      prefix = "clippy-";
      tool = "clippy";
    }
    {
      prefix = "rustc-";
      tool = "rustc";
    }
    {
      prefix = "cargo-";
      tool = "cargo";
    }
  ];

  stripDrv =
    name:
    let
      len = builtins.stringLength name;
    in
    if len > 4 && builtins.substring (len - 4) 4 name == ".drv" then
      builtins.substring 0 (len - 4) name
    else
      name;

  classify =
    rawName:
    let
      name = stripDrv rawName;
      matches = builtins.filter (
        e:
        hasPrefix e.prefix name
        && startsDigit (
          builtins.substring (builtins.stringLength e.prefix) (builtins.stringLength name) name
        )
      ) toolPrefixes;
    in
    if matches == [ ] then null else (builtins.head matches).tool;

  basename =
    path:
    let
      rest = builtins.substring (builtins.stringLength storePrefix) (builtins.stringLength path) path;
      nameStart = hashLen + 1;
    in
    if builtins.stringLength rest > nameStart then
      builtins.substring nameStart (builtins.stringLength rest - nameStart) rest
    else
      "";

  isAllowed =
    path: allowedSet:
    builtins.any (
      pin: path == pin || hasPrefix (pin + "/") path || hasPrefix (path + "/") pin
    ) allowedSet;

  classifiedViolations =
    listingText: allowedText:
    let
      allowedSet = storePathsIn allowedText;
      paths = storePathsIn listingText;
    in
    builtins.filter (p: classify (basename p) != null && !(isAllowed p allowedSet)) paths;
}
