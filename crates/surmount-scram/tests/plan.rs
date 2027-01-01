//! Hermetic scram plans. Fake proc tree. Never signals live PIDs.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_scram::{
    AVAIL_FLOOR_KIB, Cfg, DISK_CEILING_PCT, DiskUsage, LogMode, Plan, Proc, calc_used_pct, is_hog,
    is_protected, log_plan, log_plan_now, parse_meminfo, parse_status, plan_scram, read_disk_usage,
    read_snapshot, sample_disks, should_log_watch,
};

fn proc(pid: i32, uid: u32, rss_kib: u64, comm: &str) -> Proc {
    Proc {
        pid,
        uid,
        rss_kib,
        comm: comm.to_string(),
    }
}

fn cfg_uid(uid: u32) -> Cfg {
    Cfg {
        nixbuilder_uid: Some(uid),
        ..Cfg::default()
    }
}

fn bin() -> Command {
    Command::new(scram_exe())
}

/// Cargo may not inject `CARGO_BIN_EXE_*` at rustc compile time. Prefer the
/// runtime var cargo sets when spawning this integration test, then the
/// sibling of `target/<profile>/deps/plan-*`.
fn scram_exe() -> PathBuf {
    if let Some(p) = std::env::var_os("CARGO_BIN_EXE_surmount_scram") {
        return PathBuf::from(p);
    }
    if let Some(p) = std::env::var_os("CARGO_BIN_EXE_surmount-scram") {
        return PathBuf::from(p);
    }
    if let Ok(mut exe) = std::env::current_exe() {
        let in_deps = exe
            .parent()
            .and_then(|p| p.file_name())
            .is_some_and(|n| n == "deps");
        if in_deps {
            exe.pop();
            exe.pop();
            exe.push("surmount-scram");
            if exe.is_file() {
                return exe;
            }
        }
    }
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("../../target/debug/surmount-scram");
    p
}

#[test]
fn meminfo_reads_available() {
    let t = "MemTotal:       99999999 kB\nMemAvailable:    20000000 kB\n";
    assert_eq!(parse_meminfo(t), Some(20_000_000));
}

#[test]
fn status_reads_name_uid_rss() {
    let t = "Name:\tlean\nUid:\t1002\t1002\t1002\t1002\nVmRSS:\t    4096 kB\n";
    let p = parse_status(t, 9).unwrap();
    assert_eq!(p.comm, "lean");
    assert_eq!(p.uid, 1002);
    assert_eq!(p.rss_kib, 4096);
}

#[test]
fn protected_names_are_not_hogs() {
    let cfg = cfg_uid(1002);
    let mail = proc(1, 0, 99_000_000, "stalwart-mail");
    let ssh = proc(2, 0, 99_000_000, "sshd");
    let ui = proc(3, 0, 99_000_000, "surmount-management-ui");
    let et = proc(4, 0, 99_000_000, "etserver");
    let selfp = proc(5, 0, 99_000_000, "surmount-scram");
    let grok = proc(6, 1002, 99_000_000, "grok-oss");
    let tmux = proc(7, 1002, 99_000_000, "tmux");
    let tmux_server = proc(8, 1002, 99_000_000, "tmux: server");
    for p in [&mail, &ssh, &ui, &et, &selfp, &grok, &tmux, &tmux_server] {
        assert!(is_protected(p), "{}", p.comm);
        assert!(!is_hog(p, &cfg), "{}", p.comm);
    }
}

#[test]
fn grok_oss_and_tmux_never_in_kill_list() {
    let cfg = cfg_uid(1002);
    let snap = surmount_scram::Snapshot {
        mem_available_kib: AVAIL_FLOOR_KIB - 1,
        procs: vec![
            proc(21, 1002, 80_000_000, "grok-oss"),
            proc(22, 1002, 70_000_000, "tmux"),
            proc(23, 1002, 60_000_000, "tmux: server"),
            proc(24, 1002, 10_000, "rustc"),
        ],
        disks: vec![],
    };
    let plan = plan_scram(&snap, &cfg);
    assert_eq!(plan.pids, vec![24]);
    assert!(!plan.pids.contains(&21));
    assert!(!plan.pids.contains(&22));
    assert!(!plan.pids.contains(&23));
}

