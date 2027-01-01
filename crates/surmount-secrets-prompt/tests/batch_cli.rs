//! Hermetic batch-mode CLI tests. oo7 file keyring. Synthetic secrets only.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use surmount_secrets_prompt::{GNOME_NETWORK_PASSWORD_SCHEMA, search_file_keyring};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_surmount-secrets-prompt")
}

fn temp_dir(label: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!(
        "surmount-secrets-prompt-batch-{}-{}-{}",
        label,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

/// Prepend dummy wipe binaries so store tests never touch the live clipboard.
fn path_with_wipe_stubs(dir: &std::path::Path) -> String {
    let bin_dir = dir.join("wipe-stubs");
    fs::create_dir_all(&bin_dir).unwrap();
    let stub = "#!/bin/sh\nset -eu\ncat >/dev/null || true\nexit 0\n";
    for name in ["xclip", "pbcopy", "wl-copy"] {
        let p = bin_dir.join(name);
        write_exec_via_child_sh(&p, stub);
    }
    format!(
        "{}:{}",
        bin_dir.display(),
        std::env::var("PATH").unwrap_or_default()
    )
}

const KEYRING_UNLOCK: &str = "surmount-test-keyring-unlock-9f3c";

/// Trap: if product still execs secret-tool, the log is non-empty and the store fails.
fn trap_secret_tool(dir: &std::path::Path) -> (PathBuf, PathBuf) {
    let trap_dir = dir.join("secret-tool-trap");
    fs::create_dir_all(&trap_dir).unwrap();
    let st_log = dir.join("secret-tool.log");
    write_exec_via_child_sh(
        trap_dir.join("secret-tool"),
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >>{}\necho 'secret-tool must not be the runtime path' >&2; exit 3\n",
            st_log.display()
        ),
    );
    (trap_dir, st_log)
}

fn path_with_trap_and_wipe(dir: &std::path::Path) -> (String, PathBuf) {
    let (trap_dir, st_log) = trap_secret_tool(dir);
    let wipe = path_with_wipe_stubs(dir);
    (format!("{}:{}", trap_dir.display(), wipe), st_log)
}

#[test]
fn batch_namecheap_staging_shape() {
    let staging = temp_dir("nc");
    let secret_file = staging.join("api-key.txt");
    fs::write(&secret_file, "SYNTHETIC-BATCH-KEY-9f3c2a1b").unwrap();

    let out = Command::new(bin())
        .args([
            "namecheap-api",
            "--host",
            "mail-lab",
            "--batch",
            "--staging",
            staging.to_str().unwrap(),
            "--api-user",
            "labuser",
            "--client-ip",
            "203.0.113.10",
            "--sld",
            "example",
            "--tld",
            "test",
            "--secret-file",
            secret_file.to_str().unwrap(),
        ])
        .output()
        .expect("run binary");

    assert!(
        out.status.success(),
        "stderr={} stdout={}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );

    let item = staging.join("namecheap-api");
    let attrs = fs::read_to_string(item.join("attributes")).unwrap();
    let secret = fs::read_to_string(item.join("secret")).unwrap();

    assert!(attrs.contains("surmount.kind=namecheap-api\n"));
    assert!(attrs.contains("surmount.host=mail-lab\n"));
    assert!(attrs.contains("surmount.path=/var/lib/surmount/secrets/acme/namecheap.env\n"));
    assert!(secret.contains("ApiUser=labuser\n"));
    assert!(secret.contains("ApiKey=SYNTHETIC-BATCH-KEY-9f3c2a1b\n"));
    assert!(secret.contains("ClientIp=203.0.113.10\n"));
    assert!(secret.contains("SLD=example\n"));
    assert!(secret.contains("TLD=test\n"));

    // Must not echo ApiKey on stdout/stderr.
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !combined.contains("SYNTHETIC-BATCH-KEY-9f3c2a1b"),
        "secret leaked to terminal output"
    );
}

#[test]
fn batch_namecheap_domain_flag_splits_sld_tld() {
    let staging = temp_dir("nc-domain");
    let secret_file = staging.join("api-key.txt");
    fs::write(&secret_file, "SYNTHETIC-DOMAIN-KEY-aa11bb22").unwrap();

    let out = Command::new(bin())
        .args([
            "namecheap-api",
            "--host",
            "surmount-1",
            "--batch",
            "--staging",
            staging.to_str().unwrap(),
            "--api-user",
            "labuser",
            "--client-ip",
            "203.0.113.10",
            "--domain",
            "example.co.uk",
            "--secret-file",
            secret_file.to_str().unwrap(),
        ])
        .output()
        .expect("run binary");

    assert!(
        out.status.success(),
        "stderr={} stdout={}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );

    let secret = fs::read_to_string(staging.join("namecheap-api").join("secret")).unwrap();
    assert!(secret.contains("SLD=example\n"));
    assert!(secret.contains("TLD=co.uk\n"));
    assert!(secret.contains("ApiKey=SYNTHETIC-DOMAIN-KEY-aa11bb22\n"));

    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !combined.contains("SYNTHETIC-DOMAIN-KEY-aa11bb22"),
        "secret leaked to terminal output"
    );
}

#[test]
fn batch_shc_api_staging_shape() {
    let staging = temp_dir("shc");
    let secret_file = staging.join("api-key.txt");
    fs::write(&secret_file, "shc_live_SYNTHETIC-BATCH-KEY-cc33dd44").unwrap();

    let out = Command::new(bin())
        .args([
            "shc-api",
            "--host",
            "surmount-1",
            "--batch",
            "--staging",
            staging.to_str().unwrap(),
            "--api-base",
            "https://blesta.sovereignhybridcompute.com/user-api/v2",
            "--service-id",
            "12345",
            "--secret-file",
            secret_file.to_str().unwrap(),
        ])
        .output()
        .expect("run binary");

    assert!(
        out.status.success(),
        "stderr={} stdout={}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );

    let item = staging.join("shc-api");
    let attrs = fs::read_to_string(item.join("attributes")).unwrap();
    let secret = fs::read_to_string(item.join("secret")).unwrap();

    assert!(attrs.contains("surmount.kind=shc-api\n"));
    assert!(attrs.contains("surmount.host=surmount-1\n"));
    assert!(attrs.contains("surmount.path=/var/lib/surmount/secrets/rdns/shc.env\n"));
    assert!(secret.contains("ApiKey=shc_live_SYNTHETIC-BATCH-KEY-cc33dd44\n"));
    assert!(secret.contains("ApiBase=https://blesta.sovereignhybridcompute.com/user-api/v2\n"));
    assert!(secret.contains("ServiceId=12345\n"));

    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !combined.contains("shc_live_SYNTHETIC-BATCH-KEY-cc33dd44"),
        "secret leaked to terminal output"
    );
}

#[test]
fn batch_shc_api_generate_refused() {
    let staging = temp_dir("shc-gen");
    let out = Command::new(bin())
        .args([
            "shc-api",
            "--host",
            "surmount-1",
            "--batch",
            "--generate",
            "--staging",
            staging.to_str().unwrap(),
        ])
        .output()
        .expect("run binary");

    assert!(
        !out.status.success(),
        "generate must be refused for shc-api"
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("generate") && (err.contains("refused") || err.contains("not")),
        "stderr should explain generate refuse: {err}"
    );
    assert!(!staging.join("shc-api").join("secret").exists());
}

#[test]
fn batch_shc_api_default_base_no_service_id() {
    let staging = temp_dir("shc-def");
    let secret_file = staging.join("api-key.txt");
    fs::write(&secret_file, "shc_live_SYNTHETIC-DEFAULT-BASE-ee55").unwrap();

    let out = Command::new(bin())
        .args([
            "shc-api",
            "--host",
            "surmount-1",
            "--batch",
            "--staging",
            staging.to_str().unwrap(),
            "--secret-file",
            secret_file.to_str().unwrap(),
        ])
        .output()
        .expect("run binary");

    assert!(
        out.status.success(),
        "stderr={} stdout={}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );

    let secret = fs::read_to_string(staging.join("shc-api").join("secret")).unwrap();
    assert!(secret.contains("ApiBase=https://blesta.sovereignhybridcompute.com/user-api/v2\n"));
    assert!(!secret.contains("ServiceId="));
}

#[test]
fn batch_empty_secret_fail_closed() {
    let staging = temp_dir("empty");
    let secret_file = staging.join("empty.txt");
    fs::write(&secret_file, "").unwrap();

    let out = Command::new(bin())
        .args([
            "stalwart-token",
            "--host",
            "mail-lab",
            "--batch",
            "--staging",
            staging.to_str().unwrap(),
            "--secret-file",
            secret_file.to_str().unwrap(),
        ])
        .output()
        .expect("run binary");

    assert!(!out.status.success(), "empty secret must fail closed");
    assert!(!staging.join("stalwart-token").join("secret").exists());
}

#[test]
fn batch_stalwart_token_staging_shape() {
    let staging = temp_dir("st-ok");
    let secret_file = staging.join("token.txt");
    fs::write(&secret_file, "SYNTHETIC-STALWART-BATCH-TOKEN-aa11").unwrap();

    let out = Command::new(bin())
        .args([
            "stalwart-token",
            "--host",
            "surmount-1",
            "--batch",
            "--staging",
            staging.to_str().unwrap(),
            "--secret-file",
            secret_file.to_str().unwrap(),
        ])
        .output()
        .expect("run binary");

    assert!(
        out.status.success(),
        "stderr={} stdout={}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );

    let item = staging.join("stalwart-token");
    let attrs = fs::read_to_string(item.join("attributes")).unwrap();
    let secret = fs::read_to_string(item.join("secret")).unwrap();
    assert!(attrs.contains("surmount.kind=stalwart-token\n"));
    assert!(attrs.contains("surmount.host=surmount-1\n"));
    assert!(attrs.contains("surmount.path=/var/lib/surmount/secrets/ui/stalwart-api-token\n"));
    assert_eq!(secret, "SYNTHETIC-STALWART-BATCH-TOKEN-aa11");

    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !combined.contains("SYNTHETIC-STALWART-BATCH-TOKEN-aa11"),
        "secret leaked to terminal output"
    );
    // Batch mode must not dump interactive next-steps noise (still OK if present,
    // but must never include the secret). Metadata write line is fine.
    assert!(combined.contains("wrote staging") || combined.contains("stalwart-token"));
}

#[test]
fn batch_stalwart_token_generate_refused() {
    let staging = temp_dir("st-gen");
    let out = Command::new(bin())
        .args([
            "stalwart-token",
            "--host",
            "surmount-1",
            "--batch",
            "--generate",
            "--staging",
            staging.to_str().unwrap(),
        ])
        .output()
        .expect("run binary");

    assert!(
        !out.status.success(),
        "generate must be refused for stalwart-token"
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("generate") && (err.contains("refused") || err.contains("not")),
        "stderr should explain generate refuse: {err}"
    );
    assert!(
        err.contains("engine") || err.contains("accepts") || err.contains("registration"),
        "stderr should mention engine registration honesty: {err}"
    );
    assert!(!staging.join("stalwart-token").join("secret").exists());
}

#[test]
fn batch_synology_afp_generate_refused() {
    let staging = temp_dir("afp-gen");
    let out = Command::new(bin())
        .args([
            "synology-afp",
            "--host",
            "DS1513",
            "--batch",
            "--generate",
            "--staging",
            staging.to_str().unwrap(),
        ])
        .output()
        .expect("run binary");

    assert!(
        !out.status.success(),
        "generate must be refused for synology-afp"
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("generate") && (err.contains("refused") || err.contains("not")),
        "stderr should explain generate refuse: {err}"
    );
    assert!(
        err.contains("synology-afp") || err.contains("LAN") || err.contains("password"),
        "stderr should mention this kind / LAN password: {err}"
    );
    assert!(!staging.join("synology-afp").join("secret").exists());
}

#[test]
fn batch_synology_afp_legacy_diskstation_refused() {
    let staging = temp_dir("afp-legacy");
    let out = Command::new(bin())
        .args([
            "synology-afp",
            "--host",
            "diskstation",
            "--batch",
            "--secret-service",
            "--no-staging",
            "--staging",
            staging.to_str().unwrap(),
        ])
        .output()
        .expect("run binary");

    assert!(
        !out.status.success(),
        "legacy diskstation host must be refused"
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("DS1513") && err.contains("DS3018xs"),
        "stderr should name both canonical host ids: {err}"
    );
}

#[test]
fn batch_synology_afp_requires_secret_service() {
    let staging = temp_dir("afp-ss");
    let out = Command::new(bin())
        .args([
            "synology-afp",
            "--host",
            "DS3018xs",
            "--batch",
            "--staging",
            staging.to_str().unwrap(),
        ])
        .output()
        .expect("run binary");

    assert!(
        !out.status.success(),
        "synology-afp without --secret-service must fail"
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("secret-service") || err.contains("Secret Service"),
        "stderr should require --secret-service: {err}"
    );
    assert!(!staging.join("synology-afp").join("secret").exists());
}

#[test]
fn batch_synology_afp_stores_gnome_network_password() {
    let dir = temp_dir("afp-np");
    let secret_file = dir.join("pass.txt");
    let synth = "SYNTHETIC-AFP-LAN-not-real-aa11";
    fs::write(&secret_file, synth).unwrap();
    let keyring = dir.join("keyring.keyring");
    let (path, st_log) = path_with_trap_and_wipe(&dir);

    let testnet = "192.0.2.10";
    let out = Command::new(bin())
        .env("PATH", &path)
        .env("SURMOUNT_OO7_KEYRING", &keyring)
        .env("SURMOUNT_OO7_KEYRING_SECRET", KEYRING_UNLOCK)
        .env_remove("SURMOUNT_SECRET_TOOL")
        .args([
            "synology-afp",
            "--host",
            "DS1513",
            "--afp-host",
            testnet,
            "--batch",
            "--secret-service",
            "--no-staging",
            "--secret-file",
            secret_file.to_str().unwrap(),
        ])
        .output()
        .expect("run binary");

    assert!(
        out.status.success(),
        "stderr={} stdout={}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );

    let trap = fs::read_to_string(&st_log).unwrap_or_default();
    assert!(trap.is_empty(), "secret-tool must not be invoked: {trap}");

    let kind_attrs = vec![
        ("surmount.kind".into(), "synology-afp".into()),
        ("surmount.host".into(), "DS1513".into()),
    ];
    let kind_found = search_file_keyring(&keyring, KEYRING_UNLOCK, &kind_attrs).unwrap();
    assert_eq!(
        kind_found.len(),
        1,
        "must store surmount.kind synology-afp host DS1513"
    );
    assert_eq!(std::str::from_utf8(&kind_found[0].secret).unwrap(), synth);

    let np_host = vec![
        ("xdg:schema".into(), GNOME_NETWORK_PASSWORD_SCHEMA.into()),
        ("protocol".into(), "afp".into()),
        ("server".into(), "DS1513".into()),
        ("user".into(), "hunter".into()),
    ];
    let np = search_file_keyring(&keyring, KEYRING_UNLOCK, &np_host).unwrap();
    assert!(
        !np.is_empty(),
        "must store GNOME NetworkPassword protocol=afp user=hunter server=DS1513"
    );
    assert_eq!(std::str::from_utf8(&np[0].secret).unwrap(), synth);

    let np_mdns = vec![
        ("xdg:schema".into(), GNOME_NETWORK_PASSWORD_SCHEMA.into()),
        ("server".into(), "DS1513.local".into()),
    ];
    let mdns = search_file_keyring(&keyring, KEYRING_UNLOCK, &np_mdns).unwrap();
    assert!(!mdns.is_empty(), "also remember <host>.local");

    let np_ip = vec![
        ("xdg:schema".into(), GNOME_NETWORK_PASSWORD_SCHEMA.into()),
        ("server".into(), testnet.into()),
    ];
    let ip_found = search_file_keyring(&keyring, KEYRING_UNLOCK, &np_ip).unwrap();
    assert!(
        ip_found.is_empty(),
        "NetworkPassword server must not be IPv4 even when --afp-host is IPv4"
    );

    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !combined.contains(synth),
        "secret leaked to terminal output"
    );
}

#[test]
fn batch_synology_afp_host_only_stores_mdns_network_password() {
    let dir = temp_dir("afp-np-mdns");
    let secret_file = dir.join("pass.txt");
    let synth = "SYNTHETIC-AFP-LAN-not-real-bb22";
    fs::write(&secret_file, synth).unwrap();
    let keyring = dir.join("keyring.keyring");
    let (path, st_log) = path_with_trap_and_wipe(&dir);

    let out = Command::new(bin())
        .env("PATH", &path)
        .env("SURMOUNT_OO7_KEYRING", &keyring)
        .env("SURMOUNT_OO7_KEYRING_SECRET", KEYRING_UNLOCK)
        .env_remove("SURMOUNT_SECRET_TOOL")
        .args([
            "synology-afp",
            "--host",
            "DS3018xs",
            "--batch",
            "--secret-service",
            "--no-staging",
            "--secret-file",
            secret_file.to_str().unwrap(),
        ])
        .output()
        .expect("run binary");

    assert!(
        out.status.success(),
        "stderr={} stdout={}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    let trap = fs::read_to_string(&st_log).unwrap_or_default();
    assert!(trap.is_empty(), "secret-tool must not be invoked: {trap}");

    let kind_attrs = vec![
        ("surmount.kind".into(), "synology-afp".into()),
        ("surmount.host".into(), "DS3018xs".into()),
    ];
    let kind_found = search_file_keyring(&keyring, KEYRING_UNLOCK, &kind_attrs).unwrap();
    assert_eq!(
        kind_found.len(),
        1,
        "must store surmount synology-afp DS3018xs"
    );
    assert_eq!(std::str::from_utf8(&kind_found[0].secret).unwrap(), synth);

    let np_host = vec![
        ("xdg:schema".into(), GNOME_NETWORK_PASSWORD_SCHEMA.into()),
        ("server".into(), "DS3018xs".into()),
    ];
    let np = search_file_keyring(&keyring, KEYRING_UNLOCK, &np_host).unwrap();
    assert!(
        !np.is_empty(),
        "host-only intake should also remember host id"
    );

    let np_mdns = vec![
        ("xdg:schema".into(), GNOME_NETWORK_PASSWORD_SCHEMA.into()),
        ("server".into(), "DS3018xs.local".into()),
    ];
    let mdns = search_file_keyring(&keyring, KEYRING_UNLOCK, &np_mdns).unwrap();
    assert!(
        !mdns.is_empty(),
        "host-only intake should remember mDNS URI form"
    );
}

#[test]
fn batch_session_generate() {
    let staging = temp_dir("sess");
    let out = Command::new(bin())
        .args([
            "session-secret",
            "--host",
            "mail-lab",
            "--batch",
            "--generate",
            "--staging",
            staging.to_str().unwrap(),
        ])
        .output()
        .expect("run binary");

    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let secret = fs::read_to_string(staging.join("session-secret").join("secret")).unwrap();
    assert_eq!(secret.len(), 64);
    assert!(secret.chars().all(|c| c.is_ascii_hexdigit()));
}

/// After any Secret Service store, wipe clipboard / PRIMARY / wl-copy.
/// Spies on PATH; no live X. Never pipe the secret into the wipe tools.
#[test]
fn batch_store_wipes_paste_buffers() {
    let dir = temp_dir("wipe-clip");
    let secret_file = dir.join("pass.txt");
    let synth = "SYNTHETIC-WIPE-SESSION-not-real-cc33";
    fs::write(&secret_file, synth).unwrap();
    let keyring = dir.join("keyring.keyring");
    let (trap_dir, st_log) = trap_secret_tool(&dir);

    let bin_dir = dir.join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let xclip_log = dir.join("xclip.log");
    let xclip_stdin = dir.join("xclip.stdin");
    let pbcopy_log = dir.join("pbcopy.log");
    let pbcopy_stdin = dir.join("pbcopy.stdin");
    let wl_log = dir.join("wl-copy.log");

    let xclip = bin_dir.join("xclip");
    write_exec_via_child_sh(
        &xclip,
        format!(
            "#!/bin/sh\n\
             set -eu\n\
             printf 'argv=%s\\n' \"$*\" >>{log}\n\
             if [ ! -t 0 ]; then\n\
               cat >>{stdin} || true\n\
             fi\n\
             exit 0\n",
            log = xclip_log.display(),
            stdin = xclip_stdin.display(),
        ),
    );

    let pbcopy = bin_dir.join("pbcopy");
    write_exec_via_child_sh(
        &pbcopy,
        format!(
            "#!/bin/sh\n\
             set -eu\n\
             printf 'argv=%s\\n' \"$*\" >>{log}\n\
             if [ ! -t 0 ]; then\n\
               cat >>{stdin} || true\n\
             fi\n\
             exit 0\n",
            log = pbcopy_log.display(),
            stdin = pbcopy_stdin.display(),
        ),
    );

    let wl = bin_dir.join("wl-copy");
    write_exec_via_child_sh(
        &wl,
        format!(
            "#!/bin/sh\n\
             set -eu\n\
             printf 'argv=%s\\n' \"$*\" >>{log}\n\
             exit 0\n",
            log = wl_log.display(),
        ),
    );

    let path = format!(
        "{}:{}:{}",
        trap_dir.display(),
        bin_dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = Command::new(bin())
        .env("PATH", &path)
        .env("SURMOUNT_OO7_KEYRING", &keyring)
        .env("SURMOUNT_OO7_KEYRING_SECRET", KEYRING_UNLOCK)
        .env_remove("SURMOUNT_SECRET_TOOL")
        .args([
            "session-secret",
            "--host",
            "mail-lab",
            "--batch",
            "--secret-service",
            "--no-staging",
            "--secret-file",
            secret_file.to_str().unwrap(),
        ])
        .output()
        .expect("run binary");

    assert!(
        out.status.success(),
        "store must succeed; wipe is best-effort. stderr={} stdout={}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    let trap = fs::read_to_string(&st_log).unwrap_or_default();
    assert!(trap.is_empty(), "secret-tool must not be invoked: {trap}");

    let xclip_args = fs::read_to_string(&xclip_log).unwrap_or_default();
    assert!(
        xclip_args.contains("-selection clipboard") || xclip_args.contains("clipboard"),
        "after store, wipe clipboard via xclip: {xclip_args}"
    );
    assert!(
        xclip_args.contains("-selection primary") || xclip_args.contains("primary"),
        "after store, wipe PRIMARY via xclip: {xclip_args}"
    );
    let x_in = fs::read_to_string(&xclip_stdin).unwrap_or_default();
    assert!(
        !x_in.contains(synth),
        "wipe must never pipe the secret into xclip"
    );
    assert!(
        x_in.trim().is_empty(),
        "xclip wipe stdin must be empty, got {x_in:?}"
    );

    let pb_args = fs::read_to_string(&pbcopy_log).unwrap_or_default();
    assert!(
        !pb_args.is_empty(),
        "after store, wipe via pbcopy (empty stdin): {pb_args}"
    );
    let pb_in = fs::read_to_string(&pbcopy_stdin).unwrap_or_default();
    assert!(
        !pb_in.contains(synth),
        "wipe must never pipe the secret into pbcopy"
    );
    assert!(
        pb_in.trim().is_empty(),
        "pbcopy wipe stdin must be empty, got {pb_in:?}"
    );

    let wl_args = fs::read_to_string(&wl_log).unwrap_or_default();
    assert!(
        wl_args.contains("--clear"),
        "after store, wl-copy --clear: {wl_args}"
    );

    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !combined.contains(synth),
        "secret leaked to terminal output"
    );
}

/// Write an executable fixture from a child sh, not from this process.
/// Tests run in parallel threads: if this process held the write fd, a
/// sibling test's fork could inherit it and the exec of the fixture would
/// fail with ETXTBSY (Text file busy). The child sh exits before this
/// returns, so no fd to the fixture is left in any process that forks.
fn write_exec_via_child_sh(path: impl AsRef<std::path::Path>, body: impl AsRef<str>) {
    let path = path.as_ref();
    let status = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(r#"printf '%s' "$2" > "$1" && chmod 0700 "$1""#)
        .arg("sh")
        .arg(path)
        .arg(body.as_ref())
        .status()
        .unwrap();
    assert!(
        status.success(),
        "writing {} failed: {status}",
        path.display()
    );
}
