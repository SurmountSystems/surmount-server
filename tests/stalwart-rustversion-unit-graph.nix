# Dest dest-eval: stalwart-mail.nix must import the path proc-macro
# unit-graph at nix/packages/stalwart-rustversion-unit-graph.nix and
# must not remain crates-io-only dest-own hashed extra-filename dest-own.
# encoding_rs/build.rs rustversion dest dest-nix dest-owned hashed
# --extern rustversion=/build/source/target/release/deps/librustversion-87976448fd0686ce.so
# dest rustc E0463. mill 3 ICE resolver_for_lowering_raw on leftover
# hashed dest dest-owned consumer --extern. Dest dest-own hashed
# extra-filename dest-own fails dest dest-eval. Wrap dest-own hashed
# extra-filename omitted. leftover hashed --extern rustversion=
# rewrites to dest dest-owned unhashed $_owned_dir/$_libname.so.
# dest dest-owned rustversion consumer --extern rewrite emits .so not .rmeta.
# mill 5 ICE resolver_for_lowering_raw leftover dest dest-owned librustversion.rmeta.
# mill 4 wrap line 617 _owned_dir unbound variable compiling encoding_rs.
# mill 6 dest rustc E0463 dest dest-owned --extern rustversion=/build/rustversion-proc-macro/librustversion.so still leaves hashed leftover --extern rustversion=/build/source/target/release/deps/librustversion-87976448fd0686ce.so.
# mill 7 dest dest-owned rewrite missed: wrap skip hashed leftover --extern
# ran once without dest dest-owned --extern rustversion=$_owned_dir/$_libname.so
# on that same leftover argv. encoding_rs hashed leftover
# --extern rustversion=/build/source/target/release/deps/librustversion-87976448fd0686ce.so
# still present. dest dest-owned .so not on that argv. E0463 count=0.
# Wrap _rewrite_extern_dest_owned_proc_macro must skip hashed leftover --extern after dest dest-owned rewrite.
# Skip hashed leftover --extern must emit dest dest-owned
# --extern rustversion=$_owned_dir/$_libname.so on that same leftover argv.
# Skip hashed leftover / dest dest-owned rewrite is not once-only.
# mill 8 dest rustc: extern location for rustversion does not exist:
# /build/rustversion-proc-macro/librustversion.so. leftover rewrite
# emits dest dest-owned --extern rustversion=$_owned_dir/$_libname.so
# without calling _ensure_dest_owned_unhashed_so or
# _compile_dest_owned_proc_macro before that emit.
# mill 9 dest dest-owned librustversion.so exists. encoding_rs dest
# dest-owned --extern works. Unique remaining dest rustc E0463 cannot
# find crate rustversion on castaway and constant_time_eq. Those leftover
# argv likely have no hashed leftover --extern so skip-path never emits
# dest dest-owned. Wrap leftover rewrite must also emit dest dest-owned
# --extern rustversion=$_owned_dir/$_libname.so for leftover rustc that
# consume rustversion without hashed leftover, not only on the hashed
# leftover skip path.
# mill 10 dest dest-owned --extern rustversion=/build/rustversion-proc-macro/librustversion.so
# is on castaway and constant_time_eq keep_extern=1. mill 9 .so exists.
# E0463_LINES=2 still. leftover dest dest-owned
# --extern rustversion=$_owned_dir/$_libname.so emit does not also pass
# -L dependency=$_owned_dir on that same leftover argv.
# mill 11 dest rustc E0463 dest dest-owned --extern and -L dependency present keep_extern=1 mill 9 .so exists E0463_LINES=2.
# Wrap _compile_dest_owned_proc_macro must contain --emit=metadata and
# --crate-type proc-macro. If wrap already has both, leftover dest dest-owned
# emit must also have --extern rustversion=$_owned_dir/$_libname.rmeta
# (current wrap leftover emit is .so only).
# mill 12 dest dest-owned rustc link undefined reference catch_unwind dest dest-owned .rmeta present dest dest-owned .so missing hashed leftover back mill 11 E0463 gone keep_extern=0.
# mill 13 dest dest-owned rustc Option out-dir given more than once dest dest-owned .so missing dest dest-owned .rmeta missing hashed leftover back mill 12 catch_unwind gone.
# Wrap _dest_owned_argv_from must skip leftover cargo --out-dir (extra-filename skip style).
# mill 14 dest dest-owned rustc link undefined reference Client::expand1 hidden symbol dest dest-owned .rmeta present dest dest-owned .so missing hashed leftover back mill 13 duplicate out-dir gone mill 12 catch_unwind gone.
# Wrap _dest_owned_argv_from must skip leftover cargo --crate-type (extra-filename skip style, mill 13 --out-dir skip style) so dest dest-owned rustc has exactly one --crate-type proc-macro from _compile_dest_owned_proc_macro.
# mill 15 hashed leftover still on encoding_rs keep_extern=0 dest dest-owned .so present mill 14 expand1 gone.
# leftover dest dest-owned rewrite (_rewrite_extern_dest_owned_proc_macro) must skip hashed leftover
# --extern rustversion=/build/source/target/release/deps/librustversion-*.so on encoding_rs/castaway/constant_time_eq
# AND emit dest dest-owned --extern rustversion=$_owned_dir/$_libname.so so mill dest dest-log keep_extern=1.
# leftover rewrite two-arg skip is */target/release/deps/librustversion-*. leftover rewrite equals skip is
# --extern=rustversion=* with */deps/librustversion-*. mill dest dest-log hashed leftover path class
# /build/source/target/release/deps/librustversion- is missing from leftover rewrite.
# Wrap must set _owned_dir before leftover hashed rewrite that uses it.
# Wrap dest-owns unhashed librustversion.so. Cargo unit-graph path
# proc-macro --extern kept (cargo still passes hashed --extern
# rustversion=). Wrap dest dest-owned consumer --extern hashed
# target/release/deps/librustversion- fails dest dest-eval. Never
# dest OUT_DIR .so. Dest dest-own hashed extra-filename dest-own is
# class 15 dest rustc E0463. Text-only. Read package files with
# builtins.readFile. Do not instantiate the drv. Do not flake eval.
# Dest dest-eval is dest-client 0. Horizon Nix is builders empty and
# max-jobs 0.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/stalwart-rustversion-unit-graph.nix
#
# Success string: stalwart-rustversion-unit-graph-ok
let
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
  pkgText = builtins.readFile ../nix/packages/stalwart-mail.nix;
  unitGraphText = builtins.readFile ../nix/packages/stalwart-rustversion-unit-graph.nix;
  cutOnce =
    marker: hay:
    let
      sentinel = "<<<STALWART_CUT>>>";
      tmp = builtins.replaceStrings [ marker ] [ sentinel ] hay;
      parts = builtins.split sentinel tmp;
    in
    if builtins.length parts < 3 then
      {
        before = hay;
        after = "";
        found = false;
      }
    else
      {
        before = builtins.head parts;
        after = builtins.elemAt parts 2;
        found = true;
      };
  leftoverRewriteUse = "leftover --extern rustversion= hashed target/release/deps/librustversion- rewrite dest dest-owned dest unhashed dest $_owned_dir/$_libname.so";
  leftoverRewriteUseRmeta = "leftover --extern rustversion= hashed target/release/deps/librustversion- rewrite dest dest-owned dest unhashed dest $_owned_dir/$_libname.rmeta";
  leftoverHashedExternPath = "target/release/deps/librustversion-";
  skipHashedLeftover = "skip hashed leftover --extern";
  ownedBind = "_owned_dir=\"$NIX_BUILD_TOP/$_crate-proc-macro\"";
  rewriteFnCut = cutOnce "_rewrite_extern_dest_owned_proc_macro() {" pkgText;
  rewriteBody = (cutOnce "_check_proc_macro_only() {" rewriteFnCut.after).before;
  leftoverRewriteCut = cutOnce leftoverRewriteUse rewriteBody;
  rewriteBeforeLeftover = leftoverRewriteCut.before;
  rewriteAfterLeftover = leftoverRewriteCut.after;
  leftoverSkipToContinue = (cutOnce "continue" leftoverRewriteCut.after).before;
  mill6SkipEcho =
    "skip hashed leftover --extern dest dest-owned dest unhashed dest $_owned_dir/$_libname.so dest dest-owned rustversion consumer --extern rewrite emits .so not .rmeta pkg=$pkg crate=$name mill 6 dest rustc E0463";
  mill6SkipCut = cutOnce mill6SkipEcho rewriteBody;
  mill6SkipToContinue = (cutOnce "continue" mill6SkipCut.after).before;
  emitDestOwnedOnSameLeftoverArgv = "_new+=(\"--extern\" \"rustversion=$_owned_dir/$_libname.so\")";
  emitLDependencyOnSameLeftoverArgv = "_new+=(\"-L\" \"dependency=$_owned_dir\")";
  leftoverConsumeEcho = "leftover rustc consume rustversion without hashed leftover --extern emit dest dest-owned dest unhashed dest $_owned_dir/$_libname.so";
  leftoverConsumeCut = cutOnce leftoverConsumeEcho rewriteBody;
  leftoverConsumeToDisk = (cutOnce "_dest_owned_extra_filename_from_disk" leftoverConsumeCut.after).before;
  leftoverSkipBeforeEmit = (cutOnce emitDestOwnedOnSameLeftoverArgv leftoverSkipToContinue).before;
  mill6SkipBeforeEmit = (cutOnce emitDestOwnedOnSameLeftoverArgv mill6SkipToContinue).before;
  ensureDestOwnedUnhashedSo = "_ensure_dest_owned_unhashed_so";
  compileDestOwnedProcMacro = "_compile_dest_owned_proc_macro";
  leftoverEmitHasHelperBefore =
    hasInfix ensureDestOwnedUnhashedSo leftoverSkipBeforeEmit
    || hasInfix compileDestOwnedProcMacro leftoverSkipBeforeEmit;
  mill6EmitHasHelperBefore =
    hasInfix ensureDestOwnedUnhashedSo mill6SkipBeforeEmit
    || hasInfix compileDestOwnedProcMacro mill6SkipBeforeEmit;
  dropLeftoverHashedSkipEmit = builtins.replaceStrings [ leftoverSkipToContinue ] [ "" ] rewriteBody;
  rewriteOutsideHashedSkip =
    if mill6SkipCut.found then
      builtins.replaceStrings [ mill6SkipToContinue ] [ "" ] dropLeftoverHashedSkipEmit
    else
      dropLeftoverHashedSkipEmit;
  leftoverRmetaExtern = "--extern rustversion=$_owned_dir/$_libname.rmeta";
  compileFnCut = cutOnce "_compile_dest_owned_proc_macro() {" pkgText;
  compileNextEnsure = cutOnce "_ensure_dest_owned_unhashed_so() {" compileFnCut.after;
  compileNextRewrite = cutOnce "_rewrite_extern_dest_owned_proc_macro() {" compileFnCut.after;
  compileBody =
    if compileNextEnsure.found then
      compileNextEnsure.before
    else if compileNextRewrite.found then
      compileNextRewrite.before
    else
      compileFnCut.after;
  compileHasEmitMetadataAndCrateType =
    hasInfix "--emit=metadata" compileBody && hasInfix "--crate-type proc-macro" compileBody;
  leftoverDestOwnedEmitMissingRmetaExtern =
    (hasInfix emitDestOwnedOnSameLeftoverArgv leftoverSkipToContinue && !hasInfix leftoverRmetaExtern leftoverSkipToContinue)
    || (
      mill6SkipCut.found
      && hasInfix emitDestOwnedOnSameLeftoverArgv mill6SkipToContinue
      && !hasInfix leftoverRmetaExtern mill6SkipToContinue
    )
    || (
      leftoverConsumeCut.found
      && hasInfix emitDestOwnedOnSameLeftoverArgv leftoverConsumeToDisk
      && !hasInfix leftoverRmetaExtern leftoverConsumeToDisk
    )
    || (
      !leftoverConsumeCut.found
      && hasInfix emitDestOwnedOnSameLeftoverArgv rewriteOutsideHashedSkip
      && !hasInfix leftoverRmetaExtern rewriteOutsideHashedSkip
    )
    || !hasInfix leftoverRmetaExtern rewriteBody;
  compileHasPreferDynamic = hasInfix "-C prefer-dynamic" compileBody;
  compileHasOutDir = hasInfix "--out-dir" compileBody;
  mill12Throw = "stalwart-rustversion-unit-graph: mill 12 dest dest-owned rustc link undefined reference catch_unwind dest dest-owned .rmeta present dest dest-owned .so missing hashed leftover back mill 11 E0463 gone keep_extern=0";
  argvFromCut = cutOnce "_dest_owned_argv_from() {" pkgText;
  argvFromNextEmit = cutOnce "_emit_dest_version_rs_from_expr() {" argvFromCut.after;
  argvFromNextCompile = cutOnce "_compile_dest_owned_proc_macro() {" argvFromCut.after;
  argvFromNextEnsure = cutOnce "_ensure_dest_owned_unhashed_so() {" argvFromCut.after;
  argvFromNextRewrite = cutOnce "_rewrite_extern_dest_owned_proc_macro() {" argvFromCut.after;
  argvFrom =
    if argvFromNextEmit.found then
      argvFromNextEmit.before
    else if argvFromNextCompile.found then
      argvFromNextCompile.before
    else if argvFromNextEnsure.found then
      argvFromNextEnsure.before
    else if argvFromNextRewrite.found then
      argvFromNextRewrite.before
    else
      argvFromCut.after;
  argvFromSkipsOutDir =
    hasInfix "\"--out-dir\")" argvFrom
    || hasInfix "'--out-dir')" argvFrom
    || hasInfix "\"--out-dir\")" argvFrom;
  mill13Throw = "stalwart-rustversion-unit-graph: mill 13 dest dest-owned rustc Option out-dir given more than once dest dest-owned .so missing dest dest-owned .rmeta missing hashed leftover back mill 12 catch_unwind gone";
  argvFromSkipsCrateType =
    hasInfix "\"--crate-type\")" argvFrom
    || hasInfix "'--crate-type')" argvFrom;
  compileHasExternProcMacro = hasInfix "--extern proc_macro" compileBody;
  mill14Throw = "stalwart-rustversion-unit-graph: mill 14 dest dest-owned rustc link undefined reference Client::expand1 hidden symbol dest dest-owned .rmeta present dest dest-owned .so missing hashed leftover back mill 13 duplicate out-dir gone mill 12 catch_unwind gone";
  mill15HashedLeftoverPathClass = "/build/source/target/release/deps/librustversion-";
  mill15EqualsFormSkip = "--extern=rustversion=";
  mill15Throw = "stalwart-rustversion-unit-graph: mill 15 hashed leftover still on encoding_rs keep_extern=0 dest dest-owned .so present mill 14 expand1 gone";
  mill15LeftoverRewriteOnlySkipsTwoArg =
    hasInfix leftoverRewriteUse rewriteBody && !hasInfix mill15EqualsFormSkip rewriteBody;
  mill15MissingHashedLeftoverSkip =
    !hasInfix mill15HashedLeftoverPathClass rewriteBody
    && !(mill15LeftoverRewriteOnlySkipsTwoArg && hasInfix mill15EqualsFormSkip rewriteBody);
