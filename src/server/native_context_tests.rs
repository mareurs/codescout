const NATIVE_CONTEXT_ENV_COMMAND: &str =
    "printf '%s|%s|%s' \"${CODEX_SESSION_ID-}\" \"${CODEX_THREAD_ID-}\" \"${CODEX_VERSION-}\"";

struct NativeContextWire {
    dir: tempfile::TempDir,
    client: tokio::io::BufReader<tokio::io::DuplexStream>,
    task: tokio::task::JoinHandle<()>,
    pending: std::collections::BTreeMap<u64, Value>,
    /// What the client answers to an `elicitation/create` request. Declines by default.
    elicit_reply: Value,
    /// How many `elicitation/create` requests the server sent.
    elicit_asked: usize,
}

impl Drop for NativeContextWire {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl NativeContextWire {
    async fn new(client_name: &str) -> Self {
        let (dir, server) = make_server().await;
        Self::serve(client_name, dir, server).await
    }

    async fn serve(client_name: &str, dir: tempfile::TempDir, server: CodeScoutServer) -> Self {
        let (client, transport) = tokio::io::duplex(65536);
        let task = tokio::spawn(async move {
            let (read, write) = tokio::io::split(transport);
            let running = server.serve((read, write)).await.unwrap();
            let _ = running.waiting().await;
        });
        let mut wire = Self {
            dir,
            client: tokio::io::BufReader::new(client),
            task,
            pending: std::collections::BTreeMap::new(),
            elicit_reply: json!({"action":"decline"}),
            elicit_asked: 0,
        };
        wire.send(json!({
            "jsonrpc":"2.0", "id":1, "method":"initialize",
            "params": {
                "protocolVersion":"2024-11-05",
                "capabilities":{"elicitation":{"form":{}}},
                "clientInfo":{"name":client_name,"version":"0.160.0"}
            }
        }))
        .await;
        let initialized = wire.recv(1).await;
        assert!(initialized.get("error").is_none(), "{initialized}");
        wire.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
            .await;
        wire
    }

    async fn send(&mut self, value: Value) {
        use tokio::io::AsyncWriteExt;
        tokio::time::timeout(std::time::Duration::from_secs(30), async {
            self.client
                .write_all(format!("{value}\n").as_bytes())
                .await
                .unwrap();
            self.client.flush().await.unwrap();
        })
        .await
        .unwrap();
    }

    async fn recv(&mut self, id: u64) -> Value {
        if let Some(value) = self.pending.remove(&id) {
            return value;
        }
        tokio::time::timeout(std::time::Duration::from_secs(30), async {
            use tokio::io::AsyncBufReadExt;
            loop {
                let mut line = String::new();
                assert!(self.client.read_line(&mut line).await.unwrap() > 0);
                let value: Value = serde_json::from_str(&line).unwrap();
                if value.get("method").and_then(Value::as_str) == Some("elicitation/create") {
                    self.elicit_asked += 1;
                    let reply = self.elicit_reply.clone();
                    self.send(json!({"jsonrpc":"2.0","id":value["id"],"result":reply}))
                        .await;
                } else if let Some(response_id) = value.get("id").and_then(Value::as_u64) {
                    if response_id == id {
                        return value;
                    }
                    self.pending.insert(response_id, value);
                }
            }
        })
        .await
        .unwrap()
    }

    async fn call(&mut self, id: u64, meta: Value, arguments: Value) -> Value {
        self.call_tool(id, "run_command", meta, arguments).await
    }

    async fn call_tool(&mut self, id: u64, tool: &str, meta: Value, arguments: Value) -> Value {
        self.send(json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
                         "params":{"name":tool,"arguments":arguments,"_meta":meta}}))
            .await;
        let response = self.recv(id).await;
        assert!(response.get("error").is_none(), "{response}");
        response
    }
}

fn native_context_output(response: &Value) -> Value {
    response["result"]["content"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|block| {
            block["text"]
                .as_str()
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
        })
        .unwrap_or_else(|| panic!("missing structured output: {response}"))
}

fn native_context_ambient_env() -> String {
    ["CODEX_SESSION_ID", "CODEX_THREAD_ID", "CODEX_VERSION"]
        .iter()
        .map(|key| std::env::var(key).unwrap_or_default())
        .collect::<Vec<_>>()
        .join("|")
}
#[tokio::test]
async fn native_context_wire_keeps_root_and_child_distinct() {
    let mut wire = NativeContextWire::new("codex-mcp-client").await;
    for (id, meta, expected) in [
        (
            2,
            json!({"sessionId":"native-root","threadId":"native-root"}),
            "native-root|native-root|0.160.0",
        ),
        (
            3,
            json!({"sessionId":"native-root","threadId":"native-child"}),
            "native-root|native-child|0.160.0",
        ),
        (
            4,
            json!({"sessionId":"native-root"}),
            "native-root||0.160.0",
        ),
    ] {
        let response = wire
            .call(
                id,
                meta,
                json!({"command":NATIVE_CONTEXT_ENV_COMMAND,"effect":"read"}),
            )
            .await;
        let output = native_context_output(&response);
        assert_eq!(output["exit_code"], 0, "{response}");
        assert_eq!(output["stdout"], expected);
    }
}

#[tokio::test]
async fn native_context_wire_does_not_infer_from_thread_or_foreign_client() {
    let ambient = native_context_ambient_env();
    for (name, meta) in [
        ("codex-mcp-client", json!({"threadId":"unverified-child"})),
        ("codex-mcp-client", json!({})),
        (
            "claude-code",
            json!({"sessionId":"foreign-root","threadId":"foreign-root"}),
        ),
    ] {
        let mut wire = NativeContextWire::new(name).await;
        let response = wire
            .call(
                2,
                meta,
                json!({"command":NATIVE_CONTEXT_ENV_COMMAND,"effect":"read"}),
            )
            .await;
        assert_eq!(native_context_output(&response)["stdout"], ambient);
    }
}

