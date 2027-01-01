//! HA bootstrap contracts from spec 4.4, 5.4, 5.5, and 12.
//! Compiles without lib.rs until 2b-1 adds `pub mod ha_bootstrap`.

#[path = "../src/ha_bootstrap.rs"]
mod ha_bootstrap;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use ha_bootstrap::{
    BootstrapJournal, DnsRecord, DnsSwitchJournal, EX_CONFIG, FAILOVER_TTL_SECONDS,
    HOST_LOCAL_ONIONS_NAME, HOST_LOCAL_OVERLAY_NAME, JOURNAL_FILE_NAME, LEGACY_DKIM_RETAIN_DAYS,
    NodeId, apply_dns_update, bind_journal, certificate_hostnames, config_fingerprint,
    dmarc_policy_is_quarantine, dns_adapter_preflight, dns_switch_converged,
    dns_switch_journal_json, dns_switch_partial_alert, dns_switch_retry, dnssec_records_preserved,
    legacy_dkim_may_retire, legacy_dkim_selectors, load_dns_switch_journal, load_journal,
    looks_like_private_key_material, maybe_dispatch, mx_targets_mail_surmount_systems,
    parse_config, parse_dns_switch_journal, public_directory_omits_restricted,
    record_public_onions, reject_arti_generate_if_needed, render_host_local_overlay, run_bootstrap,
    signing_dkim_selectors, spf_policy_acceptable, tls_edge_key_path, tls_mail_key_path,
    tls_private_paths_are_host_local, verify_identities, write_dns_switch_journal,
};

fn rec(name: &str, record_type: &str, value: &str, ttl: u32) -> DnsRecord {
    DnsRecord {
        name: name.to_string(),
        record_type: record_type.to_string(),
        value: value.to_string(),
        ttl,
    }
}

fn temp_dir(label: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "ha-bootstrap-{label}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

fn base_json(node: &str, host_local: &Path, journal: &Path, extra_services: &str) -> String {
    format!(
        r#"{{
  "node": "{node}",
  "host_local_dir": "{}",
  "journal_dir": "{}",
  "witness_approved": false,
  "quorum_mode": "manual-fenced",
  "services": [{extra_services}]
}}"#,
        host_local.display(),
        journal.display()
    )
}

fn mail_service(mode: &str, expected: &str, observed: &str) -> String {
    format!(
        r#"{{
    "name": "mail",
    "identity_mode": "{mode}",
    "expected_onion": "{expected}",
    "observed_onion": "{observed}"
  }}"#
    )
}

#[test]
fn maybe_dispatch_ignores_other_commands() {
    assert!(maybe_dispatch(&[String::from("deploy")]).is_none());
    assert!(maybe_dispatch(&[String::from("blue-green")]).is_none());
}

#[test]
fn maybe_dispatch_ha_bootstrap_requires_config() {
    let err = maybe_dispatch(&[
        String::from("surmount-deploy-host"),
        String::from("ha-bootstrap"),
    ])
    .expect("ha-bootstrap is this command")
    .expect_err("missing --config fails closed");
    assert_eq!(err.exit_code, EX_CONFIG);
    assert!(err.message.contains("--config"));
}

#[test]
fn onion_missing_expected_identity_fails_closed() {
    let dir = temp_dir("missing-id");
    let json = base_json(
        "surmount-1",
        &dir.join("hl"),
        &dir.join("j"),
        r#"{ "name": "mail", "identity_mode": "existing" }"#,
    );
    let cfg = parse_config(&json).unwrap();
    let err = verify_identities(&cfg).expect_err("existing mode needs expected_onion");
    assert_eq!(err.exit_code, EX_CONFIG);
    assert!(err.message.contains("missing expected identity"));
    assert!(!dir.join("j").join(JOURNAL_FILE_NAME).is_file());
}

#[test]
fn onion_identity_mismatch_exits_78_and_writes_nothing() {
    let dir = temp_dir("mismatch");
    let json = base_json(
        "surmount-1",
        &dir.join("hl"),
        &dir.join("j"),
        &mail_service("existing", "expected.onion", "other.onion"),
    );
    let cfg = parse_config(&json).unwrap();
    let err = run_bootstrap(&cfg).expect_err("mismatch must stop");
    assert_eq!(err.exit_code, EX_CONFIG);
    assert!(err.message.contains("identity mismatch"));
    assert!(!dir.join("j").join(JOURNAL_FILE_NAME).is_file());
    assert!(!dir.join("hl").join(HOST_LOCAL_OVERLAY_NAME).is_file());
}