in
if !hasInfix "rustPlatform ? null" pkgText then
  throw "stalwart-rustversion-unit-graph: rustPlatform ? null must stay"
else if !hasInfix "import ./stalwart-rustversion-unit-graph.nix" pkgText then
  throw "stalwart-rustversion-unit-graph: stalwart-mail.nix must import ./stalwart-rustversion-unit-graph.nix so dest dest-nix uses the path proc-macro file"
else if !hasInfix "rustversionUnitGraph = import ./stalwart-rustversion-unit-graph.nix" pkgText then
  throw "stalwart-rustversion-unit-graph: rustversionUnitGraph must be the import of ./stalwart-rustversion-unit-graph.nix, not an inlined crates-io wrap"
else if hasInfix "no workspace path patch" pkgText then
  throw "stalwart-rustversion-unit-graph: stalwart-mail.nix must not remain crates-io-only inlined wrap (no workspace path patch)"
else if hasInfix "crates-io rustversion proc-macro (not path" pkgText then
  throw "stalwart-rustversion-unit-graph: stalwart-mail.nix must not remain crates-io-only inlined wrap"
else if !hasInfix "\${rustversionUnitGraph.cargoEncodedRustflagsAndConfig}" pkgText then
  throw "stalwart-rustversion-unit-graph: sourceBuild preBuild must concatenate rustversionUnitGraph.cargoEncodedRustflagsAndConfig from the imported attr"
