# Named dest dest-eval: splora-web-deps must join official-dist rust-std
# wasm32-unknown-unknown onto the rustc 1.101.0 wrap sysroot.
# rustc --print cfg --target wasm32-unknown-unknown is not enough.
# The package expression must fetch rust-std-1.101.0-wasm32-unknown-unknown,
# install lib/rustlib/wasm32-unknown-unknown, symlinkJoin with
# rustc-unwrapped, and set CARGO_BUILD_RUSTFLAGS --sysroot so crane
# buildDepsOnly (splora-web-deps) sees libcore. Set that flag in one
# place only (derivation arguments or env, not both). Nix stdenv
# forbids env overlapping derivation arguments (splora-web-trunk).
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/splora-web-wasm32-std.nix
#
# Instantiate only. Do not nix build. Do not dest dest-nix mail-vps.
# Do not dest dest-nix wrapBoot. Do not just deploy.
let
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
  countInfix =
    needle: hay:
    let
      n = builtins.stringLength needle;
      stripped = builtins.replaceStrings [ needle ] [ "" ] hay;
    in
    if n == 0 then
      0
    else
      builtins.div (builtins.stringLength hay - builtins.stringLength stripped) n;

  pkgText = builtins.readFile ../nix/packages/splora-web.nix;
  stubText = builtins.readFile ../nix/packages/lanzaboote-stub.nix;

  wasmUrl = "https://static.rust-lang.org/dist/2026-12-24/rust-std-1.101.0-wasm32-unknown-unknown.tar.xz";
  # Channel xz_hash sha256 hex
  # 1ab16d107993f17138ce172dcb414fa9d382b05e937e6467847008dff3bf801a
  # dest `nix hash convert --hash-algo sha256 --to sri` (accessed: 2026-12-29).
  wasmSri = "sha256-GrFtEHmT8XE4zhcty0FPqdOCsF6TfmRnhHAI3/O/gBo=";

  pkgs = import ../nix/mail-host-rust.nix { system = "x86_64-linux"; };
  rustc-unwrapped = pkgs.callPackage ../nix/official-dist-rustc-1.101.0.nix { };
  wasmStdSrc = pkgs.fetchurl {
    url = wasmUrl;
    hash = wasmSri;
  };
  rustStdWasm = pkgs.runCommand "rust-std-wasm32-unknown-unknown-1.101.0" { } ''
    mkdir -p "$out/lib/rustlib"
    mkdir -p rust-std-wasm
    tar -xf ${wasmStdSrc} -C rust-std-wasm
    cp -a rust-std-wasm/rust-std-1.101.0-wasm32-unknown-unknown/rust-std-wasm32-unknown-unknown/lib/rustlib/wasm32-unknown-unknown \
      "$out/lib/rustlib/"
    if [ ! -d "$out/lib/rustlib/wasm32-unknown-unknown" ]; then
      echo "official dist rust-std wasm32-unknown-unknown missing after install" >&2
      exit 1
    fi
  '';
  wasmSysroot = pkgs.symlinkJoin {
    name = "surmount-rust-sysroot-wasm32";
    paths = [
      rustc-unwrapped
      rustStdWasm
    ];
  };

  wasmHash = wasmStdSrc.outputHash or "";
  sysrootName = wasmSysroot.name or "";
  rustStdName = rustStdWasm.name or "";
  rustStdBuild = rustStdWasm.buildCommand or "";
in
if !hasInfix "rustStdWasm" pkgText then
  throw "splora-web-wasm32-std: nix/packages/splora-web.nix must name rustStdWasm"
else if !hasInfix "wasmSysroot" pkgText then
  throw "splora-web-wasm32-std: nix/packages/splora-web.nix must name wasmSysroot"
else if !hasInfix "symlinkJoin" pkgText then
  throw "splora-web-wasm32-std: nix/packages/splora-web.nix must symlinkJoin official-dist rustc-unwrapped with wasm32 rust-std"
