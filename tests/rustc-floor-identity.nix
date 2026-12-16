# Dest-contract: rustc floor is store-path identity, not version strings.
# File-read plus fixture identity. Does not instantiate the mail-vps
# toplevel (one nixosConfiguration, deployed to host surmount-1).
#
#   nix --option builders '' --option max-jobs 0 eval --raw --file tests/rustc-floor-identity.nix
#
# Red sibling (must throw, non-zero):
#   nix --option builders '' --option max-jobs 0 eval --raw --file tests/rustc-floor-identity-1.99.1.nix
#
# Instantiate only. Do not nix build. Do not just deploy.
let
  id = import ./rustc-floor-identity-lib.nix;
  inherit (id)
    hasInfix
    classifiedViolations
    isAllowed
    storePathsIn
    afterFirst
    beforeFirst
    ;
  libSrc = builtins.readFile ../crates/surmount-rustc-floor-check/src/lib.rs;
  nixSrc = builtins.readFile ../nix/rustc-floor-check.nix;
  flakeSrc = builtins.readFile ../flake.nix;
  floorTests = builtins.readFile ../crates/surmount-rustc-floor-check/tests/floor.rs;
  cliTests = builtins.readFile ../crates/surmount-rustc-floor-check/tests/cli.rs;
  allowedText = builtins.readFile ../crates/surmount-rustc-floor-check/testdata/allowed-1.100.1.txt;
  greenText = builtins.readFile ../crates/surmount-rustc-floor-check/testdata/floor-1.100.1.txt;
  a1Text = builtins.readFile ../crates/surmount-rustc-floor-check/testdata/a1-jyzy9hc-1.99.1.txt;
  spoofText = builtins.readFile ../crates/surmount-rustc-floor-check/testdata/spoof-1.100.1-wrong-hash.txt;
  a1Rustc = "/nix/store/hcmgmryrfi3v619wgr7kcydxc3nvlnr0-rustc-1.99.1";
  a1Cargo = "/nix/store/qcvz2m54clyc8ay5p072yaks19wyq9hw-cargo-1.99.1";
  a1Wrapper = "/nix/store/7ab7f0igrr7w2qj5j1kgfcql2xmzkrxg-rustc-wrapper-1.99.1";
  pinRustc = "/nix/store/11111111111111111111111111111111-rustc-1.100.1";
  spoofRustc = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-rustc-1.100.1";
  greenHits = classifiedViolations greenText allowedText;
  a1Hits = classifiedViolations a1Text allowedText;
  spoofHits = classifiedViolations spoofText allowedText;
  allowedSet = storePathsIn allowedText;
  ciBody = beforeFirst "\n        in\n" (afterFirst ''name = "surmount-ci"'' flakeSrc);
in
if !hasInfix "store_path_is_allowed" libSrc then
  throw "floor ELF must compare classified store paths by store_path_is_allowed identity"
else if !hasInfix "prefix/equal" libSrc then
  throw "floor ELF must allow prefix-or-equal of a pinned store path"
else if hasInfix "version_meets_floor" libSrc then
  throw "floor ELF must not use version_meets_floor for pass/fail"
else if !hasInfix "--allowed" libSrc then
  throw "floor ELF must take --allowed pinned store paths"
else if !hasInfix "pkgs.closureInfo" nixSrc then
  throw "nix/rustc-floor-check.nix must walk toplevels via pkgs.closureInfo"
else if !hasInfix "surmount-rustc-floor-check" nixSrc then
  throw "nix/rustc-floor-check.nix builder must be the floor-check ELF"
else if !hasInfix "builder = \"\${bin}/bin/surmount-rustc-floor-check\"" nixSrc then
  throw "nix/rustc-floor-check.nix builder must be the floor-check ELF path"
else if !hasInfix "derivation {" nixSrc then
  throw "nix/rustc-floor-check.nix must use derivation so the ELF is the builder"
else if hasInfix "stdenvNoCC.mkDerivation" nixSrc then
  throw "nix/rustc-floor-check.nix must not use stdenvNoCC.mkDerivation (bash keeps --listing)"
else if hasInfix "runCommand" nixSrc then
  throw "nix/rustc-floor-check.nix must not use runCommand (bash-in-nix)"
else if !hasInfix "checkToplevel" nixSrc then
  throw "nix/rustc-floor-check.nix must export checkToplevel"
else if !hasInfix "store-paths" nixSrc then
  throw "nix/rustc-floor-check.nix must read closureInfo store-paths"
else if !hasInfix "rustc-floor-mail-vps" flakeSrc then
  throw "flake.nix must wire rustc-floor-mail-vps"
else if hasInfix "rustc-floor-surmount-1" flakeSrc then
  throw "flake.nix must not alias the mail-vps toplevel as rustc-floor-surmount-1"
else if !hasInfix "checkToplevel" flakeSrc then
  throw "flake.nix must call checkToplevel for the live mail-vps toplevel"