else if !hasInfix "cargoEncodedRustflagsAndConfig" unitGraphText then
  throw "stalwart-rustversion-unit-graph: nix/packages/stalwart-rustversion-unit-graph.nix must export cargoEncodedRustflagsAndConfig"
else if !hasInfix "rustversion = { path" unitGraphText then
  throw "stalwart-rustversion-unit-graph: path proc-macro file must insert rustversion = { path into [patch.crates-io]"
else if !hasInfix "encoding_rs/build.rs rustversion" unitGraphText then
  throw "stalwart-rustversion-unit-graph: path proc-macro must name encoding_rs/build.rs rustversion"
else if !hasInfix "*/deps/librustversion-*.so" unitGraphText then
  throw "stalwart-rustversion-unit-graph: hashed-ELF picker must prefer */deps/librustversion-*.so"
else if !hasInfix "_is_out_dir_so" unitGraphText then
  throw "stalwart-rustversion-unit-graph: hashed-ELF picker must refuse dest OUT_DIR .so"
else if hasInfix "_dest_own_hashed_rustversion_extern" pkgText then
  throw "stalwart-rustversion-unit-graph: dest-own hashed extra-filename dest-own (encoding_rs/build.rs dest rustc E0463 dest-owned hashed --extern rustversion=/build/source/target/release/deps/librustversion-87976448fd0686ce.so)"
