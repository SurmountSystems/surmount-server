# Shared headless flags for dest (surmount-2) and mail-vps.
# Upstream xdg.mime, xdg.icons, and xdg.sounds default on and put
# shared-mime-info, hicolor-icon-theme, and sound-theme-freedesktop on
# system.path. documentation.man.enable defaults on and puts man-db
# there. Do not rebind python3.
{
  lib,
  options,
  ...
}:
{
  xdg = {
    mime.enable = false;
    icons.enable = false;
    sounds.enable = false;
    portal.enable = false;
  }
  // lib.optionalAttrs (options.xdg ? autostart) { autostart.enable = false; }
  // lib.optionalAttrs (options.xdg ? menus) { menus.enable = false; };

  documentation.enable = false;
  documentation.doc.enable = false;
  documentation.info.enable = false;
  documentation.man.enable = false;

  environment.defaultPackages = [ ];
  fonts.fontconfig.enable = false;
}
