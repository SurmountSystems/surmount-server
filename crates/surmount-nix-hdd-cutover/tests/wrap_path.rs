//! Wrap PATH stays makeBinaryWrapper with rsync, systemd, util-linux, e2fsprogs.
//! Zero Python. Zero bash in the runtime wrap. Reads the Nix package file.

use std::fs;
use std::path::Path;

#[test]
fn wrap_path_is_make_binary_wrapper_rsync_systemd_util_linux_e2fsprogs() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../nix/packages/surmount-nix-hdd-cutover.nix");
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("wrap nix missing at {}: {e}", path.display()));
    assert!(
        text.contains("makeBinaryWrapper"),
        "wrap must use makeBinaryWrapper"
    );
    assert!(text.contains("wrapProgram"), "wrap must call wrapProgram");
    assert!(text.contains("pkgs.rsync"), "{text}");
    assert!(text.contains("pkgs.systemd"), "{text}");
    assert!(text.contains("pkgs.util-linux"), "{text}");
    assert!(text.contains("pkgs.e2fsprogs"), "{text}");
    assert!(
        !text.contains("pkgs.makeWrapper"),
        "runtime wrap must not use pkgs.makeWrapper"
    );
    assert!(
        !text.contains("python3"),
        "wrap must not pull python3: {text}"
    );
    assert!(
        !text.contains("writeShellScript"),
        "runtime wrap must not be bash writeShellScript"
    );
}