else if hasInfix "_pick_cargo_hashed_rustversion_so" pkgText then
  throw "stalwart-rustversion-unit-graph: dest-own hashed extra-filename dest-own (_pick_cargo_hashed_rustversion_so dest-owns cargo */deps/librustversion-*.so)"
else if hasInfix "dest-own hashed --extern rustversion= from cargo */deps/librustversion-*.so" pkgText then
  throw "stalwart-rustversion-unit-graph: dest-own hashed extra-filename still dest-owns cargo */deps/librustversion-*.so (class 15 dest rustc E0463 encoding_rs/build.rs dest-owned hashed --extern rustversion=/build/source/target/release/deps/librustversion-87976448fd0686ce.so)"
else if hasInfix "_ensure_dest_owned_hashed_so" pkgText then
  throw "stalwart-rustversion-unit-graph: dest-own hashed extra-filename dest-own (_ensure_dest_owned_hashed_so dest-owns librustversion-*.so extra-filename dest CONSUMER dest wrap is compiling)"
else if hasInfix "_emit_hashed_so_extern" pkgText then
  throw "stalwart-rustversion-unit-graph: dest-own hashed extra-filename dest-own (_emit_hashed_so_extern dest-owns librustversion-*.so)"
else if hasInfix "dest unhashed dest .so $_r is dest-copy 267a579b extra-filename omitted unhashed .so dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling dest hashed dest extra-filename dest .so" pkgText then
  throw "stalwart-rustversion-unit-graph: wrap dest-owns hashed extra-filename librustversion-*.so and refuses dest-owned unhashed librustversion.so (class 15 dest rustc E0463)"
