# Dest-eval: official dist rustc 1.101.0 plus rust-std through wrapRustcWith.
# wrap.version must be 1.101.0. wrap dest-eval GREEN or STOP.
# wrapRustcWith comes from nix/mail-host-rust.nix (90fcc98). rustc-unwrapped
# is official dist, not pkgs.rustc.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file nix/official-dist-rustc-1.101.0-dest-eval.nix
#
# Instantiate only. Do not nix build. Do not just deploy.
let
  pkgs = import ./mail-host-rust.nix { system = "x86_64-linux"; };
  rustc-unwrapped = pkgs.callPackage ./official-dist-rustc-1.101.0.nix { };
  wrap = pkgs.wrapRustcWith { inherit rustc-unwrapped; };
  rustcSri = "sha256-5LAVy9LMir1Eq3npf4E+n2BTBp7xyzCTgp0vJeGmuu0=";
  rustStdSri = "sha256-YRTfkkWbASFEps3v13eVSTRKEVyxRdVVQaUcuncZs7Q=";
  rustcHash = rustc-unwrapped.src.outputHash or "";
  rustStdHash = rustc-unwrapped.rustStdSrc.outputHash or "";
  rustcText = builtins.readFile ./official-dist-rustc-1.101.0.nix;
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
  postFixupParts = builtins.split "postFixup" rustcText;
  postFixupText =
    if builtins.length postFixupParts < 3 then
      ""
    else
      builtins.elemAt postFixupParts (builtins.length postFixupParts - 1);
  postfixupWalksRustlibBins =
    postFixupText != ""
    && hasInfix "$out/bin" postFixupText
    && hasInfix "$out/lib" postFixupText
    && hasInfix "$out/libexec" postFixupText
    && hasInfix "rustlib" postFixupText
    && hasInfix "gcc-ld" postFixupText
    && hasInfix "rust-lld" postFixupText;
  # Host-gnu wrap only: linker-features=-lld when --target is
  # x86_64-unknown-linux-gnu. Do not require -C linker= or cargo LINKER env.
  hasLinkerFeaturesLld = hasInfix "linker-features=-lld" rustcText;
  hasHostGnuTargetGate =
    hasInfix "--target" rustcText && hasInfix "x86_64-unknown-linux-gnu" rustcText;
in
if !(builtins.isFunction pkgs.wrapRustcWith) then
  throw "official-dist-rustc-1.101.0-dest-eval: wrapRustcWith is not a function"
else if wrap.version != "1.101.0" then
  throw ("official-dist-rustc-1.101.0-dest-eval: wrap.version is not 1.101.0: " + wrap.version)
else if wrap.name != "rustc-wrapper-1.101.0" then
  throw (
    "official-dist-rustc-1.101.0-dest-eval: wrap.name is not rustc-wrapper-1.101.0: " + wrap.name
  )
else if rustc-unwrapped.version != "1.101.0" then
  throw (
    "official-dist-rustc-1.101.0-dest-eval: rustc-unwrapped.version is not 1.101.0: "
    + rustc-unwrapped.version
  )
else if rustc-unwrapped.pname != "rustc" then
  throw (
    "official-dist-rustc-1.101.0-dest-eval: rustc-unwrapped.pname is not rustc: "
    + rustc-unwrapped.pname
  )
else if rustcHash != rustcSri then
  throw ("official-dist-rustc-1.101.0-dest-eval: rustc src SRI is not dest convert: " + rustcHash)
else if rustStdHash != rustStdSri then
  throw (
    "official-dist-rustc-1.101.0-dest-eval: rust-std src SRI is not dest convert: " + rustStdHash
  )
else if !postfixupWalksRustlibBins then
  throw "official_dist_1_101_0_elf_interpreter_ok_rustc_postfixup_walks_rustlib_bins: postFixup must walk $out/bin, $out/lib, $out/libexec ELF files and name rustlib gcc-ld / rust-lld"
else if !hasLinkerFeaturesLld then
  throw "official-dist-rustc-1.101.0-dest-eval: source must name linker-features=-lld"
else if !hasHostGnuTargetGate then
  throw "official-dist-rustc-1.101.0-dest-eval: source must gate host-gnu --target (x86_64-unknown-linux-gnu)"
else
  "wrap.version="
  + wrap.version
  + " wrap.name="
  + wrap.name
  + " rustc.src="
  + rustcHash
  + " rust-std.src="
  + rustStdHash
