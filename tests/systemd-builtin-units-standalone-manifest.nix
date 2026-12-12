# Standalone crate manifests for lib.cleanSource packages.
#
# nix/packages/systemd-builtin-units.nix sets src = lib.cleanSource of
# crates/surmount-systemd-builtin-units alone. That directory is not a
# cargo workspace, so [lints] workspace = true cannot parse there
# (failed to find a workspace root / missing_lints_inheritance).
# crates/surmount-glibc-gen-as-const is the other lib.cleanSource crate
# and is already omitted from workspace members. Root Cargo.toml also
# lists both under workspace.exclude so isolated cargo --manifest-path
# does not walk up to this workspace root. Both manifests must stay
# standalone: no workspace.lints inherit, and no = "allow" suppressions.
# Tests and lints are contracts. This why lives here, not in crate
# Cargo.toml (that file stays at 85411cf).
#
# No --impure. No getFlake.
#
#   nix-instantiate --eval --strict --builders '' tests/systemd-builtin-units-standalone-manifest.nix
let
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
  assertMsg = cond: msg: if cond then true else throw msg;

  systemdToml = builtins.readFile ../crates/surmount-systemd-builtin-units/Cargo.toml;
  glibcToml = builtins.readFile ../crates/surmount-glibc-gen-as-const/Cargo.toml;

  forbidInheritAndAllow =
    name: text:
    assert assertMsg (!(hasInfix "[lints]" text && hasInfix "workspace = true" text))
      "${name} must not contain [lints] plus workspace = true; Nix lib.cleanSource of this crate directory has no workspace root";
    assert assertMsg (
      !(hasInfix ''= "allow"'' text)
    ) "${name} must not contain = \"allow\"; tests and lints are contracts";
    "${name}-ok";

  t-systemd = forbidInheritAndAllow "crates/surmount-systemd-builtin-units/Cargo.toml" systemdToml;
  t-glibc = forbidInheritAndAllow "crates/surmount-glibc-gen-as-const/Cargo.toml" glibcToml;
in
{
  ok =
    assert t-systemd == "crates/surmount-systemd-builtin-units/Cargo.toml-ok";
    assert t-glibc == "crates/surmount-glibc-gen-as-const/Cargo.toml-ok";
    "ok";
}
