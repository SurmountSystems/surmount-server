//! Heartwood 7.6 / T10: vaultwarden_per_host_tokens
//! Tokens from either host verify on both. Each private key stays local.

mod common;

use std::fs;
use std::process::Command;

use surmount_vaultwarden_migrate::{
    copy_rsa_key, init_host_token_key, private_key_path, publish_token_public_key, reuse_rsa_key,
    sign_host_token, verify_host_token,
};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_surmount-vaultwarden-migrate")
}

#[test]
fn vaultwarden_per_host_tokens() {
    let root = common::temp_dir("tokens");
    let host1 = root.join("host1");
    let host2 = root.join("host2");
    fs::create_dir_all(&host1).unwrap();
    fs::create_dir_all(&host2).unwrap();

    let copy_err = copy_rsa_key(&host1, &host2);
    assert!(
        copy_err.is_err(),
        "copying rsa_key between hosts must fail closed"
    );
    let copy_msg = copy_err.unwrap_err().to_string();
    assert!(
        copy_msg.contains("rsa_key"),
        "fail-closed error must name rsa_key, got {copy_msg}"
    );

    let reuse_err = reuse_rsa_key(&host1, &host2);
    assert!(
        reuse_err.is_err(),
        "reusing another host rsa_key must fail closed"
    );

    let cli = Command::new(bin())
        .args([
            "copy-rsa-key",
            "--from",
            host1.to_str().unwrap(),
            "--to",
            host2.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_ne!(
        cli.status.code(),
        Some(0),
        "CLI copy-rsa-key must fail closed"
    );

    let k1 = init_host_token_key(&host1, "surmount-1").expect("init host1");
    let k2 = init_host_token_key(&host2, "surmount-2").expect("init host2");
    assert_ne!(
        k1.key_id, k2.key_id,
        "each host must have its own signing key ID"
    );

    let p1 = fs::read(private_key_path(&host1)).expect("host1 private");
    let p2 = fs::read(private_key_path(&host2)).expect("host2 private");
    assert_ne!(p1, p2, "each private key stays local");
    assert!(
        !host2.join("rsa_key").exists() || fs::read(host2.join("rsa_key")).unwrap() != p1,
        "host2 must not hold host1 rsa_key"
    );

    let ring1 = host1.join("token-keyring");
    let ring2 = host2.join("token-keyring");
    publish_token_public_key(&host1, &ring1).unwrap();
    publish_token_public_key(&host2, &ring1).unwrap();
    publish_token_public_key(&host1, &ring2).unwrap();
    publish_token_public_key(&host2, &ring2).unwrap();

    let t1 = sign_host_token(&k1, "user-a").unwrap();
    let t2 = sign_host_token(&k2, "user-b").unwrap();
    let v1_on_2 = verify_host_token(&ring2, &t1).expect("host2 verifies host1 token");
    let v2_on_1 = verify_host_token(&ring1, &t2).expect("host1 verifies host2 token");
    assert_eq!(v1_on_2.subject, "user-a");
    assert_eq!(v2_on_1.subject, "user-b");
    assert_eq!(v1_on_2.key_id, k1.key_id);
    assert_eq!(v2_on_1.key_id, k2.key_id);
    assert_eq!(v1_on_2.host_id, "surmount-1");
    assert_eq!(v2_on_1.host_id, "surmount-2");

    let p2_after = fs::read(private_key_path(&host2)).unwrap();
    assert_eq!(p2_after, p2, "verify must not copy private keys");
    assert_ne!(p2_after, p1);
}
