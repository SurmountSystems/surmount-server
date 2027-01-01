//! 0015 Clause 4.17 fleet-probe envelope contracts.
//!
//! These tests encode the spec. Do not rename them. Do not weaken them.

use std::collections::BTreeMap;

use fleet_scanner::{
    CiHealth, DecodeError, DeltaValue, EncodeError, FleetProbeEnvelope, KIND_FLEET_PROBE,
    MAX_PAYLOAD, NamedField, ORIGIN_BOUND, SessionSeq, decode_fleet_probe, encode_fleet_probe,
    local_probe_fields_with_health,
};

/// Spec 0015 Clause 4.17 item 6, in that order. No other field.
const SPEC_DELTA_FIELDS: [&str; 10] = [
    "repository identifier",
    "git revision",
    "Rust toolchain version",
    "Lean toolchain version",
    "cargo audit warning count",
    "cargo audit vulnerability count",
    "cargo audit yanked count",
    "clippy pass status",
    "check pass status",
    "UTC timestamp",
];

fn valid_fields() -> BTreeMap<String, DeltaValue> {
    let mut m = BTreeMap::new();
    m.insert(
        "repository identifier".into(),
        DeltaValue::Text("surmount-server".into()),
    );
    m.insert("git revision".into(), DeltaValue::Text("abc123".into()));
    m.insert(
        "Rust toolchain version".into(),
        DeltaValue::Text("1.101.0".into()),
    );
    m.insert(
        "Lean toolchain version".into(),
        DeltaValue::Text("v4.26.0".into()),
    );
    m.insert("cargo audit warning count".into(), DeltaValue::Count(0));
    m.insert(
        "cargo audit vulnerability count".into(),
        DeltaValue::Count(0),
    );
    m.insert("cargo audit yanked count".into(), DeltaValue::Count(0));
    m.insert("clippy pass status".into(), DeltaValue::Pass(true));
    m.insert("check pass status".into(), DeltaValue::Pass(true));
    m.insert(
        "UTC timestamp".into(),
        DeltaValue::Text("2026-12-27T00:00:00Z".into()),
    );
    m
}

#[test]
fn fleet_probe_kind_is_fleet_probe() {
    let framed = encode_fleet_probe(1, ORIGIN_BOUND, &valid_fields()).expect("encode");
    assert!(
        framed.len() >= 4,
        "frame must start with a 4 byte length prefix"
    );
    let len = u32::from_be_bytes(framed[0..4].try_into().unwrap());
    assert!(
        (len as usize) <= MAX_PAYLOAD,
        "payload length {len} exceeds 64 KiB cap"
    );
    assert_eq!(framed.len(), 4 + len as usize);
    let env = decode_fleet_probe(&framed).expect("decode framed postcard");
    assert_eq!(env.kind, KIND_FLEET_PROBE);
    assert_eq!(env.kind, "fleet-probe");
    assert_eq!(env.v, 1);
    assert_eq!(env.origin, ORIGIN_BOUND);
}

#[test]
fn fleet_probe_delta_has_exactly_ten_named_fields() {
    let framed = encode_fleet_probe(1, ORIGIN_BOUND, &valid_fields()).expect("encode");
    let env = decode_fleet_probe(&framed).expect("decode");
    let names = env.delta_field_names();
    assert_eq!(
        names.len(),
        10,
        "fleet-probe delta must emit exactly ten named fields; got {names:?}"
    );
    assert_eq!(names, SPEC_DELTA_FIELDS);
    for name in names {
        assert!(
            SPEC_DELTA_FIELDS.contains(&name),
            "unexpected delta field {name}"
        );
    }
}

#[test]
fn fleet_probe_writer_must_not_add_or_drop_a_named_field() {
    let mut extra = valid_fields();
    extra.insert("eleventh".into(), DeltaValue::Text("no".into()));
    match encode_fleet_probe(1, ORIGIN_BOUND, &extra) {
        Err(EncodeError::UnknownField(name)) => assert_eq!(name, "eleventh"),
        other => panic!("extra field must be refused, got {other:?}"),
    }

    let mut drop_one = valid_fields();
    drop_one.remove("clippy pass status");
    match encode_fleet_probe(1, ORIGIN_BOUND, &drop_one) {
        Err(EncodeError::MissingField(name)) => assert_eq!(name, "clippy pass status"),
        other => panic!("dropped field must be refused, got {other:?}"),
    }

    encode_fleet_probe(1, ORIGIN_BOUND, &valid_fields()).expect("exact ten fields must encode");
}

