//! Mux process — multiplexes LSP messages between multiple clients and a single LSP server.
//!
//! Lifecycle:
//! 1. Acquire exclusive flock on a lock file
//! 2. Spawn the LSP server child process
//! 3. Perform the LSP initialize handshake
//! 4. Bind a Unix socket and signal "ready" to the parent
//! 5. Route messages between connected clients and the server
//! 6. Shut down on idle timeout, on server death, or when the machine is over its cap of servers
//!    and this one is among the longest unused ([`super::cap`])

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result};
use fs4::fs_std::FileExt;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;
use tokio::process::Command;
use tokio::sync::Mutex;
use tracing::{debug, error, info, warn};

use crate::lsp::mux::protocol::{self, ClientTag, DocumentState};
use crate::lsp::transport::{read_message, read_message_returning_reader, write_message};

/// Writer handle shared between tasks. Both server stdin and client streams use this type.
type SharedWriter = Arc<Mutex<Box<dyn AsyncWrite + Unpin + Send>>>;

/// How long the event loop waits for one client to take one message ([`send_to_client`]).
const CLIENT_WRITE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// Internal state for the mux event loop.
struct MuxState {
    clients: HashMap<ClientTag, SharedWriter>,
    doc_state: DocumentState,
    cached_init_result: Value,
    cached_capabilities: Vec<Value>,
    /// Monotonic instant when the underlying LSP server finished `initialize`.
    /// Sent as `init_age_ms` in the connect `init` message so socket clients anchor
    /// their cold-start window to the server's real age rather than client connect time.
    init_completed_at: Instant,
    edit_lock_owner: Option<ClientTag>,
    next_tag: u32,
    idle_since: Option<Instant>,
    /// The mux's lock file. Its mtime is the time of the last client message, which every mux
    /// compares when the machine is over its cap ([`super::cap`]).
    last_use: Option<std::fs::File>,
}

impl MuxState {
    fn new(init_result: Value) -> Self {
        let now = Instant::now();
        Self {
            clients: HashMap::new(),
            doc_state: DocumentState::new(),
            cached_init_result: init_result,
            cached_capabilities: Vec::new(),
            init_completed_at: now,
            edit_lock_owner: None,
            next_tag: 0,
            idle_since: Some(now),
            last_use: None,
        }
    }

    fn next_tag(&mut self) -> ClientTag {
        let tag = format!("c{}", self.next_tag);
        self.next_tag += 1;
        tag
    }
}

/// How long a starting mux keeps trying for its ownership flock when it is held.
///
/// A client that finds a mux lock held by someone else probes it by taking it for an instant
/// (`claim_mux_lock` in `lsp::manager`, once per 200 ms per waiting client, and once per round of
/// `get_or_start_via_mux`); a mux whose single try landed inside that instant exited with
/// "another mux instance holds the lock" although nothing owned the workspace. The hold is
/// microseconds, so a short wait absorbs it; a lock that stays held for the whole grace belongs to
/// another mux, which is still reported.
// cap-class: NOT_A_CAP — bound on a wait for a lock; expiry surfaces as the "holds the lock" error, never as a shorter answer
const MUX_LOCK_GRACE: std::time::Duration = std::time::Duration::from_secs(1);

/// Pause between two tries for the mux lock within [`MUX_LOCK_GRACE`].
const MUX_LOCK_POLL: std::time::Duration = std::time::Duration::from_millis(10);

/// Step 1 of [`run`]: create the lock file and take its exclusive flock.
///
/// A flock that cannot be taken is retried for [`MUX_LOCK_GRACE`], then the attempt fails, which
/// `run` reports as `another mux instance holds the lock`.
///
/// The file is opened WITHOUT truncation and emptied only once the flock is held. `File::create`
/// truncates, and the flock is advisory, so a start that lost the lock used to empty the file in
/// which the live holder wrote its PID for diagnostics
/// (`docs/issues/archive/2026-10-18-mux-lock-file-truncated-before-its-flock-is-tried.md`).
pub(crate) async fn acquire_mux_lock(lock_path: &Path) -> Result<std::fs::File> {
    let lock_file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock_path)
        .with_context(|| format!("failed to create lock file: {}", lock_path.display()))?;
    let deadline = tokio::time::Instant::now() + MUX_LOCK_GRACE;
    loop {
        match lock_file.try_lock_exclusive() {
            Ok(()) => {
                // The lock is ours, so the old record is stale: empty it, or a shorter PID
                // written over a longer one leaves the tail of the old one behind.
                lock_file.set_len(0).with_context(|| {
                    format!("failed to reset lock file: {}", lock_path.display())
                })?;
                return Ok(lock_file);
            }
            Err(e) if tokio::time::Instant::now() >= deadline => {
                return Err(e).context("another mux instance holds the lock");
            }
            Err(_) => tokio::time::sleep(MUX_LOCK_POLL).await,
        }
    }
}

/// Run the mux process. This is the entry point called by `codescout mux`.
///
/// Blocks until idle timeout or server death. The caller should `std::process::exit`
/// after this returns.
pub async fn run(
    socket_path: &Path,
    lock_path: &Path,
    workspace_root: &Path,
    idle_timeout_secs: u64,
    server_command: &str,
    server_args: &[String],
    server_env: &[(String, String)],
) -> Result<()> {
    // 1. Acquire exclusive flock
    let lock_file = acquire_mux_lock(lock_path).await?;
    // Write PID for diagnostics
    use std::io::Write;
    writeln!(&lock_file, "{}", std::process::id())?;

    // Install SIGTERM/SIGINT handlers via the POSIX self-pipe BEFORE spawning the LSP child,
    // so any SIGTERM/SIGINT arriving during handshake, socket bind, or the event loop is caught
    // and routed through graceful `killpg` + cleanup rather than leaving the LSP process group
    // orphaned. `SIGHUP`'s existing disposition is preserved (matching the prior
    // `tokio::signal::unix` setup, which registered only `SIGTERM` and `SIGINT`).
    let mut signals = crate::util::signals::ShutdownSignals::install_term_and_int()
        .context("install SIGTERM/SIGINT handlers")?;

    // 2. Spawn LSP server
    // process_group(0) puts the LSP server in its OWN process group (PGID = child
    // PID), so a killpg() on shutdown reaps the JVM AND its grandchildren (kotlin-lsp
    // forks) — kill_on_drop only kills the direct child and only on graceful Drop.
    // tokio's Command exposes process_group() inherently (no CommandExt import needed;
    // see the matching idiom in src/tools/run_command/inner.rs).
    let mut cmd = Command::new(server_command);
    cmd.args(server_args)
        .envs(server_env.iter().map(|(k, v)| (k, v)))
        .current_dir(workspace_root)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .process_group(0) // own group so killpg reaps grandchildren (JVM forks)
        .kill_on_drop(true);
    // Defense-in-depth for callers invoking `mux::process::run` in-process (outside `main()`):
    // ensure the LSP server child never inherits caller descriptors >= 3.
    crate::platform::close_inherited_fds_on_exec(cmd.as_std_mut());
    let mut child = cmd
        .spawn()
        .with_context(|| format!("failed to spawn LSP server: {server_command}"))?;
    // Capture the PGID (== child PID) so the shutdown path can killpg the whole group.
    let child_pgid: Option<libc::pid_t> = child.id().map(|id| id as libc::pid_t);

    // Every post-spawn path (early SIGTERM/SIGINT during initialize handshake, handshake/bind/
    // stdout error, or normal event_loop exit) runs inside this block so teardown below always
    // kills the LSP process group, removes any bound socket, and reclaims kotlin-lsp HOME.
    let mut socket_bound = false;
    let result: Result<()> = async {
        let server_stdin = child.stdin.take().context("no stdin on child")?;
        let server_stdout = child.stdout.take().context("no stdout on child")?;

        let server_writer: SharedWriter = Arc::new(Mutex::new(
            Box::new(server_stdin) as Box<dyn AsyncWrite + Unpin + Send>
        ));
        let mut server_reader = BufReader::new(server_stdout);

        // Spawn stderr logger — info level so JVM GC/OOM warnings reach the diagnostic log
        if let Some(stderr) = child.stderr.take() {
            tokio::spawn(async move {
                let mut reader = BufReader::new(stderr);
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line).await {
                        Ok(0) | Err(_) => break,
                        Ok(_) => info!(target: "mux::server_stderr", "{}", line.trim_end()),
                    }
                }
            });
        }

        // Spawn memory watcher — warns when RSS+swap exceeds expected bounds, and kills
        // past the ceiling. The marker path lets that kill outlive this process so the
        // manager can throttle a respawn loop; see `memkill_path_for_lock`.
        if let Some(pid) = child.id() {
            tokio::spawn(watch_memory(pid, super::memkill_path_for_lock(lock_path)));
        }

        // 3. LSP initialize handshake
        let mut init_request = json!({
            "jsonrpc": "2.0",
            "id": 0,
            "method": "initialize",
            "params": {
                "processId": null,
                "capabilities": {
                    "textDocument": {
                        "synchronization": {
                            "dynamicRegistration": true,
                            "didSave": true
                        },
                        "definition": { "dynamicRegistration": true },
                        "references": { "dynamicRegistration": true },
                        "hover": { "dynamicRegistration": true },
                        "rename": { "dynamicRegistration": true },
                        "documentSymbol": {
                            "dynamicRegistration": true,
                            "hierarchicalDocumentSymbolSupport": true
                        },
                        "completion": { "dynamicRegistration": true }
                    },
                    "workspace": {
                        "workspaceFolders": true,
                        "applyEdit": true
                    }
                },
                "rootUri": url::Url::from_file_path(workspace_root).map(|u| u.to_string()).unwrap_or_default()
            }
        });
        // The same progress capability `LspClient::start` advertises (rust-analyzer only): the
        // server's `$/progress` is broadcast to every client, which reads it for the cold-start wait.
        if crate::lsp::init_options::wants_progress(server_command) {
            init_request["params"]["capabilities"]["window"] = json!({"workDoneProgress": true});
        }
        // The same call-hierarchy declaration `LspClient::start` sends (typescript-language-server
        // only): without it that server leaves `callHierarchyProvider` out of its capabilities.
        if crate::lsp::init_options::wants_call_hierarchy(server_command) {
            init_request["params"]["capabilities"]["textDocument"]["callHierarchy"] =
                json!({ "dynamicRegistration": false });
        }
        // The same options `LspClient::start` sends for a server it spawns itself, so a workspace
        // behaves alike with and without the mux. Omitted, not `null`, when there are none.
        if let Some(options) =
            crate::lsp::init_options::for_workspace(server_command, workspace_root)
        {
            init_request["params"]["initializationOptions"] = options;
        }

        {
            let mut w = server_writer.lock().await;
            write_message(&mut *w, &init_request).await?;
        }

        // Read messages until we get the initialize response (id: 0), racing against
        // SIGTERM/SIGINT so a signal during startup tears down the LSP process group cleanly
        // instead of hanging until initialize finishes.
        // LSP servers often send server-to-client requests during startup
        // (workspace/configuration, client/registerCapability, window/workDoneProgress/create)
        // before the actual initialize response. We auto-respond to those.
        let init_result = loop {
            let msg = tokio::select! {
                biased;
                sig = signals.recv() => {
                    info!("mux received {sig} during LSP initialize handshake, shutting down");
                    return Ok(());
                }
                msg = read_message(&mut server_reader) => {
                    msg.context("failed to read message during initialize handshake")?
                }
            };

            // Check if this is the response to our initialize request (id: 0)
            if msg.get("id").and_then(|v| v.as_i64()) == Some(0) && msg.get("method").is_none() {
                // This is the initialize response
                break msg
                    .get("result")
                    .cloned()
                    .context("initialize response missing 'result'")?;
            }

            // Server-to-client request — auto-respond with null
            if let Some(id) = msg.get("id") {
                if msg.get("method").is_some() {
                    debug!(
                        "auto-responding to server request during init: {}",
                        msg.get("method").unwrap()
                    );
                    let response = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": null,
                    });
                    let mut w = server_writer.lock().await;
                    write_message(&mut *w, &response).await?;
                }
            }
            // Notifications (no id) — just ignore during init
        };

        info!("LSP server initialized successfully");

        // Send initialized notification
        let initialized_notif = json!({
            "jsonrpc": "2.0",
            "method": "initialized",
            "params": {}
        });
        {
            let mut w = server_writer.lock().await;
            write_message(&mut *w, &initialized_notif).await?;
        }

        // 4. Bind Unix socket
        if socket_path.exists() {
            std::fs::remove_file(socket_path).ok();
        }
        let listener = UnixListener::bind(socket_path)
            .with_context(|| format!("failed to bind socket: {}", socket_path.display()))?;
        socket_bound = true;
        // Restrict socket to the current user. Defence-in-depth on top of the
        // per-user directory: anyone with `/tmp` read access could otherwise
        // attempt to connect on older systems where the socket was created
        // world-writable before this chmod.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600));
        }

        // 5. Signal ready to parent, then drop stdout
        {
            let mut stdout = tokio::io::stdout();
            stdout.write_all(b"ready\n").await?;
            stdout.flush().await?;
        }
        // stdout is dropped here (goes out of scope)

        // Run the event loop
        let mut state = MuxState::new(init_result);
        state.last_use = lock_file.try_clone().ok();
        let state = Arc::new(Mutex::new(state));
        let ended = event_loop(
            &listener,
            &mut server_reader,
            &server_writer,
            &state,
            lock_path,
            idle_timeout_secs,
            &mut signals,
        )
        .await;
        // Hang up before the slow stop of the server. A client that is still connected sees at once
        // that its server is gone, instead of sending a request that nobody answers, and a new one
        // finds no socket. Its handle on the lock file goes too: the client tasks keep the state.
        std::fs::remove_file(socket_path).ok();
        let mut state = state.lock().await;
        state.clients.clear();
        state.last_use = None;
        ended
    }
    .await;

    // Shutdown: kill the LSP server before reclaiming its analyzer HOME so no
    // writer holds the dir, then remove any socket we bound.
    let _ = child.kill().await;
    // Kill the whole LSP process group (JVM + forks). kill_on_drop / child.kill()
    // only reap the direct child; grandchildren would orphan and squat the RocksDB
    // index. Runs on EVERY post-spawn exit path (early handshake SIGTERM/SIGINT,
    // handshake/bind error, idle timeout, server disconnect, event-loop SIGTERM/SIGINT).
    // SIGKILL of the mux itself is uncatchable and is covered by the reap-before-spawn
    // net on the next mux start.
    // killpg on an already-dead group returns ESRCH — harmless.
    if let Some(pgid) = child_pgid {
        kill_process_group(pgid).await;
    }
    if socket_bound {
        std::fs::remove_file(socket_path).ok();
    }
    // flock released when lock_file drops

    // Reclaim a codescout-provisioned kotlin-lsp analyzer HOME, if any. The
    // analyzer index escapes --system-path into <user.home>/.config/JetBrains/
    // analyzer and grows unbounded; codescout redirects user.home per-workspace
    // (JAVA_TOOL_OPTIONS=-Duser.home=<cache>/codescout/kotlin-lsp-home/<hash>)
    // and reclaims it here so the churning RocksDB store can't accumulate across
    // sessions. See docs/issues/archive/2026-06-01-kotlin-lsp-analyzer-index-unbounded-disk.md.
    reclaim_kotlin_analyzer_home(server_env);

    info!("mux process shutting down");
    result
}