else if !hasInfix "CARGO_BUILD_RUSTFLAGS" pkgText then
  throw "splora-web-wasm32-std: nix/packages/splora-web.nix must set CARGO_BUILD_RUSTFLAGS for splora-web-deps"
else if !hasInfix "--sysroot \${wasmSysroot}" pkgText then
  throw "splora-web-wasm32-std: CARGO_BUILD_RUSTFLAGS must pass --sysroot wasmSysroot so libcore is on the wasm32 rustlib path"
else if countInfix ''CARGO_BUILD_RUSTFLAGS = "--sysroot ''${wasmSysroot}"'' pkgText != 1 then
  throw "splora-web-wasm32-std: CARGO_BUILD_RUSTFLAGS must be in one place only (derivation arguments or env, not both; Nix stdenv overlap)"
else if !hasInfix wasmUrl pkgText then
  throw "splora-web-wasm32-std: package must fetch rust-std-1.101.0-wasm32-unknown-unknown from 2026-12-24 dist"
else if !hasInfix "lib/rustlib/wasm32-unknown-unknown" pkgText then
  throw "splora-web-wasm32-std: package must install lib/rustlib/wasm32-unknown-unknown (libcore path, not rustc --print cfg)"
else if !hasInfix "rustc-unwrapped" pkgText then
  throw "splora-web-wasm32-std: wasm sysroot join must include official-dist rustc-unwrapped"
else if !hasInfix wasmSri pkgText then
  throw "splora-web-wasm32-std: nix/packages/splora-web.nix must pin the wasm32 rust-std SRI from dest nix hash convert"
else if !hasInfix "lld" pkgText then
  throw "splora-web-wasm32-std: keep lld nativeBuildInputs"
else if !hasInfix "print cfg" pkgText then
  throw "splora-web-wasm32-std: package must say rustc --print cfg is not rust-std"
else if !hasInfix "rustStdUefi" stubText then
  throw "splora-web-wasm32-std: UEFI analog rustStdUefi must still exist on lanzaboote-stub"
else if !hasInfix "uefiSysroot" stubText then
  throw "splora-web-wasm32-std: UEFI analog uefiSysroot must still exist on lanzaboote-stub"
else if rustc-unwrapped.version != "1.101.0" then
  throw (
    "splora-web-wasm32-std: rustc-unwrapped.version is not 1.101.0: " + rustc-unwrapped.version
  )
else if rustc-unwrapped.pname != "rustc" then
  throw ("splora-web-wasm32-std: rustc-unwrapped.pname is not rustc: " + rustc-unwrapped.pname)
else if rustStdName != "rust-std-wasm32-unknown-unknown-1.101.0" then
  throw (
    "splora-web-wasm32-std: rustStdWasm name is not rust-std-wasm32-unknown-unknown-1.101.0: "
    + rustStdName
  )
else if sysrootName != "surmount-rust-sysroot-wasm32" then
  throw ("splora-web-wasm32-std: wasmSysroot name is not surmount-rust-sysroot-wasm32: " + sysrootName)
else if wasmHash != wasmSri then
  throw ("splora-web-wasm32-std: wasm32 rust-std fetchurl SRI is not dest convert: " + wasmHash)
else if !hasInfix "lib/rustlib/wasm32-unknown-unknown" rustStdBuild then
  throw "splora-web-wasm32-std: rustStdWasm buildCommand must install lib/rustlib/wasm32-unknown-unknown (libcore path, not rustc --print cfg)"
else if !hasInfix "rust-std-wasm32-unknown-unknown" rustStdBuild then
  throw "splora-web-wasm32-std: rustStdWasm buildCommand must unpack rust-std-wasm32-unknown-unknown"
else
  "splora-web-wasm32-std-ok rustc-unwrapped="
  + rustc-unwrapped.version
  + " rust-std.src="
  + wasmHash
  + " sysroot="
  + sysrootName
