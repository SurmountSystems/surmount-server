//! Contract: the key file gate (regular file, owner, mode 0400, non-empty,
//! never /nix/store), credential read, and atomic rotation.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::Path;

use surmount_bus_relay::keyfile::{
    KEY_FILE_MODE, check_key_file_owned, check_key_path_shape, install_key, read_credential,
};
use surmount_bus_relay::signature::{SigningKey, signature_header};
use surmount_bus_relay::testing::TempDir;

const KEY: &[u8] = b"0123456789abcdef0123456789abcdef-test\n";

fn owner(path: &Path) -> (u32, u32) {
    let meta = fs::symlink_metadata(path).expect("metadata");
    (meta.uid(), meta.gid())
}

fn write_mode(path: &Path, contents: &[u8], mode: u32) {
    fs::write(path, contents).expect("write");
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("chmod");
}

#[test]
fn accepts_only_the_expected_owner_and_mode_0400() {
    let dir = TempDir::new("key-ok").expect("temp dir");
    let path = dir.path().join("surmount-bus-relay.webhook.sec");
    write_mode(&path, KEY, 0o400);
    let (uid, gid) = owner(&path);
    check_key_file_owned(&path, uid, gid).expect("0400 owner match");
    let wrong_owner = check_key_file_owned(&path, uid.wrapping_add(1), gid).expect_err("uid");
    assert!(wrong_owner.contains("owner"));
    let wrong_group = check_key_file_owned(&path, uid, gid.wrapping_add(1)).expect_err("gid");
    assert!(wrong_group.contains("owner"));
}

#[test]
fn refuses_every_other_mode() {
    let dir = TempDir::new("key-mode").expect("temp dir");
    let path = dir.path().join("k.sec");
    for mode in [0o600, 0o440, 0o444, 0o640, 0o404, 0o500] {
        write_mode(&path, KEY, 0o600);
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).expect("chmod");
        let (uid, gid) = owner(&path);
        let error = check_key_file_owned(&path, uid, gid).expect_err("mode refused");
        assert!(error.contains("mode"), "{mode:o}: {error}");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).expect("reset");
    }
}

#[test]
fn refuses_symlink_empty_missing_relative_and_store_paths() {
    let dir = TempDir::new("key-shape").expect("temp dir");
    let target = dir.path().join("target.sec");
    write_mode(&target, KEY, 0o400);
    let link = dir.path().join("link.sec");
    symlink(&target, &link).expect("symlink");
    let (uid, gid) = owner(&target);
    assert!(
        check_key_file_owned(&link, uid, gid)
            .expect_err("symlink")
            .contains("symlink")
    );

    let empty = dir.path().join("empty.sec");
    write_mode(&empty, b"", 0o400);
    assert!(
        check_key_file_owned(&empty, uid, gid)
            .expect_err("empty")
            .contains("empty")
    );

    assert!(check_key_file_owned(&dir.path().join("missing.sec"), uid, gid).is_err());
    assert!(
        check_key_path_shape(Path::new("relative/k.sec"))
            .expect_err("relative")
            .contains("absolute")
    );
    assert!(
        check_key_path_shape(Path::new("/nix/store/aaaa-k.sec"))
            .expect_err("store")
            .contains("/nix/store")
    );
}

#[test]
fn install_writes_mode_0400_trimmed_and_replaces_atomically() {
    let dir = TempDir::new("key-install").expect("temp dir");
    let path = dir.path().join("surmount-bus-relay.webhook.sec");
    install_key(&path, KEY, None).expect("install");
    assert_eq!(fs::read(&path).expect("read"), KEY.trim_ascii_end());
    assert_eq!(
        fs::metadata(&path).expect("meta").mode() & 0o7777,
        KEY_FILE_MODE
    );
    let (uid, gid) = owner(&path);
    check_key_file_owned(&path, uid, gid).expect("installed key passes the gate");

    let rotated = b"fedcba9876543210fedcba9876543210-test";
    install_key(&path, rotated, None).expect("rotate");
    assert_eq!(fs::read(&path).expect("read"), rotated);
    assert_eq!(
        fs::metadata(&path).expect("meta").mode() & 0o7777,
        KEY_FILE_MODE
    );
    let leftovers: Vec<_> = fs::read_dir(dir.path())
        .expect("list")
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with('.'))
        .collect();
    assert!(leftovers.is_empty());
}

#[test]
fn install_refuses_short_keys_and_store_paths() {
    let dir = TempDir::new("key-short").expect("temp dir");
    let path = dir.path().join("k.sec");
    let error = install_key(&path, b"short-test-key\n", None).expect_err("short");
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    assert!(!path.exists());
    let control =
        install_key(&path, b"0123456789abcdef\x000123456789abcdef", None).expect_err("ctl");
    assert_eq!(control.kind(), std::io::ErrorKind::InvalidInput);
    let store = install_key(Path::new("/nix/store/aaaa-k.sec"), KEY, None).expect_err("store");
    assert_eq!(store.kind(), std::io::ErrorKind::InvalidInput);
}

#[test]
fn credential_read_trims_trailing_whitespace() {
    let dir = TempDir::new("key-cred").expect("temp dir");
    fs::write(
        dir.path().join("webhook-key"),
        b"surmount-bus-relay-test-key\r\n",
    )
    .expect("write");
    let from_credential = read_credential(dir.path(), "webhook-key").expect("read");
    let direct = SigningKey::from_file_contents(b"surmount-bus-relay-test-key").expect("key");
    assert_eq!(
        signature_header(&from_credential, 1, b"{}"),
        signature_header(&direct, 1, b"{}")
    );
    assert!(read_credential(dir.path(), "../webhook-key").is_err());
    fs::write(dir.path().join("blank"), b"\n").expect("write");
    assert!(read_credential(dir.path(), "blank").is_err());
}
