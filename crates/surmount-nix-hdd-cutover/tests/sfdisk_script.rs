//! dest PATH `sfdisk` must accept `sfdisk_script()` on an 8 MiB sparse file.
//!
//! Never dest `/dev/sda`. Never dest loop device. Never dest `mkfs.ext4`.

use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

fn scratch() -> PathBuf {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!(
        "surmount-nix-hdd-cutover-sfdisk-{}-{}",
        std::process::id(),
        n
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn sfdisk_script_is_accepted_by_util_linux_sfdisk() {
    let dir = scratch();
    let image = dir.join("disk.img");
    let f = File::create(&image).unwrap();
    f.set_len(8 * 1024 * 1024).unwrap();
    drop(f);

    let mut child = Command::new("sfdisk")
        .args(["--no-reread"])
        .arg(&image)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("dest PATH sfdisk");
    {
        let mut stdin = child.stdin.take().expect("sfdisk stdin");
        stdin
            .write_all(surmount_nix_hdd_cutover::sfdisk_script().as_bytes())
            .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "sfdisk exit {}: stdout {} stderr {}",
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let dump = Command::new("sfdisk")
        .arg("-d")
        .arg(&image)
        .output()
        .expect("sfdisk -d");
    assert!(
        dump.status.success(),
        "sfdisk -d exit {}: stderr {}",
        dump.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&dump.stderr)
    );
    let text = String::from_utf8_lossy(&dump.stdout);
    assert!(
        text.contains("0FC63DAF-8483-4772-8E79-3D69D8477DE4"),
        "dump missing Linux filesystem GPT GUID: {text}"
    );
    assert!(
        text.contains("surmount-nix"),
        "dump missing name surmount-nix: {text}"
    );
}
