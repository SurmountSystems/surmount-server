# Dest-eval: mkPkgsBare overlays omit horizon-rust-1.100.1-overlay.nix.
# mkPkgsBare glib.drvPath equals unoverlaid nixpkgs glib.drvPath.
# deploy-host-nix nix_2_36.drvPath equals unoverlaid nixVersions.nix_2_36.drvPath.
# --file against the dest working tree. Not git+file of HEAD. Not a
# path: flake of this checkout. Does not instantiate
# nixosConfigurations.mail-vps.config.system.build.toplevel.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/mkpkgsbare-no-rust-overlay.nix
#
# Instantiate only. Do not nix build. Do not just deploy.
let
  id = import ./rustc-floor-identity-lib.nix;
  inherit (id) hasInfix afterFirst beforeFirst;

  flakeText = builtins.readFile ../flake.nix;
  deployHostNixText = builtins.readFile ../nix/packages/deploy-host-nix.nix;
  mkPkgsBareBody = beforeFirst "mkPatchedDeployRs" (afterFirst "mkPkgsBare =" flakeText);

  lock = builtins.fromJSON (builtins.readFile ../flake.lock);
  fetchLocked =
    inputName:
    let
      n = lock.nodes.${lock.nodes.root.inputs.${inputName}}.locked;
    in
    builtins.fetchTree {
      type = n.type;
      owner = n.owner;
      repo = n.repo;
      rev = n.rev;
      narHash = n.narHash;
    };

  nixpkgsSrc = fetchLocked "nixpkgs";
  system = "x86_64-linux";
  overlayApplied = hasInfix "horizon-rust-1.100.1-overlay.nix" mkPkgsBareBody;
  overlays = if overlayApplied then [ (import ../nix/horizon-rust-1.100.1-overlay.nix) ] else [ ];
  pkgsBare = import nixpkgsSrc {
    inherit system;
    inherit overlays;
  };
  unoverlaid = import nixpkgsSrc { inherit system; };
  deployHostNix = import ../nix/packages/deploy-host-nix.nix { pkgs = pkgsBare; };
  unoverlaidNix = unoverlaid.nixVersions.nix_2_36;
  glibBare = builtins.unsafeDiscardStringContext pkgsBare.glib.drvPath;
  glibStock = builtins.unsafeDiscardStringContext unoverlaid.glib.drvPath;
  nixBare = builtins.unsafeDiscardStringContext deployHostNix.drvPath;
  nixStock = builtins.unsafeDiscardStringContext unoverlaidNix.drvPath;
in
if overlayApplied then
  throw "mkPkgsBare overlays must omit nix/horizon-rust-1.100.1-overlay.nix"
else if hasInfix "plus nix/horizon-rust-1.100.1-overlay.nix" deployHostNixText then
  throw "deploy-host-nix.nix must not say mkPkgsBare applies the rust overlay"
else if glibBare != glibStock then
  throw ("mkPkgsBare glib.drvPath is not unoverlaid nixpkgs glib: " + glibBare + " vs " + glibStock)
else if nixBare != nixStock then
  throw (
    "deploy-host-nix nix_2_36.drvPath is not unoverlaid nixVersions.nix_2_36: "
    + nixBare
    + " vs "
    + nixStock
  )
else
  "mkpkgsbare-no-rust-overlay-ok glib=" + glibBare + " nix=" + nixBare
