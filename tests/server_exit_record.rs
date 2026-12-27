//! End-to-end: how the ending of a real `codescout` server is written down
//! (docs/trackers/codescout-usage-frictions.md U-62).
//!
//! A server that ended while its client lived left nothing behind: the next server's slot sweep
//! removed its file, and the diagnostic log that could have said why is pruned by the same
//! start-up. Now a server that leaves by a path it sees (SIGTERM, its client closing stdin) writes
//! the reason into its own slot, and the sweep that later finds a slot gone appends one line to
//! `servers/ended.log` with that reason, or `null` when the server never said (SIGKILL, a crash).
//!
//! Run with: `cargo test --test server_exit_record`

use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

fn binary_path() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_codescout"))
}

async fn send(stdin: &mut ChildStdin, msg: &serde_json::Value) {
    let mut line = msg.to_string();
    line.push('\n');
    stdin.write_all(line.as_bytes()).await.unwrap();
    stdin.flush().await.unwrap();
}

async fn recv_id(reader: &mut BufReader<ChildStdout>, id: u64) {
    loop {
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .await
            .expect("read server stdout");
        assert!(n > 0, "server stdout closed unexpectedly");
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(line.trim()) {
            if v.get("id").and_then(|x| x.as_u64()) == Some(id) {
                return;
            }
        }
    }
}

struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    _stdout: BufReader<ChildStdout>,
    pid: u32,
}

/// A real server on `project`, its state redirected into `state` so nothing here touches the
/// developer's live slots, ledgers or catalog (see tests/cross_process_write_lock.rs). Nothing has
/// been sent to it yet.
fn spawn_server(project: &Path, state: &Path) -> Server {
    let librarian_ws = state.join("workspace.toml");
    std::fs::write(&librarian_ws, "").unwrap();
    let mut child = Command::new(binary_path())
        .args(["start", "--project", project.to_str().unwrap()])
        .env("XDG_STATE_HOME", state)
        .env("LIBRARIAN_WORKSPACE", &librarian_ws)
        .env("LIBRARIAN_DB", state.join("catalog.db"))
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .env_remove("CODEX_SESSION_ID")
        .env_remove("CODEX_THREAD_ID")
        .env_remove("ANTIGRAVITY_AGENT")
        .env_remove("ANTIGRAVITY_CONVERSATION_ID")
        .env_remove("ANTIGRAVITY_SOURCE_METADATA")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .expect("spawn codescout");
    let stdin = child.stdin.take().unwrap();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let pid = child.id().expect("a running child has a pid");
    Server {
        child,
        stdin: Some(stdin),
        _stdout: stdout,
        pid,
    }
}

/// A server from `spawn_server` that has answered `initialize` (before `notifications/initialized`).
async fn initialize_server(project: &Path, state: &Path) -> Server {
    let mut server = spawn_server(project, state);
    let stdin = server.stdin.as_mut().unwrap();
    send(
        stdin,
        &serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": "2024-11-05", "capabilities": {},
                       "clientInfo": {"name": "test", "version": "0.1"}}
        }),
    )
    .await;
    tokio::time::timeout(Duration::from_secs(30), recv_id(&mut server._stdout, 1))
        .await
        .expect("no initialize response within 30 s");
    server
}

/// A server from `spawn_server` that has finished the MCP handshake.
async fn start_server(project: &Path, state: &Path) -> Server {
    let mut server = initialize_server(project, state).await;
    let stdin = server.stdin.as_mut().unwrap();
    send(
        stdin,
        &serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}}),
    )
    .await;
    server
}

fn servers_dir(state: &Path) -> std::path::PathBuf {
    state.join("codescout").join("servers")
}

fn slot(state: &Path, pid: u32) -> serde_json::Value {
    let text = std::fs::read_to_string(servers_dir(state).join(format!("{pid}.json")))
        .expect("the server's slot exists");
    serde_json::from_str(&text).expect("the slot is JSON")
}

async fn signal(pid: u32, name: &str) {
    let status = Command::new("kill")
        .arg(format!("-{name}"))
        .arg(pid.to_string())
        .status()
        .await
        .unwrap();
    assert!(status.success(), "kill -{name} {pid}");
}

