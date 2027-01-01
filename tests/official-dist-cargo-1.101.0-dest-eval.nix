# Dest-eval: official dist cargo 1.101.0 version and dest SRI.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/official-dist-cargo-1.101.0-dest-eval.nix
#
# Instantiate only. Do not nix build. Do not just deploy.
let
  pkgs = import ../nix/mail-host-rust.nix { system = "x86_64-linux"; };
  cargo = pkgs.callPackage ../nix/official-dist-cargo-1.101.0.nix { };
  cargoSri = "sha256-PjRdJ3NtP9hNoSX22QI8STvOqjqKbVAHyzmIoo+8og4=";
  cargoHash = cargo.src.outputHash or "";
in
if cargo.version != "1.101.0" then
  throw ("official-dist-cargo-1.101.0-dest-eval: cargo.version is not 1.101.0: " + cargo.version)
else if cargo.pname != "cargo" then
  throw ("official-dist-cargo-1.101.0-dest-eval: cargo.pname is not cargo: " + cargo.pname)
else if cargo.name != "cargo-1.101.0" then
  throw ("official-dist-cargo-1.101.0-dest-eval: cargo.name is not cargo-1.101.0: " + cargo.name)
else if cargoHash != cargoSri then
  throw ("official-dist-cargo-1.101.0-dest-eval: cargo src SRI is not dest convert: " + cargoHash)
else
  "official-dist-cargo-1.101.0-ok cargo.version=" + cargo.version + " cargo.src=" + cargoHash
