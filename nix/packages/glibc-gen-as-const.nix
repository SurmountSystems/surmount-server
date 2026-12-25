# Rust replacement for glibc 2.44 scripts/gen-as-const.py.
#
# Toolchain pin is nix/mail-host-rust.nix, the same github rev as flake
# input nixpkgs-rust (do not invent another compiler):
#   rev 90fcc98f209dfeaaa598e945beb07f767fb5a383
#   narHash sha256-GX20KCOqG+ND/9/2bdv8V1WHUKvD4FX9knImQbZkUWE=
# 1_100.nix there sets rustcVersion = "1.100.1". This file imports that
# pinned set so glibc's native build does not depend on the glibc
# derivation that is being built.
#
# The default checkPhase is cargoCheckHook (`cargo test`). doCheck
# stays true. fake-cc is a test double and is removed from $out.
#
# makerulesEdit is the postPatch fragment both glibc overlays append.
# It does not contain a Python program or a C program.
{ system }:
let
  pkgsRust = import ../mail-host-rust.nix { inherit system; };
  toolchain = import ../rust-toolchain.nix { pkgs = pkgsRust; };
  lib = pkgsRust.lib;
  crate = ../../crates/surmount-glibc-gen-as-const;
  pkg = pkgsRust.rustPlatform.buildRustPackage {
    pname = "surmount-glibc-gen-as-const";
    version = "0.1.0";
    src = lib.cleanSource crate;
    cargoLock.lockFile = crate + "/Cargo.lock";
    strictDeps = true;
    doCheck = true;
    # On PATH during the build so the 1.100.1 pin is an input.
    # rustPlatform already runs cargo and rustc from this same set.
    nativeBuildInputs = [ toolchain ];
    postInstall = ''
      rm -f "$out/bin/fake-cc"
    '';
    meta = {
      description = "glibc 2.44 gen-as-const replacement (rustc ${toolchain.name})";
      mainProgram = "surmount-glibc-gen-as-const";
      license = lib.licenses.unlicense;
      platforms = lib.platforms.linux;
    };
  };
  bin = "${pkg}/bin/surmount-glibc-gen-as-const";
in
pkg
// {
  # Appended to glibc postPatch. The three Makerules recipes are the
  # only $(PYTHON) calls on scripts/gen-as-const.py in glibc 2.44.
  makerulesEdit = ''
    substituteInPlace Makerules \
      --replace-fail '$(PYTHON) $(py-const-script)' '${bin}' \
      --replace-fail '$(PYTHON) $< --cc=' '${bin} --cc=' \
      --replace-fail '$(PYTHON) $< --test' '${bin} --test'
    if grep -F '$(PYTHON) $(py-const-script)' Makerules >/dev/null; then
      echo "Makerules still runs python on py-const-script" >&2
      exit 1
    fi
    if grep -F '$(PYTHON) $< --cc=' Makerules >/dev/null; then
      echo "Makerules still runs python on the gen-as-const header recipe" >&2
      exit 1
    fi
    if grep -F '$(PYTHON) $< --test' Makerules >/dev/null; then
      echo "Makerules still runs python on the gen-as-const test recipe" >&2
      exit 1
    fi
  '';
}
