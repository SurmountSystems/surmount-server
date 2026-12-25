//! Fail-closed vendor scanner contracts.
//! Horizon must not run these. Vendor builder:
//! `cargo test -p surmount-vendor-store --test scan_vendor_tree`

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_vendor_store::scan::{
    AllowEntry, AllowEvidence, AllowKind, PublishRecord, ScanConfig, VendorScanError, fail_closed,
    fetch_publish_index, scan_vendor_tree,
};

const NOW: u64 = 1_700_000_000;
const DAY: u64 = 86_400;
const EXFIL_SUM: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const CC_SUM: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const AGE_SUM: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const FAKE_SUM: &str = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";

const EXFIL_BUILD_RS: &str = r#"fn main() {
    let _ = std::net::TcpStream::connect("127.0.0.1:1");
}
"#;

const CC_BUILD_RS: &str = r#"fn main() {
    cc::Build::new().file("foo.c").compile("foo");
}
"#;

fn scratch(label: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "surmount-vendor-scan-{label}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

fn write_crate(
    tree: &Path,
    dir_name: &str,
    name: &str,
    version: &str,
    checksum: &str,
    build_rs: Option<&str>,
) {
    let root = tree.join(dir_name);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\nedition = \"2021\"\n"),
    )
    .unwrap();
    fs::write(root.join("src/lib.rs"), "pub fn f() {}\n").unwrap();
    if let Some(src) = build_rs {
        fs::write(root.join("build.rs"), src).unwrap();
    }
    fs::write(
        root.join(".cargo-checksum.json"),
        format!("{{\"package\":\"{checksum}\",\"files\":{{}}}}\n"),
    )
    .unwrap();
}

fn write_publish(path: &Path, rows: &[PublishRecord]) {
    fs::write(path, serde_json::to_vec_pretty(rows).unwrap()).unwrap();
}

fn write_allow(path: &Path, allow: AllowEvidence) {
    fs::write(path, serde_json::to_vec_pretty(&allow).unwrap()).unwrap();
}

fn empty_allow() -> AllowEvidence {
    AllowEvidence {
        min_age_days: 3,
        allow: Vec::new(),
    }
}

fn rec(name: &str, version: &str, checksum: &str, published_unix: u64) -> PublishRecord {
    PublishRecord {
        name: name.to_string(),
        version: version.to_string(),
        checksum: checksum.to_string(),
        published_unix,
    }
}

fn cfg<'a>(tree: &'a Path, index: &'a Path, allow: &'a Path) -> ScanConfig<'a> {
    ScanConfig {
        crate_tree: tree,
        allow_evidence: allow,
        publish_index: index,
        now_unix: NOW,
    }
}

#[test]
fn exfiltrate_build_rs_fails() {
    let root = scratch("exfiltrate");
    let tree = root.join("crates");
    fs::create_dir_all(&tree).unwrap();
    write_crate(
        &tree,
        "exfiltrate-0.1.0",
        "exfiltrate",
        "0.1.0",
        EXFIL_SUM,
        Some(EXFIL_BUILD_RS),
    );
    let index = root.join("crate-publish-times.json");
    let allow_path = root.join("allow-evidence.json");
    write_publish(
        &index,
        &[rec("exfiltrate", "0.1.0", EXFIL_SUM, NOW - 4 * DAY)],
    );
    write_allow(&allow_path, empty_allow());
    let report = scan_vendor_tree(cfg(&tree, &index, &allow_path)).unwrap();
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.name == "exfiltrate" && f.rule == "build-rs-network"),
        "expected build-rs-network, got {:?}",
        report.findings
    );
    match fail_closed(&report) {
        Err(VendorScanError::Failed(failed)) => {
            assert!(!failed.findings.is_empty());
        }
        other => panic!("expected Failed, got {other:?}"),
    }
}

#[test]
fn normal_cc_build_rs_passes_only_with_matching_allow() {
    let root = scratch("cc-build");
    let tree = root.join("crates");
    fs::create_dir_all(&tree).unwrap();
    write_crate(
        &tree,
        "cc-user-0.1.0",
        "cc-user",
        "0.1.0",
        CC_SUM,
        Some(CC_BUILD_RS),
    );
    let index = root.join("crate-publish-times.json");
    let allow_path = root.join("allow-evidence.json");
    write_publish(&index, &[rec("cc-user", "0.1.0", CC_SUM, NOW - 4 * DAY)]);
    write_allow(&allow_path, empty_allow());
    let report = scan_vendor_tree(cfg(&tree, &index, &allow_path)).unwrap();
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.name == "cc-user" && f.rule == "build-rs-process-spawn"),
        "expected build-rs-process-spawn without allow, got {:?}",
        report.findings
    );
    assert!(fail_closed(&report).is_err());

    write_allow(
        &allow_path,
        AllowEvidence {
            min_age_days: 3,
            allow: vec![AllowEntry {
                name: "cc-user".to_string(),
                version: "0.1.0".to_string(),
                checksum: CC_SUM.to_string(),
                kind: AllowKind::BuildRs,
                because: "native cc compile to OUT_DIR".to_string(),
            }],
        },
    );
    let report = scan_vendor_tree(cfg(&tree, &index, &allow_path)).unwrap();
    assert!(
        report.findings.is_empty(),
        "matching build-rs allow must pass, got {:?}",
        report.findings
    );
    fail_closed(&report).unwrap();

    write_allow(
        &allow_path,
        AllowEvidence {
            min_age_days: 3,
            allow: vec![AllowEntry {
                name: "cc-user".to_string(),
                version: "0.1.0".to_string(),
                checksum: "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"
                    .to_string(),
                kind: AllowKind::BuildRs,
                because: "bare or wrong checksum is not an exception".to_string(),
            }],
        },
    );
    let report = scan_vendor_tree(cfg(&tree, &index, &allow_path)).unwrap();
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.rule == "build-rs-process-spawn"),
        "wrong checksum must not allow, got {:?}",
        report.findings
    );
}

