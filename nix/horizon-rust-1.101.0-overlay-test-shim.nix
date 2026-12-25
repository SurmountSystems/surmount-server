# Dest-eval shim: apply horizon-rust-1.101.0-overlay.nix to a pkgs set.
# wrapRustcWith stays the function. Compilers are official dist 1.101.0.
# Call as: import ./horizon-rust-1.101.0-overlay-test-shim.nix pkgs
pkgs: pkgs.appendOverlays [ (import ./horizon-rust-1.101.0-overlay.nix) ]