#[test]
fn idle_when_enough_ram() {
    let cfg = cfg_uid(1002);
    let snap = surmount_scram::Snapshot {
        mem_available_kib: AVAIL_FLOOR_KIB + 1,
        procs: vec![proc(9, 1002, 80_000_000, "lean")],
        disks: vec![],
    };
    assert_eq!(plan_scram(&snap, &cfg), Plan::default());
}

#[test]
fn pressure_kills_largest_hog_not_mail() {
    let cfg = cfg_uid(1002);
    let snap = surmount_scram::Snapshot {
        mem_available_kib: AVAIL_FLOOR_KIB - 1,
        procs: vec![
            proc(10, 0, 50_000_000, "stalwart-mail"),
            proc(11, 1002, 10_000, "lean"),
            proc(12, 1002, 90_000_000, "lean"),
            proc(13, 30001, 5_000, "rustc"),
        ],
        disks: vec![],
    };
    let plan = plan_scram(&snap, &cfg);
    assert_eq!(plan.pids, vec![12, 11, 13]);
    assert_eq!(plan.slice.as_deref(), Some("user-1002.slice"));
    assert!(!plan.pids.contains(&10));
}

#[test]
fn empty_hog_list_still_requests_slice() {
    let cfg = cfg_uid(1002);
    let snap = surmount_scram::Snapshot {
        mem_available_kib: 100,
        procs: vec![proc(1, 0, 1, "sshd")],
        disks: vec![],
    };
    let plan = plan_scram(&snap, &cfg);
    assert!(plan.pids.is_empty());
    assert_eq!(plan.slice.as_deref(), Some("user-1002.slice"));
}

fn scratch() -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!(
        "surmount-scram-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn fake_proc_tree_reads() {
    let root = scratch();
    fs::write(root.join("meminfo"), "MemAvailable:        1000 kB\n").unwrap();
    let d = root.join("4242");
    fs::create_dir_all(&d).unwrap();
    fs::write(
        d.join("status"),
        "Name:\tlake\nUid:\t1002\t1002\nVmRSS:\t  2048 kB\n",
    )
    .unwrap();
    let cfg = Cfg::default();
    let snap = read_snapshot(&root, &cfg).unwrap();
    assert_eq!(snap.mem_available_kib, 1000);
    assert_eq!(snap.procs.len(), 1);
    assert_eq!(snap.procs[0].comm, "lake");
    assert_eq!(snap.procs[0].pid, 4242);
}

#[test]
fn avail_floor_kib_default_is_16_gib() {
    assert_eq!(AVAIL_FLOOR_KIB, 16 * 1024 * 1024);
    let cfg = Cfg::default();
    assert_eq!(cfg.avail_floor_kib, AVAIL_FLOOR_KIB);
}

#[test]
fn cfg_has_avail_floor_poll_interval_and_log_idle() {
    let cfg = Cfg::default();
    assert_eq!(cfg.avail_floor_kib, 16 * 1024 * 1024);
    assert_eq!(cfg.poll_interval_secs, 1);
    assert!(!cfg.log_idle);
    let idle_on = Cfg {
        log_idle: true,
        ..Cfg::default()
    };
    assert!(idle_on.log_idle);
}

fn kill_plan() -> Plan {
    Plan {
        pids: vec![24],
        slice: Some("user-1002.slice".into()),
        tripped_disks: vec![],
    }
}

fn transition_plan() -> Plan {
    Plan {
        pids: vec![12, 11],
        slice: Some("user-1002.slice".into()),
        tripped_disks: vec![],
    }
}

