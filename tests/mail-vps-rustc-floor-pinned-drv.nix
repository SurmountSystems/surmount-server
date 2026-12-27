# Dest-eval: mail-vps overlay rustc, cargo, clippy, and rustfmt are the
# official-dist 1.101.0 wrapRustcWith pin by .drv identity (same identity
# rustc-floor-check --pinned-drv requires). Fail closed on channel
# 1.99.1, nixpkgs-rust 1.100.1, and unpinned 1.101.0 hashes. Does not
# instantiate mail-vps or dest toplevel.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/mail-vps-rustc-floor-pinned-drv.nix
#
# Instantiate only. Do not nix build. Do not just deploy.
let
  id = import ./rustc-floor-identity-lib.nix;
  inherit (id) hasInfix classifiedViolations;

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
  overlayParts = import ../nix/overlays.nix;
  glibcHeaderGenOverlay = import ../nix/glibc-header-gen-overlay.nix;
  mailHostOverlays = import ../nix/mail-host-overlays.nix {
    surmountPins = overlayParts.pins;
    surmountTzdata = overlayParts.tzdata;
    surmountOverlay = _: _: _: { };
    surmountNoHaskell = overlayParts.noHaskell;
    inherit glibcHeaderGenOverlay;
    system = "x86_64-linux";
  };
  mailPkgs = import nixpkgsSrc {
    system = "x86_64-linux";
    overlays = mailHostOverlays;
  };

  pkgsRust0 = import ../nix/mail-host-rust.nix { system = "x86_64-linux"; };
  horizonOverlay = import ../nix/horizon-rust-1.101.0-overlay.nix;
  pinned = pkgsRust0.appendOverlays [ horizonOverlay ];

  drvOf =
    drv: builtins.unsafeDiscardStringContext (builtins.unsafeDiscardOutputDependency drv.drvPath);

  overlayText = builtins.readFile ../nix/overlays.nix;
  mailHostOverlaysText = builtins.readFile ../nix/mail-host-overlays.nix;
  horizonText = builtins.readFile ../nix/horizon-rust-1.101.0-overlay.nix;
  floorText = builtins.readFile ../nix/rustc-floor-check.nix;

  wantVersion = "1.101.0";
  tools = [
    "rustc"
    "rustc-wrapper"
    "rustc-unwrapped"
    "cargo"
    "clippy"
    "rustfmt"
  ];

  mailTool = name: mailPkgs.${name};
  pinTool = name: pinned.${name};

  versionOf = p: p.version or "";
  nameOf = p: p.name or "";

  mismatch =
    name:
    let
      actual = drvOf (mailTool name);
      want = drvOf (pinTool name);
    in
    if actual == want then null else name + " actual=" + actual + " pin=" + want;

  mismatches = builtins.filter (m: m != null) (map mismatch tools);

  mailListing = builtins.concatStringsSep "\n" (map (name: drvOf (mailTool name)) tools) + "\n";
  pinListing = builtins.concatStringsSep "\n" (map (name: drvOf (pinTool name)) tools) + "\n";
  wrapHits = classifiedViolations mailListing pinListing;

  a1Text = "/nix/store/hcmgmryrfi3v619wgr7kcydxc3nvlnr0-rustc-1.99.1\n";
  oldText = "/nix/store/dddddddddddddddddddddddddddddddd-rustc-1.100.1\n";
  unpinnedText = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-rustc-wrapper-1.101.0\n/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-cargo-1.101.0\n/nix/store/cccccccccccccccccccccccccccccccc-clippy-1.101.0\n/nix/store/ffffffffffffffffffffffffffffffff-rustfmt-1.101.0\n";
  a1Hits = classifiedViolations a1Text pinListing;
  oldHits = classifiedViolations oldText pinListing;
  unpinnedHits = classifiedViolations unpinnedText pinListing;

  hydraCargo = "4w7i8bjhf4kmfbf54ll9ch42gzyjw962";
  hydraRustc = "ywxxzd1zl84wg35v1lxgjxs4s2crlybg";
  channelRustc = "hcmgmryrfi3v619wgr7kcydxc3nvlnr0";

  mailCargoDrv = drvOf mailPkgs.cargo;
  mailRustcDrv = drvOf mailPkgs.rustc;

  rustcSri = "sha256-5LAVy9LMir1Eq3npf4E+n2BTBp7xyzCTgp0vJeGmuu0=";
  cargoSri = "sha256-PjRdJ3NtP9hNoSX22QI8STvOqjqKbVAHyzmIoo+8og4=";
  clippySri = "sha256-9cRRbC5p2VoQ7iED1yNHBlS5uKsXxJmCdzbfUimepA8=";
  rustfmtSri = "sha256-5+nmM29kq/tpMev4b+U/D1ozXZ+Dm34PjgpQrS6pjgU=";

  mail_vps_rustc_floor_pinned_drv_ok = mismatches == [ ] && wrapHits == [ ];
