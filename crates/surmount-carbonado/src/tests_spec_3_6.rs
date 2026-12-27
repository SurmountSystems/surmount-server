//! Named tests from Heartwood spec section 3.6.

use crate::{
    CarbonadoNode, ENVELOPE_MAGIC, HostSecret, MemoryStore, ObjectKind, ObjectMeta, PutObject,
    SealedObject, StoreError, check_namespace_acl, decode, decode_bytes, decode_existing_v2,
    encode, nick_one_fec_data_leaf,
};

const G9_MASTER_HEX: &str = "0ca1b0da00112233445566778899aabbccddeeff102030405060708090a0b0c0";
const G9_PLAINTEXT: &[u8] = b"g9 cross-backend matrix v1";

fn g9_master() -> [u8; 32] {
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&G9_MASTER_HEX[i * 2..i * 2 + 2], 16).expect("G9 master hex");
    }
    out
}

fn three_hosts() -> (HostSecret, HostSecret, HostSecret) {
    (
        HostSecret::generate("surmount-1").expect("surmount-1 keys"),
        HostSecret::generate("surmount-2").expect("surmount-2 keys"),
        HostSecret::generate("recovery").expect("recovery keys"),
    )
}

fn mail_put(payload: &[u8]) -> PutObject {
    PutObject {
        namespace: "mail".into(),
        kind: ObjectKind::Mail,
        payload: payload.to_vec(),
        writer_host: "surmount-1".into(),
        epoch: 1,
        unix_user: "mail".into(),
    }
}

fn seal_mail(
    payload: &[u8],
    a: &HostSecret,
    b: &HostSecret,
    recovery: &HostSecret,
) -> SealedObject {
    let recipients = vec![a.public(), b.public(), recovery.public()];
    let meta = ObjectMeta {
        namespace: "mail".into(),
        kind: ObjectKind::Mail,
        writer_host: "surmount-1".into(),
        epoch: 1,
    };
    encode(payload, &recipients, a, &meta).expect("encode SURMOUNT-COBJ1")
}

/// Existing 0.7.2 golden archives still decode; new envelopes round-trip.
#[test]
fn carbonado_roundtrip_existing_v2() {
    let golden = include_bytes!("../testdata/headered_c5.bin");
    assert!(
        golden.starts_with(b"CARBONADO20\n"),
        "fixture must be a Carbonado 0.7.2 CARBONADO20 archive"
    );
    let recovered = decode_existing_v2(&g9_master(), golden)
        .expect("existing 0.7.2 golden archives still decode");
    assert_eq!(recovered, G9_PLAINTEXT);

    let (a, b, recovery) = three_hosts();
    let payload = b"new envelope payload";
    let sealed = seal_mail(payload, &a, &b, &recovery);
    assert!(
        sealed.bytes.starts_with(ENVELOPE_MAGIC),
        "new envelopes must start with SURMOUNT-COBJ1, got {:?}",
        sealed.bytes.get(..14)
    );
    assert_eq!(decode(&sealed, &a).expect("host a"), payload);
    assert_eq!(decode(&sealed, &b).expect("host b"), payload);
    assert_eq!(decode(&sealed, &recovery).expect("recovery"), payload);
}

/// Both hosts and the offline recovery key decrypt; an unrelated key cannot.
#[test]
fn carbonado_two_recipients() {
    let (a, b, recovery) = three_hosts();
    let stranger = HostSecret::generate("stranger").expect("stranger");
    let payload = b"multi-recipient";
    let sealed = seal_mail(payload, &a, &b, &recovery);
    assert_eq!(decode(&sealed, &a).unwrap(), payload);
    assert_eq!(decode(&sealed, &b).unwrap(), payload);
    assert_eq!(decode(&sealed, &recovery).unwrap(), payload);
    let err = decode(&sealed, &stranger).unwrap_err();
    assert!(
        matches!(err, StoreError::Envelope(_) | StoreError::Tamper(_)),
        "unrelated key must not decrypt, got {err:?}"
    );
}

