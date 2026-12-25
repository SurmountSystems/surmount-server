# Eval-only contracts for the packaged SurmountSystems/site static tree.
# Does not fetch git; uses the flake-passed src (locked GitHub rev).
# No import-from-derivation: the published set comes from the package's
# passthru.publicFiles and file contents from passthru.siteSrc, so this
# evaluates under `nix flake check --no-build`.
#
# Call from flake:
#   import ./tests/public-site-package.nix { inherit pkgs lib src; }
#
# Named contract: store package contains current public site copy
# (title Surmount Systems, high-assurance tagline, grok-oss harness),
# not UNDER CONSTRUCTION.

{
  pkgs,
  lib,
  src,
}:
let
  pkg = pkgs.callPackage ../nix/packages/surmount-public-site.nix { inherit src; };

  published = name: builtins.elem name pkg.publicFiles;
  index = builtins.readFile (pkg.siteSrc + "/index.html");
  philosophy = builtins.readFile (pkg.siteSrc + "/philosophy.html");

  t0 =
    assert pkg.pname == "surmount-public-site";
    "t0-pname-ok";

  t1 =
    assert published "index.html";
    assert published "philosophy.html";
    assert published "projects.html";
    assert published "faith.html";
    assert published "vocabulary.html";
    assert published "contact.html";
    assert published "styles.css";
    assert published "nav.js";
    assert published "support.html";
    assert published "contributors.html";
    "t1-required-files-ok";

  t2 =
    assert lib.hasInfix "<title>Surmount Systems</title>" index;
    assert lib.hasInfix "High-assurance compute infrastructure" index;
    assert lib.hasInfix "grok-oss" index;
    assert lib.hasInfix "Unlicense" index;
    assert !(lib.hasInfix "UNDER CONSTRUCTION" index);
    "t2-index-copy-ok";

  t3 =
    assert lib.hasInfix "Philosophy - Surmount Systems" philosophy;
    "t3-philosophy-ok";

  results = [
    t0
    t1
    t2
    t3
  ];
in
{
  inherit results;
  ok = results;
}
