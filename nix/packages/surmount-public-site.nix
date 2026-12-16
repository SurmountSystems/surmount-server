# Static public site for apex/www (SurmountSystems/site).
# Call as: pkgs.callPackage ./surmount-public-site.nix { src = surmount-site; }
# src is the flake input (github:SurmountSystems/site, flake = false).
# No NPM. No build. HTML/CSS/JS/SVG/fonts only.
#
# The published file set is chosen in Nix (top-level *.html, *.css, *.js,
# *.svg, *.ico regular files plus fonts/), so tests/public-site-package.nix
# can check it at eval time from passthru without reading the built output
# (no import-from-derivation; `nix flake check --no-build` evaluates it).

{
  lib,
  stdenvNoCC,
  src,
}:

let
  publicExts = [
    "html"
    "css"
    "js"
    "svg"
    "ico"
  ];
  entries = builtins.readDir src;
  isPublicFile =
    name: entries.${name} == "regular" && builtins.any (ext: lib.hasSuffix ".${ext}" name) publicExts;
  publicFiles = builtins.filter isPublicFile (builtins.attrNames entries);
  hasFonts = (entries.fonts or null) == "directory";
  publicSrc = lib.cleanSourceWith {
    name = "surmount-public-site-src";
    inherit src;
    filter =
      path: _type:
      let
        rel = lib.removePrefix "${toString src}/" (toString path);
      in
      builtins.elem rel publicFiles || (hasFonts && (rel == "fonts" || lib.hasPrefix "fonts/" rel));
  };
in
stdenvNoCC.mkDerivation {
  pname = "surmount-public-site";
  version = "1";

  src = publicSrc;

  dontConfigure = true;
  dontBuild = true;
  dontFixup = true;

  installPhase = ''
    runHook preInstall
    cp -a . "$out"
    runHook postInstall
  '';

  passthru = {
    # Top-level files copied to $out, and the unfiltered input they come from.
    inherit publicFiles hasFonts;
    siteSrc = src;
  };

  meta = {
    description = "Surmount Systems public static site for apex and www";
    homepage = "https://github.com/SurmountSystems/site";
    platforms = lib.platforms.all;
  };
}
