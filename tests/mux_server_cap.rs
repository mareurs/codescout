//! The cap on language servers of the whole machine, with real `codescout mux` processes: a mux that
//! starts at the cap ends the one that was unused for longest, and that one shuts down cleanly.
#![cfg(unix)]

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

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

/// Start the mux of server `n` in `dir`, with the file names that codescout gives, and wait until it
/// is ready. `cap` is the setting that replaces the cap of the machine.
fn mux(dir: &Path, n: u32, cap: &str) -> ChildGuard {
    let name = format!("codescout-rust-mux-{n:016x}");
    let mut mux = ChildGuard(
        Command::new(env!("CARGO_BIN_EXE_codescout"))
            .env("CODESCOUT_LSP_MAX_RUST_SERVERS", cap)
            .arg("mux")
            .arg("--socket")
            .arg(dir.join(format!("{name}.sock")))
            .arg("--lock")
            .arg(dir.join(format!("{name}.lock")))
            .arg("--cwd")
            .arg(dir)
            .args(["--idle-timeout", "60", "--", "python3"])
            .arg(dir.join("fake_lsp.py"))
            .stdout(Stdio::piped())
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn codescout mux"),
    );
    let ready = first_stdout_line(&mut mux.0, Duration::from_secs(30)).expect("ready line");
    assert!(ready.starts_with("ready"), "got: {ready:?}");
    mux
}

fn set_last_use(dir: &Path, n: u32, ago: Duration) {
    std::fs::File::options()
        .write(true)
        .open(dir.join(format!("codescout-rust-mux-{n:016x}.lock")))
        .unwrap()
        .set_modified(SystemTime::now() - ago)
        .unwrap();
}

#[test]
fn a_mux_that_starts_at_the_cap_ends_the_longest_unused_one() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("fake_lsp.py"), FAKE_LSP).unwrap();

    let mut first = mux(dir.path(), 1, "2");
    let mut second = mux(dir.path(), 2, "2");
    set_last_use(dir.path(), 1, Duration::from_secs(300));
    set_last_use(dir.path(), 2, Duration::from_secs(900));
    let mut third = mux(dir.path(), 3, "2");

    let deadline = Instant::now() + Duration::from_secs(15);
    let status = loop {
        if let Some(status) = second.0.try_wait().unwrap() {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "the longest unused mux still runs"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(status.success(), "it must shut down, not crash: {status:?}");
    assert!(
        !dir.path()
            .join("codescout-rust-mux-0000000000000002.sock")
            .exists(),
        "its socket must be gone, so that its clients start a new server"
    );
    assert!(first.0.try_wait().unwrap().is_none(), "the cap holds two");
    assert!(third.0.try_wait().unwrap().is_none());
}
