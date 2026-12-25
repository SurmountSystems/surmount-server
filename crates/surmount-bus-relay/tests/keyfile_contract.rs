//! Contract: the key file gate (regular file, owner, mode 0400, non-empty,
//! never /nix/store), credential read, and atomic rotation.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::Path;

use surmount_bus_relay::keyfile::{
    KEY_FILE_MODE, check_key_file_owned, check_key_path_shape, init_key, install_key,
    read_credential,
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

fn is_64_lower_hex(bytes: &[u8]) -> bool {
    bytes.len() == 64 && bytes.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn key_layout(
    tag: &str,
) -> (
    TempDir,
    std::path::PathBuf,
    std::path::PathBuf,
    std::path::PathBuf,
) {
    let dir = TempDir::new(tag).expect("temp dir");
    let lib = dir.path().join("surmount");
    let secrets = lib.join("secrets");
    let key_path = secrets.join("surmount-bus-relay.webhook.sec");
    (dir, lib, secrets, key_path)
}

#[test]
fn init_key_creates_missing_lib_0755_and_secrets_0700() {
    let (_dir, lib, secrets, key_path) = key_layout("init-parents");
    assert!(!lib.exists());
    assert!(!secrets.exists());
    init_key(&key_path, false, None).expect("init-key");
    assert_eq!(fs::metadata(&lib).expect("lib meta").mode() & 0o777, 0o755);
    assert_eq!(
        fs::metadata(&secrets).expect("secrets meta").mode() & 0o777,
        0o700
    );
    let (uid, gid) = owner(&key_path);
    check_key_file_owned(&key_path, uid, gid).expect("init-key file passes the gate");
}

#[test]
fn init_key_writes_64_lowercase_hex_mode_0400() {
    let (_dir, _lib, _secrets, key_path) = key_layout("init-hex");
    init_key(&key_path, false, None).expect("init-key");
    let contents = fs::read(&key_path).expect("read");
    assert!(
        is_64_lower_hex(&contents),
        "init-key must write 64 lowercase hex chars, got len {}",
        contents.len()
    );
    assert_eq!(
        fs::metadata(&key_path).expect("meta").mode() & 0o7777,
        KEY_FILE_MODE
    );
}

#[test]
fn init_key_refuses_overwrite_without_force() {
    let (_dir, _lib, _secrets, key_path) = key_layout("init-no-force");
    init_key(&key_path, false, None).expect("first init-key");
    let first = fs::read(&key_path).expect("read first");
    let error = init_key(&key_path, false, None).expect_err("second init-key without force");
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&key_path).expect("read after refuse"), first);
}

#[test]
fn init_key_overwrites_with_force_through_install_key() {
    let (_dir, _lib, secrets, key_path) = key_layout("init-force");
    init_key(&key_path, false, None).expect("first init-key");
    let first = fs::read(&key_path).expect("read first");
    init_key(&key_path, true, None).expect("init-key --force");
    let second = fs::read(&key_path).expect("read second");
    assert!(is_64_lower_hex(&first));
    assert!(is_64_lower_hex(&second));
    assert_ne!(first, second);
    assert_eq!(
        fs::metadata(&key_path).expect("meta").mode() & 0o7777,
        KEY_FILE_MODE
    );
    let leftovers: Vec<_> = fs::read_dir(&secrets)
        .expect("list")
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with('.'))
        .collect();
    assert!(leftovers.is_empty());
    let (uid, gid) = owner(&key_path);
    check_key_file_owned(&key_path, uid, gid).expect("forced key passes the gate");
}

#[test]
fn init_key_fails_closed_if_secrets_more_open_than_0700() {
    let (_dir, lib, secrets, key_path) = key_layout("init-open-secrets");
    fs::create_dir_all(&lib).expect("lib");
    fs::set_permissions(&lib, fs::Permissions::from_mode(0o755)).expect("lib mode");
    fs::create_dir(&secrets).expect("secrets");
    fs::set_permissions(&secrets, fs::Permissions::from_mode(0o755)).expect("open secrets");
    let error = init_key(&key_path, false, None).expect_err("open secrets");
    assert!(!key_path.exists());
    let text = error.to_string();
    assert!(
        text.contains("0700") || text.contains("more open"),
        "fail-closed message must name 0700, got {text}"
    );
}
