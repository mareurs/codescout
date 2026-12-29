pub(crate) mod attribution_outcome;
pub(crate) mod completeness_cause;
pub(crate) mod concept_rows;
pub mod db;
pub(crate) mod deliveries;
pub(crate) mod door;
pub(crate) mod job_ends;
pub(crate) mod observed;

/// What every `tool_calls` reader must say beside a count or a zero.
///
/// The recorder is mounted on the MCP server boundary (`UsageRecorder` is reached
/// only from codescout's own dispatch), so no MCP recorder records a native harness
/// tool. The `codescout box at` hook writes a `native:<Tool>` row for a native `Read`,
/// `Edit` or `Write` it ran after, and the readers keep those rows out of the MCP counts.
/// A zero for a native tool reads as "never used" when the truth is "never
/// recorded". One constant so the readers (`doctor://tool-usage`, the dashboard
/// `/api/usage`) cannot drift apart.
/// docs/issues/archive/2026-09-01-tool-call-recorder-cannot-see-the-arm-under-evaluation.md
pub const RECORDER_SCOPE: &str = "codescout MCP calls only; native Read, Edit and Write are \
    recorded apart as native:<Tool> rows when the codescout box at hook ran; native Grep, Glob, \
    Bash, Agent and WebFetch are not recorded";

use crate::agent::Agent;
use anyhow::Result;
use rmcp::model::Content;
use serde_json::Value;
use std::time::Instant;

/// The build a dropped-row line names: the `sha`, with `+dirty` when the tree was not clean.
pub(crate) fn build_label() -> String {
    let build = db::BuildProvenance::current();
    format!("{}{}", build.sha, if build.dirty { "+dirty" } else { "" })
}

/// One line of `usage-dropped-rows.log`, newline included: `started_at`, tool, pin (`-` when
/// none), the error chain, the process id, the build and `wait_ms`, separated by tabs. The server's
/// recorder and the door write the same line through this function, so the two cannot drift; the
/// tool name tells a reader which one dropped the row (the door's carries the `call:` prefix).
pub(crate) fn dropped_row_line(
    started_at: &str,
    tool_name: &str,
    pin: Option<&std::path::Path>,
    chain: &str,
    pid: u32,
    build: &str,
    wait_ms: u128,
) -> String {
    let pin = pin.map_or_else(|| "-".to_string(), |p| p.display().to_string());
    format!("{started_at}\t{tool_name}\t{pin}\t{chain}\t{pid}\t{build}\t{wait_ms}\n")
}

/// Failure from [`UsageRecorder::write_content`], carrying the resolved database root when
/// project resolution succeeded so [`UsageRecorder::note_dropped_row`] writes beside the exact
/// `usage.db` that lost the row without re-resolving.
struct WriteFailure {
    db_root: Option<std::path::PathBuf>,
    error: anyhow::Error,
}

pub struct UsageRecorder {
    agent: Agent,
    debug: bool,
    /// This MCP server process's own id.
    session_id: String,
    /// The Claude Code session id, resolved by the server and passed in.
    ///
    /// This used to be read here from `.codescout/cc_session_id` on every write.
    /// That file is per-PROJECT, so two concurrent Claude Code sessions both
    /// recorded under whichever id was written last, and every per-session
    /// figure silently merged them. The server already resolves this correctly
    /// (`CLAUDE_CODE_SESSION_ID` first, which is per-process); taking it from
    /// there gives the value one resolution site instead of two that drifted.
    /// docs/issues/archive/2026-08-16-usage-db-attributes-calls-to-a-shared-session-id-file.md
    ///
    /// **This field holds two different kinds of value and the column named after it
    /// cannot say which.** The server passes the asserted principal or conversation when the
    /// request carries one, else the request's native Codex root, else the rendezvous slot's
    /// session, else the construction-time id. The principal is the companion's
    /// composed `<session>/<agent>` token when one was stamped and a bare
    /// session id otherwise — measured 2026-09-20, 1,873 of 68,988 rows in this
    /// checkout's db carry the composed form. That is why `agent_id` below is its own
    /// field rather than something a consumer recovers by splitting this one: doing so
    /// needs a `/` sniff nothing documents, and a consumer grouping by this column
    /// files a subagent apart from its own parent's session without noticing.
    cc_session_id: String,
    /// The `agent_id` half of the principal, split from the companion's stamp by the
    /// server and passed in already-resolved — one resolution site, for the reason the
    /// field above records.
    ///
    /// `None` covers a parent (whose `PreToolUse` payload carries no `agent_id` at all)
    /// and every client without the companion installed, and the two are not
    /// distinguishable here. The ADR accepts that plugin dependency as a product
    /// decision, so this degrades to the previous behaviour rather than erroring.
    /// docs/boxes/knowledge/adr/2026-11-23-a-subagent-is-a-principal-its-identity-is-the-session-id.md
    agent_id: Option<String>,
    /// The `claudecode/toolUseId` the server read from this request's `_meta`, if any.
    /// Record-only — see `db::MeasurementLinkage`.
    tool_use_id: Option<String>,
    /// The `clientInfo.name` of the MCP client that made the call, set by the server through
    /// `with_client`. Record-only; `None` when the caller did not set it.
    client_name: Option<String>,
    /// Test-only override for `db::open_db`'s 5 s busy wait so lock-contention tests
    /// exercise the real SQLite busy-timeout and retry path without waiting 10 s each.
    #[cfg(test)]
    open_wait: Option<std::time::Duration>,
}

impl UsageRecorder {
    pub fn new(
        agent: Agent,
        debug: bool,
        session_id: String,
        cc_session_id: String,
        agent_id: Option<String>,
        tool_use_id: Option<String>,
    ) -> Self {
        Self {
            agent,
            debug,
            session_id,
            cc_session_id,
            agent_id,
            tool_use_id,
            client_name: None,
            #[cfg(test)]
            open_wait: None,
        }
    }

    #[cfg(test)]
    fn with_open_wait(mut self, wait: std::time::Duration) -> Self {
        self.open_wait = Some(wait);
        self
    }

    /// The root whose `.codescout/usage.db` owns telemetry for `project_root`:
    /// the main checkout when `project_root` is a linked worktree (a worktree is deleted at the
    /// end of its life, taking its own `.codescout/` with it), else `project_root` itself.
    /// docs/issues/archive/2026-08-20-worktree-removal-deletes-its-usage-telemetry.md
    fn db_root_of(project_root: &std::path::Path) -> std::path::PathBuf {
        crate::util::path_security::worktree_main_root(project_root)
            .unwrap_or_else(|| project_root.to_path_buf())
    }

    fn open_db(&self, db_root: &std::path::Path) -> Result<rusqlite::Connection> {
        #[cfg(test)]
        if let Some(wait) = self.open_wait {
            return db::open_db_waiting(db_root, wait);
        }
        db::open_db(db_root)
    }
    /// Name the MCP client that made this call (`clientInfo.name` from the `initialize`
    /// handshake), so the row says which harness produced it. A builder method, not a `new`
    /// argument: the client is known only at the server's call site, and `new` has many other
    /// callers that have no handshake.
    pub fn with_client(mut self, client_name: Option<String>) -> Self {
        self.client_name = client_name;
        self
    }

    /// Record a tool call's telemetry against the project named by
    /// `workspace_override`, falling back to the session default when `None`.
    /// The pin MUST match the one the tool body itself resolved, or a pinned
    /// call's stats land in the wrong project's `usage.db` (see
    /// `docs/issues/archive/2026-07-09-residual-workspace-pin-gaps-post-edit-code-fix.md`,
    /// finding 4).
    pub async fn record_content<F, Fut>(
        &self,
        tool_name: &str,
        input: &Value,
        workspace_override: Option<&std::path::Path>,
        f: F,
    ) -> Result<Vec<Content>>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<Vec<Content>>>,
    {
        // Captured HERE, beside the monotonic clock, because this is the only point
        // that observes the call's start. `write_content` stamps `called_at` after
        // `f().await` AND after its own `open_db`, so the start is not recoverable
        // downstream as `called_at - latency_ms` — see the `started_at` migration.
        self.record_content_since(
            tool_name,
            input,
            workspace_override,
            db::now_timestamp(),
            Instant::now(),
            f,
        )
        .await
    }

    /// Like [`Self::record_content`], using caller-supplied `started_at` and monotonic `start`
    /// so pre-lock warmup work and write-lock wait done before entering the recorder are
    /// included in `latency_ms`.
    pub async fn record_content_since<F, Fut>(
        &self,
        tool_name: &str,
        input: &Value,
        workspace_override: Option<&std::path::Path>,
        started_at: String,
        start: Instant,
        f: F,
    ) -> Result<Vec<Content>>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<Vec<Content>>>,
    {
        // The delivery sink is scoped around exactly this call's future, and drained
        // inside the scope because a task-local is gone once it ends. `f()` is awaited
        // inline on this task, so `call_content`'s fan-out runs inside the scope. It
        // starts at `None`, never `Some(vec![])`: a call whose fan-out never ran must
        // record NULL, not a claim that it ran and delivered nothing.
        //
        // The observed-effect sink (`observed`) is scoped the same way, for the same
        // reasons: a fresh `None` per call, drained inside the scope. NULL is "nothing was
        // observed"; only `run_command` calls that declared `read` ever write it.
        let (((((result, delivered), observed_changed), attribution), cause), concept) =
            concept_rows::CONCEPT_SINK
                .scope(std::cell::RefCell::new(None), async {
                    let out = completeness_cause::CAUSE_SINK
                        .scope(std::cell::RefCell::new(None), async {
                            let out = attribution_outcome::ATTRIBUTION_SINK
                                .scope(std::cell::RefCell::new(None), async {
                                    let out = observed::OBSERVED_SINK
                                        .scope(std::cell::RefCell::new(None), async {
                                            let out = deliveries::DELIVERY_SINK
                                                .scope(std::cell::RefCell::new(None), async {
                                                    let r = f().await;
                                                    (
                                                        r,
                                                        deliveries::DELIVERY_SINK
                                                            .with(|s| s.borrow_mut().take()),
                                                    )
                                                })
                                                .await;
                                            (out, observed::OBSERVED_SINK.with(|s| *s.borrow()))
                                        })
                                        .await;
                                    // The attribution sink is the third of the same shape: a fresh `None`
                                    // per call, drained inside its scope. NULL is "the engine did not
                                    // start"; only a `run_command` that reached the engine ever writes it.
                                    (
                                        out,
                                        attribution_outcome::ATTRIBUTION_SINK.with(|s| *s.borrow()),
                                    )
                                })
                                .await;
                            // The cause sink is the fourth of the same shape: a fresh `None` per call,
                            // drained inside its scope. NULL is "no cause recorded": the answer carried
                            // no warning, or its tool does not name one yet.
                            (out, completeness_cause::CAUSE_SINK.with(|s| *s.borrow()))
                        })
                        .await;
                    // The concept sink is the fifth of the same shape: a fresh `None` per call,
                    // drained inside its scope. No row is "no concept decision was made".
                    (
                        out,
                        concept_rows::CONCEPT_SINK.with(|s| s.borrow_mut().take()),
                    )
                })
                .await;
        let latency_ms = start.elapsed().as_millis() as i64;
        let deliveries_json = deliveries::to_column(&delivered);
        // Best-effort — never let recording fail the tool call. A failed write still leaves a
        // trace: a silent gap makes every rate over `tool_calls` wrong with no sign of it.
        let attempt = std::time::Instant::now();
        if let Err(failure) = self
            .write_content(
                tool_name,
                &started_at,
                latency_ms,
                input,
                workspace_override,
                &result,
                deliveries_json.as_deref(),
                observed_changed,
                attribution,
                cause,
                concept.as_ref(),
            )
            .await
        {
            self.note_dropped_row(
                tool_name,
                &started_at,
                workspace_override,
                failure.db_root,
                &failure.error,
                attempt.elapsed().as_millis(),
            )
            .await;
        }
        result
    }

    /// Write the row for a call whose future was dropped before [`Self::record_content`] could:
    /// the server's own timeout. The caller measures `started_at` and `latency_ms` itself,
    /// because the clock inside `record_content` is in the future that was dropped, and a row
    /// that said 0 ms for a call held for the whole timeout would hide the one fact worth having.
    ///
    /// Best-effort, like every write here: a failure is traced by `note_dropped_row` and never
    /// raised, and the answer is untouched. No delivery, observed-effect, attribution, cause or concept data
    /// exists for an abandoned call, so those
    /// columns stay NULL.
    /// docs/issues/archive/2026-11-08-cancelled-and-timed-out-calls-leave-no-usage-row.md
    pub async fn record_abandoned(
        &self,
        tool_name: &str,
        started_at: &str,
        latency_ms: i64,
        input: &Value,
        workspace_override: Option<&std::path::Path>,
        error: anyhow::Error,
    ) {
        let result: Result<Vec<Content>> = Err(error);
        let attempt = std::time::Instant::now();
        if let Err(failure) = self
            .write_content(
                tool_name,
                started_at,
                latency_ms,
                input,
                workspace_override,
                &result,
                None,
                None,
                None,
                None,
                None,
            )
            .await
        {
            self.note_dropped_row(
                tool_name,
                started_at,
                workspace_override,
                failure.db_root,
                &failure.error,
                attempt.elapsed().as_millis(),
            )
            .await;
        }
    }

