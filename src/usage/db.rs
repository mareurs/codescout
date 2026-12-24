use anyhow::Result;
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};

pub fn open_db(project_root: &Path) -> Result<Connection> {
    open_db_waiting(project_root, std::time::Duration::from_secs(5))
}

/// [`open_db`] with the longest wait for a lock chosen by the caller: the server waits 5 s, the
/// door (`usage::door`, repairing a file that is behind its build) a shorter time.
pub(crate) fn open_db_waiting(
    project_root: &Path,
    wait: std::time::Duration,
) -> Result<Connection> {
    let path = project_root.join(".codescout").join("usage.db");
    // Create `.codescout/` ONLY, never the root above it: `create_dir_all` over a root that was
    // deleted under a running call re-created the project (and a pinned one with it). A missing
    // root is `NotFound` here, and the caller's recording is best-effort. `create_dir` is also
    // atomic against the delete, where an `is_dir` check before `create_dir_all` is not.
    // docs/issues/archive/2026-10-19-a-pinned-directory-deleted-during-a-call-is-recreated-by-the-write-or-the-usage-recorder.md
    if let Some(parent) = path.parent() {
        match std::fs::create_dir(parent) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && parent.is_dir() => {}
            Err(e) => return Err(e.into()),
        }
    }
    let conn = Connection::open(&path)?;
    conn.busy_timeout(wait)?;
    crate::sqlite_wal::switch_to_wal(&conn, wait)?;
    // Three tables are created here, and the analyze-usage skill's clear step is
    // pinned to that set (`analyze_usage_clear_step_names_exactly_the_tables_open_db_creates`).
    // `call_edges` is deliberately not one of them: a `usage.db` created by an earlier
    // version keeps its empty `call_edges`; nothing reads it.
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS tool_calls (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            tool_name  TEXT NOT NULL,
            called_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%f','now')),
            latency_ms INTEGER NOT NULL,
            outcome    TEXT NOT NULL,
            overflowed INTEGER NOT NULL DEFAULT 0,
            error_msg  TEXT
        );

        CREATE TABLE IF NOT EXISTS lsp_events (
            id                INTEGER PRIMARY KEY AUTOINCREMENT,
            language          TEXT NOT NULL,
            started_at        TEXT NOT NULL DEFAULT (datetime('now')),
            reason            TEXT NOT NULL,
            handshake_ms      INTEGER NOT NULL,
            first_response_ms INTEGER
        );

        CREATE TABLE IF NOT EXISTS concept_searches (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            called_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%f','now')),
            tool_call_id INTEGER NOT NULL, source TEXT NOT NULL, detector_version INTEGER NOT NULL,
            pattern TEXT NOT NULL, query TEXT, scope TEXT NOT NULL,
            score REAL NOT NULL, fired INTEGER NOT NULL, signals_json TEXT NOT NULL, reason TEXT NOT NULL,
            grep_hit_lines INTEGER, grep_hit_files INTEGER, grep_files_json TEXT,
            outcome TEXT NOT NULL, error TEXT, hits_json TEXT,
            attached_bytes INTEGER NOT NULL DEFAULT 0, search_ms INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_concept_searches_called_at ON concept_searches(called_at);
        CREATE INDEX IF NOT EXISTS idx_concept_searches_tool_call_id ON concept_searches(tool_call_id);",
    )?;

    // Migration: add traceability columns (v0.9)
    let has_session_id: bool = conn
        .prepare("SELECT session_id FROM tool_calls LIMIT 0")
        .is_ok();
    if !has_session_id {
        conn.execute_batch(
            "ALTER TABLE tool_calls ADD COLUMN codescout_sha TEXT;
             ALTER TABLE tool_calls ADD COLUMN project_sha TEXT;
             ALTER TABLE tool_calls ADD COLUMN session_id TEXT;
             ALTER TABLE tool_calls ADD COLUMN input_json TEXT;
             ALTER TABLE tool_calls ADD COLUMN output_json TEXT;",
        )?;
    }

    // Migration: add CC session link (v0.10)
    let has_cc_session_id: bool = conn
        .prepare("SELECT cc_session_id FROM tool_calls LIMIT 0")
        .is_ok();
    if !has_cc_session_id {
        conn.execute_batch("ALTER TABLE tool_calls ADD COLUMN cc_session_id TEXT;")?;
    }

    // Migration: record failed LSP starts, not just completed handshakes.
    // Without this, a server that dies during `initialize` (e.g. an expired LSP
    // build) leaves zero lsp_events rows — a chronically-failing LSP is invisible
    // to usage analytics. `outcome` defaults to 'success' so the unchanged
    // `write_lsp_event` INSERT and every pre-existing row stay correct.
    let has_lsp_outcome: bool = conn
        .prepare("SELECT outcome FROM lsp_events LIMIT 0")
        .is_ok();
    if !has_lsp_outcome {
        conn.execute_batch(
            "ALTER TABLE lsp_events ADD COLUMN outcome TEXT NOT NULL DEFAULT 'success';
             ALTER TABLE lsp_events ADD COLUMN error TEXT;",
        )?;
    }

    // Migration: legibility friction fields (v0.11). Additive + nullable so every
    // pre-existing row and the unchanged INSERTs stay correct.
    let has_friction_target: bool = conn
        .prepare("SELECT friction_target FROM tool_calls LIMIT 0")
        .is_ok();
    if !has_friction_target {
        conn.execute_batch(
            "ALTER TABLE tool_calls ADD COLUMN friction_target TEXT;
                 ALTER TABLE tool_calls ADD COLUMN overflow_tokens INTEGER;
                 ALTER TABLE tool_calls ADD COLUMN err_family TEXT;
                 ALTER TABLE tool_calls ADD COLUMN project_root TEXT;",
        )?;
    }

    // Migration: the build's dirty bit (BL-24). `codescout_sha` alone is not an
    // identity — a dirty build of commit X contains arbitrary uncommitted work while
    // claiming to be X, and that misread a live fix as absent during a real
    // acceptance measurement. `build.rs` already computed this flag and exported it;
    // it reached exactly one consumer (`codescout version`) and stopped one call short
    // of the table that needed it. Additive + nullable, so every pre-existing row and
    // the unchanged SELECTs stay correct; NULL reads as "recorded before the column
    // existed", which is honestly different from "recorded clean".
    let has_dirty: bool = conn
        .prepare("SELECT codescout_dirty FROM tool_calls LIMIT 0")
        .is_ok();
    if !has_dirty {
        conn.execute_batch("ALTER TABLE tool_calls ADD COLUMN codescout_dirty INTEGER;")?;
    }

    // Migration: the principal's second axis, and the call's START instant (v0.12).
    //
    // `agent_id` — the ADR `docs/adrs/2026-09-14-a-subagent-is-a-principal.md (deleted; git log --all -- docs/adrs/2026-09-14-a-subagent-is-a-principal.md finds it)` (now `docs/boxes/knowledge/adr/2026-11-23-a-subagent-is-a-principal-its-identity-is-the-session-id.md`) decides
    // that "a principal is `(session_id, agent_id)`", and this table recorded only the
    // first axis. NULL here is deliberately AMBIGUOUS between two real states and must
    // not be read as either alone: "recorded before this column existed", and "no agent
    // id was asserted" — which for a stamped client means the session's own parent, and
    // for an unstamped one means unknown. Disambiguate by `started_at`, not by the NULL:
    // this migration adds both columns together and `UsageRecorder` stamps `started_at`
    // on EVERY write, so `started_at IS NULL` is exactly "recorded before this
    // migration" and `agent_id IS NULL AND started_at IS NOT NULL` is exactly "post-
    // migration, no agent id asserted" (parent of a stamped client, or an unstamped one).
    // That cross-column dependency is deliberate (a sentinel was weighed and declined:
    // it would be wrong for unstamped clients, where the state is "unknown", not
    // "main") and is pinned by `agent_id_null_is_partitioned_by_started_at`; do NOT
    // backfill `started_at` for old rows without first giving `agent_id` its own era
    // marker. docs/issues/archive/2026-09-20-agent-id-null-conflates-pre-migration-with-main-session.md
    //
    // `started_at` — `called_at` is written at INSERT time, which is AFTER the tool
    // body returned, so it is a completion instant under a name that states the start.
    // It is NOT derivable as `called_at - latency_ms`: `latency_ms` times only
    // `f().await`, while the INSERT additionally follows `with_project_at`, a
    // `worktree_main_root` probe and a full `open_db` (two CREATE TABLEs, five
    // migration probes, `backfill_legacy_rows`, and a 5s `busy_timeout` on contention).
    // That overhead is unbounded and unmeasured, so the start is captured where it is
    // actually known — in `UsageRecorder::record_content`, beside `Instant::now()` —
    // and carried here. docs/issues/archive/2026-09-20-called-at-records-completion-at-second-resolution.md
    let has_agent_id: bool = conn
        .prepare("SELECT agent_id FROM tool_calls LIMIT 0")
        .is_ok();
    if !has_agent_id {
        conn.execute_batch(
            "ALTER TABLE tool_calls ADD COLUMN agent_id TEXT;
             ALTER TABLE tool_calls ADD COLUMN started_at TEXT;",
        )?;
    }

    // Migration: buffer-handle linkage, so "was an elided result retrieved?" is a join
    // rather than a guess about the immediately-following call. Additive + nullable, so
    // every pre-existing row and the unchanged SELECTs stay correct.
    //
    // NOTE the NULL ambiguity, stated rather than repeated silently: on `read_output_ids`
    // NULL means BOTH "recorded before this column existed" AND "this call named no
    // handle", and the two are separable only by whether the row predates the migration.
    // That is the same defect filed for `agent_id` in
    // docs/issues/archive/2026-09-20-agent-id-null-conflates-pre-migration-with-main-session.md;
    // it is accepted here rather than fixed, because a sentinel for "named none" would
    // write a row for ~92% of all calls to record an absence.
    let has_buffer_linkage: bool = conn
        .prepare("SELECT emitted_output_id FROM tool_calls LIMIT 0")
        .is_ok();
    if !has_buffer_linkage {
        conn.execute_batch(
            "ALTER TABLE tool_calls ADD COLUMN emitted_output_id TEXT;
             ALTER TABLE tool_calls ADD COLUMN read_output_ids TEXT;",
        )?;
    }

    // Migration: the effect a `run_command` caller DECLARED (#56) — `read` or `write`, the
    // latter when it said nothing. The only column that can tell `run_command "ls"` from
    // `run_command "git reset --hard"`; before it, both recorded identically. NULL for every
    // other tool (their effect is fixed by `is_write`, derivable from `tool_name` + `action`)
    // AND for every row older than this column — the same NULL ambiguity `read_output_ids`
    // states above, separable only by `called_at`. A DECLARATION, not an observation: it says
    // what the caller claimed, never what the command did.
    // docs/issues/archive/2026-09-20-run-command-never-overrides-is-write.md
    let has_effect_class: bool = conn
        .prepare("SELECT effect_class FROM tool_calls LIMIT 0")
        .is_ok();
    if !has_effect_class {
        conn.execute_batch("ALTER TABLE tool_calls ADD COLUMN effect_class TEXT;")?;
    }

    // Migration: the `claudecode/toolUseId` a client asserted on the request's
    // `_meta` (record-only join key — see `MeasurementLinkage`). Additive +
    // nullable, so every pre-existing row and the unchanged SELECTs stay correct.
    //
    // NOTE the NULL ambiguity, stated rather than repeated silently: NULL means
    // BOTH "the client sent none" AND "this row predates the column", separable
    // only by `called_at` — the same defect `read_output_ids` above states and
    // accepts for the same reason.
    let has_tool_use_id: bool = conn
        .prepare("SELECT tool_use_id FROM tool_calls LIMIT 0")
        .is_ok();
    if !has_tool_use_id {
        conn.execute_batch("ALTER TABLE tool_calls ADD COLUMN tool_use_id TEXT;")?;
    }
    // Unconditional, unlike the ALTER above: if a prior run added the column
    // but crashed before this line, a later `open_db` must still repair the
    // missing index rather than skip it forever because `has_tool_use_id` now
    // reads true. `IF NOT EXISTS` makes this safe to run on every open.
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_tool_calls_tool_use_id ON tool_calls(tool_use_id);",
    )?;

    // Migration: which post-phase engine attached what to each response, as a JSON
    // array (`crate::usage::deliveries`). Record-only; additive + nullable, so every
    // pre-existing row and the unchanged SELECTs stay correct.
    //
    // NOTE the NULL ambiguity, stated rather than repeated silently: NULL means BOTH
    // "the fan-out never ran for this call" (an `Err` before `run_post`, or a tool that
    // overrides `call_content` without it) AND "this row predates the column",
    // separable only by `called_at`. It never means "delivered nothing": that is `[]`,
    // written explicitly, and it is the distinction this column exists to draw.
    let has_deliveries_json: bool = conn
        .prepare("SELECT deliveries_json FROM tool_calls LIMIT 0")
        .is_ok();
    if !has_deliveries_json {
        conn.execute_batch("ALTER TABLE tool_calls ADD COLUMN deliveries_json TEXT;")?;
    }

    // Migration: the OBSERVED half of a `run_command` call's effect, next to the DECLARED
    // `effect_class` above — `1` when a before/after snapshot of the repository (where HEAD
    // points, plus every path `git status` lists with its size and mtime) DIFFERED, `0` when
    // it did not, NULL when nothing was observed. It exists so a wrong `read` declaration
    // can be detected after the fact: only a call that declared `read` is ever observed.
    //
    // WHAT A VALUE MEANS, and does not — read this before querying it:
    //   * `1` is "HEAD moved or a listed path changed during the call", NOT "this command
    //     wrote". On a checkout shared with other sessions (CLAUDE.md puts ~6 on this one)
    //     a peer's edit or commit that lands during the call is indistinguishable from the
    //     command's own. Rank it as a falsifier of "this was quiet", never as attribution.
    //   * `0` is "the snapshot saw no difference", NOT "the command changed nothing", and a
    //     wrong `read` declaration CAN read `0`. The snapshot is blind to gitignored paths
    //     (`target/`, `.codescout/`), to anything outside the repository (a write to $HOME
    //     or /tmp), to a change undone before the second snapshot or reverted by a peer, to a
    //     branch switch onto the same commit, and to a rewrite that leaves an already-dirty
    //     file's size and mtime alone. Trust `1` as evidence; never trust `0` as clearance.
    //   * NULL is "nothing observed" and covers: every other tool; any call that declared
    //     `write` (or nothing, which means write); a `run_in_background` call (it returns
    //     before the command finishes, so `0` would be a false reassurance); a command that
    //     named a buffer handle; an `Err` outcome; a command HELD for acknowledgement
    //     (`pending_ack` — it ran nothing); a repository with no commit, a project that is
    //     not a git checkout, or a `git` that failed or exceeded its 2 s budget; AND every
    //     row older than this column — the NULL ambiguity `read_output_ids` states,
    //     separable only by `called_at`. It never means "no change": that is `0`.
    //   * An `@ack_*` replay is observed under the REPLAY's own declared effect (the held
    //     command's original declaration is not stored), so the row that held a dangerous
    //     command reads NULL and the replay row carries the observation, or NULL if the
    //     replay declared `write` or the held command was a background job.
    // Mechanism and costs: `src/tools/run_command/observe.rs`.
    let has_observed_changed: bool = conn
        .prepare("SELECT observed_changed FROM tool_calls LIMIT 0")
        .is_ok();
    if !has_observed_changed {
        conn.execute_batch("ALTER TABLE tool_calls ADD COLUMN observed_changed INTEGER;")?;
    }

    // `attribution_outcome` / `attribution_ms` — what the red-attribution engine did on a
    // `run_command` call, and how long it took. Record-only. A timeout is silent in the response
    // on purpose (a missing hint must never read as "nobody wrote it"), so these columns are the
    // only place a reader can tell a scan that ran out of time from a red that named no dirty file.
    //
    // - NULL in both — the engine did not start: exit 0 with nothing failure-shaped in the
    //   output, or the opt-out. Any NON-ZERO exit starts the engine whatever the text says. Also
    //   every row written before this migration.
    // - `attribution_outcome` is one of `hinted` (the engine printed a hint: any text other than
    //   its own failure notice), `silent` (it finished and printed nothing: a clean tree, a red
    //   that names no path, a red whose named paths are not dirty, or a full scan with no output;
    //   a failed `ls` or a `grep` with no match lands here), `timed_out` (the ceiling passed
    //   first), `tooling_failure` (it exited non-zero, the wait on it failed, or it exited 0 with
    //   its own "red attribution is unavailable" notice) or `spawn_failed` (it could not be
    //   extracted or spawned).
    // - `attribution_ms` is the wall time from the first engine step to the end of the wait,
    //   which includes writing the red text to the engine's stdin. It is what separates a 0.1 s
    //   `silent` from a 14 s one, and it shows the margin to the ceiling.
    //
    // A value says what the ENGINE did. It never says who wrote a file.
    // Mechanism: `src/usage/attribution_outcome.rs`.
    let has_attribution_outcome: bool = conn
        .prepare("SELECT attribution_outcome FROM tool_calls LIMIT 0")
        .is_ok();
    if !has_attribution_outcome {
        conn.execute_batch("ALTER TABLE tool_calls ADD COLUMN attribution_outcome TEXT;")?;
    }
    let has_attribution_ms: bool = conn
        .prepare("SELECT attribution_ms FROM tool_calls LIMIT 0")
        .is_ok();
    if !has_attribution_ms {
        conn.execute_batch("ALTER TABLE tool_calls ADD COLUMN attribution_ms INTEGER;")?;
    }

    // `output_bytes`, `command_exit`, `command_timed_out` — facts about the RESULT a call
    // delivered, recorded on every row with or without `--debug` (unlike `output_json`, the
    // large half, which stays debug-only). `outcome` says the tool answered, never that a
    // command passed, so a failed build, a failed test and a timeout all read `success`
    // (docs/trackers/frictions/run-command-timeouts-and-nonzero-exits-are-recorded-as-success.md).
    // Record-only: nothing reads them back into behaviour.
    // - `output_bytes` is the size of the text the caller received: the sum of the text blocks
    //   of an answer, or the length of the error text. NULL only on a row written before this
    //   migration or by an older build.
    // - `command_exit` is the `exit_code` of a `run_command` result. A door RUN (`call:box`,
    //   `call:py`) stores its process exit instead: 0 for a success and the run's own number for an
    //   error (a `codescout py` run killed by a signal stores 128+N, where a `run_command` killed by
    //   a signal stores NULL). One exception is stored as 0: `codescout box <key> check` exits 1
    //   when it finds something, and its row is a `success` with exit 0 (the check ran). A
    //   `codescout call` row (`call:doc`) stores NULL for a success and an error alike: it ends with
    //   exit 1 on an error, but the recorder does not know it, so a failed / recorded rate over
    //   `call:doc` is not defined.
    //   NULL for every other tool,
    //   for a `run_command` answer that carries none (a refusal) and for a
    //   command killed by a signal, whose result says `exit_code: null`. A background start
    //   carries none either, but its row gets the JOB's exit later (`usage::job_ends`), when the
    //   job ends while the server still runs; a job that ends after that stays NULL.
    // - `command_timed_out` is the `timed_out` of a `run_command` result: 1 or 0 when the result
    //   has the key, NULL when it has none.
    // - `command_held` is 1 on a `run_command` row whose answer was a `pending_ack`: the
    //   dangerous-command gate held the command for acknowledgement and RAN NOTHING, yet the row
    //   reads `success`. NULL otherwise, never 0: it marks the one case a reader cannot tell from
    //   a background start, which also has no exit.
    // - `client_name` is the `clientInfo.name` of the MCP client that made the call (for example
    //   `claude-code` or `codex`), from the `initialize` handshake. It names the HARNESS, which no
    //   other column does: a row cannot otherwise be split by client, and whether a server ran
    //   with `--debug` depends on how its client launched it. A door row (`call:<tool>`) stores
    //   its resolved door client (`--client` or `CODESCOUT_CLIENT`, else `door:<caller>` or
    //   `door:<harness>`, else `door`): it is not an MCP call, and no handshake names a client for it. NULL on a row written before this
    //   migration, by an older build, or by an exit that never reached the recorder (a refused
    //   `workspace=` pin).
    // - `completeness_cause` is the cause a tool gave for the `completeness_warning` on its answer,
    //   one of `no_server`, `server_failed`, `walk_incomplete`, `search_cut`, `index_cold`,
    //   `lsp_sparse`, `scan_incomplete`, `call_sites_exceed_refs`, `hops_unanalyzed`,
    //   `glob_starved`, `binary_only`, `hidden_skipped`, `gitignored`, `rename_declaration_only`,
    //   `removed_still_named`
    //   (`usage::completeness_cause::Cause::as_column`). Such a row reads `success`, and the
    //   warning sits in text that `result_facts` cannot parse, so this column is the only place
    //   that splits warned answers by cause. NULL is "no cause recorded": the answer carried no
    //   warning, the tool does not name a cause yet, or the row predates this column. It is never
    //   a claim that the answer was right.
    // A command failed when `command_exit` is non-zero or `command_timed_out` is 1. NULL is
    // "not recorded", never "passed".
    for (column, kind) in [
        ("output_bytes", "INTEGER"),
        ("command_exit", "INTEGER"),
        ("command_timed_out", "INTEGER"),
        ("command_held", "INTEGER"),
        ("client_name", "TEXT"),
        ("completeness_cause", "TEXT"),
    ] {
        let present = conn
            .prepare(&format!("SELECT {column} FROM tool_calls LIMIT 0"))
            .is_ok();
        if !present {
            conn.execute_batch(&format!(
                "ALTER TABLE tool_calls ADD COLUMN {column} {kind};"
            ))?;
        }
    }

    // The two statements of `backfill_legacy_rows` look for work that is normally absent: rows
    // with no `project_root`, and error rows with no family. Builds with different taxonomy
    // fingerprints share one file and each re-runs the backfill when it finds another build's
    // stamp, so every flip pays both statements. Without an index each is a full table scan:
    // about 2.6 s cold on a 295 MB file, and the `UPDATE` holds the write lock for all of it.
    // A partial index holds only the rows still waiting, so it is empty once the backfill has
    // run, and new rows (which carry a root) never enter it. Unconditional and `IF NOT EXISTS`
    // like the index above: a file created by a build without them gets them on the next open,
    // at the price of one scan to build the first.
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_tool_calls_unrooted ON tool_calls(id) \
             WHERE project_root IS NULL;
         CREATE INDEX IF NOT EXISTS idx_tool_calls_unclassified ON tool_calls(id) \
             WHERE err_family IS NULL AND error_msg IS NOT NULL;",
    )?;

    // `write_record` runs the retention sweep after every insert, and the sweep looks for work
    // that is normally absent: a row older than 30 days. Without an index on `called_at` it is a
    // full table scan inside a write transaction, on every call, from every server process that
    // shares the file. Measured in `usage-lock-holds.log`: 879 sweeps of 250 ms or more in 26
    // hours (p50 2.7 s, max 20 s), nearly all with `deleted=0`, and none of it appears in
    // `latency_ms`. With the index a sweep that finds nothing is one seek to the oldest row.
    // Unconditional and `IF NOT EXISTS` like the indexes above: a file created by a build
    // without it gets it on the next open, at the price of one scan to build it.
    // docs/boxes/quality/bugs/2026-11-22-concurrent-calls-that-carry-a-workspace-pin-leave-no-usage.md
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_tool_calls_called_at ON tool_calls(called_at);",
    )?;

    backfill_legacy_rows(&conn, &project_root.to_string_lossy())?;

    Ok(conn)
}

/// The build's identity: which commit, and whether the tree was clean.
///
/// A sha on its own is **not** an identity. A dirty build of commit X contains
/// arbitrary uncommitted work while claiming to be X, and `codescout_sha` is the column
/// an acceptance measurement is supposed to rank on — so the missing flag turned a
/// live fix into "the fix is not in this build" and cost a behavioural re-check to
/// disprove. BL-24.
///
/// The two travel as one value so a caller cannot record the sha and drop the flag,
/// which is exactly what happened: `build.rs` computed all three values, and
/// `CODESCOUT_GIT_DIRTY` reached one consumer (`codescout version`) while the recorder
/// passed only `env!("CODESCOUT_GIT_SHA")`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildProvenance<'a> {
    pub sha: &'a str,
    pub dirty: bool,
}

impl BuildProvenance<'static> {
    /// This binary's own provenance, baked by `build.rs`.
    ///
    /// Note what this does **not** promise: `build.rs` declares `rerun-if-changed` on
    /// `.git/HEAD`, `.git/index` and `.git/refs/heads/` only, so editing a source file
    /// without staging it and rebuilding recompiles the crate *without* re-running
    /// `build.rs` — both values keep their previous contents. That narrowing is a
    /// deliberate trade (three `git` invocations per build otherwise); the honest label
    /// is the cheaper cure, and `dirty` is what makes the staleness visible.
    pub fn current() -> Self {
        Self {
            sha: env!("CODESCOUT_GIT_SHA"),
            dirty: env!("CODESCOUT_GIT_DIRTY") == "1",
        }
    }
}

impl<'a> From<&'a str> for BuildProvenance<'a> {
    /// Fixture convenience: a bare sha, assumed clean.
    ///
    /// Deliberately **not** how production records. `UsageRecorder` passes
    /// [`BuildProvenance::current`], and `the_recorder_never_assumes_a_clean_build` pins
    /// that — because this impl re-opens, for fixtures, the exact affordance that caused
    /// BL-24: a sha travelling without a measured flag.
    fn from(sha: &'a str) -> Self {
        Self { sha, dirty: false }
    }
}

/// The buffer handles a call emitted and referenced, travelling as one value.
///
/// A `@ref` handle is how a buffered (overflowed) result is retrieved later. Linking the
/// call that HANDED OUT a handle to the calls that later NAMED it is what turns "was an
/// elided result retrieved?" into a join. Before these columns the only available answer
/// was a heuristic over the immediately-following call, which both missed retrieval at a
/// distance and counted reads of unrelated buffers —
/// `docs/issues/2026-09-20-predicate-probe-overstates-retrieval-and-redundancy.md`.
///
/// Bundled for the same reason as [`BuildProvenance`] above: `write_record` already takes
/// eighteen positional parameters, ten of them `Option<&str>`. Two more adjacent optional
/// strings would be silently transposable across twenty-five call sites, and a
/// transposition type-checks. Named fields make that unrepresentable rather than unlikely.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BufferLinkage<'a> {
    /// The handle this call handed out, read from its own overflow envelope.
    pub emitted: Option<&'a str>,
    /// JSON array of the handles this call named in its arguments, normalized and
    /// deduplicated. See `usage::extract_read_output_ids` for the gap between *named*
    /// and *resolved* — it is load-bearing and this field does not close it.
    pub reads: Option<&'a str>,
}