#[tokio::test]
async fn native_context_wire_rejects_malformed_identity_before_spawn() {
    let mut wire = NativeContextWire::new("codex-mcp-client").await;
    for (index, meta) in [
        json!({"sessionId":null,"threadId":"child"}),
        json!({"sessionId":42,"threadId":"child"}),
        json!({"sessionId":"  ","threadId":"child"}),
        json!({"sessionId":"root\0bad","threadId":"child"}),
        json!({"sessionId":"root","threadId":false}),
    ]
    .into_iter()
    .enumerate()
    {
        let response = wire
            .call(
                index as u64 + 2,
                meta,
                json!({"command":"printf executed > native-context-marker","effect":"write"}),
            )
            .await;
        assert!(
            !wire.dir.path().join("native-context-marker").exists(),
            "{response}"
        );
        assert!(
            native_context_output(&response)["stdout"].is_null(),
            "{response}"
        );
    }
}

#[tokio::test]
async fn native_context_wire_keeps_concurrent_requests_and_absence_isolated() {
    let ambient = native_context_ambient_env();
    let mut wire = NativeContextWire::new("codex-mcp-client").await;
    for (id, root, child) in [
        (2, "first-root", "first-child"),
        (3, "second-root", "second-child"),
    ] {
        wire.send(json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
            "params":{"name":"run_command",
                      "arguments":{"command":format!("sleep 0.05; {NATIVE_CONTEXT_ENV_COMMAND}"),"effect":"read"},
                      "_meta":{"sessionId":root,"threadId":child}}})).await;
    }
    assert_eq!(
        native_context_output(&wire.recv(2).await)["stdout"],
        "first-root|first-child|0.160.0"
    );
    assert_eq!(
        native_context_output(&wire.recv(3).await)["stdout"],
        "second-root|second-child|0.160.0"
    );
    let absent = wire
        .call(
            4,
            json!({}),
            json!({"command":NATIVE_CONTEXT_ENV_COMMAND,"effect":"read"}),
        )
        .await;
    assert_eq!(native_context_output(&absent)["stdout"], ambient);
    assert_eq!(native_context_ambient_env(), ambient);
}

