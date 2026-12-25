# Fail closed unless cargo is official-dist 1.100.1.
# Refuse unsigned nixpkgs-rust 4w7i8bjh (cache.nixos.org/hydra narinfo
# 404), from-source cargo-1.100.1 rebuild (dzcqnhga class, pulls
# python3-*-env), and host-channel cargo 1.99.1 (the wrap PATH leak).
# Mail-host overlay does not import this file.
{ cargo }:
let
  out = builtins.unsafeDiscardStringContext (toString cargo.outPath);
  name = cargo.name or "";
  version = cargo.version or "";
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
in
if hasInfix "4w7i8bjh" out then
  throw ("horizon wrap cargo is unsigned nixpkgs-rust hydra 404: " + name + " " + out)
else if hasInfix "dzcqnhga" out then
  throw ("horizon wrap cargo is from-source cargo-1.100.1: " + name + " " + out)
else if hasInfix "1.99.1" name || version == "1.99.1" then
  throw ("horizon wrap cargo is host-channel 1.99.1: " + name + " " + out)
else if version != "1.100.1" then
  throw ("horizon wrap cargo is not 1.100.1: " + name + " " + out)
else
  cargo
