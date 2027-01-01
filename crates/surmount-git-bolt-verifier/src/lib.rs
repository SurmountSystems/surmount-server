//! Fail-closed git-bolt verify client, receipt policy, and read-only API.
//!
//! T4 calls `/run/surmount-git-bolt/verify.sock`. One UTF-8 JSON line
//! request, one UTF-8 JSON line receipt. Missing socket, connect fail,
//! timeout, `ok` false, mismatch, or bad signature is not verified.

pub mod base32;
pub mod bolt;
pub mod carbonado;
pub mod client;
pub mod peercred;
pub mod policy;
pub mod protocol;
pub mod read_api;
pub mod receipt;
pub mod vectors;

pub use bolt::{
    ApiTouch, IntroducedWalk, call_a0e48ca_apis, quarantine_git_dir, stamp_is_complete,
    walk_introduced_commits,
};
pub use carbonado::{
    BoltBlobIds, CarbonadoReceiptWriter, carbonado_blob_integrity, ciphertext_blake3_hex,
    encode_cobj1_envelope, envelope_magic_ok, plan_blob_ids,
};
pub use client::{VerifyError, is_verified, verify, verify_at, verify_at_with_timeout};
pub use policy::{
    BoltStamp, EnforceError, UpstreamVector, bolt_pin_matches, bolt_strict_allows,
    bolt_tag_move_rejected, enforce_request, evaluate_update, evaluate_vector,
};
pub use protocol::{
    CARBONADO_NAMESPACE, GIT_BOLT_PIN, GIT_MIN_MAJOR, GIT_MIN_MINOR, PG_SCHEMA, PROTOCOL_VERSION,
    READ_SOCKET_PATH, RECEIPT_KEY_ENV_DEPRECATED, RECEIPT_KEY_FILE_ENV, VERIFY_SOCKET_PATH,
    VerifyFailure, VerifyReceipt, VerifyRequest, ZERO_OID, git_closure_meets_min,
    parse_git_version, receipt_mac_key_from_bytes, receipt_signature_ok, sign_receipt_fields,
};
pub use read_api::{ReadResponse, handle_read_request, method_allowed, parse_request_line};
pub use receipt::{
    GITBOLT_DDL, GITBOLT_INSERT, GitboltReceiptRow, PersistError, PostgresReceiptWriter,
    load_receipt_mac_key_from_env, load_receipt_mac_key_from_file, persist_receipt,
    persist_receipt_both_hosts, persist_receipt_plan, persist_receipt_skip_pg_when_dest_absent,
    read_receipt,
};