#[tokio::test]
async fn native_context_wire_reaches_background_shell() {
    let mut wire = NativeContextWire::new("codex-mcp-client").await;
    let response = wire
        .call(
            2,
            json!({"sessionId":"background-root","threadId":"background-child"}),
            json!({"command":NATIVE_CONTEXT_ENV_COMMAND,"run_in_background":true,"effect":"read"}),
        )
        .await;
    let handle = native_context_output(&response)["output_id"]
        .as_str()
        .unwrap()
        .to_string();
    for attempt in 0..100 {
        let response = wire
            .call(
                attempt + 3,
                json!({}),
                json!({"command":format!("tail -10 {handle}"),"effect":"read"}),
            )
            .await;
        let output = native_context_output(&response);
        if let Some(stdout) = output["stdout"].as_str().filter(|s| !s.is_empty()) {
            assert_eq!(stdout, "background-root|background-child|0.160.0");
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("background command did not yield observed output");
}

#[tokio::test]
async fn native_context_wire_reaches_interactive_shell() {
    let mut wire = NativeContextWire::new("codex-mcp-client").await;
    let response = wire
        .call(
            2,
            json!({"sessionId":"interactive-root","threadId":"interactive-child"}),
            json!({"command":NATIVE_CONTEXT_ENV_COMMAND,"interactive":true,"effect":"read"}),
        )
        .await;
    assert_eq!(
        native_context_output(&response)["stdout"],
        "interactive-root|interactive-child|0.160.0",
        "{response}"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn native_provenance_fence_is_advertised_on_supported_hosts() {
    let (_dir, server) = make_server().await;
    let capabilities = rmcp::ServerHandler::get_info(&server).capabilities;
    let expected = json!({"version":2,"protocol":"coordinated-checkout-v1"});
    assert_eq!(
        capabilities
            .experimental
            .as_ref()
            .and_then(|map| map.get("codescout/nativeExecutionFence")),
        expected.as_object(),
    );
}

#[cfg(unix)]
#[tokio::test]
async fn native_wire_foreign_workspace_command_is_refused_while_formatting() {
    let mut wire = NativeContextWire::new("codex-mcp-client").await;
    let target = tempfile::tempdir().unwrap();
    assert!(std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(target.path())
        .status()
        .unwrap()
        .success());
    let path = target.path().join("probe.txt");
    std::fs::write(&path, b"before").unwrap();
    let domain = crate::tools::native_provenance_fence::coordination_root().unwrap();
    let _coordinator = crate::tools::native_provenance_fence::Fence::try_acquire(&domain).unwrap();
    let _checkout =
        crate::tools::native_provenance_fence::Fence::try_acquire(target.path()).unwrap();
    wire.send(json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
        "params":{"name":"run_command","arguments":{
            "command":format!("printf changed > '{}'",path.display()),"effect":"read"
        },"_meta":{"sessionId":"native-root","threadId":"native-root"}}}))
        .await;
    let response = wire.recv(2).await;
    assert!(
        response
            .to_string()
            .contains("native provenance coordination refused dispatch"),
        "{response}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"before");
}

#[cfg(unix)]
#[tokio::test]
async fn missing_buffer_reports_no_shell_spawn_without_poisoning_coordination() {
    let mut wire = NativeContextWire::new("codex-mcp-client").await;
    let domain = crate::tools::native_provenance_fence::coordination_root().unwrap();
    let response = wire
        .call(
            2,
            json!({"sessionId":"native-root","threadId":"native-root"}),
            json!({"command":"tail -1 @cmd_ffffffff","effect":"read"}),
        )
        .await;
    let output = native_context_output(&response);
    assert_eq!(output["ok"], false, "{response}");
    assert!(
        output["error"]
            .as_str()
            .unwrap()
            .starts_with("buffer reference not found"),
        "{response}"
    );
    assert!(!crate::tools::native_provenance_fence::has_unverified_shell(&domain).unwrap());
    assert_eq!(
        response["result"]["_meta"]["codescout/noShellSpawn"],
        json!({"version": 1}),
        "{response}"
    );

    let response = wire
        .call(
            3,
            json!({"sessionId":"native-root","threadId":"native-root"}),
            json!({"command":"printf executed","effect":"read"}),
        )
        .await;
    assert_eq!(native_context_output(&response)["stdout"], "executed");
    assert!(response["result"]["_meta"]["codescout/noShellSpawn"].is_null());
    assert!(crate::tools::native_provenance_fence::has_unverified_shell(&domain).unwrap());
}

/// Stamp the server's pid-keyed rendezvous slot with `session`, the way the companion hook does.
/// Several Codex servers share one ppid, so a slot can name another thread's session; this is
/// that shape. The mtime is forced forward so `Rendezvous::poll` re-reads the slot.
fn native_stamp_rendezvous(dir: &std::path::Path, session: &str) {
    let slot = dir
        .join("servers")
        .join(format!("{}.json", std::process::id()));
    let mut entry: crate::tools::rendezvous::Entry =
        serde_json::from_str(&std::fs::read_to_string(&slot).unwrap()).unwrap();
    entry.session = Some(session.to_string());
    entry.hook_at = Some(chrono::Utc::now());
    std::fs::write(&slot, serde_json::to_string(&entry).unwrap()).unwrap();
    filetime::set_file_mtime(&slot, filetime::FileTime::from_unix_time(2_000_000_000, 0)).unwrap();
}

/// Upper bound for polling `usage.db` after a call returns.
///
/// `open_db` waits up to 5 s on a SQLite lock (`src/usage/db.rs`), and `write_content` sleeps
/// 25 ms and retries once on `DatabaseBusy` / `DatabaseLocked` (`src/usage/mod.rs`), so a
/// contended refusal write running past `REFUSAL_RECORD_BUDGET` (500 ms) can take >10 s before
/// either committing or recording a drop in `usage-dropped-rows.log`. 15 s covers both attempts
/// plus slack; passing runs still return on attempt 1 with 0 ms sleep.
const NATIVE_USAGE_POLL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);
const NATIVE_USAGE_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(50);
const NATIVE_USAGE_READ_BUSY_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(50);

enum NativeSessionRead {
    Found(String),
    Duplicate(Vec<Option<String>>),
    NullSession,
    NotYet(Option<String>),
}

fn read_native_recorded_session_once(dir: &std::path::Path, marker: &str) -> NativeSessionRead {
    let conn = match rusqlite::Connection::open_with_flags(
        dir.join(".codescout").join("usage.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    ) {
        Ok(conn) => conn,
        Err(e) => return NativeSessionRead::NotYet(Some(format!("open: {e}"))),
    };
    if let Err(e) = conn.busy_timeout(NATIVE_USAGE_READ_BUSY_TIMEOUT) {
        return NativeSessionRead::NotYet(Some(format!("busy_timeout: {e}")));
    }
    let mut stmt = match conn.prepare(
        "SELECT cc_session_id FROM tool_calls \
         WHERE tool_name = 'run_command' AND input_json LIKE ?1 ORDER BY id",
    ) {
        Ok(stmt) => stmt,
        Err(e) => return NativeSessionRead::NotYet(Some(format!("prepare: {e}"))),
    };
    let rows = match stmt
        .query_map([format!("%{marker}%")], |r| r.get::<_, Option<String>>(0))
        .and_then(|iter| iter.collect::<Result<Vec<_>, _>>())
    {
        Ok(rows) => rows,
        Err(e) => return NativeSessionRead::NotYet(Some(format!("query: {e}"))),
    };
    match rows.len() {
        0 => NativeSessionRead::NotYet(None),
        1 => match rows.into_iter().next().flatten() {
            Some(session) => NativeSessionRead::Found(session),
            None => NativeSessionRead::NullSession,
        },
        _ => NativeSessionRead::Duplicate(rows),
    }
}

/// Poll `usage.db` up to `timeout` for the single `run_command` row whose `input_json` names
/// `marker`, invoking `on_miss(attempt)` after each `NotYet` read before checking the deadline.
///
/// `record_refusal_row` runs its SQLite write on `spawn_blocking` under `REFUSAL_RECORD_BUDGET`
/// (500 ms) and returns the refusal if the budget expires while the write keeps running, so a
/// read right after a refusal can race the commit. Returns on the first attempt with no sleep
/// when the row is already present, fails immediately on duplicate or NULL rows, and formats
/// elapsed time, attempt count, final read outcome, last read error, and
/// `usage-dropped-rows.log` when `timeout` elapses.
async fn poll_native_recorded_session_with(
    dir: &std::path::Path,
    marker: &str,
    timeout: std::time::Duration,
    poll_interval: std::time::Duration,
    mut on_miss: impl FnMut(usize),
) -> Result<String, String> {
    let started = tokio::time::Instant::now();
    let deadline = started + timeout;
    let mut attempts: usize = 0;
    let mut last_error: Option<(usize, String)> = None;
    loop {
        attempts += 1;
        match read_native_recorded_session_once(dir, marker) {
            NativeSessionRead::Found(session) => return Ok(session),
            NativeSessionRead::Duplicate(rows) => {
                return Err(format!(
                    "expected one usage row for {marker}, found {}: {rows:?}",
                    rows.len()
                ));
            }
            NativeSessionRead::NullSession => {
                return Err(format!("usage row for {marker} has NULL cc_session_id"));
            }
            NativeSessionRead::NotYet(err) => {
                let final_read = match err {
                    Some(e) => {
                        let desc = format!("error ({e})");
                        last_error = Some((attempts, e));
                        desc
                    }
                    None => "0 rows".to_string(),
                };
                on_miss(attempts);
                let now = tokio::time::Instant::now();
                let remaining = deadline.saturating_duration_since(now);
                if remaining.is_zero() {
                    let elapsed = now.saturating_duration_since(started);
                    let attempt_word = if attempts == 1 { "attempt" } else { "attempts" };
                    let last_error_desc = match &last_error {
                        Some((attempt, err)) => format!("{err} (attempt {attempt})"),
                        None => "none, every read succeeded and returned no row".to_string(),
                    };
                    return Err(format!(
                        "no usage row for {marker} after {elapsed:?} (budget {timeout:?}, {attempts} {attempt_word}); \
                         final read: {final_read}; last read error: {last_error_desc}; usage-dropped-rows.log: {}",
                        crate::server::test_support::dropped_rows_log(dir),
                    ));
                }
                tokio::time::sleep(poll_interval.min(remaining)).await;
            }
        }
    }
}

async fn poll_native_recorded_session(
    dir: &std::path::Path,
    marker: &str,
    timeout: std::time::Duration,
    poll_interval: std::time::Duration,
) -> Result<String, String> {
    poll_native_recorded_session_with(dir, marker, timeout, poll_interval, |_| {}).await
}

/// The `cc_session_id` usage.db recorded for the one `run_command` whose input names `marker`.
///
/// Polls up to 15 s so a contended refusal row still committing past `REFUSAL_RECORD_BUDGET`
/// can land; returns on the first read with no sleep when the row is already present, and
/// panics with the diagnostic summary and dropped-rows log if no row arrives.
async fn native_recorded_session(dir: &std::path::Path, marker: &str) -> String {
    poll_native_recorded_session(
        dir,
        marker,
        NATIVE_USAGE_POLL_TIMEOUT,
        NATIVE_USAGE_POLL_INTERVAL,
    )
    .await
    .unwrap_or_else(|err| panic!("{err}"))
}

/// The poll waits for a row that is not there yet, through states a new `usage.db` passes on the
/// way: no file, a file with no table, a table without the later columns, a full schema with no row.
///
/// The clock is paused and `on_miss` itself writes the next state, so each read sees exactly one
/// state and a slow machine cannot spend the poll's budget: with a writer thread and the real
/// clock, a loaded run got 8 reads in 35 s and no row.
// mutation: return the error of a failed open or prepare instead of `NotYet`; drop the sleep.
#[tokio::test(start_paused = true)]
async fn native_recorded_session_poll_waits_for_delayed_row() {
    const INTERVAL: std::time::Duration = std::time::Duration::from_millis(25);
    fn insert(root: &std::path::Path, command: &str, session: &str) {
        crate::usage::db::open_db(root)
            .unwrap()
            .execute(
                "INSERT INTO tool_calls (tool_name, latency_ms, outcome, input_json, cc_session_id) \
                 VALUES ('run_command', 12, 'error', json_object('command', ?1), ?2)",
                [command, session],
            )
            .unwrap();
    }

    // Warm DB: the table exists with an unrelated row; the row lands after the second miss.
    let warm = tempfile::tempdir().unwrap();
    insert(warm.path(), "printf warmup", "warmup-root");
    let start = tokio::time::Instant::now();
    let mut misses = 0usize;
    let got = poll_native_recorded_session_with(
        warm.path(),
        "marker-delayed",
        NATIVE_USAGE_POLL_TIMEOUT,
        INTERVAL,
        |attempt| {
            misses = attempt;
            if attempt == 2 {
                insert(warm.path(), "printf marker-delayed", "delayed-root");
            }
        },
    )
    .await;
    assert_eq!(got.as_deref(), Ok("delayed-root"), "{got:?}");
    assert_eq!(misses, 2);
    assert_eq!(start.elapsed(), INTERVAL * 2, "one sleep after each miss");

    // Cold DB: nothing exists when the poll begins, and each miss brings the next state.
    let cold = tempfile::tempdir().unwrap();
    let db = cold.path().join(".codescout").join("usage.db");
    let start = tokio::time::Instant::now();
    let mut seen = Vec::new();
    let got = poll_native_recorded_session_with(
        cold.path(),
        "marker-cold",
        NATIVE_USAGE_POLL_TIMEOUT,
        INTERVAL,
        |attempt| {
            // The state this miss read: nothing has written since.
            seen.push(
                match read_native_recorded_session_once(cold.path(), "marker-cold") {
                    NativeSessionRead::NotYet(Some(e)) => e,
                    NativeSessionRead::NotYet(None) => "0 rows".to_string(),
                    _ => "a row".to_string(),
                },
            );
            match attempt {
                1 => {
                    std::fs::create_dir(db.parent().unwrap()).unwrap();
                    std::fs::write(&db, b"").unwrap();
                }
                // `tool_calls` as `open_db` creates it, before it adds the later columns.
                2 => rusqlite::Connection::open(&db)
                    .unwrap()
                    .execute_batch(
                        "CREATE TABLE tool_calls (
                            id         INTEGER PRIMARY KEY AUTOINCREMENT,
                            tool_name  TEXT NOT NULL,
                            called_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%f','now')),
                            latency_ms INTEGER NOT NULL,
                            outcome    TEXT NOT NULL,
                            overflowed INTEGER NOT NULL DEFAULT 0,
                            error_msg  TEXT
                        );",
                    )
                    .unwrap(),
                3 => drop(crate::usage::db::open_db(cold.path()).unwrap()),
                4 => insert(cold.path(), "printf marker-cold", "cold-root"),
                _ => panic!("the row is there, and attempt {attempt} missed it: {seen:?}"),
            }
        },
    )
    .await;
    assert_eq!(got.as_deref(), Ok("cold-root"), "{got:?}");
    assert_eq!(start.elapsed(), INTERVAL * 4, "one sleep after each miss");
    assert_eq!(seen.len(), 4, "{seen:?}");
    for (state, read) in ["open:", "no such table", "no such column", "0 rows"]
        .iter()
        .zip(&seen)
    {
        assert!(read.contains(state), "expected {state:?} in {seen:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn native_recorded_session_poll_timeout_names_marker_error_and_dropped_log() {
    let missing_db = tempfile::tempdir().unwrap();
    let codescout = missing_db.path().join(".codescout");
    std::fs::create_dir_all(&codescout).unwrap();
    std::fs::write(
        codescout.join("usage-dropped-rows.log"),
        "t1\trun_command\t-\tdatabase is locked\t1\tsha\t5006\n",
    )
    .unwrap();

    let err = poll_native_recorded_session(
        missing_db.path(),
        "marker-missing-db",
        std::time::Duration::from_millis(40),
        std::time::Duration::from_millis(10),
    )
    .await
    .expect_err("missing db must time out");
    assert!(err.contains("no usage row for marker-missing-db"), "{err}");
    assert!(err.contains("budget 40ms, 5 attempts"), "{err}");
    assert!(err.contains("final read: error (open:"), "{err}");
    assert!(err.contains("last read error: open:"), "{err}");
    assert!(err.contains("(attempt 5)"), "{err}");
    assert!(
        err.contains(
            "usage-dropped-rows.log: t1\trun_command\t-\tdatabase is locked\t1\tsha\t5006"
        ),
        "{err}"
    );

    let empty_table = tempfile::tempdir().unwrap();
    let _conn = crate::usage::db::open_db(empty_table.path()).unwrap();
    let err = poll_native_recorded_session(
        empty_table.path(),
        "marker-absent-row",
        std::time::Duration::from_millis(40),
        std::time::Duration::from_millis(10),
    )
    .await
    .expect_err("empty table must time out");
    assert!(err.contains("no usage row for marker-absent-row"), "{err}");
    assert!(err.contains("final read: 0 rows"), "{err}");
    assert!(
        err.contains("last read error: none, every read succeeded and returned no row"),
        "{err}"
    );
    assert!(
        err.contains("usage-dropped-rows.log: absent: no write was reported as failed"),
        "{err}"
    );

    // Early transient open error followed by clean 0-row reads: diagnostic must preserve both.
    let transient = tempfile::tempdir().unwrap();
    let transient_root = transient.path().to_path_buf();
    let err = poll_native_recorded_session_with(
        transient.path(),
        "marker-transient-open",
        std::time::Duration::from_millis(50),
        std::time::Duration::from_millis(25),
        |attempt| {
            if attempt == 1 {
                let _conn = crate::usage::db::open_db(&transient_root).unwrap();
            }
        },
    )
    .await
    .expect_err("transient open followed by empty reads must time out");
    assert!(
        err.contains("no usage row for marker-transient-open"),
        "{err}"
    );
    assert!(err.contains("3 attempts"), "{err}");
    assert!(err.contains("final read: 0 rows"), "{err}");
    assert!(err.contains("last read error: open:"), "{err}");
    assert!(err.contains("(attempt 1)"), "{err}");
    assert!(
        err.contains("usage-dropped-rows.log: absent: no write was reported as failed"),
        "{err}"
    );
}

#[tokio::test(start_paused = true)]
async fn native_recorded_session_poll_fails_immediately_on_duplicate_or_null_rows() {
    let dir = tempfile::tempdir().unwrap();
    let conn = crate::usage::db::open_db(dir.path()).unwrap();
    for session in ["first-root", "second-root"] {
        conn.execute(
            "INSERT INTO tool_calls (tool_name, latency_ms, outcome, input_json, cc_session_id) \
             VALUES ('run_command', 5, 'ok', '{\"command\":\"printf marker-dup\"}', ?1)",
            [session],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO tool_calls (tool_name, latency_ms, outcome, input_json, cc_session_id) \
         VALUES ('run_command', 5, 'ok', '{\"command\":\"printf marker-null\"}', NULL)",
        [],
    )
    .unwrap();
    drop(conn);

    let start = tokio::time::Instant::now();
    let err = poll_native_recorded_session(
        dir.path(),
        "marker-dup",
        NATIVE_USAGE_POLL_TIMEOUT,
        NATIVE_USAGE_POLL_INTERVAL,
    )
    .await
    .expect_err("duplicate matching rows must fail");
    assert_eq!(
        tokio::time::Instant::now(),
        start,
        "duplicate rows must fail without sleeping: {err}"
    );
    assert!(err.contains("marker-dup"), "{err}");
    assert!(err.contains("found 2"), "{err}");

    let start = tokio::time::Instant::now();
    let err = poll_native_recorded_session(
        dir.path(),
        "marker-null",
        NATIVE_USAGE_POLL_TIMEOUT,
        NATIVE_USAGE_POLL_INTERVAL,
    )
    .await
    .expect_err("NULL cc_session_id must fail");
    assert_eq!(
        tokio::time::Instant::now(),
        start,
        "NULL cc_session_id must fail without sleeping: {err}"
    );
    assert!(err.contains("marker-null"), "{err}");
    assert!(err.contains("NULL cc_session_id"), "{err}");
}

#[tokio::test(start_paused = true)]
async fn native_recorded_session_poll_handles_zero_and_sub_interval_budgets() {
    let dir = tempfile::tempdir().unwrap();
    let _conn = crate::usage::db::open_db(dir.path()).unwrap();

    // Zero timeout: performs exactly one read and returns immediately without sleeping.
    let start = tokio::time::Instant::now();
    let mut zero_misses = 0usize;
    let err = poll_native_recorded_session_with(
        dir.path(),
        "marker-zero",
        std::time::Duration::ZERO,
        std::time::Duration::from_millis(50),
        |_| zero_misses += 1,
    )
    .await
    .expect_err("zero budget must fail when row is absent");
    assert_eq!(zero_misses, 1);
    assert_eq!(tokio::time::Instant::now(), start);
    assert!(err.contains("budget 0ns, 1 attempt)"), "{err}");

    // poll_interval > timeout: clamps the sleep to the remaining budget and performs a final read.
    let start = tokio::time::Instant::now();
    let mut clamped_misses = 0usize;
    let err = poll_native_recorded_session_with(
        dir.path(),
        "marker-clamped",
        std::time::Duration::from_millis(30),
        std::time::Duration::from_millis(200),
        |_| clamped_misses += 1,
    )
    .await
    .expect_err("sub-interval budget must time out after final read");
    assert_eq!(clamped_misses, 2);
    assert_eq!(
        tokio::time::Instant::now().saturating_duration_since(start),
        std::time::Duration::from_millis(30)
    );
    assert!(
        err.contains("after 30ms (budget 30ms, 2 attempts)"),
        "{err}"
    );
}

/// Docs: ce484db75532c7f0. The commit guard reads `usage.db.cc_session_id`
/// as the writer of a path. A Codex call used to be recorded under whatever the rendezvous
/// slot named, which another Codex thread sharing the ppid can stamp, so the writer came out
/// as the wrong thread. The native root on the request is the per-call identity.
#[tokio::test]
async fn native_codex_root_is_the_recorded_session_not_the_rendezvous_slot() {
    let mut wire = NativeContextWire::new("codex-mcp-client").await;
    wire.call(
        2,
        json!({}),
        json!({"command":"printf warmup","effect":"read"}),
    )
    .await;
    native_stamp_rendezvous(wire.dir.path(), "other-threads-session");
    wire.call(
        3,
        json!({"sessionId":"native-root","threadId":"native-child"}),
        json!({"command":"printf marker-own","effect":"read"}),
    )
    .await;
    // BARE id: the guard's `foreign_writer` compares usage.db's value with a trailer-stripped
    // `codex:<id>`, so a qualified `codex:native-root` here would never match it.
    assert_eq!(
        native_recorded_session(wire.dir.path(), "marker-own").await,
        "native-root"
    );
}

#[tokio::test]
async fn native_codex_root_keeps_its_bootstrap_when_a_sibling_stamps_the_slot() {
    let mut wire = NativeContextWire::new("codex-mcp-client").await;
    let meta = json!({"sessionId":"native-root","threadId":"native-root"});
    let marker = format!(
        "<!-- auto-injected get_guide('{}')",
        crate::prompts::SESSION_OPENING_GUIDE
    );
    let has_bootstrap = |response: &Value| {
        response["result"]["content"]
            .as_array()
            .expect("tool response content")
            .iter()
            .filter_map(|block| block["text"].as_str())
            .any(|text| text.contains(&marker))
    };
    let first = wire
        .call_tool(2, "tree", meta.clone(), json!({"path":"."}))
        .await;
    assert!(has_bootstrap(&first), "{first}");

    native_stamp_rendezvous(wire.dir.path(), "other-threads-session");
    let second = wire.call_tool(3, "tree", meta, json!({"path":"."})).await;
    assert!(
        !has_bootstrap(&second),
        "sibling stamp re-sent the opener: {second}"
    );
}

#[tokio::test]
async fn native_codex_interleaved_roots_are_recorded_each_under_its_own_id() {
    let mut wire = NativeContextWire::new("codex-mcp-client").await;
    wire.call(
        2,
        json!({}),
        json!({"command":"printf warmup","effect":"read"}),
    )
    .await;
    native_stamp_rendezvous(wire.dir.path(), "other-threads-session");
    for (id, root, marker) in [
        (3, "first-root", "marker-first"),
        (4, "second-root", "marker-second"),
    ] {
        wire.send(json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
            "params":{"name":"run_command",
                      "arguments":{"command":format!("sleep 0.05; printf {marker}"),"effect":"read"},
                      "_meta":{"sessionId":root,"threadId":root}}}))
            .await;
    }
    wire.recv(3).await;
    wire.recv(4).await;
    assert_eq!(
        native_recorded_session(wire.dir.path(), "marker-first").await,
        "first-root"
    );
    assert_eq!(
        native_recorded_session(wire.dir.path(), "marker-second").await,
        "second-root"
    );
}

#[tokio::test]
async fn native_attribution_is_unchanged_without_a_verified_codex_root() {
    for (index, (client, meta)) in [
        // A foreign client's `sessionId` is not a native Codex root.
        (
            "claude-code",
            json!({"sessionId":"foreign-root","threadId":"foreign-root"}),
        ),
        // A thread alone does not establish the native logical root.
        ("codex-mcp-client", json!({"threadId":"unverified-child"})),
        ("codex-mcp-client", json!({})),
    ]
    .into_iter()
    .enumerate()
    {
        let mut wire = NativeContextWire::new(client).await;
        wire.call(
            2,
            json!({}),
            json!({"command":"printf warmup","effect":"read"}),
        )
        .await;
        native_stamp_rendezvous(wire.dir.path(), "rendezvous-session");
        let marker = format!("marker-unchanged-{index}");
        wire.call(
            3,
            meta,
            json!({"command":format!("printf {marker}"),"effect":"read"}),
        )
        .await;
        assert_eq!(
            native_recorded_session(wire.dir.path(), &marker).await,
            "rendezvous-session",
            "{client}"
        );
    }
}

/// An asserted principal (the companion's stamp) or `_meta` conversation is per-call too, and
/// the only source that separates a subagent from its parent, so it outranks the native Codex
/// root. A wrong fix `native_root.or(asserted_session)` records the bare root instead.
#[tokio::test]
async fn native_codex_root_does_not_outrank_an_asserted_principal_or_conversation() {
    for (index, (asserted, expected)) in [
        (
            json!({"dev.codescout.mcp/agentId":"principal-session/agent-a"}),
            "principal-session/agent-a",
        ),
        (
            json!({"_meta":{"dev.codescout.mcp/conversationId":"asserted-conversation"}}),
            "asserted-conversation",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let mut wire = NativeContextWire::new("codex-mcp-client").await;
        wire.call(
            2,
            json!({}),
            json!({"command":"printf warmup","effect":"read"}),
        )
        .await;
        native_stamp_rendezvous(wire.dir.path(), "rendezvous-session");
        let marker = format!("marker-asserted-{index}");
        let mut meta = json!({"sessionId":"native-root","threadId":"native-child"});
        let mut arguments = json!({"command":format!("printf {marker}"),"effect":"read"});
        match asserted {
            Value::Object(map) if map.contains_key("_meta") => {
                meta.as_object_mut()
                    .unwrap()
                    .extend(map["_meta"].as_object().unwrap().clone());
            }
            Value::Object(map) => arguments.as_object_mut().unwrap().extend(map),
            _ => unreachable!(),
        }
        wire.call(3, meta, arguments).await;
        assert_eq!(
            native_recorded_session(wire.dir.path(), &marker).await,
            expected,
            "{expected}"
        );
    }
}

/// A Codex call whose native id does not parse yields `NativeInvocation::Invalid`, which is
/// not a root: the recorder falls through to the order it always had.
#[tokio::test]
async fn native_codex_invalid_root_falls_through_to_the_rendezvous_slot() {
    for (index, meta) in [
        json!({"sessionId":"","threadId":"native-child"}),
        json!({"sessionId":42,"threadId":"native-child"}),
    ]
    .into_iter()
    .enumerate()
    {
        let mut wire = NativeContextWire::new("codex-mcp-client").await;
        wire.call(
            2,
            json!({}),
            json!({"command":"printf warmup","effect":"read"}),
        )
        .await;
        native_stamp_rendezvous(wire.dir.path(), "rendezvous-session");
        let marker = format!("marker-invalid-{index}");
        wire.call(
            3,
            meta,
            json!({"command":format!("printf {marker}"),"effect":"read"}),
        )
        .await;
        assert_eq!(
            native_recorded_session(wire.dir.path(), &marker).await,
            "rendezvous-session",
            "{index}"
        );
    }
}

/// A refused `workspace=` pin is recorded too (`refuse_pin`), and must rank the native Codex
/// root like any other row: otherwise a refused Codex row carries the foreign rendezvous
/// session while its siblings carry the root.
#[tokio::test]
async fn native_codex_root_is_recorded_for_a_refused_pin() {
    let mut wire = NativeContextWire::new("codex-mcp-client").await;
    wire.call(
        2,
        json!({}),
        json!({"command":"printf warmup","effect":"read"}),
    )
    .await;
    native_stamp_rendezvous(wire.dir.path(), "other-threads-session");
    let missing = wire.dir.path().join("no-such-workspace");
    let response = wire
        .call(
            3,
            json!({"sessionId":"native-root","threadId":"native-child"}),
            json!({"command":"printf marker-refused","effect":"read",
                   "workspace":missing.to_string_lossy()}),
        )
        .await;
    assert!(
        response.to_string().contains("no-such-workspace"),
        "the pin must have been refused: {response}"
    );
    assert_eq!(
        native_recorded_session(wire.dir.path(), "marker-refused").await,
        "native-root"
    );
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn stock_observer_wire_records_pinned_effects_and_rootless_api_calls() {
    use crate::observations::store::{disable, enable, read_store, Limits};
    let mut wire = NativeContextWire::new("codex-mcp-client").await;
    // Observe an actual Git checkout, not the server's startup/default project.
    let pinned = tempfile::tempdir().unwrap();
    git2::Repository::init(pinned.path()).unwrap();
    enable(pinned.path()).unwrap();
    for (id, path, meta) in [
        (
            2,
            "rooted.txt",
            json!({"sessionId":"native-root","threadId":"native-child","callId":"rooted","x-codex-turn-metadata":{"session_id":"native-root","thread_id":"native-child","turn_id":"turn"}}),
        ),
        (3, "api.txt", json!({"threadId":"api-child","callId":"api"})),
    ] {
        wire.send(json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{
            "name":"create_file","arguments":{"workspace":pinned.path(),"path":path,"content":"wire-private-canary"},"_meta":meta
        }})).await;
        let result = wire.recv(id).await;
        assert!(result.get("error").is_none(), "{result}");
        assert_eq!(
            std::fs::read_to_string(pinned.path().join(path)).unwrap(),
            "wire-private-canary"
        );
    }
    let r = read_store(pinned.path(), Limits::default());
    let committed: Vec<_> = r
        .records
        .iter()
        .filter(|r| r.targets.iter().any(|t| t.phase == "committed"))
        .collect();
    // Activating a new project also writes its ignore lines to `.git/info/exclude` through
    // atomic_write.
    let paths: std::collections::BTreeSet<_> = committed
        .iter()
        .flat_map(|r| {
            r.targets
                .iter()
                .filter(|t| t.phase == "committed")
                .map(|t| {
                    std::path::Path::new(&t.path)
                        .file_name()
                        .unwrap()
                        .to_str()
                        .unwrap()
                })
        })
        .collect();
    assert_eq!(
        paths,
        std::collections::BTreeSet::from(["exclude", "rooted.txt", "api.txt"])
    );
    assert_eq!(committed.len(), 3);
    let rooted = committed
        .iter()
        .find(|r| r.native_call_id.as_deref() == Some("rooted"))
        .unwrap();
    assert_eq!(
        rooted.caller.principal.as_deref(),
        Some("codex:native-root")
    );
    assert_eq!(rooted.caller.thread_id.as_deref(), Some("native-child"));
    let api = committed
        .iter()
        .find(|r| r.native_call_id.as_deref() == Some("api"))
        .unwrap();
    assert_eq!(api.caller.principal, None);
    assert_eq!(api.caller.thread_id.as_deref(), Some("api-child"));
    assert!(r
        .records
        .iter()
        .all(|r| r.workspace == pinned.path().to_str().unwrap()));
    assert!(!serde_json::to_string(&r)
        .unwrap()
        .contains("wire-private-canary"));

    wire.send(json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{
        "name":"create_file","arguments":{"workspace":pinned.path(),"path":"rooted.txt","content":"refusal-private-canary"},
        "_meta":{"sessionId":"native-root","threadId":"native-child","callId":"refused"}
    }})).await;
    let refused = wire.recv(4).await;
    assert!(refused.get("error").is_none(), "{refused}");
    assert_eq!(refused["result"]["isError"], false);
    let r = read_store(pinned.path(), Limits::default());
    assert!(r
        .records
        .iter()
        .any(|r| r.native_call_id.as_deref() == Some("refused")
            && r.event == "result-observed"
            && r.outcome == "refused"));
    assert!(!r
        .records
        .iter()
        .any(|r| r.native_call_id.as_deref() == Some("refused")
            && r.targets.iter().any(|t| t.phase == "committed")));

    let count = r.records.len();
    disable(pinned.path()).unwrap();
    wire.send(json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{
        "name":"create_file","arguments":{"workspace":pinned.path(),"path":"disabled.txt","content":"still works"},
        "_meta":{"sessionId":"native-root","callId":"disabled"}
    }})).await;
    let disabled = wire.recv(5).await;
    assert!(disabled.get("error").is_none(), "{disabled}");
    assert_eq!(
        std::fs::read_to_string(pinned.path().join("disabled.txt")).unwrap(),
        "still works"
    );
    assert_eq!(
        read_store(pinned.path(), Limits::default()).records.len(),
        count
    );
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn stock_observer_records_both_cancel_arms_before_connection_close() {
    use crate::observations::{
        server::{observe_call, LocalInvocationId, ObservationContext},
        store::{enable, read_store, Limits},
    };
    for timeout in [None, Some(30)] {
        let root = tempfile::tempdir().unwrap();
        git2::Repository::init(root.path()).unwrap();
        enable(root.path()).unwrap();
        let token = tokio_util::sync::CancellationToken::new();
        let cancel = token.clone();
        let path = root.path().to_path_buf();
        let (started, ready) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async move {
            observe_call(
                ObservationContext::from_meta(Some(path), None, None),
                LocalInvocationId::new("cancel-connection", 0),
                "run_command",
                &json!({}),
                async {
                    CodeScoutServer::race_against_cancel(
                        async {
                            started.send(()).unwrap();
                            std::future::pending::<Result<Vec<Content>, anyhow::Error>>().await
                        },
                        token,
                        timeout,
                        "run_command",
                        (),
                    )
                    .await
                    .map(CallToolResult::success)
                    .map_err(|e| McpError::internal_error(e.to_string(), None))
                },
            )
            .await
        });
        ready.await.unwrap();
        cancel.cancel();
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        assert!(
            !task.is_finished(),
            "the legacy cancellation response suppression must remain unchanged"
        );
        let before_close = read_store(root.path(), Limits::default());
        assert!(
            before_close
                .records
                .iter()
                .any(|r| r.outcome == "missing-terminal"),
            "timeout={timeout:?}: cancellation diagnostics must not wait for connection teardown"
        );
        task.abort();
        let _ = task.await;
        assert_eq!(
            read_store(root.path(), Limits::default())
                .records
                .iter()
                .filter(|r| r.outcome == "missing-terminal")
                .count(),
            1
        );
    }
}

