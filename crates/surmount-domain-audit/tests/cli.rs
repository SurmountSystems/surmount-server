//! Hermetic PATH-fixture tests ported from script/test-domain-audit.sh.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_surmount-domain-audit")
}

fn scratch(label: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!(
        "surmount-domain-audit-{}-{}-{}",
        label,
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

/// Write an executable fixture from a child sh, not from this process.
/// Tests run in parallel threads; if this process held the write fd, a
/// sibling test's fork could inherit it and exec of the fixture fails with
/// ETXTBSY (Text file busy).
fn write_exec(path: &std::path::Path, body: &str) {
    let status = Command::new("/bin/sh")
        .arg("-c")
        .arg(r#"printf '%s' "$2" > "$1" && chmod 0755 "$1""#)
        .arg("sh")
        .arg(path)
        .arg(body)
        .status()
        .unwrap();
    assert!(
        status.success(),
        "writing {} failed: {status}",
        path.display()
    );
}

struct Harness {
    bin_dir: PathBuf,
    fixture: PathBuf,
}

impl Harness {
    fn new() -> Self {
        let root = scratch("h");
        let bin_dir = root.join("bin");
        let fixture = root.join("rr");
        fs::create_dir_all(&bin_dir).unwrap();
        fs::create_dir_all(&fixture).unwrap();
        let fixture_q = fixture.display().to_string();
        let dig = bin_dir.join("dig");
        write_exec(
            &dig,
            &format!(
                r#"#!/bin/sh
set -eu
FIXTURE={fixture_q:?}
name=""
rrtype="A"
ptr=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    +*) shift ;;
    @*) shift ;;
    -x) ptr="$2"; shift 2 ;;
    *)
      if [ -z "$name" ]; then name="$1"; else rrtype="$1"; fi
      shift
      ;;
  esac
done
if [ -n "$ptr" ]; then
  f="$FIXTURE/$ptr/PTR"
  [ -f "$f" ] && cat "$f"
  exit 0
fi
[ -n "$rrtype" ] || rrtype="A"
f="$FIXTURE/$name/$rrtype"
[ -f "$f" ] && cat "$f"
exit 0
"#
            ),
        );
        let curl = bin_dir.join("curl");
        write_exec(
            &curl,
            r#"#!/bin/sh
set -eu
url=""
have_write_out=0
while [ "$#" -gt 0 ]; do
  case "$1" in
    --write-out) have_write_out=1; shift 2 ;;
    --output|--max-redirs|--connect-timeout|--max-time|--user-agent) shift 2 ;;
    --silent|--show-error|--location|--fail) shift ;;
    http://*|https://*) url="$1"; shift ;;
    *) shift ;;
  esac
done
case "$url" in
  *mta-sts.*) exit 22 ;;
esac
if [ "$have_write_out" = 1 ]; then
  printf '%s' "code=200 remote=203.0.113.10 connect=0.001s tls=0.002s total=0.003s redirects=0 final=${url}"
fi
exit 0
"#,
        );
        let openssl = bin_dir.join("openssl");
        write_exec(
            &openssl,
            r#"#!/bin/sh
set -eu
if [ "${1:-}" = "s_client" ]; then
  printf '%s\n' "CONNECTED(00000003)"
  exit 0
fi
if [ "${1:-}" = "x509" ]; then
  case " $* " in
    *" -subject "*) printf '%s\n' "subject=CN=hermetic.test" ;;
  esac
  case " $* " in
    *" -issuer "*) printf '%s\n' "issuer=CN=hermetic-issuer" ;;
  esac
  case " $* " in
    *" -dates "*) printf '%s\n' "notBefore=Jan 1 00:00:00 2026 GMT" "notAfter=Jan 1 00:00:00 2027 GMT" ;;
  esac
  exit 0
fi
exit 0
"#,
        );
        Self { bin_dir, fixture }
    }

    fn write_rr(&self, qname: &str, rrtype: &str, lines: &[&str]) {
        let dir = self.fixture.join(qname);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(rrtype), format!("{}\n", lines.join("\n"))).unwrap();
    }

    fn seed_apex_web(&self, apex: &str) {
        self.write_rr(
            apex,
            "NS",
            &["dns1.registrar-servers.com.", "dns2.registrar-servers.com."],
        );
        self.write_rr(
            apex,
            "SOA",
            &["dns1.registrar-servers.com. hostmaster.example.test. 1 3600 600 1209600 3600"],
        );
        self.write_rr(apex, "A", &["203.0.113.10"]);
        self.write_rr(apex, "AAAA", &["2001:db8::10"]);
        self.write_rr(&format!("www.{apex}"), "A", &["203.0.113.10"]);
        self.write_rr(&format!("www.{apex}"), "AAAA", &["2001:db8::10"]);
    }

    fn reset(&self) {
        let _ = fs::remove_dir_all(&self.fixture);
        fs::create_dir_all(&self.fixture).unwrap();
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        let path = format!(
            "{}:{}",
            self.bin_dir.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let out = Command::new(bin())
            .args(args)
            .env("PATH", path)
            .output()
            .expect("run audit");
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.code().unwrap_or(1), combined)
    }
}

