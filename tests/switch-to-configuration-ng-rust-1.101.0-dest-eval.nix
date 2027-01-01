# Dest-eval: pkgs.switch-to-configuration-ng rustc/cargo are 1.101.0
# after overlays. Named dest dest-eval contract:
# switch_to_configuration_ng_rustc_cargo_are_1_101_0
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --impure --expr 'let flake = builtins.getFlake "path:/home/nixbuilder/surmount-server-dest-parallel"; in import /home/nixbuilder/surmount-server-dest-parallel/tests/switch-to-configuration-ng-rust-1.101.0-dest-eval.nix { inherit flake; }'
#
# Instantiate only. Do not nix build switch-to-configuration-ng. Do not
# instantiate dest system.build.toplevel. Do not just deploy.
{
  flake ? builtins.getFlake (toString ./..),
  ...
}:
let
  inherit (flake.inputs.nixpkgs) lib;
  want = "1.101.0";

  nameOf =
    p:
    if p == null then
      ""
    else if builtins.isAttrs p then
      p.name or p.pname or ""
    else
      toString p;

  versionFromName =
    n:
    let
      m = builtins.match ".*-([0-9]+\\.[0-9]+\\.[0-9]+)$" n;
    in
    if m == null then "missing" else builtins.head m;

  versionOf =
    p:
    if p == null then
      "missing"
    else if !(builtins.isAttrs p) then
      versionFromName (toString p)
    else
      let
        v = p.version or "";
      in
      if v != "" then v else versionFromName (nameOf p);

  pnameOf = p: if builtins.isAttrs p then p.pname or "" else "";

  nbiOf = stc: lib.filter (p: p != null) (lib.flatten (stc.nativeBuildInputs or [ ]));

  isRustc =
    p:
    let
      n = nameOf p;
      pn = pnameOf p;
    in
    pn == "rustc"
    || pn == "rustc-wrapper"
    || lib.hasPrefix "rustc-wrapper-" n
    || lib.hasPrefix "rustc-1." n;

  isCargo =
    p:
    let
      n = nameOf p;
      pn = pnameOf p;
    in
    pn == "cargo"
    || pn == "cargo-auditable-cargo-wrapper"
    || lib.hasPrefix "cargo-1." n
    || lib.hasPrefix "auditable-cargo-" n;

  firstOrNull =
    pred: list:
    let
      hits = builtins.filter pred list;
    in
    if hits == [ ] then null else builtins.head hits;

  field = name: actual: {
    inherit name actual;
    ok = actual == want;
  };

  inspect =
    host: pkgs:
    let
      stc = pkgs.switch-to-configuration-ng;
      nbi = nbiOf stc;
      rustcAttr = stc.rustc or null;
      cargoAttr = stc.cargo or null;
      rustcPassthru = (stc.passthru or { }).rustc or rustcAttr;
      rustcNbi = firstOrNull isRustc nbi;
      cargoNbi = firstOrNull isCargo nbi;
      rustcNbiBad = builtins.filter (p: versionOf p != want) (builtins.filter isRustc nbi);
      cargoNbiBad = builtins.filter (p: versionOf p != want) (builtins.filter isCargo nbi);
    in
    [
      (field "${host}.switch-to-configuration-ng.rustc.version" (versionOf rustcAttr))
      (field "${host}.switch-to-configuration-ng.cargo.version" (versionOf cargoAttr))
      (field "${host}.switch-to-configuration-ng.nativeBuildInputs rustc.version" (versionOf rustcNbi))
      (field "${host}.switch-to-configuration-ng.nativeBuildInputs cargo.version" (versionOf cargoNbi))
      (field "${host}.switch-to-configuration-ng.passthru.rustc.version" (versionOf rustcPassthru))
    ]
    ++ map (p: field "${host}.nativeBuildInputs rustc ${nameOf p}" (versionOf p)) rustcNbiBad
    ++ map (p: field "${host}.nativeBuildInputs cargo ${nameOf p}" (versionOf p)) cargoNbiBad;

  mailFields = inspect "mail-vps" flake.nixosConfigurations.mail-vps.pkgs;
  destFields = inspect "surmount-2" flake.nixosConfigurations.surmount-2.pkgs;
  allFields = mailFields ++ destFields;
  bad = builtins.filter (f: !f.ok) allFields;
  switch_to_configuration_ng_rustc_cargo_are_1_101_0 = bad == [ ];
in
if !switch_to_configuration_ng_rustc_cargo_are_1_101_0 then
  throw (
    "switch-to-configuration-ng-rust-1.101.0-dest-eval: want rustc/cargo ${want}; mismatched: "
    + builtins.concatStringsSep "; " (map (f: "${f.name}=${f.actual}") bad)
  )
else
  "switch-to-configuration-ng-rust-1.101.0-ok"
