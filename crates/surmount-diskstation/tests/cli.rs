//! Hermetic DiskStation CLI contracts. Fake gio/avahi. oo7 file keyring. No live NAS.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn mount() -> &'static str {
    env!("CARGO_BIN_EXE_surmount-diskstation-afp-mount")
}
fn discover() -> &'static str {
    env!("CARGO_BIN_EXE_surmount-diskstation-discover")
}
fn copy_uid() -> &'static str {
    env!("CARGO_BIN_EXE_surmount-copy-mailplus-uid")
}

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let p = std::env::temp_dir().join(format!(
        "surmount-diskstation-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

const SYNTH: &str = "SYNTHETIC-AFP-PASSWORD-not-real-9f3c";
const KEYRING_UNLOCK: &str = "surmount-test-keyring-unlock-9f3c";

fn seed_file_keyring(path: &std::path::Path, label: &str, attrs: &[(&str, &str)], secret: &str) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let kr = oo7::Keyring::sandboxed_with_path(path, oo7::Secret::text(KEYRING_UNLOCK))
            .await
            .expect("create file keyring");
        let owned: Vec<(&str, &str)> = attrs.to_vec();
        kr.create_item(label, &owned, oo7::Secret::text(secret), true)
            .await
            .expect("seed keyring item");
    });
}

#[test]
fn mount_help() {
    let out = Command::new(mount()).arg("--help").output().unwrap();
    assert!(out.status.success());
    let t = String::from_utf8_lossy(&out.stdout);
    assert!(t.contains("afp://hunter@DS1513.local/MailPlus"));
    assert!(t.contains("DS3018xs"));
    assert!(t.contains("synology-afp"));
    assert!(
        !t.contains("secret-tool"),
        "help must not document secret-tool as the runtime path: {t}"
    );
    assert!(t.contains("Secret Service"), "{t}");
    assert!(t.contains("surmount.kind"), "{t}");
    assert!(!has_ipv4(&t));
}

#[test]
fn mount_reuses_existing() {
    let dir = temp_dir("reuse");
    let gvfs = dir.join("gvfs");
    let already = gvfs.join("afp-volume:host=DS1513.local,user=hunter,volume=MailPlus");
    fs::create_dir_all(already.join("@local/1029/1029/Maildir")).unwrap();
    let bindir = dir.join("bin");
    fs::create_dir_all(&bindir).unwrap();
    let st_log = dir.join("secret-tool.log");
    write_exec_via_child_sh(
        bindir.join("secret-tool"),
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >>{}\necho unexpected >&2; exit 1\n",
            st_log.display()
        ),
    );
    write_exec_via_child_sh(bindir.join("gio"), "#!/bin/sh\nexit 0\n");
    let path = format!("{}:{}", bindir.display(), std::env::var("PATH").unwrap());
    let out = Command::new(mount())
        .args(["mount", "--host", "DS1513"])
        .env("PATH", path)
        .env_remove("SURMOUNT_SECRET_TOOL")
        .env("SURMOUNT_AFP_GIO", bindir.join("gio"))
        .env("SURMOUNT_AFP_GVFS_ROOT", &gvfs)
        .env("SURMOUNT_AFP_HINT_FILE", dir.join("no-hint"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let err = String::from_utf8_lossy(&out.stderr).to_ascii_lowercase();
    assert!(err.contains("reuse") || err.contains("already") || err.contains("mounted"));
    assert!(!st_log.exists() || fs::read_to_string(&st_log).unwrap_or_default().is_empty());
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!all.contains(SYNTH));
}

