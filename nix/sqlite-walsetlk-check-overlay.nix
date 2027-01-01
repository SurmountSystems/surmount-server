# sqlite 3.54.1 on nixos-unstable-small (f56b7191) already sets
# doCheck = stdenv.hostPlatform.isLinux. Channel checkPhase is unset,
# checkTarget is empty on non-static Linux, and checkFlags only skip
# musl sanitizer fuzzcheck. Default make check still runs
# tclsh testrunner.tcl mdevtest.
#
# Unique remaining FAIL (quoted):
# START=2026-12-08T22:00:03Z END=2026-12-08T22:16:39Z EXIT=1
# Cannot build '/nix/store/agyi37kfqn9x9ns6dlx0rvj65svcaa76-sqlite-3.54.1.drv'
# Reason: builder failed with exit code 2.
# FAILED: All-O0 test/walsetlk.test
#
# Hang class (quoted): SAMPLE=2026-12-09T03:08:12Z mpstat idle 99.39 percent
# for about 4.5 hours on tclsh testrunner.tcl mdevtest ~walsetlk.
# TSTRNNR_OPTS=~walsetlk still starts testrunner.tcl. That is expected:
# the rest of mdevtest must run. The hang is walsetlk.test itself.
#
# Root cause in sqlite 3.54.1 test/walsetlk.test:
# 1. TESTRUNNER: slow. SETLK blocking-lock waits plus testfixture_nb.
# 2. do_test 3.7 sets db2 timeout 0x7FFFFFFF. If the helper never
#    commits, that wait never returns. Nix sandbox pid namespace and
#    missing live sibling process make that hang.
# 3. xSleep_callback also calls breakpoint.
#
# Stream C operator 2026-12-14: doCheck stays true. Exclude ONLY
# walsetlk. Do not skip the whole suite. Do not wait 4.5 hours.
# TSTRNNR_OPTS excludes the job from testrunner. postPatch also
# returns after lock_common.tcl so a missed glob cannot start 3.7.
# testrunner.tcl default_njob reads env NJOB, then nproc * 0.8 capped
# at 20. Set NJOB=32 so checkPhase is 32 jobs, not that cap.
# --jobs is a testrunner switch, not a TSTRNNR_OPTS pattern.
# Do not weaken substituter trust.
final: prev: {
  sqlite = prev.sqlite.overrideAttrs (old: {
    doCheck = true;
    enableParallelBuilding = true;
    enableParallelChecking = true;
    env = (old.env or { }) // {
      NJOB = "32";
    };
    preCheck = (old.preCheck or "") + ''
      export NJOB="''${NIX_BUILD_CORES:-32}"
    '';
    checkFlags =
      let
        prior = old.checkFlags or [ ];
        # Drop a prior TSTRNNR_OPTS so musl ~fuzzcheck-%san is not
        # overwritten by a second assignment. Re-append musl skip if
        # the host is musl.
        withoutTstr = builtins.filter (
          f: !(builtins.isString f && prev.lib.hasPrefix "TSTRNNR_OPTS=" f)
        ) prior;
        muslSkip = if prev.stdenv.hostPlatform.isMusl then "~fuzzcheck-%san" else "";
        skip = if muslSkip == "" then "~walsetlk" else "~walsetlk ${muslSkip}";
      in
      withoutTstr ++ [ "TSTRNNR_OPTS=${skip}" ];
    postPatch = (old.postPatch or "") + ''
      substituteInPlace test/walsetlk.test \
        --replace-fail \
          'ifcapable !wal {finish_test ; return }' \
          'ifcapable !wal {finish_test ; return }
      # Nix sandbox: unique remaining FAIL All-O0 test/walsetlk.test
      # START=2026-12-08T22:00:03Z END=2026-12-08T22:16:39Z EXIT=1
      # hang: db2 timeout 0x7FFFFFFF plus testfixture_nb
      finish_test; return'
    '';
  });
}