#[test]
fn log_plan_idle_writes_nothing_when_log_idle_false() {
    let cfg = Cfg::default();
    let plan = Plan::default();
    assert!(plan.is_idle());
    let mut buf = Vec::new();
    let wrote = log_plan(
        &mut buf,
        &cfg,
        &plan,
        20_000_000,
        LogMode::Watch { last: None },
    )
    .unwrap();
    assert!(!wrote);
    assert!(
        buf.is_empty(),
        "idle Plan must not write when log_idle=false, got {}",
        String::from_utf8_lossy(&buf)
    );
    assert!(!should_log_watch(&cfg, None, &plan));
}

#[test]
fn log_plan_transition_and_kill_still_write() {
    let cfg = Cfg::default();
    let transition = transition_plan();
    let kill = kill_plan();
    assert!(!transition.is_idle());
    assert!(!kill.is_idle());
    let mut tbuf = Vec::new();
    let tw = log_plan(
        &mut tbuf,
        &cfg,
        &transition,
        100,
        LogMode::Watch { last: None },
    )
    .unwrap();
    assert!(tw);
    assert!(
        !tbuf.is_empty(),
        "transition Plan must write when log_idle=false"
    );
    let mut kbuf = Vec::new();
    let kw = log_plan(&mut kbuf, &cfg, &kill, 100, LogMode::Watch { last: None }).unwrap();
    assert!(kw);
    assert!(!kbuf.is_empty(), "kill Plan must write when log_idle=false");
}

#[test]
fn watch_writes_only_on_change_unless_log_idle() {
    let quiet = Cfg::default();
    let noisy = Cfg {
        log_idle: true,
        ..Cfg::default()
    };
    let kill = kill_plan();
    let again = kill_plan();
    let trans = transition_plan();
    assert!(should_log_watch(&quiet, None, &kill));
    assert!(!should_log_watch(&quiet, Some(&kill), &again));
    assert!(should_log_watch(&quiet, Some(&kill), &trans));
    assert!(should_log_watch(&noisy, Some(&kill), &again));
    let idle = Plan::default();
    assert!(should_log_watch(&noisy, Some(&idle), &idle));
    assert!(!should_log_watch(&quiet, Some(&idle), &idle));
}

#[test]
fn now_still_writes_one_line() {
    let cfg = Cfg::default();
    let idle = Plan::default();
    let mut buf = Vec::new();
    log_plan_now(&mut buf, &cfg, &idle, 20_000_000).unwrap();
    let text = String::from_utf8_lossy(&buf);
    assert_eq!(
        text.lines().filter(|l| !l.is_empty()).count(),
        1,
        "--now must write one line even for idle Plan, got {text:?}"
    );
    let mut kbuf = Vec::new();
    log_plan_now(&mut kbuf, &cfg, &kill_plan(), 100).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&kbuf)
            .lines()
            .filter(|l| !l.is_empty())
            .count(),
        1
    );
}

#[test]
fn cli_exposes_avail_floor_poll_interval_and_log_idle() {
    let out = bin().arg("--help").output().expect("surmount-scram --help");
    let s = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    let help = format!("{s}{err}");
    assert!(
        help.contains("--avail-floor-gib"),
        "CLI must expose --avail-floor-gib, got {help}"
    );
    assert!(
        help.contains("--poll-interval-secs"),
        "CLI must expose --poll-interval-secs, got {help}"
    );
    assert!(
        help.contains("--log-idle"),
        "CLI must expose --log-idle, got {help}"
    );
    assert!(
        help.contains("--watch-disk"),
        "CLI must expose --watch-disk, got {help}"
    );
    assert!(
        help.contains("--disk-ceiling-pct"),
        "CLI must expose --disk-ceiling-pct, got {help}"
    );
}

fn disk(path: &str, total_gib: u64, avail_gib: u64) -> DiskUsage {
    let gib = 1024u64 * 1024 * 1024;
    let total_bytes = total_gib * gib;
    let avail_bytes = avail_gib * gib;
    DiskUsage {
        path: PathBuf::from(path),
        used_pct: calc_used_pct(total_bytes, avail_bytes),
        avail_gib,
        total_bytes,
        avail_bytes,
    }
}

