# Dest dest-eval: stalwart-mail 1.3.2 source-build has no custom bash
# rustc wrapper and does not set NIX_LDFLAGS to force libjemalloc.so into
# proc-macro .so files (libjemalloc.so has DF_STATIC_TLS, which makes
# rustc dlopen fail with E0463 on rustversion, multiversion_no_op, and
# all other proc-macro crates). rustc 1.101.0 wrapRustcWith is the
# overlay rustPlatform fill (overlays.nix rustPlatformMail). doCheck
# stays true. JEMALLOC_OVERRIDE wires unprefixed jemalloc through
# tikv-jemalloc-sys without polluting proc-macros. Standard
# cargoBuildHook / cargoCheckHook run without postPatch proc-macro
# rewrites. mill wrap leftover strings fail dest dest-eval.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/stalwart-rustversion-unit-graph.nix
#
# Success string: stalwart-rustversion-unit-graph-ok
#
# Throws when nix/packages/stalwart-mail.nix still has rustc-rustversion-wrap,
# RUSTC_WRAPPER, mill wrap leftover strings, NIX_LDFLAGS forcing
# libjemalloc.so onto proc-macros, doCheck = false;, or drops the
# rustc 1.101.0 overlay floor, JEMALLOC_OVERRIDE, or required source-build
# attributes.

let
  pkgText = builtins.readFile ../nix/packages/stalwart-mail.nix;
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
  wrapNeedles = [
    "rustc-rustversion-wrap"
    "RUSTC_WRAPPER"
    "export RUSTC_WRAPPER"
    "cat <<'WRAP'"
    "extra-filename KEEP"
    "_compile_dest_owned_proc_macro"
    "rustversionUnitGraph"
    "import ./stalwart-rustversion-unit-graph.nix"
    "mill 16 dest dest-owned"
    "mill 17 leftover dest dest-owned"
    "mill 18 dest dest-owned extraAfter"
    "mill 19 dest dest-owned last-wins"
    "mill 21 dest dest-owned"
    "mill 22 dest dest-owned leftover --emit=metadata KEEP"
    "mill 23 dest dest-owned extra-filename KEEP"
    "mill23 keep leftover cargo -C extra-filename="
    "mill23UnhashedUniqueTempMv"
    "mill23RefuseFiresOnKeep"
    "mill21LastWinsBare"
    "mill22DestOwnedPreferDynamicReAdd"
    "dest dest-owned extra-filename KEEP"
  ];
  leftoverWrap = builtins.filter (n: hasInfix n pkgText) wrapNeedles;
  wrapThrow = "stalwart-rustversion-unit-graph: custom bash rustc wrapper remains in nix/packages/stalwart-mail.nix: ${builtins.concatStringsSep ", " leftoverWrap}";
  noWrapThrow = "stalwart-rustversion-unit-graph: custom bash rustc wrapper remains in nix/packages/stalwart-mail.nix";
  nixLdflagsThrow = "stalwart-rustversion-unit-graph: NIX_LDFLAGS must not force libjemalloc.so onto proc-macro .so files (DF_STATIC_TLS causes rustc dlopen E0463 on rustversion, multiversion_no_op, etc.)";
  doCheckThrow = "stalwart-rustversion-unit-graph: 1.3.2 source-build must keep doCheck = true;";
  floorThrow = "stalwart-rustversion-unit-graph: rustc 1.101.0 overlay floor dropped from nix/packages/stalwart-mail.nix";
  sourceThrow = "stalwart-rustversion-unit-graph: 1.3.2 rustPlatform.buildRustPackage attrs missing (cargoHash, jemalloc, JEMALLOC_OVERRIDE, aws-lc, libclang, CARGO_BUILD_JOBS = \"40\", auditable = false)";
in
if leftoverWrap != [ ] then
  throw wrapThrow
else if hasInfix "rustc-rustversion-wrap" pkgText then
  throw noWrapThrow
else if hasInfix "RUSTC_WRAPPER" pkgText then
  throw noWrapThrow
else if hasInfix "NIX_LDFLAGS =" pkgText then
  throw nixLdflagsThrow
else if hasInfix "NIX_LDFLAGS=" pkgText then
  throw nixLdflagsThrow
else if hasInfix "doCheck = false;" pkgText then
  throw doCheckThrow
else if !hasInfix "doCheck = true;" pkgText then
  throw doCheckThrow
else if !hasInfix "1.101.0" pkgText then
  throw floorThrow
else if hasInfix "1.100.1" pkgText then
  throw floorThrow
else if !hasInfix "rustPlatform.buildRustPackage" pkgText then
  throw sourceThrow
else if !hasInfix "cargoHash" pkgText then
  throw sourceThrow
else if !hasInfix "rust-jemalloc-sys-unprefixed" pkgText then
  throw sourceThrow
else if !hasInfix "JEMALLOC_OVERRIDE = sourceJemallocLib;" pkgText then
  throw sourceThrow
else if !hasInfix "aws-lc" pkgText then
  throw sourceThrow
else if !hasInfix "libclang" pkgText then
  throw sourceThrow
else if !hasInfix "CARGO_BUILD_JOBS = \"40\"" pkgText then
  throw sourceThrow
else if !hasInfix "auditable = false;" pkgText then
  throw sourceThrow
else if !hasInfix "version == \"1.3.2\"" pkgText then
  throw sourceThrow
else if !hasInfix "\"0.16.27\"" pkgText then
  throw sourceThrow
else
  "stalwart-rustversion-unit-graph-ok"
