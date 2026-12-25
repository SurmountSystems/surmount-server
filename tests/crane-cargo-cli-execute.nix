# Contract: joined toolchain cargo --version starts with cargo 1.100.1 (.
# This check executes the official dist cargo ELF after Hunter GPG-signs.
# Agents must not run this check before that sign. File-read dest-contract
# is tests/crane-cargo-cli-version.nix. Do not run the execute check from
# that file.
#
# Call from flake.nix:
#   import ./tests/crane-cargo-cli-execute.nix {
#     inherit pkgs rustToolchain;
#   }
#
# rustToolchain is import ./nix/rust-toolchain.nix { pkgs = mkPkgsRust system; }
# (symlinkJoin name surmount-rust). Not pkgs.cargo.
{ pkgs, rustToolchain }:
pkgs.runCommand "crane-cargo-cli-execute" { } ''
  set -euo pipefail
  test -x ${rustToolchain}/bin/cargo
  got=$(${rustToolchain}/bin/cargo --version)
  echo "$got"
  case "$got" in
    "cargo 1.100.1 ("*) ;;
    *)
      echo "joined cargo --version must start with cargo 1.100.1 (: got: $got" >&2
      exit 1
      ;;
  esac
  mkdir -p "$out"
  echo crane-cargo-cli-execute-ok > "$out/ok"
''