#[test]
fn help_version_and_usage() {
    let h = Harness::new();
    let (rc, out) = h.run(&["--help"]);
    assert_eq!(rc, 0);
    assert!(out.contains("Usage:"));
    assert!(out.contains("stalwart"));
    assert!(out.to_ascii_lowercase().contains("read-only"));
    assert!(out.contains("--mail-domain"));
    assert!(out.contains("--static-site"));
    assert!(out.contains("cryptoquick.com"));
    assert!(out.contains("MX flip"));
    let (rc, out) = h.run(&["--version"]);
    assert_eq!(rc, 0);
    assert!(out.contains("surmount-domain-audit"));
    let (rc, out) = h.run(&[]);
    assert_eq!(rc, 64);
    assert!(out.to_ascii_lowercase().contains("domain is required") || out.contains("Usage:"));
    let (rc, _) = h.run(&["--not-a-real-flag", "example.com"]);
    assert_eq!(rc, 64);
}

#[test]
fn leftover_parent_dnssec_without_dnskey_is_fail() {
    let h = Harness::new();
    h.seed_apex_web("cryptoquick.com");
    h.write_rr(
        "cryptoquick.com",
        "DS",
        &["370 13 2 aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"],
    );
    h.write_rr(
        "cryptoquick.com",
        "MX",
        &["10 eforward1.registrar-servers.com."],
    );
    h.write_rr("eforward1.registrar-servers.com", "A", &["203.0.113.53"]);
    let (rc, out) = h.run(&["--no-color", "--timeout", "2", "cryptoquick.com"]);
    assert!(out.contains("[FAIL]") && out.contains("DS record exists but no DNSKEY"));
    assert_eq!(rc, 2);
}

#[test]
fn sha1_digest_type_1_fails_with_and_without_dnskey() {
    let h = Harness::new();
    h.seed_apex_web("sha1-noden.test");
    h.write_rr(
        "sha1-noden.test",
        "DS",
        &["2368 13 1 aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"],
    );
    let (rc, out) = h.run(&[
        "--no-color",
        "--timeout",
        "2",
        "--static-site",
        "sha1-noden.test",
    ]);
    assert!(out.contains("[FAIL]") && (out.contains("digest type 1") || out.contains("SHA-1")));
    assert_eq!(rc, 2);

    h.reset();
    h.seed_apex_web("sha1-withkey.test");
    h.write_rr(
        "sha1-withkey.test",
        "DS",
        &["370 13 1 bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"],
    );
    h.write_rr(
        "sha1-withkey.test",
        "DNSKEY",
        &["257 3 13 cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"],
    );
    let (rc, out) = h.run(&[
        "--no-color",
        "--timeout",
        "2",
        "--static-site",
        "sha1-withkey.test",
    ]);
    assert!(out.contains("[FAIL]") && (out.contains("digest type 1") || out.contains("SHA-1")));
    assert!(!out.contains("[PASS] DNSSEC delegation and DNSKEY"));
    assert_eq!(rc, 2);
}

#[test]
fn type2_ds_plus_dnskey_pass_unsigned_info() {
    let h = Harness::new();
    h.seed_apex_web("dnssec-ok.test");
    h.write_rr(
        "dnssec-ok.test",
        "DS",
        &["370 13 2 aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"],
    );
    h.write_rr(
        "dnssec-ok.test",
        "DNSKEY",
        &["257 3 13 cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"],
    );
    let (rc, out) = h.run(&[
        "--no-color",
        "--timeout",
        "2",
        "--static-site",
        "dnssec-ok.test",
    ]);
    assert!(out.contains("[PASS] DNSSEC delegation and DNSKEY"));
    assert!(!out.contains("[FAIL]") || !out.contains("digest type 1"));
    assert!(!out.contains("[INFO] DNSSEC is not enabled"));
    let _ = rc;

    h.reset();
    h.seed_apex_web("unsigned.test");
    let (_rc, out) = h.run(&[
        "--no-color",
        "--timeout",
        "2",
        "--static-site",
        "unsigned.test",
    ]);
    assert!(out.contains("[INFO] DNSSEC is not enabled"));
    assert!(!out.contains("[FAIL]") || !out.contains("digest type"));
}

