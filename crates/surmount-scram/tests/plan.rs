//! Hermetic scram plans. Fake proc tree. Never signals live PIDs.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_scram::{
    AVAIL_FLOOR_KIB, Cfg, LogMode, Plan, Proc, is_hog, is_protected, log_plan, log_plan_now,
    parse_meminfo, parse_status, plan_scram, read_snapshot, should_log_watch,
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
    }
}

fn transition_plan() -> Plan {
    Plan {
        pids: vec![12, 11],
        slice: Some("user-1002.slice".into()),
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
}
