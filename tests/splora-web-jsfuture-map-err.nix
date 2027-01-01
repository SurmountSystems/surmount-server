# Pin 79e0cae frontend/web/src/browser.rs leaves JsFuture::await
# map_err closures untyped. rustc 1.100.1 fails the trunk drv with
# error[E0282]: type annotations needed at src/browser.rs:125:19.
# Unique remaining of
# /nix/store/56996fnw0dh9300mhls6pfb732fcq6j0-splora-web-trunk-0.1.0.drv.
# The trunk-only preConfigure must substitute |_: wasm_bindgen::JsValue|
# after .await. Do not edit the Splora git tree.
#
#   nix --option builders '' --option max-jobs 0 eval --file tests/splora-web-jsfuture-map-err.nix --raw
#   nix-instantiate --eval --strict tests/splora-web-jsfuture-map-err.nix
let
  text = builtins.readFile ../nix/packages/splora-web.nix;
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
in
if !(hasInfix "error[E0282]" text || hasInfix "E0282" text) then
  throw "splora-web-jsfuture-map-err: nix/packages/splora-web.nix must quote rustc E0282 (type annotations needed at src/browser.rs:125)"
else if !(hasInfix "src/browser.rs:125" text) then
  throw "splora-web-jsfuture-map-err: nix/packages/splora-web.nix must quote src/browser.rs:125"
else if !(hasInfix "substituteInPlace frontend/web/src/browser.rs" text) then
  throw "splora-web-jsfuture-map-err: trunk preConfigure must substituteInPlace frontend/web/src/browser.rs"
else if !(hasInfix "|_: wasm_bindgen::JsValue| ClientError::MissingSigner" text) then
  throw "splora-web-jsfuture-map-err: substitute must annotate JsFuture map_err with |_: wasm_bindgen::JsValue|"
else if !(hasInfix "map_err(|_| ClientError::MissingSigner)" text) then
  throw "splora-web-jsfuture-map-err: substitute must target the untyped .await map_err(|_| ClientError::MissingSigner) site"
else
  "splora-web-jsfuture-map-err-ok"