    /// Leave a trace of a row that could not be written. The call itself is untouched.
    ///
    /// Two sinks, both best-effort: a `warn!` (stderr, which the MCP client captures) and one
    /// line in `<db root>/.codescout/usage-dropped-rows.log`, beside the `usage.db` that lost
    /// the row — a plain file a person can read when the database is the thing that failed.
    /// `<db root>` is resolved the same way `write_content` picks the database (honoring
    /// `workspace_override` and resolving a linked worktree to its main checkout), falling back
    /// to the focused project's database root when the pinned workspace itself could not be
    /// resolved. Never creates `.codescout/` or any parent directory.
    ///
    /// The line is `started_at`, tool, pin (`-` when none), the error chain with its newlines
    /// folded, then three fields that name the writer: the process id, the build (`sha`, with
    /// `+dirty` when the tree was not clean) and `wait_ms`, the total elapsed recording time,
    /// including any retry. A database error includes the failed attempt's start time and stage
    /// in its chain.
    /// docs/boxes/quality/bugs/2026-11-22-concurrent-calls-that-carry-a-workspace-pin-leave-no-usage.md
    /// docs/boxes/quality/bugs/2026-12-28-a-dropped-usage-row-s-line-goes-to-the-focused-project-s.md
    async fn note_dropped_row(
        &self,
        tool_name: &str,
        started_at: &str,
        workspace_override: Option<&std::path::Path>,
        resolved_db_root: Option<std::path::PathBuf>,
        error: &anyhow::Error,
        wait_ms: u128,
    ) {
        let chain = format!("{error:#}").replace(['\n', '\r', '\t'], " ");
        let build = build_label();
        tracing::warn!(
            tool = tool_name,
            pin = ?workspace_override,
            error = %chain,
            wait_ms = wait_ms as u64,
            build = %build,
            "usage row dropped: the call answered but its row was not written"
        );
        let db_root = match resolved_db_root {
            Some(root) => root,
            None => {
                let Some(focused) = self.agent.project_root().await else {
                    return;
                };
                Self::db_root_of(&focused)
            }
        };
        let dir = db_root.join(".codescout");
        if !tokio::fs::metadata(&dir).await.is_ok_and(|m| m.is_dir()) {
            return;
        }
        let line = dropped_row_line(
            started_at,
            tool_name,
            workspace_override,
            &chain,
            std::process::id(),
            &build,
            wait_ms,
        );
        let Ok(mut file) = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("usage-dropped-rows.log"))
            .await
        else {
            return;
        };
        // `tokio::fs::File` buffers a write on a blocking thread; dropped unflushed, the line is lost.
        if tokio::io::AsyncWriteExt::write_all(&mut file, line.as_bytes())
            .await
            .is_ok()
        {
            let _ = tokio::io::AsyncWriteExt::flush(&mut file).await;
        }
    }

    // Eleven parameters since `concept` joined; `db::write_record`, which
    // this feeds, carries the same allow.
    #[allow(clippy::too_many_arguments)]
    async fn write_content(
        &self,
        tool_name: &str,
        started_at: &str,
        latency_ms: i64,
        input: &Value,
        workspace_override: Option<&std::path::Path>,
        result: &Result<Vec<Content>>,
        deliveries_json: Option<&str>,
        observed_changed: Option<bool>,
        attribution: Option<attribution_outcome::Recorded>,
        cause: Option<completeness_cause::Cause>,
        concept: Option<&crate::concept_search::Decision>,
    ) -> std::result::Result<(), WriteFailure> {
        let (project_root, head_sha) = self
            .agent
            .with_project_at(workspace_override, |p| {
                Ok((p.root.clone(), p.head_sha.clone()))
            })
            .await
            .map_err(|error| WriteFailure {
                db_root: None,
                error,
            })?;
        // A worktree is deleted at the end of its life, taking its OWN
        // `.codescout/usage.db` with it — durable telemetry cannot live there.
        // Write it into the main checkout's db instead, tagged with the
        // worktree's own root in the `project_root` column below (unchanged),
        // so it stays distinguishable and queryable after the worktree is gone.
        // docs/issues/archive/2026-08-20-worktree-removal-deletes-its-usage-telemetry.md
        let db_root = Self::db_root_of(&project_root);
        let (outcome, overflowed, error_msg) = classify_content_result(result);

        // Friction fields (Phase 1 of the legibility probe).
        let is_friction = overflowed || outcome != "success";
        let friction_target = if is_friction {
            extract_friction_target(input)
        } else {
            None
        };
        let overflow_tokens = if overflowed {
            extract_overflow_tokens(result)
        } else {
            None
        };
        let err_family = error_msg
            .as_deref()
            .and_then(|m| db::normalize_err_family(tool_name, m));
        let project_root_str = project_root.to_string_lossy().to_string();

        // Buffer linkage. Both are extracted unconditionally, NOT behind `self.debug`
        // like `output_json` below — that is the whole reason they are
        // columns rather than something a query derives. With debug off, neither the
        // emitted handle nor the referenced ones survive anywhere else, and the join
        // loses both of its sides.
        // Not behind `overflowed` either: a background start hands out an `@bg_*` handle and
        // is no overflow.
        let emitted_output_id = extract_emitted_output_id(result);
        let read_output_ids = extract_read_output_ids(input);

        // Recorded with or without `--debug` (decided 2026-11-02, bug 20d94ebc7deec094): a row
        // that cannot say what was asked makes every query over `input_json` answer for a
        // fraction of the calls, with no sign of the gap. `output_json` below stays debug-only.
        let input_json = serde_json::to_string(input).ok();

        let output_json = if self.debug {
            match result {
                Ok(blocks) => serde_json::to_string(blocks).ok(),
                Err(e) => Some(serde_json::json!({"error": e.to_string()}).to_string()),
            }
        } else {
            None
        };

        // Resolved once by the server, not re-derived here — see the field doc.
        let cc_session_id = Some(self.cc_session_id.as_str()).filter(|s| !s.is_empty());

        // Facts about the result, recorded with or without `--debug`: the size of what the
        // caller received and, for `run_command`, its stated exit code and timeout.
        let facts = result_facts(tool_name, result);

        use anyhow::Context as _;

        let write = || -> Result<_> {
            let attempt_started_at = db::now_timestamp();
            let conn = self.open_db(&db_root).with_context(|| {
                format!("opening usage database (attempt started {attempt_started_at} UTC)")
            })?;
            db::write_record(
                &conn,
                tool_name,
                latency_ms,
                outcome,
                overflowed,
                error_msg.as_deref(),
                // The sha AND its dirty bit, as one value. Passing the bare sha env var here
                // is what BL-24 was: a lone sha is not an identity, and a `&str` routes
                // through `From<&str>`, which assumes the tree was clean. Pinned by
                // `db::tests::the_recorder_never_assumes_a_clean_build`, which scans this
                // file — so do not name that env var here, even in a comment.
                db::BuildProvenance::current(),
                head_sha.as_deref(),
                &self.session_id,
                input_json.as_deref(),
                output_json.as_deref(),
                cc_session_id,
                friction_target.as_deref(),
                overflow_tokens,
                err_family,
                Some(project_root_str.as_str()),
                Some(started_at),
                // Resolved once by the server from the companion's principal stamp, exactly
                // as `cc_session_id` above and for the reason its doc names — a second
                // resolution site is the defect that field already paid for.
                self.agent_id.as_deref(),
                db::BufferLinkage {
                    emitted: emitted_output_id.as_deref(),
                    reads: read_output_ids.as_deref(),
                },
                // `effect_class`: no caller declares an effect, so nothing is written. The column
                // stays for the rows that hold one (see its migration in `db::open_db`).
                None,
                // Extracted unconditionally, never behind `self.debug` — same rationale as
                // the buffer linkage above: this is a column, not something a debug-only
                // query could derive after the fact.
                db::MeasurementLinkage {
                    tool_use_id: self.tool_use_id.as_deref(),
                    // Drained from the task-local sink by `record_content`, never
                    // behind `self.debug`, for the same reason as `tool_use_id`.
                    deliveries_json,
                    observed_changed,
                    // Drained from the task-local attribution sink by `record_content`, never
                    // behind `self.debug`, for the same reason: a column, not a debug-only fact.
                    attribution_outcome: attribution.map(|r| r.outcome.as_column()),
                    attribution_ms: attribution.map(|r| r.elapsed_ms),
                    output_bytes: facts.output_bytes,
                    command_exit: facts.command_exit,
                    command_timed_out: facts.command_timed_out,
                    command_held: facts.command_held,
                    // Drained from the task-local cause sink by `record_content`, never behind
                    // `self.debug`: the delivered text of a Text tool hides the warning's key.
                    completeness_cause: cause.map(|c| c.as_column()),
                    client_name: self.client_name.as_deref(),
                },
            )
            .with_context(|| {
                format!("inserting usage row (attempt started {attempt_started_at} UTC)")
            })?;
            Ok(conn)
        };
        let conn = match write() {
            Err(error)
                if matches!(
                    error.downcast_ref::<rusqlite::Error>(),
                    Some(rusqlite::Error::SqliteFailure(code, _))
                        if matches!(
                            code.code,
                            rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                        )
                ) =>
            {
                // The row was not inserted. Give a competing writer a chance to release
                // the lock before allowing one more attempt, without re-running the tool.
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
                write()
            }
            result => result,
        }
        .map_err(|error| WriteFailure {
            db_root: Some(db_root.clone()),
            error,
        })?;
        // A background start: the job ends later, so its row cannot hold the exit now. Hand the
        // row to `job_ends`, which writes the exit when the supervisor reports it, or now when
        // the job has already ended.
        let call_id = conn.last_insert_rowid();
        if let Some(key) = &facts.command_job {
            job_ends::row_written(&conn, key, &db_root, call_id);
        }
        // Best-effort and last: a failed concept row is logged, never raised, so it can
        // neither fail the call nor turn the saved `tool_calls` row into a reported drop.
        if let Some(d) = concept {
            if let Err(error) = concept_rows::row_written(&conn, d, call_id) {
                tracing::warn!(%error, "concept_searches row not written");
            }
        }
        Ok(())
    }
}

/// The semantic refusal sentinel shared by usage and stock observations.
pub(crate) fn recoverable_message(value: &Value) -> Option<&str> {
    value.get("error").and_then(Value::as_str)
}

/// The outcome and message `usage.db` records for a failed call: `"recoverable_error"`
/// when `e` is a [`RecoverableError`], else `"error"`, with `e.to_string()`.
///
/// One site, so the MCP recorder ([`classify_content_result`]) and the door
/// (`door::record_call`) cannot tell the two apart differently. It downcasts only the
/// host type; a librarian-side error has to be bridged first
/// (`crate::librarian::adapter::bridge_recoverable_error`).
///
/// [`RecoverableError`]: crate::error::RecoverableError
pub(crate) fn classify_error(e: &anyhow::Error) -> (&'static str, String) {
    let outcome = if e.downcast_ref::<crate::error::RecoverableError>().is_some() {
        "recoverable_error"
    } else {
        "error"
    };
    (outcome, e.to_string())
}

/// Classify a tool call's outcome for `usage.db`.
///
/// **The `Err` arm has to downcast, because this runs BEFORE the router that
/// would otherwise tell it.** `route_tool_error` (`src/server.rs`) is what turns
/// a [`RecoverableError`] into an `isError: false` response, and it runs after
/// [`UsageRecorder::record_content`] has already written the row. Classifying
/// every `Err` as `"error"` therefore made `recoverable_error` unreachable in
/// production: the column is documented and queried as a three-value taxonomy
/// and held two, so a guard firing correctly and a hard failure were the same
/// value, and two queries filtering on the third returned nothing without
/// saying so.
///
/// The `Ok` arm below can still emit `"recoverable_error"`, but only for a tool
/// returning `Ok(content)` whose JSON body carries a top-level `error` key. No
/// live tool does that. Codescout's recoverable errors travel as `Err`, which is
/// why that arm's existence read as coverage while the value never appeared in 57k rows.
///
/// [`RecoverableError`]: crate::error::RecoverableError
///
/// docs/issues/archive/2026-09-02-recoverable-error-outcome-is-unreachable-in-production.md
pub(crate) fn classify_content_result(
    result: &Result<Vec<Content>>,
) -> (&'static str, bool, Option<String>) {
    match result {
        Err(e) => {
            let (outcome, msg) = classify_error(e);
            (outcome, false, Some(msg))
        }
        Ok(blocks) => {
            // Parse the text of the first content block as JSON and inspect it for the
            // `error` / `output_id` sentinel keys.
            //
            // **This depends on an invariant of the RENDERER, not of this function.**
            // `Tool::call_content`'s buffered arm emits its `{output_id, summary, hint,
            // buffered_bytes}` envelope as JSON with no `output_form` branch, so
            // `output_id` is findable here for every tool. A buffered arm that ever
            // rendered compactly would make `overflowed` silently `false` for every
            // `OutputForm::Text` tool — `grep`, `symbols`, `references`, `tree` — and
            // nothing in this module would fail, because every other test here builds
            // its blocks by hand. Pinned by
            // `content_tests::the_renderer_and_the_classifier_agree_about_overflow`.
            let text = blocks
                .first()
                .and_then(|c| c.as_text())
                .map(|t| t.text.as_str())
                .unwrap_or("");
            if let Ok(v) = serde_json::from_str::<Value>(text) {
                if let Some(msg) = recoverable_message(&v) {
                    return ("recoverable_error", false, Some(msg.to_string()));
                }
                // An `@bg_*` handle names a job that was started: nothing was buffered.
                let overflowed = v
                    .get("output_id")
                    .is_some_and(|id| !id.as_str().is_some_and(|s| s.starts_with("@bg_")));
                return ("success", overflowed, None);
            }
            ("success", false, None)
        }
    }
}

/// Token estimate of a buffered (overflowed) result: `buffered_bytes / 4`.
fn extract_overflow_tokens(result: &Result<Vec<Content>>) -> Option<i64> {
    let blocks = result.as_ref().ok()?;
    let text = blocks
        .first()
        .and_then(|c| c.as_text())
        .map(|t| t.text.as_str())?;
    let v: Value = serde_json::from_str(text).ok()?;
    let bytes = v.get("buffered_bytes").and_then(Value::as_i64)?;
    Some(bytes / 4)
}
/// What a call's result says about itself, recorded on every row with or without `--debug`
/// (the `output_bytes` migration in `db::open_db` says what each field means).
#[derive(Debug, Default, PartialEq, Eq)]
struct ResultFacts {
    output_bytes: Option<i64>,
    command_exit: Option<i64>,
    command_timed_out: Option<bool>,
    command_held: Option<bool>,
    /// The key of a background job this call started (its `record` path), when the result names
    /// one. The supervisor reports the job's exit under the same key (`job_ends`).
    command_job: Option<String>,
}