async fn ended(server: &mut Server) {
    tokio::time::timeout(Duration::from_secs(40), server.child.wait())
        .await
        .expect("the server did not end within 40 s")
        .unwrap();
}

#[tokio::test]
async fn a_server_that_is_sent_sigterm_writes_that_into_its_slot() {
    let project = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let mut server = start_server(project.path(), state.path()).await;
    assert!(
        slot(state.path(), server.pid)["exit"].is_null(),
        "a running server has no exit on record"
    );
    signal(server.pid, "TERM").await;
    // The marker is written the moment the signal is seen. The process itself may linger while the
    // client holds stdin open (U-63), so wait for the marker, not for the exit, and then end it.
    let mut marked = false;
    for _ in 0..100 {
        if !slot(state.path(), server.pid)["exit"].is_null() {
            marked = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(marked, "no exit written within 10 s of SIGTERM");
    let slot_after = slot(state.path(), server.pid);
    signal(server.pid, "KILL").await;
    ended(&mut server).await;
    assert_eq!(slot_after["exit"], "SIGTERM", "{slot_after}");
    assert!(slot_after["exit_at"].is_string(), "{slot_after}");
}

/// docs/trackers/codescout-usage-frictions.md U-63: after a handled SIGTERM the server finished its
/// shutdown and then stayed alive, because the runtime waited for the blocked read of stdin; only a
/// SIGKILL, or the client closing the pipe, ended it. A client that waits for a graceful exit waited
/// for ever.
#[tokio::test]
async fn a_server_sent_sigterm_exits_while_its_client_still_holds_stdin_open() {
    let project = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let mut server = start_server(project.path(), state.path()).await;
    // Past the handshake the serve loop is waiting on its select; give it a moment to get there.
    tokio::time::sleep(Duration::from_millis(500)).await;
    signal(server.pid, "TERM").await;
    let status = match tokio::time::timeout(Duration::from_secs(10), server.child.wait()).await {
        Ok(status) => status.unwrap(),
        Err(_) => {
            signal(server.pid, "KILL").await;
            ended(&mut server).await;
            panic!("the server did not exit within 10 s of SIGTERM while stdin was open");
        }
    };
    assert!(
        status.success(),
        "a handled SIGTERM is a clean exit: {status:?}"
    );
    assert!(
        server.stdin.is_some(),
        "the client's end of stdin was still open the whole time"
    );
}
/// A SIGTERM that reaches the server before its client has sent anything is handled like one after
/// the handshake: the reason is written into the slot, and the process ends by itself although the
/// client still holds stdin open. Without a handler the signal's default action ends the process
/// with no exit on record.
#[tokio::test]
async fn a_sigterm_before_the_client_speaks_is_recorded_and_the_server_exits() {
    let project = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let mut server = spawn_server(project.path(), state.path());
    // The slot is published while the server is built, after its shutdown signals are registered,
    // so a slot on disk means a SIGTERM is handled from then on.
    let slot_path = servers_dir(state.path()).join(format!("{}.json", server.pid));
    let mut published = false;
    let waited = std::time::Instant::now();
    for _ in 0..300 {
        if slot_path.exists() {
            published = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    if !published {
        signal(server.pid, "KILL").await;
        ended(&mut server).await;
        panic!("the server published no slot within 30 s");
    }
    // Evidence for a red run, read before the signal: how long the slot took, and which signals
    // the process catches. `SigCgt` is a bit mask in /proc, bit N-1 for signal N, so SIGTERM (15)
    // is bit 14 (0x4000). A red run that says "caught" points at the exit path; one that says
    // "not caught" points at the order of registration and publication.
    let slot_after_ms = waited.elapsed().as_millis();
    let sig_cgt = std::fs::read_to_string(format!("/proc/{}/status", server.pid))
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("SigCgt:").map(|v| v.trim().to_string()))
        })
        .unwrap_or_else(|| "unreadable".to_string());
    let term_caught = u64::from_str_radix(&sig_cgt, 16).map(|m| m & 0x4000 != 0);
    signal(server.pid, "TERM").await;
    let status = match tokio::time::timeout(Duration::from_secs(30), server.child.wait()).await {
        Ok(status) => status.unwrap(),
        Err(_) => {
            signal(server.pid, "KILL").await;
            ended(&mut server).await;
            panic!("the server did not exit within 30 s of SIGTERM while stdin was open");
        }
    };
    let slot_after = slot(state.path(), server.pid);
    assert!(
        status.success(),
        "a handled SIGTERM is a clean exit: {status:?}, slot {slot_after}; before the signal: \
         slot seen after {slot_after_ms} ms, SigCgt {sig_cgt}, SIGTERM caught: {term_caught:?}"
    );
    assert_eq!(slot_after["exit"], "SIGTERM", "{slot_after}");
    assert!(slot_after["exit_at"].is_string(), "{slot_after}");
    // `server` still owns the client's end of stdin here, so it was open the whole time.
    drop(server);
}

#[tokio::test]
async fn a_server_whose_client_closes_stdin_writes_that_the_service_ended() {
    let project = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let mut server = start_server(project.path(), state.path()).await;
    drop(server.stdin.take());
    ended(&mut server).await;
    let slot = slot(state.path(), server.pid);
    let exit = slot["exit"].as_str().unwrap_or("");
    assert!(exit.starts_with("service:"), "{slot}");
}

#[tokio::test]
async fn a_server_killed_outright_says_nothing_and_the_next_server_records_it_as_gone() {
    let project = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let mut first = start_server(project.path(), state.path()).await;
    signal(first.pid, "KILL").await;
    ended(&mut first).await;
    assert!(
        slot(state.path(), first.pid)["exit"].is_null(),
        "SIGKILL cannot be handled, so no reason is written"
    );

    let mut second = start_server(project.path(), state.path()).await;
    let log = std::fs::read_to_string(servers_dir(state.path()).join("ended.log"))
        .expect("the second server's start swept the first's slot and wrote it down");
    let line: serde_json::Value = log
        .lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
        .find(|l| l["pid"] == first.pid)
        .unwrap_or_else(|| panic!("no line for pid {}: {log}", first.pid));
    assert!(line["exit"].is_null(), "{line}");
    assert_eq!(
        line["ppid_alive"], true,
        "this test process is the parent: {line}"
    );
    assert!(
        !servers_dir(state.path())
            .join(format!("{}.json", first.pid))
            .exists(),
        "the swept slot is gone"
    );
    signal(second.pid, "KILL").await;
    ended(&mut second).await;
}

/// Regression: `SIGTERM` right after `initialize` (before `notifications/initialized`) while stdin
/// stays open must exit cleanly and promptly without burning `runtime.shutdown_timeout(2s)`.
#[cfg(unix)]
#[tokio::test]
async fn a_server_sent_sigterm_right_after_initialize_exits_promptly_with_stdin_open() {
    let project = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let mut server = initialize_server(project.path(), state.path()).await;

    let sent_at = std::time::Instant::now();
    signal(server.pid, "TERM").await;
    let status = match tokio::time::timeout(Duration::from_millis(1500), server.child.wait()).await
    {
        Ok(status) => status.unwrap(),
        Err(_) => {
            signal(server.pid, "KILL").await;
            ended(&mut server).await;
            panic!(
                "the server did not exit within 1.5 s of SIGTERM after initialize while stdin was open"
            );
        }
    };
    let elapsed = sent_at.elapsed();
    assert!(
        status.success(),
        "a handled SIGTERM is a clean exit (took {elapsed:?}): {status:?}"
    );
    let slot_after = slot(state.path(), server.pid);
    assert_eq!(slot_after["exit"], "SIGTERM", "{slot_after}");
    assert!(
        server.stdin.is_some(),
        "the client's end of stdin was still open the whole time"
    );
}

/// Regression: `SIGTERM` after `notifications/initialized` while stdin stays open must exit
/// cleanly and promptly — without burning the 2 s `writer` drain timeout OR the 2 s runtime
/// shutdown timeout (which together previously took ~4 s).
#[cfg(unix)]
#[tokio::test]
async fn a_server_sent_sigterm_after_initialized_exits_promptly_with_stdin_open() {
    let project = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let mut server = start_server(project.path(), state.path()).await;
    // Give `server.serve` a moment to hand off into `service.waiting()`.
    tokio::time::sleep(Duration::from_millis(200)).await;

    let sent_at = std::time::Instant::now();
    signal(server.pid, "TERM").await;
    let status = match tokio::time::timeout(Duration::from_millis(1500), server.child.wait()).await
    {
        Ok(status) => status.unwrap(),
        Err(_) => {
            signal(server.pid, "KILL").await;
            ended(&mut server).await;
            panic!(
                "the server did not exit within 1.5 s of SIGTERM after initialized while stdin was open"
            );
        }
    };
    let elapsed = sent_at.elapsed();
    assert!(
        status.success(),
        "a handled SIGTERM is a clean exit (took {elapsed:?}): {status:?}"
    );
    let slot_after = slot(state.path(), server.pid);
    assert_eq!(slot_after["exit"], "SIGTERM", "{slot_after}");
    assert!(
        server.stdin.is_some(),
        "the client's end of stdin was still open the whole time"
    );
}

/// Regression: an unwritable `HOME` / `XDG_*` (like a sandboxed workspace-write environment) must
/// not stall `SIGTERM` exit while stdin stays open.
#[cfg(unix)]
#[tokio::test]
async fn a_server_sent_sigterm_with_read_only_home_exits_promptly_with_stdin_open() {
    use std::os::unix::fs::PermissionsExt;

    let project = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let ro_dir = tmp.path().join("ro");
    std::fs::create_dir(&ro_dir).unwrap();
    std::fs::set_permissions(&ro_dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    struct RestorePerms<'a>(&'a Path);
    impl Drop for RestorePerms<'_> {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(self.0, std::fs::Permissions::from_mode(0o755));
        }
    }
    let _restore_ro = RestorePerms(&ro_dir);

    let librarian_ws = tmp.path().join("workspace.toml");
    std::fs::write(&librarian_ws, "").unwrap();

    let mut child = Command::new(binary_path())
        .args(["start", "--project", project.path().to_str().unwrap()])
        .env("HOME", &ro_dir)
        .env("XDG_STATE_HOME", &ro_dir)
        .env("XDG_CACHE_HOME", &ro_dir)
        .env("XDG_CONFIG_HOME", &ro_dir)
        .env("LIBRARIAN_WORKSPACE", &librarian_ws)
        .env("LIBRARIAN_DB", tmp.path().join("catalog.db"))
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .env_remove("CODEX_SESSION_ID")
        .env_remove("CODEX_THREAD_ID")
        .env_remove("ANTIGRAVITY_AGENT")
        .env_remove("ANTIGRAVITY_CONVERSATION_ID")
        .env_remove("ANTIGRAVITY_SOURCE_METADATA")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .expect("spawn codescout");
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let pid = child.id().expect("a running child has a pid");

    send(
        &mut stdin,
        &serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": "2024-11-05", "capabilities": {},
                       "clientInfo": {"name": "test", "version": "0.1"}}
        }),
    )
    .await;
    tokio::time::timeout(Duration::from_secs(30), recv_id(&mut stdout, 1))
        .await
        .expect("no initialize response within 30 s");

    let sent_at = std::time::Instant::now();
    signal(pid, "TERM").await;
    let status = match tokio::time::timeout(Duration::from_millis(1500), child.wait()).await {
        Ok(status) => status.unwrap(),
        Err(_) => {
            signal(pid, "KILL").await;
            let _ = child.wait().await;
            panic!(
                "the server did not exit within 1.5 s of SIGTERM with read-only HOME while stdin was open"
            );
        }
    };
    let elapsed = sent_at.elapsed();
    assert!(
        status.success(),
        "a handled SIGTERM with read-only HOME is a clean exit (took {elapsed:?}): {status:?}"
    );
    drop(stdin);
}

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn deny_sendto_with_eperm() -> std::io::Result<()> {
    #[repr(C)]
    struct SockFilter {
        code: u16,
        jt: u8,
        jf: u8,
        k: u32,
    }
    #[repr(C)]
    struct SockFprog {
        len: u16,
        filter: *const SockFilter,
    }
    const BPF_LD: u16 = 0x00;
    const BPF_W: u16 = 0x00;
    const BPF_ABS: u16 = 0x20;
    const BPF_JMP: u16 = 0x05;
    const BPF_JEQ: u16 = 0x10;
    const BPF_K: u16 = 0x00;
    const BPF_RET: u16 = 0x06;
    const SECCOMP_RET_ERRNO: u32 = 0x0005_0000;
    const SECCOMP_RET_ALLOW: u32 = 0x7fff_0000;

    let filter = [
        SockFilter {
            code: BPF_LD | BPF_W | BPF_ABS,
            jt: 0,
            jf: 0,
            k: 0, // offsetof(struct seccomp_data, nr)
        },
        SockFilter {
            code: BPF_JMP | BPF_JEQ | BPF_K,
            jt: 0,
            jf: 1,
            k: libc::SYS_sendto as u32,
        },
        SockFilter {
            code: BPF_RET | BPF_K,
            jt: 0,
            jf: 0,
            k: SECCOMP_RET_ERRNO | (libc::EPERM as u32),
        },
        SockFilter {
            code: BPF_RET | BPF_K,
            jt: 0,
            jf: 0,
            k: SECCOMP_RET_ALLOW,
        },
    ];
    let prog = SockFprog {
        len: filter.len() as u16,
        filter: filter.as_ptr(),
    };
    // SAFETY: `PR_SET_NO_NEW_PRIVS` takes plain integer arguments and enables unprivileged seccomp.
    if unsafe {
        libc::prctl(
            libc::PR_SET_NO_NEW_PRIVS,
            1 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
        )
    } != 0
    {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `prog` points to a valid 4-instruction BPF program for `SECCOMP_MODE_FILTER`.
    if unsafe {
        libc::prctl(
            libc::PR_SET_SECCOMP,
            libc::SECCOMP_MODE_FILTER as libc::c_ulong,
            (&prog as *const SockFprog) as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
        )
    } != 0
    {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Regression for `2026-12-25-codescout-start-does-not-exit-on-sigterm-in-a-codex-sandbox`:
/// `codex sandbox` (workspace-write) installs a seccomp network filter that denies `sendto(2)`
/// with `EPERM`, which broke `tokio::signal::unix`'s `UnixStream` self-pipe and left `codescout
/// start` permanently deaf to `SIGTERM`/`SIGINT`/`SIGHUP` while stdin stayed open.
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[tokio::test]
async fn a_server_sent_sigterm_exits_promptly_when_seccomp_denies_sendto() {
    let project = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let librarian_ws = state.path().join("workspace.toml");
    std::fs::write(&librarian_ws, "").unwrap();

    let mut cmd = Command::new(binary_path());
    cmd.args(["start", "--project", project.path().to_str().unwrap()])
        .env("XDG_STATE_HOME", state.path())
        .env("LIBRARIAN_WORKSPACE", &librarian_ws)
        .env("LIBRARIAN_DB", state.path().join("catalog.db"))
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .env_remove("CODEX_SESSION_ID")
        .env_remove("CODEX_THREAD_ID")
        .env_remove("ANTIGRAVITY_AGENT")
        .env_remove("ANTIGRAVITY_CONVERSATION_ID")
        .env_remove("ANTIGRAVITY_SOURCE_METADATA")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    // SAFETY: `deny_sendto_with_eperm` only invokes async-signal-safe `prctl` before `exec`.
    unsafe {
        cmd.pre_exec(deny_sendto_with_eperm);
    }
    let mut child = cmd.spawn().expect("spawn codescout under sendto seccomp");
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let pid = child.id().expect("a running child has a pid");

    send(
        &mut stdin,
        &serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": "2024-11-05", "capabilities": {},
                       "clientInfo": {"name": "test", "version": "0.1"}}
        }),
    )
    .await;
    tokio::time::timeout(Duration::from_secs(30), recv_id(&mut stdout, 1))
        .await
        .expect("no initialize response within 30 s");

    let sent_at = std::time::Instant::now();
    signal(pid, "TERM").await;
    let status = match tokio::time::timeout(Duration::from_millis(1500), child.wait()).await {
        Ok(status) => status.unwrap(),
        Err(_) => {
            signal(pid, "KILL").await;
            let _ = child.wait().await;
            panic!("the server did not exit within 1.5 s of SIGTERM when seccomp denies sendto(2)");
        }
    };
    let elapsed = sent_at.elapsed();
    assert!(
        status.success(),
        "a handled SIGTERM under sendto seccomp is a clean exit (took {elapsed:?}): {status:?}"
    );
    let slot_after = slot(state.path(), pid);
    assert_eq!(slot_after["exit"], "SIGTERM", "{slot_after}");
    drop(stdin);
}

