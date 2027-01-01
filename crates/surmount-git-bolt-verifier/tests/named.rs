use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use surmount_git_bolt_verifier::policy::{BoltStamp, bolt_policy_vectors, evaluate_vector};
use surmount_git_bolt_verifier::protocol::{
    CARBONADO_NAMESPACE, GIT_BOLT_PIN, GIT_MIN_MAJOR, GIT_MIN_MINOR, PROTOCOL_VERSION,
    RECEIPT_KEY_FILE_ENV, VERIFY_SOCKET_PATH, VerifyReceipt, VerifyRequest, ZERO_OID,
    git_closure_meets_min, receipt_mac_key_from_bytes, sign_receipt_fields,
};
use surmount_git_bolt_verifier::vectors::{VECTOR_FILES, check_upstream_vectors, vector_dir};
use surmount_git_bolt_verifier::{
    BoltBlobIds, CarbonadoReceiptWriter, PostgresReceiptWriter, VerifyError, bolt_pin_matches,
    bolt_strict_allows, call_a0e48ca_apis, carbonado_blob_integrity, ciphertext_blake3_hex,
    envelope_magic_ok, handle_read_request, is_verified, persist_receipt,
    persist_receipt_both_hosts, persist_receipt_skip_pg_when_dest_absent, read_receipt,
    stamp_is_complete, verify, verify_at, walk_introduced_commits,
};

static SOCK_SEQ: AtomicU64 = AtomicU64::new(0);

fn tmp_sock() -> PathBuf {
    let n = SOCK_SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "surmount-git-bolt-verifier-{}-{n}.sock",
        std::process::id()
    ))
}

fn sample_req() -> VerifyRequest {
    VerifyRequest {
        version: PROTOCOL_VERSION,
        rid: "rid-1".into(),
        quarantine_id: "q-1".into(),
        ref_name: "refs/heads/main".into(),
        old_oid: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
        new_oid: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
    }
}

fn test_key() -> [u8; 32] {
    receipt_mac_key_from_bytes(b"surmount-git-bolt-test-key")
}

fn signed_receipt(req: &VerifyRequest, ok_host: &str) -> VerifyReceipt {
    let key = test_key();
    let epoch = 1;
    let receipt_id = String::from("receipt-1");
    let canonical_digest = String::from("b3:0000000000000000000000000000000000000000000000000001");
    let signature = sign_receipt_fields(
        &key,
        &req.rid,
        &req.ref_name,
        &req.old_oid,
        &req.new_oid,
        &receipt_id,
        &canonical_digest,
        epoch,
        ok_host,
    );
    VerifyReceipt {
        version: PROTOCOL_VERSION,
        ok: true,
        receipt_id,
        rid: req.rid.clone(),
        ref_name: req.ref_name.clone(),
        old_oid: req.old_oid.clone(),
        new_oid: req.new_oid.clone(),
        canonical_digest,
        epoch,
        host: ok_host.into(),
        signature,
    }
}

fn install_receipt_key_file() -> PathBuf {
    let n = SOCK_SEQ.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "surmount-git-bolt-receipt-key-{}-{n}",
        std::process::id()
    ));
    fs::write(&path, b"surmount-git-bolt-test-key").expect("key file");
    // SAFETY: named tests share this process env for Config key load.
    unsafe {
        std::env::set_var(RECEIPT_KEY_FILE_ENV, &path);
    }
    path
}