#[test]
fn calc_used_pct_handles_zero_boundaries_and_large_volumes() {
    assert_eq!(calc_used_pct(0, 0), 0);
    assert_eq!(calc_used_pct(0, 100), 0);
    assert_eq!(calc_used_pct(100, 100), 0);
    assert_eq!(calc_used_pct(100, 200), 0);
    assert_eq!(calc_used_pct(1000, 101), 89);
    assert_eq!(calc_used_pct(1000, 100), 90);
    assert_eq!(calc_used_pct(1000, 50), 95);
    assert_eq!(calc_used_pct(1000, 0), 100);
    assert_eq!(calc_used_pct(u64::MAX, 0), 100);
    assert_eq!(calc_used_pct(u64::MAX, u64::MAX), 0);
}

#[test]
fn cfg_default_disk_guard_fields() {
    let cfg = Cfg::default();
    assert!(cfg.watch_disks.is_empty());
    assert_eq!(cfg.disk_ceiling_pct, 90);
    assert_eq!(DISK_CEILING_PCT, 90);
}

#[test]
fn disk_trips_at_exact_ceiling_and_above_with_plentiful_ram() {
    let cfg = cfg_uid(1002);
    let exact = disk("/mnt/hdd", 100, 10); // 90% used
    assert_eq!(exact.used_pct, 90);
    let snap_exact = surmount_scram::Snapshot {
        mem_available_kib: AVAIL_FLOOR_KIB * 4,
        procs: vec![
            proc(10, 0, 50_000_000, "stalwart-mail"),
            proc(11, 1002, 10_000, "rustc"),
            proc(12, 1002, 90_000_000, "lean"),
        ],
        disks: vec![exact.clone()],
    };
    let plan_exact = plan_scram(&snap_exact, &cfg);
    assert!(!plan_exact.is_idle());
    assert_eq!(plan_exact.pids, vec![12, 11]);
    assert_eq!(plan_exact.slice.as_deref(), Some("user-1002.slice"));
    assert_eq!(plan_exact.tripped_disks, vec![exact]);

    let above = disk("/nix", 100, 4); // 96% used
    assert_eq!(above.used_pct, 96);
    let snap_above = surmount_scram::Snapshot {
        mem_available_kib: AVAIL_FLOOR_KIB * 4,
        procs: vec![proc(20, 30001, 5_000, "rustc")],
        disks: vec![above.clone()],
    };
    let plan_above = plan_scram(&snap_above, &cfg);
    assert!(!plan_above.is_idle());
    assert_eq!(plan_above.pids, vec![20]);
    assert_eq!(plan_above.tripped_disks, vec![above]);
}

#[test]
fn disk_stays_idle_below_ceiling_with_plentiful_ram() {
    let cfg = cfg_uid(1002);
    let healthy = disk("/mnt/hdd", 100, 11); // 89% used
    assert_eq!(healthy.used_pct, 89);
    let snap = surmount_scram::Snapshot {
        mem_available_kib: AVAIL_FLOOR_KIB * 4,
        procs: vec![proc(12, 1002, 90_000_000, "lean")],
        disks: vec![healthy],
    };
    let plan = plan_scram(&snap, &cfg);
    assert_eq!(plan, Plan::default());
    assert!(plan.is_idle());
    let mut buf = Vec::new();
    let wrote = log_plan(
        &mut buf,
        &cfg,
        &plan,
        snap.mem_available_kib,
        LogMode::Watch { last: None },
    )
    .unwrap();
    assert!(!wrote);
    assert!(buf.is_empty());
}

