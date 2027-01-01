# Dest-eval: official dist rustfmt 1.101.0 version and dest SRI.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/official-dist-rustfmt-1.101.0-dest-eval.nix
#
# Instantiate only. Do not nix build. Do not just deploy.
let
  pkgs = import ../nix/mail-host-rust.nix { system = "x86_64-linux"; };
  rustfmt = pkgs.callPackage ../nix/official-dist-rustfmt-1.101.0.nix { };
  rustfmtSri = "sha256-5+nmM29kq/tpMev4b+U/D1ozXZ+Dm34PjgpQrS6pjgU=";
  rustcSri = "sha256-5LAVy9LMir1Eq3npf4E+n2BTBp7xyzCTgp0vJeGmuu0=";
  rustfmtHash = rustfmt.src.outputHash or "";
  rustcHash = rustfmt.rustcLibSrc.outputHash or "";
in
if rustfmt.version != "1.101.0" then
  throw (
    "official-dist-rustfmt-1.101.0-dest-eval: rustfmt.version is not 1.101.0: " + rustfmt.version
  )
else if rustfmt.pname != "rustfmt" then
  throw ("official-dist-rustfmt-1.101.0-dest-eval: rustfmt.pname is not rustfmt: " + rustfmt.pname)
else if rustfmt.name != "rustfmt-1.101.0" then
  throw (
    "official-dist-rustfmt-1.101.0-dest-eval: rustfmt.name is not rustfmt-1.101.0: " + rustfmt.name
  )
else if rustfmtHash != rustfmtSri then
  throw (
    "official-dist-rustfmt-1.101.0-dest-eval: rustfmt src SRI is not dest convert: " + rustfmtHash
  )
else if rustcHash != rustcSri then
  throw ("official-dist-rustfmt-1.101.0-dest-eval: rustc lib SRI is not dest convert: " + rustcHash)
else
  "official-dist-rustfmt-1.101.0-ok rustfmt.version="
  + rustfmt.version
  + " rustfmt.src="
  + rustfmtHash
  + " rustc.lib="
  + rustcHash
