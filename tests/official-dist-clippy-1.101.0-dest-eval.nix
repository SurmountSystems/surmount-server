# Dest-eval: official dist clippy 1.101.0 version and dest SRI.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/official-dist-clippy-1.101.0-dest-eval.nix
#
# Instantiate only. Do not nix build. Do not just deploy.
let
  pkgs = import ../nix/mail-host-rust.nix { system = "x86_64-linux"; };
  clippy = pkgs.callPackage ../nix/official-dist-clippy-1.101.0.nix { };
  clippySri = "sha256-9cRRbC5p2VoQ7iED1yNHBlS5uKsXxJmCdzbfUimepA8=";
  rustcSri = "sha256-5LAVy9LMir1Eq3npf4E+n2BTBp7xyzCTgp0vJeGmuu0=";
  clippyHash = clippy.src.outputHash or "";
  rustcHash = clippy.rustcLibSrc.outputHash or "";
in
if clippy.version != "1.101.0" then
  throw ("official-dist-clippy-1.101.0-dest-eval: clippy.version is not 1.101.0: " + clippy.version)
else if clippy.pname != "clippy" then
  throw ("official-dist-clippy-1.101.0-dest-eval: clippy.pname is not clippy: " + clippy.pname)
else if clippy.name != "clippy-1.101.0" then
  throw ("official-dist-clippy-1.101.0-dest-eval: clippy.name is not clippy-1.101.0: " + clippy.name)
else if clippyHash != clippySri then
  throw ("official-dist-clippy-1.101.0-dest-eval: clippy src SRI is not dest convert: " + clippyHash)
else if rustcHash != rustcSri then
  throw ("official-dist-clippy-1.101.0-dest-eval: rustc lib SRI is not dest convert: " + rustcHash)
else
  "official-dist-clippy-1.101.0-ok clippy.version="
  + clippy.version
  + " clippy.src="
  + clippyHash
  + " rustc.lib="
  + rustcHash