/// Reclaim the codescout-provisioned kotlin-lsp analyzer HOME named in
/// `server_env` (`JAVA_TOOL_OPTIONS=-Duser.home=<dir>`), if present and guarded.
/// kotlin-lsp's analyzer index ignores `--system-path` and grows unbounded in
/// `<user.home>/.config/JetBrains/analyzer`; codescout redirects user.home into
/// a per-workspace cache dir, swept here on mux exit. See
/// `docs/issues/archive/2026-06-01-kotlin-lsp-analyzer-index-unbounded-disk.md`.
fn reclaim_kotlin_analyzer_home(server_env: &[(String, String)]) {
    let Some(home) = kotlin_home_from_env(server_env) else {
        return;
    };
    match std::fs::remove_dir_all(&home) {
        Ok(()) => info!("reclaimed kotlin-lsp analyzer home {}", home.display()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => warn!("failed to reclaim kotlin-lsp home {}: {e}", home.display()),
    }
}

/// Extract a codescout-owned kotlin-lsp HOME from `JAVA_TOOL_OPTIONS` in the
/// server env. Returns the path only if it passes the codescout-home guard
/// (so we never `remove_dir_all` a real home or arbitrary directory).
fn kotlin_home_from_env(server_env: &[(String, String)]) -> Option<std::path::PathBuf> {
    let jto = server_env
        .iter()
        .find(|(k, _)| k == "JAVA_TOOL_OPTIONS")
        .map(|(_, v)| v.as_str())?;
    // codescout appends its -Duser.home last; take the last occurrence.
    let dir = jto
        .rsplit_once("-Duser.home=")?
        .1
        .split_whitespace()
        .next()?;
    let path = std::path::PathBuf::from(dir);
    crate::lsp::servers::is_codescout_kotlin_home(&path).then_some(path)
}

/// Main event loop — accepts clients, reads from server, checks idle timeout.
async fn event_loop(
    listener: &UnixListener,
    server_reader: &mut BufReader<tokio::process::ChildStdout>,
    server_writer: &SharedWriter,
    state: &Arc<Mutex<MuxState>>,
    lock_path: &Path,
    idle_timeout_secs: u64,
    signals: &mut crate::util::signals::ShutdownSignals,
) -> Result<()> {
    let idle_timeout = std::time::Duration::from_secs(idle_timeout_secs);
    let watchdog_interval = tokio::time::Duration::from_secs(10);
    let mut watchdog_tick = tokio::time::interval(watchdog_interval);
    watchdog_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    // `read_message` is not cancel-safe: it keeps the Content-Length it parsed and the body it
    // has read in locals, so a `read_message(server_reader)` written inside the `select!` below
    // is dropped, with those bytes, whenever another arm wins mid-frame (a client connecting, a
    // watchdog tick), and the next read starts inside the frame. Pin ONE read outside the loop
    // instead and poll it by `&mut`; it is replaced only after it completes.
    // docs/issues/2026-10-18-read-message-is-not-cancel-safe-and-the-mux-event-loop-cancels-it.md
    let mut server_read = std::pin::pin!(read_message_returning_reader(&mut *server_reader));

    loop {
        tokio::select! {
            // Accept new client connections
            accept_result = listener.accept() => {
                match accept_result {
                    Ok((stream, _addr)) => {
                        let (read_half, write_half) = stream.into_split();
                        let writer: SharedWriter = Arc::new(Mutex::new(
                            Box::new(write_half) as Box<dyn AsyncWrite + Unpin + Send>,
                        ));

                        let mut st = state.lock().await;
                        let tag = st.next_tag();
                        st.clients.insert(tag.clone(), writer.clone());
                        st.idle_since = None;

                        // Send cached init info to the new client
                        let init_msg = json!({
                            "type": "init",
                            "result": st.cached_init_result,
                            "registered_capabilities": st.cached_capabilities,
                            "init_age_ms": st.init_completed_at.elapsed().as_millis() as u64,
                        });
                        drop(st);

                        let w = writer.clone();
                        let tag_clone = tag.clone();
                        tokio::spawn(async move {
                            let mut w = w.lock().await;
                            if let Err(e) = write_message(&mut *w, &init_msg).await {
                                warn!(tag = %tag_clone, "failed to send init to client: {e}");
                            }
                        });

                        // Spawn per-client reader
                        let reader = BufReader::new(read_half);
                        let sw = server_writer.clone();
                        let st_clone = state.clone();
                        tokio::spawn(client_reader_task(tag, reader, sw, st_clone));

                        info!("client connected");
                    }
                    Err(e) => {
                        warn!("failed to accept client connection: {e}");
                    }
                }
            }

            // Read messages from the LSP server. `server_read` is polled by `&mut`, so when
            // another arm wins it stays pending with its half-read frame intact (see the
            // comment where it is created).
            (reader, server_msg) = &mut server_read => {
                // Replace the completed future right away. A completed future must not be
                // polled again, so it has to be replaced before the loop can reach the `select!`
                // again; doing it first means a `continue` added to this arm later cannot skip it.
                // (A `break` below exits the loop and never polls it.)
                server_read.set(read_message_returning_reader(reader));
                match server_msg {
                    Ok(msg) => {
                        handle_server_message(msg, state, server_writer).await;
                    }
                    Err(e) => {
                        info!("LSP server disconnected: {e}");
                        break;
                    }
                }
            }

            // Idle watchdog
            _ = watchdog_tick.tick() => {
                let st = state.lock().await;
                if let Some(since) = st.idle_since {
                    if since.elapsed() >= idle_timeout {
                        info!("idle timeout reached ({idle_timeout_secs}s), shutting down");
                        break;
                    }
                }
                if super::cap::is_surplus(lock_path) {
                    info!("over the cap of servers on this machine and unused, shutting down");
                    break;
                }
            }

            // Signalled shutdown — break so `run` can killpg the LSP process group.
            sig = signals.recv() => {
                info!("mux received {sig}, exiting event loop");
                break;
            }
        }
    }

    Ok(())
}

/// Per-client reader task — reads messages from a client and forwards to the server.
async fn client_reader_task(
    tag: ClientTag,
    mut reader: BufReader<tokio::net::unix::OwnedReadHalf>,
    server_writer: SharedWriter,
    state: Arc<Mutex<MuxState>>,
) {
    while let Ok(mut msg) = read_message(&mut reader).await {
        if let Err(e) = handle_client_message(&tag, &mut msg, &server_writer, &state).await {
            warn!(tag = %tag, "error handling client message: {e}");
        }
    }

    // Client disconnected — clean up
    handle_client_disconnect(&tag, &server_writer, &state).await;
}

/// Process a message from a client before forwarding to the server.
async fn handle_client_message(
    tag: &str,
    msg: &mut Value,
    server_writer: &SharedWriter,
    state: &Arc<Mutex<MuxState>>,
) -> Result<()> {
    let method = msg.get("method").and_then(|m| m.as_str()).map(String::from);

    // The server is SHARED, and a client's session ends with its connection
    // (`handle_client_disconnect` closes its documents and starts the idle timer), so a
    // client's `shutdown`/`exit` must never reach the server: forwarded, the first client
    // to exit cleanly stopped the language server under every other one, the mux went
    // with it despite its idle timeout, and the next client paid a cold start or saw
    // `Mux connection lost`. The client is answered here, as the server would have.
    // docs/issues/2026-10-17-symbols-name-lookup-on-kotlin-lsp-says-0-matches-for-a-symbol-that-exists.md
    match method.as_deref() {
        Some("shutdown") => {
            if let Some(id) = msg.get("id").cloned() {
                let reply = json!({"jsonrpc": "2.0", "id": id, "result": null});
                let writer = state.lock().await.clients.get(tag).cloned();
                if let Some(writer) = writer {
                    let mut w = writer.lock().await;
                    write_message(&mut *w, &reply).await?;
                }
            }
            return Ok(());
        }
        Some("exit") => return Ok(()),
        _ => {}
    }

    // Tag the id only on REQUESTS (has both id and method) so responses can
    // route back to this client via untag_response_id. Client-to-server
    // RESPONSES (has id, no method) — e.g. auto-responses to server-initiated
    // workspace/applyEdit — must forward the id UNCHANGED so the server can
    // match it to its pending request. Tagging those caused rust-analyzer to
    // panic with "received response for unknown request".
    if method.is_some() {
        if let Some(id) = msg.get("id") {
            let tagged = protocol::tag_request_id(id, tag);
            msg["id"] = tagged;
        }
    }

    // A cancel names a request by the id the CLIENT chose, but the server only knows the
    // tagged id this mux gave it. Tag `params.id` the same way, or the cancel matches nothing.
    if method.as_deref() == Some("$/cancelRequest") {
        if let Some(id) = msg.get("params").and_then(|p| p.get("id")).cloned() {
            msg["params"]["id"] = protocol::tag_request_id(&id, tag);
        }
    }

    // Handle document synchronization
    if let Some(ref method) = method {
        let mut st = state.lock().await;
        if let Some(lock_file) = &st.last_use {
            let _ = lock_file.set_modified(std::time::SystemTime::now());
        }
        match method.as_str() {
            "textDocument/didOpen" => {
                if let Some(uri) = extract_text_document_uri(msg) {
                    let forward = st.doc_state.open(&uri, tag);
                    if !forward {
                        debug!(tag = %tag, uri = %uri, "didOpen suppressed (already open)");
                        return Ok(());
                    }
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = extract_text_document_uri(msg) {
                    let forward = st.doc_state.close(&uri, tag);
                    if !forward {
                        debug!(tag = %tag, uri = %uri, "didClose suppressed (other clients still have it open)");
                        return Ok(());
                    }
                }
            }
            "textDocument/didChange" => {
                if let Some(uri) = extract_text_document_uri(msg) {
                    let version = st.doc_state.next_version(&uri);
                    // Rewrite version in the message
                    if let Some(td) = msg
                        .get_mut("params")
                        .and_then(|p| p.get_mut("textDocument"))
                    {
                        td["version"] = json!(version);
                    }
                }
            }
            "textDocument/rename" => {
                st.edit_lock_owner = Some(tag.to_string());
            }
            _ => {}
        }
    }

    // Forward to server
    let mut w = server_writer.lock().await;
    write_message(&mut *w, msg).await?;
    Ok(())
}

/// Process a message from the LSP server and route to the correct client(s).
async fn handle_server_message(
    mut msg: Value,
    state: &Arc<Mutex<MuxState>>,
    server_writer: &SharedWriter,
) {
    let has_id = msg.get("id").is_some();
    let has_method = msg.get("method").and_then(|m| m.as_str()).is_some();

    if has_id && !has_method {
        // Response to a client request
        handle_server_response(&mut msg, state, server_writer).await;
    } else if has_id && has_method {
        // Server-to-client request
        handle_server_request(&msg, state, server_writer).await;
    } else if has_method {
        // Server notification — broadcast to all clients
        broadcast_to_clients(&msg, state, server_writer).await;
    } else {
        // Neither id nor method: not a valid JSON-RPC message. Silent drop
        // used to hide misbehaving servers — log so it shows up in telemetry.
        tracing::debug!(
            ?msg,
            "mux: dropping server message with no id and no method"
        );
    }
}

/// Send a message to a client from the event loop, and hang up on a client that does not take it.
///
/// The event loop serves every client, the watchdog and the signals, so one client that stopped
/// reading (a stopped process, for example) must not hold it. The frame may be half written then,
/// so the connection is of no more use: the client sees its end and connects again.
async fn send_to_client(
    tag: &str,
    writer: SharedWriter,
    msg: &Value,
    state: &Arc<Mutex<MuxState>>,
    server_writer: &SharedWriter,
) -> Result<()> {
    let sent = tokio::time::timeout(CLIENT_WRITE_TIMEOUT, async {
        write_message(&mut *writer.lock().await, msg).await
    })
    .await;
    match sent {
        Ok(sent) => sent,
        Err(_) => {
            send_to_server_later(server_writer, release_client(tag, state).await);
            anyhow::bail!("the client did not read for {CLIENT_WRITE_TIMEOUT:?}, hung up on it")
        }
    }
}

/// Send messages to the server from the event loop, in order, without waiting for them.
///
/// The server may read its stdin only after the mux read its stdout, which the event loop does. So
/// an event loop that waits here, behind the large document of a client, can wait for ever.
fn send_to_server_later(server_writer: &SharedWriter, msgs: Vec<Value>) {
    let server_writer = server_writer.clone();
    tokio::spawn(async move {
        let mut w = server_writer.lock().await;
        for msg in msgs {
            if let Err(e) = write_message(&mut *w, &msg).await {
                error!("failed to send a message of the mux to the server: {e}");
            }
        }
    });
}

/// Route a server response back to the originating client.
async fn handle_server_response(
    msg: &mut Value,
    state: &Arc<Mutex<MuxState>>,
    server_writer: &SharedWriter,
) {
    let id = match msg.get("id") {
        Some(id) => id.clone(),
        None => return,
    };

    let (tag, original_id) = match protocol::untag_response_id(&id) {
        Some(pair) => pair,
        None => {
            debug!("server response with untagged id: {id}");
            return;
        }
    };

    // Restore original ID
    msg["id"] = original_id;

    // Check if this completes a rename operation
    {
        let mut st = state.lock().await;
        if st.edit_lock_owner.as_deref() == Some(&tag) {
            // Clear edit lock on rename response
            st.edit_lock_owner = None;
        }
    }

    // Send to the tagged client
    let writer = {
        let st = state.lock().await;
        st.clients.get(&tag).cloned()
    };

    if let Some(writer) = writer {
        if let Err(e) = send_to_client(&tag, writer, msg, state, server_writer).await {
            warn!(tag = %tag, "failed to send response to client: {e}");
        }
    } else {
        debug!(tag = %tag, "response for disconnected client, dropping");
    }
}

/// Extract the LSP registration ids carried by a `client/registerCapability` message.
fn registration_ids(msg: &Value) -> Vec<String> {
    msg.get("params")
        .and_then(|p| p.get("registrations"))
        .and_then(|r| r.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|r| r.get("id").and_then(Value::as_str).map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Insert a `client/registerCapability` message into the replay cache, superseding any
/// cached entry whose registration ids are all present in `msg`. LSP re-registration
/// replaces a prior registration of the same id, so the previous append-only cache grew
/// without bound on every re-registration
/// (docs/issues/archive/2026-06-23-mux-cached-capabilities-unbounded.md).
fn cache_registration(cache: &mut Vec<Value>, msg: &Value) {
    let new_ids: std::collections::HashSet<String> = registration_ids(msg).into_iter().collect();
    if !new_ids.is_empty() {
        // Drop a cached message only when every registration it carries is superseded by
        // `msg`; keep it if it still holds at least one live (non-superseded) id.
        cache.retain(|cached| {
            registration_ids(cached)
                .iter()
                .any(|id| !new_ids.contains(id))
        });
    }
    cache.push(msg.clone());
}

/// Handle a server-to-client request (e.g. workspace/applyEdit, client/registerCapability).
async fn handle_server_request(
    msg: &Value,
    state: &Arc<Mutex<MuxState>>,
    server_writer: &SharedWriter,
) {
    let method = msg
        .get("method")
        .and_then(|m| m.as_str())
        .unwrap_or_default();
    let id = msg.get("id").cloned().unwrap_or(Value::Null);

    match method {
        "workspace/applyEdit" => {
            // Route to the edit lock owner
            let owner = {
                let st = state.lock().await;
                st.edit_lock_owner
                    .as_ref()
                    .and_then(|tag| Some((tag.clone(), st.clients.get(tag)?.clone())))
            };

            if let Some((tag, writer)) = owner {
                if let Err(e) = send_to_client(&tag, writer, msg, state, server_writer).await {
                    warn!("failed to forward applyEdit to client: {e}");
                    // Auto-respond with failure
                    send_auto_response(&id, server_writer, false);
                }
            } else {
                // No edit lock owner — auto-respond with success
                send_auto_response(&id, server_writer, true);
            }
        }
        "client/registerCapability" => {
            // Cache the capability so new clients get it in their init message.
            // Do NOT broadcast: broadcast would make connected clients auto-respond
            // via dispatch_lsp_message, producing a duplicate response with the
            // server's original id, which crashes rust-analyzer with
            // "received response for unknown request".
            {
                let mut st = state.lock().await;
                cache_registration(&mut st.cached_capabilities, msg);
            }
            // Auto-respond with null — `client/registerCapability` spec response is void.
            let response = json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": null,
            });
            send_to_server_later(server_writer, vec![response]);
        }
        _ => {
            // Unknown server request — auto-respond with null
            let response = json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": null
            });
            send_to_server_later(server_writer, vec![response]);
        }
    }
}

