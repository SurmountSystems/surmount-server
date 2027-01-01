//! CLI: --now (one scram) or --watch (poll loop). Highest-priority on the unit.

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::thread;
use std::time::Duration;

use surmount_scram::{
    Cfg, DISK_CEILING_PCT, LogMode, Plan, kill_pids, log_plan, lookup_nixbuilder_uid,
    passwd_from_env, plan_scram, proc_root_from_env, read_snapshot, sample_disks,
};

fn usage() -> &'static str {
    "\
Usage:
  surmount-scram --now [--avail-floor-gib N] [--poll-interval-secs N] [--log-idle] [--watch-disk PATH]... [--disk-ceiling-pct N]
  surmount-scram --watch [--avail-floor-gib N] [--poll-interval-secs N] [--log-idle] [--watch-disk PATH]... [--disk-ceiling-pct N]
  surmount-scram --help

Last line of defense: if MemAvailable is below the floor (default 16 GiB) or
any --watch-disk mount is at or above --disk-ceiling-pct (default 90),
SIGKILL builder hogs (lean/lake/rustc, nixbuilder uid, nixbld). Never mail,
sshd, UI, et, grok-oss, tmux, or self.
--now is one pass and always writes one plan line.
--watch loops every --poll-interval-secs (default 1). Idle Plan is silent
unless --log-idle. Unchanged Plan is silent unless --log-idle.
--watch-disk PATH may be repeated to monitor multiple mountpoints.
--disk-ceiling-pct N sets the disk usage trip threshold (1..=100, default 90).
SURMOUNT_SCRAM_PROC overrides /proc.
"
}

struct Opts {
    now: bool,
    watch: bool,
    log_idle: bool,
    avail_floor_gib: u64,
    poll_interval_secs: u64,
    watch_disks: Vec<PathBuf>,
    disk_ceiling_pct: u8,
}

fn parse_args() -> Result<Opts, i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprint!("{}", usage());
        return Err(2);
    }
    let mut now = false;
    let mut watch = false;
    let mut log_idle = false;
    let mut avail_floor_gib: u64 = 16;
    let mut poll_interval_secs: u64 = 1;
    let mut watch_disks: Vec<PathBuf> = Vec::new();
    let mut disk_ceiling_pct: u8 = DISK_CEILING_PCT;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print!("{}", usage());
                return Err(0);
            }
            "--now" => now = true,
            "--watch" => watch = true,
            "--log-idle" => log_idle = true,
            "--avail-floor-gib" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    eprintln!("surmount-scram: --avail-floor-gib needs a value");
                    return Err(2);
                };
                match v.parse::<u64>() {
                    Ok(n) if n > 0 => avail_floor_gib = n,
                    _ => {
                        eprintln!("surmount-scram: --avail-floor-gib must be a positive integer");
                        return Err(2);
                    }
                }
            }
            "--poll-interval-secs" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    eprintln!("surmount-scram: --poll-interval-secs needs a value");
                    return Err(2);
                };
                match v.parse::<u64>() {
                    Ok(n) if n > 0 => poll_interval_secs = n,
                    _ => {
                        eprintln!(
                            "surmount-scram: --poll-interval-secs must be a positive integer"
                        );
                        return Err(2);
                    }
                }
            }
            "--watch-disk" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    eprintln!("surmount-scram: --watch-disk needs a value");
                    return Err(2);
                };
                if v.is_empty() {
                    eprintln!("surmount-scram: --watch-disk path must not be empty");
                    return Err(2);
                }
                watch_disks.push(PathBuf::from(v));
            }
            "--disk-ceiling-pct" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    eprintln!("surmount-scram: --disk-ceiling-pct needs a value");
                    return Err(2);
                };
                match v.parse::<u8>() {
                    Ok(n) if (1..=100).contains(&n) => disk_ceiling_pct = n,
                    _ => {
                        eprintln!(
                            "surmount-scram: --disk-ceiling-pct must be an integer in 1..=100"
                        );
                        return Err(2);
                    }
                }
            }
            other => {
                eprintln!("surmount-scram: unknown argument: {other}");
                eprint!("{}", usage());
                return Err(2);
            }
        }
        i += 1;
    }
    if now == watch {
        eprint!("{}", usage());
        return Err(2);
    }
    Ok(Opts {
        now,
        watch,
        log_idle,
        avail_floor_gib,
        poll_interval_secs,
        watch_disks,
        disk_ceiling_pct,
    })
}

fn cfg_from_opts(opts: &Opts) -> Cfg {
    Cfg {
        avail_floor_kib: opts.avail_floor_gib.saturating_mul(1024 * 1024),
        nixbuilder_uid: fs_read_uid(),
        poll_interval_secs: opts.poll_interval_secs,
        log_idle: opts.log_idle,
        watch_disks: opts.watch_disks.clone(),
        disk_ceiling_pct: opts.disk_ceiling_pct,
    }
}

fn fs_read_uid() -> Option<u32> {
    let p = passwd_from_env();
    let text = std::fs::read_to_string(p).ok()?;
    lookup_nixbuilder_uid(&text)
}

fn run_once(cfg: &Cfg, watch: bool, last: Option<&mut Option<Plan>>) -> io::Result<i32> {
    let mut snap = read_snapshot(&proc_root_from_env(), cfg)?;
    let (disks, disk_errs) = sample_disks(&cfg.watch_disks);
    let mut err = io::stderr();
    for (path, msg) in &disk_errs {
        let _ = writeln!(
            err,
            "surmount-scram: warn: cannot stat disk {}: {msg}",
            path.display()
        );
    }
    snap.disks = disks;
    let plan = plan_scram(&snap, cfg);
    let mode = if watch {
        LogMode::Watch {
            last: last.as_ref().and_then(|s| s.as_ref()),
        }
    } else {
        LogMode::Now
    };
    log_plan(&mut err, cfg, &plan, snap.mem_available_kib, mode)?;
    let _ = err.flush();
    if let Some(slot) = last {
        *slot = Some(plan.clone());
    }
    if plan.is_idle() {
        return Ok(0);
    }
    let errs = kill_pids(&plan.pids);
    for (pid, m) in &errs {
        let _ = writeln!(err, "surmount-scram: {m} pid={pid}");
    }
    if let Some(slice) = &plan.slice {
        let st = Command::new("systemctl")
            .args(["kill", "-s", "KILL", slice])
            .status();
        match st {
            Ok(s) if s.success() => {
                let _ = writeln!(err, "surmount-scram: killed slice {slice}");
            }
            Ok(s) => {
                let _ = writeln!(
                    err,
                    "surmount-scram: systemctl kill {slice} exit={}",
                    s.code().unwrap_or(-1)
                );
            }
            Err(e) => {
                let _ = writeln!(err, "surmount-scram: systemctl: {e}");
            }
        }
    }
    Ok(0)
}

fn main() -> ExitCode {
    let opts = match parse_args() {
        Ok(o) => o,
        Err(0) => return ExitCode::SUCCESS,
        Err(code) => return ExitCode::from(code as u8),
    };
    let cfg = cfg_from_opts(&opts);
    if opts.now {
        return match run_once(&cfg, false, None) {
            Ok(_) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("surmount-scram: {e}");
                ExitCode::from(1)
            }
        };
    }
    if opts.watch {
        let mut last: Option<Plan> = None;
        loop {
            if let Err(e) = run_once(&cfg, true, Some(&mut last)) {
                eprintln!("surmount-scram: {e}");
            }
            thread::sleep(Duration::from_secs(cfg.poll_interval_secs));
        }
    }
    ExitCode::from(2)
}