/// The size of the text the caller received, and, for `run_command`, the `exit_code` and
/// `timed_out` its result states.
///
/// `outcome` records that the tool answered, so a failed build, a failed test and a timeout
/// all read `success`; these fields are where a reader finds the difference. Read from the
/// first text block only, which is where `run_command` puts its result object. A result with no
/// such key (a background start, a refusal) leaves the field `None`, never a guessed value.
fn result_facts(tool_name: &str, result: &Result<Vec<Content>>) -> ResultFacts {
    let output_bytes: i64 = match result {
        Ok(blocks) => blocks
            .iter()
            .filter_map(|c| c.as_text())
            .map(|t| t.text.len() as i64)
            .sum(),
        Err(e) => e.to_string().len() as i64,
    };
    let mut facts = ResultFacts {
        output_bytes: Some(output_bytes),
        ..Default::default()
    };
    if tool_name == "run_command" {
        let parsed = result
            .as_ref()
            .ok()
            .and_then(|blocks| blocks.first())
            .and_then(|c| c.as_text())
            .and_then(|t| serde_json::from_str::<Value>(&t.text).ok());
        if let Some(v) = parsed {
            facts.command_exit = v.get("exit_code").and_then(Value::as_i64);
            facts.command_timed_out = v.get("timed_out").and_then(Value::as_bool);
            // A held command ran nothing: say so, so a reader can tell it from a background start.
            if v.get("pending_ack").is_some() {
                facts.command_held = Some(true);
            }
            // A background start: the job's end is reported later under the key its record
            // path gives. Only a start whose record was written has one.
            let is_start = v
                .get("output_id")
                .and_then(Value::as_str)
                .is_some_and(|h| h.starts_with("@bg_"));
            if is_start {
                facts.command_job = v.get("record").and_then(Value::as_str).map(str::to_string);
            }
        }
    }
    facts
}

/// The symbol/path a call addressed, for friction attribution. Priority order:
/// the most specific address first (name_path/symbol), then name, then path/query/pattern.
///
/// `file_path` and `rel_path` are included because they are documented **aliases** of
/// `path` on the tools that accept them, not separate concepts — so they sit immediately
/// after it, and the canonical spelling still wins if a caller sends both. Omitting them
/// cost 57 error rows their target on this project alone (measured 2026-08-20; all 51
/// `file_path` rows carried no `path` at all), each one a file
/// `legibility::recorder_lane` could not join to a candidate.
///
/// Deliberately absent: `command`. It is the largest target-less population by volume
/// (438 rows) and is still not a target — see
/// `extract_friction_target_ignores_shell_commands` for the reasoning, which is a
/// decision rather than an oversight.
fn extract_friction_target(input: &Value) -> Option<String> {
    const KEYS: [&str; 8] = [
        "name_path",
        "symbol",
        "name",
        "query",
        "path",
        "file_path",
        "rel_path",
        "pattern",
    ];
    for k in KEYS {
        if let Some(s) = input.get(k).and_then(Value::as_str) {
            if !s.is_empty() {
                return Some(s.to_string());
            }
        }
    }
    None
}

/// The `@ref` handle a call handed out, from its own response envelope: the buffer of an
/// overflowed result, or the `@bg_*` handle of a job it started.
///
/// Free to extract: `extract_overflow_tokens` above already deserializes exactly this
/// JSON object to read `buffered_bytes`, and discarded the sibling `output_id` — its own
/// fixture is `{"output_id":"@tool_x","buffered_bytes":10000}`.
///
/// This is the half that is **not** recoverable at query time. `output_json` is
/// debug-gated (see `write_content`), so on a recorder running with debug off there is no
/// other record of which handle a call emitted, and the join has nothing to anchor on.
fn extract_emitted_output_id(result: &Result<Vec<Content>>) -> Option<String> {
    let blocks = result.as_ref().ok()?;
    let text = blocks
        .first()
        .and_then(|c| c.as_text())
        .map(|t| t.text.as_str())?;
    let v: Value = serde_json::from_str(text).ok()?;
    let id = v.get("output_id").and_then(Value::as_str)?;
    (!id.is_empty()).then(|| id.to_string())
}

/// Buffer handles a call **named in its arguments**, deduplicated, as a JSON array.
///
/// **This records what a call MENTIONED, never what the buffer resolver RESOLVED**, and
/// the gap is not a rounding error. Measured 2026-09-21 over this project's own
/// `usage.db`: 2,068 rows contain an `@` with no valid handle at all, and a handle can be
/// quoted in prose that is never served — a subagent brief naming `@tool_x` verbatim
/// records a reference the server never resolved. Closing that would need plumbing from
/// `OutputBuffer` to this recorder, which is deliberately not built.
///
/// So a join over this column answers *"was this handle named later?"* and **not** *"was
/// this result retrieved?"*. Promoting the first into the second is precisely the defect
/// these columns exist to make measurable rather than to repeat —
/// `docs/issues/2026-09-20-predicate-probe-overstates-retrieval-and-redundancy.md`.
///
/// A JSON array rather than a scalar because multi-handle calls are real: over 5,355
/// handle-bearing calls the distribution of distinct handles per call was
/// `{1: 5285, 2: 55, 3: 11, 4: 2, 5: 1, 9: 1}` (2026-09-21), so keeping only the first
/// would drop 1.31% of calls — and would drop them by biasing retrieval *downward*, the
/// same direction as the defect being fixed. Query with `json_each`.
fn extract_read_output_ids(input: &Value) -> Option<String> {
    let blob = serde_json::to_string(input).ok()?;
    let handles = scan_buffer_handles(&blob);
    if handles.is_empty() {
        return None;
    }
    serde_json::to_string(&handles).ok()
}

/// Every distinct buffer handle in `hay`, in first-seen order.
///
/// Hand-rolled rather than a `regex`: this runs on the recording path of **every** tool
/// call, and the scan is a prefix test plus an alphanumeric run.
///
/// The `.err` suffix normalizes away for free, and that is load-bearing rather than
/// incidental — per `get_guide("progressive-disclosure")`, `.err` selects the *stderr
/// stream of the same entry*, so `@cmd_abc.err` and `@cmd_abc` MUST join as one handle.
/// Consuming only `[A-Za-z0-9]` after the prefix stops at the `.`, which yields exactly
/// that. `scan_normalizes_the_err_suffix` pins it, because a future change to the
/// accepted charset would silently split the two apart.
fn scan_buffer_handles(hay: &str) -> Vec<String> {
    const REF_PREFIXES: [&str; 5] = ["@cmd_", "@tool_", "@file_", "@ack_", "@bg_"];
    let bytes = hay.as_bytes();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'@' {
            i += 1;
            continue;
        }
        // `bytes[i]` is ASCII `@`, so `i` is a char boundary and this slice is safe.
        let rest = &hay[i..];
        let Some(prefix) = REF_PREFIXES.iter().find(|p| rest.starts_with(**p)) else {
            i += 1;
            continue;
        };
        let body_start = i + prefix.len();
        let mut end = body_start;
        while end < bytes.len() && bytes[end].is_ascii_alphanumeric() {
            end += 1;
        }
        if end > body_start {
            let handle = &hay[i..end];
            if !out.iter().any(|h| h == handle) {
                out.push(handle.to_string());
            }
        }
        i = end.max(i + 1);
    }
    out
}

#[cfg(test)]
mod content_tests {
    use super::*;
    use rmcp::model::Content;