/// Send a simple response back to the server for a server-initiated request.
fn send_auto_response(id: &Value, server_writer: &SharedWriter, success: bool) {
    let result = if success {
        json!({ "applied": true })
    } else {
        json!({ "applied": false })
    };
    let response = json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    });
    send_to_server_later(server_writer, vec![response]);
}

/// Broadcast a message to all connected clients.
async fn broadcast_to_clients(
    msg: &Value,
    state: &Arc<Mutex<MuxState>>,
    server_writer: &SharedWriter,
) {
    let writers: Vec<(ClientTag, SharedWriter)> = {
        let st = state.lock().await;
        st.clients
            .iter()
            .map(|(tag, w)| (tag.clone(), w.clone()))
            .collect()
    };

    for (tag, writer) in writers {
        if let Err(e) = send_to_client(&tag, writer, msg, state, server_writer).await {
            debug!(tag = %tag, "failed to broadcast to client: {e}");
        }
    }
}

/// Clean up after a client disconnects.
async fn handle_client_disconnect(
    tag: &str,
    server_writer: &SharedWriter,
    state: &Arc<Mutex<MuxState>>,
) {
    for close_msg in release_client(tag, state).await {
        let mut w = server_writer.lock().await;
        if let Err(e) = write_message(&mut *w, &close_msg).await {
            warn!("failed to send didClose to server: {e}");
        }
    }
}

