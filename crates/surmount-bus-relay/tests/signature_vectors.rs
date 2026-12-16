//! Contract: X-Grok-Oss-Signature is t=<unix>,v1=<lowercase hex HMAC-SHA256
//! of "<t>.<raw body>">, keyed by the key file with trailing whitespace trimmed.

use surmount_bus_relay::signature::{
    KeyError, SigningKey, hmac_sha256_hex, signature_header, verify_signature_header,
};

const BODY: &[u8] = br#"{"v":1,"session_id":"s1"}"#;
const T: u64 = 1_765_790_000;
const EXPECTED: &str =
    "t=1765790000,v1=a7a23c6d1a5b2d64aa5d0fa247264e56a7f5bf8fd8d1ed03a3fcfcf12978b033";

fn key(contents: &[u8]) -> SigningKey {
    SigningKey::from_file_contents(contents).expect("non-empty test key")
}

#[test]
fn rfc4231_hmac_sha256_vectors() {
    // RFC 4231 test cases 1 and 2.
    assert_eq!(
        hmac_sha256_hex(&[0x0b; 20], b"Hi There"),
        "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
    );
    assert_eq!(
        hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?"),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
}

#[test]
fn header_vector_matches_independent_hmac() {
    // v1 computed independently: HMAC-SHA256(key, "1765790000." + BODY).
    assert_eq!(
        signature_header(&key(b"surmount-bus-relay-test-key\n"), T, BODY),
        EXPECTED
    );
}

#[test]
fn only_trailing_whitespace_is_trimmed() {
    assert_eq!(
        signature_header(&key(b"surmount-bus-relay-test-key \t\r\n\n"), T, BODY),
        EXPECTED
    );
    assert_ne!(
        signature_header(&key(b" surmount-bus-relay-test-key"), T, BODY),
        EXPECTED
    );
}

#[test]
fn empty_key_file_is_refused() {
    assert_eq!(
        SigningKey::from_file_contents(b"").err(),
        Some(KeyError::Empty)
    );
    assert_eq!(
        SigningKey::from_file_contents(b" \n\t\r\n").err(),
        Some(KeyError::Empty)
    );
}

#[test]
fn verify_accepts_exact_signature_and_refuses_tampering() {
    let k = key(b"surmount-bus-relay-test-key");
    let header = signature_header(&k, T, BODY);
    assert!(verify_signature_header(&k, &header, BODY, T, 300));
    assert!(verify_signature_header(&k, &header, BODY, T + 300, 300));
    assert!(!verify_signature_header(&k, &header, BODY, T + 301, 300));
    assert!(!verify_signature_header(
        &k,
        &header,
        br#"{"v":1,"session_id":"s2"}"#,
        T,
        300
    ));
    assert!(!verify_signature_header(
        &key(b"another-test-key"),
        &header,
        BODY,
        T,
        300
    ));
    assert!(!verify_signature_header(
        &k,
        &header.to_uppercase(),
        BODY,
        T,
        300
    ));
    assert!(!verify_signature_header(
        &k,
        &format!("t={T}"),
        BODY,
        T,
        300
    ));
    assert!(!verify_signature_header(&k, "", BODY, T, 300));
}

#[test]
fn debug_output_never_shows_key_bytes() {
    let shown = format!("{:?}", key(b"surmount-bus-relay-test-key"));
    assert!(!shown.contains("surmount-bus-relay-test-key"));
    assert!(shown.contains("redacted"));
}