/// The measurement-linkage fields recorded per call, travelling as one value for the
/// reason [`BufferLinkage`]'s doc gives: `write_record` already takes many positional
/// parameters, several of them adjacent `Option<&str>`, and a named struct makes a
/// silent transposition unrepresentable rather than merely unlikely. Keep it a named
/// struct rather than collapsing its fields back into bare `Option<&str>` parameters.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MeasurementLinkage<'a> {
    /// The `claudecode/toolUseId` a client asserted on this request's `_meta`, if any.
    /// Record-only: nothing reads this back into behavior today. See
    /// `crate::session_key::tool_use_id_from_meta`.
    pub tool_use_id: Option<&'a str>,
    /// JSON array of which post-phase engine attached what to this response, from
    /// `crate::usage::deliveries::to_column`. Record-only. `None` (NULL) means the
    /// fan-out never ran; `Some("[]")` means it ran and delivered nothing.
    pub deliveries_json: Option<&'a str>,
    /// Whether the git-visible tree changed during a `run_command` call that declared
    /// `read` (`true` = changed, `false` = observed no change, `None` = not observed).
    /// Record-only. See the `observed_changed` migration in `open_db` for what each state
    /// does and does not mean on a shared checkout — it is NOT "this command wrote".
    pub observed_changed: Option<bool>,
    /// What the red-attribution engine did on a `run_command` call: one of the five values
    /// of `attribution_outcome::Outcome::as_column`, or `None` when the engine did not start.
    /// Record-only. See the `attribution_outcome` migration in `open_db`: it says what the
    /// engine did, never who wrote a file.
    pub attribution_outcome: Option<&'a str>,
    /// Wall time of that engine run in milliseconds. `Some` exactly when `attribution_outcome`
    /// is.
    pub attribution_ms: Option<i64>,
    /// Bytes of text the caller received: the sum of the answer's text blocks, or the length
    /// of the error text. Recorded with or without `--debug`. See the `output_bytes`
    /// migration in `open_db`.
    pub output_bytes: Option<i64>,
    /// The `exit_code` of a `run_command` result, or the process exit of a door run
    /// (`usage::door::record_call`); `None` for every other tool and for a result that
    /// carries none. `None` is "not recorded", never "passed".
    pub command_exit: Option<i64>,
    /// The `timed_out` of a `run_command` result; `None` when the result has no such key.
    pub command_timed_out: Option<bool>,
    /// `Some(true)` when a `run_command` answer was a `pending_ack` (held, nothing ran); `None`
    /// otherwise. See the `command_held` note in `open_db`.
    pub command_held: Option<bool>,
    /// The cause a tool attached to its `completeness_warning`, from
    /// `usage::completeness_cause::Cause::as_column`; `None` when none was recorded. See the
    /// `completeness_cause` note in `open_db`.
    pub completeness_cause: Option<&'a str>,
    /// The `clientInfo.name` of the MCP client that made the call, or `door` for a door row;
    /// `None` when the call did
    /// not reach the recorder with a handshake. See the `client_name` note in `open_db`.
    pub client_name: Option<&'a str>,
}

/// The current UTC instant in the exact textual shape `write_record`'s
/// `strftime('%Y-%m-%d %H:%M:%f','now')` produces.
///
/// The two must agree byte-for-byte: `started_at` and `called_at` land in the same
/// row and are compared against each other and against `datetime()`-shaped window
/// literals. `%.3f` is chrono's dotted three-digit fraction, which is what SQLite's
/// `%f` emits — not `%3f`, which omits the dot, and not `%.f`, which would vary in
/// width and break the fixed-prefix lexicographic ordering every predicate here
/// relies on.
pub fn now_timestamp() -> String {
    chrono::Utc::now()
        .format("%Y-%m-%d %H:%M:%S%.3f")
        .to_string()
}

/// A write statement that held the database for at least this long is logged by
/// [`note_lock_hold`]. Short holds are the normal case and say nothing about a waiter that
/// timed out after the 5 s `busy_timeout`; the logged ones are the candidates for the holder.
const LOCK_HOLD_LOG_MS: u128 = 250;

#[cfg(test)]
thread_local! {
    /// Lets a test lower the threshold to 0 without a slow database. Thread-local because
    /// every `rusqlite` call in these tests runs on the test's own thread.
    static LOCK_HOLD_LOG_THRESHOLD_MS: std::cell::Cell<u128> =
        const { std::cell::Cell::new(LOCK_HOLD_LOG_MS) };
}

fn lock_hold_log_threshold_ms() -> u128 {
    #[cfg(test)]
    {
        LOCK_HOLD_LOG_THRESHOLD_MS.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        LOCK_HOLD_LOG_MS
    }
}

/// Log a slow database write. The elapsed time includes both lock wait and statement work.
/// Logging is best-effort.
///
/// The line is UTC start time, pid, build, kind (`backfill`, `insert`, `retention_sweep` or
/// `concept_retention_sweep`),
/// elapsed milliseconds, then detail. Compare that interval with the database attempt time
/// in the dropped-row error chain to find overlapping writes.
/// The log lives beside the database identified by `conn.path()`.
/// docs/boxes/quality/bugs/2026-11-22-concurrent-calls-that-carry-a-workspace-pin-leave-no-usage.md
fn note_lock_hold(conn: &Connection, kind: &str, started_at: &str, ms: u128, detail: &str) {
    use std::io::Write;
    if ms < lock_hold_log_threshold_ms() {
        return;
    }
    let Some(dir) = conn.path().and_then(|p| Path::new(p).parent()) else {
        return;
    };
    let build = BuildProvenance::current();
    let line = format!(
        "{started_at}\t{}\t{}{}\t{kind}\t{ms}\t{}\n",
        std::process::id(),
        build.sha,
        if build.dirty { "+dirty" } else { "" },
        detail.replace(['\n', '\r', '\t'], " "),
    );
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("usage-lock-holds.log"))
    {
        let _ = file.write_all(line.as_bytes());
    }
}

/// Insert one `tool_calls` row and nothing else: no retention sweep, no probe. It is the one
/// INSERT statement of the crate: [`write_record`] (the server's recorder) and the door
/// (`usage::door::record_call`, on a connection from [`open_db_door`]) both write through it.
/// The statement names every column of the current schema, so it fails on a database whose
/// schema is older than this build.
#[allow(clippy::too_many_arguments)]
pub fn insert_record<'a, B: Into<BuildProvenance<'a>>>(
    conn: &Connection,
    tool_name: &str,
    latency_ms: i64,
    outcome: &str,
    overflowed: bool,
    error_msg: Option<&str>,
    build: B,
    project_sha: Option<&str>,
    session_id: &str,
    input_json: Option<&str>,
    output_json: Option<&str>,
    cc_session_id: Option<&str>,
    friction_target: Option<&str>,
    overflow_tokens: Option<i64>,
    err_family: Option<&str>,
    project_root: Option<&str>,
    started_at: Option<&str>,
    agent_id: Option<&str>,
    linkage: BufferLinkage<'_>,
    effect_class: Option<&str>,
    measurement: MeasurementLinkage<'_>,
) -> Result<()> {
    // Taken by value so the sha and its dirty bit cannot be separated at the call site.
    // They were separable before BL-24, and the flag was the half that got dropped.
    let build = build.into();
    let insert_started_at = now_timestamp();
    let insert_timer = std::time::Instant::now();
    conn.execute(
        // `called_at` is `strftime(…%f…)`, not `datetime()`: the latter is SECOND
        // granular against a measured p50 latency of 20 ms, so a burst of calls
        // collapsed to one timestamp with no intra-second discriminator and `rowid`
        // could not break the tie correctly either (it is completion-ordered too).
        // Mixed formats coexist safely in this column — every predicate over it is a
        // lexicographic compare against a `datetime()`-shaped literal, and the shared
        // prefix is fixed-width, so a `.SSS` suffix always sorts after the same second
        // and before the next one.
        "INSERT INTO tool_calls (tool_name, called_at, latency_ms, outcome, overflowed, error_msg, codescout_sha, codescout_dirty, project_sha, session_id, input_json, output_json, cc_session_id, friction_target, overflow_tokens, err_family, project_root, started_at, agent_id, emitted_output_id, read_output_ids, effect_class, tool_use_id, deliveries_json, observed_changed, attribution_outcome, attribution_ms, output_bytes, command_exit, command_timed_out, command_held, client_name, completeness_cause)
                 VALUES (?1, strftime('%Y-%m-%d %H:%M:%f','now'), ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32)",
        params![
            tool_name,
            latency_ms,
            outcome,
            overflowed as i64,
            error_msg,
            build.sha,
            build.dirty as i64,
            project_sha,
            session_id,
            input_json,
            output_json,
            cc_session_id,
            friction_target,
            overflow_tokens,
            err_family,
            project_root,
            started_at,
            agent_id,
            linkage.emitted,
            linkage.reads,
            effect_class,
            measurement.tool_use_id,
            measurement.deliveries_json,
            measurement.observed_changed.map(i64::from),
            measurement.attribution_outcome,
            measurement.attribution_ms,
            measurement.output_bytes,
            measurement.command_exit,
            measurement.command_timed_out.map(i64::from),
            measurement.command_held.map(i64::from),
            measurement.client_name,
            measurement.completeness_cause,
            ],
    )?;
    note_lock_hold(
        conn,
        "insert",
        &insert_started_at,
        insert_timer.elapsed().as_millis(),
        tool_name,
    );
    Ok(())
}

/// The server's write: [`insert_record`], then the retention sweep. The door does not call this
/// (see [`open_db_door`]).
#[allow(clippy::too_many_arguments)]
pub fn write_record<'a, B: Into<BuildProvenance<'a>>>(
    conn: &Connection,
    tool_name: &str,
    latency_ms: i64,
    outcome: &str,
    overflowed: bool,
    error_msg: Option<&str>,
    build: B,
    project_sha: Option<&str>,
    session_id: &str,
    input_json: Option<&str>,
    output_json: Option<&str>,
    cc_session_id: Option<&str>,
    friction_target: Option<&str>,
    overflow_tokens: Option<i64>,
    err_family: Option<&str>,
    project_root: Option<&str>,
    started_at: Option<&str>,
    agent_id: Option<&str>,
    linkage: BufferLinkage<'_>,
    effect_class: Option<&str>,
    measurement: MeasurementLinkage<'_>,
) -> Result<()> {
    insert_record(
        conn,
        tool_name,
        latency_ms,
        outcome,
        overflowed,
        error_msg,
        build,
        project_sha,
        session_id,
        input_json,
        output_json,
        cc_session_id,
        friction_target,
        overflow_tokens,
        err_family,
        project_root,
        started_at,
        agent_id,
        linkage,
        effect_class,
        measurement,
    )?;
    // `pika_observations` is not codescout's table (a buddy-plugin skill creates it,
    // zero references in this crate), but usage.db is opened without
    // `PRAGMA foreign_keys`, so its `ON DELETE CASCADE` never fires and a pruned
    // parent leaves an orphaned observation behind instead. Exempt a referenced row
    // from the sweep when the table exists; skip the exemption entirely on a
    // project that has never seen the plugin run, rather than reference a table
    // that isn't there.
    // docs/issues/archive/2026-08-20-pika-observations-orphaned-by-the-retention-sweep.md
    let has_pika_observations = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='pika_observations'",
            [],
            |_| Ok(true),
        )
        .unwrap_or(false);
    let sweep_started_at = now_timestamp();
    let sweep_timer = std::time::Instant::now();
    let sweep = if has_pika_observations {
        conn.execute(RETENTION_SWEEP_SPARING_PIKA_SQL, [])
    } else {
        conn.execute(RETENTION_SWEEP_SQL, [])
    };
    match sweep {
        Ok(deleted) => {
            note_lock_hold(
                conn,
                "retention_sweep",
                &sweep_started_at,
                sweep_timer.elapsed().as_millis(),
                &format!("deleted={deleted}"),
            );
            // The two tables age together, so the concept sweep runs only when this one
            // deleted: a DELETE that matches nothing still takes the write lock, and an
            // extra write transaction on every call is what the lock-hold bug names.
            if deleted > 0 {
                let started_at = now_timestamp();
                let timer = std::time::Instant::now();
                match conn.execute(CONCEPT_RETENTION_SWEEP_SQL, []) {
                    Ok(n) => note_lock_hold(
                        conn,
                        "concept_retention_sweep",
                        &started_at,
                        timer.elapsed().as_millis(),
                        &format!("deleted={n}"),
                    ),
                    Err(error) => {
                        tracing::warn!(%error, "concept_searches retention sweep failed")
                    }
                }
            }
        }
        // The INSERT above was committed. Returning this error would turn a saved
        // row into a reported drop and make a retry write the same row twice.
        Err(error) => tracing::warn!(%error, "usage retention sweep failed"),
    }
    Ok(())
}

/// Whether `error` is SQLite saying that [`insert_record`]'s statement names a column the table
/// does not have: the file was last opened by a server of an older build. It is the one failure
/// of the door that opening the file with [`open_db`] cures; a lock, a full disk or a missing
/// table are not.
pub(crate) fn is_old_schema_error(error: &anyhow::Error) -> bool {
    format!("{error:#}").contains(" has no column named ")
}

/// A lean connection for the door (`usage::door::record_call`): the database the server already
/// created, opened to write one row. It runs no schema work: no directory, no `CREATE`, no
/// column probe, no `ALTER`, no index, no backfill, no `journal_mode`, because the server's
/// [`open_db`] owns the schema. The door migrates in one case only: its INSERT fails with
/// [`is_old_schema_error`], and `usage::door` then opens the file with [`open_db_waiting`] once and
/// retries. It never creates the file: the
/// open fails when `<root>/.codescout/usage.db` is missing.
///
/// Four settings, and nothing else:
/// - `busy_timeout` 250 ms;
/// - `synchronous`, chosen from the state of the log when the connection opens: `NORMAL` when
///   `usage.db-wal` (beside the database file, found through the connection's own database path, so
///   a symbolic link to the database is followed) exists and is larger than 0 bytes, `OFF`
///   otherwise. In WAL mode `NORMAL` does not sync a commit; it syncs a restarted log header and a
///   checkpoint. A log that holds frames already copied into the database but is not truncated gets
///   restarted by the next writer from offset 0 with new salts, and a restarted header that was not
///   synced can survive an operating-system crash beside old frames that are partly overwritten, so
///   recovery would replay an old prefix over newer pages. A new or empty log has no old frames to
///   bring back, so the door writes into it without sync: a commit costs no fsync;
/// - no checkpoint when the connection closes (`SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE`): a close
///   costs no WAL or database fsync when the door is the last connection;
/// - `wal_autocheckpoint = 0`: the door never auto-checkpoints, neither at close nor when the log
///   grows. Such a checkpoint would run under the connection's `synchronous` setting, which is
///   `OFF` for a new log. The server's own synced checkpoint does that work, and so does the door's
///   single synced, truncating, never-waiting checkpoint after its INSERT when the log passes
///   [`DOOR_WAL_CHECKPOINT_BYTES`] ([`door_checkpoint_if_wal_large`]), which keeps the log bounded
///   when only doors run.
///
/// These settings describe a database in WAL mode, which every server open of [`open_db`] sets. In
/// rollback-journal mode (an old file no server has opened since) they do not apply as described.
///
/// Costs of that, accepted:
/// - after an operating-system crash or power loss the door rows written after the server's last
///   synced commit may be lost (a killed process loses nothing);
/// - `usage.db-wal` and `usage.db-shm` stay on disk after a door call, and the next opener
///   replays the log; a tool that copies only `usage.db` misses the newest rows;
/// - in a workload with no server the log is bounded by the door's checkpoint past 4 MiB, not
///   emptied: the rest waits for a server's checkpoint;
/// - a door call that finds the write lock held for more than 250 ms gives up and drops its row;
/// - the sync mode is chosen when the connection opens, from the state of the log at that moment.
///   When the log is empty or missing then, the door writes without sync (`OFF`). A writer that
///   writes 1000 pages or more while the door waits for the lock can trigger a passive
///   checkpoint of the whole log, after which the door's INSERT restarts the log with a header
///   that is not synced, over old frames. Only an operating-system crash on top of that makes it
///   matter, and `PRAGMA synchronous` cannot change inside a transaction, so the door does not
///   re-check after the wait: this residual risk is accepted;
/// - a database whose schema is older than [`insert_record`]'s statement (never opened by a
///   current server) fails the first INSERT with [`is_old_schema_error`]; the door repairs the
///   file once and retries (see above), so the row is written unless a lock outlasts the repair.
pub fn open_db_door(project_root: &Path) -> Result<Connection> {
    use rusqlite::OpenFlags;
    let path = project_root.join(".codescout").join("usage.db");
    // The default flags without `SQLITE_OPEN_CREATE`.
    let conn = Connection::open_with_flags(
        &path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(std::time::Duration::from_millis(250))?;
    let live_log = match door_wal_path(&conn) {
        Some(wal) => std::fs::metadata(wal).is_ok_and(|meta| meta.len() > 0),
        // No path to look at: sync, the safe side.
        None => true,
    };
    conn.pragma_update(None, "synchronous", if live_log { "NORMAL" } else { "OFF" })?;
    conn.pragma_update(None, "wal_autocheckpoint", 0)?;
    conn.set_db_config(
        rusqlite::config::DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE,
        true,
    )?;
    Ok(conn)
}

/// The log file of the database `conn` has open: `<database file>-wal`, built from the path SQLite
/// reports for the connection (the resolved file, so a symbolic link to the database gives the
/// target's log, which is the file SQLite really uses). `None` for a connection with no file.
pub(crate) fn door_wal_path(conn: &Connection) -> Option<PathBuf> {
    let db_file = conn.path().filter(|p| !p.is_empty())?;
    Some(PathBuf::from(format!("{db_file}-wal")))
}

/// The door runs one checkpoint when its log (`usage.db-wal`) is larger than this: about 230 door
/// rows at the measured 18 KB of log per row.
pub const DOOR_WAL_CHECKPOINT_BYTES: u64 = 4 * 1024 * 1024;

/// After the door's INSERT: when the log at `wal_path` is larger than `limit_bytes`, run a synced,
/// truncating checkpoint on the door's connection. Returns `true` when the checkpoint finished
/// the whole log and truncated it; `false` for a log at or under the limit, a missing log, a
/// database that is not in WAL mode, a checkpoint that could not finish, or an SQLite error.
///
/// The door never auto-checkpoints ([`open_db_door`]), so with only doors running and no server
/// the log would grow with every call and every open would replay more of it. This one checkpoint
/// keeps it bounded. The row is already written, so every failure here is swallowed and returns
/// `false`: it never fails the call.
///
/// The checkpoint never waits. It sets the connection's busy timeout to zero first, so a reader
/// whose snapshot blocks the backfill, or a writer that holds the lock, makes it give up at once
/// instead of waiting the connection's 250 ms while it holds the write lock against every other
/// writer. A log that stays over the limit is tried again by the next door call. A retry costs
/// little only when no frame can be copied (a long-lived reader holds the oldest snapshot): when
/// frames can be copied, each retry runs the backfill under `FULL`, which syncs the log and the
/// database (two fsyncs and the page copies) on every door call while short readers keep the
/// truncation from finishing. The connection keeps the zero timeout afterwards, so the caller
/// drops it after this call.
pub(crate) fn door_checkpoint_if_wal_large(
    conn: &Connection,
    wal_path: &Path,
    limit_bytes: u64,
) -> bool {
    let Ok(meta) = std::fs::metadata(wal_path) else {
        return false;
    };
    if meta.len() <= limit_bytes {
        return false;
    }
    let run = || -> rusqlite::Result<bool> {
        // No busy handler: the checkpoint takes the write lock first and, with a handler, would
        // wait for every reader that blocks the backfill or the restart while holding it.
        conn.busy_timeout(std::time::Duration::ZERO)?;
        // `OFF` (the door's setting for a new log) would sync neither the log nor the database here.
        conn.pragma_update(None, "synchronous", "FULL")?;
        // The three columns are `busy`, `log` and `checkpointed`; `busy` is 1 when the
        // checkpoint could not finish, and `log` is -1 for a database that is not in WAL mode.
        let (busy, log, _checkpointed): (i64, i64, i64) =
            conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?;
        Ok(busy == 0 && log >= 0)
    };
    match run() {
        Ok(finished) => finished,
        Err(e) => {
            tracing::debug!(
                "the door's checkpoint of {} failed: {e}",
                wal_path.display()
            );
            false
        }
    }
}

/// Map an error message to a stable, low-cardinality family tag for the probe.
/// Order matters: more specific patterns first. `None` for unrecognized messages.
///
/// Lives here (not in the parent module) so the one-time backfill in `open_db`
/// can re-classify historical `error_msg` values with the same logic
/// `write_content` applies to new rows.
pub(crate) fn normalize_err_family(tool_name: &str, msg: &str) -> Option<&'static str> {
    // A `box` or `py` run holds a script's `exit code N: <stderr>`, not an MCP tool error: the rules
    // below would read its text as one. The exit and the reason are stored in `command_exit` and
    // `error_msg`.
    if matches!(tool_name, "box" | "py") {
        return None;
    }
    // FIRST, before any substring scan below: the `[*]` shape error's hint lists the object's
    // KEYS, and key names are data this function does not control. A key like `heading Fix`
    // beside `x not found` used to satisfy the `heading_not_found` rule (and `index is locked`
    // the `lsp_index_locked` one), re-routing a shape error into an unrelated family and
    // corrupting both counts. The message's own fixed prefix is the only part that says what
    // kind of error this is, so it alone decides. Pinned with hostile key names by
    // `a_json_path_shape_error_classifies_the_same_whatever_the_key_names_say`.
    if msg.starts_with("json_path '[*]' needs an array, found ") {
        return Some("json_path_shape_mismatch");
    }
    // Refusals the dispatcher gives BEFORE a tool runs (2026-11-08: they left no row at all, and
    // the `ack` refusals left one with no family). Each is decided by the message's own fixed
    // prefix, here and first, because every one of them embeds data a substring rule further
    // down could claim: a project path, a holder name, a tool name. Pinned with hostile data by
    // `the_dispatcher_refusals_have_a_family_whatever_their_data_says`.
    //
    // `File writes are disabled: the active project is …` is a read-only ACTIVATION, which a
    // pin lifts for one call. `… for <project>: security.file_write_enabled …` is the project's
    // own setting, which a pin does not lift. The two take opposite remedies, so two families.
    // The third text names no cause (no project root reached the gate) and says so.
    if msg.starts_with("File writes are disabled: the active project is ") {
        return Some("write_blocked_read_only");
    }
    if msg.starts_with("File writes are disabled for this project") {
        return Some("write_blocked_cause_unknown");
    }
    if msg.starts_with("File writes are disabled for ") {
        return Some("write_blocked_by_config");
    }
    if msg.starts_with("Indexing tools are disabled by security.indexing_enabled") {
        return Some("indexing_disabled");
    }
    // The four texts `agent::write_guard` gives for a write it would not wait for any longer.
    if msg.starts_with("timed out waiting for in-process write lock")
        || msg.starts_with("timed out before checking cross-process write lock")
        || msg.starts_with("write lock held by ")
        || msg.starts_with("another codescout instance is writing to this project")
    {
        return Some("write_lock_unavailable");
    }
    // `ack="@ack_…"` refused: unknown or evicted, minted by another tool, or the wrong kind.
    if msg.starts_with("ack handle ") {
        return Some("ack_handle_refused");
    }
    // `ack="@ack_…"` for a `create_file` write that the file moved away from: the handle was valid,
    // and the file's size or modification time changed since the refusal, so the kept write was
    // not replayed. The remedy is a fresh write, not a fresh handle, so it is not
    // `ack_handle_refused`. The message STARTS with a path, which is data, so the fixed sentence
    // after it decides, here and early, before a substring rule below can claim the path.
    // docs/issues/archive/2026-11-09-stale-ack-replay-refusal-has-no-err-family.md
    if msg.contains(
        " changed since create_file refused to overwrite it, so the kept write was not replayed",
    ) {
        return Some("ack_replay_file_changed");
    }
    // A tool name the server does not have. The protocol error is unchanged; this only names it.
    if msg.starts_with("unknown tool: ") {
        return Some("unknown_tool");
    }
    // The server's own `tool_timeout_secs` expired (`ToolTimedOut`). The tool name inside the
    // quotes is data, so the fixed prefix and the fixed closing sentence decide. An LSP timeout
    // reads `LSP request timed out after …` and is not this.
    if msg.starts_with("Tool '")
        && msg.contains("' timed out after ")
        && msg.contains("Increase tool_timeout_secs")
    {
        return Some("tool_timeout");
    }
    // The 2026-11-02 audit's NULL head (119 of 1,113 non-success rows). These three messages embed
    // data (a path, a parameter name) that a substring rule further down could claim, so the fixed
    // prefix decides, here, first. Pinned with hostile data by
    // `the_shapes_of_the_2026_11_02_null_head_have_a_family`.
    //
    // rust-analyzer answered `documentSymbol` with null for the whole retry window (22 rows). The
    // repair is to wait or to check the language server, which no other LSP family says.
    if msg.starts_with("the language server answered textDocument/documentSymbol with null") {
        return Some("lsp_document_symbol_null");
    }
    // A write of an artifact rooted under the system temp dir into the shared catalog (11).
    if msg.starts_with("refusing to write an artifact rooted under the system temp dir") {
        return Some("artifact_rooted_in_temp");
    }
    // A parameter the tool does not have, so the call ran or was refused without it (18, `grep`'s
    // `output_mode` in every row). Tool-agnostic: the message names the tool and the parameter.
    if msg.starts_with('\'')
        && msg.contains("' is not a parameter of ")
        && msg.contains(" was not applied")
    {
        return Some("param_not_applied");
    }
    // `read_file` serves what `read_markdown` used to and still emits its overflow messages,
    // but the arm below that names them is scoped to the retired tool, so every live row fell
    // out unclassified. Placed HERE for the same reason as the rule above: the section title
    // inside `section "…" spans N lines` is data, and one such as `index is locked` would
    // satisfy a substring rule further down. The fixed prefix and the fixed tail decide.
    // Pinned by `a_read_file_overflow_is_classified_and_stays_tool_scoped`.
    if tool_name == "read_file"
        && (msg.starts_with("section \"") || msg.starts_with("combined headings span "))
        && msg.contains(" lines — exceeds inline threshold")
    {
        return Some("read_file_overflow_threshold");
    }
    // The 2026-10-24 sweep's unclassified head: guard messages added after the taxonomy was
    // last extended. Placed HERE, before every substring scan, for the reason given above: each
    // one embeds data (a symbol name, a path, a hint) that a later rule's substring could claim.
    // The fixed prefix decides, and the tail only separates a sibling that shares the prefix.
    // Pinned by `the_six_guard_messages_the_2026_10_24_sweep_found_unclassified_have_a_family`.
    //
    // One guard, five write tools, three prefixes (`shrink_guard::check`). The repair is the same
    // for all: re-read, then repeat with `force=true` if the reduction is intended.
    if msg.starts_with("shrink guard: ")
        || msg.starts_with("body-shrink guard: ")
        || msg.starts_with("memory-shrink guard: ")
    {
        return Some("shrink_guard_blocked");
    }
    // `replace` was handed a declaration for a DIFFERENT symbol. Not `replace_dropped_sibling`,
    // whose message says the body lost its declaration: there the repair is to send the whole
    // declaration, here it is to call `rename` first.
    if msg.starts_with("edit_code replace(")
        && msg.contains(") was given a complete declaration, but it declares ")
    {
        return Some("replace_would_rename");
    }
    // `refuse_unanchored_archive` — one refusal, two texts: no anchor at all, or a SHA without
    // its patch-id. Both owe the same edit (a fix-provenance block) before the archive.
    if msg.starts_with("doc(action=\"")
        && (msg.contains(" bug declares no fix anchor, and archiving it")
            || msg.contains(" bug declares a fix SHA but no patch-id, and "))
    {
        return Some("unanchored_archive_refused");
    }
    // Tool-scoped: the advisory is `symbols`'s own, and its repair (use `grep`) is meaningless
    // for any other caller.
    if tool_name == "symbols" && msg.starts_with("pattern looks like a regex (found ") {
        return Some("symbols_pattern_is_regex");
    }
    // Two more shapes of the family kept last below. They sit up here because the second one's
    // hint is free text, so a later substring scan could claim it first.
    if msg.starts_with("end_line provided without start_line")
        || (msg.starts_with("body_edits[") && msg.contains("]: missing required '"))
    {
        return Some("missing_required_param");
    }
    // infra / tool-class (excluded from the probe's code-class score)
    if msg.contains("index is locked") {
        return Some("lsp_index_locked");
    }
    if msg.contains("Failed to spawn mux") || msg.contains("mux startup failed") {
        return Some("mux_startup_fail");
    }
    if msg.contains("LSP server is not running") {
        return Some("lsp_not_running");
    }
    if msg.contains("LSP server disconnected") {
        return Some("lsp_disconnect");
    }
    // read_markdown was folded into read_file on 2026-09-02; these branches classify
    // HISTORICAL rows on backfill and are dead for new ones.
    // read_markdown's OWN errors — tool-scoped so an unrelated tool emitting
    // similar-looking text never mis-attributes. Distinct from
    // `il4_read_markdown_routing` below, which is read_file's redirect-TO-
    // read_markdown message, not read_markdown's own failure.
    if tool_name == "read_markdown" {
        if msg.contains("only supports .md files") {
            return Some("read_markdown_wrong_ext");
        }
        if msg.starts_with("file not found:") {
            return Some("read_markdown_file_not_found");
        }
        if msg.contains("is a directory, not a file") {
            return Some("read_markdown_path_is_directory");
        }
        if msg.contains("exceeds inline threshold") {
            return Some("read_markdown_overflow_threshold");
        }
        if msg.contains("mutually exclusive")
            || msg.contains("both start_line and end_line are required")
        {
            return Some("read_markdown_param_conflict");
        }
        if msg.contains("invalid line range") || msg.contains("exceeds file length") {
            return Some("read_markdown_invalid_line_range");
        }
    }
    // Shared heading-resolution error (file_summary::resolve_section_range) —
    // raised by read_markdown and edit_markdown; NOT by doc(get), which
    // swallows the same miss into body_meta.heading_missing and stays success.
    // Quote-style agnostic: read_markdown's runtime message quotes the heading
    // via `{:?}` (Rust Debug — double quotes), while edit_markdown's propagated
    // message uses `{}` (Display — single quotes). Match on the shape shared
    // by both rather than a specific quote character.
    if (tool_name == "read_markdown" || tool_name == "edit_markdown")
        && msg.starts_with("heading ")
        && msg.ends_with(" not found")
    {
        return Some("heading_not_found");
    }
    // iron-law routing / wrong-tool class — the agent reached for the wrong tool
    // and the server gate rejected + re-routed it. These dominate the real error
    // population; the original taxonomy missed them all, leaving err_family NULL
    // on ~90% of errors even on fresh rows.
    if msg.contains("overlaps named symbol") {
        return Some("il1_read_overlaps_symbol");
    }
    if msg.contains("Use read_markdown") {
        return Some("il4_read_markdown_routing");
    }
    if msg.contains("Use edit_markdown") {
        return Some("il5_edit_markdown_routing");
    }
    if msg.contains("contains a symbol definition")
        || msg.contains("is blocked for structural edits")
    {
        return Some("il2_structural_edit");
    }
    if msg.contains("shell access to source files is blocked") {
        return Some("il3_shell_on_source");
    }
    if msg.contains("IL3 violation") {
        return Some("il3_pipe_to_trimmer");
    }
    // security / scope class — deliberately tool-agnostic: `write denied` comes
    // from `path_security.rs`'s shared write-gate, reused by every write tool.
    // Same underlying mechanism regardless of caller, so one family is correct.
    if msg.contains("write denied") {
        return Some("write_scope_denied");
    }
    // input-shape / extractor class
    if msg.contains("unsupported json_path") {
        return Some("json_path_unsupported");
    }
    // deliberately tool-agnostic: `edit_file` and `edit_markdown` both raise
    // "old_string not found" for the identical root cause (stale re-read before
    // editing) — confirmed by grep across src/tools/edit_file/mod.rs and
    // src/tools/markdown/edit_markdown.rs; one family is correct here too.
    if msg.contains("old_string not found") {
        return Some("edit_stale_match");
    }
    // code / extractor-shape class
    if msg.contains("AST parse failed") || msg.contains("cannot determine end of") {
        return Some("ast_extent_fail");
    }
    if msg.contains("ambiguous name_path") {
        return Some("ambiguous_name_path");
    }
    if msg.contains("dropped sibling") || msg.contains("dropped the symbol") {
        return Some("replace_dropped_sibling");
    }
    if msg.contains("symbol not found") {
        return Some("symbol_not_found");
    }
    // ---- 2026-08-15 extension (TU-5): the unclassified head ----
    // Ordered most-specific first, like the block above. Sizes are hits in the
    // live-DB unclassified population (197 errors, six actively-written DBs);
    // the lifetime corpus is not used for ranking because 77% of its
    // unclassified mass sits in dead DBs frozen at `user_version=0`.

    // json_path key miss (27). Deliberately NOT folded into
    // `json_path_unsupported`: there the syntax is rejected, here the syntax is
    // valid and the key is absent from THIS buffer's shape. The fixes diverge
    // (rewrite the expression vs. inspect the shape first), so one family would
    // make the ranking undecidable.
    if msg.contains("path segment ") && msg.contains(" not found") {
        return Some("json_path_key_miss");
    }
    // Librarian routing guard (25) — same class as the IL routing families:
    // the gate rejected the call and re-routed it to `artifact`.
    if msg.contains("is a librarian-managed artifact") {
        return Some("librarian_managed_artifact");
    }
    // Healthy guards, tagged so they are visible in the ranking rather than
    // invisible in the NULL bucket. cf. TU-7: a high-volume guard doing its job
    // must not read as an error family worth "fixing".
    if msg.contains("would wipe") {
        return Some("destructive_replace_blocked");
    }
    if msg.contains("would introduce syntax errors")
        || msg.contains("left the file syntactically invalid")
    {
        return Some("edit_would_break_syntax");
    }
    // Heading resolution reached from artifact's body_edits batch. The arm above
    // is anchored with `starts_with("heading ")`, which the batch form
    // (`body_edits[0]: heading '## Fix' not found`) never satisfies. Ambiguity is
    // split from absence — add-context vs. fix-the-name are different repairs.
    if msg.contains("heading ") && msg.contains(" not found") {
        return Some("heading_not_found");
    }
    if msg.contains("heading ") && msg.contains(" times") {
        return Some("ambiguous_heading");
    }
    // Target already exists (17).
    if msg.starts_with("file already exists:") {
        return Some("target_already_exists");
    }
    // Target missing (13) — three shapes across four tools. read_markdown's own
    // `file not found:` is claimed by its tool-scoped arm well above this.
    if msg.starts_with("path not found:")
        || msg.starts_with("file not found:")
        || msg.contains("no file to edit at")
        || msg.contains("No such file or directory")
    {
        return Some("path_not_found");
    }
    // Unknown enum / field value (8) — the agent supplied a well-formed call
    // with a value outside the accepted set.
    if msg.contains("unknown action ")
        || msg.contains("unknown field ")
        || msg.contains("unknown repo ")
        || msg.contains("unknown id ")
        || msg.contains("unknown topic ")
        || msg.contains("invalid at=")
        || msg.contains("is not a bug status")
        // `edit_file` and `doc(body_edits[])` name the allowed actions in the message (6).
        || (msg.contains("invalid action \"") && msg.contains("; expected one of:"))
    {
        return Some("unknown_enum_value");
    }
    // Expired buffer handle (6) — the overflow-recovery failure mode: an @ref
    // held past the session that owned it.
    if msg.contains("buffer reference not found") || msg.contains("background job ref not found") {
        return Some("buffer_ref_expired");
    }
    // Line range past EOF / inverted (4). Tool-agnostic, and reached only after
    // the read_markdown block above, which keeps its own tool-scoped family:
    // unifying the two would require re-mapping already-classified rows, and the
    // backfill only fills NULLs — there is no re-map path. Deferred, not intended.
    if msg.contains("invalid line range")
        || msg.contains("is past end of file")
        // `doc(get)` with a line outside the body, which starts after the frontmatter (3).
        || msg.starts_with("start_line/end_line are file lines")
    {
        return Some("invalid_line_range");
    }
    // Invalid regex (5).
    if msg.contains("invalid regex") || msg.contains("regex parse error") {
        return Some("invalid_regex");
    }
    // old_string ambiguous, not absent (4). `edit_stale_match` above means
    // re-read the file; this means add disambiguating context. Opposite repairs,
    // so they must not share a family.
    if msg.contains("old_string found ") || msg.contains("old_string matches ") {
        return Some("ambiguous_old_string");
    }
    // edit_markdown's own wrong-extension error (1). read_markdown has carried an
    // arm for this since the taxonomy was written; its twin never did, so every
    // edit_markdown-on-a-non-md-file landed unclassified. Tool-scoped for the
    // same reason the read_markdown block is.
    if tool_name == "edit_markdown" && msg.contains("only supports .md files") {
        return Some("edit_markdown_wrong_ext");
    }
    // ---- 2026-08-20 extension: the librarian surface and one write gate ----
    // Measured on codescout's own DB: 73 of 1,139 errors unclassified, and the
    // population is two concentrations rather than a tail — 49% the artifact/librarian
    // API surface, 31% a single worktree write gate. Coverage by tool says the same:
    // run_command 0.2% unclassified and read_markdown/grep/references 0%, against
    // artifact 37.5% and memory/symbols ~50%. The taxonomy maps where someone did the
    // work, not which errors are hard.
    //
    // NOT a friction ranking: the unclassified bucket's immediate-repeat rate is 2.8%
    // against a ~4-5% corpus average, so these are among the healthiest errors here.
    // Classified because an unnamed family cannot be counted, trended, or given a
    // `refusal_predicate` — see `capability-proposals:CAP-9` for why the opposite claim
    // (NULL as a 1.97x friction bucket) did not reproduce.

    // The largest single member (23) — one gate, four write tools.
    if msg.contains("git worktrees detected") {
        return Some("worktree_activate_required");
    }
    // One repair — declare `entry_collection` — reached from three call sites (9).
    // Splitting by entry point would scatter a single fix across three families.
    if msg.contains("entry_filter set but") || msg.contains("without an `entry_collection`") {
        return Some("entry_collection_missing");
    }
    // Frontmatter field passed through `extra` that the schema already models (6).
    if msg.contains("must not contain frontmatter field") {
        return Some("extra_models_reserved_field");
    }
    // Schema rejection on an entry write (5) — well-formed call, out-of-range value.
    // Anchored on the verb so a hint merely naming `params_schema` cannot match.
    if msg.contains("violates params_schema") || msg.contains("violate params_schema") {
        return Some("params_schema_violation");
    }
    // Ledger identity missing (4). MUST precede `artifact_not_augmented`: one of these
    // messages also says "has no augmentation", and the repair here is to declare the
    // ledger, not merely to augment. Pinned by an ordering guard in
    // `normalize_err_family_maps_the_2026_08_20_unclassified_head`.
    if msg.contains("allocate_entry_id:") {
        return Some("ledger_not_declared");
    }
    if msg.contains("no augmentation for artifact") {
        return Some("artifact_not_augmented");
    }
    // Tool-scoped (4): `memory` named a topic/section/project that does not exist and
    // listed the valid ones. Scoped so no other tool's "not found" lands here.
    if tool_name == "memory"
        && (msg.contains("no sections matched")
            || msg.contains(" not found")
            || msg.starts_with("No project "))
    {
        return Some("memory_target_not_found");
    }
    // Two parameters that cannot both be set (3), and `edit_file`'s batch form against its
    // heading form (6). Distinct from read_markdown's
    // tool-scoped `read_markdown_param_conflict`, which is claimed far above.
    if msg.contains("at most one of") || msg.contains(" is mutually exclusive with ") {
        return Some("mutually_exclusive_params");
    }
    // append_entry's parameter sent to update_entry, or an empty patch (3).
    if msg.contains("is append_entry's parameter") || msg.contains("`fields` is empty") {
        return Some("entry_patch_param_misuse");
    }
    // Two json_path failures that are neither `json_path_unsupported` (syntax rejected)
    // nor `json_path_key_miss` (key absent from the shape). Wrong buffer KIND and wrong
    // value SHAPE each have their own repair, so they get their own families.
    if msg.contains("json_path is only supported on") {
        return Some("json_path_wrong_buffer_kind");
    }
    if msg.contains("needs an array, found") || msg.contains("out of bounds for array") {
        return Some("json_path_shape_mismatch");
    }
    // Retryable-as-is, which none of the other LSP families are: the server is coming
    // up, so the same call succeeds shortly. lsp_not_running/lsp_disconnect both mean
    // the call must change or the server must be repaired.
    if msg.contains("is still starting") {
        return Some("lsp_still_starting");
    }
    // A security-class gate (1), tagged so it is visible in the ranking rather than
    // invisible in the NULL bucket — TU-7's lesson applied to a guard doing its job.
    if msg.contains("escapes project root") {
        return Some("cwd_escapes_root");
    }

    // A parameter given the wrong shape, here a filter's `ops` that is not an object (4). The
    // repair is to reshape the value, which `missing_required_param` and `unknown_enum_value`
    // do not say.
    if msg.starts_with("ops must be an object")
        // `read_file`: an `end_line` beside a `start_line` that has no reading (`"two"`, `-1`).
        || (msg.starts_with("start_line ") && msg.contains(" is not a line number"))
        // `edit_file`: an `edits` that was sent but does not parse as an array.
        || msg.starts_with("edits could not be read")
    {
        return Some("invalid_param_shape");
    }

    // Missing / conditionally-required params (38, the largest family). Kept LAST
    // because its shapes are the broadest: any earlier arm that also matches is
    // by definition the more specific reading.
    if (msg.starts_with("missing ") && (msg.contains(" parameter") || msg.contains("field ")))
        || msg.contains("requires '")
        || msg.contains("is required for")
        || msg.ends_with(" required")
        // `doc(update)` with an empty patch (3).
        || msg.contains("was given nothing to change")
    {
        return Some("missing_required_param");
    }
    None
}