/// Take a client out of the state. Returns the `didClose` messages for the documents that no other
/// client has open, which the caller sends to the server.
async fn release_client(tag: &str, state: &Arc<Mutex<MuxState>>) -> Vec<Value> {
    info!(tag = %tag, "client disconnected");

    let uris_to_close = {
        let mut st = state.lock().await;
        st.clients.remove(tag);

        // Clear edit lock if this client held it
        if st.edit_lock_owner.as_deref() == Some(tag) {
            st.edit_lock_owner = None;
        }

        let uris = st.doc_state.disconnect(tag);

        // Set idle timer if no clients remain
        if st.clients.is_empty() {
            st.idle_since = Some(Instant::now());
            info!("no clients connected, starting idle timer");
        }

        uris
    };

    uris_to_close
        .into_iter()
        .map(|uri| {
            json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didClose",
                "params": {
                    "textDocument": { "uri": uri }
                }
            })
        })
        .collect()
}

/// Extract the text document URI from a notification's params.
fn extract_text_document_uri(msg: &Value) -> Option<String> {
    msg.get("params")?
        .get("textDocument")?
        .get("uri")?
        .as_str()
        .map(String::from)
}

/// Periodically samples RSS+swap for the LSP server process and **kills the LSP
/// process group** when it balloons, to bound native (off-heap) memory growth the
/// JVM `-Xmx` heap cap does not constrain
/// (docs/issues/archive/2026-06-19-kotlin-lsp-uncapped-jvm-heap.md, Fix 2). Logs warn at
/// 4 GiB and error at 8 GiB. Kills when rss+swap crosses an absolute ceiling
/// (`CODESCOUT_LSP_KILL_RSS_CEIL_MB`, default 24 GiB) or when host `MemAvailable`
/// falls below a floor (`CODESCOUT_LSP_KILL_AVAIL_FLOOR_MB`, default 15 GiB) while
/// this process is itself large (>= 8 GiB). Set `CODESCOUT_LSP_MEM_KILL_DISABLE=1`
/// to log only. Exits when the process dies.
async fn watch_memory(pid: u32, memkill_marker: std::path::PathBuf) {
    let thresholds = MemThresholds::from_env();

    let mut ticker = tokio::time::interval(std::time::Duration::from_secs(60));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        ticker.tick().await;
        let Some((rss_kb, swap_kb)) = read_proc_memory(pid) else {
            break;
        };
        let avail_kb = read_meminfo_kb("MemAvailable:");
        let total_kb = rss_kb + swap_kb;
        let rss_gib = rss_kb as f64 / (1024.0 * 1024.0);
        let swap_gib = swap_kb as f64 / (1024.0 * 1024.0);
        let total_gib = total_kb as f64 / (1024.0 * 1024.0);
        match classify_memory(rss_kb, swap_kb, avail_kb, &thresholds) {
            MemAction::Kill(reason) => {
                let avail_gib = avail_kb
                    .map(|a| a as f64 / (1024.0 * 1024.0))
                    .unwrap_or(f64::NAN);
                error!(
                    target: "mux::memory",
                    "LSP server memory watchdog KILLING process group (pid={} reason={}): {:.1} GiB total (rss={:.1} GiB swap={:.1} GiB avail={:.1} GiB)",
                    pid, reason, total_gib, rss_gib, swap_gib, avail_gib
                );
                // Leave a breadcrumb the manager can find AFTER this process is gone.
                // Written before the kill: killing the group can take this mux down
                // with it, and a marker that only lands on the happy path is a marker
                // that never lands on the path that matters.
                if let Err(e) = std::fs::write(&memkill_marker, reason) {
                    warn!(
                        target: "mux::memory",
                        "could not record mem-kill marker at {}: {e}", memkill_marker.display()
                    );
                }
                // PGID == PID (child spawned with process_group(0)).
                kill_process_group(pid as libc::pid_t).await;
                break;
            }
            MemAction::Error => {
                error!(
                    target: "mux::memory",
                    "LSP server memory CRITICAL (pid={}): {:.1} GiB total (rss={:.1} GiB swap={:.1} GiB)",
                    pid, total_gib, rss_gib, swap_gib
                );
            }
            MemAction::Warn => {
                warn!(
                    target: "mux::memory",
                    "LSP server memory high (pid={}): {:.1} GiB total (rss={:.1} GiB swap={:.1} GiB)",
                    pid, total_gib, rss_gib, swap_gib
                );
            }
            MemAction::Ok => {
                debug!(
                    target: "mux::memory",
                    "LSP server memory (pid={}): rss={:.1} GiB swap={:.1} GiB",
                    pid, rss_gib, swap_gib
                );
            }
        }
    }
}

/// SIGTERM the process group, wait 500ms, then SIGKILL. `killpg` on an
/// already-dead group returns ESRCH — harmless. The pgid was created with
/// `process_group(0)` (PGID == child PID), so signalling the group reaps the JVM
/// *and* its kotlin-lsp forks. Shared by `run`'s shutdown path and the memory
/// watchdog.
async fn kill_process_group(pgid: libc::pid_t) {
    // SAFETY: pgid was created with process_group(0); signalling our own group is safe.
    unsafe {
        libc::killpg(pgid, libc::SIGTERM);
    }
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    unsafe {
        libc::killpg(pgid, libc::SIGKILL);
    }
}

/// Reads one field of `/proc/meminfo` in KiB, `"MemAvailable:"` for example. Returns `None` if it
/// cannot be read or parsed. Mirrors `hardware::probe_ram`'s line-scan idiom.
#[cfg(target_os = "linux")]
pub(super) fn read_meminfo_kb(field: &str) -> Option<u64> {
    let content = std::fs::read_to_string("/proc/meminfo").ok()?;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix(field) {
            return rest.split_whitespace().next().and_then(|v| v.parse().ok());
        }
    }
    None
}

#[cfg(not(target_os = "linux"))]
pub(super) fn read_meminfo_kb(_field: &str) -> Option<u64> {
    None
}

/// Watchdog thresholds, resolved once at watcher start. Log thresholds are fixed;
/// kill thresholds are env-tunable (in MB), mirroring the `CODESCOUT_INDEX_FLUSH_BATCH`
/// override precedent — no CLI plumbing through main.rs/manager.rs.
#[derive(Clone, Copy, Debug)]
struct MemThresholds {
    warn_kb: u64,
    error_kb: u64,
    /// Absolute per-process (rss+swap) ceiling — kill regardless of host state.
    kill_rss_ceil_kb: u64,
    /// Host `MemAvailable` floor — kill a large process when the host drops below this.
    kill_avail_floor_kb: u64,
    /// When false, the watchdog only logs and never kills.
    kill_enabled: bool,
}

