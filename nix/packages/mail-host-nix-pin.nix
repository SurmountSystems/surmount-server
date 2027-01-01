# Mail-host upstream Nix tarball pin (currently 2.36.0, the latest upstream release).
#
# Realized on surmount-1 as
# /nix/store/4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0
# (`nix (Nix) 2.36.0`; ldd has no libsentry.so). Vendor
# determinate-nix-3.24.2 is missing libsentry.so and is not this pin.
#
# Store path is a string, not a Nix path, so flake eval on horizon
# does not require that path. Runtime on surmount-1 execs it.
#
# Do not import glibc-2.44-overlay.nix here. Host nixpkgs glibc is already 2.44.
{
  storeDir = "/nix/store/4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0";
  nix = "/nix/store/4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0/bin/nix";
}
