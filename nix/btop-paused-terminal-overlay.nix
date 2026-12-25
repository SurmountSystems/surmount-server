# Overlay pkgs.btop 1.4.8 with aristocratos/btop commit 66f4335e
# (pull request 1863). A paused terminal blocks the runner cout flush.
# wait_idle excludes that blocked time from the 30s stall budget.
# Version stays 1.4.8. Do not change pname. patches starts from
# (old.patches or []).
final: prev: {
  btop = prev.btop.overrideAttrs (old: {
    patches = (old.patches or [ ]) ++ [
      ./patches/btop-paused-terminal-stall.patch
    ];
  });
}