impl MemThresholds {
    fn from_env() -> Self {
        const WARN_KB: u64 = 4 * 1024 * 1024; // 4 GiB
        const ERROR_KB: u64 = 8 * 1024 * 1024; // 8 GiB
        const DEFAULT_KILL_RSS_CEIL_MB: u64 = 24 * 1024; // 24 GiB
        const DEFAULT_KILL_AVAIL_FLOOR_MB: u64 = 15 * 1024; // 15 GiB

        let mb_to_kb = |key: &str, default_mb: u64| -> u64 {
            std::env::var(key)
                .ok()
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|&n| n > 0)
                .unwrap_or(default_mb)
                .saturating_mul(1024)
        };
        let kill_enabled = !matches!(
            std::env::var("CODESCOUT_LSP_MEM_KILL_DISABLE")
                .ok()
                .as_deref(),
            Some("1") | Some("true")
        );
        Self {
            warn_kb: WARN_KB,
            error_kb: ERROR_KB,
            kill_rss_ceil_kb: mb_to_kb("CODESCOUT_LSP_KILL_RSS_CEIL_MB", DEFAULT_KILL_RSS_CEIL_MB),
            kill_avail_floor_kb: mb_to_kb(
                "CODESCOUT_LSP_KILL_AVAIL_FLOOR_MB",
                DEFAULT_KILL_AVAIL_FLOOR_MB,
            ),
            kill_enabled,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MemAction {
    Ok,
    Warn,
    Error,
    /// Kill the LSP process group; the reason is for logs/metrics.
    Kill(&'static str),
}

/// Pure decision: given a process's rss+swap and (optionally) host `MemAvailable`,
/// decide whether to log or kill. No I/O — unit-testable in isolation.
///
/// Two kill arms:
/// - **rss_ceiling**: rss+swap crosses an absolute ceiling — a single LSP this large
///   is pathological regardless of host RAM (the "35 GB for a fixture" case, which on
///   a big box never depresses host `MemAvailable`).
/// - **host_pressure**: host `MemAvailable` is below the floor *and* this process is
///   itself large (>= error threshold) — protects the host from a global OOM while
///   sparing an innocent small LSP when the pressure came from elsewhere.
fn classify_memory(
    rss_kb: u64,
    swap_kb: u64,
    avail_kb: Option<u64>,
    th: &MemThresholds,
) -> MemAction {
    let total_kb = rss_kb.saturating_add(swap_kb);
    if th.kill_enabled {
        if total_kb >= th.kill_rss_ceil_kb {
            return MemAction::Kill("rss_ceiling");
        }
        if let Some(avail) = avail_kb {
            if avail < th.kill_avail_floor_kb && total_kb >= th.error_kb {
                return MemAction::Kill("host_pressure");
            }
        }
    }
    if total_kb >= th.error_kb {
        MemAction::Error
    } else if total_kb >= th.warn_kb {
        MemAction::Warn
    } else {
        MemAction::Ok
    }
}

/// Reads VmRSS and VmSwap from `/proc/{pid}/status`. Returns `None` if the process is gone.
#[cfg(target_os = "linux")]
fn read_proc_memory(pid: u32) -> Option<(u64, u64)> {
    let content = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let mut rss_kb = None;
    let mut swap_kb = None;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            rss_kb = rest.split_whitespace().next().and_then(|v| v.parse().ok());
        } else if let Some(rest) = line.strip_prefix("VmSwap:") {
            swap_kb = rest.split_whitespace().next().and_then(|v| v.parse().ok());
        }
        if rss_kb.is_some() && swap_kb.is_some() {
            break;
        }
    }
    Some((rss_kb?, swap_kb.unwrap_or(0)))
}

#[cfg(not(target_os = "linux"))]
fn read_proc_memory(_pid: u32) -> Option<(u64, u64)> {
    None
}

#[cfg(test)]
mod kotlin_home_tests {
    use super::*;

    #[test]
    fn kotlin_home_from_env_extracts_guarded_home() {
        let home = crate::lsp::servers::kotlin_analyzer_home("abc123");
        let env = vec![
            ("GRADLE_USER_HOME".to_string(), "/tmp/g".to_string()),
            (
                "JAVA_TOOL_OPTIONS".to_string(),
                format!("-Duser.home={}", home.display()),
            ),
        ];
        assert_eq!(kotlin_home_from_env(&env), Some(home));
    }

    #[test]
    fn kotlin_home_from_env_takes_last_user_home() {
        // codescout appends its -Duser.home last; an earlier (foreign) one is
        // ignored because rsplit takes the final occurrence.
        let home = crate::lsp::servers::kotlin_analyzer_home("ws9");
        let env = vec![(
            "JAVA_TOOL_OPTIONS".to_string(),
            format!(
                "-Xmx2g -Duser.home=/home/real -Duser.home={}",
                home.display()
            ),
        )];
        assert_eq!(kotlin_home_from_env(&env), Some(home));
    }

    #[test]
    fn kotlin_home_from_env_rejects_foreign_and_absent() {
        // A foreign user.home (a real home) must be rejected by the guard.
        let env = vec![(
            "JAVA_TOOL_OPTIONS".to_string(),
            "-Duser.home=/home/victim".to_string(),
        )];
        assert_eq!(kotlin_home_from_env(&env), None);
        // No JAVA_TOOL_OPTIONS at all.
        let env2 = vec![("GRADLE_USER_HOME".to_string(), "/tmp/g".to_string())];
        assert_eq!(kotlin_home_from_env(&env2), None);
    }
}

/// Tests for the process-group reaping mechanism that `run`'s shutdown relies on (leak S2).
///
/// HONESTY NOTE: these exercise the *OS primitive* the fix is built on —
/// `process_group(0)` (own group, PGID == child PID) plus `killpg`, which is exactly
/// how `run` spawns the LSP child and tears down the group on signalled exit. They do
/// NOT spin up a real mux + LSP handshake + Unix socket: faking an LSP that completes
/// the framed `initialize` handshake AND forks a trackable grandchild was judged too
/// heavy to write honestly (see Task 3 report). The end-to-end JVM-orphan path is
/// verified manually via `/mcp` (Step 5). A direct SIGKILL-of-the-mux test is
/// impossible (SIGKILL is uncatchable) and is covered by Task 2's reap-before-spawn.
#[cfg(all(test, unix))]
mod process_group_reaping_tests {
    use tokio::process::Command;

    /// `kill(pid, 0)` probes existence without sending a signal: 0 = alive,
    /// ESRCH = gone. (EPERM would also mean "exists"; not reachable here since we
    /// only probe our own descendants.)
    fn pid_alive(pid: libc::pid_t) -> bool {
        unsafe { libc::kill(pid, 0) == 0 }
    }

    /// The fix's core claim: a child spawned with `process_group(0)` that forks a
    /// grandchild puts the grandchild in the SAME group, so a single `killpg` on the
    /// group PGID reaps BOTH — which is why `run`'s shutdown kills the JVM *and* its
    /// kotlin-lsp forks, not just the direct child.
    #[tokio::test]
    async fn killpg_reaps_grandchild_in_child_process_group() {
        // Child shell forks a grandchild that sleeps 60s, prints the grandchild PID,
        // then waits — so both child and grandchild are alive and in the new group.
        let mut child = Command::new("sh")
            .arg("-c")
            .arg("sleep 60 & echo $! ; wait")
            .stdout(std::process::Stdio::piped())
            .process_group(0) // same wiring as run()'s LSP child
            .kill_on_drop(true)
            .spawn()
            .expect("spawn group leader");

        let pgid = child.id().expect("child has a pid") as libc::pid_t;

        // Read the grandchild PID the shell printed (one bounded line).
        use tokio::io::AsyncReadExt as _;
        let mut stdout = child.stdout.take().expect("child stdout");
        let grandchild_pid = {
            let mut buf = Vec::new();
            // Bound the wait so a hung shell can't hang the test.
            let read = tokio::time::timeout(std::time::Duration::from_secs(5), async {
                let mut byte = [0u8; 1];
                loop {
                    let n = stdout.read(&mut byte).await.expect("read stdout");
                    if n == 0 || byte[0] == b'\n' {
                        break;
                    }
                    buf.push(byte[0]);
                }
            })
            .await;
            read.expect("timed out reading grandchild pid");
            String::from_utf8(buf)
                .expect("utf8 pid")
                .trim()
                .parse::<libc::pid_t>()
                .expect("parse grandchild pid")
        };

        assert!(
            pid_alive(grandchild_pid),
            "grandchild should be alive before killpg"
        );

        // The exact teardown run() performs on signalled exit.
        unsafe {
            libc::killpg(pgid, libc::SIGTERM);
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        unsafe {
            libc::killpg(pgid, libc::SIGKILL);
        }
        // Reap the direct child so it is not left a zombie.
        let _ = child.wait().await;

        // Give the kernel a moment to tear the grandchild down.
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert!(
            !pid_alive(grandchild_pid),
            "grandchild (pid {grandchild_pid}) should be reaped by killpg on the group; \
             it orphaned instead — process_group(0) wiring is broken"
        );
    }

    /// `killpg` on an already-dead group is harmless (returns ESRCH), so the shutdown
    /// path is safe to run on every event_loop exit even if the child died on its own.
    #[tokio::test]
    async fn killpg_on_dead_group_is_harmless() {
        let mut child = Command::new("sh")
            .arg("-c")
            .arg("exit 0")
            .process_group(0)
            .kill_on_drop(true)
            .spawn()
            .expect("spawn short-lived child");
        let pgid = child.id().expect("child has a pid") as libc::pid_t;
        let _ = child.wait().await; // child exits immediately

        // Signalling the now-empty group must not panic / must be tolerated.
        unsafe {
            libc::killpg(pgid, libc::SIGTERM);
            libc::killpg(pgid, libc::SIGKILL);
        }
        // No assertion on errno — the contract is "does not blow up". ESRCH is expected.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg(id: &str, method: &str) -> Value {
        json!({
            "jsonrpc": "2.0",
            "method": "client/registerCapability",
            "params": { "registrations": [ { "id": id, "method": method } ] }
        })
    }

    #[test]
    fn cache_registration_dedups_repeated_identical_registrations() {
        let msg = reg("reg-1", "textDocument/didChange");
        let mut cache = Vec::new();
        for _ in 0..100 {
            cache_registration(&mut cache, &msg);
        }
        assert_eq!(
            cache.len(),
            1,
            "identical re-registration must not grow the replay cache"
        );
    }

    /// The mux sends its OWN `initialize`, a JSON literal and not `LspClient::initialize`, so the
    /// nested-worktree exclusion has to be in that literal too. Without it a workspace would scan
    /// its worktrees through the mux and not without it. The fake server records what it received.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_mux_handshake_excludes_nested_worktrees_for_rust_analyzer() {
        let server = crate::lsp::init_options::test_support::fake_server("rust-analyzer");
        let socket = server._dir.path().join("mux.sock");
        let lock = server._dir.path().join("mux.lock");
        let (workspace, command, args) = (
            server.workspace.clone(),
            server.command.to_string_lossy().into_owned(),
            server.args.clone(),
        );
        let mux =
            tokio::spawn(
                async move { run(&socket, &lock, &workspace, 60, &command, &args, &[]).await },
            );

        // The handshake is the first thing the mux does after spawning the server.
        let params = tokio::time::timeout(std::time::Duration::from_secs(20), async {
            loop {
                if let Some(params) = server.recorded_params() {
                    return params;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("the mux sent no initialize to the fake server within 20 s");
        // Dropping the future drops the child (`kill_on_drop`).
        mux.abort();

        assert_eq!(
            params["initializationOptions"],
            json!({"files": {"excludeDirs": [".worktrees"]}}),
            "the mux's initialize params were: {params}"
        );
        assert_eq!(
            params["capabilities"]["window"]["workDoneProgress"],
            json!(true),
            "the mux's initialize params were: {params}"
        );
    }

    /// A connecting client receives `init_age_ms` in the mux's `init` message, and a later
    /// connection sees a larger age — so socket clients can anchor their cold-start window to
    /// the server's real age rather than their own connect time.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_mux_init_message_reports_init_age_ms_to_connecting_clients() {
        let server = crate::lsp::init_options::test_support::fake_server("rust-analyzer");
        let socket = server._dir.path().join("mux-age.sock");
        let lock = server._dir.path().join("mux-age.lock");
        let (workspace, command, args) = (
            server.workspace.clone(),
            server.command.to_string_lossy().into_owned(),
            server.args.clone(),
        );
        let socket_for_mux = socket.clone();
        let mux = tokio::spawn(async move {
            run(&socket_for_mux, &lock, &workspace, 60, &command, &args, &[]).await
        });

        let read_init_age = |sock: std::path::PathBuf| async move {
            let stream = tokio::time::timeout(std::time::Duration::from_secs(20), async {
                loop {
                    match tokio::net::UnixStream::connect(&sock).await {
                        Ok(s) => return s,
                        Err(_) => tokio::time::sleep(std::time::Duration::from_millis(25)).await,
                    }
                }
            })
            .await
            .expect("mux socket should accept within 20 s");
            let mut reader = BufReader::new(stream);
            let msg =
                tokio::time::timeout(std::time::Duration::from_secs(5), read_message(&mut reader))
                    .await
                    .expect("mux must send init message promptly")
                    .expect("init message must parse");
            msg.get("init_age_ms")
                .and_then(|v| v.as_u64())
                .expect("mux init message must include numeric init_age_ms")
        };

        let first_age = read_init_age(socket.clone()).await;
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
        let second_age = read_init_age(socket.clone()).await;
        mux.abort();

        assert!(
            second_age >= first_age + 25,
            "second connect must observe elapsed server age: first={first_age}ms, second={second_age}ms"
        );
    }

    /// A flock held for a moment (a client's probe) is waited out: the lock is released 300 ms
    /// after the attempt starts, and the attempt must get it, not fail on its first try. The
    /// elapsed floor proves the first try was refused (the release comes after it by 300 ms);
    /// the 20 s outer bound only keeps a regression from hanging the test.
    #[tokio::test]
    async fn a_mux_start_waits_out_a_lock_held_for_a_moment() {
        let dir = tempfile::tempdir().unwrap();
        let lock = dir.path().join("mux.lock");
        let holder = std::fs::File::create(&lock).unwrap();
        holder.try_lock_exclusive().unwrap();
        let release = tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            drop(holder);
        });

        let started = Instant::now();
        let got = tokio::time::timeout(std::time::Duration::from_secs(20), acquire_mux_lock(&lock))
            .await
            .expect("must not hang");
        release.await.unwrap();
        assert!(got.is_ok(), "a lock released within the grace is acquired");
        assert!(
            started.elapsed() >= std::time::Duration::from_millis(300)
                && started.elapsed() < std::time::Duration::from_secs(3),
            "acquired after the release and without a long pause, took {:?}",
            started.elapsed()
        );
    }

    /// The lock constants by literals (review F4: `MUX_LOCK_GRACE` 1 s to 3 s survived, because
    /// the tests above quote the constant).
    #[test]
    fn the_mux_lock_constants_have_the_values_the_docs_quote() {
        assert_eq!(MUX_LOCK_GRACE, std::time::Duration::from_secs(1));
        assert_eq!(MUX_LOCK_POLL, std::time::Duration::from_millis(10));
    }

    /// The wiring: `run` itself takes its lock through the grace, so a mux that starts while a
    /// client's probe holds the lock gets as far as spawning its server (which does not exist
    /// here, so that is the failure asserted) instead of exiting "another mux instance holds the
    /// lock". The lock is released 300 ms after `run` starts, so the first try is refused.
    #[tokio::test]
    async fn run_takes_its_lock_through_the_grace() {
        let dir = tempfile::tempdir().unwrap();
        let lock = dir.path().join("mux.lock");
        let sock = dir.path().join("mux.sock");
        let holder = std::fs::File::create(&lock).unwrap();
        holder.try_lock_exclusive().unwrap();
        let release = tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            drop(holder);
        });

