# Extra-disk Nix sandbox cannot unlink or bind privileged Unix socket
# paths. nixpkgs eternal-terminal 7.1.1 already lists disabledTests for
# ctestCheckHook (--exclude-from-file). Append only the two CTests that
# failed on extra-disk --store (11:48 deploy-dry-run log). Do not skip
# the rest of the suite. Do not change surmount-deploy-host tests.
final: prev: {
  eternal-terminal = prev.eternal-terminal.overrideAttrs (old: {
    disabledTests = (old.disabledTests or [ ]) ++ [
      "et-test.UserSocketOps listen as user cannot unlink privileged path"
      "et-test.PipeSocketHandler listenAsUser throws when path cannot bind"
    ];
  });
}