else if hasInfix "_libname''\${_consumer_extra}.so" pkgText then
  throw "stalwart-rustversion-unit-graph: dest-own hashed extra-filename dest-own (wrap dest-owns librustversion-*.so extra-filename dest CONSUMER dest wrap is compiling; dest-own hashed extra-filename omitted; dest-own unhashed librustversion.so)"
else if hasInfix "--extern dest-owned=rustversion=/build/source/target/release/deps/librustversion-" pkgText then
  throw "stalwart-rustversion-unit-graph: wrap still emits hashed target/release/deps/librustversion- as dest dest-owned consumer extern (mill 3 ICE resolver_for_lowering_raw on constant_time_eq and castaway)"
else if hasInfix "_new+=(\"--extern\" \"rustversion=$_p\")" pkgText then
  throw "stalwart-rustversion-unit-graph: wrap still emits leftover cargo hashed --extern rustversion=$_p as dest dest-owned consumer extern (mill 3 ICE resolver_for_lowering_raw)"
else if !hasInfix "_refuse_hashed_cargo_deps_dest_owned_consumer_extern" pkgText then
  throw "stalwart-rustversion-unit-graph: wrap must refuse hashed target/release/deps/librustversion- as dest dest-owned consumer extern (mill 3 ICE resolver_for_lowering_raw)"