#[test]
fn reject_arti_generate_if_needed_fails_closed() {
    let err =
        reject_arti_generate_if_needed(&[String::from("--generate"), String::from("if-needed")])
            .expect_err("if-needed is forbidden");
    assert!(err.message.contains("if-needed"));
    let json = r#"{
  "node": "surmount-1",
  "host_local_dir": "/tmp/hl",
  "journal_dir": "/tmp/j",
  "arti_args": ["hss", "--generate", "if-needed"]
}"#;
    let err = parse_config(json).expect_err("config with if-needed fails");
    assert!(err.message.contains("if-needed"));
}

#[test]
fn interrupted_bootstrap_resumes_only_from_same_journal() {
    let dir = temp_dir("resume");
    let hl = dir.join("hl");
    let journal_dir = dir.join("j");
    let json = base_json(
        "surmount-1",
        &hl,
        &journal_dir,
        &mail_service("bootstrap", "", "first.onion"),
    );
    let cfg = parse_config(&json).unwrap();
    run_bootstrap(&cfg).unwrap();
    let loaded = load_journal(&journal_dir)
        .unwrap()
        .expect("journal written");
    assert_eq!(
        loaded.public_onions.get("mail").map(String::as_str),
        Some("first.onion")
    );
    assert_eq!(loaded.arti_generate, "no");

    let same = bind_journal(&cfg, Some(loaded.clone())).unwrap();
    assert_eq!(same.fingerprint, config_fingerprint(&cfg));

    let changed = base_json(
        "surmount-1",
        &hl,
        &journal_dir,
        &mail_service("bootstrap", "other.onion", "first.onion"),
    );
    let changed_cfg = parse_config(&changed).unwrap();
    let err = bind_journal(&changed_cfg, Some(loaded)).expect_err("fingerprint mismatch");
    assert!(err.message.contains("same durable journal"));
}

#[test]
fn never_generate_a_second_identity_when_journal_has_one() {
    let dir = temp_dir("second-id");
    let json = base_json(
        "surmount-1",
        &dir.join("hl"),
        &dir.join("j"),
        &mail_service("bootstrap", "", "first.onion"),
    );
    let cfg = parse_config(&json).unwrap();
    run_bootstrap(&cfg).unwrap();
    let mut journal = load_journal(&dir.join("j")).unwrap().unwrap();
    let again = base_json(
        "surmount-1",
        &dir.join("hl"),
        &dir.join("j"),
        &mail_service("bootstrap", "", "second.onion"),
    );
    let cfg2 = parse_config(&again).unwrap();
    let err = record_public_onions(&cfg2, &mut journal).expect_err("second identity refused");
    assert_eq!(err.exit_code, EX_CONFIG);
    assert!(err.message.contains("will not generate a second identity"));
    assert_eq!(journal.public_onions.get("mail").unwrap(), "first.onion");
}

#[test]
fn onion_public_directory_excludes_restricted_services() {
    let dir = temp_dir("restricted");
    let json = base_json(
        "surmount-1",
        &dir.join("hl"),
        &dir.join("j"),
        r#"
    { "name": "mail", "identity_mode": "bootstrap", "observed_onion": "mail.onion" },
    { "name": "management-admin", "identity_mode": "bootstrap", "observed_onion": "admin.onion" },
    { "name": "replication", "identity_mode": "bootstrap", "observed_onion": "repl.onion" },
    { "name": "probes", "identity_mode": "bootstrap", "observed_onion": "probes.onion" }
  "#,
    );
    let cfg = parse_config(&json).unwrap();
    run_bootstrap(&cfg).unwrap();
    let journal = load_journal(&dir.join("j")).unwrap().unwrap();
    assert!(public_directory_omits_restricted(&journal));
    assert!(journal.public_onions.contains_key("mail"));
    assert!(!journal.public_onions.contains_key("management-admin"));
    assert!(!journal.public_onions.contains_key("replication"));
    assert!(!journal.public_onions.contains_key("probes"));
    let overlay = fs::read_to_string(dir.join("hl").join(HOST_LOCAL_OVERLAY_NAME)).unwrap();
    assert!(overlay.contains("identity.mode = \"existing\""));
    assert!(!overlay.contains("admin.onion"));
    assert!(!looks_like_private_key_material(&overlay));
}