in
if !(builtins.isFunction pkgsRust0.wrapRustcWith) then
  throw "mail-vps-rustc-floor-pinned-drv: wrapRustcWith is not a function"
else if hasInfix ''floorVersion = "1.100.1"'' floorText then
  throw "mail-vps-rustc-floor-pinned-drv: nix/rustc-floor-check.nix floorVersion is still 1.100.1"
else if !hasInfix ''floorVersion = "1.101.0"'' floorText then
  throw "mail-vps-rustc-floor-pinned-drv: nix/rustc-floor-check.nix must set floorVersion = \"1.101.0\""
else if !hasInfix "--pinned-drv" floorText then
  throw "mail-vps-rustc-floor-pinned-drv: nix/rustc-floor-check.nix must keep --pinned-drv"
else if !hasInfix "surmountNoHaskell" mailHostOverlaysText then
  throw "mail-vps-rustc-floor-pinned-drv: mail-host overlay list must include surmountNoHaskell"
else if !hasInfix "wrapRustcWith" overlayText then
  throw "mail-vps-rustc-floor-pinned-drv: mail-vps overlay does not wrap via wrapRustcWith"
else if !hasInfix "official-dist-rustc-1.101.0-cmake-path.nix" overlayText then
  throw "mail-vps-rustc-floor-pinned-drv: mail-vps overlay does not put cmake on wrap PATH"
else if !hasInfix "official-dist-rustc-1.101.0.nix" overlayText then
  throw "mail-vps-rustc-floor-pinned-drv: mail-vps overlay does not call official-dist-rustc-1.101.0.nix"
else if !hasInfix "official-dist-cargo-1.101.0.nix" overlayText then
  throw "mail-vps-rustc-floor-pinned-drv: mail-vps overlay does not call official-dist-cargo-1.101.0.nix"
else if !hasInfix "official-dist-clippy-1.101.0.nix" overlayText then
  throw "mail-vps-rustc-floor-pinned-drv: mail-vps overlay does not call official-dist-clippy-1.101.0.nix"
else if !hasInfix "official-dist-rustfmt-1.101.0.nix" overlayText then
  throw "mail-vps-rustc-floor-pinned-drv: mail-vps overlay does not call official-dist-rustfmt-1.101.0.nix"
else if !hasInfix "wrapRustcWith" horizonText then
  throw "mail-vps-rustc-floor-pinned-drv: horizon overlay does not wrap via wrapRustcWith"
else if !hasInfix "official-dist-rustc-1.101.0-cmake-path.nix" horizonText then
  throw "mail-vps-rustc-floor-pinned-drv: horizon overlay does not put cmake on wrap PATH"
else if (versionOf pinned.rustc) != wantVersion then
  throw (
    "mail-vps-rustc-floor-pinned-drv: pinned wrap.version is not 1.101.0: "
    + versionOf pinned.rustc
  )
else if (nameOf pinned.rustc) != "rustc-wrapper-1.101.0" then
  throw (
    "mail-vps-rustc-floor-pinned-drv: pinned wrap.name is not rustc-wrapper-1.101.0: "
    + nameOf pinned.rustc
  )
else if (versionOf mailPkgs.rustc) == "1.99.1" then
  throw "mail-vps-rustc-floor-pinned-drv: mail-vps rustc.version is channel 1.99.1"
else if (versionOf mailPkgs.cargo) == "1.99.1" then
  throw "mail-vps-rustc-floor-pinned-drv: mail-vps cargo.version is channel 1.99.1"
else if (versionOf mailPkgs.rustc) == "1.100.1" then
  throw "mail-vps-rustc-floor-pinned-drv: mail-vps rustc.version is nixpkgs-rust 1.100.1"
else if (versionOf mailPkgs.cargo) == "1.100.1" then
  throw "mail-vps-rustc-floor-pinned-drv: mail-vps cargo.version is nixpkgs-rust 1.100.1"
else if (versionOf mailPkgs.clippy) == "1.99.1" || (versionOf mailPkgs.clippy) == "1.100.1" then
  throw ("mail-vps-rustc-floor-pinned-drv: mail-vps clippy.version is below floor: " + versionOf mailPkgs.clippy)
