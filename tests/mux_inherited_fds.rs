//! Regression test: a direct `codescout mux` spawn (without caller `pre_exec`) must immediately
//! drop inherited file descriptors `>= 3` at startup before entering its runtime, so neither the
//! mux daemon nor its LSP server child can keep a caller's `flock` (such as `with-slot.sh`'s
//! `GATE_TURN_FD` / `SLOT_FD`) held after the caller closes its own descriptor.
#![cfg(unix)]

use std::io::{BufRead, BufReader};
use std::os::fd::AsRawFd;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const FAKE_LSP: &str = r#"
import json, sys

def read_msg():
    head = b""
    while not head.endswith(b"\r\n\r\n"):
        c = sys.stdin.buffer.read(1)
        if not c:
            return None
        head += c
    length = 0
    for line in head.decode("ascii").split("\r\n"):
        if line.lower().startswith("content-length:"):
            length = int(line.split(":", 1)[1].strip())
    return json.loads(sys.stdin.buffer.read(length))

def send_msg(obj):
    body = json.dumps(obj).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {len(body)}\r\n\r\n".encode("ascii") + body)
    sys.stdout.buffer.flush()

req = read_msg()
if req is not None:
    send_msg({"jsonrpc": "2.0", "id": req["id"], "result": {"capabilities": {}}})
# Stay alive until the mux closes stdin on shutdown/kill.
while sys.stdin.buffer.read(1):
    pass
"#;

struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn first_stdout_line(child: &mut Child, deadline: Duration) -> Result<String, String> {
    let stdout = child.stdout.take().ok_or("no stdout")?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(stdout).read_line(&mut line);
        let _ = tx.send(line);
    });
    rx.recv_timeout(deadline)
        .map_err(|_| format!("no output line within {deadline:?}"))
}

// mutation: remove `close_inherited_fds_now()` from `src/main.rs` for `mux`.
#[test]
fn direct_mux_spawn_drops_inherited_flock_while_mux_and_lsp_child_stay_alive() {
    let dir = tempfile::tempdir().unwrap();
    let server = dir.path().join("fake_lsp.py");
    std::fs::write(&server, FAKE_LSP).unwrap();
    let sock = dir.path().join("m.sock");
    let mux_lock = dir.path().join("m.lock");

    let caller_lock_path = dir.path().join("turn.lock");
    let caller_lock_file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&caller_lock_path)
        .unwrap();
    // Duplicate to a descriptor >= 3 without FD_CLOEXEC, mirroring `exec {GATE_TURN_FD}>>turn.lock`.
    // SAFETY: `caller_lock_file` is open; `F_DUPFD` yields an owned descriptor >= 3 with
    // `FD_CLOEXEC` clear, closed below.
    let inherited_fd = unsafe { libc::fcntl(caller_lock_file.as_raw_fd(), libc::F_DUPFD, 3) };
    assert!(inherited_fd >= 3);
    // SAFETY: `inherited_fd` is a valid open descriptor owned by this test.
    assert_eq!(
        unsafe { libc::flock(inherited_fd, libc::LOCK_EX | libc::LOCK_NB) },
        0
    );
    drop(caller_lock_file);

    // Deliberately spawn `codescout mux` WITHOUT any caller `pre_exec`, exercising `main()`'s
    // startup fd cleanup (defense-in-depth).
    let mut mux = ChildGuard(
        Command::new(env!("CARGO_BIN_EXE_codescout"))
            .arg("mux")
            .arg("--socket")
            .arg(&sock)
            .arg("--lock")
            .arg(&mux_lock)
            .arg("--cwd")
            .arg(dir.path())
            .args(["--idle-timeout", "60", "--", "python3"])
            .arg(&server)
            .stdout(Stdio::piped())
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn codescout mux"),
    );

    let ready = first_stdout_line(&mut mux.0, Duration::from_secs(30))
        .expect("codescout mux must print ready");
    assert!(
        ready.starts_with("ready"),
        "expected mux ready line, got: {ready:?}"
    );

    // Close the parent's fd while both `codescout mux` and its fake LSP child are alive.
    // SAFETY: `inherited_fd` was created with `F_DUPFD` above and is closed once here.
    unsafe { libc::close(inherited_fd) };

    assert!(
        mux.0.try_wait().unwrap().is_none(),
        "codescout mux must still be running when probing the flock"
    );

    let probe = std::fs::OpenOptions::new()
        .write(true)
        .open(&caller_lock_path)
        .unwrap();
    // SAFETY: `probe` is a live open descriptor owned by this test.
    let rc = unsafe { libc::flock(probe.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    assert_eq!(
        rc, 0,
        "caller flock must be immediately free once parent closes its fd, even while direct-spawned mux is alive"
    );
}