else if !hasInfix "import ./tests/rustc-floor-identity.nix" flakeSrc then
  throw "flake.nix must wire tests/rustc-floor-identity.nix"
else if !hasInfix "import ./tests/rustc-floor-identity-1.99.1.nix" flakeSrc then
  throw "flake.nix must wire tests/rustc-floor-identity-1.99.1.nix"
else if !hasInfix "tryEval" flakeSrc then
  throw "flake.nix must tryEval the 1.99.1 identity dest-eval so it must throw"
else if
  !hasInfix "rustcFloor.destTests\n              rustc-floor-identity\n              rustc-floor-identity-a1\n              rustc-floor-mail-vps" flakeSrc
then
  throw "checks.x86_64-linux.ci constituents must include destTests, identity dest-evals, and the one mail-vps floor check"
else if !hasInfix "rustc-floor-mail-vps" ciBody then
  throw "checks.x86_64-linux.ci aggregate must include rustc-floor-mail-vps"
else if !hasInfix "rustc-floor-identity" ciBody then
  throw "checks.x86_64-linux.ci aggregate must include rustc-floor-identity"
else if !hasInfix "rustc-floor-identity-a1" ciBody then
  throw "checks.x86_64-linux.ci aggregate must include rustc-floor-identity-a1"
else if !hasInfix "rootPaths = [ toplevel ]" nixSrc then
  throw "checkToplevel must walk the real toplevel via closureInfo rootPaths"
else if !hasInfix "overlayPkgs.cargo" flakeSrc then
  throw "flake.nix floor pins must use mkPkgsBare overlay cargo (official-dist 1.100.1)"
else if !hasInfix "overlayPkgs.rustc-unwrapped" flakeSrc then
  throw "flake.nix floor pins must use mkPkgsBare overlay rustc-unwrapped"
else if !hasInfix "official-dist-cargo-1.100.1.nix" flakeSrc then
  throw "flake.nix floor pins must call official-dist-cargo-1.100.1.nix"
else if !hasInfix "mkPkgsBare" flakeSrc then
  throw "flake.nix floor pins must use mkPkgsBare overlay rustc, not host-channel pkgs.rustc"
else if !hasInfix "a1-jyzy9hc-1.99.1.txt" floorTests then
  throw "crate dest-tests must fail the A1 1.99.1 listing"
else if !hasInfix "spoof-1.100.1-wrong-hash.txt" floorTests then
  throw "crate dest-tests must fail a 1.100.1 name with a different store hash"
else if !hasInfix "a1-jyzy9hc-1.99.1.txt" cliTests then
  throw "CLI dest-tests must fail the A1 1.99.1 listing"
else if !hasInfix "spoof-1.100.1-wrong-hash.txt" cliTests then
  throw "CLI dest-tests must fail spoof 1.100.1 wrong hash"
else if greenHits != [ ] then
  throw (
    "fixture of only 1.100.1 identity paths must stay empty: " + builtins.concatStringsSep " " greenHits
  )
else if a1Hits == [ ] then
  throw "closure containing 1.99.1 rustc/cargo paths must fail store-path identity"
else if !(hasInfix a1Rustc (builtins.concatStringsSep " " a1Hits)) then
  throw ("1.99.1 identity fail must name A1 rustc: " + builtins.concatStringsSep " " a1Hits)
else if !(hasInfix a1Cargo (builtins.concatStringsSep " " a1Hits)) then
  throw ("1.99.1 identity fail must name A1 cargo: " + builtins.concatStringsSep " " a1Hits)
else if !(hasInfix a1Wrapper (builtins.concatStringsSep " " a1Hits)) then
  throw ("1.99.1 identity fail must name A1 rustc-wrapper: " + builtins.concatStringsSep " " a1Hits)
else if spoofHits == [ ] then
  throw "1.100.1 names with a different store hash must fail identity"
else if !(hasInfix spoofRustc (builtins.concatStringsSep " " spoofHits)) then
  throw (
    "spoof identity fail must name the wrong-hash rustc: " + builtins.concatStringsSep " " spoofHits
  )
else if hasInfix a1Rustc allowedText then
  throw "allowed-1.100.1.txt must not contain A1 rustc-1.99.1 identity"
else if !hasInfix pinRustc allowedText then
  throw "allowed-1.100.1.txt must contain the fixture rustc-1.100.1 pin"
else if !(isAllowed (pinRustc + "/bin/rustc") allowedSet) then
  throw "prefix-or-equal of a pinned rustc path must pass store-path identity"
else if isAllowed (spoofRustc + "/bin/rustc") allowedSet then
  throw "prefix of a wrong-hash rustc-1.100.1 must fail store-path identity"
else if isAllowed a1Rustc allowedSet then
  throw "A1 rustc-1.99.1 must fail store-path identity (not version parse)"
else
  "rustc-floor-identity-ok"