/// Kills the recorded pid on drop, so a failing assertion cannot leak the probe's `sleep`.
#[cfg(unix)]
struct KillPidOnDrop(Option<i32>);

#[cfg(unix)]
impl Drop for KillPidOnDrop {
    fn drop(&mut self) {
        if let Some(pid) = self.0 {
            // SAFETY: a plain SIGKILL to a pid this test read from its own probe's pidfile.
            unsafe { libc::kill(pid, libc::SIGKILL) };
        }
    }
}

/// An interactive call the user ends (an empty answer) must stop the whole process group, not
/// only the shell: a background child of the command may not outlive the call.
#[cfg(unix)]
#[tokio::test]
async fn an_interactive_cancel_leaves_no_descendant_of_the_command_alive() {
    let mut wire = NativeContextWire::new("test-client").await;
    wire.elicit_reply = json!({"action":"accept","content":{"input":""}});
    let pidfile = wire.dir.path().join("descendant.pid");
    // The shell is not the last command (`wait`), so it does not exec: the `sleep` is a
    // descendant that only a group signal reaches.
    let command = format!(
        "sleep 4242 & echo $! > '{}'; echo ready; wait",
        pidfile.display()
    );
    let response = wire
        .call(
            2,
            json!({}),
            json!({"command":command,"interactive":true,"effect":"read"}),
        )
        .await;
    assert!(
        wire.elicit_asked >= 1,
        "the call never reached the elicitation: {response}"
    );
    let pid: i32 = std::fs::read_to_string(&pidfile)
        .expect("the command wrote its child's pid before the call returned")
        .trim()
        .parse()
        .unwrap();
    let _cleanup = KillPidOnDrop(Some(pid));

    // The group is signalled with SIGTERM at once and SIGKILL after a grace; poll, no fixed wait.
    let gone = async {
        // SAFETY: signal 0 only tests that the pid exists.
        while unsafe { libc::kill(pid, 0) } == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
    };
    let ended = tokio::time::timeout(std::time::Duration::from_secs(5), gone)
        .await
        .is_ok();
    assert!(
        ended,
        "descendant sleep (pid {pid}) is still alive after the interactive call ended"
    );
}

