# pcsclite 2.5.3 ships etc/pcscd.service.in without @requires_polkit@.
# The unit file uses @polkit_dependencies@. A postPatch that runs
# substituteInPlace --replace-fail on @requires_polkit@ fails in
# patchPhase, because those bytes are not in the file.
#
# noHaskellOverlay still appends that substitute. This file is merged
# after that attribute, so this pcsclite replaces it. postPatch is the
# earlier postPatch. If the failing substitute text is already in
# postPatch, it is removed. Nothing is written in its place. The
# upstream unit file stays as shipped. No polkit unit line is added.
# The nixpkgs meson flag -Dpolkit=false stays. pcsclite stays.
# libfido2 is not edited.
#
# mkdir of the doc output is the same directory the mail-host override
# already created. That is not a change to the service file.
final: prev: {
  pcsclite = prev.pcsclite.overrideAttrs (old: {
    postPatch =
      let
        prior = old.postPatch or "";
        stale = ''
          substituteInPlace etc/pcscd.service.in \
            --replace-fail '@requires_polkit@' ""
        '';
      in
      builtins.replaceStrings [ stale ] [ "" ] prior;
    postInstall = (old.postInstall or "") + ''
      mkdir -p "$doc"
    '';
    # Muon writes an absolute includedir/libdir into the .pc file but keeps
    # the ${prefix}/ prefix, and the multiple-outputs hook then rewrites
    # ${prefix} to the dev output, leaving a doubled store path
    # (e.g. <dev>//nix/store/<dev>/include). sbctl's cgo build of
    # go-piv/piv-go then fails: pcsclite.h not found. Repair after fixup,
    # once the .pc files have been moved and patched. Same repair as dbus.
    postFixup = (old.postFixup or "") + ''
      for pc in "$dev"/lib/pkgconfig/*.pc "$dev"/share/pkgconfig/*.pc; do
        [ -f "$pc" ] || continue
        tmp=$(mktemp)
        while IFS= read -r line || [ -n "$line" ]; do
          case "$line" in
            *//nix/store/*)
              key=''${line%%=*}
              val=''${line#*=}
              tail=''${val##*/nix/store/}
              printf '%s=/nix/store/%s\n' "$key" "$tail"
              ;;
            *)
              printf '%s\n' "$line"
              ;;
          esac
        done < "$pc" > "$tmp"
        mv "$tmp" "$pc"
      done
    '';
  });
  # sbctl 0.18 lists asciidoc (a2x) in nativeBuildInputs for its man pages,
  # but asciidoc needs python3, which this host's eval refuses, so the
  # tryEval input filters drop it and postBuild stops: a2x: command not
  # found. Skip only the man-page generation and installation; the sbctl
  # binary and shell completions stay. Do not add asciidoc or python.
  sbctl = prev.sbctl.overrideAttrs (old: {
    postBuild = "true";
    postInstall =
      prev.lib.replaceStrings
        [
          "installManPage docs/sbctl.conf.5 docs/sbctl.8
"
        ]
        [ "" ]
        (old.postInstall or "");
  });
}