/// Regression for `2026-12-26-lsp-mux-uses-tokio-signal-unix-for-sigterm-sigint-which`:
/// `codescout mux` must catch `SIGTERM` and `SIGINT` via the POSIX self-pipe (so seccomp denying
/// `sendto(2)` with `EPERM` cannot silence shutdown signals), exit cleanly after removing its
/// socket, and preserve the caller's existing `SIGHUP` disposition (never installing a `SIGHUP`
/// handler).
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[tokio::test]
async fn a_mux_sent_sigterm_or_sigint_exits_promptly_when_seccomp_denies_sendto() {
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_lsp_records_initialize.py");
    assert!(fixture.exists(), "missing fixture: {}", fixture.display());

    for sig_name in ["TERM", "INT"] {
        let dir = tempfile::tempdir().unwrap();
        let socket_path = dir.path().join("mux.sock");
        let lock_path = dir.path().join("mux.lock");
        let recorded = dir.path().join("init.json");

        let mut cmd = Command::new(binary_path());
        cmd.args([
            "mux",
            "--socket",
            socket_path.to_str().unwrap(),
            "--lock",
            lock_path.to_str().unwrap(),
            "--cwd",
            dir.path().to_str().unwrap(),
            "--idle-timeout",
            "60",
            "--",
            "python3",
            fixture.to_str().unwrap(),
            recorded.to_str().unwrap(),
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
        // SAFETY: `deny_sendto_with_eperm` only invokes async-signal-safe `prctl` before `exec`.
        unsafe {
            cmd.pre_exec(deny_sendto_with_eperm);
        }
        let mut child = cmd
            .spawn()
            .expect("spawn codescout mux under sendto seccomp");
        let pid = child.id().expect("a running mux child has a pid");
        let mut stdout = BufReader::new(child.stdout.take().unwrap());

        let mut ready_line = String::new();
        tokio::time::timeout(Duration::from_secs(15), stdout.read_line(&mut ready_line))
            .await
            .expect("mux did not print ready within 15 s")
            .expect("read mux stdout");
        assert_eq!(
            ready_line.trim(),
            "ready",
            "unexpected mux stdout: {ready_line:?}"
        );
        assert!(
            socket_path.exists(),
            "mux socket must exist once ready is printed"
        );

        let sig_cgt_hex = std::fs::read_to_string(format!("/proc/{pid}/status"))
            .expect("read /proc/<pid>/status")
            .lines()
            .find_map(|l| l.strip_prefix("SigCgt:").map(|v| v.trim().to_string()))
            .expect("SigCgt line in /proc/<pid>/status");
        let sig_cgt = u64::from_str_radix(&sig_cgt_hex, 16).expect("hex SigCgt");
        let term_bit = 1u64 << (libc::SIGTERM - 1);
        let int_bit = 1u64 << (libc::SIGINT - 1);
        let hup_bit = 1u64 << (libc::SIGHUP - 1);
        assert_ne!(
            sig_cgt & term_bit,
            0,
            "mux must catch SIGTERM (SigCgt={sig_cgt_hex})"
        );
        assert_ne!(
            sig_cgt & int_bit,
            0,
            "mux must catch SIGINT (SigCgt={sig_cgt_hex})"
        );
        assert_eq!(
            sig_cgt & hup_bit,
            0,
            "mux must preserve SIGHUP disposition without installing a handler (SigCgt={sig_cgt_hex})"
        );

        let sent_at = std::time::Instant::now();
        signal(pid, sig_name).await;
        let status = match tokio::time::timeout(Duration::from_secs(5), child.wait()).await {
            Ok(status) => status.unwrap(),
            Err(_) => {
                signal(pid, "KILL").await;
                let _ = child.wait().await;
                panic!(
                    "mux did not exit within 5 s of SIG{sig_name} when seccomp denies sendto(2)"
                );
            }
        };
        let elapsed = sent_at.elapsed();
        assert!(
            status.success(),
            "a handled SIG{sig_name} under sendto seccomp must exit cleanly (took {elapsed:?}): {status:?}"
        );
        assert!(
            !socket_path.exists(),
            "mux must remove its socket on graceful SIG{sig_name} shutdown"
        );
    }
}

/// Regression: a `SIGTERM` arriving while `codescout mux` is still waiting on the LSP
/// `initialize` handshake (before `"ready"`) must exit cleanly under seccomp `sendto -> EPERM`
/// and reap the LSP child's entire process group rather than hanging or orphaning grandchildren.
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[tokio::test]
async fn a_mux_sent_sigterm_during_handshake_exits_cleanly_and_reaps_lsp_group() {
    let dir = tempfile::tempdir().unwrap();
    let socket_path = dir.path().join("mux.sock");
    let lock_path = dir.path().join("mux.lock");
    let grandchild_pid_file = dir.path().join("grandchild.pid");

    let mut cmd = Command::new(binary_path());
    cmd.args([
        "mux",
        "--socket",
        socket_path.to_str().unwrap(),
        "--lock",
        lock_path.to_str().unwrap(),
        "--cwd",
        dir.path().to_str().unwrap(),
        "--idle-timeout",
        "60",
        "--",
        "sh",
        "-c",
        r#"sleep 60 & echo $! > "$1.tmp" && mv "$1.tmp" "$1"; wait"#,
        "_",
        grandchild_pid_file.to_str().unwrap(),
    ])
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::null())
    .kill_on_drop(true);
    // SAFETY: `deny_sendto_with_eperm` only invokes async-signal-safe `prctl` before `exec`.
    unsafe {
        cmd.pre_exec(deny_sendto_with_eperm);
    }
    let mut child = cmd
        .spawn()
        .expect("spawn codescout mux with stalled handshake");
    let pid = child.id().expect("a running mux child has a pid");

    // Wait until the LSP child has spawned its grandchild — mux is now blocked in the
    // initialize handshake (never answered) before printing "ready".
    let grandchild_pid: u32 = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(text) = std::fs::read_to_string(&grandchild_pid_file) {
                if let Ok(p) = text.trim().parse::<u32>() {
                    return p;
                }
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("stalled LSP child did not write grandchild pid within 10 s");

    let sent_at = std::time::Instant::now();
    signal(pid, "TERM").await;
    let status = match tokio::time::timeout(Duration::from_secs(5), child.wait()).await {
        Ok(status) => status.unwrap(),
        Err(_) => {
            signal(pid, "KILL").await;
            let _ = child.wait().await;
            let _ = Command::new("kill")
                .args(["-KILL", &grandchild_pid.to_string()])
                .status()
                .await;
            panic!("mux did not exit within 5 s of SIGTERM during initialize handshake");
        }
    };
    let elapsed = sent_at.elapsed();
    assert!(
        status.success(),
        "SIGTERM during initialize handshake must exit cleanly (took {elapsed:?}): {status:?}"
    );
    assert!(
        !socket_path.exists(),
        "mux must not leave a socket behind when signalled during initialize handshake"
    );

    // Confirm the grandchild in the LSP process group was reaped (absent from /proc, or zombie
    // if running inside a PID namespace whose PID 1 does not reap reparented children).
    let grandchild_running = std::fs::read_to_string(format!("/proc/{grandchild_pid}/status"))
        .ok()
        .is_some_and(|status| {
            !status
                .lines()
                .any(|l| l.starts_with("State:") && l.contains('\t') && l.contains("Z"))
        });
    if grandchild_running {
        let _ = Command::new("kill")
            .args(["-KILL", &grandchild_pid.to_string()])
            .status()
            .await;
    }
    assert!(
        !grandchild_running,
        "grandchild (pid {grandchild_pid}) must be terminated by killpg when mux gets SIGTERM during handshake"
    );
}