else if !hasInfix "dest dest-owned consumer --extern hashed target/release/deps/librustversion- refused" pkgText then
  throw "stalwart-rustversion-unit-graph: wrap still emits hashed target/release/deps/librustversion- as dest dest-owned consumer extern (mill 3 ICE resolver_for_lowering_raw)"
else if !hasInfix "_rmeta=\"$_owned_dir/$_libname.rmeta\"" pkgText then
  throw "stalwart-rustversion-unit-graph: wrap dest dest-owned compile must still write dest dest-owned dest unhashed dest $_owned_dir/$_libname.rmeta beside dest unhashed dest $_owned_dir/$_libname.so (keep compiling both .so and .rmeta; dest dest-owned rustversion consumer --extern rewrite emits .so not .rmeta)"
else if !hasInfix "_new+=(\"--extern\" \"rustversion=$_r\")" pkgText then
  throw "stalwart-rustversion-unit-graph: wrap must rewrite leftover hashed --extern rustversion= to dest dest-owned $_r (dest dest-owned unhashed $_owned_dir/$_libname.so dest dest-owned rustversion consumer --extern rewrite emits .so not .rmeta)"
else if !hasInfix "dest dest-owned rustversion consumer --extern rewrite emits .so not .rmeta" pkgText then
  throw "stalwart-rustversion-unit-graph: dest dest-owned rustversion consumer --extern rewrite emits .so not .rmeta"
else if !hasInfix "_dest_own_unhashed_rustversion_extern" pkgText then
  throw "stalwart-rustversion-unit-graph: wrap must dest-own unhashed librustversion.so omit extra-filename dest-own"
else if !hasInfix "dest-own hashed extra-filename omitted" pkgText then
  throw "stalwart-rustversion-unit-graph: wrap must dest-own hashed extra-filename omitted"
else if !hasInfix "/build/rustversion-proc-macro/librustversion.so" pkgText then
  throw "stalwart-rustversion-unit-graph: wrap must dest-own unhashed /build/rustversion-proc-macro/librustversion.so"
else if !hasInfix "cargo unit-graph path proc-macro" pkgText then
  throw "stalwart-rustversion-unit-graph: cargo unit-graph path proc-macro --extern must stay"
else if !hasInfix "omit extra-filename dest-own" pkgText then
  throw "stalwart-rustversion-unit-graph: wrap must omit extra-filename dest-own (class 15 dest rustc E0463 dest-own hashed extra-filename dest-own)"
else if !hasInfix "omit CONSUMER extra-filename dest-own" pkgText then
  throw "stalwart-rustversion-unit-graph: wrap must omit CONSUMER extra-filename dest-own (class 15 dest rustc E0463)"
else if !hasInfix "never dest OUT_DIR .so" pkgText then
  throw "stalwart-rustversion-unit-graph: wrap must never dest OUT_DIR .so"