/// Every family [`normalize_err_family`] can emit, sorted and deduplicated.
///
/// The classifier is an if-chain returning string literals, so before this const
/// existed the family set was not enumerable by anything — which is exactly why
/// the backfill gate had to be a hand-maintained integer. Pinned to the classifier
/// in both directions by `err_families_lists_exactly_what_the_classifier_can_emit`,
/// which reads this file's own source: a new arm cannot ship without appearing
/// here, and appearing here changes the fingerprint the gate derives. BL-4.
const ERR_FAMILIES: &[&str] = &[
    "ack_handle_refused",
    "ack_replay_file_changed",
    "ambiguous_heading",
    "ambiguous_name_path",
    "ambiguous_old_string",
    "artifact_not_augmented",
    "artifact_rooted_in_temp",
    "ast_extent_fail",
    "buffer_ref_expired",
    "cwd_escapes_root",
    "destructive_replace_blocked",
    "edit_markdown_wrong_ext",
    "edit_stale_match",
    "edit_would_break_syntax",
    "entry_collection_missing",
    "entry_patch_param_misuse",
    "extra_models_reserved_field",
    "heading_not_found",
    "il1_read_overlaps_symbol",
    "il2_structural_edit",
    "il3_pipe_to_trimmer",
    "il3_shell_on_source",
    "il4_read_markdown_routing",
    "il5_edit_markdown_routing",
    "indexing_disabled",
    "invalid_line_range",
    "invalid_param_shape",
    "invalid_regex",
    "json_path_key_miss",
    "json_path_shape_mismatch",
    "json_path_unsupported",
    "json_path_wrong_buffer_kind",
    "ledger_not_declared",
    "librarian_managed_artifact",
    "lsp_disconnect",
    "lsp_document_symbol_null",
    "lsp_index_locked",
    "lsp_not_running",
    "lsp_still_starting",
    "memory_target_not_found",
    "missing_required_param",
    "mutually_exclusive_params",
    "mux_startup_fail",
    "param_not_applied",
    "params_schema_violation",
    "path_not_found",
    "read_file_overflow_threshold",
    "read_markdown_file_not_found",
    "read_markdown_invalid_line_range",
    "read_markdown_overflow_threshold",
    "read_markdown_param_conflict",
    "read_markdown_path_is_directory",
    "read_markdown_wrong_ext",
    "replace_dropped_sibling",
    "replace_would_rename",
    "shrink_guard_blocked",
    "symbol_not_found",
    "symbols_pattern_is_regex",
    "target_already_exists",
    "tool_timeout",
    "unanchored_archive_refused",
    "unknown_enum_value",
    "unknown_tool",
    "worktree_activate_required",
    "write_blocked_by_config",
    "write_blocked_cause_unknown",
    "write_blocked_read_only",
    "write_lock_unavailable",
    "write_scope_denied",
];

/// FNV-1a over a family list, mapped into `PRAGMA user_version`'s range.
///
/// Written out rather than delegated to `DefaultHasher`, whose output std does
/// **not** guarantee across Rust releases. This value is *persisted*: a silent
/// implementation change would re-run the backfill on every DB on every open,
/// forever, and nothing would say why.
///
/// The result is forced odd and positive, so it is never `0` — `user_version`
/// defaults to `0`, which must always read as "never backfilled".
fn fingerprint_families(families: &[&str]) -> i64 {
    let mut hash: u32 = 0x811c_9dc5;
    for family in families {
        for byte in family.as_bytes() {
            hash ^= u32::from(*byte);
            hash = hash.wrapping_mul(0x0100_0193);
        }
        // Separator: without it, ["ab", "c"] and ["a", "bc"] fingerprint alike.
        hash ^= u32::from(b'\n');
        hash = hash.wrapping_mul(0x0100_0193);
    }
    i64::from((hash >> 1) | 1)
}

/// The taxonomy marker stored in `PRAGMA user_version`, **derived** from
/// [`ERR_FAMILIES`] rather than maintained by hand.
///
/// This replaces a `const BACKFILL_VERSION: i64` that a human had to remember to
/// bump whenever [`normalize_err_family`] gained an arm. Nothing computed it from
/// the classifier, so the invariant "the taxonomy changed ⇒ re-classify" was held
/// by convention — and forgetting it silently froze every already-backfilled DB's
/// history: no error, no warning, no failing test. Measured 2026-08-15: four
/// distinct `user_version` values live at once across twelve DBs, with rows
/// classified under four taxonomies pooled into one queryable corpus. BL-4.
///
/// The gate compares for **equality**, not `>=`, because a fingerprint is not
/// ordered. A DB carrying any other value — including one of the old sequential
/// versions — re-runs the backfill once and is then stamped. That re-run is
/// idempotent (only `NULL` families are filled), so the migration costs one pass.
fn err_family_fingerprint() -> i64 {
    fingerprint_families(ERR_FAMILIES)
}

/// The statement of `backfill_legacy_rows` that fills `project_root`. A named constant, so
/// `the_backfill_scans_are_served_by_partial_indexes` plans exactly the SQL that runs.
const BACKFILL_FILL_ROOT_SQL: &str =
    "UPDATE tool_calls SET project_root = ?1 WHERE project_root IS NULL";

/// The statement of `backfill_legacy_rows` that finds rows with no error family.
const BACKFILL_UNCLASSIFIED_SQL: &str = "SELECT id, tool_name, error_msg FROM tool_calls \
     WHERE err_family IS NULL AND error_msg IS NOT NULL";

/// The retention sweep that `write_record` runs after every insert, on a database that has no
/// `pika_observations` table. A named constant, so
/// `the_retention_sweeps_are_served_by_the_called_at_index` plans exactly the SQL that runs.
const RETENTION_SWEEP_SQL: &str =
    "DELETE FROM tool_calls WHERE called_at < datetime('now', '-30 days')";

/// The same 30-day sweep for `concept_searches`, served by `idx_concept_searches_called_at`.
const CONCEPT_RETENTION_SWEEP_SQL: &str =
    "DELETE FROM concept_searches WHERE called_at < datetime('now', '-30 days')";

/// The same sweep when the buddy plugin's `pika_observations` table exists: a row an
/// observation still points at is spared, because usage.db never enables foreign keys and its
/// `ON DELETE CASCADE` would not fire.
const RETENTION_SWEEP_SPARING_PIKA_SQL: &str =
    "DELETE FROM tool_calls WHERE called_at < datetime('now', '-30 days') \
     AND id NOT IN (SELECT tool_call_id FROM pika_observations)";

/// One-time, idempotent repair of rows written before the friction columns were
/// populated. Gated on `PRAGMA user_version` so it runs once per DB and is a
/// cheap no-op (one pragma read) on every subsequent open.
///
/// Two columns are reconstructable from data still on the row:
/// - `project_root`: every row in a given `usage.db` belongs to that file's
///   project (the DB lives at `<root>/.codescout/usage.db`), so a blanket fill
///   of the NULLs is correct.
/// - `err_family`: `error_msg` is retained on every error row, so re-running the
///   classifier recovers the family. Only NULL families are touched — to re-map
///   an already-classified family after a taxonomy change, clear it first.
///
/// `friction_target` and `overflow_tokens` are NOT backfillable: their source
/// (the call's input / buffered output) is only persisted in debug mode, so old
/// rows can't be reconstructed. They self-heal as pre-migration rows age out
/// under the 30-day retention sweep in `write_record`.
fn backfill_legacy_rows(conn: &Connection, project_root: &str) -> Result<()> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let fingerprint = err_family_fingerprint();
    if current == fingerprint {
        return Ok(());
    }

    let started_at = now_timestamp();
    let total = std::time::Instant::now();
    let scan = std::time::Instant::now();
    conn.execute(BACKFILL_FILL_ROOT_SQL, params![project_root])?;
    let update_scan_ms = scan.elapsed().as_millis();

    let unclassified: Vec<(i64, String, String)> = {
        let mut stmt = conn.prepare(BACKFILL_UNCLASSIFIED_SQL)?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        rows.collect::<std::result::Result<_, _>>()?
    };
    for (id, tool_name, msg) in unclassified {
        if let Some(family) = normalize_err_family(super::door::underlying_tool(&tool_name), &msg) {
            conn.execute(
                "UPDATE tool_calls SET err_family = ?1 WHERE id = ?2",
                params![family, id],
            )?;
        }
    }

    conn.execute_batch(&format!("PRAGMA user_version = {fingerprint};"))?;
    note_lock_hold(
        conn,
        "backfill",
        &started_at,
        total.elapsed().as_millis(),
        &format!("from={current} to={fingerprint} update_scan_ms={update_scan_ms}"),
    );
    Ok(())
}

/// Record an LSP cold-start event. Returns the inserted row id for the
/// two-phase write (first_response_ms is filled in later by `update_lsp_first_response`).
pub fn write_lsp_event(
    conn: &Connection,
    language: &str,
    reason: &str,
    handshake_ms: i64,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO lsp_events (language, reason, handshake_ms) VALUES (?1, ?2, ?3)",
        params![language, reason, handshake_ms],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Record a *failed* LSP start: the server disconnected or errored during the
/// `initialize` handshake, so no session was established. `handshake_ms` is the
/// time elapsed until the failure. Recorded as a separate `outcome='failed'`
/// row so a chronically-failing server (e.g. an expired LSP build) is visible
/// in lsp_events rather than as a silent absence of `success` rows.
pub fn write_lsp_failure(
    conn: &Connection,
    language: &str,
    reason: &str,
    handshake_ms: i64,
    error: &str,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO lsp_events (language, reason, handshake_ms, outcome, error)
         VALUES (?1, ?2, ?3, 'failed', ?4)",
        params![language, reason, handshake_ms, error],
    )?;
    Ok(conn.last_insert_rowid())
}
/// What `lsp_events` says about how recent starts of one language went: the number of
/// `outcome='failed'` rows since its latest `success`, and how long ago the newest of them was.
#[derive(Debug, PartialEq, Eq)]
pub struct LspStartHistory {
    pub consecutive_failures: usize,
    pub last_failure_age_secs: Option<u64>,
    /// Those failed starts, newest first: each one's age in seconds and its recorded error.
    /// Parallel starts of one language each write a row, so the newest row may name a
    /// secondary cause (a mux lock that changed hands) and an older one the real cause.
    pub failures: Vec<(u64, String)>,
}

