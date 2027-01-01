# Dest-eval: horizon-rust-1.101.0 overlay tests wrap.version is 1.101.0.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/horizon-rust-1.101.0-overlay-tests-dest-eval.nix
#
# Instantiate only. Do not nix build. Do not just deploy.
import ../nix/horizon-rust-1.101.0-overlay-tests.nix