else if !hasInfix "1.3.2" pkgText then
  throw "stalwart-rustversion-unit-graph: keep stalwart-mail 1.3.2"
else if !hasInfix "1.101.0" pkgText then
  throw "stalwart-rustversion-unit-graph: keep rustc 1.101.0"
else if !rewriteFnCut.found then
  throw "stalwart-rustversion-unit-graph: wrap must define _rewrite_extern_dest_owned_proc_macro"
else if hasInfix leftoverRewriteUseRmeta rewriteBody then
  throw "stalwart-rustversion-unit-graph: dest dest-owned rustversion consumer --extern rewrite emits .so not .rmeta (mill 5 ICE resolver_for_lowering_raw leftover dest dest-owned librustversion.rmeta)"
else if !hasInfix leftoverRewriteUse rewriteBody then
  throw "stalwart-rustversion-unit-graph: leftover hashed --extern rewrite that uses $_owned_dir must live in _rewrite_extern_dest_owned_proc_macro"
else if !hasInfix ownedBind rewriteBeforeLeftover then
  throw "stalwart-rustversion-unit-graph: wrap must set _owned_dir before leftover hashed --extern rewrite that uses $_owned_dir (mill 4 wrap line 617 _owned_dir unbound variable compiling encoding_rs)"
else if !hasInfix "        rustversion|rustversion=*)\n          _crate=rustversion\n          _owned_dir=\"$NIX_BUILD_TOP/$_crate-proc-macro\"\n          _libname=\"lib$_crate\"" pkgText then
  throw "stalwart-rustversion-unit-graph: wrap leftover hashed two-arg --extern rustversion rewrite must bind _owned_dir (same dest dest-owned unhashed dir used by _compile_dest_owned_proc_macro) before leftover rewrite that uses $_owned_dir"
else if hasInfix leftoverHashedExternPath rewriteAfterLeftover then
  throw "stalwart-rustversion-unit-graph: wrap _rewrite_extern_dest_owned_proc_macro still allows hashed leftover --extern rustversion=/build/source/target/release/deps/librustversion- after dest dest-owned rewrite (mill 6 dest rustc E0463 dest dest-owned --extern rustversion=/build/rustversion-proc-macro/librustversion.so still leaves hashed leftover --extern)"
else if !hasInfix skipHashedLeftover rewriteBody then
  throw "stalwart-rustversion-unit-graph: wrap _rewrite_extern_dest_owned_proc_macro missing skip of hashed leftover --extern rustversion=/build/source/target/release/deps/librustversion- (mill 6 dest rustc E0463 dest dest-owned --extern rustversion=/build/rustversion-proc-macro/librustversion.so still leaves hashed leftover --extern)"
else if !hasInfix emitDestOwnedOnSameLeftoverArgv leftoverSkipToContinue then
  throw "stalwart-rustversion-unit-graph: wrap _rewrite_extern_dest_owned_proc_macro mill 7 rewrite-missed: skip hashed leftover --extern without dest dest-owned --extern rustversion=$_owned_dir/$_libname.so on that same leftover argv"
else if mill6SkipCut.found && !hasInfix emitDestOwnedOnSameLeftoverArgv mill6SkipToContinue then
  throw "stalwart-rustversion-unit-graph: wrap _rewrite_extern_dest_owned_proc_macro mill 7 rewrite-missed: mill 6 skip hashed leftover --extern without dest dest-owned --extern rustversion=$_owned_dir/$_libname.so on that same leftover argv"
else if hasInfix "break" leftoverSkipToContinue || (mill6SkipCut.found && hasInfix "break" mill6SkipToContinue) then
  throw "stalwart-rustversion-unit-graph: wrap _rewrite_extern_dest_owned_proc_macro mill 7 rewrite-missed: skip hashed leftover --extern / dest dest-owned rewrite is once-only"