/// Read [`LspStartHistory`] for `language`. The in-memory circuit breaker cannot see across
/// processes, and each activation is a new one, so this is the only place a deterministic start
/// failure is remembered between activations.
pub fn lsp_start_history(conn: &Connection, language: &str) -> Result<LspStartHistory> {
    // `id` is AUTOINCREMENT, so "after the latest success" is "id greater than its id" and needs
    // no timestamp comparison; `started_at` is only used to age the newest failure.
    const SINCE_LAST_SUCCESS: &str = "language = ?1 AND outcome = 'failed'
           AND id > COALESCE(
               (SELECT MAX(id) FROM lsp_events WHERE language = ?1 AND outcome = 'success'), 0)";
    let (count, age): (i64, Option<i64>) = conn.query_row(
        &format!(
            "SELECT COUNT(*),
                    CAST((julianday('now') - julianday(MAX(started_at))) * 86400 AS INTEGER)
             FROM lsp_events WHERE {SINCE_LAST_SUCCESS}"
        ),
        params![language],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let failures = conn
        .prepare(&format!(
            "SELECT CAST((julianday('now') - julianday(started_at)) * 86400 AS INTEGER),
                    COALESCE(error, '')
             FROM lsp_events WHERE {SINCE_LAST_SUCCESS} ORDER BY id DESC"
        ))?
        .query_map(params![language], |r| {
            Ok((u64::try_from(r.get::<_, i64>(0)?).unwrap_or(0), r.get(1)?))
        })?
        .collect::<rusqlite::Result<Vec<(u64, String)>>>()?;
    Ok(LspStartHistory {
        consecutive_failures: usize::try_from(count).unwrap_or(0),
        // A clock set back after the write would give a negative age; read it as "just now".
        last_failure_age_secs: age.map(|a| u64::try_from(a).unwrap_or(0)),
        failures,
    })
}

/// Fill in the first_response_ms for a previously inserted lsp_events row.
/// Best-effort — if the row was already updated or is missing, this is a no-op.
pub fn update_lsp_first_response(
    conn: &Connection,
    rowid: i64,
    first_response_ms: i64,
) -> Result<()> {
    conn.execute(
        "UPDATE lsp_events SET first_response_ms = ?1 WHERE id = ?2 AND first_response_ms IS NULL",
        params![first_response_ms, rowid],
    )?;
    Ok(())
}

#[derive(Debug, serde::Serialize)]
pub struct ToolStats {
    pub tool: String,
    pub calls: i64,
    pub errors: i64,
    pub error_rate_pct: f64,
    pub overflows: i64,
    pub overflow_rate_pct: f64,
    pub p50_ms: i64,
    pub p99_ms: i64,
}

#[derive(Debug, serde::Serialize)]
pub struct UsageStats {
    pub window: String,
    /// Calls the MCP server recorded. A `codescout call` row (`call:<tool>`) or a native row
    /// (`native:<Tool>`) is not counted here.
    pub total_calls: i64,
    /// One entry per MCP tool. A `codescout call` row (`call:<tool>`) or a native row
    /// (`native:<Tool>`) is not listed here.
    pub by_tool: Vec<ToolStats>,
    /// Calls recorded outside the MCP server: the `codescout call` door's `call:<tool>` rows and
    /// the `native:<Tool>` rows of `codescout box at`, kept apart so the totals above stay a count
    /// of one population.
    pub door_calls: i64,
    /// One entry per `call:<tool>` or `native:<Tool>` row name, with the same fields as `by_tool`.
    pub door: Vec<ToolStats>,
}

#[derive(Debug, Default, serde::Serialize)]
pub struct LspReasonCounts {
    pub new_session: i64,
    pub idle_evicted: i64,
    pub lru_evicted: i64,
    pub crashed: i64,
}

#[derive(Debug, serde::Serialize)]
pub struct LspLanguageStats {
    pub language: String,
    pub starts: i64,
    pub failures: i64,
    pub reasons: LspReasonCounts,
    pub avg_handshake_ms: i64,
    pub p95_handshake_ms: i64,
    pub avg_first_response_ms: Option<i64>,
    pub p95_first_response_ms: Option<i64>,
}

#[derive(Debug, serde::Serialize)]
pub struct LspEvent {
    pub language: String,
    pub started_at: String,
    pub reason: String,
    pub handshake_ms: i64,
    pub first_response_ms: Option<i64>,
}

/// A failed LSP start (server died during `initialize`). `error` is the
/// caller-facing message (e.g. "LSP server disconnected").
#[derive(Debug, serde::Serialize)]
pub struct LspFailure {
    pub language: String,
    pub started_at: String,
    pub reason: String,
    pub error: Option<String>,
}

#[derive(Debug, serde::Serialize)]
pub struct LspStats {
    pub window: String,
    pub by_language: Vec<LspLanguageStats>,
    pub recent: Vec<LspEvent>,
    pub recent_failures: Vec<LspFailure>,
}

pub fn query_lsp_stats(conn: &Connection, window: &str) -> Result<LspStats> {
    let modifier = window_to_modifier(window);

    // Aggregate per language. `starts` and the handshake metrics count only
    // successful starts; `failures` counts starts that died during `initialize`
    // (e.g. an expired LSP build). A language that fails *every* start still
    // appears here with starts=0, failures>0 — the case we most want visible.
    let mut agg_stmt = conn.prepare(
        "SELECT language,
                SUM(CASE WHEN outcome = 'success' THEN 1 ELSE 0 END) as starts,
                SUM(CASE WHEN outcome = 'failed'  THEN 1 ELSE 0 END) as failures,
                SUM(CASE WHEN outcome = 'success' AND reason = 'new_session'  THEN 1 ELSE 0 END),
                SUM(CASE WHEN outcome = 'success' AND reason = 'idle_evicted' THEN 1 ELSE 0 END),
                SUM(CASE WHEN outcome = 'success' AND reason = 'lru_evicted'  THEN 1 ELSE 0 END),
                SUM(CASE WHEN outcome = 'success' AND reason = 'crashed'      THEN 1 ELSE 0 END),
                AVG(CASE WHEN outcome = 'success' THEN handshake_ms END),
                AVG(CASE WHEN outcome = 'success' THEN first_response_ms END)
         FROM lsp_events
         WHERE started_at >= datetime('now', ?)
         GROUP BY language
         ORDER BY starts DESC, failures DESC",
    )?;

    #[allow(clippy::type_complexity)]
    let rows: Vec<(
        String,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        Option<f64>,
        Option<f64>,
    )> = agg_stmt
        .query_map([modifier], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;

    let mut by_language = Vec::new();
    for (
        language,
        starts,
        failures,
        new_session,
        idle_evicted,
        lru_evicted,
        crashed,
        avg_handshake,
        avg_first,
    ) in rows
    {
        let p95_handshake = lsp_percentile(conn, &language, modifier, 95, "handshake_ms")?;
        // `.ok()` is intentional: `p95_first_response_ms` is an Optional field in the response.
        // `lsp_percentile` returns `Ok(0)` when count=0 (all NULL values), so the only case
        // `.ok()` silently discards is a genuine DB error — acceptable for a best-effort
        // observability field.
        let p95_first = lsp_percentile(conn, &language, modifier, 95, "first_response_ms").ok();

        by_language.push(LspLanguageStats {
            language,
            starts,
            failures,
            reasons: LspReasonCounts {
                new_session,
                idle_evicted,
                lru_evicted,
                crashed,
            },
            // None = no successful start in the window (e.g. a fail-only language) → 0.
            avg_handshake_ms: avg_handshake.map(|v| v.round() as i64).unwrap_or(0),
            p95_handshake_ms: p95_handshake,
            avg_first_response_ms: avg_first.map(|v| v.round() as i64),
            p95_first_response_ms: p95_first,
        });
    }

    // Recent successful events (last 20, not window-filtered — always shows the most
    // recent cold starts regardless of the selected window, so the list is never empty
    // while data exists).
    let mut recent_stmt = conn.prepare(
        "SELECT language, started_at, reason, handshake_ms, first_response_ms
         FROM lsp_events
         WHERE outcome = 'success'
         ORDER BY started_at DESC
         LIMIT 20",
    )?;
    let recent: Vec<LspEvent> = recent_stmt
        .query_map([], |r| {
            Ok(LspEvent {
                language: r.get(0)?,
                started_at: r.get(1)?,
                reason: r.get(2)?,
                handshake_ms: r.get(3)?,
                first_response_ms: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;

    // Recent failed starts (last 20, not window-filtered) — the actionable signal:
    // which server keeps dying during `initialize`, and the error it reported.
    let mut fail_stmt = conn.prepare(
        "SELECT language, started_at, reason, error
         FROM lsp_events
         WHERE outcome = 'failed'
         ORDER BY started_at DESC
         LIMIT 20",
    )?;
    let recent_failures: Vec<LspFailure> = fail_stmt
        .query_map([], |r| {
            Ok(LspFailure {
                language: r.get(0)?,
                started_at: r.get(1)?,
                reason: r.get(2)?,
                error: r.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;

    Ok(LspStats {
        window: window.to_string(),
        by_language,
        recent,
        recent_failures,
    })
}

fn lsp_percentile(
    conn: &Connection,
    language: &str,
    modifier: &str,
    pct: i64,
    column: &str,
) -> Result<i64> {
    let column = match column {
        "handshake_ms" => "handshake_ms",
        "first_response_ms" => "first_response_ms",
        _ => anyhow::bail!("lsp_percentile: unexpected column '{column}' — only hardcoded column literals are safe"),
    };
    // Only count non-NULL values for the given column
    let count: i64 = conn.query_row(
        &format!(
            "SELECT COUNT({}) FROM lsp_events\n             WHERE language = ? AND outcome = 'success' AND started_at >= datetime('now', ?) AND {} IS NOT NULL",
            column, column
        ),
        params![language, modifier],
        |r| r.get(0),
    )?;
    if count == 0 {
        return Ok(0);
    }
    let offset = ((count * pct + 99) / 100 - 1).max(0);
    let val: i64 = conn.query_row(
        &format!(
            "SELECT {} FROM lsp_events\n             WHERE language = ? AND outcome = 'success' AND started_at >= datetime('now', ?) AND {} IS NOT NULL\n             ORDER BY {} LIMIT 1 OFFSET ?",
            column, column, column
        ),
        params![language, modifier, offset],
        |r| r.get(0),
    )?;
    Ok(val)
}
pub fn query_stats(conn: &Connection, window: &str) -> Result<UsageStats> {
    let modifier = window_to_modifier(window);
    let mut stmt = conn.prepare(
        "SELECT tool_name,
                COUNT(*) as calls,
                SUM(CASE WHEN outcome IN ('error', 'recoverable_error') THEN 1 ELSE 0 END) as errors,
                SUM(overflowed) as overflows
         FROM tool_calls
         WHERE called_at >= datetime('now', ?)
         GROUP BY tool_name
         ORDER BY calls DESC",
    )?;

    let rows: Vec<(String, i64, i64, i64)> = stmt
        .query_map([modifier], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<rusqlite::Result<_>>()?;

    // Two populations share `tool_calls`: the MCP server's rows and the rows recorded outside it
    // (the door's `call:<tool>` and the native hook's `native:<Tool>`). They are counted apart, so
    // a total or a rate never mixes them (the label beside the total says "MCP calls only").
    let (door_rows, mcp_rows): (Vec<_>, Vec<_>) = rows.into_iter().partition(|(name, ..)| {
        super::door::is_door_tool_name(name) || super::door::is_native_tool_name(name)
    });

    let total_calls: i64 = mcp_rows.iter().map(|r| r.1).sum();
    let door_calls: i64 = door_rows.iter().map(|r| r.1).sum();

    let tool_stats = |rows: Vec<(String, i64, i64, i64)>| -> Result<Vec<ToolStats>> {
        let mut out = Vec::new();
        for (tool_name, calls, errors, overflows) in rows {
            let p50_ms = percentile(conn, &tool_name, modifier, 50)?;
            let p99_ms = percentile(conn, &tool_name, modifier, 99)?;
            out.push(ToolStats {
                error_rate_pct: if calls > 0 {
                    errors as f64 / calls as f64 * 100.0
                } else {
                    0.0
                },
                overflow_rate_pct: if calls > 0 {
                    overflows as f64 / calls as f64 * 100.0
                } else {
                    0.0
                },
                tool: tool_name,
                calls,
                errors,
                overflows,
                p50_ms,
                p99_ms,
            });
        }
        Ok(out)
    };

    Ok(UsageStats {
        window: window.to_string(),
        total_calls,
        by_tool: tool_stats(mcp_rows)?,
        door_calls,
        door: tool_stats(door_rows)?,
    })
}

fn percentile(conn: &Connection, tool_name: &str, modifier: &str, pct: i64) -> Result<i64> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM tool_calls WHERE tool_name = ? AND called_at >= datetime('now', ?)",
        params![tool_name, modifier],
        |r| r.get(0),
    )?;
    if count == 0 {
        return Ok(0);
    }
    // Nearest-rank method: ceil(count * pct / 100) - 1 (0-indexed)
    let offset = ((count * pct + 99) / 100 - 1).max(0);
    let val: i64 = conn.query_row(
        "SELECT latency_ms FROM tool_calls
         WHERE tool_name = ? AND called_at >= datetime('now', ?)
         ORDER BY latency_ms
         LIMIT 1 OFFSET ?",
        params![tool_name, modifier, offset],
        |r| r.get(0),
    )?;
    Ok(val)
}

fn window_to_modifier(window: &str) -> &'static str {
    match window {
        "1h" => "-1 hours",
        "24h" => "-24 hours",
        "7d" => "-7 days",
        _ => "-30 days",
    }
}

#[derive(Debug, serde::Serialize)]
pub struct ErrorRecord {
    pub tool: String,
    pub timestamp: String,
    pub outcome: String,
    pub message: Option<String>,
}

pub fn recent_errors(conn: &Connection, limit: i64) -> Result<Vec<ErrorRecord>> {
    let mut stmt = conn.prepare(
        "SELECT tool_name, called_at, outcome, error_msg
         FROM tool_calls
         WHERE outcome IN ('error', 'recoverable_error')
         ORDER BY called_at DESC, rowid DESC
         LIMIT ?",
    )?;
    let rows = stmt
        .query_map([limit], |r| {
            Ok(ErrorRecord {
                tool: r.get(0)?,
                timestamp: r.get(1)?,
                outcome: r.get(2)?,
                message: r.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn tmp() -> (TempDir, Connection) {
        let dir = TempDir::new().unwrap();
        let conn = open_db(dir.path()).unwrap();
        (dir, conn)
    }

    /// `open_db` creates `<root>/.codescout/`, never `<root>` itself: a project root that was
    /// deleted under a running call must stay deleted, because `create_dir_all` over the
    /// missing parent chain re-created it (and a pinned project with it).
    /// docs/issues/archive/2026-10-19-a-pinned-directory-deleted-during-a-call-is-recreated-by-the-write-or-the-usage-recorder.md
    #[test]
    fn open_db_does_not_recreate_a_deleted_project_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("gone");
        assert!(open_db(&root).is_err(), "no root, so no database");
        assert!(
            !root.exists(),
            "open_db re-created the missing project root"
        );
    }

    /// The counterpart: an existing root without a `.codescout/` still gets one.
    #[test]
    fn open_db_still_creates_the_codescout_dir_under_an_existing_root() {
        let dir = tempfile::tempdir().unwrap();
        open_db(dir.path()).unwrap();
        assert!(dir.path().join(".codescout").join("usage.db").exists());
    }

    #[test]
    fn open_db_creates_table() {
        let (_dir, conn) = tmp();
        // table exists if this doesn't error
        conn.execute("SELECT 1 FROM tool_calls LIMIT 0", [])
            .unwrap();
    }

    fn write_one_row(conn: &Connection, tool: &str) {
        write_record(
            conn,
            tool,
            1,
            "success",
            false,
            None,
            "unknown",
            None,
            "s",
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Default::default(),
            None,
            Default::default(),
        )
        .unwrap();
    }

    /// Sets the threshold for the current thread and restores it on drop.
    struct LockHoldThreshold(u128);
    impl LockHoldThreshold {
        fn set(ms: u128) -> Self {
            let prev = LOCK_HOLD_LOG_THRESHOLD_MS.with(|c| c.replace(ms));
            Self(prev)
        }
    }
    impl Drop for LockHoldThreshold {
        fn drop(&mut self) {
            LOCK_HOLD_LOG_THRESHOLD_MS.with(|c| c.set(self.0));
        }
    }

    /// A write statement that holds the database for at least the threshold leaves one line in
    /// `usage-lock-holds.log` beside the database, naming what held it: the backfill that runs
    /// on the first open of a file whose `user_version` differs, the insert, and the retention
    /// sweep. The threshold is dropped to 0 so a fast database logs every hold; the control
    /// raises it out of reach and leaves no file, so the first half cannot pass because the
    /// file always exists.
    /// docs/boxes/quality/bugs/2026-11-22-concurrent-calls-that-carry-a-workspace-pin-leave-no-usage.md
    #[test]
    fn a_long_write_leaves_a_line_in_the_lock_holds_log_and_a_short_one_does_not() {
        // Control: a threshold nothing reaches, the same three statements, no file.
        {
            let _t = LockHoldThreshold::set(u128::MAX);
            let dir = TempDir::new().unwrap();
            let conn = open_db(dir.path()).unwrap();
            write_one_row(&conn, "control");
            assert!(
                !dir.path()
                    .join(".codescout")
                    .join("usage-lock-holds.log")
                    .exists(),
                "a hold under the threshold must leave no line"
            );
        }

        let _t = LockHoldThreshold::set(0);
        let dir = TempDir::new().unwrap();
        let conn = open_db(dir.path()).unwrap();
        write_one_row(&conn, "probe_tool");
        let log =
            std::fs::read_to_string(dir.path().join(".codescout").join("usage-lock-holds.log"))
                .expect("a hold at the threshold leaves a line");
        let lines: Vec<Vec<&str>> = log.lines().map(|l| l.split('\t').collect()).collect();
        for cols in &lines {
            assert_eq!(
                cols.len(),
                6,
                "started_at, pid, build, kind, ms, detail; got {log:?}"
            );
            assert_eq!(cols[1], std::process::id().to_string(), "pid: {log:?}");
            assert_eq!(
                cols[2].trim_end_matches("+dirty"),
                BuildProvenance::current().sha,
                "build: {log:?}"
            );
            assert!(cols[4].parse::<u128>().is_ok(), "ms is a number: {log:?}");
        }
        let detail = |kind: &str| -> &str {
            lines
                .iter()
                .find(|c| c[3] == kind)
                .unwrap_or_else(|| panic!("no `{kind}` line in {log:?}"))[5]
        };
        let backfill = detail("backfill");
        assert!(
            backfill.starts_with("from=0 to=") && backfill.contains("update_scan_ms="),
            "the backfill names the stamp it replaced and its scan: {backfill:?}"
        );
        assert_eq!(detail("insert"), "probe_tool", "the insert names its tool");
        assert_eq!(detail("retention_sweep"), "deleted=0");
        assert_eq!(lines.len(), 3, "one line per held statement: {log:?}");
    }

    /// The tables the analyze-usage skill's "Clear each DB" step deletes from.
    ///
    /// Reads only that section, so a `DELETE FROM` quoted elsewhere in the skill
    /// (an example, a warning) is not mistaken for the clear step.
    fn clear_step_tables(skill_md: &str) -> std::collections::BTreeSet<String> {
        const HEADING: &str = "### 3. Clear each DB";
        let start = skill_md
            .find(HEADING)
            .unwrap_or_else(|| panic!("SKILL.md has no `{HEADING}` section"));
        let body = &skill_md[start + HEADING.len()..];
        let end = ["\n## ", "\n### "]
            .iter()
            .filter_map(|h| body.find(h))
            .min()
            .unwrap_or(body.len());
        let re = regex::Regex::new(r"(?i)DELETE\s+FROM\s+([A-Za-z_][A-Za-z0-9_]*)").unwrap();
        re.captures_iter(&body[..end])
            .map(|c| c[1].to_string())
            .collect()
    }

    /// Every user table a fresh `open_db` leaves behind (SQLite's own
    /// `sqlite_sequence` bookkeeping table excluded).
    fn created_tables(conn: &Connection) -> std::collections::BTreeSet<String> {
        let mut stmt = conn
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
            )
            .unwrap();
        let rows = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap();
        rows.map(|r| r.unwrap()).collect()
    }

    /// The skill's clear step ran `DELETE FROM call_edges` against `usage.db` for
    /// months after the table had stopped being a real store, and would have turned
    /// into `no such table` the moment its DDL was dropped. Pin the two together:
    /// the step must name exactly the tables `open_db` creates — per member, in both
    /// directions, so a table added to `open_db` and forgotten here is as loud as a
    /// table dropped from `open_db` and left here.
    /// docs/issues/archive/2026-09-21-usage-db-creates-a-call-edges-table-nothing-ever-reads.md
    #[test]
    fn analyze_usage_clear_step_names_exactly_the_tables_open_db_creates() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join(".claude/skills/analyze-usage/SKILL.md");
        let skill = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        let (_dir, conn) = tmp();

        let named = clear_step_tables(&skill);
        let created = created_tables(&conn);

        // A parser that matched nothing, or a db that created nothing, would make
        // the two empty sets "equal" — refuse that vacuous pass.
        assert!(!created.is_empty(), "open_db created no tables");
        assert!(
            !named.is_empty(),
            "no `DELETE FROM` found in the clear step"
        );

        let stale: Vec<_> = named.difference(&created).collect();
        let missing: Vec<_> = created.difference(&named).collect();
        assert!(
            stale.is_empty(),
            "the clear step in SKILL.md deletes from table(s) open_db does not create \
             (`no such table` on a fresh db): {stale:?}"
        );
        assert!(
            missing.is_empty(),
            "open_db creates table(s) the clear step in SKILL.md never clears: {missing:?}"
        );
    }

    /// The skill is the one reader of `usage.db` that a person asks for by name, and it went stale
    /// when columns arrived that nothing made it name (21 of 41 at 2026-12-03). Pin it: every column
    /// of every table `open_db` creates must appear in SKILL.md, in a query or in the line that lists
    /// the columns it does not query. A column added to `open_db` fails here until the skill says
    /// what to do with it.
    // mutation: skip the `lsp_events` table; match a column as a substring instead of a whole word.
    #[test]
    fn analyze_usage_names_every_column_open_db_creates() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join(".claude/skills/analyze-usage/SKILL.md");
        let skill = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        let (_dir, conn) = tmp();
        let tables = created_tables(&conn);
        assert!(!tables.is_empty(), "open_db created no tables");

        let mut unnamed = Vec::new();
        for table in &tables {
            let mut stmt = conn
                .prepare("SELECT name FROM pragma_table_info(?1)")
                .unwrap();
            let columns: Vec<String> = stmt
                .query_map([table], |r| r.get::<_, String>(0))
                .unwrap()
                .map(|r| r.unwrap())
                .collect();
            assert!(!columns.is_empty(), "{table} has no columns");
            for column in columns {
                let word = regex::Regex::new(&format!(r"\b{}\b", regex::escape(&column))).unwrap();
                if !word.is_match(&skill) {
                    unnamed.push(format!("{table}.{column}"));
                }
            }
        }
        assert!(
            unnamed.is_empty(),
            "SKILL.md never names these `usage.db` column(s): {unnamed:?}. Query one, or add it to \
             the line `Columns recorded but not queried here`"
        );
    }

    /// Negative control for the test above: the comparison must actually see both
    /// kinds of drift, and the parser must read only its own section. Without this
    /// an always-equal implementation would satisfy the real test.
    #[test]
    fn clear_step_check_sees_a_stale_table_a_missing_table_and_ignores_other_sections() {
        let set = |names: &[&str]| -> std::collections::BTreeSet<String> {
            names.iter().map(|s| s.to_string()).collect()
        };
        // A fixed stand-in for what `open_db` creates, so this control does not move
        // when a table is legitimately added (the real test above is what tracks that).
        let created = set(&["lsp_events", "tool_calls"]);
        // The pre-fix skill text: names a table open_db no longer creates.
        let stale = "### 3. Clear each DB\n```bash\n\
             sqlite3 <db> \"DELETE FROM tool_calls; DELETE FROM lsp_events; DELETE FROM call_edges; VACUUM;\"\n```\n";
        let named = clear_step_tables(stale);
        assert_eq!(named, set(&["call_edges", "lsp_events", "tool_calls"]));
        assert_eq!(
            named.difference(&created).collect::<Vec<_>>(),
            vec![&"call_edges".to_string()]
        );

        // A clear step that forgets a created table.
        let partial = "### 3. Clear each DB\n```bash\nsqlite3 <db> \"DELETE FROM tool_calls; VACUUM;\"\n```\n";
        let named = clear_step_tables(partial);
        assert_eq!(
            created.difference(&named).collect::<Vec<_>>(),
            vec![&"lsp_events".to_string()]
        );

        // A DELETE quoted in a later section is not part of the clear step.
        let other = "### 3. Clear each DB\nDELETE FROM tool_calls; DELETE FROM lsp_events;\n\
             ## Common Mistakes\n- never run DELETE FROM sqlite_master\n";
        assert_eq!(clear_step_tables(other), created);
    }

    #[test]
    fn open_db_adds_tool_use_id_to_a_pre_migration_table() {
        // Build a REAL pre-migration `tool_calls` table by hand — the columns
        // as they stood before this task (matching `open_db`'s base
        // `CREATE TABLE` above), with no `tool_use_id` column and no index —
        // so the probe-then-ALTER path is actually exercised. `tmp()` calls
        // `open_db` first, which bakes every column (including
        // `tool_use_id`) into a fresh `CREATE TABLE IF NOT EXISTS`, so it
        // never reaches the `ALTER TABLE` branch at all.
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join(".codescout").join("usage.db");
        std::fs::create_dir_all(db_path.parent().unwrap()).unwrap();
        {
            let pre = Connection::open(&db_path).unwrap();
            pre.execute_batch(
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
            .unwrap();
        }

        let conn = open_db(dir.path()).unwrap();

        conn.execute("SELECT tool_use_id FROM tool_calls LIMIT 0", [])
            .unwrap();

        let has_index: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master \
                 WHERE type = 'index' AND name = 'idx_tool_calls_tool_use_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            has_index, 1,
            "migration must create idx_tool_calls_tool_use_id"
        );
    }

    #[test]
    fn open_db_adds_deliveries_json_to_a_pre_migration_table() {
        // A REAL pre-migration table, built by hand for the reason
        // `open_db_adds_tool_use_id_to_a_pre_migration_table` gives: `tmp()` bakes
        // every column in through `open_db` first and never reaches the ALTER.
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join(".codescout").join("usage.db");
        std::fs::create_dir_all(db_path.parent().unwrap()).unwrap();
        {
            let pre = Connection::open(&db_path).unwrap();
            pre.execute_batch(
                "CREATE TABLE tool_calls (
                    id         INTEGER PRIMARY KEY AUTOINCREMENT,
                    tool_name  TEXT NOT NULL,
                    called_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%f','now')),
                    latency_ms INTEGER NOT NULL,
                    outcome    TEXT NOT NULL,
                    overflowed INTEGER NOT NULL DEFAULT 0,
                    error_msg  TEXT
                );
                INSERT INTO tool_calls (tool_name, latency_ms, outcome)
                    VALUES ('symbols', 1, 'success');",
            )
            .unwrap();
        }

        let conn = open_db(dir.path()).unwrap();

        // The row that predates the column reads NULL: the second of the two
        // meanings the migration comment gives NULL. `query_row` erroring on a
        // missing column is what makes this also the positive half.
        let old: Option<String> = conn
            .query_row(
                "SELECT deliveries_json FROM tool_calls WHERE tool_name = 'symbols'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(old, None);
    }

    /// `observed_changed` (the OBSERVED half of a `run_command` call's effect, next to the
    /// declared `effect_class`): a real pre-migration table gains the column, the old row
    /// reads NULL, and the three states a new row can hold survive a `write_record`
    /// round-trip as `1`, `0` and NULL. `0` and NULL must stay distinct — "observed no
    /// change" and "observed nothing" are different claims.
    #[test]
    fn open_db_adds_observed_changed_and_it_round_trips_three_states() {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join(".codescout").join("usage.db");
        std::fs::create_dir_all(db_path.parent().unwrap()).unwrap();
        {
            let pre = Connection::open(&db_path).unwrap();
            pre.execute_batch(
                "CREATE TABLE tool_calls (
                    id         INTEGER PRIMARY KEY AUTOINCREMENT,
                    tool_name  TEXT NOT NULL,
                    called_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%f','now')),
                    latency_ms INTEGER NOT NULL,
                    outcome    TEXT NOT NULL,
                    overflowed INTEGER NOT NULL DEFAULT 0,
                    error_msg  TEXT
                );
                INSERT INTO tool_calls (tool_name, latency_ms, outcome)
                    VALUES ('legacy', 1, 'success');",
            )
            .unwrap();
        }

        let conn = open_db(dir.path()).unwrap();

        for (tool, observed) in [
            ("changed", Some(true)),
            ("unchanged", Some(false)),
            ("unobserved", None),
        ] {
            write_record(
                &conn,
                tool,
                1,
                "success",
                false,
                None,
                "unknown",
                None,
                "s",
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                Default::default(),
                None,
                MeasurementLinkage {
                    observed_changed: observed,
                    ..Default::default()
                },
            )
            .unwrap();
        }

        let got: Vec<(String, Option<i64>)> = conn
            .prepare("SELECT tool_name, observed_changed FROM tool_calls ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            got,
            vec![
                ("legacy".to_string(), None),
                ("changed".to_string(), Some(1)),
                ("unchanged".to_string(), Some(0)),
                ("unobserved".to_string(), None),
            ]
        );
    }

    /// `attribution_outcome` and `attribution_ms` (what the red-attribution engine did on a
    /// `run_command` call): a real pre-migration table gains both columns, the old row reads
    /// NULL in both, each of the five outcome values and its time survive a `write_record`
    /// round-trip, and a row with no value stays NULL, which is a different claim from any of
    /// the five ("the engine did not start"). A second `open_db` on the migrated file must
    /// not fail, because the probe-and-`ALTER` runs on every open.
    #[test]
    fn open_db_adds_the_attribution_columns_and_they_round_trip() {
        use crate::usage::attribution_outcome::Outcome;

        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join(".codescout").join("usage.db");
        std::fs::create_dir_all(db_path.parent().unwrap()).unwrap();
        {
            let pre = Connection::open(&db_path).unwrap();
            pre.execute_batch(
                "CREATE TABLE tool_calls (
                    id         INTEGER PRIMARY KEY AUTOINCREMENT,
                    tool_name  TEXT NOT NULL,
                    called_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%f','now')),
                    latency_ms INTEGER NOT NULL,
                    outcome    TEXT NOT NULL,
                    overflowed INTEGER NOT NULL DEFAULT 0,
                    error_msg  TEXT
                );
                INSERT INTO tool_calls (tool_name, latency_ms, outcome)
                    VALUES ('legacy', 1, 'success');",
            )
            .unwrap();
        }

        let conn = open_db(dir.path()).unwrap();

        let written = [
            Some(Outcome::Hinted),
            Some(Outcome::Silent),
            Some(Outcome::TimedOut),
            Some(Outcome::ToolingFailure),
            Some(Outcome::SpawnFailed),
            None,
        ];
        for (i, outcome) in written.iter().enumerate() {
            write_record(
                &conn,
                &format!("row{i}"),
                1,
                "success",
                false,
                None,
                "unknown",
                None,
                "s",
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                Default::default(),
                None,
                MeasurementLinkage {
                    attribution_outcome: outcome.map(Outcome::as_column),
                    attribution_ms: outcome.map(|_| 100 + i as i64),
                    ..Default::default()
                },
            )
            .unwrap();
        }

        let got: Vec<(String, Option<String>, Option<i64>)> = conn
            .prepare(
                "SELECT tool_name, attribution_outcome, attribution_ms FROM tool_calls ORDER BY id",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let s = |v: &str| Some(v.to_string());
        assert_eq!(
            got,
            vec![
                ("legacy".to_string(), None, None),
                ("row0".to_string(), s("hinted"), Some(100)),
                ("row1".to_string(), s("silent"), Some(101)),
                ("row2".to_string(), s("timed_out"), Some(102)),
                ("row3".to_string(), s("tooling_failure"), Some(103)),
                ("row4".to_string(), s("spawn_failed"), Some(104)),
                ("row5".to_string(), None, None),
            ]
        );

        drop(conn);
        open_db(dir.path()).expect("a second open on a migrated file must not fail");
    }
    /// `output_bytes`, `command_exit` and `command_timed_out` (FR-2/FR-3): a real pre-migration
    /// table gains all three, an old row reads NULL in each, written values survive a
    /// `write_record` round-trip, a row with none stays NULL (a different claim from `0`, `0`
    /// and `false`), and a second `open_db` on the migrated file must not fail.
    #[test]
    fn open_db_adds_the_result_fact_columns_and_they_round_trip() {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join(".codescout").join("usage.db");
        std::fs::create_dir_all(db_path.parent().unwrap()).unwrap();
        {
            let pre = Connection::open(&db_path).unwrap();
            pre.execute_batch(
                "CREATE TABLE tool_calls (
                    id         INTEGER PRIMARY KEY AUTOINCREMENT,
                    tool_name  TEXT NOT NULL,
                    called_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%f','now')),
                    latency_ms INTEGER NOT NULL,
                    outcome    TEXT NOT NULL,
                    overflowed INTEGER NOT NULL DEFAULT 0,
                    error_msg  TEXT
                );
                INSERT INTO tool_calls (tool_name, latency_ms, outcome)
                    VALUES ('legacy', 1, 'success');",
            )
            .unwrap();
        }

        let conn = open_db(dir.path()).unwrap();

        let written = [
            // A failed command: non-zero exit, no timeout key.
            ("failed", Some(120), Some(101), None),
            // A timeout: exit 0 is not the claim, the key is.
            ("timed_out", Some(80), Some(0), Some(true)),
            // A command that passed and says it did not time out.
            ("passed", Some(5), Some(0), Some(false)),
            // Another tool: only the size is known.
            ("other", Some(7), None, None),
            // Nothing recorded at all.
            ("none", None, None, None),
        ];
        for (name, bytes, exit, timed_out) in written {
            write_record(
                &conn,
                name,
                1,
                "success",
                false,
                None,
                "unknown",
                None,
                "s",
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                Default::default(),
                None,
                MeasurementLinkage {
                    output_bytes: bytes,
                    command_exit: exit,
                    command_timed_out: timed_out,
                    ..Default::default()
                },
            )
            .unwrap();
        }

        type Row = (String, Option<i64>, Option<i64>, Option<i64>);
        let got: Vec<Row> = conn
            .prepare(
                "SELECT tool_name, output_bytes, command_exit, command_timed_out \
                 FROM tool_calls ORDER BY id",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let row = |n: &str, b, e, t| (n.to_string(), b, e, t);
        assert_eq!(
            got,
            vec![
                row("legacy", None, None, None),
                row("failed", Some(120), Some(101), None),
                row("timed_out", Some(80), Some(0), Some(1)),
                row("passed", Some(5), Some(0), Some(0)),
                row("other", Some(7), None, None),
                row("none", None, None, None),
            ]
        );

        drop(conn);
        open_db(dir.path()).expect("a second open on a migrated file must not fail");
    }
    /// `command_held` (a `run_command` held for acknowledgement): 1 when set, NULL otherwise, and
    /// an old file gains the column without disturbing its rows. NULL is never written as 0.
    #[test]
    fn command_held_round_trips_as_one_or_null() {
        let dir = TempDir::new().unwrap();
        let conn = open_db(dir.path()).unwrap();
        for (name, held) in [("held", Some(true)), ("ran", None)] {
            write_record(
                &conn,
                name,
                1,
                "success",
                false,
                None,
                "unknown",
                None,
                "s",
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                Default::default(),
                None,
                MeasurementLinkage {
                    command_held: held,
                    ..Default::default()
                },
            )
            .unwrap();
        }
        let got: Vec<(String, Option<i64>)> = conn
            .prepare("SELECT tool_name, command_held FROM tool_calls ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            got,
            vec![("held".to_string(), Some(1)), ("ran".to_string(), None)]
        );
    }

    #[test]
    fn called_at_carries_sub_second_precision() {
        // The discriminator is the FORMAT the production INSERT writes, not a value
        // read back from a row this test inserted. Under `datetime('now')` the string
        // is `YYYY-MM-DD HH:MM:SS` with no fractional part, so this reds; under
        // `strftime(…%f…)` it carries `.SSS`.
        let (_dir, conn) = tmp();
        write_record(
            &conn,
            "symbols",
            1,
            "success",
            false,
            None,
            "unknown",
            None,
            "s",
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Default::default(),
            None,
            Default::default(),
        )
        .unwrap();
        let ts: String = conn
            .query_row("SELECT called_at FROM tool_calls", [], |r| r.get(0))
            .unwrap();
        let frac = ts.split('.').nth(1);
        assert_eq!(
            frac.map(str::len),
            Some(3),
            "called_at must carry three fractional-second digits, got {ts:?}. \
             Second-granular timestamps tie constantly at the measured p50 of 20 ms, \
             and `rowid` cannot break the tie correctly because it is completion-ordered too."
        );
    }

    #[test]
    fn two_calls_in_the_same_second_are_orderable() {
        // The failure this guards is a TIE, so the assertion has to be inequality.
        // A read-back of one row is monotone under the bug — it returns a plausible
        // timestamp either way.
        let (_dir, conn) = tmp();
        fn row(conn: &Connection) {
            write_record(
                conn,
                "symbols",
                1,
                "success",
                false,
                None,
                "unknown",
                None,
                "s",
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                Default::default(),
                None,
                Default::default(),
            )
            .unwrap();
        }
        row(&conn);
        std::thread::sleep(std::time::Duration::from_millis(5));
        row(&conn);

        let stamps: Vec<String> = conn
            .prepare("SELECT called_at FROM tool_calls ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap();
        assert_eq!(stamps.len(), 2);
        assert_ne!(
            stamps[0], stamps[1],
            "two calls 5 ms apart collapsed to one timestamp ({stamps:?}), so their \
             relative order is unrecoverable"
        );
        // Lexicographic order must agree with insertion order — the property every
        // window predicate and `recent_errors`' ORDER BY relies on.
        assert!(stamps[0] < stamps[1], "sub-second stamps sort out of order");
    }

    #[test]
    fn the_start_instant_survives_a_slow_call() {
        // `started_at` exists because the start is NOT `called_at - latency_ms`: the
        // INSERT trails the tool body by an unmeasured `open_db`. Here the start is
        // supplied long before the write, which is the shape a slow `run_command`
        // produces (p95 43 s), and the row must preserve the ordering.
        let (_dir, conn) = tmp();
        let started = "2020-01-01 00:00:00.000";
        write_record(
            &conn,
            "run_command",
            43_055,
            "success",
            false,
            None,
            "unknown",
            None,
            "s",
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(started),
            None,
            Default::default(),
            None,
            Default::default(),
        )
        .unwrap();
        let (start, done): (Option<String>, String) = conn
            .query_row("SELECT started_at, called_at FROM tool_calls", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(start.as_deref(), Some(started));
        assert!(
            start.unwrap() < done,
            "the recorded start must precede the recorded completion"
        );
    }

    #[test]
    fn two_principals_in_one_session_are_distinguishable() {
        // The filed defect is that a subagent's calls are indistinguishable from its
        // parent's. One session id, two agent ids, and the pair must separate them —
        // asserting only that `agent_id` round-trips would be monotone under a schema
        // that stored it and a consumer that could not group by it.
        let (_dir, conn) = tmp();
        for agent in [Some("a-parent-child-1"), Some("a-parent-child-2"), None] {
            write_record(
                &conn,
                "symbols",
                1,
                "success",
                false,
                None,
                "unknown",
                None,
                "one-session",
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                agent,
                Default::default(),
                None,
                Default::default(),
            )
            .unwrap();
        }
        let distinct: i64 = conn
            .query_row(
                "SELECT COUNT(DISTINCT agent_id) FROM tool_calls WHERE session_id = 'one-session'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            distinct, 2,
            "two stamped principals under one session must be separable"
        );
        let unstamped: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tool_calls WHERE agent_id IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            unstamped, 1,
            "an unstamped call must record NULL, not a fabricated agent id"
        );
    }

    #[test]
    fn open_db_migrates_principal_and_start_columns() {
        // A row written before the migration must survive it and read NULL — NULL here
        // means "recorded before the column existed", which is honestly different from
        // "no agent id was asserted". Same idiom as the traceability/friction migrations.
        let dir = TempDir::new().unwrap();
        let conn = open_db(dir.path()).unwrap();
        conn.execute(
            "INSERT INTO tool_calls (tool_name, latency_ms, outcome, session_id)
             VALUES ('legacy', 10, 'success', 'old-session')",
            [],
        )
        .unwrap();
        let (agent, started): (Option<String>, Option<String>) = conn
            .query_row("SELECT agent_id, started_at FROM tool_calls", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert!(agent.is_none(), "pre-migration agent_id must read NULL");
        assert!(started.is_none(), "pre-migration started_at must read NULL");
    }
    #[test]
    fn agent_id_null_is_partitioned_by_started_at() {
        // `agent_id` NULL means both "recorded before the column existed" and "no agent id
        // asserted" (a stamped client's parent, or an unstamped client). The two are
        // separable ONLY through `started_at`: the migration adds both columns together and
        // the recorder stamps `started_at` on every write. This pins that dependency, so a
        // backfill of `started_at` for old rows — which would silently merge the eras —
        // turns this red instead of corrupting every "fraction from subagents" figure.
        // Pairing both directions keeps it from being monotone under "started_at is always
        // NULL" (the first assertion) or "always set" (the second).
        let dir = TempDir::new().unwrap();
        let conn = open_db(dir.path()).unwrap();
        conn.execute(
            "INSERT INTO tool_calls (tool_name, latency_ms, outcome, session_id)
         VALUES ('legacy', 10, 'success', 'old-session')",
            [],
        )
        .unwrap();
        // A main-session write exactly as `UsageRecorder::write_content` makes it:
        // `started_at` present, `agent_id` absent.
        let started = now_timestamp();
        write_record(
            &conn,
            "symbols",
            1,
            "success",
            false,
            None,
            "unknown",
            None,
            "main-session",
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(started.as_str()),
            None,
            Default::default(),
            None,
            Default::default(),
        )
        .unwrap();
        let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(
            count("SELECT COUNT(*) FROM tool_calls WHERE agent_id IS NULL"),
            2,
            "both the legacy row and the main-session row read NULL on agent_id alone — \
         the ambiguity this test documents"
        );
        assert_eq!(
            count(
                "SELECT COUNT(*) FROM tool_calls
             WHERE agent_id IS NULL AND started_at IS NULL AND tool_name = 'legacy'"
            ),
            1,
            "`started_at IS NULL` must select exactly the pre-migration row"
        );
        assert_eq!(
            count(
                "SELECT COUNT(*) FROM tool_calls
             WHERE agent_id IS NULL AND started_at IS NOT NULL AND tool_name = 'symbols'"
            ),
            1,
            "`started_at IS NOT NULL` must select exactly the post-migration, no-agent row"
        );
    }

    #[test]
    fn now_timestamp_matches_the_shape_sqlite_writes() {
        // These two land in the same row and are compared against each other, so a
        // format drift between them is a silent ordering bug rather than an error.
        // Compares SHAPE, not value: the two clocks are read microseconds apart.
        let (_dir, conn) = tmp();
        let sqlite: String = conn
            .query_row("SELECT strftime('%Y-%m-%d %H:%M:%f','now')", [], |r| {
                r.get(0)
            })
            .unwrap();
        let ours = now_timestamp();
        let shape = |s: &str| {
            s.chars()
                .map(|c| if c.is_ascii_digit() { 'd' } else { c })
                .collect::<String>()
        };
        assert_eq!(
            shape(&ours),
            shape(&sqlite),
            "now_timestamp() must match SQLite's strftime shape exactly; \
             ours={ours:?} sqlite={sqlite:?}"
        );
    }

    #[test]
    fn write_record_roundtrip() {
        let (_dir, conn) = tmp();
        write_record(
            &conn,
            "symbols",
            42,
            "success",
            false,
            None,
            "unknown",
            None,
            "test-session",
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Default::default(),
            None,
            Default::default(),
        )
        .unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM tool_calls", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn write_record_stores_all_fields() {
        let (_dir, conn) = tmp();
        write_record(
            &conn,
            "semantic_search",
            150,
            "recoverable_error",
            false,
            Some("path not found"),
            "unknown",
            None,
            "test-session",
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Default::default(),
            None,
            Default::default(),
        )
        .unwrap();
        let (name, latency, outcome, overflowed, msg): (String, i64, String, i64, Option<String>) =
            conn.query_row(
                "SELECT tool_name, latency_ms, outcome, overflowed, error_msg FROM tool_calls",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(name, "semantic_search");
        assert_eq!(latency, 150);
        assert_eq!(outcome, "recoverable_error");
        assert_eq!(overflowed, 0);
        assert_eq!(msg.as_deref(), Some("path not found"));
    }

    #[test]
    fn write_record_overflow_flag() {
        let (_dir, conn) = tmp();
        write_record(
            &conn,
            "references",
            80,
            "success",
            true,
            None,
            "unknown",
            None,
            "test-session",
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Default::default(),
            None,
            Default::default(),
        )
        .unwrap();
        let overflowed: i64 = conn
            .query_row("SELECT overflowed FROM tool_calls", [], |r| r.get(0))
            .unwrap();
        assert_eq!(overflowed, 1);
    }

    #[test]
    fn retention_prunes_old_rows() {
        let (_dir, conn) = tmp();
        // Insert a row with a timestamp 31 days ago
        conn.execute(
            "INSERT INTO tool_calls (tool_name, called_at, latency_ms, outcome, overflowed)
             VALUES ('old_tool', datetime('now', '-31 days'), 10, 'success', 0)",
            [],
        )
        .unwrap();
        let before: i64 = conn
            .query_row("SELECT COUNT(*) FROM tool_calls", [], |r| r.get(0))
            .unwrap();
        assert_eq!(before, 1);

        // Next write triggers pruning
        write_record(
            &conn,
            "new_tool",
            5,
            "success",
            false,
            None,
            "unknown",
            None,
            "test-session",
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Default::default(),
            None,
            Default::default(),
        )
        .unwrap();
        let after: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tool_calls WHERE tool_name = 'old_tool'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(after, 0);
    }
    /// One row through [`insert_record`], the statement the door writes with.
    fn insert_one_row(conn: &Connection, tool: &str) {
        insert_record(
            conn,
            tool,
            1,
            "success",
            false,
            None,
            "unknown",
            None,
            "s",
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Default::default(),
            None,
            Default::default(),
        )
        .unwrap();
    }

    fn count_tool(conn: &Connection, tool: &str) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM tool_calls WHERE tool_name = ?1",
            [tool],
            |r| r.get(0),
        )
        .unwrap()
    }

    /// The door's connection runs no schema work. A database the server made, then stripped of
    /// its newest column (`client_name`, which has no index), of an index the heavy open creates
    /// and of the `lsp_events` table, stays stripped: a heavy `open_db` adds all three back, and
    /// `sqlite_master` is the same before and after the door's open.
    #[test]
    fn the_door_connection_is_lean() {
        let dir = TempDir::new().unwrap();
        let heavy = open_db(dir.path()).unwrap();
        heavy
            .execute_batch(
                "ALTER TABLE tool_calls DROP COLUMN client_name;
                 DROP INDEX idx_tool_calls_called_at;
                 DROP TABLE lsp_events;",
            )
            .unwrap();
        let schema = |conn: &Connection| -> Vec<(String, String, Option<String>)> {
            let mut stmt = conn
                .prepare("SELECT type, name, sql FROM sqlite_master ORDER BY type, name")
                .unwrap();
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap()
                .map(|r| r.unwrap())
                .collect()
        };
        let before = schema(&heavy);
        drop(heavy);

        let conn = open_db_door(dir.path()).unwrap();
        assert_eq!(schema(&conn), before, "the door's open changed the schema");
        let synchronous: i64 = conn
            .query_row("PRAGMA synchronous", [], |r| r.get(0))
            .unwrap();
        assert_eq!(synchronous, 0, "synchronous = OFF");
        let busy: i64 = conn
            .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
            .unwrap();
        assert_eq!(busy, 250, "busy timeout in milliseconds");
        assert!(
            conn.prepare("SELECT client_name FROM tool_calls LIMIT 0")
                .is_err(),
            "the door added a column: it migrated"
        );
        let index: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'idx_tool_calls_called_at'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(index, 0, "the door created an index: it migrated");
    }

    /// The door never auto-checkpoints, neither at close nor when the log grows: SQLite's automatic
    /// checkpoint (every 1000 pages by default) would run under the connection's `synchronous`
    /// setting, which is `OFF` for a new log. The control: a connection from the heavy `open_db`
    /// has the default. (The door's one explicit checkpoint past 4 MiB is a separate call.)
    #[test]
    fn the_door_connection_never_auto_checkpoints() {
        let (dir, heavy) = tmp();
        let default: i64 = heavy
            .query_row("PRAGMA wal_autocheckpoint", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            default, 1000,
            "control: the server's connection checkpoints"
        );

        let door = open_db_door(dir.path()).unwrap();
        let door_value: i64 = door
            .query_row("PRAGMA wal_autocheckpoint", [], |r| r.get(0))
            .unwrap();
        assert_eq!(door_value, 0, "the door's connection must not checkpoint");
    }

    /// The door's open never creates the database file or its directory (the caller checks that
    /// the file exists, and a file removed after that check must not come back as an empty one).
    #[test]
    fn the_door_open_never_creates_the_file() {
        let dir = TempDir::new().unwrap();
        // No `.codescout/` at all.
        assert!(open_db_door(dir.path()).is_err());
        assert!(
            !dir.path().join(".codescout").exists(),
            "the door created the directory"
        );
        // A `.codescout/` with no database.
        std::fs::create_dir(dir.path().join(".codescout")).unwrap();
        assert!(open_db_door(dir.path()).is_err());
        assert!(
            !dir.path().join(".codescout").join("usage.db").exists(),
            "the door created the database"
        );
    }

    fn wal_len(dir: &TempDir) -> u64 {
        std::fs::metadata(dir.path().join(".codescout").join("usage.db-wal"))
            .map(|m| m.len())
            .unwrap_or(0)
    }

    /// A database made by `open_db` and a door connection to it, with door rows written until the
    /// log is larger than `over_bytes`. Returns the directory, the connection and the row count.
    fn door_with_a_log_over(over_bytes: u64) -> (TempDir, Connection, i64) {
        let dir = TempDir::new().unwrap();
        drop(open_db(dir.path()).unwrap());
        let door = open_db_door(dir.path()).unwrap();
        let mut rows = 0;
        while wal_len(&dir) <= over_bytes {
            insert_one_row(&door, "door_tool");
            rows += 1;
            assert!(rows < 200, "the log never passed {over_bytes} bytes");
        }
        (dir, door, rows)
    }

    fn wal_path(dir: &TempDir) -> std::path::PathBuf {
        dir.path().join(".codescout").join("usage.db-wal")
    }

    /// Past the limit the door's connection checkpoints and truncates the log, and no row is lost;
    /// under the limit it does nothing.
    #[test]
    fn a_wal_past_the_limit_is_checkpointed_and_truncated() {
        let (dir, door, rows) = door_with_a_log_over(8 * 1024);
        let before = wal_len(&dir);

        // Control: a limit above the log leaves it alone.
        assert!(!door_checkpoint_if_wal_large(
            &door,
            &wal_path(&dir),
            before + 1
        ));
        assert_eq!(wal_len(&dir), before, "the log changed under the limit");

        assert!(door_checkpoint_if_wal_large(
            &door,
            &wal_path(&dir),
            8 * 1024
        ));
        assert_eq!(wal_len(&dir), 0, "the log was not truncated");
        let other = Connection::open(dir.path().join(".codescout").join("usage.db")).unwrap();
        assert_eq!(count_tool(&other, "door_tool"), rows, "a row was lost");
    }

    /// The checkpoint runs under `synchronous = FULL`: under `OFF` it would sync neither the log
    /// nor the database.
    /// Limit: it reads the pragma after the call, so it shows the connection ends on FULL but
    /// cannot see the order of the two statements (that the pragma ran before the checkpoint).
    #[test]
    fn the_checkpoint_runs_with_full_sync() {
        let (dir, door, _rows) = door_with_a_log_over(8 * 1024);
        let off: i64 = door
            .query_row("PRAGMA synchronous", [], |r| r.get(0))
            .unwrap();
        assert_eq!(off, 0, "precondition: the door's connection is OFF");
        assert!(door_checkpoint_if_wal_large(
            &door,
            &wal_path(&dir),
            8 * 1024
        ));
        let full: i64 = door
            .query_row("PRAGMA synchronous", [], |r| r.get(0))
            .unwrap();
        assert_eq!(full, 2, "synchronous = FULL while checkpointing");
    }

    /// A checkpoint that cannot finish (a reader holds a snapshot, then a writer holds the lock)
    /// is not an error: the function returns within the busy timeout, and the rows stay readable.
    #[test]
    fn a_checkpoint_that_cannot_finish_is_not_an_error_and_is_bounded() {
        let (dir, door, rows) = door_with_a_log_over(8 * 1024);
        let path = dir.path().join(".codescout").join("usage.db");
        let other = Connection::open(&path).unwrap();

        // A reader: its snapshot keeps the log in use.
        other
            .execute_batch("BEGIN; SELECT COUNT(*) FROM tool_calls;")
            .unwrap();
        let started = std::time::Instant::now();
        let finished = door_checkpoint_if_wal_large(&door, &wal_path(&dir), 8 * 1024);
        assert!(started.elapsed() < std::time::Duration::from_millis(1500));
        assert!(!finished, "a checkpoint cannot finish under a reader");
        other.execute_batch("ROLLBACK;").unwrap();

        // A writer: the truncating checkpoint needs the write lock.
        other.execute_batch("BEGIN IMMEDIATE;").unwrap();
        let started = std::time::Instant::now();
        let finished = door_checkpoint_if_wal_large(&door, &wal_path(&dir), 8 * 1024);
        assert!(started.elapsed() < std::time::Duration::from_millis(1500));
        assert!(!finished, "a checkpoint cannot finish under a writer");
        other.execute_batch("ROLLBACK;").unwrap();

        assert_eq!(count_tool(&other, "door_tool"), rows, "a row is unreadable");
    }

    /// A checkpoint that finds a reader in its way gives up at once instead of waiting the
    /// connection's 250 ms with the write lock held: it returns `false` in well under that, the
    /// rows stay readable, and another connection that never waits (`busy_timeout(0)`) can write
    /// right after. The log is over the limit, so the checkpoint really runs, and the reader
    /// holds a snapshot from before the first door row, so it really cannot finish.
    /// Limit: it cannot observe a writer that arrives during the checkpoint, only that the
    /// call is short and leaves no lock behind.
    #[test]
    fn a_checkpoint_under_a_reader_does_not_wait() {
        let dir = TempDir::new().unwrap();
        drop(open_db(dir.path()).unwrap());
        let path = dir.path().join(".codescout").join("usage.db");
        let reader = Connection::open(&path).unwrap();
        reader
            .execute_batch("BEGIN; SELECT COUNT(*) FROM tool_calls;")
            .unwrap();
        let door = open_db_door(dir.path()).unwrap();
        let mut rows = 0;
        while wal_len(&dir) <= 8 * 1024 {
            insert_one_row(&door, "door_tool");
            rows += 1;
            assert!(rows < 200, "the log never passed 8 KiB");
        }

        // A 5 s busy timeout makes a checkpoint that waits take about 5 s, so the 2 s bound tells
        // waiting from giving up at once and holds under CPU load, where a bound of 100 ms flaked.
        door.busy_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        let started = std::time::Instant::now();
        let finished = door_checkpoint_if_wal_large(&door, &wal_path(&dir), 8 * 1024);
        let elapsed = started.elapsed();
        assert!(!finished, "a checkpoint cannot finish under a reader");
        assert!(
            elapsed < std::time::Duration::from_secs(2),
            "the checkpoint waited {elapsed:?} for the reader"
        );

        let writer = Connection::open(&path).unwrap();
        writer
            .busy_timeout(std::time::Duration::from_millis(0))
            .unwrap();
        insert_one_row(&writer, "second_writer");
        reader.execute_batch("ROLLBACK;").unwrap();
        assert_eq!(
            count_tool(&writer, "door_tool"),
            rows,
            "a row is unreadable"
        );
        assert_eq!(count_tool(&writer, "second_writer"), 1);
    }

    /// A writer that holds the lock makes the checkpoint give up at once as well.
    #[test]
    fn a_checkpoint_under_a_writer_does_not_wait() {
        let (dir, door, _rows) = door_with_a_log_over(8 * 1024);
        let other = Connection::open(dir.path().join(".codescout").join("usage.db")).unwrap();
        other.execute_batch("BEGIN IMMEDIATE;").unwrap();
        // As in the reader test: a waiting checkpoint takes about 5 s, one that gives up under 2 s.
        door.busy_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        let started = std::time::Instant::now();
        let finished = door_checkpoint_if_wal_large(&door, &wal_path(&dir), 8 * 1024);
        let elapsed = started.elapsed();
        other.execute_batch("ROLLBACK;").unwrap();
        assert!(!finished, "a checkpoint cannot finish under a writer");
        assert!(
            elapsed < std::time::Duration::from_secs(2),
            "the checkpoint waited {elapsed:?} for the writer"
        );
    }

    /// A database that is not in WAL mode has no log to checkpoint: `PRAGMA wal_checkpoint`
    /// answers `busy = 0` with `log = -1`, which is not a finished checkpoint. A stray file at the
    /// log path gets the function past the size test, so the pragma really runs.
    #[test]
    fn a_database_without_a_log_mode_is_not_a_finished_checkpoint() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("rollback.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE t (a INTEGER); INSERT INTO t VALUES (1);")
            .unwrap();
        let mode: String = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "delete", "precondition: not in WAL mode");
        let stray = dir.path().join("rollback.db-wal");
        std::fs::write(&stray, vec![0u8; 64]).unwrap();
        assert!(!door_checkpoint_if_wal_large(&conn, &stray, 0));
    }

    fn synchronous(conn: &Connection) -> i64 {
        conn.query_row("PRAGMA synchronous", [], |r| r.get(0))
            .unwrap()
    }

    /// The door syncs a restarted log header whenever a log with content exists (`NORMAL` is 1) and
    /// writes without sync (`OFF` is 0) only into a new or empty log. The first open here has no
    /// log; its row makes one; the next open finds it. An emptied log is a new log again.
    #[test]
    fn the_door_connection_uses_normal_sync_over_a_live_log() {
        let dir = TempDir::new().unwrap();
        drop(open_db(dir.path()).unwrap());
        assert_eq!(
            wal_len(&dir),
            0,
            "precondition: no log after the heavy close"
        );

        let first = open_db_door(dir.path()).unwrap();
        assert_eq!(synchronous(&first), 0, "no log: OFF");
        insert_one_row(&first, "door_tool");
        assert!(wal_len(&dir) > 0, "precondition: the row made a log");

        let second = open_db_door(dir.path()).unwrap();
        assert_eq!(synchronous(&second), 1, "a log with frames: NORMAL");
        drop(second);
        drop(first);
        assert!(wal_len(&dir) > 0, "the door left the log");

        std::fs::write(wal_path(&dir), b"").unwrap();
        let third = open_db_door(dir.path()).unwrap();
        assert_eq!(synchronous(&third), 0, "an empty log: OFF");
    }

    /// No log file means nothing to checkpoint: `false`, no error.
    #[test]
    fn a_missing_log_is_not_checkpointed() {
        let dir = TempDir::new().unwrap();
        let conn = open_db(dir.path()).unwrap();
        assert!(!door_checkpoint_if_wal_large(
            &conn,
            &dir.path().join("no-such-file-wal"),
            0
        ));
    }

    /// Nothing else has the database open, so a connection that checkpointed on close would
    /// fold the log into `usage.db` and delete `usage.db-wal`. The door leaves it.
    #[test]
    fn the_door_connection_does_not_checkpoint_on_close() {
        let dir = TempDir::new().unwrap();
        drop(open_db(dir.path()).unwrap());
        let conn = open_db_door(dir.path()).unwrap();
        insert_one_row(&conn, "door_tool");
        drop(conn);
        let wal = dir.path().join(".codescout").join("usage.db-wal");
        let len = std::fs::metadata(&wal).map(|m| m.len()).unwrap_or(0);
        assert!(len > 0, "{} is missing or empty", wal.display());
    }

    /// The door repairs a file for one reason only: SQLite said the INSERT names a column the table
    /// lacks. The test makes that error with the real database, and three that must not repair.
    // mutation: match on `locked`, or on every `SQL logic error`, or on any error.
    #[test]
    fn only_a_missing_column_is_an_old_schema_error() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE t (a INTEGER);").unwrap();
        let missing = anyhow::Error::from(
            conn.execute("INSERT INTO t (a, b) VALUES (1, 2)", [])
                .unwrap_err(),
        );
        assert!(is_old_schema_error(&missing), "{missing:#}");
        // As the door's `?` chain holds it: the same error under a context line.
        let wrapped = missing.context("the usage row was not written");
        assert!(is_old_schema_error(&wrapped), "{wrapped:#}");
        // A missing table is also `SQL logic error`: a repair would not cure the INSERT's column.
        let no_table = anyhow::Error::from(
            conn.execute("INSERT INTO nope (a) VALUES (1)", [])
                .unwrap_err(),
        );
        assert!(!is_old_schema_error(&no_table), "{no_table:#}");
        let locked = anyhow::anyhow!("database is locked: Error code 5: database is locked");
        assert!(!is_old_schema_error(&locked));
        assert!(!is_old_schema_error(&anyhow::anyhow!("disk I/O error")));
    }

    /// `insert_record` (and so the door) leaves a row older than the retention window alone;
    /// `write_record` deletes it. The second half is the control: without it this test would
    /// pass on a sweep that never runs.
    #[test]
    fn the_door_insert_does_not_sweep() {
        let (dir, heavy) = tmp();
        heavy
            .execute(
                "INSERT INTO tool_calls (tool_name, called_at, latency_ms, outcome, overflowed)
                 VALUES ('old_tool', datetime('now', '-40 days'), 10, 'success', 0)",
                [],
            )
            .unwrap();

        let door = open_db_door(dir.path()).unwrap();
        insert_one_row(&door, "door_tool");
        assert_eq!(count_tool(&door, "door_tool"), 1);
        assert_eq!(count_tool(&door, "old_tool"), 1, "the door swept");

        write_one_row(&heavy, "server_tool");
        assert_eq!(
            count_tool(&heavy, "old_tool"),
            0,
            "control: write_record sweeps"
        );
    }

    #[test]
    /// Regression for
    /// docs/issues/archive/2026-08-20-pika-observations-orphaned-by-the-retention-sweep.md:
    /// `pika_observations` declares `ON DELETE CASCADE` but usage.db never enables
    /// `PRAGMA foreign_keys`, so the sweep used to delete a referenced parent and leave
    /// the observation pointing at a row that no longer exists. The sweep must now skip
    /// a `tool_calls` row that a `pika_observations` row still points at.
    fn retention_spares_a_row_referenced_by_a_pika_observation() {
        let (_dir, conn) = tmp();
        // Shape the plugin's table exactly as its own bootstrap SQL does — codescout
        // does not own this DDL, it only has to detect the table by name.
        conn.execute_batch(
            "CREATE TABLE pika_observations (
                 id            INTEGER PRIMARY KEY AUTOINCREMENT,
                 tool_call_id  INTEGER REFERENCES tool_calls(id) ON DELETE CASCADE,
                 kind          TEXT,
                 severity      TEXT
             );",
        )
        .unwrap();

        conn.execute(
            "INSERT INTO tool_calls (tool_name, called_at, latency_ms, outcome, overflowed)
             VALUES ('observed_tool', datetime('now', '-31 days'), 10, 'success', 0)",
            [],
        )
        .unwrap();
        let observed_id: i64 = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO pika_observations (tool_call_id, kind, severity) VALUES (?1, 'tool_bug', 'low')",
            params![observed_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tool_calls (tool_name, called_at, latency_ms, outcome, overflowed)
             VALUES ('unobserved_tool', datetime('now', '-31 days'), 10, 'success', 0)",
            [],
        )
        .unwrap();

        // Next write triggers the sweep.
        write_record(
            &conn,
            "new_tool",
            5,
            "success",
            false,
            None,
            "unknown",
            None,
            "test-session",
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Default::default(),
            None,
            Default::default(),
        )
        .unwrap();

        let observed_survives: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tool_calls WHERE tool_name = 'observed_tool'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            observed_survives, 1,
            "a row a pika_observations row still points at must survive the sweep"
        );

        let unobserved_pruned: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tool_calls WHERE tool_name = 'unobserved_tool'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            unobserved_pruned, 0,
            "an equally old row with no observation must still be pruned normally"
        );

        let orphaned_observations: i64 = conn
            .query_row("SELECT COUNT(*) FROM pika_observations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            orphaned_observations, 1,
            "the observation itself is untouched — codescout only spares its parent"
        );
    }

    fn insert_call(conn: &Connection, tool: &str, latency: i64, outcome: &str, overflowed: bool) {
        conn.execute(
            "INSERT INTO tool_calls (tool_name, called_at, latency_ms, outcome, overflowed)
             VALUES (?1, datetime('now'), ?2, ?3, ?4)",
            params![tool, latency, outcome, overflowed as i64],
        )
        .unwrap();
    }

    #[test]
    fn query_stats_empty_db() {
        let (_dir, conn) = tmp();
        let stats = query_stats(&conn, "30d").unwrap();
        assert_eq!(stats.total_calls, 0);
        assert!(stats.by_tool.is_empty());
    }

    #[test]
    fn query_stats_counts_correctly() {
        let (_dir, conn) = tmp();
        insert_call(&conn, "symbols", 100, "success", false);
        insert_call(&conn, "symbols", 200, "success", false);
        insert_call(&conn, "symbols", 300, "error", false);
        insert_call(&conn, "semantic_search", 500, "success", true);

        let stats = query_stats(&conn, "30d").unwrap();
        assert_eq!(stats.total_calls, 4);
        assert_eq!(stats.by_tool.len(), 2);

        // symbols should be first (3 calls > 1)
        let fs = &stats.by_tool[0];
        assert_eq!(fs.tool, "symbols");
        assert_eq!(fs.calls, 3);
        assert_eq!(fs.errors, 1);
        assert_eq!(fs.overflows, 0);

        let ss = &stats.by_tool[1];
        assert_eq!(ss.tool, "semantic_search");
        assert_eq!(ss.overflows, 1);
    }
    #[test]
    fn query_stats_keeps_door_rows_apart() {
        let (_dir, conn) = tmp();
        insert_call(&conn, "doc", 100, "success", false);
        insert_call(&conn, "call:doc", 5, "success", false);

        let stats = query_stats(&conn, "30d").unwrap();
        assert_eq!(stats.by_tool.len(), 1, "only the MCP tool is in by_tool");
        let doc = &stats.by_tool[0];
        assert_eq!(doc.tool, "doc");
        assert_eq!(doc.calls, 1);
        assert_eq!(
            doc.p50_ms, 100,
            "the door's 5 ms row must not move doc's p50"
        );
        assert_eq!(stats.door.len(), 1, "the door row is listed apart");
        assert_eq!(stats.door[0].tool, "call:doc");
        assert_eq!(stats.door[0].p50_ms, 5);
    }

    // mutation: make `query_stats` split door rows by the exact name `call:doc` instead of the prefix.
    #[test]
    fn query_stats_keeps_box_and_py_rows_apart() {
        let (_dir, conn) = tmp();
        insert_call(&conn, "doc", 100, "success", false);
        insert_call(&conn, "call:box", 30, "error", false);
        insert_call(&conn, "call:py", 40, "success", false);

        let stats = query_stats(&conn, "30d").unwrap();
        assert_eq!(stats.by_tool.len(), 1, "only the MCP tool is in by_tool");
        assert_eq!(stats.by_tool[0].tool, "doc");
        assert_eq!(stats.total_calls, 1, "box and py rows are not MCP calls");
        assert_eq!(stats.door_calls, 2);
        let names: Vec<&str> = stats.door.iter().map(|t| t.tool.as_str()).collect();
        assert!(
            names.contains(&"call:box") && names.contains(&"call:py"),
            "{names:?}"
        );
    }

    // mutation: leave `native:` rows in the MCP partition of `query_stats`.
    #[test]
    fn query_stats_keeps_native_rows_apart() {
        let (_dir, conn) = tmp();
        insert_call(&conn, "read_file", 100, "success", false);
        insert_call(&conn, "native:Read", 30, "success", false);
        insert_call(&conn, "native:Edit", 40, "success", false);

        let stats = query_stats(&conn, "30d").unwrap();
        assert_eq!(stats.total_calls, 1, "native rows are not MCP calls");
        assert_eq!(stats.by_tool.len(), 1);
        assert_eq!(stats.by_tool[0].tool, "read_file");
        assert_eq!(
            stats.door_calls, 2,
            "counted with the rows recorded outside the server"
        );
        let names: Vec<&str> = stats.door.iter().map(|t| t.tool.as_str()).collect();
        assert!(
            names.contains(&"native:Read") && names.contains(&"native:Edit"),
            "{names:?}"
        );
    }

    /// `total_calls` is the headline number a reader sets beside "MCP calls only". A door row
    /// in it makes the label false for the figure beside it (bug
    /// 2026-11-19-recorder-scope-says-mcp-calls-only-beside-totals-that-include-door-rows).
    #[test]
    fn query_stats_totals_count_mcp_calls_only() {
        let (_dir, conn) = tmp();
        insert_call(&conn, "symbols", 10, "success", false);
        insert_call(&conn, "symbols", 20, "success", false);
        insert_call(&conn, "call:doc", 5, "error", false);
        insert_call(&conn, "call:doc", 7, "success", false);
        insert_call(&conn, "call:librarian", 9, "success", true);

        let stats = query_stats(&conn, "30d").unwrap();
        assert_eq!(
            stats.total_calls, 2,
            "two MCP calls; door rows are not in the total"
        );
        assert_eq!(stats.by_tool.len(), 1);
        assert_eq!(
            stats.door_calls, 3,
            "three door calls, counted on their own"
        );
        assert_eq!(stats.door.len(), 2);
        let door_doc = stats.door.iter().find(|t| t.tool == "call:doc").unwrap();
        assert_eq!(door_doc.calls, 2);
        assert_eq!(door_doc.errors, 1);
        assert!((door_doc.error_rate_pct - 50.0).abs() < f64::EPSILON);
        let door_lib = stats
            .door
            .iter()
            .find(|t| t.tool == "call:librarian")
            .unwrap();
        assert_eq!(door_lib.overflows, 1);
    }

    /// A database with door rows only has no MCP calls: the headline is 0, not the door's count.
    #[test]
    fn query_stats_with_door_rows_only_has_a_zero_mcp_total() {
        let (_dir, conn) = tmp();
        insert_call(&conn, "call:doc", 5, "success", false);

        let stats = query_stats(&conn, "30d").unwrap();
        assert_eq!(stats.total_calls, 0);
        assert!(stats.by_tool.is_empty());
        assert_eq!(stats.door_calls, 1);
    }

    #[test]
    fn query_stats_percentiles() {
        let (_dir, conn) = tmp();
        // Insert 10 calls with known latencies 10..100ms
        for i in 1..=10 {
            insert_call(&conn, "symbols", i * 10, "success", false);
        }
        let stats = query_stats(&conn, "30d").unwrap();
        let fs = &stats.by_tool[0];
        // p50 = 50ms (5th of 10, 0-indexed offset 5)
        assert_eq!(fs.p50_ms, 50);
        // p99 = ~100ms (last item)
        assert_eq!(fs.p99_ms, 100);
    }

    #[test]
    fn query_stats_window_excludes_old_rows() {
        let (_dir, conn) = tmp();
        // Insert a row 2 days ago
        conn.execute(
            "INSERT INTO tool_calls (tool_name, called_at, latency_ms, outcome, overflowed)
             VALUES ('old_tool', datetime('now', '-2 days'), 50, 'success', 0)",
            [],
        )
        .unwrap();
        insert_call(&conn, "new_tool", 10, "success", false);

        let stats_1h = query_stats(&conn, "1h").unwrap();
        // Only new_tool (inserted now) should appear in 1h window
        assert_eq!(stats_1h.total_calls, 1);
        assert_eq!(stats_1h.by_tool[0].tool, "new_tool");
    }

    #[test]
    fn recent_errors_returns_latest_errors() {
        let (_dir, conn) = tmp();
        write_record(
            &conn,
            "symbols",
            50,
            "success",
            false,
            None,
            "unknown",
            None,
            "test-session",
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Default::default(),
            None,
            Default::default(),
        )
        .unwrap();
        write_record(
            &conn,
            "semantic_search",
            100,
            "error",
            false,
            Some("index missing"),
            "unknown",
            None,
            "test-session",
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Default::default(),
            None,
            Default::default(),
        )
        .unwrap();
        write_record(
            &conn,
            "references",
            30,
            "recoverable_error",
            false,
            Some("path not found"),
            "unknown",
            None,
            "test-session",
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Default::default(),
            None,
            Default::default(),
        )
        .unwrap();

        let errors = recent_errors(&conn, 10).unwrap();
        assert_eq!(errors.len(), 2);
        // Most recent first
        assert_eq!(errors[0].tool, "references");
        assert_eq!(errors[1].tool, "semantic_search");
    }

    #[test]
    fn recent_errors_respects_limit() {
        let (_dir, conn) = tmp();
        for i in 0..5 {
            write_record(
                &conn,
                &format!("tool_{}", i),
                10,
                "error",
                false,
                Some("fail"),
                "unknown",
                None,
                "test-session",
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                Default::default(),
                None,
                Default::default(),
            )
            .unwrap();
        }
        let errors = recent_errors(&conn, 3).unwrap();
        assert_eq!(errors.len(), 3);
    }

    #[test]
    fn write_lsp_event_returns_rowid() {
        let (_dir, conn) = tmp();
        let rowid = write_lsp_event(&conn, "rust", "new_session", 820).unwrap();
        assert!(rowid > 0);
    }

    #[test]
    fn write_lsp_failure_records_failed_outcome() {
        let (_dir, conn) = tmp();
        let rowid = write_lsp_failure(
            &conn,
            "kotlin",
            "new_session",
            813,
            "LSP server disconnected",
        )
        .unwrap();
        assert!(rowid > 0);
        let (outcome, error): (String, Option<String>) = conn
            .query_row(
                "SELECT outcome, error FROM lsp_events WHERE id = ?",
                [rowid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(outcome, "failed");
        assert_eq!(error.as_deref(), Some("LSP server disconnected"));
    }
    /// A deterministic start failure (`jdtls` under a JDK it cannot read) is retried by every
    /// activation, because the circuit breaker lives in one process. The history must therefore
    /// count failed starts of ONE language since its latest success, and say how old the newest is.
    #[test]
    fn lsp_start_history_counts_failed_starts_since_the_last_success() {
        let (_dir, conn) = tmp();
        let empty = lsp_start_history(&conn, "java").unwrap();
        assert_eq!(
            empty,
            LspStartHistory {
                consecutive_failures: 0,
                last_failure_age_secs: None,
                failures: vec![]
            }
        );

        write_lsp_failure(
            &conn,
            "java",
            "new_session",
            16_000,
            "LSP server disconnected",
        )
        .unwrap();
        write_lsp_failure(
            &conn,
            "java",
            "new_session",
            16_000,
            "LSP server disconnected",
        )
        .unwrap();
        // Another language's failures must not count against `java`.
        write_lsp_failure(
            &conn,
            "kotlin",
            "new_session",
            900,
            "LSP server disconnected",
        )
        .unwrap();
        let two = lsp_start_history(&conn, "java").unwrap();
        assert_eq!(two.consecutive_failures, 2);
        assert!(
            two.last_failure_age_secs.is_some_and(|a| a < 60),
            "a failure written just now is seconds old, got {:?}",
            two.last_failure_age_secs
        );

        // A success ends the run: the count restarts from zero.
        write_lsp_event(&conn, "java", "new_session", 2_000).unwrap();
        assert_eq!(
            lsp_start_history(&conn, "java").unwrap(),
            LspStartHistory {
                consecutive_failures: 0,
                last_failure_age_secs: None,
                failures: vec![]
            }
        );
        write_lsp_failure(
            &conn,
            "java",
            "new_session",
            16_000,
            "LSP server disconnected",
        )
        .unwrap();
        assert_eq!(
            lsp_start_history(&conn, "java")
                .unwrap()
                .consecutive_failures,
            1
        );

        // The age is measured from the NEWEST failure of the run, in seconds.
        conn.execute(
            "UPDATE lsp_events SET started_at = datetime('now', '-7 hours') WHERE language = 'java'",
            [],
        )
        .unwrap();
        let old = lsp_start_history(&conn, "java").unwrap();
        assert!(
            old.last_failure_age_secs
                .is_some_and(|a| (7 * 3600 - 5..=7 * 3600 + 60).contains(&a)),
            "a failure back-dated 7 h is about 25200 s old, got {:?}",
            old.last_failure_age_secs
        );
    }

    /// An expired server build fails every start until a new build is installed; the manager
    /// tells it from a transient failure by the error text. Parallel starts each write a row, so
    /// the history must carry EVERY failed start since the last success, newest first.
    #[test]
    fn lsp_start_history_lists_the_failed_starts_since_the_last_success_newest_first() {
        let (_dir, conn) = tmp();
        write_lsp_failure(&conn, "kotlin", "new_session", 900, "older cause").unwrap();
        write_lsp_failure(&conn, "kotlin", "new_session", 900, "newest cause").unwrap();
        write_lsp_failure(&conn, "java", "new_session", 900, "another language").unwrap();
        let errors: Vec<String> = lsp_start_history(&conn, "kotlin")
            .unwrap()
            .failures
            .into_iter()
            .map(|(age, error)| {
                assert!(
                    age < 60,
                    "a failure written just now is seconds old, got {age}"
                );
                error
            })
            .collect();
        assert_eq!(errors, ["newest cause", "older cause"]);
        // A success ends the run: no failure since it.
        write_lsp_event(&conn, "kotlin", "new_session", 2_000).unwrap();
        assert!(lsp_start_history(&conn, "kotlin")
            .unwrap()
            .failures
            .is_empty());
    }

    #[test]
    fn write_lsp_event_defaults_outcome_to_success() {
        let (_dir, conn) = tmp();
        let rowid = write_lsp_event(&conn, "rust", "new_session", 820).unwrap();
        let outcome: String = conn
            .query_row(
                "SELECT outcome FROM lsp_events WHERE id = ?",
                [rowid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(outcome, "success");
    }

    #[test]
    fn query_lsp_stats_excludes_failed_starts() {
        let (_dir, conn) = tmp();
        write_lsp_event(&conn, "kotlin", "new_session", 3000).unwrap();
        write_lsp_failure(
            &conn,
            "kotlin",
            "new_session",
            800,
            "LSP server disconnected",
        )
        .unwrap();

        let stats = query_lsp_stats(&conn, "30d").unwrap();
        let kotlin = stats
            .by_language
            .iter()
            .find(|l| l.language == "kotlin")
            .unwrap();
        // A failed start must not inflate the success count or skew the handshake avg.
        assert_eq!(kotlin.starts, 1);
        assert_eq!(kotlin.avg_handshake_ms, 3000);
        // ...but it IS counted as a failure and surfaced in recent_failures.
        assert_eq!(kotlin.failures, 1);
        assert_eq!(stats.recent_failures.len(), 1);
        assert_eq!(stats.recent_failures[0].language, "kotlin");
        assert_eq!(
            stats.recent_failures[0].error.as_deref(),
            Some("LSP server disconnected")
        );
    }

    #[test]
    fn query_lsp_stats_surfaces_fail_only_language() {
        let (_dir, conn) = tmp();
        // kotlin has ONLY a failed start — it must still appear in by_language
        // (starts=0, failures=1), not vanish the way a success-only aggregate would.
        write_lsp_failure(
            &conn,
            "kotlin",
            "new_session",
            800,
            "LSP server disconnected",
        )
        .unwrap();

        let stats = query_lsp_stats(&conn, "30d").unwrap();
        let kotlin = stats
            .by_language
            .iter()
            .find(|l| l.language == "kotlin")
            .expect("a fail-only language must still appear in by_language");
        assert_eq!(kotlin.starts, 0);
        assert_eq!(kotlin.failures, 1);
        assert_eq!(kotlin.avg_handshake_ms, 0);
        assert_eq!(stats.recent_failures.len(), 1);
    }

    #[test]
    fn update_lsp_first_response_fills_null() {
        let (_dir, conn) = tmp();
        let rowid = write_lsp_event(&conn, "rust", "new_session", 820).unwrap();
        // Before update: first_response_ms should be NULL
        let val: Option<i64> = conn
            .query_row(
                "SELECT first_response_ms FROM lsp_events WHERE id = ?",
                [rowid],
                |r| r.get(0),
            )
            .unwrap();
        assert!(val.is_none());
        // After update: should be set
        update_lsp_first_response(&conn, rowid, 9100).unwrap();
        let val: Option<i64> = conn
            .query_row(
                "SELECT first_response_ms FROM lsp_events WHERE id = ?",
                [rowid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(val, Some(9100));
    }

    #[test]
    fn query_lsp_stats_aggregates_correctly() {
        let (_dir, conn) = tmp();
        write_lsp_event(&conn, "rust", "new_session", 800).unwrap();
        write_lsp_event(&conn, "rust", "idle_evicted", 1200).unwrap();
        write_lsp_event(&conn, "kotlin", "new_session", 5000).unwrap();

        let stats = query_lsp_stats(&conn, "30d").unwrap();
        assert_eq!(stats.by_language.len(), 2);

        let rust = stats
            .by_language
            .iter()
            .find(|l| l.language == "rust")
            .unwrap();
        assert_eq!(rust.starts, 2);
        assert_eq!(rust.reasons.new_session, 1);
        assert_eq!(rust.reasons.idle_evicted, 1);
        assert_eq!(rust.avg_handshake_ms, 1000); // (800 + 1200) / 2
        assert!(rust.p95_handshake_ms >= 800);

        let kotlin = stats
            .by_language
            .iter()
            .find(|l| l.language == "kotlin")
            .unwrap();
        assert_eq!(kotlin.starts, 1);
        assert_eq!(kotlin.avg_handshake_ms, 5000);
    }

    #[test]
    fn query_lsp_stats_window_excludes_old_rows() {
        let (_dir, conn) = tmp();
        // Insert an old row manually with an ancient timestamp
        conn.execute(
            "INSERT INTO lsp_events (language, started_at, reason, handshake_ms)
             VALUES ('rust', datetime('now', '-60 days'), 'new_session', 999)",
            [],
        )
        .unwrap();
        // Insert a recent row
        write_lsp_event(&conn, "rust", "new_session", 800).unwrap();

        let stats = query_lsp_stats(&conn, "30d").unwrap();
        let rust = stats
            .by_language
            .iter()
            .find(|l| l.language == "rust")
            .unwrap();
        // Only the recent row should be counted
        assert_eq!(rust.starts, 1);
        assert_eq!(rust.avg_handshake_ms, 800);
    }

    #[test]
    fn query_lsp_stats_recent_returns_last_20() {
        let (_dir, conn) = tmp();
        for i in 0..25i64 {
            write_lsp_event(&conn, "rust", "new_session", i * 10).unwrap();
        }
        let stats = query_lsp_stats(&conn, "30d").unwrap();
        assert_eq!(stats.recent.len(), 20);
    }

    #[test]
    fn open_db_migrates_traceability_columns() {
        let dir = TempDir::new().unwrap();
        let conn = open_db(dir.path()).unwrap();
        conn.execute(
            "INSERT INTO tool_calls (tool_name, called_at, latency_ms, outcome, codescout_sha, project_sha, session_id, input_json, output_json)
             VALUES ('test', datetime('now'), 10, 'success', 'abc1234', 'def5678', 'sess-1', '{\"q\":\"x\"}', NULL)",
            [],
        )
        .unwrap();
        type Row = (
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
        );
        let (cs, ps, sid, inp, out): Row = conn
            .query_row(
                "SELECT codescout_sha, project_sha, session_id, input_json, output_json FROM tool_calls",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(cs.as_deref(), Some("abc1234"));
        assert_eq!(ps.as_deref(), Some("def5678"));
        assert_eq!(sid.as_deref(), Some("sess-1"));
        assert_eq!(inp.as_deref(), Some("{\"q\":\"x\"}"));
        assert!(out.is_none());
    }

    #[test]
    fn open_db_migrates_friction_columns() {
        let dir = TempDir::new().unwrap();
        let conn = open_db(dir.path()).unwrap();
        conn.execute(
            "INSERT INTO tool_calls (tool_name, latency_ms, outcome, friction_target, overflow_tokens, err_family, project_root)
             VALUES ('symbols', 10, 'success', 'LspManager/get_or_start', 1045, NULL, '/repo')",
            [],
        )
        .unwrap();
        let (ft, tok, ef, pr): (Option<String>, Option<i64>, Option<String>, Option<String>) = conn
            .query_row(
                "SELECT friction_target, overflow_tokens, err_family, project_root FROM tool_calls",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(ft.as_deref(), Some("LspManager/get_or_start"));
        assert_eq!(tok, Some(1045));
        assert_eq!(ef, None);
        assert_eq!(pr.as_deref(), Some("/repo"));
    }

    #[test]
    fn write_record_stores_traceability_fields() {
        let (_dir, conn) = tmp();
        write_record(
            &conn,
            "symbols",
            42,
            "error",
            false,
            Some("not found"),
            "abc1234",
            Some("def5678"),
            "sess-1",
            Some("{\"query\":\"foo\"}"),
            Some("{\"error\":\"not found\"}"),
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Default::default(),
            None,
            Default::default(),
        )
        .unwrap();
        let (cs, ps, sid, inp, out): (String, String, String, String, String) = conn
            .query_row(
                "SELECT codescout_sha, project_sha, session_id, input_json, output_json FROM tool_calls",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(cs, "abc1234");
        assert_eq!(ps, "def5678");
        assert_eq!(sid, "sess-1");
        assert_eq!(inp, "{\"query\":\"foo\"}");
        assert_eq!(out, "{\"error\":\"not found\"}");
    }

    #[test]
    fn write_record_traceability_fields_nullable() {
        let (_dir, conn) = tmp();
        write_record(
            &conn,
            "symbols",
            42,
            "success",
            false,
            None,
            "abc1234",
            None,
            "sess-1",
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Default::default(),
            None,
            Default::default(),
        )
        .unwrap();
        let (ps, inp, out): (Option<String>, Option<String>, Option<String>) = conn
            .query_row(
                "SELECT project_sha, input_json, output_json FROM tool_calls",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert!(ps.is_none());
        assert!(inp.is_none());
        assert!(out.is_none());
    }

    #[test]
    fn write_record_stores_friction_fields() {
        let (_dir, conn) = tmp();
        write_record(
            &conn,
            "symbols",
            42,
            "success",
            true,
            None,
            "cs-sha",
            Some("proj-sha"),
            "sess-1",
            None,
            None,
            None,
            Some("LspManager/get_or_start"),
            Some(1045),
            None,
            Some("/repo"),
            None,
            None,
            Default::default(),
            None,
            Default::default(),
        )
        .unwrap();
        let (ft, tok, ef, pr): (Option<String>, Option<i64>, Option<String>, Option<String>) = conn
            .query_row(
                "SELECT friction_target, overflow_tokens, err_family, project_root FROM tool_calls",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(ft.as_deref(), Some("LspManager/get_or_start"));
        assert_eq!(tok, Some(1045));
        assert_eq!(ef, None);
        assert_eq!(pr.as_deref(), Some("/repo"));
    }

    /// BL-24. `codescout_sha` is the column an acceptance measurement ranks on, and a
    /// sha without a dirty bit is not an identity: a dirty build of commit X contains
    /// arbitrary uncommitted work while claiming to be X. That misread a live fix as
    /// absent and took a behavioural re-check to disprove.
    #[test]
    fn write_record_records_the_builds_dirty_bit() {
        for (dirty, expected) in [(true, 1i64), (false, 0i64)] {
            let (_dir, conn) = tmp();
            write_record(
                &conn,
                "symbols",
                1,
                "success",
                false,
                None,
                BuildProvenance {
                    sha: "8ad83c42",
                    dirty,
                },
                None,
                "sess",
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                Default::default(),
                None,
                Default::default(),
            )
            .unwrap();
            let (sha, got): (String, Option<i64>) = conn
                .query_row(
                    "SELECT codescout_sha, codescout_dirty FROM tool_calls",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(sha, "8ad83c42");
            assert_eq!(
                got,
                Some(expected),
                "a dirty={dirty} build must record it — the flag existing in the binary \
                 and not in the row is the whole defect"
            );
        }
    }

    /// The join the whole change exists for: a handle emitted, then read SEVERAL calls
    /// later, in the same session.
    ///
    /// This is the case the previous instrument structurally could not see. `classify_next`
    /// in `docs/boxes/quality/probes/files/2026-11-26-which-usage-db-base-rates-repeat-reads-and-zero-match-greps/probe-predicate-candidates.py` inspects only `seq[i + 1]`, so a
    /// retrieval at a distance was recorded as `switched_tool` — reproduced 2026-09-21
    /// with an overflowing read, a `grep`, then a read of the buffer, which reported
    /// `{"switched_tool": 1}` and zero retrievals.
    #[test]
    fn a_handle_read_several_calls_later_still_joins_to_its_origin() {
        let (_dir, conn) = tmp();
        let emit = |c: &Connection, id: &str| {
            write_record(
                c,
                "read_file",
                10,
                "success",
                true,
                None,
                "unknown",
                None,
                "sess-1",
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                BufferLinkage {
                    emitted: Some(id),
                    reads: None,
                },
                None,
                Default::default(),
            )
            .unwrap();
        };
        let call = |c: &Connection, tool: &str, reads: Option<&str>| {
            write_record(
                c,
                tool,
                10,
                "success",
                false,
                None,
                "unknown",
                None,
                "sess-1",
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                BufferLinkage {
                    emitted: None,
                    reads,
                },
                None,
                Default::default(),
            )
            .unwrap();
        };

        emit(&conn, "@tool_aaa111");
        call(&conn, "grep", None); // the intervening call that defeated next-call logic
        call(&conn, "read_file", Some(r#"["@tool_aaa111"]"#));

        let retrieved: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tool_calls e
                 WHERE e.emitted_output_id IS NOT NULL
                   AND EXISTS (
                       SELECT 1 FROM tool_calls r, json_each(r.read_output_ids)
                       WHERE r.session_id = e.session_id
                         AND r.id > e.id
                         AND json_each.value = e.emitted_output_id
                   )",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            retrieved, 1,
            "a handle read two calls after it was emitted must join to its origin; \
             the distance is exactly what the next-call heuristic could not see"
        );
    }

    /// The other direction of the same defect: reading an UNRELATED buffer must not count.
    ///
    /// `classify_next` returned `queried_the_buffer` for any next-call input containing a
    /// `@`-prefixed token, never comparing it against the handle the previous call actually
    /// emitted — so an unrelated read scored as a retrieval. A test that only asserted the
    /// positive case above would be satisfied by an implementation that joins everything.
    #[test]
    fn reading_an_unrelated_handle_does_not_join() {
        let (_dir, conn) = tmp();
        write_record(
            &conn,
            "read_file",
            10,
            "success",
            true,
            None,
            "unknown",
            None,
            "sess-1",
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            BufferLinkage {
                emitted: Some("@tool_aaa111"),
                reads: None,
            },
            None,
            Default::default(),
        )
        .unwrap();
        write_record(
            &conn,
            "read_file",
            10,
            "success",
            false,
            None,
            "unknown",
            None,
            "sess-1",
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            BufferLinkage {
                emitted: None,
                reads: Some(r#"["@cmd_zzz999"]"#),
            },
            None,
            Default::default(),
        )
        .unwrap();

        let retrieved: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tool_calls e
                 WHERE e.emitted_output_id IS NOT NULL
                   AND EXISTS (
                       SELECT 1 FROM tool_calls r, json_each(r.read_output_ids)
                       WHERE r.session_id = e.session_id
                         AND r.id > e.id
                         AND json_each.value = e.emitted_output_id
                   )",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            retrieved, 0,
            "a read of a DIFFERENT buffer must not count as retrieving this one"
        );
    }

    /// A row written before the migration reads NULL on both columns rather than failing.
    #[test]
    fn buffer_linkage_columns_are_nullable_for_pre_migration_rows() {
        let dir = TempDir::new().unwrap();
        let conn = open_db(dir.path()).unwrap();
        conn.execute(
            "INSERT INTO tool_calls (tool_name, latency_ms, outcome) VALUES ('symbols', 10, 'success')",
            [],
        )
        .unwrap();
        let (emitted, reads): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT emitted_output_id, read_output_ids FROM tool_calls",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert!(emitted.is_none());
        assert!(reads.is_none());
    }

    /// The hole the `From<&str>` fixture convenience re-opens, closed where it matters.
    ///
    /// `write_record` accepts a bare `&str` so ~16 fixtures can keep passing a literal,
    /// and that path assumes `dirty: false`. Production must never take it — passing
    /// `env!("CODESCOUT_GIT_SHA")` there is *precisely* BL-24, and it would compile
    /// silently. Asserted against the recorder's own source, because no runtime
    /// assertion can distinguish "recorded clean" from "assumed clean".
    #[test]
    fn the_recorder_never_assumes_a_clean_build() {
        const RECORDER_SRC: &str = include_str!("mod.rs");

        assert!(
            RECORDER_SRC.contains("BuildProvenance::current()"),
            "the production recorder must pass measured provenance, not a bare sha"
        );
        let bare_sha = concat!("env!(\"CODESCOUT_", "GIT_SHA\")");
        assert!(
            !RECORDER_SRC.contains(bare_sha),
            "a bare sha routes through `From<&str>` and is recorded as CLEAN whatever the \
             tree actually was — that is BL-24 exactly, and it compiles without complaint"
        );
    }

    // mutation: delete the early return for `box` / `py` in `normalize_err_family`.
    #[test]
    fn normalize_err_family_gives_a_script_run_no_mcp_family() {
        let text = "exit code 1: FileNotFoundError: [Errno 2] No such file or directory: 'x'";
        assert_eq!(normalize_err_family("box", text), None);
        assert_eq!(normalize_err_family("py", text), None);
        // Control: the same text under an MCP tool is still a path error.
        assert_eq!(
            normalize_err_family("read_file", text),
            Some("path_not_found")
        );
    }

    #[test]
    fn normalize_err_family_maps_iron_law_routing_errors() {
        // The families that dominate the real error population — previously all NULL.
        let cases = [
            (
                "read_file",
                "source range overlaps named symbol(s): 'open_db'",
                Some("il1_read_overlaps_symbol"),
            ),
            (
                "read_file",
                "Use read_markdown for markdown files",
                Some("il4_read_markdown_routing"),
            ),
            (
                "edit_file",
                "Use edit_markdown for markdown files",
                Some("il5_edit_markdown_routing"),
            ),
            (
                "edit_file",
                "edit contains a symbol definition (\"def \") — use symbol tools",
                Some("il2_structural_edit"),
            ),
            (
                "edit_file",
                "edit_file is blocked for structural edits on source code files",
                Some("il2_structural_edit"),
            ),
            (
                "edit_file",
                "edit_file left the file syntactically invalid after a structural edit (\"fn \") — nothing was written",
                Some("edit_would_break_syntax"),
            ),
            (
                "run_command",
                "shell access to source files is blocked",
                Some("il3_shell_on_source"),
            ),
            (
                "run_command",
                "IL3 violation — piped `cargo test` to a log-trimmer. BLOCKED.",
                Some("il3_pipe_to_trimmer"),
            ),
            (
                "create_file",
                "write denied: '/x/INDEX.md' is outside the project root",
                Some("write_scope_denied"),
            ),
            (
                "read_file",
                "unsupported json_path segment '[*]'",
                Some("json_path_unsupported"),
            ),
            (
                "edit_file",
                "old_string not found in src/x.rs",
                Some("edit_stale_match"),
            ),
            (
                "edit_markdown",
                "old_string not found in section 'Foo'. The text must match exactly (whitespace-sensitive).",
                Some("edit_stale_match"),
            ),
            // Pre-existing families still resolve.
            ("symbols", "LSP server disconnected", Some("lsp_disconnect")),
            (
                "symbols",
                "symbol not found: Foo/bar",
                Some("symbol_not_found"),
            ),
            ("read_file", "some unrecognized failure", None),
            // New: read_markdown's own errors, previously untagged (the biggest
            // untagged bucket in usage.db — see the design spec's Problem section).
            (
                "read_markdown",
                "read_markdown only supports .md files",
                Some("read_markdown_wrong_ext"),
            ),
            (
                "read_markdown",
                "file not found: 'docs/MISSING.md'",
                Some("read_markdown_file_not_found"),
            ),
            (
                "read_markdown",
                "'docs/trackers' is a directory, not a file",
                Some("read_markdown_path_is_directory"),
            ),
            (
                "read_markdown",
                "combined headings span 812 lines — exceeds inline threshold",
                Some("read_markdown_overflow_threshold"),
            ),
            (
                "read_markdown",
                "section \"## Foo\" spans 900 lines — exceeds inline threshold",
                Some("read_markdown_overflow_threshold"),
            ),
            (
                "read_markdown",
                "heading and headings are mutually exclusive",
                Some("read_markdown_param_conflict"),
            ),
            (
                "read_markdown",
                "both start_line and end_line are required",
                Some("read_markdown_param_conflict"),
            ),
            (
                "read_markdown",
                "invalid line range: start_line=5 end_line=2",
                Some("read_markdown_invalid_line_range"),
            ),
            (
                "read_markdown",
                "start_line 900 exceeds file length 500",
                Some("read_markdown_invalid_line_range"),
            ),
            (
                "read_markdown",
                "heading 'SI-99' not found",
                Some("heading_not_found"),
            ),
            (
                "edit_markdown",
                "heading 'SI-99' not found",
                Some("heading_not_found"),
            ),
            // Double-quoted form: read_markdown's actual runtime message uses
            // `{:?}` (Rust Debug) on the heading query, which renders with double
            // quotes — distinct from edit_markdown's single-quoted Display text
            // above. The classifier must recognize both quote styles.
            (
                "read_markdown",
                "heading \"SI-99\" not found",
                Some("heading_not_found"),
            ),
            // Scoping proof: the same message text from an unrelated tool must NOT
            // pick up a read_markdown-specific family.
            (
                "some_other_tool",
                "read_markdown only supports .md files",
                None,
            ),
        ];
        for (tool_name, msg, want) in cases {
            assert_eq!(
                normalize_err_family(tool_name, msg),
                want,
                "tool={tool_name} msg={msg}"
            );
        }
    }

    /// Families measured against the *live-DB* unclassified population on
    /// 2026-08-15: 197 errors across the six actively-written `usage.db` files.
    /// Hit counts in the comments are from that population deliberately — the
    /// lifetime figure is dominated by five dead DBs frozen at `user_version=0`
    /// which no longer receive the backfill, so ranking on it measures history
    /// rather than the current surface.
    #[test]
    fn normalize_err_family_maps_the_unclassified_head() {
        let cases = [
            // Missing / conditionally-required params — 38 hits, the largest
            // family. Spans four distinct message shapes across five tools.
            (
                "edit_code",
                "missing 'symbol' parameter",
                Some("missing_required_param"),
            ),
            (
                "edit_code",
                "action 'insert' requires 'body'",
                Some("missing_required_param"),
            ),
            (
                "artifact",
                "missing field `patch`",
                Some("missing_required_param"),
            ),
            (
                "artifact_event",
                "note.text required",
                Some("missing_required_param"),
            ),
            (
                "artifact",
                "body_edits[1]: content is required for the insert_after action",
                Some("missing_required_param"),
            ),
            // json_path key miss — 27 hits. Distinct from `json_path_unsupported`:
            // there the syntax is rejected, here the syntax is fine and the key
            // simply is not in THIS buffer's shape. Different fix, so different
            // family — merging them would make the ranking undecidable.
            (
                "read_file",
                "path segment 'summary' not found — hint: Available keys: content, lines, hint",
                Some("json_path_key_miss"),
            ),
            (
                "read_file",
                "unsupported json_path segment '[*]'",
                Some("json_path_unsupported"),
            ),
            // Librarian routing guard — 25 hits. Same class as the IL routing
            // families: the gate rejected and re-routed to `artifact`.
            (
                "read_markdown",
                "'docs/trackers/x.md' is a librarian-managed artifact — do not read or edit it directly",
                Some("librarian_managed_artifact"),
            ),
            // Heading resolution, now also reachable from artifact's body_edits
            // batch, whose message is prefixed by the edit index so the existing
            // `starts_with("heading ")` arm never matched it.
            (
                "artifact",
                "body_edits[0]: heading '## Fix' not found",
                Some("heading_not_found"),
            ),
            (
                "artifact",
                "body_edits[2]: heading '### Git state' found 3 times (lines 10, 40, 90)",
                Some("ambiguous_heading"),
            ),
            // Healthy guards. Recorded so they are VISIBLE in the ranking, not so
            // they get "fixed" — cf. TU-7, where two high-volume guards were
            // working exactly as designed.
            (
                "artifact",
                "body_edits[0]: replace on '## Fix' would wipe 3 nested heading(s): ### A",
                Some("destructive_replace_blocked"),
            ),
            (
                "edit_code",
                "inserting near 'project_has_chunks' would introduce syntax errors — not written",
                Some("edit_would_break_syntax"),
            ),
            // Target already exists — 17 hits.
            (
                "create_file",
                "file already exists: /repo/docs/x.md",
                Some("target_already_exists"),
            ),
            // Target missing — 13 hits, three message shapes across four tools.
            (
                "symbols",
                "path not found: /repo/src/lib.rs",
                Some("path_not_found"),
            ),
            (
                "edit_file",
                "No such file or directory (os error 2)",
                Some("path_not_found"),
            ),
            // Unknown enum / field value — 8 hits.
            (
                "memory",
                "unknown action 'get'. Must be one of: read, write, list",
                Some("unknown_enum_value"),
            ),
            (
                "artifact",
                "status \"wip\" is not a bug status; use one of: open, investigating",
                Some("unknown_enum_value"),
            ),
            // Expired buffer handle — 6 hits. The overflow-recovery failure mode:
            // the agent held an @ref past the session that owned it.
            (
                "grep",
                "buffer reference not found: '@bg_00000033'",
                Some("buffer_ref_expired"),
            ),
            // Invalid regex — 5 hits.
            (
                "grep",
                "invalid regex: regex parse error: ^path = \"docs/(?!archive/)",
                Some("invalid_regex"),
            ),
            // old_string AMBIGUOUS, not absent. `edit_stale_match` means re-read
            // the file; this means add disambiguating context. Opposite actions,
            // so they must not share a family.
            (
                "edit_file",
                "old_string found 2 times (lines 115, 202). Include more surrounding context",
                Some("ambiguous_old_string"),
            ),
            (
                "edit_file",
                "old_string matches 2 regions after whitespace normalization (lines 1528-1528, 1540-1540)",
                Some("ambiguous_old_string"),
            ),
            (
                "edit_file",
                "old_string not found in src/x.rs",
                Some("edit_stale_match"),
            ),
            // edit_markdown's own wrong-extension error. read_markdown had an arm
            // from the start; its twin never did, so every edit_markdown-on-non-md
            // landed unclassified.
            (
                "edit_markdown",
                "edit_markdown only supports .md files",
                Some("edit_markdown_wrong_ext"),
            ),
            // Same failure, twin tool, no arm. The taxonomy was written
            // tool-by-tool, so wherever two tools share a failure mode only the
            // first-written one got an arm. `grep` had `buffer reference not
            // found`; `run_command`'s wording for the identical expiry differs,
            // and its hint text is word-for-word the same — proof they are one
            // family, not two.
            (
                "run_command",
                "background job ref not found: @bg_0000000b — hint: Buffer refs expire when the session ends",
                Some("buffer_ref_expired"),
            ),
            // Third instance of the same twin-gap: read_markdown has had a
            // line-range family since the taxonomy was written, read_file never did.
            (
                "read_file",
                "line range 136-145 is past end of file (104 lines)",
                Some("invalid_line_range"),
            ),
            (
                "read_file",
                "invalid line range: start_line=746 end_line=700 (start_line must be >= 1)",
                Some("invalid_line_range"),
            ),
            // read_markdown deliberately KEEPS its own tool-scoped family rather
            // than being folded into the generic one: unifying them would have to
            // re-map already-classified rows, and the backfill only ever fills
            // NULLs — it has no re-map path. Recorded as deferred, not as intent.
            (
                "read_markdown",
                "invalid line range: start_line=5 end_line=2",
                Some("read_markdown_invalid_line_range"),
            ),
            // Scoping proof, mirroring the read_markdown one above: the same text
            // from an unrelated tool must not pick up the markdown-specific family.
            (
                "some_other_tool",
                "edit_markdown only supports .md files",
                None,
            ),
            // The residual tail is genuinely one-off and stays None by design;
            // inventing a family per message would break the low-cardinality
            // contract this function is documented to hold.
            (
                "edit_code",
                "some brand new failure nobody has seen before",
                None,
            ),
        ];
        for (tool_name, msg, want) in cases {
            assert_eq!(
                normalize_err_family(tool_name, msg),
                want,
                "tool={tool_name} msg={msg}"
            );
        }
    }
    /// The `[*]`-on-an-object error now lists the object's KEYS in its hint, and keys are data
    /// the classifier does not control. `normalize_err_family` scans the whole rendered text with
    /// substring rules, so a key that happens to contain a phrase a rule looks for used to
    /// re-route the whole error: `heading Fix` plus `x not found` read as `heading_not_found`,
    /// `index is locked` as `lsp_index_locked`. This renders the REAL error with such keys and
    /// classifies the REAL text, so it is the family of what an agent actually produces that is
    /// pinned, and not of a hand-typed sample. Ordinary keys must classify the same way.
    #[test]
    fn a_json_path_shape_error_classifies_the_same_whatever_the_key_names_say() {
        use crate::tools::file_summary::extract_json_path;
        let hostile: &[&[&str]] = &[
            &["type", "stdout", "output_id"],
            &["heading Fix", "x not found"],
            &["heading not found"],
            &["path segment a not found"],
            &["index is locked", "LSP server is not running"],
            &[
                "Failed to spawn mux",
                "mux startup failed",
                "LSP server disconnected",
            ],
            &["json_path is only supported on"],
        ];
        for keys in hostile {
            let mut obj = serde_json::Map::new();
            for k in *keys {
                obj.insert((*k).to_string(), serde_json::json!(1));
            }
            let content = serde_json::to_string(&serde_json::Value::Object(obj)).unwrap();
            let rendered = extract_json_path(&content, "$[*]")
                .expect_err("[*] on an object must fail")
                .to_string();
            assert!(
                keys.iter().all(|k| rendered.contains(k)),
                "precondition: the rendered error must carry the keys, or this checks nothing: {rendered}"
            );
            for tool in ["read_file", "edit_markdown", "read_markdown"] {
                assert_eq!(
                    normalize_err_family(tool, &rendered),
                    Some("json_path_shape_mismatch"),
                    "keys {keys:?} re-routed the error for tool {tool}: {rendered}"
                );
            }
        }
    }

    /// The 2026-08-20 unclassified head, measured on codescout's own `usage.db`:
    /// 73 of 1,139 errors carried no family.
    ///
    /// The population is not a general "untaught" tail — it is two concentrations.
    /// **49% is the librarian/artifact API surface** and **31% is a single worktree
    /// write gate**. Coverage by tool makes the same point: `run_command` sits at 0.2%
    /// unclassified and `read_markdown`/`grep`/`references` at 0%, against `artifact`
    /// 37.5% and `memory`/`symbols` ~50%. The taxonomy is a map of where someone did the
    /// work, not of which errors are hard.
    ///
    /// Do NOT read this as a friction ranking. Measured the same day, the unclassified
    /// bucket's immediate-repeat rate is **2.8%** against a ~4-5% corpus average — these
    /// are among the *healthiest* errors here, and an earlier claim that
    /// `err_family IS NULL` carried a 1.97x friction lift did not reproduce
    /// (`capability-proposals:CAP-9`, correction of 2026-08-20). Classification is worth
    /// doing because an unnamed family cannot be counted, trended, or given a
    /// `refusal_predicate` — not because it is where the pain is.
    #[test]
    fn normalize_err_family_maps_the_2026_08_20_unclassified_head() {
        let cases = [
            // The single largest member — 23 hits across four write tools, one gate.
            (
                "edit_markdown",
                "Write blocked: git worktrees detected but workspace(action='activate') \
                 has not been called. Worktrees: [/home/u/p/.claude/worktrees/x]",
                Some("worktree_activate_required"),
            ),
            (
                "create_file",
                "Write blocked: git worktrees detected but workspace(action='activate') \
                 has not been called.",
                Some("worktree_activate_required"),
            ),
            // One repair — "declare entry_collection" — reached from three call sites,
            // so one family. Splitting by entry point would scatter a single fix.
            (
                "artifact",
                "entry_filter set but this artifact is not augmented — declare \
                 entry_collection on its augmentation, or retrofit it",
                Some("entry_collection_missing"),
            ),
            (
                "artifact",
                "entry_filter set but the augmentation has no entry_collection — declare \
                 which params array holds the filterable rows",
                Some("entry_collection_missing"),
            ),
            (
                "artifact",
                "append_entry: `entry` fields cannot be stored without an \
                 `entry_collection` — hint: This ledger has no params array",
                Some("entry_collection_missing"),
            ),
            (
                "artifact",
                "extra must not contain frontmatter field(s) the schema already models: \
                 status — hint: pass `status=` as its own parameter instead.",
                Some("extra_models_reserved_field"),
            ),
            // Schema rejection on a write — the value is well-formed and out of range.
            (
                "artifact",
                "update_entry: patched entry violates params_schema: /tasks/38/status: \
                 \"partial\" is not one of [\"open\",\"in-progress\",\"done\"]",
                Some("params_schema_violation"),
            ),
            (
                "artifact_augment",
                "merged params violate params_schema: /tasks/0/id: \"T-1\" does not match \
                 \"^FT-[0-9]+$\"",
                Some("params_schema_violation"),
            ),
            // ORDERING GUARD: this message contains "has no augmentation", which
            // `artifact_not_augmented` also matches. The repair here is "declare the
            // ledger", so `ledger_not_declared` must win — it is placed first, and this
            // case fails if that order is ever reversed.
            (
                "artifact",
                "allocate_entry_id: artifact `c43df94e69ca915f` has no augmentation — \
                 hint: A ledger must be declared before ids can be allocated",
                Some("ledger_not_declared"),
            ),
            (
                "artifact",
                "allocate_entry_id: `/p/docs/trackers/x.md` does not declare an entry_prefix",
                Some("ledger_not_declared"),
            ),
            // FIXTURE NOTE — the pre-2026-09-02 tool name and message are DELIBERATE, and a
            // rename sweep must not "fix" them. `usage.db` is a historical store: rows
            // recorded before the tool-surface collapse carry `tool_name = "artifact_augment"`
            // and the old message text, and this classifier still has to map them. The
            // discriminating substring (`no augmentation for artifact`) is common to both the
            // old and current messages, so updating this line would keep the test GREEN while
            // silently dropping the only coverage of the historical form.
            (
                "artifact_augment",
                "no augmentation for artifact '5696563f06b2c222' — call artifact_augment first",
                Some("artifact_not_augmented"),
            ),
            // Tool-scoped: `memory` names a thing that does not exist and lists the valid
            // ones. Scoped so no other tool's "not found" is swallowed by this arm.
            (
                "memory",
                "no sections matched — hint: available sections: Module Structure (src/)",
                Some("memory_target_not_found"),
            ),
            (
                "memory",
                "topic 'nonexistent-topic' not found — hint: no memory topics exist yet",
                Some("memory_target_not_found"),
            ),
            (
                "memory",
                "No project 'zz-not-a-project'. — hint: Valid project ids: codescout",
                Some("memory_target_not_found"),
            ),
            (
                "artifact",
                "at most one of `full`, `heading`, `headings`, `start_line`+`end_line` \
                 may be set",
                Some("mutually_exclusive_params"),
            ),
            (
                "artifact",
                "update_entry: `entry` is append_entry's parameter — this action takes \
                 `fields`",
                Some("entry_patch_param_misuse"),
            ),
            (
                "artifact",
                "update_entry: `fields` is empty — there is nothing to patch",
                Some("entry_patch_param_misuse"),
            ),
            // Three json_path failures that are NOT `json_path_unsupported` (which means
            // the SYNTAX was rejected) and NOT `json_path_key_miss` (the key is absent).
            // Wrong buffer KIND and wrong value SHAPE have their own repairs.
            (
                "read_file",
                "json_path is only supported on @tool_* refs, not '@cmd_0fd3b8c1'",
                Some("json_path_wrong_buffer_kind"),
            ),
            (
                "read_file",
                "json_path '[*]' needs an array, found object",
                Some("json_path_shape_mismatch"),
            ),
            (
                "read_file",
                "index 5 out of bounds for array of length 5 — hint: Use an index in 0..5",
                Some("json_path_shape_mismatch"),
            ),
            // Distinct from lsp_not_running / lsp_disconnect: the server is coming up and
            // the call is retryable as-is, which none of the other LSP families are.
            (
                "symbols",
                "language server for 'markdown' is still starting and there is no \
                 tree-sitter fallback for this language",
                Some("lsp_still_starting"),
            ),
            // A guard, tagged so it is visible in the ranking rather than invisible in the
            // NULL bucket — the TU-7 lesson applied to a security-class gate.
            (
                "run_command",
                "cwd '/home/u/other/hooks' escapes project root",
                Some("cwd_escapes_root"),
            ),
            // --- extensions to EXISTING families, not new ones ---
            (
                "get_guide",
                "unknown topic 'edit_code' — hint: available topics: error-handling",
                Some("unknown_enum_value"),
            ),
            (
                "artifact",
                "body_edits[0]: invalid at=\"end\"; expected 'end-of-section' (default) \
                 or 'after-heading-line'",
                Some("unknown_enum_value"),
            ),
            (
                "edit_file",
                "no file to edit at /p/.superpowers/sdd/x/t.md",
                Some("path_not_found"),
            ),
            // --- regression guards: the new arms must not steal existing families ---
            (
                "read_markdown",
                "combined headings span 142 lines — exceeds inline threshold",
                Some("read_markdown_overflow_threshold"),
            ),
            (
                "read_file",
                "path segment 'summary' not found — hint: Available keys: content",
                Some("json_path_key_miss"),
            ),
            (
                "edit_file",
                "old_string not found in file",
                Some("edit_stale_match"),
            ),
            (
                "run_command",
                "IL3 violation — piped `cargo test` to a log-trimmer. BLOCKED.",
                Some("il3_pipe_to_trimmer"),
            ),
        ];
        for (tool, msg, want) in cases {
            assert_eq!(
                normalize_err_family(tool, msg),
                want,
                "tool={tool} msg={msg}"
            );
        }
    }

    /// `read_markdown` was folded into `read_file` on 2026-09-02, but `read_file` still
    /// emits `read_markdown`'s overflow messages, and the only arm that named them was
    /// scoped to the retired tool. So every live occurrence fell out as `err_family IS NULL`:
    /// 74 rows in this project's `usage.db`, all from `read_file`. The family is tool-scoped
    /// for the same reason the `read_markdown` arm is: an unrelated tool whose message
    /// happens to contain these words must not be attributed to `read_file`.
    /// `docs/issues/archive/2026-10-24-err-family-overflow-branch-keys-on-retired-read-markdown-so-read-file-errors-are-null.md`
    #[test]
    fn a_read_file_overflow_is_classified_and_stays_tool_scoped() {
        let cases = [
            // The two live shapes, copied from `usage.db` (hint tail included).
            (
                "read_file",
                "section \"# Albert — pregătirea laptopului\" spans 212 lines — exceeds inline \
                 threshold — hint: use \"@file_19e5b4c4\" — request one heading at a time",
                Some("read_file_overflow_threshold"),
            ),
            (
                "read_file",
                "combined headings span 100 lines — exceeds inline threshold — hint: use \
                 \"@file_19e5b4c4\" — request one heading at a time",
                Some("read_file_overflow_threshold"),
            ),
            // A section title is DATA the classifier does not control. This one satisfies the
            // earlier `lsp_index_locked` rule's substring, so only a prefix rule placed before
            // the substring scans classifies it correctly.
            (
                "read_file",
                "section \"index is locked\" spans 212 lines — exceeds inline threshold — hint: \
                 use \"@file_19e5b4c4\"",
                Some("read_file_overflow_threshold"),
            ),
            // The historical arm must keep its own family, so old rows are not re-labelled.
            (
                "read_markdown",
                "combined headings span 142 lines — exceeds inline threshold",
                Some("read_markdown_overflow_threshold"),
            ),
            // A `read_file` error that is not an overflow must not be swept in.
            (
                "read_file",
                "path segment 'summary' not found — hint: Available keys: content",
                Some("json_path_key_miss"),
            ),
        ];
        for (tool, msg, want) in cases {
            assert_eq!(
                normalize_err_family(tool, msg),
                want,
                "tool={tool} msg={msg}"
            );
        }

        // Tool scope: the same words from another tool are not `read_file`'s family.
        assert_ne!(
            normalize_err_family(
                "run_command",
                "combined headings span 100 lines — exceeds inline threshold"
            ),
            Some("read_file_overflow_threshold"),
            "the family is scoped to read_file, as the read_markdown arm is to read_markdown"
        );
    }
    /// The six guard messages the 2026-10-24 sweep found in `err_family IS NULL`
    /// (`docs/issues/archive/2026-10-24-err-family-overflow-branch-keys-on-retired-read-markdown-so-read-file-errors-are-null.md`).
    /// Each shape below is copied from a live `usage.db` row or, for the two that no row in this
    /// project carries, from the `format!` that emits it. A symbol name, a path or a hint is data
    /// the classifier does not control, so every rule also gets a hostile one that would satisfy a
    /// substring rule further down.
    #[test]
    fn the_six_guard_messages_the_2026_10_24_sweep_found_unclassified_have_a_family() {
        let shrink = "shrink guard: replacing 'backfill_svc' would reduce 732 → 111 bytes (85%) \
                      and 20 → 3 lines (85%) — over the threshold on bytes and lines — hint: \
                      Re-read the complete declaration with symbols(include_body=true). If the \
                      reduction is intentional, repeat edit_code(action=\"replace\", symbol=..., \
                      path=..., body=..., force=true).";
        let rename = "edit_code replace('expand_home') was given a complete declaration, but it \
                      declares `expand_home_with` instead of `expand_home`. `replace` cannot rename \
                      — applying this would have removed `expand_home` and added a different \
                      symbol. File restored. — hint: To rename: edit_code(action=\"rename\", \
                      symbol=..., new_name=...) — then replace the body in a second call if it \
                      also changed.";
        let archive_no_anchor = "doc(action=\"move\") refused: this `fixed` bug declares no fix \
                                 anchor, and archiving it would take it out of \
                                 `terminal_status_without_fix_anchor`, the only check that asks \
                                 for one — hint: Add a `## Fix provenance` section.";
        let archive_no_patch_id =
            "doc(action=\"update\") refused: this `fixed` bug declares a fix \
                                   SHA but no patch-id, and a SHA alone orphans on the next \
                                   rebase — hint: Add the patch-id as its own bullet.";
        let body_edits_heading = "body_edits[0]: missing required 'heading' field — hint: Each \
                                  entry must have shape {heading, action, content?, at?}. Editing \
                                  text BEFORE the first heading? That is the preamble.";
        let cases = [
            ("edit_code", shrink, Some("shrink_guard_blocked")),
            // The same guard raised by the other write tools, each with its own prefix.
            (
                "create_file",
                "shrink guard: overwriting 'a.md' would reduce 900 → 10 bytes (99%) — over the \
                 threshold on bytes",
                Some("shrink_guard_blocked"),
            ),
            (
                "doc",
                "body-shrink guard: write to docs/a.md would reduce 900 → 10 bytes (99%) — over \
                 the threshold on bytes",
                Some("shrink_guard_blocked"),
            ),
            // Hostile symbol name: satisfies `symbol_not_found` and `lsp_index_locked` below.
            (
                "edit_code",
                "shrink guard: replacing 'symbol not found index is locked' would reduce 732 → \
                 111 bytes (85%) — over the threshold on bytes",
                Some("shrink_guard_blocked"),
            ),
            ("edit_code", rename, Some("replace_would_rename")),
            (
                "edit_code",
                "edit_code replace('a/symbol not found') was given a complete declaration, but it \
                 declares `a/index is locked` instead of `a/symbol not found`. `replace` cannot \
                 rename — File restored.",
                Some("replace_would_rename"),
            ),
            // The neighbouring message keeps its own family.
            (
                "edit_code",
                "edit_code replace('x') dropped the symbol definition — body must be the complete \
                 declaration. File restored.",
                Some("replace_dropped_sibling"),
            ),
            ("doc", archive_no_anchor, Some("unanchored_archive_refused")),
            (
                "doc",
                archive_no_patch_id,
                Some("unanchored_archive_refused"),
            ),
            (
                "symbols",
                "pattern looks like a regex (found regex syntax) — symbols searches symbol names, \
                 not text — hint: Use grep(pattern=\"...\") for regex text search.",
                Some("symbols_pattern_is_regex"),
            ),
            (
                "symbols",
                "pattern looks like a regex (found '|') — symbols searches symbol names, not text",
                Some("symbols_pattern_is_regex"),
            ),
            (
                "read_file",
                "end_line provided without start_line — hint: Pass start_line (end_line defaults \
                 to start_line+49), or pass both for an explicit range.",
                Some("missing_required_param"),
            ),
            ("doc", body_edits_heading, Some("missing_required_param")),
            (
                "doc",
                "body_edits[2]: missing required 'action' field — hint: Allowed actions: \
                 replace, insert_before, insert_after, remove, edit.",
                Some("missing_required_param"),
            ),
        ];
        for (tool, msg, want) in cases {
            assert_eq!(
                normalize_err_family(tool, msg),
                want,
                "tool={tool} msg={msg}"
            );
        }

        // Tool scope: the regex advisory is `symbols`'s own, so another tool saying the same
        // words is not attributed to it.
        assert_ne!(
            normalize_err_family("grep", "pattern looks like a regex (found '|') — x"),
            Some("symbols_pattern_is_regex"),
            "symbols_pattern_is_regex is scoped to the symbols tool"
        );
    }
    /// The 2026-11-02 audit's NULL head: 119 of 1,113 non-success rows had no family. These are the
    /// shapes with three or more rows. Each message embeds data (a path, a parameter name) that an
    /// earlier substring rule could claim, so the hostile cases below put rule keywords in that data.
    #[test]
    fn the_shapes_of_the_2026_11_02_null_head_have_a_family() {
        let doc_symbol_null = "the language server answered textDocument/documentSymbol with null for \
                               /home/x/src/a.rs on every attempt for 1007 ms — hint: null means the \
                               server has not answered, not that the file has no symbols — rust-analyzer \
                               sends it while it reloads its workspace. Retry shortly.";
        let cases = [
            ("edit_code", doc_symbol_null, Some("lsp_document_symbol_null")),
            (
                "references",
                "the language server answered textDocument/documentSymbol with null for \
                 /home/x/src/agent/mod.rs on every attempt for 40113 ms — hint: null means the \
                 server has not answered",
                Some("lsp_document_symbol_null"),
            ),
            // Hostile path: keywords of other rules inside the data.
            (
                "edit_code",
                "the language server answered textDocument/documentSymbol with null for \
                 /p/symbol not found index is locked LSP server disconnected.rs on every attempt for \
                 1007 ms — hint: null means the server has not answered",
                Some("lsp_document_symbol_null"),
            ),
            (
                "doc",
                "refusing to write an artifact rooted under the system temp dir (/tmp) into the \
                 shared persistent catalog — this is how probe/test runs pollute the catalog — hint: \
                 Use an isolated catalog (under the temp dir, or in-memory) for tests.",
                Some("artifact_rooted_in_temp"),
            ),
            (
                "grep",
                "'output_mode' is not a parameter of grep — 'count' was not applied — hint: grep's \
                 own spelling is mode=\"files\". Nothing was searched.",
                Some("param_not_applied"),
            ),
            (
                "grep",
                "'symbol not found' is not a parameter of grep — 'files' was not applied — hint: x",
                Some("param_not_applied"),
            ),
            (
                "edit_file",
                "edits array is mutually exclusive with top-level heading/action — hint: Use either \
                 edits=[] for batch mode, or heading+action for single edit.",
                Some("mutually_exclusive_params"),
            ),
            (
                "doc",
                "ops must be an object — hint: Leaf op shape is `{field: {op: value}}`, e.g. \
                 `{\"kind\": {\"eq\": \"tracker\"}}`.",
                Some("invalid_param_shape"),
            ),
            (
                "read_file",
                "start_line \"two\" is not a line number — hint: Pass start_line as an integer >= 1, \
                 e.g. start_line=140, end_line=160.",
                Some("invalid_param_shape"),
            ),
            (
                "edit_file",
                "edits could not be read as an array of edit objects: it is a string that is not \
                 valid JSON (expected value at line 1 column 3); the call has no `path` either, \
                 which may sit inside the broken string — hint: Send `edits` as a JSON array.",
                Some("invalid_param_shape"),
            ),
            (
                "edit_file",
                "invalid action \"append\"; expected one of: replace, insert_before, insert_after, \
                 remove, edit — hint: Use action=\"edit\" with old_string + new_string.",
                Some("unknown_enum_value"),
            ),
            (
                "doc",
                "body_edits[0]: invalid action \"insert\"; expected one of: replace, insert_before, \
                 insert_after, remove, edit — hint: Use action=\"edit\".",
                Some("unknown_enum_value"),
            ),
            (
                "doc",
                "doc(action=\"update\") was given nothing to change — hint: Pass patch={...} naming \
                 at least one of status, title, owners, tags, topic, time_scope, extra, body, \
                 body_edits, params.",
                Some("missing_required_param"),
            ),
            (
                "doc",
                "start_line/end_line are file lines (the numbers grep and preview.headings[].line \
                 report), but 1 is outside this document's body, which spans lines 17-48 \
                 (frontmatter_lines: 16).",
                Some("invalid_line_range"),
            ),
            // Not widened past what was measured: a bare message with no shape stays unclassified.
            ("symbols", "unsupported language", None),
            ("call_graph", "disk I/O error", None),
        ];
        for (tool, msg, want) in cases {
            assert_eq!(
                normalize_err_family(tool, msg),
                want,
                "tool={tool} msg={msg}"
            );
        }
    }

    /// The coupling that silently freezes the corpus: `backfill_legacy_rows` skips
    /// a DB whose stored marker already matches, so one that ran the backfill never
    /// re-runs it. Under the old hand-maintained `BACKFILL_VERSION`, extending
    /// `normalize_err_family` without also editing that integer left every live
    /// DB's historical rows NULL, and new families tagged only future rows.
    ///
    /// This proves the *mechanism* re-runs on a marker mismatch. It does NOT prove
    /// the marker moves when the taxonomy grows — that is
    /// `err_families_lists_exactly_what_the_classifier_can_emit` plus
    /// `extending_the_taxonomy_moves_the_backfill_fingerprint`, and that pair is
    /// what actually closed BL-4. Said explicitly because the previous version of
    /// this test was mistaken for coverage of the bug it structurally could not
    /// see: it seeded below the constant, which makes the backfill run
    /// unconditionally, so the probe family filled either way.
    #[test]
    fn backfill_reruns_when_the_stored_marker_does_not_match() {
        let dir = TempDir::new().unwrap();
        let conn = open_db(dir.path()).unwrap();
        conn.execute(
            "INSERT INTO tool_calls (tool_name, latency_ms, outcome, error_msg, project_root, err_family) \
             VALUES ('read_file', 5, 'recoverable_error', 'path segment ''summary'' not found', '/repo', NULL)",
            [],
        )
        .unwrap();

        // A marker from an older taxonomy — here one of the pre-fingerprint
        // sequential versions, which is the state every real usage.db is in.
        conn.execute_batch("PRAGMA user_version = 4;").unwrap();
        drop(conn);

        let conn = open_db(dir.path()).unwrap();
        let fam: Option<String> = conn
            .query_row("SELECT err_family FROM tool_calls", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            fam.as_deref(),
            Some("json_path_key_miss"),
            "a DB whose stored marker differs from the current taxonomy fingerprint \
             must re-classify its historical rows on open"
        );

        let stamped: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            stamped,
            err_family_fingerprint(),
            "and must then be stamped with the current fingerprint, so the next open \
             is the cheap no-op this gate exists to be"
        );
    }
    /// `backfill_legacy_rows` runs whenever the stored marker differs from this build's fingerprint.
    /// Builds with different fingerprints share one file, so it re-runs on every flip, and each run
    /// must find "no work" without reading the table. Measured 2026-11-11 on a copy of a 295 MB,
    /// 120,562-row `usage.db`, pages evicted: the `UPDATE` took about 2.6 s with a full `SCAN`
    /// (the same order as the 2.2 to 3.3 s `update_scan_ms` values in `usage-lock-holds.log`) and
    /// 0.4 ms once a partial index served it.
    /// (docs/boxes/quality/bugs/2026-12-01-binaries-of-different-err-family-fingerprints-share-one.md)
    #[test]
    fn the_backfill_scans_are_served_by_partial_indexes() {
        fn plan(conn: &Connection, sql: &str, args: &[&str]) -> String {
            let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let rows = stmt
                .query_map(rusqlite::params_from_iter(args.iter()), |r| {
                    r.get::<_, String>(3)
                })
                .unwrap();
            rows.map(|r| r.unwrap()).collect::<Vec<_>>().join(" | ")
        }
        fn assert_both_use_an_index(conn: &Connection, when: &str) {
            for (label, sql, args) in [
                ("fill project_root", BACKFILL_FILL_ROOT_SQL, &["/repo"][..]),
                ("find unclassified rows", BACKFILL_UNCLASSIFIED_SQL, &[][..]),
            ] {
                let plan = plan(conn, sql, args);
                assert!(
                    plan.contains("USING INDEX") || plan.contains("USING COVERING INDEX"),
                    "{when}: the backfill statement that does `{label}` must be served by an \
                 index, so a flip between builds does not scan the whole table; plan: {plan}"
                );
            }
        }

        let dir = TempDir::new().unwrap();
        let conn = open_db(dir.path()).unwrap();
        assert_both_use_an_index(&conn, "on a fresh database");

        // A file created by a build without these indexes gets them on the next open.
        conn.execute_batch(
            "DROP INDEX idx_tool_calls_unrooted; DROP INDEX idx_tool_calls_unclassified;",
        )
        .unwrap();
        drop(conn);
        let conn = open_db(dir.path()).unwrap();
        assert_both_use_an_index(&conn, "after re-opening a file that lacks them");
    }

    /// `write_record` runs the retention sweep after EVERY insert, and the sweep looks for work
    /// that is normally absent: a row older than 30 days. With no index on `called_at` it is a
    /// full `SCAN tool_calls`. On a 295 MB, 120,562-row file the same predicate as a `SELECT
    /// count(*)` took 5.6 s, 2.4 s, 0.51 s and 0.05 s on four runs in a row (cold to warm), and
    /// `usage-lock-holds.log` shows 879 sweeps of 250 ms or more in 26 hours (p50 2.7 s, max
    /// 20 s, 2,478 s in total), nearly all with `deleted=0`. A scan that holds the write lock
    /// for seconds across ~35 server processes is the mechanism the bug names for dropped rows.
    /// Both statements must be served by the index, with and without the pika exemption.
    /// (docs/boxes/quality/bugs/2026-11-22-concurrent-calls-that-carry-a-workspace-pin-leave-no-usage.md, hypothesis 10)
    #[test]
    fn the_retention_sweeps_are_served_by_the_called_at_index() {
        fn plan(conn: &Connection, sql: &str) -> String {
            let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let rows = stmt.query_map([], |r| r.get::<_, String>(3)).unwrap();
            rows.map(|r| r.unwrap()).collect::<Vec<_>>().join(" | ")
        }
        fn assert_all_use_the_index(conn: &Connection, when: &str) {
            for (label, sql, index) in [
                (
                    "without a pika_observations table",
                    RETENTION_SWEEP_SQL,
                    "idx_tool_calls_called_at",
                ),
                (
                    "sparing rows pika_observations points at",
                    RETENTION_SWEEP_SPARING_PIKA_SQL,
                    "idx_tool_calls_called_at",
                ),
                (
                    "of concept_searches",
                    CONCEPT_RETENTION_SWEEP_SQL,
                    "idx_concept_searches_called_at",
                ),
            ] {
                let plan = plan(conn, sql);
                assert!(
                    plan.contains(index),
                    "{when}: the retention sweep {label} must be served by the called_at \
                     index, so a call does not scan the whole table while it holds the write \
                     lock; plan: {plan}"
                );
            }
        }

        let dir = TempDir::new().unwrap();
        let conn = open_db(dir.path()).unwrap();
        // The plugin owns this table; only its name and `tool_call_id` matter to the plan.
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS pika_observations \
                 (id INTEGER PRIMARY KEY, tool_call_id INTEGER NOT NULL);",
        )
        .unwrap();
        assert_all_use_the_index(&conn, "on a fresh database");

        // A file created by a build without the index gets it on the next open.
        conn.execute_batch(
            "DROP INDEX IF EXISTS idx_tool_calls_called_at; \
             DROP INDEX IF EXISTS idx_concept_searches_called_at;",
        )
        .unwrap();
        drop(conn);
        let conn = open_db(dir.path()).unwrap();
        assert_all_use_the_index(&conn, "after re-opening a file that lacks it");
    }

    /// BL-4. The classifier's emittable families existed only as return values in
    /// an if-chain, so nothing could enumerate them — which is why the backfill
    /// gate had to be a hand-maintained integer, and why extending the taxonomy
    /// without also editing that integer silently froze every already-backfilled
    /// DB's history. No error, no warning, no failing test.
    ///
    /// This is the guard that deletes the human step. The const and the classifier
    /// are pinned to each other in BOTH directions by reading this file's own
    /// source, so a new arm cannot ship without appearing in `ERR_FAMILIES` — and
    /// appearing there changes the fingerprint the gate derives from it.
    #[test]
    fn err_families_lists_exactly_what_the_classifier_can_emit() {
        const SRC: &str = include_str!("db.rs");
        // Scan the classifier only, never this test module: a `return Some("…")`
        // written in a test would otherwise read as a family.
        let classifier = SRC
            .split("mod tests {")
            .next()
            .expect("source is non-empty");

        let re = regex::Regex::new("return Some\\(\"([a-z0-9_]+)\"\\)").unwrap();
        let emitted: std::collections::BTreeSet<&str> = re
            .captures_iter(classifier)
            .map(|c| c.get(1).unwrap().as_str())
            .collect();
        assert!(
            !emitted.is_empty(),
            "the source scan found no families at all — the classifier's shape changed \
             and this guard is now vacuous, which is worse than a failing assert"
        );

        let listed: std::collections::BTreeSet<&str> = ERR_FAMILIES.iter().copied().collect();
        assert_eq!(
            emitted, listed,
            "ERR_FAMILIES must equal the set normalize_err_family returns — add the new \
             arm's family to the const, which is what re-runs the backfill on every DB"
        );

        assert_eq!(
            ERR_FAMILIES.len(),
            listed.len(),
            "ERR_FAMILIES must not repeat a family — the fingerprint is multiplicity-sensitive"
        );
        let mut sorted = ERR_FAMILIES.to_vec();
        sorted.sort_unstable();
        assert_eq!(
            ERR_FAMILIES,
            sorted.as_slice(),
            "keep ERR_FAMILIES sorted so a pure reordering cannot change the fingerprint"
        );
    }
    /// The dispatcher's pre-tool refusals each embed data a substring rule further down the
    /// classifier could claim: a project path, a holder name, a tool name. The fixed prefix has to
    /// decide first. The hostile fragments below are the ones that re-routed other families before
    /// (`heading … not found`, `index is locked`).
    #[test]
    fn the_dispatcher_refusals_have_a_family_whatever_their_data_says() {
        let hostile = "/tmp/heading Fix not found/index is locked";
        let cases: Vec<(&str, String, &str)> = vec![
            (
                "create_file",
                format!(
                    "File writes are disabled: the active project is {hostile} and it was activated \
                 read-only. To write somewhere else without disturbing it, pass workspace='x'"
                ),
                "write_blocked_read_only",
            ),
            (
                "create_file",
                format!(
                    "File writes are disabled for {hostile}: security.file_write_enabled is false in \
                 its .codescout/project.toml"
                ),
                "write_blocked_by_config",
            ),
            (
                "create_file",
                "File writes are disabled for this project. To write somewhere else, pass workspace=x"
                    .to_string(),
                "write_blocked_cause_unknown",
            ),
            (
                "semantic_search",
                format!("Indexing tools are disabled by security.indexing_enabled = false in {hostile}"),
                "indexing_disabled",
            ),
            (
                "create_file",
                "timed out waiting for in-process write lock — hint: Another tool call is holding it"
                    .to_string(),
                "write_lock_unavailable",
            ),
            (
                "edit_file",
                format!("write lock held by codescout:{hostile} edit_file — hint: Held for 3s"),
                "write_lock_unavailable",
            ),
            (
                "create_file",
                "another codescout instance is writing to this project — hint: retry".to_string(),
                "write_lock_unavailable",
            ),
            (
                "create_file",
                format!("ack handle was minted by '{hostile}', not 'edit_file'"),
                "ack_handle_refused",
            ),
            (
                "create_file",
                format!(
                    "{hostile} changed since create_file refused to overwrite it, so the kept write \
                           was not replayed — hint: Read the file again, then send create_file(path=..., \
                           content=..., overwrite=true) or edit it."
                ),
                "ack_replay_file_changed",
            ),
            (
                "slow_test_tool",
                format!(
                    "Tool '{hostile}' timed out after 60s. \
                     Increase tool_timeout_secs in .codescout/project.toml if needed."
                ),
                "tool_timeout",
            ),
            (
                "index is locked",
                format!("unknown tool: '{hostile}'"),
                "unknown_tool",
            ),
        ];
        for (tool, msg, family) in cases {
            assert_eq!(
                normalize_err_family(tool, &msg),
                Some(family),
                "the fixed prefix must decide, whatever the data after it says: {msg}"
            );
        }
    }

    /// The other half of BL-4's fix, and the half the old test could not express:
    /// growing the taxonomy must move the marker *by itself*. With a hand-edited
    /// integer this was a convention; derived from `ERR_FAMILIES` it is arithmetic.
    #[test]
    fn extending_the_taxonomy_moves_the_backfill_fingerprint() {
        let mut extended = ERR_FAMILIES.to_vec();
        extended.push("a_newly_added_family");
        extended.sort_unstable();

        assert_ne!(
            fingerprint_families(&extended),
            err_family_fingerprint(),
            "adding an arm must change the stored marker, or every already-backfilled \
             DB keeps its historical rows unclassified"
        );

        // Renaming one family must move it too — a same-size taxonomy is still a
        // different taxonomy, and the old sequential scheme could not see that
        // either without a human noticing.
        let mut renamed = ERR_FAMILIES.to_vec();
        renamed[0] = "renamed_first_family";
        renamed.sort_unstable();
        assert_ne!(
            fingerprint_families(&renamed),
            err_family_fingerprint(),
            "re-mapping a family must change the stored marker"
        );
    }

    /// The fingerprint is PERSISTED, so its stability is part of the contract: if
    /// the hash changed between builds, every DB would re-run the backfill on every
    /// open, forever, and nothing would say why.
    ///
    /// Pinned against a fixed vector rather than against `ERR_FAMILIES`, so adding a
    /// family is a one-line change here — while an accidental rewrite of the hash
    /// itself still fails.
    #[test]
    fn the_family_fingerprint_is_stable_odd_and_never_zero() {
        assert_eq!(
            fingerprint_families(&["a"]),
            fingerprint_families(&["a"]),
            "the same input must fingerprint identically"
        );
        assert_eq!(
            fingerprint_families(&["a"]),
            0x1292_6369,
            "FNV-1a over \"a\\n\", halved and forced odd — changing the hash \
             implementation re-runs the backfill on every DB in existence"
        );

        // A separator has to be mixed in, or a list boundary is invisible.
        assert_ne!(
            fingerprint_families(&["ab", "c"]),
            fingerprint_families(&["a", "bc"]),
            "concatenating the families without a separator loses list boundaries"
        );

        let current = err_family_fingerprint();
        assert!(
            current > 0,
            "`PRAGMA user_version` is signed, and 0 means `never backfilled` — a \
             fingerprint that is negative or zero is not a usable marker"
        );
        assert_eq!(
            current % 2,
            1,
            "the marker is forced odd so it can never be 0"
        );
    }

    /// A door row is `call:<tool>`, but the message is classified by the tool it called, as the
    /// write path does (`door::record_call`): else the backfill leaves a family empty, or gives it
    /// another one, the day a rule keyed on a tool name matches that tool (residual
    /// `2026-11-19-test-strength-and-classification-minors-deferred-from-the`). The rule used here is
    /// keyed on `read_file`; the door calls only `doc` today, and no `doc` rule exists yet.
    #[test]
    fn the_backfill_classifies_a_door_row_by_the_tool_it_called() {
        let msg = "section \"a\" spans 9 lines — exceeds inline threshold";
        // The precondition: the rule is tool-keyed, so the prefixed name must not match it.
        assert!(normalize_err_family("read_file", msg).is_some());
        assert!(normalize_err_family("call:read_file", msg).is_none());

        let dir = TempDir::new().unwrap();
        let conn = open_db(dir.path()).unwrap();
        conn.execute(
            "INSERT INTO tool_calls (tool_name, latency_ms, outcome, error_msg, project_root, err_family) \
             VALUES ('call:read_file', 5, 'recoverable_error', ?1, '/repo', NULL)",
            params![msg],
        )
        .unwrap();
        conn.execute_batch("PRAGMA user_version = 0;").unwrap();
        drop(conn);

        let conn = open_db(dir.path()).unwrap();
        let fam: Option<String> = conn
            .query_row("SELECT err_family FROM tool_calls", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fam.as_deref(), normalize_err_family("read_file", msg));
    }

    #[test]
    fn backfill_fills_project_root_and_err_family_once() {
        let dir = TempDir::new().unwrap();
        // First open runs the backfill on an empty DB and stamps user_version.
        let conn = open_db(dir.path()).unwrap();

        // Simulate legacy rows: friction columns NULL, but error_msg retained.
        conn.execute(
            "INSERT INTO tool_calls (tool_name, latency_ms, outcome, error_msg, project_root, err_family) VALUES \
             ('read_file', 5, 'recoverable_error', 'source range overlaps named symbol(s): foo', NULL, NULL), \
             ('edit_file', 5, 'recoverable_error', 'Use edit_markdown for markdown files', NULL, NULL), \
             ('symbols',   5, 'success', NULL, NULL, NULL)",
            [],
        )
        .unwrap();
        // Roll the marker back to simulate a pre-backfill DB, then re-open.
        conn.execute_batch("PRAGMA user_version = 0;").unwrap();
        drop(conn);

        let conn = open_db(dir.path()).unwrap();

        let pr_nulls: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tool_calls WHERE project_root IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(pr_nulls, 0, "project_root backfilled for every row");

        let fam = |tool: &str| -> Option<String> {
            conn.query_row(
                "SELECT err_family FROM tool_calls WHERE tool_name = ?1",
                [tool],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(
            fam("read_file").as_deref(),
            Some("il1_read_overlaps_symbol")
        );
        assert_eq!(
            fam("edit_file").as_deref(),
            Some("il5_edit_markdown_routing")
        );
        assert_eq!(fam("symbols"), None, "no error_msg → family stays NULL");

        // Idempotent: a third open is a no-op and does not error.
        drop(conn);
        let conn = open_db(dir.path()).unwrap();
        let still_null: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tool_calls WHERE project_root IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(still_null, 0);
    }
}
