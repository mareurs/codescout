//! The cap on language servers of the whole machine, with real `codescout mux` processes: over the
//! cap, the longest unused one ends by itself and shuts down cleanly.
#![cfg(unix)]

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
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
    let mut mux = ChildGuard(
        Command::new(env!("CARGO_BIN_EXE_codescout"))
            .env("CODESCOUT_LSP_MAX_RUST_SERVERS", cap)
            .arg("mux")
            .arg("--socket")
            .arg(sock(dir, n))
            .arg("--lock")
            .arg(lock(dir, n))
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

/// The lock file of server `n`, with the name that codescout gives: the cap reads the language in it.
fn lock(dir: &Path, n: u32) -> PathBuf {
    dir.join(format!("codescout-rust-mux-{n:016x}.lock"))
}

/// The socket of server `n`. Its name is short, because a socket path holds 108 bytes at most and the
/// temp directory of the gate takes many of them.
fn sock(dir: &Path, n: u32) -> PathBuf {
    dir.join(format!("{n}.s"))
}

fn set_last_use(dir: &Path, n: u32, secs_ago: u64) {
    std::fs::File::options()
        .write(true)
        .open(lock(dir, n))
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(secs_ago))
        .unwrap();
}

/// Wait until `mux` ends. The mux looks at the cap every 10 s.
fn wait_for_end(mux: &mut ChildGuard) {
    let deadline = Instant::now() + Duration::from_secs(25);
    let status = loop {
        if let Some(status) = mux.0.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "the unused mux still runs");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(status.success(), "it must shut down, not crash: {status:?}");
}

/// No mux starts after the first three: a burst of servers comes back to the cap by itself.
#[test]
fn over_the_cap_the_longest_unused_mux_ends_by_itself() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("fake_lsp.py"), FAKE_LSP).unwrap();
    let mut muxes = [1, 2, 3].map(|n| mux(dir.path(), n, "2"));
    // A client that is connected and idle, as a session is between two calls.
    let mut client = UnixStream::connect(sock(dir.path(), 2)).unwrap();
    set_last_use(dir.path(), 2, 900);
    set_last_use(dir.path(), 1, 300);

    client
        .set_read_timeout(Some(Duration::from_secs(25)))
        .unwrap();
    client
        .read_to_end(&mut Vec::new())
        .expect("the client must see the end of the connection");
    // The mux hangs up first and then takes about 0.5 s to stop its server. A request sent in that
    // time would get no answer.
    assert!(muxes[1].0.try_wait().unwrap().is_none(), "it hung up late");
    assert!(
        !sock(dir.path(), 2).exists(),
        "its socket must be gone, so that its clients start a new server"
    );
    wait_for_end(&mut muxes[1]);
    // One more look at the cap: two servers are left, and the cap allows two.
    std::thread::sleep(Duration::from_secs(11));
    assert!(muxes[0].0.try_wait().unwrap().is_none(), "the cap holds 2");
    assert!(muxes[2].0.try_wait().unwrap().is_none());
}

// mutation: remove the line that gives `MuxState::last_use` its file in `mux::process::run`.
#[test]
fn a_request_of_a_client_keeps_its_server() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("fake_lsp.py"), FAKE_LSP).unwrap();
    let mut used = mux(dir.path(), 1, "1");
    set_last_use(dir.path(), 1, 900);
    let mut client = UnixStream::connect(sock(dir.path(), 1)).unwrap();
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"textDocument/hover","params":{}}"#;
    write!(client, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let age = || {
        let file = std::fs::metadata(lock(dir.path(), 1)).unwrap();
        file.modified().unwrap().elapsed().unwrap().as_secs()
    };
    while age() > 60 {
        assert!(Instant::now() < deadline, "the request left no mark");
        std::thread::sleep(Duration::from_millis(20));
    }

    let mut unused = mux(dir.path(), 2, "1");
    set_last_use(dir.path(), 2, 300);
    wait_for_end(&mut unused);
    assert!(used.0.try_wait().unwrap().is_none(), "it was just used");
}