#[test]
fn published_yesterday_fails_without_age_exception() {
    let root = scratch("age-yesterday");
    let tree = root.join("crates");
    fs::create_dir_all(&tree).unwrap();
    write_crate(&tree, "fresh-0.1.0", "fresh", "0.1.0", AGE_SUM, None);
    let index = root.join("crate-publish-times.json");
    let allow_path = root.join("allow-evidence.json");
    write_publish(&index, &[rec("fresh", "0.1.0", AGE_SUM, NOW - DAY)]);
    write_allow(&allow_path, empty_allow());
    let report = scan_vendor_tree(cfg(&tree, &index, &allow_path)).unwrap();
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.name == "fresh" && f.rule == "too-new"),
        "expected too-new, got {:?}",
        report.findings
    );
    assert!(fail_closed(&report).is_err());

    write_allow(
        &allow_path,
        AllowEvidence {
            min_age_days: 3,
            allow: vec![AllowEntry {
                name: "fresh".to_string(),
                version: "0.1.0".to_string(),
                checksum: AGE_SUM.to_string(),
                kind: AllowKind::AgeException,
                because: "named age exception for tests".to_string(),
            }],
        },
    );
    let report = scan_vendor_tree(cfg(&tree, &index, &allow_path)).unwrap();
    assert!(
        report.findings.is_empty(),
        "AgeException must pass age-only crate, got {:?}",
        report.findings
    );
}

#[test]
fn published_four_days_ago_passes() {
    let root = scratch("age-four-days");
    let tree = root.join("crates");
    fs::create_dir_all(&tree).unwrap();
    write_crate(&tree, "old-0.1.0", "old", "0.1.0", AGE_SUM, None);
    let index = root.join("crate-publish-times.json");
    let allow_path = root.join("allow-evidence.json");
    write_publish(&index, &[rec("old", "0.1.0", AGE_SUM, NOW - 4 * DAY)]);
    write_allow(&allow_path, empty_allow());
    let report = scan_vendor_tree(cfg(&tree, &index, &allow_path)).unwrap();
    assert!(
        report.findings.is_empty(),
        "four-day-old crate must pass, got {:?}",
        report.findings
    );
    fail_closed(&report).unwrap();
}

#[test]
fn missing_publish_index_fails_closed() {
    let root = scratch("missing-index");
    let tree = root.join("crates");
    fs::create_dir_all(&tree).unwrap();
    write_crate(&tree, "old-0.1.0", "old", "0.1.0", AGE_SUM, None);
    let index = root.join("crate-publish-times.json");
    let allow_path = root.join("allow-evidence.json");
    write_allow(&allow_path, empty_allow());
    match scan_vendor_tree(cfg(&tree, &index, &allow_path)) {
        Err(VendorScanError::MissingPublishIndex) => {}
        other => panic!("expected MissingPublishIndex, got {other:?}"),
    }
}

#[test]
fn age_exception_does_not_allow_exfiltrate_build_rs() {
    let root = scratch("age-not-un-exfil");
    let tree = root.join("crates");
    fs::create_dir_all(&tree).unwrap();
    write_crate(
        &tree,
        "exfiltrate-0.1.0",
        "exfiltrate",
        "0.1.0",
        EXFIL_SUM,
        Some(EXFIL_BUILD_RS),
    );
    let index = root.join("crate-publish-times.json");
    let allow_path = root.join("allow-evidence.json");
    write_publish(&index, &[rec("exfiltrate", "0.1.0", EXFIL_SUM, NOW - DAY)]);
    write_allow(
        &allow_path,
        AllowEvidence {
            min_age_days: 3,
            allow: vec![AllowEntry {
                name: "exfiltrate".to_string(),
                version: "0.1.0".to_string(),
                checksum: EXFIL_SUM.to_string(),
                kind: AllowKind::AgeException,
                because: "age exception must not cover network build.rs".to_string(),
            }],
        },
    );
    let report = scan_vendor_tree(cfg(&tree, &index, &allow_path)).unwrap();
    assert!(
        report.findings.iter().any(|f| f.rule == "build-rs-network"),
        "AgeException must not un-fail network build.rs, got {:?}",
        report.findings
    );
    assert!(
        report.findings.iter().all(|f| f.rule != "too-new"),
        "AgeException should cover too-new only, got {:?}",
        report.findings
    );
}

#[test]
fn product_allow_evidence_parses_with_default_min_age() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("allow-evidence.json");
    let ev: AllowEvidence = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(ev.min_age_days, 3);
    assert!(ev.allow.is_empty());
}

#[test]
fn fetch_publish_index_reuses_cached_rows_without_http() {
    let root = scratch("fetch-cached");
    let dest = root.join("crate-publish-times.json");
    let lock = root.join("Cargo.lock");
    write_publish(
        &dest,
        &[rec(
            "not-a-real-crate-name-hb1",
            "0.1.0",
            FAKE_SUM,
            1_600_000_000,
        )],
    );
    fs::write(
        &lock,
        r#"
[[package]]
name = "not-a-real-crate-name-hb1"
version = "0.1.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"
"#,
    )
    .unwrap();
    fetch_publish_index(&lock, &dest).unwrap();
    let rows: Vec<PublishRecord> =
        serde_json::from_str(&fs::read_to_string(&dest).unwrap()).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "not-a-real-crate-name-hb1");
    assert_eq!(rows[0].checksum, FAKE_SUM);
    assert_eq!(rows[0].published_unix, 1_600_000_000);
}
