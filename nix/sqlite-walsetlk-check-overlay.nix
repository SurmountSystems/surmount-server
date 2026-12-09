# Extra-disk sqlite-3.54.1 must not run serial testrunner.tcl mdevtest.
# SAMPLE=`2026-12-09T03:08:12Z` mpstat idle 99.39 percent for about 4.5
# hours on tclsh testrunner.tcl mdevtest ~walsetlk. TSTRNNR_OPTS=~walsetlk
# still starts that runner. One core utilization is a de facto failure
# mode. Operator 2026-12-09: extra-disk sqlite-3.54.1 must not run that
# checkPhase. Prefer doCheck = false. Do not weaken substituter trust.
#
# Earlier recapture START=`2026-12-08T22:00:03Z` END=`2026-12-08T22:16:39Z`
# EXIT=1 unique remaining was walsetlk.test:
# Cannot build '/nix/store/agyi37kfqn9x9ns6dlx0rvj65svcaa76-sqlite-3.54.1.drv'
# Reason: builder failed with exit code 2.
# FAILED: All-O0 test/walsetlk.test
final: prev: {
  sqlite = prev.sqlite.overrideAttrs (_old: {
    doCheck = false;
  });
}