else if (versionOf mailPkgs.rustfmt) == "1.99.1" || (versionOf mailPkgs.rustfmt) == "1.100.1" then
  throw (
    "mail-vps-rustc-floor-pinned-drv: mail-vps rustfmt.version is below floor: "
    + versionOf mailPkgs.rustfmt
  )
else if (versionOf mailPkgs.rustc) != wantVersion then
  throw ("mail-vps-rustc-floor-pinned-drv: mail-vps rustc.version is not 1.101.0: " + versionOf mailPkgs.rustc)
else if (nameOf mailPkgs.rustc) != "rustc-wrapper-1.101.0" then
  throw (
    "mail-vps-rustc-floor-pinned-drv: mail-vps rustc.name is not rustc-wrapper-1.101.0: "
    + nameOf mailPkgs.rustc
  )
else if (versionOf mailPkgs.cargo) != wantVersion then
  throw ("mail-vps-rustc-floor-pinned-drv: mail-vps cargo.version is not 1.101.0: " + versionOf mailPkgs.cargo)
else if (versionOf mailPkgs.clippy) != wantVersion then
  throw (
    "mail-vps-rustc-floor-pinned-drv: mail-vps clippy.version is not 1.101.0: "
    + versionOf mailPkgs.clippy
  )
else if (versionOf mailPkgs.rustfmt) != wantVersion then
  throw (
    "mail-vps-rustc-floor-pinned-drv: mail-vps rustfmt.version is not 1.101.0: "
    + versionOf mailPkgs.rustfmt
  )
else if hasInfix hydraCargo mailCargoDrv then
  throw ("mail-vps-rustc-floor-pinned-drv: mail-vps cargo .drv is hydra 1.100.1 4w7i8bjh: " + mailCargoDrv)
else if hasInfix hydraRustc mailRustcDrv then
  throw ("mail-vps-rustc-floor-pinned-drv: mail-vps rustc .drv is hydra 1.100.1 ywxxzd1: " + mailRustcDrv)
else if hasInfix channelRustc mailRustcDrv then
  throw ("mail-vps-rustc-floor-pinned-drv: mail-vps rustc .drv is channel 1.99.1: " + mailRustcDrv)
else if (pinned.rustc-unwrapped.src.outputHash or "") != rustcSri then
  throw "mail-vps-rustc-floor-pinned-drv: pinned rustc src SRI is not dest convert"
else if (pinned.cargo.src.outputHash or "") != cargoSri then
  throw "mail-vps-rustc-floor-pinned-drv: pinned cargo src SRI is not dest convert"
else if (pinned.clippy.src.outputHash or "") != clippySri then
  throw "mail-vps-rustc-floor-pinned-drv: pinned clippy src SRI is not dest convert"
else if (pinned.rustfmt.src.outputHash or "") != rustfmtSri then
  throw "mail-vps-rustc-floor-pinned-drv: pinned rustfmt src SRI is not dest convert"
else if a1Hits == [ ] then
  throw "mail-vps-rustc-floor-pinned-drv: channel 1.99.1 rustc must fail store-path identity"
else if oldHits == [ ] then
  throw "mail-vps-rustc-floor-pinned-drv: nixpkgs-rust 1.100.1 rustc must fail store-path identity"
else if unpinnedHits == [ ] then
  throw "mail-vps-rustc-floor-pinned-drv: unpinned 1.101.0 store hashes must fail until they match the pinned wrap"
else if mismatches != [ ] then
  throw (
    "mail-vps-rustc-floor-pinned-drv: unpinned wrap identity: "
    + builtins.concatStringsSep "; " mismatches
  )
else if wrapHits != [ ] then
  throw (
    "mail-vps-rustc-floor-pinned-drv: unpinned 1.101.0 classified wrap: "
    + builtins.concatStringsSep " " wrapHits
  )
else if !mail_vps_rustc_floor_pinned_drv_ok then
  throw "mail-vps-rustc-floor-pinned-drv: mail-vps overlay compilers are not the pinned wrap"
else
  "mail-vps-rustc-floor-pinned-drv-ok wrap.name="
  + nameOf pinned.rustc
  + " rustc="
  + drvOf pinned.rustc
  + " cargo="
  + drvOf pinned.cargo
  + " clippy="
  + drvOf pinned.clippy
  + " rustfmt="
  + drvOf pinned.rustfmt
