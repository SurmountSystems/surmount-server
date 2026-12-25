# Crane cargo-test PATH for surmount-deploy-host.
# An executable named ssh. Not OpenSSH. Not wrap PATH.
{ writeScriptBin, runtimeShell }:
writeScriptBin "ssh" ''
  #!${runtimeShell}
  echo "surmount-deploy-host crane cargo-test ssh stub" >&2
  exit 127
''