        let err = tokio::time::timeout(
            std::time::Duration::from_secs(20),
            run(
                &sock,
                &lock,
                dir.path(),
                1,
                "/nonexistent/codescout-test-lsp-server",
                &[],
                &[],
            ),
        )
        .await
        .expect("must not hang")
        .expect_err("there is no server to spawn");
        release.await.unwrap();
        assert!(
            format!("{err:#}").contains("failed to spawn LSP server"),
            "the lock was taken and the next step failed, got: {err:#}"
        );
    }

    /// A lock that stays held is another mux's: the attempt gives up after the grace (1 s) with
    /// the error `run` reports, and does not give up before it. Bounds: at least the grace, under
    /// 4 s.
    #[tokio::test]
    async fn a_mux_start_gives_up_on_a_lock_that_stays_held_after_the_grace() {
        let dir = tempfile::tempdir().unwrap();
        let lock = dir.path().join("mux.lock");
        let holder = std::fs::File::create(&lock).unwrap();
        holder.try_lock_exclusive().unwrap();

        let started = Instant::now();
        let err = tokio::time::timeout(std::time::Duration::from_secs(20), acquire_mux_lock(&lock))
            .await
            .expect("must not hang")
            .expect_err("a live holder keeps the lock");
        let took = started.elapsed();
        drop(holder);
        assert!(
            format!("{err:#}").contains("another mux instance holds the lock"),
            "got: {err:#}"
        );
        assert!(
            took >= MUX_LOCK_GRACE && took < MUX_LOCK_GRACE + std::time::Duration::from_secs(3),
            "gave up after {took:?}, the grace is {MUX_LOCK_GRACE:?}"
        );
    }