/// Flipping ciphertext, header, recipient list, namespace, or signature fails
/// before plaintext is released.
#[test]
fn carbonado_tamper_rejected() {
    let (a, b, recovery) = three_hosts();
    let payload = b"tamper me";
    let sealed = seal_mail(payload, &a, &b, &recovery);
    assert!(sealed.bytes.len() > 80);

    let mut header = sealed.bytes.clone();
    header[0] ^= 0x5a;
    assert!(
        decode_bytes(&header, &a).is_err(),
        "flipped header magic must fail"
    );

    let mut ns = sealed.bytes.clone();
    let ns_bytes = b"mail";
    let pos = ns
        .windows(ns_bytes.len())
        .position(|w| w == ns_bytes)
        .expect("namespace mail in envelope");
    ns[pos] ^= 0x01;
    assert!(
        decode_bytes(&ns, &a).is_err(),
        "flipped namespace must fail"
    );

    let mut recip = sealed.bytes.clone();
    recip[32] ^= 0xff;
    assert!(
        decode_bytes(&recip, &a).is_err(),
        "flipped recipient list must fail"
    );

    let mut sig = sealed.bytes.clone();
    let last = sig.len() - 1;
    sig[last] ^= 0x01;
    assert!(
        decode_bytes(&sig, &a).is_err(),
        "flipped signature must fail"
    );

    let mut ct = sealed.bytes.clone();
    let mid = sealed.carbonado_body_range().start.max(40);
    ct[mid] ^= 0x01;
    let flipped = decode_bytes(&ct, &a);
    assert!(
        flipped.is_err(),
        "flipped ciphertext must fail closed before plaintext, got {:?}",
        flipped.as_ref().ok().map(|p| p.len())
    );
}

/// Corruption within the 4/8 recovery limit is repaired; greater damage is
/// reported (or repaired from the peer in the store path).
#[test]
fn carbonado_rs_repairs_corruption() {
    let (a, b, recovery) = three_hosts();
    let payload = vec![0x42u8; 4096];
    let mut sealed = seal_mail(&payload, &a, &b, &recovery);
    nick_one_fec_data_leaf(&mut sealed).expect("nick one data leaf");
    let recovered = decode(&sealed, &a).expect("4/8 must repair one data leaf");
    assert_eq!(recovered, payload);

    let mut wrecked = sealed.clone();
    let range = wrecked.carbonado_body_range();
    for b in &mut wrecked.bytes[range] {
        *b ^= 0xff;
    }
    assert!(
        decode(&wrecked, &a).is_err(),
        "damage beyond 4/8 must be reported"
    );
}

/// Normal-mode put does not return until both hosts have fsynced.
#[tokio::test]
async fn carbonado_put_requires_peer_ack() {
    let (writer, peer_host, recovery) = three_hosts();
    let recipients = vec![writer.public(), peer_host.public(), recovery.public()];
    let req = mail_put(b"peer ack payload");

    let local = MemoryStore::new();
    let peer = MemoryStore::failing_puts();
    let node = CarbonadoNode::normal(local.clone(), peer, writer, recipients.clone());
    let err = node.put(req.clone()).await.unwrap_err();
    assert!(
        matches!(err, StoreError::PeerAckRequired),
        "normal-mode put must not return success without peer fsync, got {err:?}"
    );
    assert_eq!(
        local.len().await,
        0,
        "local object must not remain if the peer did not ack"
    );

    let writer2 = HostSecret::generate("surmount-1").expect("writer2");
    let local2 = MemoryStore::new();
    let peer2 = MemoryStore::new();
    let node2 = CarbonadoNode::normal(local2.clone(), peer2.clone(), writer2, recipients);
    let obj = node2
        .put(req)
        .await
        .expect("put with peer fsync must succeed");
    assert!(peer2.contains(&obj).await);
    assert!(peer2.fsync_count().await >= 1);
    assert!(local2.fsync_count().await >= 1);
}

