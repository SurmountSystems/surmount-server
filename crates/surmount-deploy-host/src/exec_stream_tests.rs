//! Live stderr streaming for long Nix builds. Not a product module.
use super::*;
use std::io::Write;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const MARKER: &str = "SER50_STREAM_MARKER";
const STORE_PATH: &str = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-ok";

struct ChanSink {
    tx: mpsc::Sender<Vec<u8>>,
}

impl Write for ChanSink {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.tx
            .send(buf.to_vec())
            .map_err(|_| std::io::Error::other("sink closed"))?;
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct StreamRecorder {
    run_cmds: Vec<Cmd>,
    stream_cmds: Vec<Cmd>,
}

impl StreamRecorder {
    fn new() -> Self {
        Self {
            run_cmds: Vec::new(),
            stream_cmds: Vec::new(),
        }
    }
}

impl Exec for StreamRecorder {
    fn run(&mut self, cmd: &Cmd) -> Result<CmdOutput, ToolError> {
        self.run_cmds.push(cmd.clone());
        Ok(CmdOutput::ok(""))
    }

    fn run_stream_stderr(&mut self, cmd: &Cmd) -> Result<CmdOutput, ToolError> {
        self.stream_cmds.push(cmd.clone());
        Ok(CmdOutput::ok(&format!("{STORE_PATH}\n")))
    }
}

#[test]
fn real_exec_run_stream_stderr_streams_stderr_and_captures_stdout() {
    let tmp = fresh_temp("ser50-stream").expect("temp");
    let ready = tmp.join("ready");
    let script = format!(
        "printf '%s\\n' '{MARKER}' >&2\nprintf 'ready\\n' > {ready}\nsleep 2\nprintf '%s\\n' '{STORE_PATH}'\n",
        ready = sh_quote(&ready.to_string_lossy()),
    );
    let cmd = Cmd::new("/bin/sh", &["-c", &script]);
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let handle = thread::spawn(move || run_stream_stderr_to(&cmd, ChanSink { tx }));
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut saw = false;
    while Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(chunk) if String::from_utf8_lossy(&chunk).contains(MARKER) => {
                saw = true;
                break;
            }
            Ok(_) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(e) => panic!("sink closed before marker: {e}"),
        }
    }
    assert!(
        saw,
        "stderr marker must reach the sink before wait() returns"
    );
    assert!(
        !handle.is_finished(),
        "child is still in sleep 2; wait() must not have returned yet"
    );
    let out = handle.join().expect("join").expect("run_stream_stderr_to");
    assert_eq!(out.code, 0, "{out:?}");
    assert!(
        out.stdout.contains(STORE_PATH),
        "stdout must keep the store path: {:?}",
        out.stdout
    );
    assert!(
        out.stderr.contains(MARKER),
        "kept stderr must contain the marker: {:?}",
        out.stderr
    );

    let fail = Cmd::new(
        "/bin/sh",
        &[
            "-c",
            "printf 'SER50_ERR\\n' >&2; printf 'SER50_OUT\\n'; exit 7",
        ],
    );
    let out = RealExec
        .run_stream_stderr(&fail)
        .expect("RealExec.run_stream_stderr");
    assert_eq!(out.code, 7, "{out:?}");
    assert!(
        out.stdout.contains("SER50_OUT"),
        "stdout captured: {:?}",
        out.stdout
    );
    assert!(
        out.stderr.contains("SER50_ERR"),
        "stderr kept: {:?}",
        out.stderr
    );
}

#[test]
fn vendor_store_build_routes_through_run_stream_stderr() {
    let mut rec = StreamRecorder::new();
    let got = vendor_build(
        &mut rec,
        &Target::new("surmount-1", Path::new("/k/id")).unwrap(),
    )
    .expect("vendor_build");
    assert!(got.contains(STORE_PATH), "{got}");
    assert_eq!(
        rec.stream_cmds.len(),
        1,
        "vendor-store build must use run_stream_stderr; run={:?} stream={:?}",
        rec.run_cmds
            .iter()
            .map(|c| c.program.as_str())
            .collect::<Vec<_>>(),
        rec.stream_cmds
            .iter()
            .map(|c| c.program.as_str())
            .collect::<Vec<_>>(),
    );
    assert!(
        rec.run_cmds.is_empty(),
        "vendor-store build must not use run: {:?}",
        rec.run_cmds
            .iter()
            .map(|c| c.program.as_str())
            .collect::<Vec<_>>(),
    );
    let stdin = rec.stream_cmds[0].stdin.clone().unwrap_or_default();
    assert!(
        stdin.contains(&sh_quote(STAGED_PROFILE)),
        "streamed cmd is not the vendor-store build: {stdin}"
    );
}