fn mailbox_complete(h: &Harness, apex: &str, mx: &str) {
    h.seed_apex_web(apex);
    h.write_rr(apex, "MX", &[mx]);
    if mx.contains("eforward") {
        h.write_rr("eforward1.registrar-servers.com", "A", &["203.0.113.53"]);
    } else {
        let host = mx
            .split_whitespace()
            .nth(1)
            .unwrap_or("")
            .trim_end_matches('.');
        h.write_rr(host, "A", &["203.0.113.11"]);
    }
    h.write_rr(apex, "TXT", &[r#""v=spf1 a:mail.example.test -all""#]);
    h.write_rr(
        apex,
        "CAA",
        &[
            r#"0 issue "letsencrypt.org""#,
            r#"0 issuewild "letsencrypt.org""#,
        ],
    );
    h.write_rr(
        &format!("_dmarc.{apex}"),
        "TXT",
        &[r#""v=DMARC1; p=none; rua=mailto:admin@example.test""#],
    );
    h.write_rr(
        &format!("stalwart._domainkey.{apex}"),
        "TXT",
        &[r#""v=DKIM1; k=ed25519; p=hermeticed25519key""#],
    );
    h.write_rr(
        &format!("stalwart-rsa._domainkey.{apex}"),
        "TXT",
        &[r#""v=DKIM1; k=rsa; p=hermeticrsakey""#],
    );
    h.write_rr(
        &format!("_smtp._tls.{apex}"),
        "TXT",
        &[r#""v=TLSRPTv1; rua=mailto:admin@example.test""#],
    );
}

#[test]
fn extra_mailbox_missing_and_eforward_and_custom_mx() {
    let h = Harness::new();
    h.seed_apex_web("cryptoquick.com");
    h.write_rr(
        "cryptoquick.com",
        "MX",
        &["10 eforward1.registrar-servers.com."],
    );
    h.write_rr("eforward1.registrar-servers.com", "A", &["203.0.113.53"]);
    let (rc, out) = h.run(&["--no-color", "--timeout", "2", "cryptoquick.com"]);
    assert!(out.contains("[FAIL]") && out.contains("SPF"));
    assert!(out.contains("selector 'stalwart'"));
    assert!(out.contains("selector 'stalwart-rsa'"));
    assert!(out.contains("DMARC"));
    assert!(out.contains("TLS-RPT") || out.contains("TLS reporting"));
    assert!(out.contains("CAA"));
    assert!(
        out.contains("eforward") || out.contains("Email Forwarding") || out.contains("public MX")
    );
    assert!(!out.contains("[FAIL]") || !out.contains("MTA-STS") || out.contains("not required"));
    assert_eq!(rc, 2);

    h.reset();
    mailbox_complete(
        &h,
        "baxterartworks.com",
        "10 eforward1.registrar-servers.com.",
    );
    let (rc, out) = h.run(&["--no-color", "--timeout", "2", "baxterartworks.com"]);
    assert!(
        out.contains("eforward") || out.contains("Email Forwarding") || out.contains("public MX")
    );
    assert!(out.contains("[WARN]") && out.contains("p=none"));
    assert!(
        out.to_ascii_lowercase().contains("mta-sts is not required")
            || out
                .to_ascii_lowercase()
                .contains("mta-sts is not configured")
    );
    assert_eq!(rc, 2);

    h.reset();
    mailbox_complete(&h, "baxterartworks.com", "10 mail.baxterartworks.com.");
    let (rc, out) = h.run(&["--no-color", "--timeout", "2", "baxterartworks.com"]);
    assert!(
        !out.contains("[FAIL]"),
        "complete extra mailbox + custom MX must not FAIL: {out}"
    );
    assert!(out.contains("[WARN]") && out.contains("p=none"));
    assert_eq!(rc, 1);
}

#[test]
fn emailtype_fwd_static_site_and_flags() {
    let h = Harness::new();
    mailbox_complete(&h, "baxterartworks.com", "10 mail.baxterartworks.com.");
    let path = format!(
        "{}:{}",
        h.bin_dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = Command::new(bin())
        .args(["--no-color", "--timeout", "2", "baxterartworks.com"])
        .env("PATH", &path)
        .env("SURMOUNT_DOMAIN_AUDIT_EMAIL_TYPE", "FWD")
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        text.contains("EmailType") || text.contains("FWD") || text.contains("Email Forwarding")
    );
    assert_eq!(out.status.code().unwrap_or(1), 2);

    h.reset();
    h.seed_apex_web("btcfur.com");
    h.write_rr("btcfur.com", "MX", &["10 eforward1.registrar-servers.com."]);
    h.write_rr("eforward1.registrar-servers.com", "A", &["203.0.113.53"]);
    let (_rc, out) = h.run(&["--no-color", "--timeout", "2", "btcfur.com"]);
    assert!(!out.contains("[FAIL]") || !(out.contains("eforward") && out.contains("[FAIL]")));
    let fail_mail = out.contains("[FAIL]")
        && (out.contains("SPF")
            || out.contains("DKIM")
            || out.contains("DMARC")
            || out.contains("TLS-RPT")
            || out.contains("CAA"));
    assert!(!fail_mail);
    assert!(
        !(out.to_ascii_lowercase().contains("mailbox domain")
            && out.contains("Mail records: required"))
    );

    h.reset();
    h.seed_apex_web("mail.example.test");
    h.write_rr(
        "mail.example.test",
        "MX",
        &["10 eforward1.registrar-servers.com."],
    );
    h.write_rr("eforward1.registrar-servers.com", "A", &["203.0.113.53"]);
    let (rc, out) = h.run(&[
        "--no-color",
        "--timeout",
        "2",
        "--mail-domain",
        "mail.example.test",
    ]);
    assert!(out.contains("selector 'stalwart'"));
    assert!(out.contains("selector 'stalwart-rsa'"));
    assert_eq!(rc, 2);

    h.reset();
    h.seed_apex_web("cryptoquick.com");
    h.write_rr(
        "cryptoquick.com",
        "DS",
        &["370 13 2 aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"],
    );
    let (_rc, out) = h.run(&[
        "--no-color",
        "--timeout",
        "2",
        "--static-site",
        "cryptoquick.com",
    ]);
    assert!(!out.contains("selector 'stalwart'") || !out.contains("[FAIL]"));
    assert!(out.contains("DS record exists but no DNSKEY"));

    let (rc, _) = h.run(&[
        "--no-color",
        "--mail-domain",
        "--static-site",
        "example.test",
    ]);
    assert_eq!(rc, 64);
}

#[test]
fn check_tls_usage() {
    let h = Harness::new();
    let (rc, _) = h.run(&["check-tls"]);
    assert_eq!(rc, 2);
}

#[test]
fn output_file_is_a_plain_text_copy_of_the_report() {
    let h = Harness::new();
    h.seed_apex_web("plain.test");
    let out_file = scratch("output").join("report.txt");
    let out_arg = out_file.display().to_string();
    let (rc, out) = h.run(&["--output", &out_arg, "--timeout", "2", "plain.test"]);
    let saved = fs::read_to_string(&out_file).expect("--output must write the report");
    assert!(saved.starts_with("Domain posture audit\n"), "{saved}");
    assert!(saved.contains("Target:      plain.test"), "{saved}");
    assert!(
        saved.contains("[PASS] Name servers are published"),
        "{saved}"
    );
    for line in saved.lines() {
        assert!(out.contains(line), "saved line missing from stdout: {line}");
    }
    assert!(!saved.contains('\u{1b}'), "report must be plain text");
    assert_ne!(rc, 64);
}

#[test]
fn output_file_write_failure_is_exit_64() {
    let h = Harness::new();
    h.seed_apex_web("plain.test");
    let bad = scratch("output-bad").join("missing-dir").join("report.txt");
    let bad_arg = bad.display().to_string();
    let (rc, out) = h.run(&["--output", &bad_arg, "--timeout", "2", "plain.test"]);
    assert_eq!(rc, 64, "{out}");
    assert!(out.contains("could not write --output"), "{out}");
}

fn smtp_openssl(h: &Harness, exit: i32) -> PathBuf {
    let log = h.bin_dir.join("openssl.args");
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >> {log:?}\nif [ \"$1\" = s_client ] && [ {exit} -ne 0 ]; then\n  echo 'verify error:num=62:hostname mismatch' >&2\nfi\nexit {exit}\n",
        log = log.display().to_string(),
    );
    let openssl = h.bin_dir.join("openssl");
    write_exec(&openssl, &script);
    log
}

#[test]
fn smtp_starttls_tests_the_lowest_preference_mx() {
    let h = Harness::new();
    h.seed_apex_web("smtp.test");
    h.write_rr(
        "smtp.test",
        "MX",
        &["20 backup.smtp.test.", "10 primary.smtp.test."],
    );
    h.write_rr("primary.smtp.test", "A", &["203.0.113.25"]);
    h.write_rr("backup.smtp.test", "A", &["203.0.113.26"]);
    let log = smtp_openssl(&h, 0);
    let (_rc, out) = h.run(&["--smtp", "--timeout", "2", "smtp.test"]);
    assert!(out.contains("4. SMTP STARTTLS"), "{out}");
    assert!(
        out.contains("[PASS] STARTTLS on primary.smtp.test:25"),
        "{out}"
    );
    let args = fs::read_to_string(&log).unwrap();
    assert!(
        args.contains("s_client -starttls smtp -connect primary.smtp.test:25"),
        "{args}"
    );
    assert!(
        args.contains("-verify_hostname primary.smtp.test"),
        "{args}"
    );
    assert!(args.contains("-verify_return_error"), "{args}");
}

#[test]
fn smtp_starttls_failure_is_fail_and_without_flag_is_not_run() {
    let h = Harness::new();
    h.seed_apex_web("smtp.test");
    h.write_rr("smtp.test", "MX", &["10 primary.smtp.test."]);
    h.write_rr("primary.smtp.test", "A", &["203.0.113.25"]);
    let log = smtp_openssl(&h, 1);
    let (rc, out) = h.run(&["--smtp", "--timeout", "2", "smtp.test"]);
    assert!(
        out.contains(
            "[FAIL] STARTTLS on primary.smtp.test:25 failed: verify error:num=62:hostname mismatch"
        ),
        "{out}"
    );
    assert_eq!(rc, 2, "{out}");
    fs::remove_file(&log).unwrap();
    let (_rc, out) = h.run(&["--timeout", "2", "smtp.test"]);
    assert!(!out.contains("SMTP STARTTLS"), "{out}");
    assert!(!log.exists(), "openssl must not run without --smtp");
}

/// Replace the harness curl: print WRITE_OUT on stdout, STDERR on stderr,
/// and exit EXIT.
fn https_curl(h: &Harness, write_out: &str, stderr: &str, exit: i32) {
    let script = format!(
        "#!/bin/sh\nprintf '%s' '{write_out}'\nprintf '%s\\n' '{stderr}' >&2\nexit {exit}\n"
    );
    write_exec(&h.bin_dir.join("curl"), &script);
}

#[test]
fn https_reachable_2xx_is_pass() {
    let h = Harness::new();
    h.seed_apex_web("web.test");
    let (_rc, out) = h.run(&["--static-site", "--timeout", "2", "web.test"]);
    assert!(
        out.contains("[PASS] HTTPS is reachable (code=200 remote=203.0.113.10"),
        "{out}"
    );
    assert!(!out.contains("is not reachable"), "{out}");
}

#[test]
fn https_curl_failure_is_fail() {
    let h = Harness::new();
    h.seed_apex_web("web.test");
    https_curl(
        &h,
        "code=000 remote= connect=0.000s tls=0.000s total=2.000s redirects=0 final=https://web.test/",
        "curl: (7) Failed to connect to web.test port 443: Connection refused",
        7,
    );
    let (rc, out) = h.run(&["--static-site", "--timeout", "2", "web.test"]);
    assert!(
        out.contains("[FAIL] HTTPS https://web.test/ is not reachable: curl exited 7: curl: (7) Failed to connect"),
        "{out}"
    );
    assert!(!out.contains("[PASS] HTTPS is reachable"), "{out}");
    assert_eq!(rc, 2, "{out}");
}

#[test]
fn https_5xx_final_status_is_fail() {
    let h = Harness::new();
    h.seed_apex_web("web.test");
    https_curl(
        &h,
        "code=503 remote=203.0.113.10 connect=0.001s tls=0.002s total=0.003s redirects=0 final=https://web.test/",
        "",
        0,
    );
    let (rc, out) = h.run(&["--static-site", "--timeout", "2", "web.test"]);
    assert!(
        out.contains("[FAIL] HTTPS https://web.test/ is not reachable: final HTTP status \"503\""),
        "{out}"
    );
    assert_eq!(rc, 2, "{out}");
}