#[test]
fn multi_mount_trips_and_logs_offending_mount_usage_and_pids() {
    let cfg = cfg_uid(1002);
    let healthy = disk("/", 100, 60); // 40% used
    let full = disk("/mnt/hdd", 1000, 40); // 96% used, 40 GiB avail
    assert_eq!(healthy.used_pct, 40);
    assert_eq!(full.used_pct, 96);
    assert_eq!(full.avail_gib, 40);

    let snap = surmount_scram::Snapshot {
        mem_available_kib: AVAIL_FLOOR_KIB * 4,
        procs: vec![
            proc(31, 1002, 20_000, "rustc"),
            proc(32, 1002, 80_000, "lake"),
        ],
        disks: vec![healthy, full.clone()],
    };
    let plan = plan_scram(&snap, &cfg);
    assert_eq!(plan.pids, vec![32, 31]);
    assert_eq!(plan.slice.as_deref(), Some("user-1002.slice"));
    assert_eq!(plan.tripped_disks, vec![full]);

    let mut buf = Vec::new();
    let wrote = log_plan(
        &mut buf,
        &cfg,
        &plan,
        snap.mem_available_kib,
        LogMode::Watch { last: None },
    )
    .unwrap();
    assert!(wrote);
    let line = String::from_utf8(buf).unwrap();
    assert_eq!(
        line.lines().count(),
        1,
        "expected one log line, got {line:?}"
    );
    assert!(line.contains("/mnt/hdd"), "must name tripped mount: {line}");
    assert!(line.contains("96%"), "must include used_pct: {line}");
    assert!(line.contains("40"), "must include avail_gib: {line}");
    assert!(
        line.contains("[32, 31]"),
        "must include killed pids: {line}"
    );
    assert!(
        line.contains("user-1002.slice"),
        "must include slice: {line}"
    );
    assert!(
        !line.contains("tripped_disks=[/ "),
        "healthy mount must not appear in tripped_disks: {line}"
    );
}

#[test]
fn missing_or_unmounted_path_handled_cleanly_without_crashing() {
    let dir = scratch();
    let missing = dir.join("does-not-exist-mountpoint");

    let err = read_disk_usage(&missing);
    assert!(err.is_err(), "missing mountpoint must return Err");

    let ok = read_disk_usage(&dir).expect("existing directory must succeed via statvfs");
    assert_eq!(ok.path, dir);
    assert!(ok.total_bytes > 0);
    assert!(ok.used_pct <= 100);

    let (disks, errs) = sample_disks(&[missing.clone(), dir.clone()]);
    assert_eq!(disks.len(), 1);
    assert_eq!(disks[0].path, dir);
    assert_eq!(errs.len(), 1);
    assert_eq!(errs[0].0, missing);

    // End-to-end CLI check: --now with a missing mount and a valid mount
    // against a fake proc tree with plenty of RAM and empty passwd warns on
    // stderr and exits 0 without crashing.
    let proc_dir = scratch();
    fs::write(proc_dir.join("meminfo"), "MemAvailable:    99999999 kB\n").unwrap();
    let passwd_file = scratch().join("passwd");
    fs::write(&passwd_file, "").unwrap();

    let out = bin()
        .env("SURMOUNT_SCRAM_PROC", &proc_dir)
        .env("SURMOUNT_SCRAM_PASSWD", &passwd_file)
        .args([
            "--now",
            "--disk-ceiling-pct",
            "100",
            "--watch-disk",
            missing.to_str().unwrap(),
            "--watch-disk",
            dir.to_str().unwrap(),
        ])
        .output()
        .expect("run surmount-scram --now");
    assert!(
        out.status.success(),
        "missing mount must not crash CLI; status={:?} stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(missing.to_str().unwrap()),
        "stderr must warn about missing path, got: {stderr}"
    );
    assert!(
        stderr.contains("MemAvailable=99999999"),
        "stderr must still emit plan line after warning, got: {stderr}"
    );
}

#[test]
fn cli_rejects_invalid_disk_ceiling_pct() {
    for bad in ["0", "101", "256", "-1", "abc"] {
        let out = bin()
            .args(["--now", "--disk-ceiling-pct", bad])
            .output()
            .expect("run surmount-scram with bad --disk-ceiling-pct");
        assert_eq!(
            out.status.code(),
            Some(2),
            "--disk-ceiling-pct {bad} must fail with exit 2"
        );
    }
}