    /// The loser of the lock must leave the holder's record alone. `run` writes its PID into the
    /// lock file "for diagnostics" so a person can name the live mux, but `acquire_mux_lock` used
    /// to open with `File::create`, which truncates, BEFORE it tried the flock: a second start that
    /// then gave up had already emptied the file the holder wrote. The flock is advisory and does
    /// not stop a truncating open.
    /// `docs/issues/archive/2026-10-18-mux-lock-file-truncated-before-its-flock-is-tried.md`
    #[tokio::test]
    async fn a_mux_start_that_loses_the_lock_leaves_the_holders_pid_line_alone() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let lock = dir.path().join("mux.lock");
        // The holder takes the flock WITHOUT truncating, as the real one does, and writes its PID.
        let mut holder = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock)
            .unwrap();
        holder.try_lock_exclusive().unwrap();
        holder.write_all(b"12345\n").unwrap();
        holder.flush().unwrap();

        let err = acquire_mux_lock(&lock)
            .await
            .expect_err("a live holder keeps the lock");
        assert!(
            format!("{err:#}").contains("another mux instance holds the lock"),
            "got: {err:#}"
        );
        assert_eq!(
            std::fs::read_to_string(&lock).unwrap(),
            "12345\n",
            "the refused start must not have touched the holder's PID line"
        );
        drop(holder);
    }

    /// The other half of the same change: truncation moves to AFTER the flock, it does not go
    /// away. A winner that wrote its PID over an older, longer record without emptying it first
    /// would leave the tail of the old one behind, so the file would name two PIDs.
    #[tokio::test]
    async fn a_mux_start_that_wins_the_lock_leaves_exactly_its_own_pid() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let lock = dir.path().join("mux.lock");
        std::fs::write(&lock, "99999999\nstale, longer than the new pid\n").unwrap();

        let won = acquire_mux_lock(&lock)
            .await
            .expect("nobody holds the lock");
        writeln!(&won, "{}", std::process::id()).unwrap();
        assert_eq!(
            std::fs::read_to_string(&lock).unwrap(),
            format!("{}\n", std::process::id())
        );
    }

    /// Two in-memory pipes standing in for the server's stdin and one connected client's socket,
    /// and a mux state holding that client as tag `a`.
    struct ClientHarness {
        server_writer: SharedWriter,
        server_rx: tokio::io::DuplexStream,
        state: Arc<Mutex<MuxState>>,
        client_rx: tokio::io::DuplexStream,
    }

    fn client_harness() -> ClientHarness {
        let (server_tx, server_rx) = tokio::io::duplex(64 * 1024);
        let (client_tx, client_rx) = tokio::io::duplex(64 * 1024);
        let server_writer: SharedWriter = Arc::new(Mutex::new(Box::new(server_tx)));
        let client_writer: SharedWriter = Arc::new(Mutex::new(Box::new(client_tx)));
        let mut st = MuxState::new(json!({}));
        st.clients.insert("a".to_string(), client_writer);
        ClientHarness {
            server_writer,
            server_rx,
            state: Arc::new(Mutex::new(st)),
            client_rx,
        }
    }

    impl ClientHarness {
        /// Everything the mux wrote to the server and to the client so far, as raw bytes.
        /// Both writers are dropped first, so each pipe ends and the read returns.
        async fn finish(self) -> (Vec<u8>, Vec<u8>) {
            use tokio::io::AsyncReadExt;
            let ClientHarness {
                server_writer,
                mut server_rx,
                state,
                mut client_rx,
            } = self;
            drop(server_writer);
            state.lock().await.clients.clear();
            let (mut to_server, mut to_client) = (Vec::new(), Vec::new());
            server_rx.read_to_end(&mut to_server).await.unwrap();
            client_rx.read_to_end(&mut to_client).await.unwrap();
            (to_server, to_client)
        }
    }

    /// The mtime of the lock file says when the server was last used (`super::cap` reads it).
    #[tokio::test]
    async fn a_client_message_marks_the_server_as_used() {
        let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(900);
        let lock = tempfile::NamedTempFile::new().unwrap();
        lock.as_file().set_modified(long_ago).unwrap();
        let age = || {
            let modified = lock.as_file().metadata().unwrap().modified().unwrap();
            modified.elapsed().unwrap().as_secs()
        };
        let h = client_harness();
        h.state.lock().await.last_use = Some(lock.reopen().unwrap());

        // An answer to a request of the server is no use by a session.
        let mut answer = json!({"jsonrpc": "2.0", "id": 7, "result": null});
        handle_client_message("a", &mut answer, &h.server_writer, &h.state)
            .await
            .unwrap();
        assert!(age() >= 899);

        let mut request = json!({"jsonrpc": "2.0", "id": 1, "method": "textDocument/hover"});
        handle_client_message("a", &mut request, &h.server_writer, &h.state)
            .await
            .unwrap();
        assert!(age() < 60, "still {} s old", age());
    }

    /// The mux is shared: one client saying `shutdown` ends ITS session, not the server's. It
    /// was forwarded verbatim, so every `mcp call` (and every codescout that exited cleanly)
    /// stopped the language server under all the others — measured 2026-10-17, the kotlin-lsp
    /// JVM and its mux were gone within 3 s of the first call's return, despite the 300 s idle
    /// timeout, and the next call paid a cold start (or saw `Mux connection lost`). The client
    /// is answered by the mux, as the server would have answered.
    /// docs/issues/2026-10-17-symbols-name-lookup-on-kotlin-lsp-says-0-matches-for-a-symbol-that-exists.md
    #[tokio::test]
    async fn a_clients_shutdown_request_is_answered_by_the_mux_not_forwarded_to_the_server() {
        let h = client_harness();
        let mut msg = json!({"jsonrpc": "2.0", "id": 7, "method": "shutdown", "params": null});
        handle_client_message("a", &mut msg, &h.server_writer, &h.state)
            .await
            .unwrap();
        let (to_server, to_client) = h.finish().await;
        assert!(
            to_server.is_empty(),
            "the shared server must not see a client's shutdown: {}",
            String::from_utf8_lossy(&to_server)
        );
        let reply = read_message(&mut BufReader::new(&to_client[..]))
            .await
            .unwrap();
        assert_eq!(
            reply["id"], 7,
            "answered under the client's own id: {reply}"
        );
        assert!(
            reply["result"].is_null() && reply.get("error").is_none(),
            "{reply}"
        );
    }

    /// The `exit` that follows a `shutdown` is dropped for the same reason.
    #[tokio::test]
    async fn a_clients_exit_notification_is_not_forwarded_to_the_server() {
        let h = client_harness();
        let mut msg = json!({"jsonrpc": "2.0", "method": "exit"});
        handle_client_message("a", &mut msg, &h.server_writer, &h.state)
            .await
            .unwrap();
        let (to_server, _) = h.finish().await;
        assert!(
            to_server.is_empty(),
            "the shared server must not see a client's exit: {}",
            String::from_utf8_lossy(&to_server)
        );
    }

    /// The guard on the two tests above: an ordinary request still reaches the server, its id
    /// tagged with the client so the answer can be routed back.
    #[tokio::test]
    async fn an_ordinary_client_request_is_still_forwarded_with_a_tagged_id() {
        let h = client_harness();
        let mut msg = json!({
            "jsonrpc": "2.0", "id": 3, "method": "textDocument/documentSymbol",
            "params": {"textDocument": {"uri": "file:///x.kt"}}
        });
        handle_client_message("a", &mut msg, &h.server_writer, &h.state)
            .await
            .unwrap();
        let (to_server, to_client) = h.finish().await;
        let forwarded = read_message(&mut BufReader::new(&to_server[..]))
            .await
            .unwrap();
        assert_eq!(forwarded["method"], "textDocument/documentSymbol");
        assert_eq!(forwarded["id"], "a:3", "{forwarded}");
        assert!(to_client.is_empty(), "nothing is answered locally");
    }
    /// Two clients on one shared server each count document versions from their own `didOpen`, so
    /// their `didChange` versions collide and run backwards (client `a` is at 5, client `b` at 2).
    /// The mux must forward ONE strictly increasing sequence per URI, or the server drops the later
    /// change as stale and keeps answering from the earlier text. Nothing else covers this rewrite:
    /// the `DocumentState` unit tests call `next_version` directly, and no other test sends a
    /// `didChange` through `handle_client_message`.
    #[tokio::test]
    async fn did_change_versions_from_two_clients_reach_the_server_as_one_increasing_sequence() {
        let h = client_harness();
        let change = |version: i64, uri: &str, text: &str| {
            json!({
                "jsonrpc": "2.0", "method": "textDocument/didChange",
                "params": {
                    "textDocument": {"uri": uri, "version": version},
                    "contentChanges": [{"text": text}]
                }
            })
        };
        // (sender, the version the client itself chose, uri, text)
        let sent = [
            ("a", 5, "file:///x.rs", "from a, first"),
            ("b", 2, "file:///x.rs", "from b"),
            ("a", 6, "file:///x.rs", "from a, second"),
            ("b", 1, "file:///y.rs", "other file"),
        ];
        for (tag, version, uri, text) in sent {
            let mut msg = change(version, uri, text);
            handle_client_message(tag, &mut msg, &h.server_writer, &h.state)
                .await
                .unwrap();
        }
        let (to_server, to_client) = h.finish().await;
        assert!(to_client.is_empty(), "a notification is not answered");

        let mut reader = BufReader::new(&to_server[..]);
        let mut seen = Vec::new();
        for _ in 0..sent.len() {
            let m = read_message(&mut reader).await.unwrap();
            seen.push((
                m["params"]["textDocument"]["uri"]
                    .as_str()
                    .unwrap()
                    .to_string(),
                m["params"]["textDocument"]["version"].as_i64().unwrap(),
                m["params"]["contentChanges"][0]["text"]
                    .as_str()
                    .unwrap()
                    .to_string(),
            ));
        }
        let expected = [
            ("file:///x.rs", 1, "from a, first"),
            ("file:///x.rs", 2, "from b"),
            ("file:///x.rs", 3, "from a, second"),
            ("file:///y.rs", 1, "other file"),
        ];
        let expected: Vec<(String, i64, String)> = expected
            .iter()
            .map(|(u, v, t)| (u.to_string(), *v, t.to_string()))
            .collect();
        assert_eq!(
            seen, expected,
            "versions are per URI and strictly increasing"
        );
    }

    /// The mux tags every request id with the client (`"a:3"`) before forwarding, so the server
    /// only knows tagged ids. A `$/cancelRequest` carrying the client's own id names no request the
    /// server has, and is ignored: the abandoned query keeps running. The cancel's `params.id` must
    /// be tagged the same way.
    #[tokio::test]
    async fn a_cancel_request_names_the_tagged_id_the_server_was_given() {
        for id in [json!(3), json!("req-9")] {
            let h = client_harness();
            let mut msg = json!({
                "jsonrpc": "2.0", "method": "$/cancelRequest", "params": {"id": id}
            });
            handle_client_message("a", &mut msg, &h.server_writer, &h.state)
                .await
                .unwrap();
            let (to_server, _) = h.finish().await;
            let forwarded = read_message(&mut BufReader::new(&to_server[..]))
                .await
                .unwrap();
            assert_eq!(forwarded["method"], "$/cancelRequest");
            let want = protocol::tag_request_id(&id, "a");
            assert_eq!(forwarded["params"]["id"], want, "{forwarded}");
        }
    }

    /// The answer is the REQUESTING client's, under the id it sent whatever its JSON type: a
    /// number, `0`, or a string. Echoing to every client would resolve another client's pending
    /// request that happens to carry the same id with `null`.
    #[tokio::test]
    async fn a_shutdown_reply_goes_only_to_the_requesting_client_under_its_own_id() {
        for id in [json!(0), json!(7), json!("req-9")] {
            let (server_tx, _server_rx) = tokio::io::duplex(64 * 1024);
            let (a_tx, a_rx) = tokio::io::duplex(64 * 1024);
            let (b_tx, b_rx) = tokio::io::duplex(64 * 1024);
            let server_writer: SharedWriter = Arc::new(Mutex::new(Box::new(server_tx)));
            let mut st = MuxState::new(json!({}));
            st.clients
                .insert("a".to_string(), Arc::new(Mutex::new(Box::new(a_tx))));
            st.clients
                .insert("b".to_string(), Arc::new(Mutex::new(Box::new(b_tx))));
            let state = Arc::new(Mutex::new(st));

            let mut msg = json!({"jsonrpc": "2.0", "id": id, "method": "shutdown", "params": null});
            handle_client_message("a", &mut msg, &server_writer, &state)
                .await
                .unwrap();
            state.lock().await.clients.clear();

            use tokio::io::AsyncReadExt;
            let (mut a_bytes, mut b_bytes) = (Vec::new(), Vec::new());
            let (mut a_rx, mut b_rx) = (a_rx, b_rx);
            a_rx.read_to_end(&mut a_bytes).await.unwrap();
            b_rx.read_to_end(&mut b_bytes).await.unwrap();
            let reply = read_message(&mut BufReader::new(&a_bytes[..]))
                .await
                .unwrap();
            assert_eq!(reply["id"], id, "{reply}");
            assert!(reply["result"].is_null(), "{reply}");
            assert!(
                b_bytes.is_empty(),
                "the other client must hear nothing: {}",
                String::from_utf8_lossy(&b_bytes)
            );
        }
    }

    /// The reason a client's `shutdown` is not forwarded: its session ends with its connection.
    /// A client that sends `shutdown` and hangs up leaves the mux with no clients and the idle
    /// timer running, and the server has been sent nothing. End to end through the real reader
    /// task over a socket pair.
    #[tokio::test]
    async fn a_client_that_shuts_down_and_hangs_up_starts_the_idle_timer() {
        use tokio::io::AsyncWriteExt;
        let (server_tx, mut server_rx) = tokio::io::duplex(64 * 1024);
        let server_writer: SharedWriter = Arc::new(Mutex::new(Box::new(server_tx)));
        let (peer, mux_side) = tokio::net::UnixStream::pair().unwrap();
        let (mux_read, mux_write) = mux_side.into_split();
        let client_writer: SharedWriter = Arc::new(Mutex::new(Box::new(mux_write)));
        let state = {
            let mut st = MuxState::new(json!({}));
            st.clients.insert("a".to_string(), client_writer);
            st.idle_since = None; // a client is connected
            Arc::new(Mutex::new(st))
        };
        let task = tokio::spawn(client_reader_task(
            "a".to_string(),
            BufReader::new(mux_read),
            server_writer.clone(),
            state.clone(),
        ));

        let (mut peer_read, mut peer_write) = peer.into_split();
        for frame in [
            r#"{"jsonrpc":"2.0","id":1,"method":"shutdown","params":null}"#,
            r#"{"jsonrpc":"2.0","method":"exit"}"#,
        ] {
            peer_write
                .write_all(format!("Content-Length: {}\r\n\r\n{frame}", frame.len()).as_bytes())
                .await
                .unwrap();
        }
        let reply = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            read_message(&mut BufReader::new(&mut peer_read)),
        )
        .await
        .expect("the mux must answer a client's shutdown, not leave it waiting")
        .unwrap();
        assert_eq!(reply["id"], 1);
        drop(peer_write);
        drop(peer_read); // the client hangs up

        tokio::time::timeout(std::time::Duration::from_secs(2), task)
            .await
            .expect("the reader task ends when the client hangs up")
            .unwrap();
        let st = state.lock().await;
        assert!(st.clients.is_empty(), "the client is released");
        assert!(
            st.idle_since.is_some(),
            "with no clients left the idle timer must be running"
        );
        drop(st);

        use tokio::io::AsyncReadExt;
        drop(server_writer);
        let mut to_server = Vec::new();
        server_rx.read_to_end(&mut to_server).await.unwrap();
        assert!(to_server.is_empty(), "the server was sent nothing");
    }

    /// A client that stopped reading fills its socket. The write to it must end, because the event
    /// loop waits for it: without an end no client gets an answer, and the cap and SIGTERM do nothing.
    #[tokio::test(start_paused = true)]
    async fn a_client_that_does_not_read_is_hung_up_and_the_others_get_their_message() {
        for (what, msg) in [
            (
                "notification",
                json!({"jsonrpc": "2.0", "method": "window/logMessage",
                       "params": {"message": "x".repeat(100_000)}}),
            ),
            (
                "response",
                json!({"jsonrpc": "2.0", "id": "a:1", "result": "x".repeat(100_000)}),
            ),
            (
                "applyEdit",
                json!({"jsonrpc": "2.0", "id": 7, "method": "workspace/applyEdit",
                       "params": {"label": "x".repeat(100_000)}}),
            ),
        ] {
            let h = client_harness();
            let (b_tx, b_rx) = tokio::io::duplex(1024 * 1024);
            // Another client's message waits for the server, so the hang-up must not wait for it.
            let server_is_busy = h.server_writer.clone().lock_owned().await;
            {
                let mut st = h.state.lock().await;
                st.idle_since = None;
                st.edit_lock_owner = Some("a".to_string());
                st.doc_state.open("file:///a.rs", "a");
                st.clients
                    .insert("b".to_string(), Arc::new(Mutex::new(Box::new(b_tx))));
            }
            tokio::time::timeout(
                std::time::Duration::from_secs(60),
                handle_server_message(msg, &h.state, &h.server_writer),
            )
            .await
            .unwrap_or_else(|_| panic!("{what}: the event loop waits for the client for ever"));
            let left: Vec<_> = h.state.lock().await.clients.keys().cloned().collect();
            assert_eq!(left, ["b"], "{what}: only the stuck client is released");
            drop(server_is_busy);
            let mut to_server = BufReader::new(h.server_rx);
            let closed = read_message(&mut to_server).await.unwrap();
            assert_eq!(closed["method"], "textDocument/didClose", "{what}");
            if what == "notification" {
                h.state.lock().await.clients.clear();
                let got = read_message(&mut BufReader::new(b_rx)).await.unwrap();
                assert_eq!(got["method"], "window/logMessage");
            }
        }
    }

    /// The server reads its stdin only as long as the mux reads its stdout. So the event loop must
    /// not wait to write to the server: a large document of a client can fill the pipe at that
    /// moment, and then each side waits for the other for ever.
    #[tokio::test(start_paused = true)]
    async fn the_event_loop_does_not_wait_for_a_busy_server() {
        for method in [
            "client/registerCapability",
            "workspace/applyEdit",
            "workspace/configuration",
        ] {
            let mut h = client_harness();
            let server_is_busy = h.server_writer.clone().lock_owned().await;
            let msg = json!({"jsonrpc": "2.0", "id": 7, "method": method, "params": {}});
            tokio::time::timeout(
                std::time::Duration::from_secs(60),
                handle_server_message(msg, &h.state, &h.server_writer),
            )
            .await
            .unwrap_or_else(|_| panic!("{method}: the event loop waits for the server"));
            drop(server_is_busy);
            let answer = read_message(&mut BufReader::new(&mut h.server_rx))
                .await
                .unwrap();
            assert_eq!(
                answer["id"], 7,
                "{method}: the server still gets its answer"
            );
        }
    }

    /// The end of an old connection releases its tag, so no later client may hold the same one.
    #[test]
    fn no_two_clients_get_the_same_tag() {
        let mut st = MuxState::new(json!({}));
        let tags: std::collections::HashSet<_> = (0..100).map(|_| st.next_tag()).collect();
        assert_eq!(tags.len(), 100);
    }

    // ---- memory watchdog (classify_memory / read_meminfo_kb) ----

    const GIB_KB: u64 = 1024 * 1024; // 1 GiB expressed in KiB

    fn th(rss_ceil_mb: u64, avail_floor_mb: u64, kill_enabled: bool) -> MemThresholds {
        MemThresholds {
            warn_kb: 4 * 1024 * 1024,
            error_kb: 8 * 1024 * 1024,
            kill_rss_ceil_kb: rss_ceil_mb * 1024,
            kill_avail_floor_kb: avail_floor_mb * 1024,
            kill_enabled,
        }
    }

    #[test]
    fn classify_memory_logs_below_thresholds() {
        let t = th(24 * 1024, 15 * 1024, true);
        assert_eq!(
            classify_memory(GIB_KB, 0, Some(60 * GIB_KB), &t),
            MemAction::Ok
        );
        assert_eq!(
            classify_memory(5 * GIB_KB, 0, Some(60 * GIB_KB), &t),
            MemAction::Warn
        );
        assert_eq!(
            classify_memory(9 * GIB_KB, 0, Some(60 * GIB_KB), &t),
            MemAction::Error
        );
    }

    #[test]
    fn classify_memory_kills_on_absolute_rss_ceiling() {
        let t = th(24 * 1024, 15 * 1024, true);
        // 25 GiB rss with plenty of host RAM free — absolute ceiling still fires.
        assert_eq!(
            classify_memory(25 * GIB_KB, 0, Some(90 * GIB_KB), &t),
            MemAction::Kill("rss_ceiling")
        );
        // swap counts toward the total.
        assert_eq!(
            classify_memory(23 * GIB_KB, 2 * GIB_KB, Some(90 * GIB_KB), &t),
            MemAction::Kill("rss_ceiling")
        );
    }

    #[test]
    fn classify_memory_kills_on_host_pressure_only_when_culpable() {
        let t = th(24 * 1024, 15 * 1024, true);
        // Host low (10 GiB avail) AND this LSP is large (10 GiB >= 8 GiB error) → kill.
        assert_eq!(
            classify_memory(10 * GIB_KB, 0, Some(10 * GIB_KB), &t),
            MemAction::Kill("host_pressure")
        );
        // Host low but this LSP is small (5 GiB < 8 GiB) → spare it, just warn.
        assert_eq!(
            classify_memory(5 * GIB_KB, 0, Some(10 * GIB_KB), &t),
            MemAction::Warn
        );
    }

    #[test]
    fn classify_memory_avail_unknown_disables_pressure_arm() {
        let t = th(24 * 1024, 15 * 1024, true);
        // No MemAvailable reading → host-pressure arm cannot fire; a large-but-under-ceiling
        // process only reaches Error.
        assert_eq!(classify_memory(10 * GIB_KB, 0, None, &t), MemAction::Error);
        // Absolute ceiling still fires without an avail reading.
        assert_eq!(
            classify_memory(30 * GIB_KB, 0, None, &t),
            MemAction::Kill("rss_ceiling")
        );
    }

    #[test]
    fn classify_memory_disabled_never_kills() {
        let t = th(24 * 1024, 15 * 1024, false);
        // Both arms would fire if enabled; disabled → log only (never Kill).
        assert_eq!(
            classify_memory(30 * GIB_KB, 0, Some(2 * GIB_KB), &t),
            MemAction::Error
        );
        assert_eq!(
            classify_memory(10 * GIB_KB, 0, Some(5 * GIB_KB), &t),
            MemAction::Error
        );
    }

    #[test]
    fn read_meminfo_kb_smoke() {
        // On Linux this reads /proc/meminfo; elsewhere it returns None. Must not panic,
        // and when Some, must be a plausible positive value.
        if let Some(kb) = read_meminfo_kb("MemAvailable:") {
            assert!(kb > 0, "MemAvailable should be positive KiB when readable");
        }
    }

    #[test]
    fn cache_registration_keeps_distinct_and_replaces_superseded() {
        let mut cache = Vec::new();
        cache_registration(&mut cache, &reg("a", "m-a"));
        cache_registration(&mut cache, &reg("b", "m-b"));
        assert_eq!(
            cache.len(),
            2,
            "distinct registration ids must both be retained"
        );

        // Re-register `a` — supersedes the prior `a` entry; cache stays bounded at 2.
        cache_registration(&mut cache, &reg("a", "m-a-v2"));
        assert_eq!(
            cache.len(),
            2,
            "re-registering an existing id must replace, not append"
        );

        let a_entry = cache
            .iter()
            .find(|m| registration_ids(m) == vec!["a".to_string()])
            .expect("registration a must still be cached");
        assert_eq!(
            a_entry["params"]["registrations"][0]["method"], "m-a-v2",
            "the retained entry for id `a` must be the newest registration"
        );
    }

    #[test]
    fn cache_registration_supersedes_prior_entry_when_batch_covers_its_ids() {
        let mut cache = Vec::new();
        cache_registration(&mut cache, &reg("x", "m-x"));
        // A batch covering `x` plus a new id `y` supersedes the standalone `x` entry.
        cache_registration(
            &mut cache,
            &json!({
                "params": { "registrations": [
                    { "id": "x", "method": "m-x-v2" },
                    { "id": "y", "method": "m-y" }
                ] }
            }),
        );
        assert_eq!(
            cache.len(),
            1,
            "a batch covering all ids of a prior entry supersedes it"
        );
    }
}