/// Spec 0015 Clause 4.17 item 2: seq MUST increase within a session.
/// Fails if seq stays 1 across two successive encodes in one session.
#[test]
fn fleet_probe_session_seq_increases() {
    let mut session = SessionSeq::new();
    let first_seq = session.next_seq();
    let second_seq = session.next_seq();
    let framed1 =
        encode_fleet_probe(first_seq, ORIGIN_BOUND, &valid_fields()).expect("first encode");
    let framed2 =
        encode_fleet_probe(second_seq, ORIGIN_BOUND, &valid_fields()).expect("second encode");
    let env1 = decode_fleet_probe(&framed1).expect("decode first");
    let env2 = decode_fleet_probe(&framed2).expect("decode second");
    assert!(
        env2.seq > env1.seq,
        "seq MUST increase within a session; first={} second={}",
        env1.seq,
        env2.seq
    );
    assert!(
        !(env1.seq == 1 && env2.seq == 1),
        "seq must not stay 1 across two successive encodes in one session; first={} second={}",
        env1.seq,
        env2.seq
    );
}

/// Spec 0007 Clause 4.10 health bits in the 0015 fleet-probe delta.
/// Fails if cargo audit counts stay 0 and clippy/check stay false while the
/// probe claims a real local health sample.
#[test]
fn fleet_probe_delta_uses_live_0007_health_not_hardcoded_zero_false() {
    let sample_text = concat!(
        "cargo audit warning count: 4\n",
        "cargo audit vulnerability count: 2\n",
        "cargo audit yanked count: 1\n",
        "clippy pass status: true\n",
        "check pass status: true\n",
    );
    let health = CiHealth::from_0007_sample_text(sample_text)
        .expect("live 0007 health sample must parse the five named fields");
    let fields = local_probe_fields_with_health(&health);
    match fields.get("cargo audit warning count") {
        Some(DeltaValue::Count(4)) => {}
        other => panic!(
            "0007 cargo audit warning count must come from the live health sample, got {other:?}"
        ),
    }
    match fields.get("cargo audit vulnerability count") {
        Some(DeltaValue::Count(2)) => {}
        other => panic!(
            "0007 cargo audit vulnerability count must come from the live health sample, got {other:?}"
        ),
    }
    match fields.get("cargo audit yanked count") {
        Some(DeltaValue::Count(1)) => {}
        other => panic!(
            "0007 cargo audit yanked count must come from the live health sample, got {other:?}"
        ),
    }
    match fields.get("clippy pass status") {
        Some(DeltaValue::Pass(true)) => {}
        other => {
            panic!("0007 clippy pass status must come from the live health sample, got {other:?}")
        }
    }
    match fields.get("check pass status") {
        Some(DeltaValue::Pass(true)) => {}
        other => {
            panic!("0007 check pass status must come from the live health sample, got {other:?}")
        }
    }
}

/// Spec 0015 Clause 4.17 item 1: kind MUST equal fleet-probe.
/// A decode of a probe with the wrong kind must refuse.
#[test]
fn decode_fleet_probe_refuses_wrong_kind() {
    let env = FleetProbeEnvelope {
        v: 1,
        kind: "probe".to_string(),
        seq: 1,
        origin: ORIGIN_BOUND,
        delta: valid_fields()
            .into_iter()
            .map(|(name, value)| NamedField { name, value })
            .collect(),
    };
    let framed = env
        .to_framed()
        .expect("wrong-kind envelope still frames so decode can refuse it");
    match decode_fleet_probe(&framed) {
        Err(DecodeError::Kind(kind)) => assert_eq!(kind, "probe"),
        other => panic!("wrong kind must be refused, got {other:?}"),
    }
}
