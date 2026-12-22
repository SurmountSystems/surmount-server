//! Remote Nix `--option system-features` for a surmount-2 build.
//!
//! Stock Nix 2.34 on surmount-2 advertises only the default features
//! and has no extra-system-features. The remote build therefore names
//! gccarch-x86-64-v2, gccarch-x86-64-v3, and gccarch-x86-64-v4 itself.

pub const REMOTE_SYSTEM_FEATURES: &str =
    "benchmark big-parallel kvm nixos-test gccarch-x86-64-v2 gccarch-x86-64-v3 gccarch-x86-64-v4";
