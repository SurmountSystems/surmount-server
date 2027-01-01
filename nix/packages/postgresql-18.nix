# PostgreSQL 18 tools for dest cargo tests.
# Quoted tools: pg_basebackup, pg_verifybackup, pg_ctl, postgres, psql, initdb.
# Dest gc-root: /tmp/surmount-2-gc-roots/postgresql-18
# Dest cargo looks for POSTGRES_BINDIR or that gc-root /bin.
# Call as: pkgs.callPackage ./postgresql-18.nix { }
# Do not apt-get. Horizon never cargo. Dest rustc stays 1.101.0 wrapRustcWith.
{ pkgs }: pkgs.postgresql_18