else if hasInfix emitDestOwnedOnSameLeftoverArgv leftoverSkipToContinue && !leftoverEmitHasHelperBefore then
  throw "stalwart-rustversion-unit-graph: leftover rewrite emits dest dest-owned --extern rustversion=$_owned_dir/$_libname.so without calling _ensure_dest_owned_unhashed_so or _compile_dest_owned_proc_macro before that emit (mill 8 dest rustc extern location for rustversion does not exist: /build/rustversion-proc-macro/librustversion.so)"
else if mill6SkipCut.found && hasInfix emitDestOwnedOnSameLeftoverArgv mill6SkipToContinue && !mill6EmitHasHelperBefore then
  throw "stalwart-rustversion-unit-graph: leftover rewrite mill 6 skip hashed leftover --extern emits dest dest-owned --extern rustversion=$_owned_dir/$_libname.so without calling _ensure_dest_owned_unhashed_so or _compile_dest_owned_proc_macro before that emit (mill 8 dest rustc extern location for rustversion does not exist: /build/rustversion-proc-macro/librustversion.so)"
else if hasInfix emitDestOwnedOnSameLeftoverArgv leftoverSkipToContinue && !hasInfix emitDestOwnedOnSameLeftoverArgv rewriteOutsideHashedSkip then
  throw "stalwart-rustversion-unit-graph: wrap leftover rewrite only emits dest dest-owned --extern rustversion=$_owned_dir/$_libname.so on the hashed leftover skip path, and does not also emit dest dest-owned --extern for leftover rustc that consume rustversion without hashed leftover (mill 9 dest rustc E0463 cannot find crate rustversion on castaway and constant_time_eq)"
else if
  (hasInfix emitDestOwnedOnSameLeftoverArgv leftoverSkipToContinue && !hasInfix emitLDependencyOnSameLeftoverArgv leftoverSkipToContinue)
  || (
    mill6SkipCut.found
    && hasInfix emitDestOwnedOnSameLeftoverArgv mill6SkipToContinue
    && !hasInfix emitLDependencyOnSameLeftoverArgv mill6SkipToContinue
  )
  || (
    leftoverConsumeCut.found
    && hasInfix emitDestOwnedOnSameLeftoverArgv leftoverConsumeToDisk
    && !hasInfix emitLDependencyOnSameLeftoverArgv leftoverConsumeToDisk
  )
  || (
    !leftoverConsumeCut.found
    && hasInfix emitDestOwnedOnSameLeftoverArgv rewriteOutsideHashedSkip
    && !hasInfix emitLDependencyOnSameLeftoverArgv rewriteOutsideHashedSkip
  )
then
  throw "stalwart-rustversion-unit-graph: leftover dest dest-owned --extern rustversion=$_owned_dir/$_libname.so emit does not also pass -L dependency=$_owned_dir on that same leftover argv (mill 10 dest rustc E0463 dest dest-owned --extern rustversion=/build/rustversion-proc-macro/librustversion.so on castaway and constant_time_eq keep_extern=1 mill 9 .so exists E0463_LINES=2)"
else if !compileFnCut.found || !compileHasEmitMetadataAndCrateType then
  throw "stalwart-rustversion-unit-graph: wrap _compile_dest_owned_proc_macro missing --emit=metadata or --crate-type proc-macro (mill 11 dest rustc E0463 dest dest-owned --extern and -L dependency present keep_extern=1 mill 9 .so exists E0463_LINES=2)"
else if leftoverDestOwnedEmitMissingRmetaExtern then
  throw "stalwart-rustversion-unit-graph: leftover dest dest-owned emit missing --extern rustversion=$_owned_dir/$_libname.rmeta (mill 11 dest rustc E0463 dest dest-owned --extern and -L dependency present keep_extern=1 mill 9 .so exists E0463_LINES=2)"
else if !compileHasPreferDynamic then
  throw mill12Throw
else if !compileHasOutDir then
  throw mill12Throw
else if !argvFromSkipsOutDir then
  throw mill13Throw
else if !argvFromSkipsCrateType then
  throw mill14Throw
else if !compileHasExternProcMacro then
  throw mill14Throw
else if mill15MissingHashedLeftoverSkip then
  throw mill15Throw
else
  "stalwart-rustversion-unit-graph-ok"