#[test]
fn host_local_overlay_is_public_onions_only() {
    let mut journal = BootstrapJournal {
        schema: 1,
        node: NodeId::Surmount1,
        fingerprint: "x".into(),
        steps: Default::default(),
        identity_mode: ha_bootstrap::IdentityMode::Existing,
        public_onions: Default::default(),
        arti_generate: "no".into(),
    };
    journal
        .public_onions
        .insert("mail".into(), "mail.onion".into());
    let overlay = render_host_local_overlay(&journal).unwrap();
    assert!(overlay.contains("identity.mode = \"existing\""));
    assert!(overlay.contains("mail.onion"));
    assert!(!looks_like_private_key_material(&overlay));

    journal.public_onions.insert(
        "bad".into(),
        concat!(
            "-----BEGIN ",
            "PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----"
        )
        .into(),
    );
    let err = render_host_local_overlay(&journal).expect_err("private material refused");
    assert!(err.message.contains("private key"));
}

#[test]
fn deploy_dry_run_changes_no_slots_keys_or_dns() {
    let dir = temp_dir("dry");
    let json = base_json(
        "surmount-1",
        &dir.join("hl"),
        &dir.join("j"),
        &mail_service("bootstrap", "", "mail.onion"),
    );
    let mut cfg = parse_config(&json).unwrap();
    cfg.dry_run = true;
    run_bootstrap(&cfg).unwrap();
    assert!(!dir.join("j").join(JOURNAL_FILE_NAME).is_file());
    assert!(!dir.join("hl").join(HOST_LOCAL_OVERLAY_NAME).is_file());
    assert!(!dir.join("hl").join(HOST_LOCAL_ONIONS_NAME).is_file());
}

#[test]
fn bootstrap_is_idempotent() {
    let dir = temp_dir("idem");
    let json = base_json(
        "surmount-1",
        &dir.join("hl"),
        &dir.join("j"),
        &mail_service("bootstrap", "", "mail.onion"),
    );
    let cfg = parse_config(&json).unwrap();
    run_bootstrap(&cfg).unwrap();
    let first = fs::read_to_string(dir.join("hl").join(HOST_LOCAL_OVERLAY_NAME)).unwrap();
    run_bootstrap(&cfg).unwrap();
    let second = fs::read_to_string(dir.join("hl").join(HOST_LOCAL_OVERLAY_NAME)).unwrap();
    assert_eq!(first, second);
    let journal = load_journal(&dir.join("j")).unwrap().unwrap();
    assert!(
        journal
            .steps
            .values()
            .all(|s| s == "done" || s == "skipped")
    );
}

#[test]
fn dkim_selectors_are_distinct_per_host() {
    let a = signing_dkim_selectors(NodeId::Surmount1);
    let b = signing_dkim_selectors(NodeId::Surmount2);
    assert_eq!(a[0], "surmount-1-ed25519-1");
    assert_eq!(a[1], "surmount-1-rsa-1");
    assert_eq!(b[0], "surmount-2-ed25519-1");
    assert_eq!(b[1], "surmount-2-rsa-1");
    assert_ne!(a[0], b[0]);
    assert_ne!(a[1], b[1]);
    assert_eq!(legacy_dkim_selectors(), &["stalwart", "stalwart-rsa"]);
    assert!(!legacy_dkim_may_retire(29));
    assert!(legacy_dkim_may_retire(LEGACY_DKIM_RETAIN_DAYS));
}

#[test]
fn certs_each_host_keeps_independent_tls_paths() {
    assert!(tls_private_paths_are_host_local(
        NodeId::Surmount1,
        NodeId::Surmount2
    ));
    assert_ne!(
        tls_edge_key_path(NodeId::Surmount1),
        tls_mail_key_path(NodeId::Surmount1)
    );
    let names = certificate_hostnames(NodeId::Surmount2);
    assert!(names.contains(&"mail.surmount.systems".to_string()));
    assert!(names.contains(&"surmount-2.surmount.systems".to_string()));
}

#[test]
fn certs_concurrent_dns01_challenges_preserve_each_other() {
    let current = vec![
        rec("_acme-challenge", "TXT", "peer-token", 300),
        rec("_acme-challenge", "TXT", "ours-old", 300),
    ];
    let desired = vec![rec("_acme-challenge", "TXT", "ours-new", 300)];
    let owned = vec!["ours-old".to_string(), "ours-new".to_string()];
    let report = apply_dns_update(Some(1), &current, 1, &desired, &owned).unwrap();
    let txt: Vec<&str> = report
        .records
        .iter()
        .filter(|r| r.record_type == "TXT")
        .map(|r| r.value.as_str())
        .collect::<Vec<&str>>();
    assert!(txt.contains(&"peer-token"));
    assert!(txt.contains(&"ours-new"));
    assert!(!txt.contains(&"ours-old"));
}

