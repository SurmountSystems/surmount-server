# Dest-eval: official dist rustc 1.101.0 plus rust-std through wrapRustcWith.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/official-dist-rustc-1.101.0-dest-eval.nix
#
# Instantiate only. Do not nix build. Do not just deploy.
import ../nix/official-dist-rustc-1.101.0-dest-eval.nix
