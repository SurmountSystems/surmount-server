# Hermetic crane build of crates/surmount-diskstation.
# Call as: pkgs.callPackage ./surmount-diskstation.nix { inherit craneLib; }
#
# Named dest-eval (file test of this package; no instantiate, no nix build):
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --impure --expr '
#     let
#       t = builtins.readFile ./nix/packages/surmount-diskstation.nix;
#       has = n: builtins.replaceStrings [n] [""] t != t;
#     in
#     if has "pkgs.libsecret" then throw "surmount-diskstation: pathPkgs must omit pkgs.libsecret (oo7, not secret-tool)"
#     else if !has "makeBinaryWrapper" then throw "surmount-diskstation: wrap must be makeBinaryWrapper"
#     else if has "pkgs.makeWrapper" then throw "surmount-diskstation: wrap must not be pkgs.makeWrapper"
#     else if !has "pkgs.glib" then throw "surmount-diskstation: keep pkgs.glib (gio mount)"
#     else if !has "pkgs.avahi" then throw "surmount-diskstation: keep pkgs.avahi"
#     else "diskstation-oo7-wrap-ok"
#   '
# Installed wrap first line must not be #!/nix/store/.../bash.

{
  lib,
  pkgs,
  pkgsRust ? pkgs,
  craneLib,
  pkg-config,
}:
let
  rustToolchain = import ../rust-toolchain.nix { pkgs = pkgsRust; };
  craneLib' = craneLib.overrideToolchain rustToolchain;

  src = lib.cleanSourceWith {
    src = craneLib'.path ../..;
    filter = path: type: craneLib'.filterCargoSources path type;
  };

  commonArgs = {
    inherit src;
    pname = "surmount-diskstation";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [ pkg-config ];
    buildInputs = [ ];
    cargoExtraArgs = "-p surmount-diskstation";
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;

  unwrapped = craneLib'.buildPackage (
    commonArgs
    // {
      inherit cargoArtifacts;
      cargoTestExtraArgs = "-p surmount-diskstation";
      meta = {
        description = "DiskStation AFP mount, mDNS discover, MailPlus uid copy";
        mainProgram = "surmount-diskstation-afp-mount";
        license = lib.licenses.unlicense;
      };
    }
  );
  # oo7 talks Secret Service over zbus. Do not put libsecret/secret-tool on PATH.
  pathPkgs = [
    pkgs.glib
    pkgs.avahi
    pkgs.openssh
    pkgs.rsync
  ];
in
pkgs.symlinkJoin {
  name = "surmount-diskstation";
  paths = [ unwrapped ];
  nativeBuildInputs = [ pkgs.makeBinaryWrapper ];
  postBuild = ''
    for b in \
      surmount-diskstation-afp-mount \
      surmount-diskstation-discover \
      surmount-copy-mailplus-uid \
      surmount-fix-public-dashboard
    do
      wrapProgram $out/bin/$b \
        --prefix PATH : ${lib.makeBinPath pathPkgs}
    done
  '';
  meta = unwrapped.meta;
}