fn git_head(dir: &Path) -> String {
    let out = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(dir)
        .output()
        .expect("rev-parse");
    assert!(out.status.success(), "rev-parse HEAD");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn stamp_head(dir: &Path) -> Result<String, String> {
    let head = git_head(dir);
    let mut repo = git_bolt::git::GitRepo::open(Some(dir))?;
    let oid = git_bolt::git::GitOid::from_hex_auto(&head)?;
    let stamped = git_bolt::chain::stamp_commit(&mut repo, &oid).map_err(|e| e.message)?;
    Ok(stamped.to_hex())
}

fn persist_product_or_skip_pg(
    carbonado: &CarbonadoReceiptWriter,
    pg: &PostgresReceiptWriter,
    receipt: &VerifyReceipt,
    git_oid: &str,
    canonical_digest: &str,
) {
    let dsn = std::env::var("SURMOUNT_GIT_BOLT_PG")
        .ok()
        .filter(|s| !s.is_empty());
    match dsn.as_deref() {
        Some(dsn) => {
            persist_receipt(carbonado, pg, Some(dsn), receipt, git_oid, canonical_digest)
                .expect("persist_receipt");
        }
        None => {
            persist_receipt_skip_pg_when_dest_absent(carbonado, receipt, git_oid, canonical_digest)
                .expect("carbonado persist skip pg");
        }
    }
}

fn tmp_git_repo() -> PathBuf {
    let n = SOCK_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("surmount-git-bolt-api-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("repo dir");
    let git = |args: &[&str]| {
        let st = std::process::Command::new("git")
            .args(args)
            .current_dir(&dir)
            .env("GIT_AUTHOR_NAME", "t5")
            .env("GIT_AUTHOR_EMAIL", "t5@example.com")
            .env("GIT_COMMITTER_NAME", "t5")
            .env("GIT_COMMITTER_EMAIL", "t5@example.com")
            .status()
            .expect("git");
        assert!(st.success(), "git {args:?}");
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.email", "t5@example.com"]);
    git(&["config", "user.name", "t5"]);
    git(&["config", "commit.gpgsign", "false"]);
    fs::write(dir.join("t5.txt"), b"t5\n").expect("file");
    git(&["add", "t5.txt"]);
    git(&["commit", "-q", "--no-gpg-sign", "-m", "t5"]);
    dir
}

fn assert_git_bolt_apis() {
    let _key = install_receipt_key_file();
    let dir = tmp_git_repo();
    let touch = call_a0e48ca_apis(&dir).expect("git-bolt a0e48ca APIs");
    assert!(touch.tag_missing, "verify_tag_named must miss a fake tag");
    assert!(touch.refs_ok, "verify_repository");
    assert!(touch.pins_ok, "verify_pins");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn git_closure_at_least_2_54() {
    assert_git_bolt_apis();
    assert_eq!((GIT_MIN_MAJOR, GIT_MIN_MINOR), (2, 54));
    assert!(git_closure_meets_min("git version 2.54.0"));
    assert!(git_closure_meets_min("git version 2.54.1"));
    assert!(git_closure_meets_min("git version 2.55.0"));
    assert!(git_closure_meets_min("git version 3.0.0"));
    assert!(!git_closure_meets_min("git version 2.53.9"));
    assert!(!git_closure_meets_min("git version 2.45.1"));
    assert!(!git_closure_meets_min("not a version"));
    let _live_git = std::process::Command::new("git")
        .arg("--version")
        .output()
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned());
}

#[test]
fn bolt_strict_requires_complete_stamp() {
    assert_git_bolt_apis();
    assert!(stamp_is_complete(git_bolt::chain::Stamp::Verified));
    assert!(!stamp_is_complete(git_bolt::chain::Stamp::Copied));
    assert!(!stamp_is_complete(git_bolt::chain::Stamp::Partial));
    assert!(!stamp_is_complete(git_bolt::chain::Stamp::None));
    assert!(bolt_strict_allows(git_bolt::chain::Stamp::Verified.into()));
    assert!(bolt_strict_allows(BoltStamp::Verified));
    assert!(!bolt_strict_allows(BoltStamp::Copied));
    assert!(!bolt_strict_allows(BoltStamp::Partial));
    assert!(!bolt_strict_allows(BoltStamp::None));

    let unstamped = tmp_git_repo();
    let unstamped_head = git_head(&unstamped);
    let fail = walk_introduced_commits(&unstamped, ZERO_OID, &unstamped_head, GIT_BOLT_PIN);
    assert!(
        fail.is_err(),
        "walk must fail closed without complete stamps"
    );
    let fail_msg = fail.unwrap_err();
    assert!(
        fail_msg.contains("incomplete stamp") || fail_msg.contains("stamp"),
        "walk error: {fail_msg}"
    );
    let _ = fs::remove_dir_all(&unstamped);

    let stamped_dir = tmp_git_repo();
    let stamped_oid = stamp_head(&stamped_dir).expect("stamp_commit");
    let ok = walk_introduced_commits(&stamped_dir, ZERO_OID, &stamped_oid, GIT_BOLT_PIN)
        .expect("walk succeeds with complete stamps");
    assert!(!ok.canonical_digest.is_empty());
    assert_eq!(ok.new_oid, stamped_oid);
    let pin_fail = walk_introduced_commits(
        &stamped_dir,
        ZERO_OID,
        &stamped_oid,
        "0000000000000000000000000000000000000000",
    );
    assert!(pin_fail.is_err(), "walk must fail closed on pin mismatch");
    let _ = fs::remove_dir_all(&stamped_dir);
}

#[test]
fn bolt_tag_move_rejected() {
    assert_git_bolt_apis();
    assert!(surmount_git_bolt_verifier::bolt_tag_move_rejected(
        "refs/tags/v1",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
    ));
    assert!(!surmount_git_bolt_verifier::bolt_tag_move_rejected(
        "refs/tags/v1",
        ZERO_OID,
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    ));
    assert!(!surmount_git_bolt_verifier::bolt_tag_move_rejected(
        "refs/heads/main",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
    ));
}

#[test]
fn bolt_pin_mismatch_rejected() {
    assert_git_bolt_apis();
    assert!(bolt_pin_matches(GIT_BOLT_PIN, GIT_BOLT_PIN));
    assert!(!bolt_pin_matches(
        "0000000000000000000000000000000000000000",
        GIT_BOLT_PIN
    ));
    assert!(!bolt_pin_matches(
        GIT_BOLT_PIN,
        "ffffffffffffffffffffffffffffffffffffffff"
    ));
}

#[test]
fn bolt_receipt_persisted_both_hosts() {
    assert_git_bolt_apis();
    let _key = install_receipt_key_file();
    let base =
        std::env::temp_dir().join(format!("surmount-git-bolt-receipts-{}", std::process::id()));
    let host_a = base.join("host-a");
    let host_b = base.join("host-b");
    let req = sample_req();
    let receipt = signed_receipt(&req, "surmount-1");
    let (pa, pb) = persist_receipt_both_hosts(&host_a, &host_b, &receipt).expect("persist");
    let a = fs::read_to_string(&pa).expect("read a");
    let b = fs::read_to_string(&pb).expect("read b");
    assert_eq!(a, b);
    let parsed_a: VerifyReceipt = serde_json::from_str(a.trim_end()).expect("json a");
    let parsed_b: VerifyReceipt = serde_json::from_str(b.trim_end()).expect("json b");
    assert!(parsed_a.matches_request(&req));
    assert!(parsed_b.matches_request(&req));
    assert_eq!(parsed_a.signature, parsed_b.signature);
    let carbonado = CarbonadoReceiptWriter::gitbolt(base.join("carbonado"));
    let pg = PostgresReceiptWriter::gitbolt();
    persist_product_or_skip_pg(
        &carbonado,
        &pg,
        &receipt,
        &receipt.new_oid,
        &receipt.canonical_digest,
    );
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn bolt_read_api_is_read_only() {
    assert_git_bolt_apis();
    let dir =
        std::env::temp_dir().join(format!("surmount-git-bolt-readonly-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("r.jsonl");
    let req = sample_req();
    let receipt = signed_receipt(&req, "surmount-2");
    let mut line = serde_json::to_string(&receipt).expect("ser");
    line.push('\n');
    fs::write(&path, &line).expect("seed");
    let before = fs::metadata(&path).expect("meta");
    let got = read_receipt(&path).expect("read");
    assert_eq!(got.receipt_id, "receipt-1");
    let after = fs::metadata(&path).expect("meta after");
    assert_eq!(before.len(), after.len());
    assert_eq!(
        before.modified().expect("mtime"),
        after.modified().expect("mtime")
    );
    assert_eq!(fs::read(&path).expect("bytes"), line.as_bytes());
    let missing = dir.join("no-such.jsonl");
    assert!(read_receipt(&missing).is_err());
    assert!(!missing.exists());

    let mut writes = 0u32;
    let get = handle_read_request("GET", "/receipts/receipt-1", |_| {
        writes += 1;
        Some("{\"ok\":true}\n".into())
    });
    assert_eq!(get.status, 200);
    assert!(!get.wrote);
    let head = handle_read_request("HEAD", "/receipts/receipt-1", |_| Some("x".into()));
    assert_eq!(head.status, 200);
    assert!(!head.wrote);
    for method in ["POST", "PUT", "PATCH", "DELETE"] {
        let resp = handle_read_request(method, "/receipts/receipt-1", |_| {
            panic!("read API must not load on {method}")
        });
        assert_eq!(resp.status, 405, "{method}");
        assert!(!resp.wrote);
    }
    let _ = writes;
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bolt_upstream_vectors() {
    assert_git_bolt_apis();
    for v in bolt_policy_vectors() {
        assert_eq!(evaluate_vector(v), v.expect_ok, "vector {}", v.name);
    }
    let dir = vector_dir().expect("git-bolt vectors dir on dest or horizon fork");
    for name in VECTOR_FILES {
        assert!(
            dir.join(name).is_file(),
            "missing {}/{}",
            dir.display(),
            name
        );
    }
    check_upstream_vectors(&dir).expect("v6.1.0 vectors");
}

#[test]
fn bolt_carbonado_blob_integrity() {
    assert_git_bolt_apis();
    let payload = b"surmount-git-bolt-carbonado-blob";
    let digest = ciphertext_blake3_hex(payload);
    assert_eq!(digest.len(), 64);
    assert!(carbonado_blob_integrity(payload, &digest));
    assert!(!carbonado_blob_integrity(payload, &"00".repeat(32)));
    assert!(!carbonado_blob_integrity(b"tampered", &digest));
    let empty = ciphertext_blake3_hex(b"");
    assert_eq!(
        empty,
        "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262"
    );
    assert!(carbonado_blob_integrity(b"", &empty));
    assert_eq!(
        ciphertext_blake3_hex(b"hello"),
        "ea8f163db38682925e4491c5e58d4bb3506ef8c14eb78a86e908c5624a67200f"
    );
    let ids = BoltBlobIds {
        git_oid: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
        canonical_digest: "b3:1111111111111111111111111111111111111111111111111111".into(),
        ciphertext_blake3: digest.clone(),
        namespace: CARBONADO_NAMESPACE.into(),
    };
    assert!(ids.distinct());
    let mut same = ids.clone();
    same.canonical_digest = same.git_oid.clone();
    assert!(!same.distinct());
    let mut ns = ids;
    ns.namespace = "other".into();
    assert!(!ns.distinct());
    let mut envelope = b"SURMOUNT-COBJ1".to_vec();
    envelope.extend_from_slice(payload);
    assert!(envelope_magic_ok(&envelope));
    assert!(!envelope_magic_ok(payload));
}

#[test]
fn verify_fail_closed_missing_socket() {
    let path = PathBuf::from("/run/surmount-git-bolt/verify.sock.missing-for-test");
    let req = sample_req();
    let result = verify_at(&path, &req, Some(&test_key()));
    assert!(matches!(result, Err(VerifyError::SocketMissing { .. })));
    assert!(!is_verified(&result, &req));
    let live = Path::new(VERIFY_SOCKET_PATH);
    if !live.exists() {
        let live_result = verify(&req);
        assert!(!is_verified(&live_result, &req));
    }
}

#[test]
fn verify_ok_true_matching_receipt() {
    let sock = tmp_sock();
    let _ = fs::remove_file(&sock);
    let listener = UnixListener::bind(&sock).expect("bind");
    let req = sample_req();
    let server_req = req.clone();
    let h = thread::spawn(move || {
        let (mut conn, _) = listener.accept().expect("accept");
        let mut reader = BufReader::new(conn.try_clone().expect("clone"));
        let mut line = String::new();
        reader.read_line(&mut line).expect("req");
        let got: VerifyRequest = serde_json::from_str(line.trim_end()).expect("parse");
        assert_eq!(got, server_req);
        let receipt = signed_receipt(&got, "surmount-2");
        let mut out = serde_json::to_string(&receipt).expect("ser");
        out.push('\n');
        conn.write_all(out.as_bytes()).expect("write");
    });
    let got = verify_at(&sock, &req, Some(&test_key())).expect("verified");
    assert!(got.matches_request(&req));
    h.join().expect("server");
    let _ = fs::remove_file(&sock);
}

#[test]
fn verify_fail_closed_ok_false() {
    let sock = tmp_sock();
    let _ = fs::remove_file(&sock);
    let listener = UnixListener::bind(&sock).expect("bind");
    let req = sample_req();
    let h = thread::spawn(move || {
        let (mut conn, _) = listener.accept().expect("accept");
        let mut reader = BufReader::new(conn.try_clone().expect("clone"));
        let mut line = String::new();
        reader.read_line(&mut line).expect("req");
        let body = r#"{"version":1,"ok":false,"error":"policy"}"#;
        conn.write_all(format!("{body}\n").as_bytes())
            .expect("write");
    });
    let result = verify_at(&sock, &req, Some(&test_key()));
    assert!(matches!(result, Err(VerifyError::NotOk { .. })));
    assert!(!is_verified(&result, &req));
    h.join().expect("server");
    let _ = fs::remove_file(&sock);
}

#[test]
fn verify_fail_closed_receipt_mismatch() {
    let sock = tmp_sock();
    let _ = fs::remove_file(&sock);
    let listener = UnixListener::bind(&sock).expect("bind");
    let req = sample_req();
    let thread_req = req.clone();
    let h = thread::spawn(move || {
        let (mut conn, _) = listener.accept().expect("accept");
        let mut reader = BufReader::new(conn.try_clone().expect("clone"));
        let mut line = String::new();
        reader.read_line(&mut line).expect("req");
        let mut other = thread_req;
        other.rid = "other-rid".into();
        let receipt = signed_receipt(&other, "surmount-2");
        let mut out = serde_json::to_string(&receipt).expect("ser");
        out.push('\n');
        conn.write_all(out.as_bytes()).expect("write");
    });
    let result = verify_at(&sock, &req, Some(&test_key()));
    assert!(matches!(result, Err(VerifyError::ReceiptMismatch)));
    assert!(!is_verified(&result, &req));
    h.join().expect("server");
    let _ = fs::remove_file(&sock);
}