    async fn test_ctx() -> crate::tools::ToolContext {
        crate::tools::ToolContext {
            agent: crate::agent::Agent::new(None).await.unwrap(),
            lsp: crate::lsp::LspManager::new_arc(),
            output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
            progress: None,
            peer: None,
            section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
                crate::tools::section_coverage::SectionCoverage::new(),
            )),
            guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(
                crate::tools::guide_ledger::GuideLedger::mid_session(),
            )),
            workspace_override: None,
        }
    }

    /// The renderer and the classifier agree about overflow — driven through the
    /// PRODUCTION render path rather than a hand-built envelope.
    ///
    /// **Every other test in this module builds its `Vec<Content>` by hand**, so each
    /// asserts about this module's own idea of what an overflow envelope looks like.
    /// `classify_detects_overflow_by_output_id_not_legacy_key` is the closest, and it
    /// would stay green if `call_content` stopped emitting `output_id` in the first
    /// block — `classify_content_result` would then report `overflowed = false` for
    /// every buffered call, `is_friction` would go quiet, and `usage.db` would fill
    /// with rows claiming an inline result that was actually buffered. That is
    /// `CLAUDE.md` § *Testing Discipline*: a second level asserting about its own
    /// re-implementation reads as coverage until you break the thing that ships.
    ///
    /// **The invariant pinned here:** the buffered arm of `Tool::call_content` emits
    /// JSON carrying `output_id` as the FIRST content block, for every `OutputForm`.
    /// That arm (`src/tools/core/types.rs`) has **no `output_form` branch** — on the
    /// buffered path `format_compact` fills the envelope's `summary` field and is not
    /// the wire form. Classification is correct today only because of that, and
    /// nothing else stated it. Prose nearby generalises the other way
    /// (`OutputForm`'s own doc comment, and `cap_probe.rs`'s "Grep declares
    /// `OutputForm::Text`, so its primary content block is never JSON") — true of the
    /// SMALL path, not of this one.
    ///
    /// Sibling coverage, deliberately not duplicated: `core::tests::
    /// a_compact_rendered_read_still_carries_the_worktree_notice` drives the same
    /// `Text` + `format_compact` fixture shape through the **small** path. This is its
    /// buffered twin.
    #[tokio::test]
    async fn the_renderer_and_the_classifier_agree_about_overflow() {
        struct BulkTool;

        #[async_trait::async_trait]
        impl crate::tools::Tool for BulkTool {
            fn name(&self) -> &str {
                "bulk"
            }
            fn description(&self) -> &str {
                "test"
            }
            fn input_schema(&self) -> serde_json::Value {
                serde_json::json!({"type": "object"})
            }
            async fn call(
                &self,
                _input: serde_json::Value,
                _ctx: &crate::tools::ToolContext,
            ) -> anyhow::Result<serde_json::Value> {
                // Load-bearing: this must exceed TOOL_OUTPUT_BUFFER_THRESHOLD
                // (10_000 bytes) so the BUFFERED arm runs. Shrink it and the test
                // silently starts exercising the small-output path, where there is
                // no `output_id` at all and the assertions below stop discriminating.
                Ok(serde_json::json!({ "rows": vec!["x".repeat(200); 100] }))
            }
            // Load-bearing pair: `Text` + a non-JSON `format_compact` is the
            // combination `grep`/`symbols`/`references`/`tree` ship, and the one that
            // would render non-JSON here if the buffered arm ever grew an
            // `output_form` branch. With the default `Json` form this test would pass
            // for the wrong reason and catch nothing.
            fn output_form(&self) -> crate::tools::OutputForm {
                crate::tools::OutputForm::Text
            }
            fn format_compact(&self, _result: &serde_json::Value) -> Option<String> {
                Some("compact text, deliberately not JSON".to_string())
            }
        }

        // Brings the trait's provided `call_content` into scope; the impl above is
        // fully qualified, which is not enough to call through it.
        use crate::tools::Tool as _;

        let ctx = test_ctx().await;
        let rendered = BulkTool.call_content(serde_json::json!({}), &ctx).await;

        let blocks = rendered.as_ref().expect("fixture must not error");
        let first = blocks
            .first()
            .and_then(|c| c.as_text())
            .map(|t| t.text.as_str())
            .unwrap_or("");

        // Fixture check first: if the payload stopped overflowing, everything below
        // would pass vacuously against the small path.
        assert!(
            first.contains("output_id"),
            "fixture check: the payload must have overflowed and the envelope must be \
             the FIRST block, or the classifier assertion below proves nothing; got: {first}"
        );
        assert!(
            serde_json::from_str::<serde_json::Value>(first).is_ok(),
            "the buffered arm must emit JSON even for an OutputForm::Text tool — this is \
             the invariant `classify_content_result` silently depends on; got: {first}"
        );

        let (outcome, overflowed, msg) = classify_content_result(&rendered);
        assert_eq!(outcome, "success");
        assert!(
            overflowed,
            "a buffered result must classify as overflowed, or usage.db records it as an \
             inline one; first block was: {first}"
        );
        assert!(msg.is_none());
    }

    #[test]
    fn classify_content_error_result() {
        let r: anyhow::Result<Vec<Content>> = Err(anyhow::anyhow!("boom"));
        let (outcome, overflowed, msg) = classify_content_result(&r);
        assert_eq!(outcome, "error");
        assert!(!overflowed);
        assert_eq!(msg.as_deref(), Some("boom"));
    }

    #[test]
    fn classify_content_recoverable_error() {
        let text = serde_json::json!({"error": "path not found"}).to_string();
        let r: anyhow::Result<Vec<Content>> = Ok(vec![Content::text(text)]);
        let (outcome, overflowed, msg) = classify_content_result(&r);
        assert_eq!(outcome, "recoverable_error");
        assert!(!overflowed);
        assert_eq!(msg.as_deref(), Some("path not found"));
    }

    #[test]
    fn classify_detects_overflow_by_output_id_not_legacy_key() {
        // real overflow envelope markers: the framework's own buffer, and `run_command`'s
        for real in [
            r#"{"output_id":"@tool_abc","summary":"...","buffered_bytes":12000}"#,
            r#"{"output_id":"@cmd_abc","stdout":"...","exit_code":0}"#,
        ] {
            let (_outcome, overflowed, _) =
                classify_content_result(&Ok(vec![Content::text(real.to_string())]));
            assert!(
                overflowed,
                "output_id envelope must set overflowed=true: {real}"
            );
        }

        // legacy key must NOT trigger (guards the exact wrong-key regression)
        let legacy = Ok(vec![Content::text(r#"{"overflow":true}"#.to_string())]);
        let (_o2, overflowed_legacy, _) = classify_content_result(&legacy);
        assert!(
            !overflowed_legacy,
            "legacy 'overflow' key must not be treated as overflow"
        );

        // normal result
        let normal = Ok(vec![Content::text(r#"{"result":"ok"}"#.to_string())]);
        let (_o3, overflowed_normal, _) = classify_content_result(&normal);
        assert!(!overflowed_normal);
    }

    #[test]
    fn classify_content_clean_success() {
        let r: anyhow::Result<Vec<Content>> = Ok(vec![Content::text("plain text output")]);
        let (outcome, overflowed, msg) = classify_content_result(&r);
        assert_eq!(outcome, "success");
        assert!(!overflowed);
        assert!(msg.is_none());
    }

    #[test]
    fn classify_content_empty_blocks() {
        let r: anyhow::Result<Vec<Content>> = Ok(vec![]);
        let (outcome, overflowed, msg) = classify_content_result(&r);
        assert_eq!(outcome, "success");
        assert!(!overflowed);
        assert!(msg.is_none());
    }

    #[test]
    fn extract_overflow_tokens_reads_buffered_bytes_over_four() {
        let env = Ok(vec![Content::text(
            r#"{"output_id":"@tool_x","buffered_bytes":10000}"#.to_string(),
        )]);
        assert_eq!(extract_overflow_tokens(&env), Some(2500));

        let no_bytes = Ok(vec![Content::text(
            r#"{"output_id":"@tool_x"}"#.to_string(),
        )]);
        assert_eq!(extract_overflow_tokens(&no_bytes), None);

        let err: Result<Vec<Content>> = Err(anyhow::anyhow!("boom"));
        assert_eq!(extract_overflow_tokens(&err), None);
    }
    /// FR-2/FR-3: the facts a row records about its own result. A `run_command` answer states
    /// `exit_code` and `timed_out`; every other shape leaves them unrecorded (`None`), which is
    /// a different claim from "passed".
    #[test]
    fn result_facts_reads_what_a_run_command_result_states() {
        let text = |s: &str| Ok(vec![Content::text(s.to_string())]);

        let failed = r#"{"exit_code":101,"stdout":"test failed"}"#;
        assert_eq!(
            result_facts("run_command", &text(failed)),
            ResultFacts {
                output_bytes: Some(failed.len() as i64),
                command_exit: Some(101),
                command_timed_out: None,
                command_held: None,
                command_job: None,
            }
        );

        let timed_out = r#"{"exit_code":0,"timed_out":true}"#;
        let f = result_facts("run_command", &text(timed_out));
        assert_eq!((f.command_exit, f.command_timed_out), (Some(0), Some(true)));

        let passed = r#"{"exit_code":0,"timed_out":false}"#;
        let f = result_facts("run_command", &text(passed));
        assert_eq!(
            (f.command_exit, f.command_timed_out),
            (Some(0), Some(false))
        );

        // A command killed by a signal says `exit_code: null`: not recorded, not zero.
        let killed = r#"{"exit_code":null,"stdout":""}"#;
        assert_eq!(
            result_facts("run_command", &text(killed)).command_exit,
            None
        );

        // A background start and a refusal carry no exit code.
        let bg = r#"{"output_id":"@bg_00000001","hint":"Started"}"#;
        let f = result_facts("run_command", &text(bg));
        assert_eq!((f.command_exit, f.command_timed_out), (None, None));
        assert_eq!(f.output_bytes, Some(bg.len() as i64));

        // Text that is not JSON still has a size.
        let f = result_facts("run_command", &text("plain text, no json"));
        assert_eq!(
            (f.output_bytes, f.command_exit),
            (Some("plain text, no json".len() as i64), None)
        );
    }

    /// A refusal that holds a command for acknowledgement runs nothing, yet its row reads
    /// `success`. `command_held` is how a reader tells it from a background start, which also
    /// carries no exit. Only `run_command` can hold, and only a top-level `pending_ack` counts:
    /// a command's own stdout that mentions the word is not a hold.
    #[test]
    fn result_facts_marks_a_run_command_held_for_acknowledgement() {
        let text = |s: &str| Ok(vec![Content::text(s.to_string())]);

        let held = r#"{"pending_ack":"@ack_00000001","reason":"recursive delete","hint":"run_command(\"@ack_00000001\") to execute"}"#;
        let f = result_facts("run_command", &text(held));
        assert_eq!(
            (f.command_held, f.command_exit, f.command_timed_out),
            (Some(true), None, None)
        );

        // A background start is not a hold; a command that ran is not a hold.
        let bg = r#"{"output_id":"@bg_00000001","hint":"Started"}"#;
        assert_eq!(result_facts("run_command", &text(bg)).command_held, None);
        let ran = r#"{"exit_code":0,"stdout":"{\"pending_ack\":1}"}"#;
        assert_eq!(result_facts("run_command", &text(ran)).command_held, None);

        // Another tool's `pending_ack` (a write outside the project) is not a command hold.
        assert_eq!(result_facts("create_file", &text(held)).command_held, None);
    }

    /// A background start names its job by the `record` path; a start with no record, a command
    /// that ran and another tool's `output_id` name none.
    #[test]
    fn result_facts_names_the_job_a_background_start_began() {
        let text = |s: &str| Ok(vec![Content::text(s.to_string())]);

        let start = r#"{"output_id":"@bg_00000003","record":"/tmp/x/1-ab-bg_00000003.json"}"#;
        assert_eq!(
            result_facts("run_command", &text(start))
                .command_job
                .as_deref(),
            Some("/tmp/x/1-ab-bg_00000003.json")
        );
        let no_record = r#"{"output_id":"@bg_00000003"}"#;
        assert_eq!(
            result_facts("run_command", &text(no_record)).command_job,
            None
        );
        let buffered = r#"{"output_id":"@cmd_00000003","record":"/tmp/x"}"#;
        assert_eq!(
            result_facts("run_command", &text(buffered)).command_job,
            None
        );
        assert_eq!(result_facts("grep", &text(start)).command_job, None);
    }

    /// The control for the test above: the command fields are read only from `run_command`.
    /// Another tool's result may carry an `exit_code` of its own, and that is not a command's.
    /// The size is every text block's, and an error is sized by its text.
    #[test]
    fn result_facts_reads_command_fields_only_for_run_command_and_sizes_every_block() {
        let body = r#"{"exit_code":2}"#;
        let f = result_facts("grep", &Ok(vec![Content::text(body.to_string())]));
        assert_eq!(
            (f.command_exit, f.command_timed_out, f.output_bytes),
            (None, None, Some(body.len() as i64))
        );

        let two = Ok(vec![
            Content::text("aaaa".to_string()),
            Content::text("bbbbbb".to_string()),
        ]);
        assert_eq!(result_facts("read_file", &two).output_bytes, Some(10));

        let err: Result<Vec<Content>> = Err(anyhow::anyhow!("boom"));
        let f = result_facts("run_command", &err);
        assert_eq!(
            (f.output_bytes, f.command_exit, f.command_timed_out),
            (Some(4), None, None)
        );
    }

    #[test]
    fn extract_friction_target_coalesces_input_keys() {
        use serde_json::json;
        assert_eq!(
            extract_friction_target(&json!({"name_path": "A/b", "path": "src/x.rs"})),
            Some("A/b".to_string()),
            "name_path wins over path"
        );
        assert_eq!(
            extract_friction_target(&json!({"symbol": "Foo/bar"})),
            Some("Foo/bar".to_string())
        );
        assert_eq!(
            extract_friction_target(&json!({"path": "src/lib.rs"})),
            Some("src/lib.rs".to_string())
        );
        assert_eq!(extract_friction_target(&json!({"unrelated": 1})), None);
    }

    /// `file_path` and `rel_path` are documented ALIASES of `path` on the tools that
    /// accept them (`read_file`, `edit_file`, `grep`, `create_file`, `read_markdown`,
    /// and `artifact`'s `rel_path`). Extracting only `path` means a call
    /// that spelled it the other way records no target at all.
    ///
    /// Measured 2026-08-20 on this project's own `usage.db`: **51 error rows carried
    /// `file_path` and NONE of them also carried `path`** — `read_file` 31, `edit_file` 10,
    /// `read_markdown` 4, `edit_markdown` 4, `edit_code` 2 — plus 6 `artifact` rows
    /// carrying `rel_path`. Every one is a file target that `legibility::recorder_lane`
    /// should have been able to join to a `rel_file` candidate and could not.
    #[test]
    fn extract_friction_target_reads_the_documented_path_aliases() {
        use serde_json::json;
        assert_eq!(
            extract_friction_target(&json!({"file_path": "src/x.rs"})),
            Some("src/x.rs".to_string()),
            "file_path is a documented alias of path and must yield a target"
        );
        assert_eq!(
            extract_friction_target(&json!({"rel_path": "docs/trackers/foo.md"})),
            Some("docs/trackers/foo.md".to_string()),
            "rel_path is artifact's spelling of the same concept"
        );
        // An alias must not outrank the more specific keys, or a symbol-addressed call
        // that also names a file would be attributed to the file.
        assert_eq!(
            extract_friction_target(&json!({"name_path": "A/b", "file_path": "src/x.rs"})),
            Some("A/b".to_string()),
            "name_path still wins over an alias"
        );
        // `path` and `file_path` are the same concept, so which one wins cannot matter for
        // correctness — but pin it so the order is a decision rather than an accident.
        assert_eq!(
            extract_friction_target(&json!({"path": "a.rs", "file_path": "b.rs"})),
            Some("a.rs".to_string()),
            "canonical `path` is preferred when a caller sends both spellings"
        );
    }

    /// `command` is deliberately NOT a friction target, and this test is the record of
    /// that decision rather than an oversight.
    ///
    /// `run_command` accounts for 438 of the 596 target-less error rows (2026-08-20), so
    /// adding `command` would close most of the gap by volume. It is still wrong:
    ///
    /// * The field is documented as *the symbol/path a call addressed*. A shell command is
    ///   neither, and the sole consumer — `legibility::score_and_rank` — looks friction up
    ///   by `name_path` then `rel_file`, so a command string is inert there: never matched,
    ///   never surfaced, pure storage.
    /// * A whole command varies by flags, so it groups badly; the executable name groups
    ///   well but discards what was addressed. Neither is *the target*.
    /// * `input_json` has been recorded on every row since 2026-11-02 (before that only for a
    ///   `--debug` server: about 63% of the rows since 2026-10-25), so the command is already
    ///   recoverable
    ///   at query time. Storing a derived form buys nothing and makes one column mean two
    ///   things.
    ///
    /// If a consumer ever needs per-command grouping, give it its own column rather than
    /// widening this one's contract.
    #[test]
    fn extract_friction_target_ignores_shell_commands() {
        use serde_json::json;
        assert_eq!(
            extract_friction_target(&json!({"command": "cargo test --lib"})),
            None,
            "a shell command is not a symbol or a path — see this test's doc comment"
        );
        // ...but a run_command that DOES name a cwd path still yields nothing, because cwd
        // is the directory the command ran in, not the thing it addressed.
        assert_eq!(
            extract_friction_target(&json!({"command": "ls", "cwd": "src/"})),
            None,
            "cwd is where the call ran, not what it addressed"
        );
    }

    #[test]
    fn extract_emitted_output_id_reads_the_envelopes_handle() {
        let env = Ok(vec![Content::text(
            r#"{"output_id":"@tool_x","buffered_bytes":10000}"#.to_string(),
        )]);
        assert_eq!(
            extract_emitted_output_id(&env),
            Some("@tool_x".to_string()),
            "the handle sits beside buffered_bytes in the envelope extract_overflow_tokens \
             already parses"
        );
        let no_id = Ok(vec![Content::text(
            r#"{"buffered_bytes":10000}"#.to_string(),
        )]);
        assert_eq!(extract_emitted_output_id(&no_id), None);
        let err: Result<Vec<Content>> = Err(anyhow::anyhow!("boom"));
        assert_eq!(extract_emitted_output_id(&err), None);
    }

    #[test]
    fn extract_read_output_ids_collects_every_distinct_handle() {
        use serde_json::json;
        assert_eq!(
            extract_read_output_ids(&json!({"path": "@tool_abc123"})),
            Some(r#"["@tool_abc123"]"#.to_string())
        );
        assert_eq!(
            extract_read_output_ids(&json!({"path": "src/lib.rs"})),
            None,
            "a call naming no handle records NULL, not an empty array"
        );
        // Multi-handle is 1.31% of handle-bearing calls (measured 2026-09-21 over 5,355):
        // small, but dropping it would bias retrieval DOWNWARD — the same direction as the
        // defect these columns fix.
        let multi = extract_read_output_ids(
            &json!({"command": "diff @cmd_aaa111 @cmd_bbb222", "cwd": "@file_ccc333"}),
        )
        .unwrap();
        let parsed: Vec<String> = serde_json::from_str(&multi).unwrap();
        assert_eq!(parsed, vec!["@cmd_aaa111", "@cmd_bbb222", "@file_ccc333"]);
    }

    /// `.err` selects the stderr stream of the SAME buffer entry, so it must normalize to
    /// the same handle or a stderr read would never join to the result that produced it.
    ///
    /// This falls out of consuming only `[A-Za-z0-9]` after the prefix — which means a
    /// future widening of that charset (to accept `.`, say) would silently split the two
    /// apart with no other test noticing. That is what this test is for.
    #[test]
    fn scan_normalizes_the_err_suffix() {
        assert_eq!(
            scan_buffer_handles("grep ERROR @cmd_abc123.err"),
            vec!["@cmd_abc123".to_string()]
        );
        assert_eq!(
            scan_buffer_handles("@cmd_abc123 and @cmd_abc123.err"),
            vec!["@cmd_abc123".to_string()],
            "the bare handle and its .err form are one buffer and must dedup to one entry"
        );
    }

    /// The column's stated ceiling, pinned so nobody re-promotes *named* into *retrieved*.
    ///
    /// Extraction reads the call's ARGUMENTS, not the buffer resolver, so a handle quoted
    /// in prose is recorded exactly like one that was served. Subagent briefs in this repo
    /// quote handles verbatim, and 2,068 rows carry an `@` with no valid handle at all
    /// (measured 2026-09-21). The behaviour is correct for what the field claims; this test
    /// exists so the claim cannot quietly widen.
    #[test]
    fn a_handle_merely_quoted_in_prose_is_still_recorded_as_named() {
        use serde_json::json;
        let quoted = extract_read_output_ids(&json!({
            "body": "Tell the fork to read @tool_abc123 — it is NOT reading it here."
        }));
        assert_eq!(
            quoted,
            Some(r#"["@tool_abc123"]"#.to_string()),
            "this column records what a call NAMED; it does not and cannot claim the \
             buffer was resolved"
        );
        // A bare `@` with no valid prefix is not a handle, and must not become one.
        assert_eq!(
            extract_read_output_ids(&json!({"body": "email me@example.com or @nope_abc"})),
            None
        );
    }

    /// Regression for
    /// docs/issues/archive/2026-08-16-usage-db-attributes-calls-to-a-shared-session-id-file.md:
    /// the recorder used to read `.codescout/cc_session_id` itself. That file is
    /// per-PROJECT, so with two Claude Code sessions open on one repo both wrote
    /// rows under whichever id the file held last and per-session figures merged
    /// them silently. The id the server resolved must win over the file.
    #[tokio::test]
    async fn record_content_uses_the_passed_cc_session_id_not_the_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        // A file holding a DIFFERENT session's id — the concurrent-session case.
        std::fs::write(
            dir.path().join(".codescout").join("cc_session_id"),
            "other-session-from-the-file",
        )
        .unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent.clone(),
            false,
            "mcp-session".to_string(),
            "my-cc-session".to_string(),
            None,
            None,
        );

        let _ = recorder
            .record_content(
                "symbols",
                &serde_json::json!({"query": "x"}),
                None,
                || async { Ok(vec![Content::text("ok")]) },
            )
            .await;

        let db = dir.path().join(".codescout").join("usage.db");
        let conn = rusqlite::Connection::open(&db).unwrap();
        let got: String = conn
            .query_row(
                "SELECT cc_session_id FROM tool_calls ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            got, "my-cc-session",
            "the server-resolved id must win; reading the shared per-project file \
             is what merged concurrent sessions into one"
        );
    }

    /// A row that cannot be written leaves a line in `usage-dropped-rows.log`, and the call's
    /// answer is untouched. The control is the same call with a writable database: it leaves
    /// no log, so the first half cannot pass because the file always exists.
    /// docs/boxes/quality/bugs/2026-11-22-concurrent-calls-that-carry-a-workspace-pin-leave-no-usage.md
    #[tokio::test]
    async fn a_row_that_cannot_be_written_leaves_a_line_in_the_dropped_rows_log() {
        let recorder_for = |dir: &std::path::Path| {
            let dir = dir.to_path_buf();
            async move {
                let agent = crate::agent::Agent::new(Some(dir)).await.unwrap();
                UsageRecorder::new(
                    agent,
                    false,
                    "mcp-session".to_string(),
                    "my-cc-session".to_string(),
                    None,
                    None,
                )
            }
        };

        // Control: a writable database, no dropped row, no log.
        let good = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(good.path().join(".codescout")).unwrap();
        let answer = recorder_for(good.path())
            .await
            .record_content(
                "symbols",
                &serde_json::json!({"query": "x"}),
                None,
                || async { Ok(vec![Content::text("ok")]) },
            )
            .await;
        assert!(answer.is_ok(), "control: the call answers");
        assert!(
            !good
                .path()
                .join(".codescout")
                .join("usage-dropped-rows.log")
                .exists(),
            "control: a row that was written leaves no dropped-row line"
        );

        // A directory where the database file belongs: `open_db` cannot open it.
        let bad = tempfile::tempdir().unwrap();
        let codescout = bad.path().join(".codescout");
        std::fs::create_dir_all(codescout.join("usage.db")).unwrap();
        let answer = recorder_for(bad.path())
            .await
            .record_content(
                "symbols",
                &serde_json::json!({"query": "x"}),
                None,
                || async { Ok(vec![Content::text("ok")]) },
            )
            .await;
        assert!(
            answer.is_ok(),
            "the answer is untouched by a failed recording"
        );
        let log = std::fs::read_to_string(codescout.join("usage-dropped-rows.log"))
            .expect("a row that could not be written leaves a line");
        let cols: Vec<&str> = log.lines().next().unwrap().split('\t').collect();
        assert_eq!(
            cols.len(),
            7,
            "started_at, tool, pin, error chain, pid, build, wait_ms; got {log:?}"
        );
        assert_eq!(cols[1], "symbols", "the tool is named: {log:?}");
        assert_eq!(cols[2], "-", "no pin was passed: {log:?}");
        assert!(!cols[3].is_empty(), "the error chain is not empty: {log:?}");
        assert_eq!(
            cols[4],
            std::process::id().to_string(),
            "the writer's pid is named: {log:?}"
        );
        assert_eq!(
            cols[5].trim_end_matches("+dirty"),
            db::BuildProvenance::current().sha,
            "the build is named: {log:?}"
        );
        assert!(
            cols[6].parse::<u128>().is_ok(),
            "wait_ms is a whole number: {log:?}"
        );
        assert_eq!(log.lines().count(), 1, "one dropped row, one line: {log:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn recorder_retries_a_busy_usage_write_once() {
        let dir = tempfile::tempdir().unwrap();
        let recorder = UsageRecorder::new(
            crate::agent::Agent::new(Some(dir.path().to_path_buf()))
                .await
                .unwrap(),
            false,
            "mcp-session".into(),
            "my-cc-session".into(),
            None,
            None,
        );
        let locker = db::open_db(dir.path()).unwrap();
        locker.execute_batch("BEGIN IMMEDIATE").unwrap();
        // The current-thread runtime cannot release the lock while SQLite is
        // synchronously waiting. The retry's timer gives the peer a turn.
        let unlock = tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            locker.execute_batch("ROLLBACK").unwrap();
        });
        tokio::task::yield_now().await;

        let answer = recorder
            .record_content(
                "symbols",
                &serde_json::json!({"name": "marker"}),
                None,
                || async { Ok(vec![Content::text("ok")]) },
            )
            .await
            .unwrap();
        unlock.await.unwrap();

        assert_eq!(answer.len(), 1);
        let conn = db::open_db(dir.path()).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM tool_calls", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1, "the successful retry records one row");
        assert!(!dir
            .path()
            .join(".codescout/usage-dropped-rows.log")
            .exists());
    }

    #[tokio::test]
    async fn recorder_keeps_a_saved_row_when_retention_fails() {
        let dir = tempfile::tempdir().unwrap();
        let recorder = UsageRecorder::new(
            crate::agent::Agent::new(Some(dir.path().to_path_buf()))
                .await
                .unwrap(),
            false,
            "mcp-session".into(),
            "my-cc-session".into(),
            None,
            None,
        );
        let conn = db::open_db(dir.path()).unwrap();
        conn.execute_batch(
            "INSERT INTO tool_calls (tool_name, called_at, latency_ms, outcome)
         VALUES ('expired', '2000-01-01', 0, 'success');
         CREATE TRIGGER refuse_retention BEFORE DELETE ON tool_calls
         BEGIN SELECT RAISE(ABORT, 'retention refused'); END;",
        )
        .unwrap();

        recorder
            .record_content("symbols", &serde_json::json!({}), None, || async {
                Ok(vec![Content::text("ok")])
            })
            .await
            .unwrap();

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tool_calls WHERE tool_name = 'symbols'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1, "the new row is committed");
        assert!(
            !dir.path()
                .join(".codescout/usage-dropped-rows.log")
                .exists(),
            "a cleanup failure cannot report the committed row as dropped"
        );
    }

    #[tokio::test]
    async fn record_content_stores_input_in_debug_mode() {
        use serde_json::json;

        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent.clone(),
            true,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );
        let input = json!({"query": "test_symbol", "path": "src/lib.rs"});

        let _ = recorder
            .record_content("symbols", &input, None, || async {
                Ok(vec![Content::text("found it")])
            })
            .await;

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let (inp, out, sid, cs): (Option<String>, Option<String>, String, String) = conn
            .query_row(
                "SELECT input_json, output_json, session_id, codescout_sha FROM tool_calls",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();

        assert!(
            inp.is_some(),
            "input_json should be populated in debug mode"
        );
        assert!(inp.unwrap().contains("test_symbol"));
        assert!(
            out.is_some(),
            "output_json should be populated in debug mode for all outcomes"
        );
        assert!(out.unwrap().contains("found it"));
        assert_eq!(sid, "test-session");
        assert!(!cs.is_empty(), "codescout_sha should be set");
    }

    /// `observed_changed` is the sink's verdict, carried through `record_content`: the
    /// closure stands in for a tool that observed the tree. `1` and `0` are different
    /// claims ("changed" / "observed no change") and both differ from NULL ("nothing was
    /// observed"), which is also what a tool that never touches the sink must record.
    #[tokio::test]
    async fn record_content_stores_the_observed_sink_value_and_null_when_unobserved() {
        use serde_json::json;

        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent,
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );
        for observed in [Some(true), Some(false), None] {
            let _ = recorder
                .record_content(
                    "run_command",
                    &json!({"command": "ls"}),
                    None,
                    || async move {
                        if let Some(changed) = observed {
                            observed::record(changed);
                        }
                        Ok(vec![Content::text("ok")])
                    },
                )
                .await;
        }

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let got: Vec<Option<i64>> = conn
            .prepare("SELECT observed_changed FROM tool_calls ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(got, vec![Some(1), Some(0), None]);
    }

    /// The sink must not leak between calls: a call that records nothing after one that
    /// recorded `true` has to read NULL, not the previous call's verdict. A sink that was
    /// a plain static (or scoped outside the per-call future) would carry `1` over.
    #[tokio::test]
    async fn the_observed_sink_does_not_leak_into_the_next_call() {
        use serde_json::json;

        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent,
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );
        let input = json!({"command": "ls"});
        // One enclosing scope across both calls: if `record_content` did not open its own
        // fresh scope per call, the second call would inherit the first's `Some(true)`.
        observed::OBSERVED_SINK
            .scope(std::cell::RefCell::new(None), async {
                let _ = recorder
                    .record_content("run_command", &input, None, || async {
                        observed::record(true);
                        Ok(vec![Content::text("ok")])
                    })
                    .await;
                let _ = recorder
                    .record_content("run_command", &input, None, || async {
                        Ok(vec![Content::text("ok")])
                    })
                    .await;
            })
            .await;

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let got: Vec<Option<i64>> = conn
            .prepare("SELECT observed_changed FROM tool_calls ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(got, vec![Some(1), None]);
    }

    /// `completeness_cause` is the cause sink's value, carried through `record_content`: each
    /// cause stores its column text, and a call that records none stores NULL.
    #[tokio::test]
    async fn record_content_stores_the_cause_and_null_when_none_was_recorded() {
        use completeness_cause::Cause;
        use serde_json::json;

        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent,
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );
        for cause in [Some(Cause::NoServer), Some(Cause::ServerFailed), None] {
            let _ = recorder
                .record_content("symbols", &json!({"name": "x"}), None, || async move {
                    if let Some(c) = cause {
                        completeness_cause::record(c);
                    }
                    Ok(vec![Content::text("0 matches")])
                })
                .await;
        }

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let got: Vec<Option<String>> = conn
            .prepare("SELECT completeness_cause FROM tool_calls ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            got,
            vec![
                Some("no_server".to_string()),
                Some("server_failed".to_string()),
                None
            ]
        );
    }

    /// The cause sink must not leak between calls: a call that records nothing after one that
    /// recorded a cause reads NULL, even inside one enclosing scope.
    #[tokio::test]
    async fn the_cause_sink_does_not_leak_into_the_next_call() {
        use completeness_cause::Cause;
        use serde_json::json;

        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent,
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );
        let input = json!({"name": "x"});
        completeness_cause::CAUSE_SINK
            .scope(std::cell::RefCell::new(None), async {
                let _ = recorder
                    .record_content("symbols", &input, None, || async {
                        completeness_cause::record(Cause::SearchCut);
                        Ok(vec![Content::text("0 matches")])
                    })
                    .await;
                let _ = recorder
                    .record_content("symbols", &input, None, || async {
                        Ok(vec![Content::text("0 matches")])
                    })
                    .await;
            })
            .await;

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let got: Vec<Option<String>> = conn
            .prepare("SELECT completeness_cause FROM tool_calls ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(got, vec![Some("search_cut".to_string()), None]);
    }

    /// The attribution outcome is the sink's value, carried through `record_content`: the
    /// closure stands in for a `run_command` whose engine ended. Both columns hold what was
    /// recorded, and a call that records nothing (the engine never started) must read NULL
    /// in both, which is a different claim from any of the five outcomes.
    #[tokio::test]
    async fn record_content_stores_the_attribution_sink_value_and_null_when_the_engine_did_not_start(
    ) {
        use crate::usage::attribution_outcome::{self, Outcome};
        use serde_json::json;

        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent,
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );
        for recorded in [
            Some((Outcome::TimedOut, 31_000)),
            Some((Outcome::Hinted, 18_500)),
            None,
        ] {
            let _ = recorder
                .record_content(
                    "run_command",
                    &json!({"command": "ls"}),
                    None,
                    || async move {
                        if let Some((outcome, ms)) = recorded {
                            attribution_outcome::record(outcome, ms);
                        }
                        Ok(vec![Content::text("ok")])
                    },
                )
                .await;
        }

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let got: Vec<(Option<String>, Option<i64>)> = conn
            .prepare("SELECT attribution_outcome, attribution_ms FROM tool_calls ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            got,
            vec![
                (Some("timed_out".to_string()), Some(31_000)),
                (Some("hinted".to_string()), Some(18_500)),
                (None, None),
            ]
        );
    }

    /// The sink must not leak between calls: a call that records nothing after one that
    /// recorded `timed_out` has to read NULL, not the previous call's outcome. A sink that
    /// was a plain static (or scoped outside the per-call future) would carry it over.
    #[tokio::test]
    async fn the_attribution_sink_does_not_leak_into_the_next_call() {
        use crate::usage::attribution_outcome::{self, Outcome};
        use serde_json::json;

        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent,
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );
        let input = json!({"command": "ls"});
        // One enclosing scope across both calls: if `record_content` did not open its own
        // fresh scope per call, the second call would inherit the first's record.
        attribution_outcome::ATTRIBUTION_SINK
            .scope(std::cell::RefCell::new(None), async {
                let _ = recorder
                    .record_content("run_command", &input, None, || async {
                        attribution_outcome::record(Outcome::TimedOut, 30_001);
                        Ok(vec![Content::text("ok")])
                    })
                    .await;
                let _ = recorder
                    .record_content("run_command", &input, None, || async {
                        Ok(vec![Content::text("ok")])
                    })
                    .await;
            })
            .await;

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let got: Vec<(Option<String>, Option<i64>)> = conn
            .prepare("SELECT attribution_outcome, attribution_ms FROM tool_calls ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            got,
            vec![(Some("timed_out".to_string()), Some(30_001)), (None, None)]
        );
    }

    #[tokio::test]
    async fn record_content_honors_workspace_override_pin() {
        // BUG (docs/issues/archive/2026-07-09-residual-workspace-pin-gaps-post-edit-code-fix.md,
        // finding 4): write_content resolved the usage-db root via the plain,
        // unpinned with_project. call_tool_inner already computed the pin and
        // threaded it into check_tool_access/timeout_secs/the write guard — but
        // not into the recorder, so EVERY pinned call's telemetry silently
        // landed in the session-default project's usage.db.
        use serde_json::json;

        let dir_a = tempfile::tempdir().unwrap();
        let dir_b = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir_a.path().join(".codescout")).unwrap();
        std::fs::create_dir_all(dir_b.path().join(".codescout")).unwrap();
        let canon_a = std::fs::canonicalize(dir_a.path()).unwrap();

        // Default (unpinned) project is B; pin THIS call to A.
        let agent = crate::agent::Agent::new(Some(dir_b.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent,
            false,
            "pin-session".to_string(),
            "cc-pin".to_string(),
            None,
            None,
        );
        let input = json!({"query": "x"});

        let _ = recorder
            .record_content("symbols", &input, Some(&canon_a), || async {
                Ok(vec![Content::text("ok")])
            })
            .await;

        let rows_in = |root: &std::path::Path| -> i64 {
            let conn = crate::usage::db::open_db(root).unwrap();
            conn.query_row("SELECT COUNT(*) FROM tool_calls", [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(
            rows_in(&canon_a),
            1,
            "the pinned call's telemetry must land in workspace A's usage.db"
        );
        assert_eq!(
            rows_in(dir_b.path()),
            0,
            "it must NOT land in the session-default workspace B's usage.db"
        );
    }

    #[tokio::test]
    /// Regression for
    /// docs/issues/archive/2026-08-20-worktree-removal-deletes-its-usage-telemetry.md: a call
    /// pinned into a linked worktree used to write its telemetry to `<worktree>/.codescout/
    /// usage.db`, which is deleted along with the worktree at the end of its life. It must
    /// land in the MAIN checkout's durable db instead, still tagged with the worktree's own
    /// root via `project_root` so it stays distinguishable.
    async fn record_content_pinned_into_a_worktree_writes_to_the_main_checkouts_db() {
        use serde_json::json;

        let main = tempfile::tempdir().unwrap();
        let worktree = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(main.path().join(".codescout")).unwrap();
        let canon_main = std::fs::canonicalize(main.path()).unwrap();
        let canon_worktree = std::fs::canonicalize(worktree.path()).unwrap();

        // Shape a linked worktree the same way `worktree_main_root`'s own unit test does:
        // a `.git` FILE pointing `gitdir: <main>/.git/worktrees/<name>`.
        std::fs::write(
            worktree.path().join(".git"),
            // `join`, not concatenation — `canon_main` is canonicalized, and a verbatim
            // Windows path does not treat `/` as a separator, so the concatenated form
            // parses as a single component and the worktree goes undetected.
            format!(
                "gitdir: {}\n",
                canon_main
                    .join(".git")
                    .join("worktrees")
                    .join("feat")
                    .display()
            ),
        )
        .unwrap();

        let agent = crate::agent::Agent::new(Some(canon_main.clone()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent,
            false,
            "wt-session".to_string(),
            "cc-wt".to_string(),
            None,
            None,
        );
        let input = json!({"query": "x"});

        let _ = recorder
            .record_content("symbols", &input, Some(&canon_worktree), || async {
                Ok(vec![Content::text("ok")])
            })
            .await;

        assert!(
            !worktree.path().join(".codescout").join("usage.db").exists(),
            "the worktree's own usage.db must never be created — it would be deleted \
             with the worktree"
        );

        let conn = crate::usage::db::open_db(&canon_main).unwrap();
        let (count, project_root): (i64, String) = conn
            .query_row(
                "SELECT COUNT(*), MAX(project_root) FROM tool_calls",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(
            count, 1,
            "the call's telemetry must land in the MAIN checkout's usage.db"
        );
        assert_eq!(
            project_root,
            canon_worktree.to_string_lossy(),
            "project_root must still name the worktree, so the row stays distinguishable \
             from the main checkout's own calls"
        );
    }

    #[tokio::test]
    async fn record_content_stores_output_for_errors_in_debug_mode() {
        use serde_json::json;

        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent.clone(),
            true,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );
        let input = json!({"path": "/bad/path"});

        let _ = recorder
            .record_content("read_file", &input, None, || async {
                Err(anyhow::anyhow!("file not found"))
            })
            .await;

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let (inp, out): (Option<String>, Option<String>) = conn
            .query_row("SELECT input_json, output_json FROM tool_calls", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();

        assert!(inp.is_some(), "input_json should be populated");
        assert!(out.is_some(), "output_json should be populated for errors");
        assert!(out.unwrap().contains("file not found"));
    }

    /// A `RecoverableError` stores `outcome="recoverable_error"`; a hard error does not.
    ///
    /// **Both directions, in one database, because either alone is monotone.**
    /// Asserting only the recoverable row passes against a classifier that
    /// returns `"recoverable_error"` for everything — which is the same
    /// two-value column this bug was about, relabelled. Asserting only the
    /// hard row is what the code did before the fix.
    ///
    /// **It asserts the STORED ROW, not `classify_content_result`'s return.**
    /// That is the whole point of siting it here: the classifier could be
    /// unit-tested green while the value never reached `usage.db`, because
    /// the disposition is decided by `route_tool_error` in `src/server.rs`
    /// *after* the recorder has already written. A unit test of the
    /// classifier cannot see that ordering; this traverses it.
    ///
    /// Measured before the fix: 0 `recoverable_error` rows in 57k calls, in a
    /// column documented and queried as a three-value taxonomy, with two live
    /// queries filtering on the dead value and returning empty without saying
    /// so.
    ///
    /// docs/issues/archive/2026-09-02-recoverable-error-outcome-is-unreachable-in-production.md
    #[tokio::test]
    async fn record_content_distinguishes_a_recoverable_error_from_a_hard_one() {
        use serde_json::json;

        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent.clone(),
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );
        let input = json!({});

        // The shape every codescout guard uses: a RecoverableError travelling
        // as `Err`, routed to isError:false further up. Before the fix this
        // landed as "error", indistinguishable from the row below it.
        let _ = recorder
            .record_content("edit_file", &input, None, || async {
                Err(crate::error::RecoverableError::new("0 matches for old_string").into())
            })
            .await;
        let _ = recorder
            .record_content("read_file", &input, None, || async {
                Err(anyhow::anyhow!("file not found"))
            })
            .await;

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let mut stmt = conn
            .prepare("SELECT tool_name, outcome FROM tool_calls ORDER BY tool_name")
            .unwrap();
        let rows: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();

        assert_eq!(
            rows,
            vec![
                ("edit_file".to_string(), "recoverable_error".to_string()),
                ("read_file".to_string(), "error".to_string()),
            ],
            "the outcome column must separate a guard firing correctly from a hard \
                 failure; got {rows:?}"
        );
    }

    /// `input_json` is recorded with or without `--debug` (decided 2026-11-02, bug
    /// 20d94ebc7deec094): a row that cannot say what was asked makes every query over `input_json`
    /// answer for a fraction of the calls. `output_json` stays debug-only: it is the large half.
    #[tokio::test]
    async fn record_content_records_input_in_normal_mode() {
        use serde_json::json;

        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent.clone(),
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );
        let input = json!({"query": "test_symbol"});

        let _ = recorder
            .record_content("symbols", &input, None, || async {
                Ok(vec![Content::text("found it")])
            })
            .await;

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let (inp, out, sid, cs): (Option<String>, Option<String>, String, String) = conn
            .query_row(
                "SELECT input_json, output_json, session_id, codescout_sha FROM tool_calls",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();

        assert!(
            inp.as_deref().is_some_and(|s| s.contains("test_symbol")),
            "input_json is recorded in normal mode, got {inp:?}"
        );
        assert!(out.is_none(), "output_json stays debug-only");
        assert_eq!(sid, "test-session", "session_id should always be set");
        assert!(!cs.is_empty(), "codescout_sha should always be set");
    }

    #[tokio::test]
    async fn record_content_populates_friction_fields_on_overflow() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent.clone(),
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );
        let input = json!({"name_path": "LspManager/get_or_start", "path": "src/lsp/manager.rs"});

        let _ = recorder
            .record_content("symbols", &input, None, || async {
                Ok(vec![Content::text(
                    r#"{"output_id":"@tool_x","summary":"...","buffered_bytes":10000}"#.to_string(),
                )])
            })
            .await;

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let (overflowed, ft, tok, pr): (i64, Option<String>, Option<i64>, Option<String>) = conn
            .query_row(
                "SELECT overflowed, friction_target, overflow_tokens, project_root FROM tool_calls",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(overflowed, 1, "output_id envelope -> overflowed");
        assert_eq!(ft.as_deref(), Some("LspManager/get_or_start"));
        assert_eq!(tok, Some(2500), "10000 bytes / 4");
        assert!(pr.is_some(), "project_root always set");
    }

    /// The wiring from extractor to column, end to end — and the reason these are
    /// columns at all.
    ///
    /// `debug` is **false** here, so `output_json` is NULL (`input_json` is recorded either way
    /// since 2026-11-02). If
    /// the linkage were derived at query time from those blobs instead of recorded,
    /// this row would carry no linkage whatever and the join would have nothing to
    /// stand on. That is the whole argument against the precedent in
    /// `extract_friction_target_ignores_shell_commands` ("already recoverable at query
    /// time, so storing a derived form buys nothing") — true of `command`, false here,
    /// because that reasoning assumed a debug-gated field would be present.
    #[tokio::test]
    async fn record_content_records_buffer_linkage_with_debug_off() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent.clone(),
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );

        // A call that BOTH names an existing handle and overflows into a new one, so a
        // swap of the two fields cannot pass by writing the same value to both.
        let input = json!({"path": "@cmd_prior1"});
        let _ = recorder
            .record_content("read_file", &input, None, || async {
                Ok(vec![Content::text(
                    r#"{"output_id":"@tool_fresh2","buffered_bytes":10000}"#.to_string(),
                )])
            })
            .await;

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let (out, emitted, reads): (Option<String>, Option<String>, Option<String>) = conn
            .query_row(
                "SELECT output_json, emitted_output_id, read_output_ids FROM tool_calls",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert!(
            out.is_none(),
            "debug is off, so the emitted handle is in no blob: this is the configuration the columns exist for"
        );
        assert_eq!(
            emitted.as_deref(),
            Some("@tool_fresh2"),
            "the handle this call handed out"
        );
        assert_eq!(
            reads.as_deref(),
            Some(r#"["@cmd_prior1"]"#),
            "the handle this call named — a DIFFERENT value, so a field swap reds here"
        );
    }

    /// A background start hands out a job handle, but no output was buffered. The row must not
    /// count as an overflow, and it must still name the handle: a later read joins on it.
    #[tokio::test]
    async fn a_background_start_is_recorded_with_its_handle_and_not_as_an_overflow() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent.clone(),
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );

        let input = json!({"command": "true", "run_in_background": true});
        let _ = recorder
            .record_content("run_command", &input, None, || async {
                Ok(vec![Content::text(
                    r#"{"output_id":"@bg_00000001","hint":"Started"}"#.to_string(),
                )])
            })
            .await;

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let (outcome, overflowed, emitted): (String, i64, Option<String>) = conn
            .query_row(
                "SELECT outcome, overflowed, emitted_output_id FROM tool_calls",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(outcome, "success");
        assert_eq!(emitted.as_deref(), Some("@bg_00000001"));
        assert_eq!(overflowed, 0, "a started job is not an overflow");
    }

    /// Record-only wiring: the client asserted a `claudecode/toolUseId` on this call
    /// (via `UsageRecorder::new`'s new final field, standing in for the server's
    /// `_meta` read), and it lands in the column unconditionally — `debug` is off
    /// here on purpose, mirroring `record_content_records_buffer_linkage_with_debug_off`
    /// above: `output_json` stays NULL while `tool_use_id` is populated, which is the
    /// whole point of a column rather than something a debug-only blob could derive.
    #[tokio::test]
    async fn record_content_records_tool_use_id_with_debug_off() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent.clone(),
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            Some("toolu_01X".to_string()),
        );

        let input = json!({"query": "x"});
        let _ = recorder
            .record_content("symbols", &input, None, || async {
                Ok(vec![Content::text("ok")])
            })
            .await;

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let (inp, tool_use_id): (Option<String>, Option<String>) = conn
            .query_row("SELECT input_json, tool_use_id FROM tool_calls", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert!(
            inp.is_some(),
            "input_json is recorded without debug since 2026-11-02"
        );
        assert_eq!(
            tool_use_id.as_deref(),
            Some("toolu_01X"),
            "the tool_use_id must be recorded even though debug is off"
        );
    }
    /// Wiring, not logic (`result_facts` is pinned on its own): through `record_content`, with
    /// debug OFF, a `run_command` result's exit code and size and the client the server named
    /// all land in their columns while `output_json` stays NULL. A recorder nobody told about
    /// a client records NULL, never a stand-in name.
    #[tokio::test]
    async fn record_content_records_result_facts_and_the_client_with_debug_off() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let named = UsageRecorder::new(
            agent.clone(),
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        )
        .with_client(Some("codex".to_string()));
        let unnamed = UsageRecorder::new(
            agent.clone(),
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );

        let body = r#"{"exit_code":7,"stdout":"nope"}"#;
        let input = json!({"command": "false"});
        let _ = named
            .record_content("run_command", &input, None, || async {
                Ok(vec![Content::text(body)])
            })
            .await;
        let _ = unnamed
            .record_content("grep", &json!({"pattern": "x"}), None, || async {
                Ok(vec![Content::text("ok")])
            })
            .await;
        // A command held for acknowledgement ran nothing; its row says so in `command_held`.
        let held_body = r#"{"pending_ack":"@ack_00000001"}"#;
        let _ = named
            .record_content(
                "run_command",
                &json!({"command": "rm -rf x"}),
                None,
                || async { Ok(vec![Content::text(held_body)]) },
            )
            .await;

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        type Row = (
            String,
            Option<String>,
            Option<i64>,
            Option<i64>,
            Option<i64>,
            Option<String>,
        );
        let rows: Vec<Row> = conn
            .prepare(
                "SELECT tool_name, client_name, command_exit, command_timed_out, \
                     output_bytes, output_json FROM tool_calls ORDER BY id",
            )
            .unwrap()
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            rows,
            vec![
                (
                    "run_command".to_string(),
                    Some("codex".to_string()),
                    Some(7),
                    None,
                    Some(body.len() as i64),
                    None,
                ),
                ("grep".to_string(), None, None, None, Some(2), None),
                (
                    "run_command".to_string(),
                    Some("codex".to_string()),
                    None,
                    None,
                    Some(held_body.len() as i64),
                    None,
                ),
            ]
        );
        let held: Vec<Option<i64>> = conn
            .prepare("SELECT command_held FROM tool_calls ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(held, vec![None, None, Some(1)]);
    }
    /// FR-2, gap (1): a background start's row gets the job's exit in either order. The supervisor
    /// reports the end through `job_ends::job_ended`; a job such as `exit 7` can end before the
    /// recorder has written the row, so the end must wait for it, and a slow job's end must find
    /// the row already there.
    #[tokio::test]
    async fn a_background_starts_row_gets_the_exit_whichever_comes_first() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent,
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );
        let start = |key: &str| format!(r#"{{"output_id":"@bg_00000001","record":"{key}"}}"#);
        let (ends_after, ends_before) = ("test-job-row-then-end", "test-job-end-then-row");

        // Row first, end later.
        let body = start(ends_after);
        let _ = recorder
            .record_content(
                "run_command",
                &json!({"command": "sleep 1"}),
                None,
                || async { Ok(vec![Content::text(body)]) },
            )
            .await;
        job_ends::job_ended(ends_after, Some(7));

        // End first, row later.
        job_ends::job_ended(ends_before, Some(3));
        let body = start(ends_before);
        let _ = recorder
            .record_content(
                "run_command",
                &json!({"command": "exit 3"}),
                None,
                || async { Ok(vec![Content::text(body)]) },
            )
            .await;

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let exits: Vec<Option<i64>> = conn
            .prepare("SELECT command_exit FROM tool_calls ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(exits, vec![Some(7), Some(3)]);
    }

    /// The other half of the same wiring: a client that sent no `claudecode/toolUseId`
    /// (or a server that resolved none) must leave the column NULL, not some sentinel —
    /// the migration comment's NULL-ambiguity note only holds if an absent id and a
    /// pre-migration row are the same NULL, never a stand-in string.
    #[tokio::test]
    async fn record_content_records_null_tool_use_id_when_the_client_sent_none() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent.clone(),
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );

        let input = json!({"query": "x"});
        let _ = recorder
            .record_content("symbols", &input, None, || async {
                Ok(vec![Content::text("ok")])
            })
            .await;

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let tool_use_id: Option<String> = conn
            .query_row("SELECT tool_use_id FROM tool_calls", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            tool_use_id, None,
            "no tool_use_id was passed in — the column must be NULL, not a sentinel"
        );
    }

    /// Review Focus 2: an `Err` before the fan-out writes NULL, never `"[]"`. That is
    /// the "never ran" half of the column's contract. On its own this is an absence
    /// assertion, which a recorder that never writes the column also satisfies;
    /// `record_content_writes_the_sinks_value` below is its positive half.
    #[tokio::test]
    async fn record_content_writes_null_deliveries_when_the_fan_out_never_ran() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent.clone(),
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );

        let _ = recorder
            .record_content("symbols", &json!({"query": "x"}), None, || async {
                // Load-bearing: returns WITHOUT calling `deliveries::record`, which is
                // what an `Err` out of `Tool::call` does before `call_content` reaches
                // the fan-out.
                Err(anyhow::anyhow!("boom"))
            })
            .await;

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let (outcome, deliveries): (String, Option<String>) = conn
            .query_row("SELECT outcome, deliveries_json FROM tool_calls", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(outcome, "error", "the row is the failed call's own");
        assert_eq!(
            deliveries, None,
            "the fan-out never ran, so NULL; \"[]\" would claim it ran and delivered nothing"
        );
    }

    /// The sink's value reaches the column, with `debug` off: the value recorded
    /// inside the closure is what `write_content` writes, not a default.
    #[tokio::test]
    async fn record_content_writes_the_sinks_value() {
        use crate::usage::deliveries::{BlockDigest, DeliveryRecord};
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent.clone(),
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );

        let fixture = DeliveryRecord {
            engine: "session-opener",
            ledger_keys: vec!["k".to_string()],
            blocks: vec![BlockDigest {
                sha256: "00".to_string(),
                bytes: 1,
            }],
            hint: true,
            rearm: vec![],
        };
        let _ = recorder
            .record_content("symbols", &json!({"query": "x"}), None, || async move {
                crate::usage::deliveries::record(vec![fixture]);
                Ok(vec![Content::text("ok")])
            })
            .await;

        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let deliveries: Option<String> = conn
            .query_row("SELECT deliveries_json FROM tool_calls", [], |r| r.get(0))
            .unwrap();
        let parsed: Value = serde_json::from_str(
            deliveries
                .as_deref()
                .expect("the closure recorded, so the column must not be NULL"),
        )
        .unwrap();
        // A literal, not `serde_json::to_value(fixture)`: the expected shape must not
        // be produced by the serializer under test.
        assert_eq!(
            parsed,
            json!([{
                "engine": "session-opener",
                "ledger_keys": ["k"],
                "blocks": [{"sha256": "00", "bytes": 1}],
                "hint": true,
            }])
        );
    }

    fn concept_decision(files: usize) -> crate::concept_search::Decision {
        use crate::concept_search::{Decision, GrepHits, Outcome, Scope, Source, Verdict};
        Decision {
            source: Source::McpGrep,
            pattern: "how does retry work".to_string(),
            scope: Scope::File("src/a.rs".to_string()),
            verdict: Verdict {
                score: 0.7,
                vetoed: false,
                signals: vec!["multi_word"],
                query: Some("how does retry work".to_string()),
                reason: "fires",
            },
            fired: true,
            hits_in: Some(GrepHits {
                lines: 3,
                files: (0..files).map(|i| format!("src/f{i}.rs")).collect(),
            }),
            outcome: Outcome::NoHits,
            error: None,
            attached: Vec::new(),
            attached_bytes: 0,
            search_ms: Some(12),
        }
    }

    async fn run_in(dir: &std::path::Path, decision: Option<crate::concept_search::Decision>) {
        std::fs::create_dir_all(dir.join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.to_path_buf()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent,
            false,
            "test-session".to_string(),
            "cc-test".to_string(),
            None,
            None,
        );
        let out = recorder
            .record_content(
                "grep",
                &serde_json::json!({"pattern": "x"}),
                None,
                || async move {
                    if let Some(d) = decision {
                        crate::usage::concept_rows::record(d);
                    }
                    Ok(vec![Content::text("ok")])
                },
            )
            .await;
        assert!(
            out.is_ok(),
            "the call's result is never changed by recording"
        );
    }

    async fn run_with_concept(
        decision: Option<crate::concept_search::Decision>,
    ) -> (tempfile::TempDir, rusqlite::Connection) {
        let dir = tempfile::tempdir().unwrap();
        run_in(dir.path(), decision).await;
        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        (dir, conn)
    }

    fn count(conn: &rusqlite::Connection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }

    /// An old and a recent row in both tables, written before the call under test.
    fn seed_concept_row(conn: &rusqlite::Connection, tool_call_id: i64, age: &str) {
        conn.execute(
            "INSERT INTO concept_searches (called_at, tool_call_id, source, detector_version, \
             pattern, scope, score, fired, signals_json, reason, outcome) \
             VALUES (datetime('now', ?1), ?2, 'mcp_grep', 2, 'p', 'project', 0.5, 0, '[]', 'r', 'off')",
            rusqlite::params![age, tool_call_id],
        )
        .unwrap();
    }

    #[tokio::test]
    async fn the_link_is_the_calls_own_id_not_the_first_or_the_latest_row() {
        let dir = tempfile::tempdir().unwrap();
        run_in(dir.path(), None).await;
        run_in(dir.path(), Some(concept_decision(1))).await;
        run_in(dir.path(), None).await;
        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        let second: i64 = conn
            .query_row(
                "SELECT id FROM tool_calls ORDER BY id LIMIT 1 OFFSET 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let linked: i64 = conn
            .query_row("SELECT tool_call_id FROM concept_searches", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(count(&conn, "tool_calls"), 3);
        assert_eq!(linked, second);
    }

    #[tokio::test]
    async fn a_sweeping_call_removes_old_concept_rows_and_keeps_recent_ones() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        conn.execute(
            "INSERT INTO tool_calls (tool_name, called_at, latency_ms, outcome) \
             VALUES ('old', datetime('now', '-31 days'), 1, 'success')",
            [],
        )
        .unwrap();
        seed_concept_row(&conn, 1, "-31 days");
        seed_concept_row(&conn, 1, "-1 days");
        run_in(dir.path(), None).await;
        assert_eq!(count(&conn, "tool_calls"), 1, "only the new call remains");
        assert_eq!(count(&conn, "concept_searches"), 1);
        let age_ok: bool = conn
            .query_row(
                "SELECT called_at > datetime('now', '-30 days') FROM concept_searches",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(age_ok, "the surviving row is the recent one");
    }

    #[tokio::test]
    async fn a_call_whose_sweep_deletes_nothing_does_not_run_the_concept_sweep() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        seed_concept_row(&conn, 1, "-31 days");
        run_in(dir.path(), None).await;
        assert_eq!(
            count(&conn, "concept_searches"),
            1,
            "no old tool_calls row, so the gated concept sweep did not run"
        );
    }

    #[tokio::test]
    async fn a_failing_concept_insert_is_logged_and_the_call_and_its_row_survive() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        conn.execute_batch(
            "CREATE TRIGGER fail_concept BEFORE INSERT ON concept_searches \
             BEGIN SELECT RAISE(ABORT, 'boom'); END;",
        )
        .unwrap();
        run_in(dir.path(), Some(concept_decision(1))).await;
        assert_eq!(count(&conn, "tool_calls"), 1);
        assert_eq!(count(&conn, "concept_searches"), 0);
    }

    #[tokio::test]
    async fn a_concept_decision_recorded_in_scope_becomes_a_row_linked_to_its_call() {
        let (_dir, conn) = run_with_concept(Some(concept_decision(2))).await;
        let call_id: i64 = conn
            .query_row("SELECT id FROM tool_calls", [], |r| r.get(0))
            .unwrap();
        let (n, tcid, outcome, pattern, fired, scope, source): (
            i64,
            i64,
            String,
            String,
            i64,
            String,
            String,
        ) = conn
            .query_row(
                "SELECT COUNT(*), tool_call_id, outcome, pattern, fired, scope, source \
                 FROM concept_searches",
                [],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(n, 1);
        assert_eq!(tcid, call_id);
        assert_eq!(outcome, "no_hits");
        assert_eq!(pattern, "how does retry work");
        assert_eq!(fired, 1);
        assert_eq!(scope, "file");
        assert_eq!(source, "mcp_grep");
    }

    #[tokio::test]
    async fn a_call_with_no_concept_decision_writes_no_concept_row() {
        let (_dir, conn) = run_with_concept(None).await;
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM concept_searches", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }

    #[tokio::test]
    async fn grep_files_json_is_capped_at_50() {
        let (_dir, conn) = run_with_concept(Some(concept_decision(80))).await;
        let (json, files): (String, i64) = conn
            .query_row(
                "SELECT grep_files_json, grep_hit_files FROM concept_searches",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        let v: Vec<String> = serde_json::from_str(&json).unwrap();
        assert_eq!(v.len(), 50);
        assert_eq!(
            files, 80,
            "the count is the real one, only the list is capped"
        );
    }

    #[tokio::test]
    async fn the_query_is_stored_only_for_a_row_that_searched() {
        let mut scored = concept_decision(1);
        scored.fired = false;
        scored.search_ms = None;
        scored.outcome = crate::concept_search::Outcome::NotConcept;
        let (_dir, conn) = run_with_concept(Some(scored)).await;
        let q: Option<String> = conn
            .query_row("SELECT query FROM concept_searches", [], |r| r.get(0))
            .unwrap();
        assert_eq!(q, None, "a scored, not-fired row has no query (spec §4)");

        let (_dir, conn) = run_with_concept(Some(concept_decision(1))).await;
        let q: Option<String> = conn
            .query_row("SELECT query FROM concept_searches", [], |r| r.get(0))
            .unwrap();
        assert_eq!(q.as_deref(), Some("how does retry work"));
    }

    /// Create a real git repository (`main/`) and a real linked worktree (`wt/`) inside a
    /// temporary directory, returning `(tempdir, canon_main, canon_wt)`.
    fn create_git_repo_with_linked_worktree(
    ) -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let host = tempfile::tempdir().unwrap();
        let main = host.path().join("main");
        let wt = host.path().join("wt");
        std::fs::create_dir(&main).unwrap();

        let empty_gitconfig = host.path().join(".gitconfig-empty");
        std::fs::write(&empty_gitconfig, "").unwrap();

        let run_git = |cwd: &std::path::Path, args: &[&str]| {
            let out = std::process::Command::new("git")
                .env_remove("GIT_DIR")
                .env_remove("GIT_WORK_TREE")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", &empty_gitconfig)
                .current_dir(cwd)
                .args(args)
                .output()
                .expect("spawn git");
            assert!(
                out.status.success(),
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&out.stderr)
            );
        };
        run_git(&main, &["init", "-q"]);
        run_git(&main, &["config", "user.email", "test@example.com"]);
        run_git(&main, &["config", "user.name", "Test"]);
        run_git(&main, &["config", "commit.gpgsign", "false"]);
        run_git(&main, &["commit", "-q", "--allow-empty", "-m", "init"]);
        run_git(
            &main,
            &["worktree", "add", "-q", "-b", "feat", wt.to_str().unwrap()],
        );

        let canon_main = std::fs::canonicalize(&main).unwrap();
        let canon_wt = std::fs::canonicalize(&wt).unwrap();
        (host, canon_main, canon_wt)
    }

    /// Regression for
    /// docs/boxes/quality/bugs/2026-12-28-a-dropped-usage-row-s-line-goes-to-the-focused-project-s.md:
    /// when the focused project is a linked worktree and the main checkout's `usage.db` is locked
    /// past the busy timeout, the dropped-row line must land beside the main checkout's database,
    /// not inside the worktree's `.codescout/`.
    #[tokio::test]
    async fn dropped_row_for_focused_worktree_writes_beside_main_checkouts_db() {
        let (_host, canon_main, canon_wt) = create_git_repo_with_linked_worktree();
        // Load-bearing: creating `<wt>/.codescout/` ensures the old buggy path (writing under
        // `self.agent.project_root()`) would have succeeded here instead of failing on NotFound,
        // so the absence assertion on `<wt>` below is non-vacuous.
        std::fs::create_dir_all(canon_wt.join(".codescout")).unwrap();

        let locker = db::open_db(&canon_main).unwrap();
        locker.execute_batch("BEGIN EXCLUSIVE").unwrap();

        let agent = crate::agent::Agent::new(Some(canon_wt.clone()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent,
            false,
            "wt-session".to_string(),
            "cc-wt".to_string(),
            None,
            None,
        )
        .with_open_wait(std::time::Duration::from_millis(25));

        let answer = recorder
            .record_content(
                "symbols",
                &serde_json::json!({"query": "x"}),
                None,
                || async { Ok(vec![Content::text("ok")]) },
            )
            .await;
        recorder
            .record_abandoned(
                "read_file",
                "2026-12-28 12:00:00.000",
                500,
                &serde_json::json!({"path": "src/lib.rs"}),
                None,
                anyhow::anyhow!("timed out"),
            )
            .await;

        locker.execute_batch("ROLLBACK").unwrap();
        drop(locker);

        assert!(answer.is_ok(), "dropped row must not fail the tool answer");
        let main_log = canon_main.join(".codescout").join("usage-dropped-rows.log");
        let wt_log = canon_wt.join(".codescout").join("usage-dropped-rows.log");
        let text = std::fs::read_to_string(&main_log)
            .expect("dropped-row lines must land beside the main checkout's usage.db");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines.len(),
            2,
            "expected record_content + record_abandoned: {text:?}"
        );
        let cols0: Vec<&str> = lines[0].split('\t').collect();
        assert_eq!(cols0.len(), 7, "{text:?}");
        assert_eq!(cols0[1], "symbols", "{text:?}");
        assert_eq!(cols0[2], "-", "{text:?}");
        assert!(
            cols0[3].to_lowercase().contains("locked") || cols0[3].to_lowercase().contains("busy"),
            "error chain must report lock contention: {text:?}"
        );
        let cols1: Vec<&str> = lines[1].split('\t').collect();
        assert_eq!(cols1.len(), 7, "{text:?}");
        assert_eq!(cols1[0], "2026-12-28 12:00:00.000", "{text:?}");
        assert_eq!(cols1[1], "read_file", "{text:?}");
        assert_eq!(cols1[2], "-", "{text:?}");
        assert!(
            !wt_log.exists(),
            "dropped-row log must never be written in the linked worktree's .codescout/"
        );
        assert!(
            !canon_wt.join(".codescout").join("usage.db").exists(),
            "the linked worktree must never get its own usage.db"
        );
    }

    /// Regression for
    /// docs/boxes/quality/bugs/2026-12-28-a-dropped-usage-row-s-line-goes-to-the-focused-project-s.md:
    /// when a call carries a `workspace=` pin and the pinned project's `usage.db` is locked past
    /// the busy timeout, the dropped-row line must land beside the pinned project's database, not
    /// in the focused project.
    #[tokio::test]
    async fn dropped_row_for_workspace_pin_writes_beside_pinned_projects_db() {
        let dir_a = tempfile::tempdir().unwrap();
        let dir_b = tempfile::tempdir().unwrap();
        let canon_a = std::fs::canonicalize(dir_a.path()).unwrap();
        let canon_b = std::fs::canonicalize(dir_b.path()).unwrap();
        // Load-bearing: creating `<A>/.codescout/` ensures the old buggy path would have written
        // to `<A>/.codescout/usage-dropped-rows.log` instead of failing on NotFound.
        std::fs::create_dir_all(canon_a.join(".codescout")).unwrap();

        let locker = db::open_db(&canon_b).unwrap();
        locker.execute_batch("BEGIN EXCLUSIVE").unwrap();

        let agent = crate::agent::Agent::new(Some(canon_a.clone()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent,
            false,
            "pin-session".to_string(),
            "cc-pin".to_string(),
            None,
            None,
        )
        .with_open_wait(std::time::Duration::from_millis(25));

        let answer = recorder
            .record_content(
                "symbols",
                &serde_json::json!({"query": "x"}),
                Some(&canon_b),
                || async { Ok(vec![Content::text("ok")]) },
            )
            .await;

        locker.execute_batch("ROLLBACK").unwrap();
        drop(locker);

        assert!(answer.is_ok());
        let log_b = canon_b.join(".codescout").join("usage-dropped-rows.log");
        let log_a = canon_a.join(".codescout").join("usage-dropped-rows.log");
        let text = std::fs::read_to_string(&log_b)
            .expect("dropped-row line must land beside the pinned project's usage.db");
        let cols: Vec<&str> = text.lines().next().unwrap().split('\t').collect();
        assert_eq!(cols.len(), 7, "{text:?}");
        assert_eq!(cols[1], "symbols", "{text:?}");
        assert_eq!(cols[2], canon_b.display().to_string(), "{text:?}");
        assert!(
            !log_a.exists(),
            "focused project A must not receive a dropped-row line for a call pinned to B"
        );
    }

    /// When a call is pinned to a linked worktree of project B, the database belongs to B's main
    /// checkout — so a dropped row's line must land in B's main checkout, not in focused project A
    /// and not in B's linked worktree.
    #[tokio::test]
    async fn dropped_row_for_workspace_pin_into_worktree_writes_beside_pinned_main_db() {
        let dir_a = tempfile::tempdir().unwrap();
        let canon_a = std::fs::canonicalize(dir_a.path()).unwrap();
        // Load-bearing: `<A>/.codescout/` exists so the old focused-project path would have
        // written there if not fixed.
        std::fs::create_dir_all(canon_a.join(".codescout")).unwrap();

        let (_host_b, canon_b_main, canon_b_wt) = create_git_repo_with_linked_worktree();
        let locker = db::open_db(&canon_b_main).unwrap();
        locker.execute_batch("BEGIN EXCLUSIVE").unwrap();

        let agent = crate::agent::Agent::new(Some(canon_a.clone()))
            .await
            .unwrap();
        let recorder = UsageRecorder::new(
            agent,
            false,
            "pin-wt-session".to_string(),
            "cc-pin-wt".to_string(),
            None,
            None,
        )
        .with_open_wait(std::time::Duration::from_millis(25));

        let answer = recorder
            .record_content(
                "grep",
                &serde_json::json!({"pattern": "x"}),
                Some(&canon_b_wt),
                || async { Ok(vec![Content::text("ok")]) },
            )
            .await;

        locker.execute_batch("ROLLBACK").unwrap();
        drop(locker);

        assert!(answer.is_ok());
        let log_b_main = canon_b_main
            .join(".codescout")
            .join("usage-dropped-rows.log");
        let text = std::fs::read_to_string(&log_b_main)
            .expect("dropped-row line must land beside B's main checkout usage.db");
        let cols: Vec<&str> = text.lines().next().unwrap().split('\t').collect();
        assert_eq!(cols.len(), 7, "{text:?}");
        assert_eq!(cols[1], "grep", "{text:?}");
        assert_eq!(cols[2], canon_b_wt.display().to_string(), "{text:?}");
        assert!(
            !canon_a
                .join(".codescout")
                .join("usage-dropped-rows.log")
                .exists(),
            "focused project A must not receive the pinned worktree's dropped-row line"
        );
        assert!(
            !canon_b_wt
                .join(".codescout")
                .join("usage-dropped-rows.log")
                .exists(),
            "the pinned worktree must not receive a dropped-row log in its own .codescout/"
        );
        assert!(
            !canon_b_wt.join(".codescout").join("usage.db").exists(),
            "the pinned worktree must never get its own usage.db"
        );
    }

    /// When `workspace_override` cannot be resolved (e.g. a missing directory), `note_dropped_row`
    /// falls back to the focused project's `db_root` — resolving `worktree_main_root` when the
    /// focused project is a linked worktree — and never creates `.codescout/` or the missing path.
    #[tokio::test]
    async fn dropped_row_with_unresolvable_workspace_pin_falls_back_to_focused_db_root() {
        let host = tempfile::tempdir().unwrap();
        let missing = host.path().join("does-not-exist");

        // 1. Plain focused project A with `.codescout/` present: falls back to A.
        let dir_a = tempfile::tempdir().unwrap();
        let canon_a = std::fs::canonicalize(dir_a.path()).unwrap();
        std::fs::create_dir_all(canon_a.join(".codescout")).unwrap();
        let agent_a = crate::agent::Agent::new(Some(canon_a.clone()))
            .await
            .unwrap();
        let recorder_a = UsageRecorder::new(
            agent_a,
            false,
            "fb-a".to_string(),
            "cc-fb-a".to_string(),
            None,
            None,
        );
        let ans = recorder_a
            .record_content(
                "symbols",
                &serde_json::json!({}),
                Some(&missing),
                || async { Ok(vec![Content::text("ok")]) },
            )
            .await;
        assert!(ans.is_ok());
        assert!(!missing.exists(), "a missing pin must never be created");
        let log_a =
            std::fs::read_to_string(canon_a.join(".codescout").join("usage-dropped-rows.log"))
                .expect("fallback must write to focused project A's .codescout/");
        let cols_a: Vec<&str> = log_a.lines().next().unwrap().split('\t').collect();
        assert_eq!(cols_a[1], "symbols", "{log_a:?}");
        assert_eq!(cols_a[2], missing.display().to_string(), "{log_a:?}");

        // 2. Focused linked worktree with `.codescout/` present in both main and worktree:
        //    fallback still resolves `worktree_main_root` and writes to `<main>/.codescout/`.
        let (_wt_host, canon_main, canon_wt) = create_git_repo_with_linked_worktree();
        std::fs::create_dir_all(canon_main.join(".codescout")).unwrap();
        // Load-bearing: `<wt>/.codescout/` exists so the old buggy path would have written there.
        std::fs::create_dir_all(canon_wt.join(".codescout")).unwrap();
        let agent_wt = crate::agent::Agent::new(Some(canon_wt.clone()))
            .await
            .unwrap();
        let recorder_wt = UsageRecorder::new(
            agent_wt,
            false,
            "fb-wt".to_string(),
            "cc-fb-wt".to_string(),
            None,
            None,
        );
        let ans = recorder_wt
            .record_content(
                "symbols",
                &serde_json::json!({}),
                Some(&missing),
                || async { Ok(vec![Content::text("ok")]) },
            )
            .await;
        assert!(ans.is_ok());
        assert!(!missing.exists());
        let log_main =
            std::fs::read_to_string(canon_main.join(".codescout").join("usage-dropped-rows.log"))
                .expect("worktree fallback must write beside main checkout's database");
        let cols_main: Vec<&str> = log_main.lines().next().unwrap().split('\t').collect();
        assert_eq!(cols_main[1], "symbols", "{log_main:?}");
        assert_eq!(cols_main[2], missing.display().to_string(), "{log_main:?}");
        assert!(
            !canon_wt
                .join(".codescout")
                .join("usage-dropped-rows.log")
                .exists(),
            "worktree fallback must not write into the linked worktree's .codescout/"
        );

        // 3. Focused project whose `.codescout/` directory is absent: best-effort, never panics,
        //    never creates `.codescout/`.
        let dir_c = tempfile::tempdir().unwrap();
        let canon_c = std::fs::canonicalize(dir_c.path()).unwrap();
        let agent_c = crate::agent::Agent::new(Some(canon_c.clone()))
            .await
            .unwrap();
        // `Agent::new` may create `.codescout/` during workspace setup; remove it so this case
        // actually exercises `note_dropped_row` with a missing `.codescout/` directory.
        let _ = std::fs::remove_dir_all(canon_c.join(".codescout"));
        assert!(!canon_c.join(".codescout").exists());
        let recorder_c = UsageRecorder::new(
            agent_c,
            false,
            "fb-c".to_string(),
            "cc-fb-c".to_string(),
            None,
            None,
        );
        let ans = recorder_c
            .record_content(
                "symbols",
                &serde_json::json!({}),
                Some(&missing),
                || async { Ok(vec![Content::text("ok")]) },
            )
            .await;
        assert!(ans.is_ok());
        assert!(
            !canon_c.join(".codescout").exists(),
            "note_dropped_row must not create .codescout/ when absent"
        );
    }
}
