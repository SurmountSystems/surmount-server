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

  classify =
    name:
    if
      hasPrefix "rustc-wrapper-" name
      && startsDigit (builtins.substring 14 (builtins.stringLength name) name)
    then
      "rustc-wrapper"
    else if
      hasPrefix "rustc-" name && startsDigit (builtins.substring 6 (builtins.stringLength name) name)
    then
      "rustc"
    else if
      hasPrefix "cargo-" name && startsDigit (builtins.substring 6 (builtins.stringLength name) name)
    then
      "cargo"
    else
      null;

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