/// Codex runs one server per subagent, so a Codex call names no agent here and is
/// given no root, whatever stamp it carries.
#[tokio::test]
async fn a_stamped_codex_call_names_no_agent_and_gets_no_root() {
    const PRINCIPAL: &str = "native-root/agent-a";
    let (dir, mut server) = make_server().await;
    std::fs::write(dir.path().join("marker.txt"), "default-marker\n").unwrap();
    let other = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(other.path().join(".codescout")).unwrap();
    std::fs::write(other.path().join("marker.txt"), "root-marker\n").unwrap();
    server
        .agent
        .set_principal_root(PRINCIPAL, other.path().to_path_buf())
        .await;
    let probe = std::sync::Arc::new(super::tests::CallerProbe::default());
    server.tools.push(probe.clone());

    let mut wire = NativeContextWire::serve("codex-mcp-client", dir, server).await;
    let meta = json!({"sessionId":"native-root","threadId":"native-child","callId":"c"});
    let mut text = String::new();
    for (id, name, arguments) in [
        (
            2,
            "caller_probe",
            json!({"dev.codescout.mcp/agentId": PRINCIPAL}),
        ),
        (
            3,
            "read_file",
            json!({"path":"marker.txt","dev.codescout.mcp/agentId": PRINCIPAL}),
        ),
    ] {
        wire.send(
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{
                "name":name,"arguments":arguments,"_meta":meta
            }}),
        )
        .await;
        text = wire.recv(id).await.to_string();
    }

    // No `sessionId`: not a parsed Codex invocation, and still a Codex client.
    wire.send(
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{
            "name":"caller_probe",
            "arguments":{"dev.codescout.mcp/agentId": PRINCIPAL},
            "_meta":{"callId":"c"}
        }}),
    )
    .await;
    wire.recv(4).await;

    assert_eq!(*probe.seen.lock().unwrap(), vec![None, None]);
    assert!(text.contains("default-marker"), "{text}");
}