#[test]
fn mount_fresh_stdin_not_argv() {
    let dir = temp_dir("fresh");
    let gvfs = dir.join("gvfs");
    fs::create_dir_all(&gvfs).unwrap();
    let bindir = dir.join("bin");
    fs::create_dir_all(&bindir).unwrap();
    let st_log = dir.join("st.log");
    let gio_argv = dir.join("gio.argv");
    let gio_log = dir.join("gio.log");
    let keyring = dir.join("keyring.keyring");
    seed_file_keyring(
        &keyring,
        "surmount synology-afp DS1513",
        &[
            ("surmount.kind", "synology-afp"),
            ("surmount.host", "DS1513"),
        ],
        SYNTH,
    );
    write_exec_via_child_sh(
        bindir.join("secret-tool"),
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >>{}\necho 'secret-tool must not be the runtime path' >&2; exit 3\n",
            st_log.display()
        ),
    );
    write_exec_via_child_sh(
        bindir.join("gio"),
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >>{argv}\nstdin=\"$(cat || true)\"\nprintf 'argv=%s stdin=%s\\n' \"$*\" \"$stdin\" >>{log}\nif [ \"$1\" = mount ] && [ \"$2\" != -l ] && [ \"$2\" != -u ]; then\n  host=DS1513.local\n  mkdir -p \"{gvfs}/afp-volume:host=$host,user=hunter,volume=MailPlus/@local\"\n  exit 0\nfi\nexit 0\n",
            argv = gio_argv.display(),
            log = gio_log.display(),
            gvfs = gvfs.display()
        ),
    );
    for dummy in ["xclip", "pbcopy", "wl-copy"] {
        write_exec_via_child_sh(
            bindir.join(dummy),
            "#!/bin/sh\ncat >/dev/null || true\nexit 0\n",
        );
    }
    let path = format!("{}:{}", bindir.display(), std::env::var("PATH").unwrap());
    let out = Command::new(mount())
        .args(["mount", "--host", "DS1513"])
        .env("PATH", path)
        .env_remove("SURMOUNT_SECRET_TOOL")
        .env("SURMOUNT_OO7_KEYRING", &keyring)
        .env("SURMOUNT_OO7_KEYRING_SECRET", KEYRING_UNLOCK)
        .env("SURMOUNT_AFP_GIO", bindir.join("gio"))
        .env("SURMOUNT_AFP_GVFS_ROOT", &gvfs)
        .env("SURMOUNT_AFP_HINT_FILE", dir.join("no-hint"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let st = fs::read_to_string(&st_log).unwrap_or_default();
    assert!(st.is_empty(), "secret-tool must not be invoked: {st}");
    let argv = fs::read_to_string(&gio_argv).unwrap_or_default();
    assert!(argv.contains("afp://hunter@DS1513.local/MailPlus"));
    assert!(!argv.contains(SYNTH));
    let glog = fs::read_to_string(&gio_log).unwrap_or_default();
    assert!(glog.contains(&format!("stdin={SYNTH}")));
}

#[test]
fn discover_help_and_fake_avahi() {
    let out = Command::new(discover()).arg("--help").output().unwrap();
    assert!(out.status.success());
    let t = String::from_utf8_lossy(&out.stdout);
    assert!(t.contains("DS1513") && t.contains("DS3018xs"));
    assert!(
        t.to_ascii_lowercase().contains("avahi") || t.contains("mDNS") || t.contains("Bonjour")
    );
    assert!(!has_ipv4(&t));

    let dir = temp_dir("avahi");
    let bindir = dir.join("bin");
    fs::create_dir_all(&bindir).unwrap();
    let avahi_out = dir.join("avahi-browse.out");
    fs::write(
        &avahi_out,
        r#"+;eth0;IPv4;DiskStation;_afpovertcp._tcp;local
=;eth0;IPv4;DiskStation;_afpovertcp._tcp;local;DiskStation.local;192.0.2.10;548;"model=DS1513+"
+;eth0;IPv4;DiskStation;_afpovertcp._tcp;local
=;eth0;IPv4;DiskStation;_afpovertcp._tcp;local;DiskStation-1.local;192.0.2.20;548;"model=DS3018xs"
"#,
    )
    .unwrap();
    write_exec_via_child_sh(
        bindir.join("avahi-browse"),
        format!("#!/bin/sh\ncat {}\n", avahi_out.display()),
    );
    write_exec_via_child_sh(
        bindir.join("getent"),
        "#!/bin/sh\ncase \"$2\" in DS1513.local) echo '192.0.2.10 DS1513.local';; DS3018xs.local) echo '192.0.2.20 DS3018xs.local';; *) exit 2;; esac\n",
    );
    let path = format!("{}:{}", bindir.display(), std::env::var("PATH").unwrap());
    let out = Command::new(discover())
        .env("PATH", &path)
        .env("SURMOUNT_AVAHI_BROWSE", bindir.join("avahi-browse"))
        .env("SURMOUNT_GETENT", bindir.join("getent"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let t = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(t.contains("host_id=DS1513"));
    assert!(t.contains("host_id=DS3018xs"));
    assert!(!t.contains("192.0.2."));
    assert!(t.to_ascii_lowercase().contains("mailplus"));
}

#[test]
fn copy_uid_dry_run() {
    let dir = temp_dir("copy");
    let gvfs = dir.join("gvfs");
    let mp = gvfs.join("afp-volume:host=diskstation.local,user=hunter,volume=MailPlus");
    fs::create_dir_all(mp.join("@local/1042/1042/Maildir/cur")).unwrap();
    fs::create_dir_all(mp.join("@local/1042/1042/Maildir/new")).unwrap();
    fs::create_dir_all(mp.join("@local/1042/1042/Maildir/.Sent/cur")).unwrap();
    fs::create_dir_all(mp.join("@local/1042/1042/Maildir/.All Mail/cur")).unwrap();
    fs::write(
        mp.join("@local/1042/1042/Maildir/cur/.gio-list"),
        "1710000000.M123P1.diskstation/2,S\n",
    )
    .unwrap();
    fs::write(
        mp.join("@local/1042/1042/Maildir/.Sent/cur/.gio-list"),
        "1710000001.M124P2.diskstation/2,\n",
    )
    .unwrap();
    fs::write(
        mp.join("@local/1042/1042/Maildir/.All Mail/cur/.gio-list"),
        "SHOULD-EXCLUDE\n",
    )
    .unwrap();
    let bindir = dir.join("bin");
    fs::create_dir_all(&bindir).unwrap();
    write_exec_via_child_sh(
        bindir.join("gio"),
        r#"#!/bin/sh
if [ "$1" = list ]; then
  t="$2"
  if [ -f "$t/.gio-list" ]; then cat "$t/.gio-list"; fi
  exit 0
fi
exit 2
"#,
    );
    let envf = dir.join("agent-target.env");
    fs::write(&envf, "export SURMOUNT_DEPLOY_TARGET=root@example.test\n").unwrap();
    let path = format!("{}:{}", bindir.display(), std::env::var("PATH").unwrap());
    let help = Command::new(copy_uid()).arg("--help").output().unwrap();
    let ht = String::from_utf8_lossy(&help.stdout);
    assert!(
        ht.contains("MailPlus/@local")
            && ht.contains("import/maildir")
            && ht.to_ascii_lowercase().contains("gio list")
    );
    assert!(!has_ipv4(&ht));

    let missing = Command::new(copy_uid())
        .arg("--dry-run")
        .env("SURMOUNT_AFP_GIO", bindir.join("gio"))
        .env("SURMOUNT_AFP_GVFS_ROOT", &gvfs)
        .env("SURMOUNT_AGENT_TARGET_ENV", &envf)
        .env("PATH", &path)
        .output()
        .unwrap();
    assert!(!missing.status.success());

    let bad = Command::new(copy_uid())
        .args(["--dry-run", "jeff"])
        .env("SURMOUNT_AFP_GIO", bindir.join("gio"))
        .env("SURMOUNT_AFP_GVFS_ROOT", &gvfs)
        .env("PATH", &path)
        .output()
        .unwrap();
    assert!(!bad.status.success());
    let err = String::from_utf8_lossy(&bad.stderr).to_ascii_lowercase();
    assert!(err.contains("uid") || err.contains("numeric"));

    let out = Command::new(copy_uid())
        .args(["--dry-run", "1042"])
        .env("PATH", &path)
        .env("SURMOUNT_AFP_GIO", bindir.join("gio"))
        .env("SURMOUNT_AFP_GVFS_ROOT", &gvfs)
        .env("SURMOUNT_AGENT_TARGET_ENV", &envf)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let t = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(t.contains("/var/lib/surmount/import/maildir/1042/1042/Maildir"));
    assert!(t.contains("cur/1710000000.M123P1.diskstation:2,S"));
    if t.contains("All Mail") {
        assert!(t.to_ascii_lowercase().contains("exclude"));
    }
    assert!(!has_ipv4(&t));
}

fn has_ipv4(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let mut dots = 0;
            let mut j = i;
            let mut oct = 0;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b'.') {
                if bytes[j] == b'.' {
                    dots += 1;
                    oct = 0;
                } else {
                    oct += 1;
                    if oct > 3 {
                        break;
                    }
                }
                j += 1;
            }
            if dots == 3 && oct > 0 {
                return true;
            }
        }
        i += 1;
    }
    false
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
        .arg(r#"printf '%s' "$2" > "$1" && chmod 0755 "$1""#)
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
