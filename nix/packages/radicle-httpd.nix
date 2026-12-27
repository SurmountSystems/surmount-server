# Surmount radicle-httpd package pins for L2-REG.
# Search is PostgreSQL full-text search (generated tsvector, GIN).
# searchBackend is postgresql-fts only. Horizon NEVER cargo. This file
# does not invoke cargo, rustc, or an interpreter. L2-REG enrolls
# pkgs.surmount-radicle-httpd. Do not edit flake.nix from T4.
#
# Explorer pin (spec 5.1): SurmountSystems/radicle-explorer at
# 4b1b4b043a7089aac1fe08bc88142228fb48b7e9. The explorer checkout is
# not on this machine; this pin records the revision for L2-REG.
# Local checkout (horizon): /home/hunter/Projects/surmount/forks/radicle-explorer
# Dest checkout: /home/nixbuilder/forks/radicle-explorer
# Git on PATH is pkgs.surmount-git (2.54+), same package as Heartwood,
# the Git Bolt verifier, and backup checks.
#
# Bin is radicle-httpd. User and unit are surmount-radicle-httpd.
# Socket is /run/surmount-radicle-httpd/http.sock.

{
  lib,
  git ? { version = "0"; },
}:
let
  minGitVersion = "2.54";

  gitFloor =
    gitPkg:
    if lib.versionAtLeast (gitPkg.version or "0") minGitVersion then
      gitPkg
    else
      throw "git_closure_at_least_2_54: Git ${gitPkg.version or "missing"} is older than ${minGitVersion}. Source-build Git ${minGitVersion}+ and register it as pkgs.surmount-git.";
in
{
  pname = "surmount-radicle-httpd";
  version = "0.1.0+surmount";
  rustcVersion = "1.101.0";
  wrapRustcWith = "1.101.0";
  searchBackend = "postgresql-fts";
  bins = [ "radicle-httpd" ];
  inherit gitFloor minGitVersion;
  surmount-git = gitFloor git;
  explorer = {
    owner = "SurmountSystems";
    repo = "radicle-explorer";
    url = "https://github.com/SurmountSystems/radicle-explorer";
    rev = "4b1b4b043a7089aac1fe08bc88142228fb48b7e9";
    ref = null;
    tag = null;
    localFork = "/home/hunter/Projects/surmount/forks/radicle-explorer";
    destFork = "/home/nixbuilder/forks/radicle-explorer";
  };
  httpd = {
    owner = "SurmountSystems";
    repo = "radicle-httpd";
    url = "https://github.com/SurmountSystems/radicle-httpd";
    bin = "radicle-httpd";
    socket = "/run/surmount-radicle-httpd/http.sock";
    user = "surmount-radicle-httpd";
  };
  git = {
    minVersion = minGitVersion;
    consumers = [
      "heartwood"
      "radicle-httpd"
      "surmount-git-bolt-verifier"
      "backup"
    ];
    sourceBuildIfOlder = true;
  };
  search = {
    backend = "postgresql-fts";
    schema = "heartwood";
    table = "search_documents";
    generatedTsvector = true;
    gin = true;
    publicFilter = "visibility = 'public'";
  };
  note = ''
    L2-REG enrolls this file as pkgs.surmount-radicle-httpd from
    nix/packages/radicle-httpd.nix. wrapRustcWith is 1.101.0. Search is
    postgresql-fts. Prefer the explorer GitHub rev
    4b1b4b043a7089aac1fe08bc88142228fb48b7e9 when that fork exists.
  '';
  meta = {
    description = "Surmount radicle-httpd (PostgreSQL FTS, unix socket, public repos only)";
    homepage = "https://github.com/SurmountSystems/radicle-httpd";
    license = lib.licenses.mit;
  };
}
