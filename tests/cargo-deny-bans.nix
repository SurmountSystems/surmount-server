# Dest cargo-deny-bans: hasher crate names in Cargo.lock, matching deny.toml.
# sha1, sha-1, and md5 must have 0 package rows. md-5 may exist only when
# oo7 depends on it, and only oo7 may depend on it. Zero bash. No Python.
# No Meson. No handwritten C.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/cargo-deny-bans.nix
#
# Instantiate only. Do not just deploy.
let
  lock = builtins.fromTOML (builtins.readFile ../Cargo.lock);
  packages =
    let
      raw = lock.package or [ ];
    in
    if builtins.isList raw then raw else [ raw ];
  pkgName = p: p.name or "";
  isBannedHasher = name: name == "sha1" || name == "sha-1" || name == "md5";
  bannedPkgs = builtins.filter (p: isBannedHasher (pkgName p)) packages;
  md5Pkgs = builtins.filter (p: pkgName p == "md-5") packages;
  depName =
    d:
    if !builtins.isString d then
      throw "surmount-cargo-deny-bans: Cargo.lock dependency is not a string"
    else
      let
        m = builtins.match "([^ ]+).*" d;
      in
      if m == null then
        throw "surmount-cargo-deny-bans: Cargo.lock dependency name is empty"
      else
        builtins.head m;
  dependsOnMd5 = p: builtins.any (d: depName d == "md-5") (p.dependencies or [ ]);
  md5Dependents = builtins.filter dependsOnMd5 packages;
  md5DependentNames = map pkgName md5Dependents;
  nonOo7 = builtins.filter (n: n != "oo7") md5DependentNames;
in
if bannedPkgs != [ ] then
  throw ("banned hasher crate name in Cargo.lock: " + pkgName (builtins.head bannedPkgs))
else if md5Pkgs != [ ] && md5Dependents == [ ] then
  throw "md-5 appears with 0 dependents"
else if nonOo7 != [ ] then
  throw ("md-5 depended on by " + builtins.head nonOo7)
else
  "ok"