/// The Splora user cannot read mail or Vaultwarden namespaces.
#[test]
fn carbonado_namespace_acl() {
    let mail = PutObject {
        namespace: "mail".into(),
        kind: ObjectKind::Mail,
        payload: b"secret mail".to_vec(),
        writer_host: "surmount-1".into(),
        epoch: 1,
        unix_user: "splora".into(),
    };
    let err = check_namespace_acl(&mail).unwrap_err();
    assert!(
        matches!(err, StoreError::NamespaceAclDenied { .. }),
        "splora must not write mail, got {err:?}"
    );

    let vw = PutObject {
        namespace: "vaultwarden".into(),
        kind: ObjectKind::Vaultwarden,
        payload: b"vault blob".to_vec(),
        writer_host: "surmount-1".into(),
        epoch: 1,
        unix_user: "splora".into(),
    };
    let err = check_namespace_acl(&vw).unwrap_err();
    assert!(matches!(err, StoreError::NamespaceAclDenied { .. }));

    let splora = PutObject {
        namespace: "splora".into(),
        kind: ObjectKind::Splora,
        payload: b"idx".to_vec(),
        writer_host: "surmount-1".into(),
        epoch: 1,
        unix_user: "splora".into(),
    };
    check_namespace_acl(&splora).expect("splora may write splora");
}

/// Replication traffic and Debug logs contain no host private key or unwrapped
/// content key.
#[tokio::test]
async fn carbonado_no_key_export() {
    let (writer, peer_host, recovery) = three_hosts();
    let recipients = vec![writer.public(), peer_host.public(), recovery.public()];
    let debug_writer = format!("{:?}", writer);
    assert!(
        !debug_writer.contains("mlkem_dk: [") && debug_writer.contains("<redacted>"),
        "HostSecret Debug must redact private keys: {debug_writer}"
    );

    let local = MemoryStore::new();
    let peer = MemoryStore::new();
    let node = CarbonadoNode::normal(local, peer.clone(), writer, recipients);
    let obj = node
        .put(mail_put(b"no export"))
        .await
        .expect("put for export check");
    let wire = peer.last_put_bytes().await;
    assert!(!wire.is_empty());
    for blob in &wire {
        assert!(
            blob.starts_with(ENVELOPE_MAGIC),
            "replication bytes must be SURMOUNT-COBJ1, not raw keys"
        );
        assert_ne!(blob, &obj.ciphertext_blake3);
    }
    let debug_again = format!("{:?}", node.writer_public());
    assert!(
        !debug_again.contains("<redacted>"),
        "HostPublic Debug is public material"
    );
}

/// Referenced, pinned, and backup-retained objects survive GC.
#[tokio::test]
async fn carbonado_gc_respects_pins() {
    let (writer, peer_host, recovery) = three_hosts();
    let recipients = vec![writer.public(), peer_host.public(), recovery.public()];
    let local = MemoryStore::new();
    let peer = MemoryStore::new();
    let node = CarbonadoNode::normal(local.clone(), peer, writer, recipients);

    let pinned = node
        .put(mail_put(b"pinned body"))
        .await
        .expect("put pinned");
    let backup = node
        .put(mail_put(b"backup body"))
        .await
        .expect("put backup");
    let droppable = node
        .put(mail_put(b"drop body"))
        .await
        .expect("put droppable");

    local.pin(&pinned, "mail-index").await.expect("pin");
    local.retain_backup(&backup).await.expect("backup retain");
    local.unref(&pinned).await.expect("unref pinned");
    local.unref(&backup).await.expect("unref backup");
    local.unref(&droppable).await.expect("unref droppable");

    let collected = local.gc().await;
    assert_eq!(
        collected, 1,
        "only the unreferenced unpinned object is collected"
    );
    assert!(local.contains(&pinned).await);
    assert!(local.contains(&backup).await);
    assert!(!local.contains(&droppable).await);
}
