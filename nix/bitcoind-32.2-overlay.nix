# Overlay: pkgs.bitcoind is Bitcoin Core 32.2 for mail-host and dest.
# Targeted override, not a nixpkgs bump. Stock doCheck stays.
# Mutinynet spacing is nix/packages/bitcoind-mutinynet.nix only.
final: prev: {
  bitcoind = prev.callPackage ./packages/bitcoind.nix { };
}