#[test]
fn dns_switch_preserves_unrelated_records_and_rejects_stale_epoch() {
    let current = vec![
        rec(
            "mail.surmount.systems",
            "MX",
            "10 mail.surmount.systems.",
            300,
        ),
        rec(
            "surmount.systems",
            "TXT",
            "v=spf1 a:mail.surmount.systems include:_spf.google.com -all",
            300,
        ),
        rec(
            "_dmarc.surmount.systems",
            "TXT",
            "v=DMARC1; p=quarantine",
            300,
        ),
        rec("surmount.systems", "DNSKEY", "257 3 13 public", 3600),
        rec("mail.surmount.systems", "A", "192.0.2.10", 300),
        rec("unrelated.surmount.systems", "A", "192.0.2.99", 300),
    ];
    let desired = vec![rec("mail.surmount.systems", "A", "192.0.2.20", 300)];
    let report = apply_dns_update(Some(3), &current, 4, &desired, &[]).unwrap();
    assert_eq!(report.epoch, 4);
    let a = report
        .records
        .iter()
        .find(|r| r.name == "mail.surmount.systems" && r.record_type == "A")
        .unwrap();
    assert_eq!(a.value, "192.0.2.20");
    assert_eq!(a.ttl, FAILOVER_TTL_SECONDS);
    assert!(mx_targets_mail_surmount_systems(&report.records));
    let spf = report
        .records
        .iter()
        .find(|r| r.value.contains("v=spf1"))
        .unwrap();
    assert!(spf_policy_acceptable(&spf.value, "surmount.systems"));
    let dmarc = report
        .records
        .iter()
        .find(|r| r.name.starts_with("_dmarc"))
        .unwrap();
    assert!(dmarc_policy_is_quarantine(&dmarc.value));
    assert!(dnssec_records_preserved(&current, &report.records));
    assert!(
        report
            .records
            .iter()
            .any(|r| r.name == "unrelated.surmount.systems")
    );

    let stale = apply_dns_update(Some(5), &current, 4, &desired, &[]).expect_err("stale epoch");
    assert!(stale.message.contains("stale DNS epoch"));
}

#[test]
fn dns_adapter_preflight_requires_independence_from_horizon_and_primary() {
    let dir = temp_dir("dns-pre");
    let json = base_json("surmount-2", &dir.join("hl"), &dir.join("j"), "");
    let mut cfg = parse_config(&json).unwrap();
    cfg.dns.epoch = 1;
    cfg.dns.adapter_independent_of_horizon_and_primary = false;
    let err = dns_adapter_preflight(&cfg.dns).expect_err("laptop-only adapter fails");
    assert!(err.message.contains("horizon"));
    cfg.dns.adapter_independent_of_horizon_and_primary = true;
    dns_adapter_preflight(&cfg.dns).unwrap();
}

#[test]
fn dns_switch_journal_retries_until_converged_and_alerts_after_60s() {
    let dir = temp_dir("dns-journal");
    let mut journal = DnsSwitchJournal::new(7, 3, 1_000);
    assert!(!dns_switch_converged(&journal));
    assert!(!dns_switch_partial_alert(&journal, 1_050));
    assert!(dns_switch_partial_alert(&journal, 1_062));
    dns_switch_retry(&mut journal, true, false);
    assert!(!dns_switch_converged(&journal));
    dns_switch_retry(&mut journal, true, true);
    assert!(dns_switch_converged(&journal));
    write_dns_switch_journal(&dir, &journal).unwrap();
    let loaded = load_dns_switch_journal(&dir).unwrap().unwrap();
    assert_eq!(loaded, journal);
    let parsed = parse_dns_switch_journal(
        &serde_json::to_string(&dns_switch_journal_json(&journal)).unwrap(),
    )
    .unwrap();
    assert_eq!(parsed.epoch, 7);
}

#[test]
fn refuse_migrate_local_on_surmount_2() {
    let dir = temp_dir("migrate2");
    let json = base_json(
        "surmount-2",
        &dir.join("hl"),
        &dir.join("j"),
        &mail_service("migrate-local", "mail.onion", "mail.onion"),
    );
    let cfg = parse_config(&json).unwrap();
    let err = run_bootstrap(&cfg).expect_err("migrate-local stays on originating host");
    assert!(err.message.contains("migrate-local"));
}

#[test]
fn witness_unapproved_requires_manual_fenced() {
    let dir = temp_dir("witness");
    let json = format!(
        r#"{{
  "node": "surmount-1",
  "host_local_dir": "{}",
  "journal_dir": "{}",
  "witness_approved": false,
  "quorum_mode": "witness"
}}"#,
        dir.join("hl").display(),
        dir.join("j").display()
    );
    let cfg = parse_config(&json).unwrap();
    let err = run_bootstrap(&cfg).expect_err("witness mode without approval");
    assert!(err.message.contains("manual-fenced"));
}
