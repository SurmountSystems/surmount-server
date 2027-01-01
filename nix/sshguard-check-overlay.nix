# sshguard 2.6.0 checkPhase FAIL (quoted dest dest-red):
# FAIL: test-sshg-blocker 4 # expected: release 192.168.2.1 4 32
# not ok 4; 12 PASS, 1 FAIL of 13. Builder exit 2 on
# /nix/store/g6v71djmqw0lg36is9kdf2hb6clsdgwk-sshguard-2.6.0.drv
#
# Root cause in sshguard 2.6.0 src/blocker/blocklist.c:
# unblock_loop sleeps 1 + rand() % (1 + pardon_threshold/2). With
# sshg-blocker -p 1 that is always sleep(1). unblock_expired uses
# now - whenlast > pardontime (strict greater than), so pardon 1s
# needs 2s of wall clock. test-sshg-blocker sets timeout 1, then
# spawn ./sshg-blocker -p 1, then sleep 1 before expecting
# "release 192.168.2.1 4 32". That is a 2s window. IPv6 release
# (test 5) still PASSed after that extra second. Expect TAP timeout
# prints "expected: $line", so the FAIL comment is the release line,
# not the TAP name "block gets released". Older vendor logs of 2.6.0
# have 13 PASS. The test is valid. This is an expect race, not a
# product subnet-mask change.
#
# Stream C: doCheck stays true. Do not skip the 13-test suite.
# sshguard stays default single-address. Do not change -p 1.
final: prev: {
  sshguard = prev.sshguard.overrideAttrs (old: {
    doCheck = true;
    postPatch = (old.postPatch or "") + ''
      substituteInPlace src/blocker/test-sshg-blocker \
        --replace-fail 'set timeout 1' 'set timeout 10'
      substituteInPlace src/blocker/test-sshg-blocker \
        --replace-fail 'sleep 1' 'sleep 2'
    '';
  });
}
