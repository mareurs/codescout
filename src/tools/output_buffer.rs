//! Session-scoped, in-memory LRU buffer for command output.
//!
//! Stores stdout/stderr from `run_command` calls and returns opaque
//! handles (`@cmd_<8hex>`) that the LLM can pass to future tools.

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::RecoverableError;
use crate::retrieval::sync::content_hash;
use anyhow::Result;
use regex::Regex;
use tempfile::NamedTempFile;

/// The ONE line-addressable coordinate space for a buffer handle.
///
/// `@tool_*` payloads are stored as compact JSON. Both readers pretty-print them so
/// `start_line`/`end_line` navigation is useful, then materialize escaped newlines so a
/// multi-line string VALUE — an artifact `body`, a captured stdout, a symbol body — becomes
/// addressable lines instead of one collapsed line.
///
/// **This must have exactly one implementation, and the reason is measured.** `grep` and
/// `read_file` derived it separately and drifted by a single `.replace()`, so one handle
/// denoted two line spaces with no field saying so. A line cited by one tool addressed a
/// *different line* in the other — silently, and successfully, for any citation below the
/// un-expanded line count; `0 lines` above it. A third copy had also grown inside a test,
/// which is what turned a two-site fix into this function.
/// BUG `docs/issues/archive/2026-09-15-grep-and-read-file-number-one-buffer-handle-differently.md`
///
/// **Search-and-address text ONLY — never re-parse the result.** Expansion puts a bare
/// newline inside a JSON string literal, so the output is deliberately not valid JSON.
/// `read_file`'s `json_path` branch runs *before* this, against the un-expanded pretty text,
/// for exactly that reason; hoisting this call above it breaks every `json_path` read on a
/// buffer holding a multi-line value.
pub(crate) fn line_addressable_text(handle: &str, raw: String) -> String {
    if !handle.starts_with("@tool_") {
        return raw;
    }
    serde_json::from_str::<serde_json::Value>(&raw)
        .ok()
        .and_then(|v| serde_json::to_string_pretty(&v).ok())
        .map(|pretty| pretty.replace("\\n", "\n"))
        .unwrap_or(raw)
}

/// A file's modification time in ms since the epoch: the unit a whole-file `@file_*` entry's
/// `timestamp` is kept in and `get_with_refresh_flag` compares. `None` when it cannot be
/// stat'ed. A reader of a real file takes this BEFORE reading and hands it to
/// [`OutputBuffer::store_file_read`].
pub(crate) fn file_mtime_ms(path: &Path) -> Option<u64> {
    std::fs::metadata(path).ok().map(|meta| mtime_ms_of(&meta))
}

/// `meta`'s modification time in ms since the epoch, 0 when the platform does not report one.
fn mtime_ms_of(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The stamp a whole-file `@file_*` entry gets for text read under `mtime`: that mtime, capped
/// at the wall clock `now` (both ms since the epoch). An unknown mtime stamps 0, so the next read
/// of the handle re-checks the file.
///
/// The cap is what keeps a FUTURE mtime (clock skew, `touch -d tomorrow`, an archive from a
/// machine ahead) from hiding every later edit: stamped with it, an ordinary edit's mtime (now)
/// is below the stamp, and `get_with_refresh_flag` refreshes only when the mtime passes it.
/// Measured on review M (2026-10-07): the handle kept serving the pre-edit text with no notice
/// until the path was read again, where baseline (which stamped the clock) followed the edit.
/// For a file at a future mtime the handle re-reads it on every read until the clock passes it,
/// as baseline did. Below the clock the cap changes nothing, so the stale-write rule
/// ([`OutputBuffer::store_file_read`]) compares real mtimes as before.
fn capped_stamp(mtime: Option<u64>, now: u64) -> u64 {
    mtime.unwrap_or(0).min(now)
}

/// The wall clock in ms since the epoch, the unit every entry `timestamp` is kept in.
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
/// Whether a process with `pid` exists. Signal 0 delivers nothing and only checks.
#[cfg(unix)]
fn pid_alive(pid: u32) -> bool {
    // SAFETY: `kill` with signal 0 performs only the existence/permission check.
    unsafe { libc::kill(pid as i32, 0) == 0 }
}

/// Without a way to ask, assume the server is alive: a record kept too long is
/// harmless, a record swept from under a live server is not.
#[cfg(not(unix))]
fn pid_alive(_pid: u32) -> bool {
    true
}

/// The directory whose `codescout-bg-*.log` files the loose-log sweep may reclaim: the OS
/// temp directory in a server, `None` in a test build. A test that spawns a background job
/// reaches the housekeeping, and a scan of the real temp directory from there would delete
/// the logs of other people's sessions; a test that wants the sweep passes a directory of its
/// own through `OutputBuffer::with_log_dir`. `cfg!(test)` holds only in this crate's own unit
/// tests: an integration test under `tests/` links the library built without it, so a buffer
/// it builds gets the production behaviour (`Some(std::env::temp_dir())`).
fn default_log_dir() -> Option<PathBuf> {
    if cfg!(test) {
        None
    } else {
        Some(std::env::temp_dir())
    }
}

/// The once-per-server housekeeping of background-job files, in order: stale records (and
/// the logs they name), finished jobs' logs past their lifetime, then, when `log_dir` is
/// `Some`, the loose logs that no record names and the side files of a background pipe
/// (`codescout-unfiltered-*`, `codescout-producer-status-*`, `codescout-tee-pid-*`) that a
/// killed server left. Never fails: every step ignores its errors.
///
/// The two record-linked sweeps run only when `record_dir` is owner-only
/// (`is_private_dir`, the test `write_record` applies): the directory name is fixed and
/// predictable, so another user may have made it, and a record they planted there could
/// name one of OUR logs. The loose sweep still reads that directory's records, because a
/// recorded path only ever makes a file be kept. The `recorded` set is read AFTER the record
/// sweeps, so a log whose record `sweep_stale` just removed is judged as loose in this pass.
///
/// With `log_dir` `None` the two record-linked sweeps still run, with the OS temp directory
/// as the directory a record's `log_path` must sit in; only the loose sweep, which lists a
/// directory, is skipped. The record-linked sweeps are safe in a test build: they act only
/// on records in the shared test record dir, which name only logs that test runs spawned,
/// never on a file found by listing the temp directory.
fn run_housekeeping(record_dir: &Path, log_dir: Option<&Path>) {
    use crate::tools::job_record::{
        is_private_dir, recorded_log_paths, sweep_logs, sweep_loose_logs, sweep_loose_side_files,
        sweep_stale, LOG_GRACE_AFTER_DELIVERY, LOG_MAX_AGE, RECORD_MAX_AGE,
    };
    let guard_dir = log_dir.map_or_else(std::env::temp_dir, Path::to_path_buf);
    let (mut records, mut logs) = (0, 0);
    if is_private_dir(record_dir) {
        records = sweep_stale(record_dir, &guard_dir, RECORD_MAX_AGE, pid_alive);
        logs = sweep_logs(
            record_dir,
            &guard_dir,
            LOG_GRACE_AFTER_DELIVERY,
            LOG_MAX_AGE,
        );
    }
    let mut loose = 0;
    if let Some(log_dir) = log_dir {
        let recorded = recorded_log_paths(record_dir);
        let open = crate::platform::open_file_paths();
        let min_age = loose_min_age(open.is_some());
        loose = sweep_loose_logs(log_dir, &recorded, min_age, open.as_ref());
        // The side files of a background pipe are named by no record: a server killed before
        // its job ended leaves them. A running job holds only its capture open, so they wait
        // a whole record retention whatever the open-file scan said.
        loose += sweep_loose_side_files(log_dir, RECORD_MAX_AGE, open.as_ref());
    }
    tracing::debug!(records, logs, loose, "background housekeeping done");
}

/// The age a loose log must reach before the loose sweep takes it. Without the open-file
/// scan (`open_known` false) a running job's log cannot be told from an abandoned one, so
/// only a log older than a whole record retention is taken.
fn loose_min_age(open_known: bool) -> std::time::Duration {
    use crate::tools::job_record::{LOG_MAX_AGE, RECORD_MAX_AGE};
    if open_known {
        LOG_MAX_AGE
    } else {
        RECORD_MAX_AGE
    }
}

/// How a `@file_*` store finds the entry it may reuse ([`OutputBuffer::store_file_inner`]).
enum FileStore {
    /// The WHOLE text of the file at `source`, by a reader that observed the file's mtime as
    /// `read_mtime` before reading it. `now_mtime` is the file's mtime at store time.
    Whole {
        source: PathBuf,
        read_mtime: Option<u64>,
        now_mtime: Option<u64>,
    },
    /// A synthetic `@…` view (the `memory` tool's filtered view of a topic), reused only when
    /// byte-identical. It never refreshes: no file is behind it.
    Snapshot,
}

/// A single buffered command result.
#[derive(Debug, Clone)]
pub struct BufferEntry {
    pub command: String,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
    /// For a whole-file `@file_*` entry (`source_path` set): the file's mtime in ms, as
    /// observed BEFORE the read that produced `stdout`, capped at the clock ([`capped_stamp`]);
    /// `get()` refreshes once the file's mtime passes it. For every other entry: when it was
    /// stored, in ms since the epoch.
    pub timestamp: u64,
    /// Set only for `@file_*` entries. Enables mtime-based auto-refresh in `get()`.
    pub source_path: Option<PathBuf>,
    /// SHA-256 of the content `store_tool` was given (before any cut to the byte budget), set
    /// only for `@tool_*` entries (content-dedup key).
    /// `None` for every other store kind — the type encodes the store_tool-only scope.
    pub content_hash: Option<String>,
    /// `Some(_)` when `stdout` holds only a **prefix** of what was captured;
    /// `None` when it is complete.
    ///
    /// Before this field existed, a truncated buffer was indistinguishable from a
    /// complete one at every read: `grep -c` over the missing tail returned `0`,
    /// byte-identical to genuinely absent, and a hash of the prefix was a
    /// valid-looking wrong digest. The response carried `unfiltered_truncated:
    /// true`, but that lives on the *response*, not on the buffer — so any later
    /// read of the handle, in any tool or any turn, had nothing to consult.
    ///
    /// BUG docs/issues/archive/2026-08-27-unfiltered-output-lines-counts-the-source-not-the-buffer.md
    pub truncated: Option<Truncation>,
    /// The same record for `stderr`, which only the pool's byte budget cuts
    /// ([`OutputBuffer::store_truncated`]). The `.err` form of the handle reports it.
    pub stderr_truncated: Option<Truncation>,
    /// SHA-256 of the WHOLE text, set for `@file_*` entries only. A whole-file entry: the text
    /// the handle last served, so a store or a read can tell a changed file from an unchanged one
    /// (`refresh_pending`) even when `stdout` holds no copy. A snapshot: the content it was given
    /// before any cut, its dedup key. Computed outside the pool's lock.
    text_hash: Option<String>,
    /// A whole-file entry that holds no text: demoted to keep the pool under its byte limit, or
    /// born bigger than one entry may hold. `stdout` is empty; the id, path, stamp and
    /// `text_hash` stay, and every read takes the text from disk without retaining it.
    demoted: bool,
}

/// How much of a capture a truncated buffer actually holds.
///
/// Both numbers are recorded at store time rather than one being derived at read
/// time from the buffer's own bytes. Deriving `kept_lines` by counting the stored
/// lines and discounting a sentinel would make the report a function of the
/// artifact it describes — and the sentinel is appended by this same mechanism, so
/// an off-by-one there would be invisible in exactly the direction that matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Truncation {
    /// Lines of real content in the buffer, EXCLUDING the appended sentinel.
    pub kept_lines: usize,
    /// Lines in the original, untruncated capture. A LOWER BOUND when `source_cut`.
    pub total_lines: usize,
    /// The source stream went on past what was read (a capture file at its bound, a producer that
    /// a filter's early exit stopped), so nobody knows its length and `total_lines` counts only
    /// the lines read.
    pub source_cut: bool,
}

/// Leading token of the marker appended as the last line of a truncated buffer.
///
/// Distinctive on purpose: it is injected into a data buffer, so it must not
/// plausibly collide with real output a caller might grep for.
pub const TRUNCATION_SENTINEL_PREFIX: &str = "--- codescout: BUFFER TRUNCATED";

/// The marker line appended to a truncated buffer, and the text of the notice
/// attached when one is read.
///
/// One function for both so the two can never disagree — the failure this whole
/// mechanism exists to prevent is *two adjacent numbers describing different
/// things*, and shipping the sentinel and the notice as separate format strings
/// would have reproduced it one layer down.
pub fn truncation_marker(t: Truncation) -> String {
    let (kept, total) = (t.kept_lines, t.total_lines);
    let counts = if t.source_cut {
        format!("{kept} of at least {total} lines kept: the stream went on past what was read")
    } else {
        format!(
            "{kept} of {total} lines kept, {} omitted",
            total.saturating_sub(kept)
        )
    };
    format!(
        "{TRUNCATION_SENTINEL_PREFIX}: {counts}. Every read of this buffer answers about the prefix \
         only — a search that finds nothing here has NOT shown the tail does not contain it, and a \
         hash of it is a valid-looking wrong digest. ---"
    )
}

/// The notice a read of the handle `id` carries for the cut `t`: one format for every site, the
/// handle's reads ([`OutputBuffer::truncation_notice`]) and a store's own caller.
pub fn cut_notice(id: &str, t: Truncation) -> String {
    format!("⚠ {id} {}", truncation_marker(t))
}

/// The most bytes the pool may hold (the `stdout` and `stderr` of every entry), and its
/// default: 128 MiB. **Chosen, not measured** — no measurement backs this number. A lower limit
/// can be set with [`OutputBuffer::with_byte_limit`]; a higher one is clamped to this, so no
/// setting can raise it. One entry holds at most HALF the limit ([`OutputBuffer::entry_cap`]):
/// an entry of the whole limit left no other handle holding text, and the next small store
/// evicted it in turn.
///
/// Before it the pool capped entries, not bytes: twelve 5 MB files read by range kept 62.9 MB,
/// and 50 large files could fill memory (ADR 2026-10-08, *Consequences*).
// cap-class: RESULT_CAP output_buffer.pool_bytes — probed
pub(crate) const MAX_POOL_BYTES: usize = 128 * 1024 * 1024;

/// The lowest byte limit a setting can give the pool: 1 MiB, so one entry may hold 512 KiB.
/// Chosen, not measured. A lower setting is raised to it, with a warning. It holds the
/// truncation marker with room to spare and keeps a compacted test run (whose raw streams fit
/// the inline limit) whole. The tee capture is not inline-sized (it keeps the line that empties
/// its budget, however long), so the pool can cut it, and its response says so.
pub(crate) const MIN_POOL_BYTES: usize = 1024 * 1024;
const _: () = assert!(MIN_POOL_BYTES / 2 > crate::tools::INLINE_MAX_RESPONSE_LEN);

/// The largest background-job log `read_file` and `grep` read whole into memory: 16 MiB.
/// Chosen, not measured. A log over it is refused with a route to `run_command` (`tail`, `grep`
/// on the handle read the file on disk and need no copy in memory), never returned cut, so no
/// reader mistakes a prefix for the whole log.
// cap-class: NOT_A_CAP — a read above it is refused whole and names run_command; nothing is returned truncated
pub(crate) const JOB_LOG_READ_LIMIT: u64 = 16 * 1024 * 1024;

/// The hint of a "buffer reference not found" refusal: every way a handle can go. A route
/// follows it at each site, chosen by the handle's kind ([`ref_gone_hint`]).
pub(crate) const REF_GONE: &str = "Buffer refs expire when the session resets. The pool also \
     drops its least recently used handle when it holds its maximum number of handles (50), and \
     its least recently used command, tool and memory-view handles to stay under its byte \
     limit. A @file_* handle also goes when its file is deleted or can no longer be read.";

/// The whole hint of a "buffer reference not found" refusal for `handle`: [`REF_GONE`], then the
/// route to a fresh ref. A `@file_*` handle came from a read of a file (or of a memory view), so
/// the route is to read it again; every other handle came from a call, so the route is to re-run
/// it. "Re-run the command" was the route for a deleted file's handle too, which names neither
/// the cause nor a way back.
pub(crate) fn ref_gone_hint(handle: &str) -> String {
    let route = if handle.starts_with("@file_") {
        "Read the file again with read_file (a memory view: read the memory topic again) to get \
         a fresh ref."
    } else {
        "Re-run the command to get a fresh ref."
    };
    format!("{REF_GONE} {route}")
}

/// The most times one read of a `@file_*` handle reads and hashes its file
/// ([`OutputBuffer::resolve`]). A read that finds the entry changed under it on its last allowed
/// pass serves the text it just read without storing it, instead of starting over again: a
/// file rewritten every ~9 ms with four readers made one read start over 100 times (review F2).
// cap-class: NOT_A_CAP — bounds the retries of one handle read's disk passes; the read still serves the whole file
pub(crate) const RESOLVE_READS: usize = 3;

/// The marked prefix of `text` that fits in `room` bytes, for an entry bigger than the pool's
/// byte budget: the longest run of WHOLE lines that fits beside the marker, then the marker
/// line. Whole lines, so line N of the prefix is line N of `text` for every line it keeps.
/// `total_lines` is the length of the capture `text` came from (more than `text`'s own when
/// `text` was already cut, in which case its marker is the last line and is never kept), and
/// `source_cut` says it is a lower bound ([`Truncation::source_cut`]).
///
/// A single line longer than `room` is not kept at all: a part of a line would make "K of N
/// lines kept" false.
fn marked_prefix(
    text: &str,
    room: usize,
    total_lines: usize,
    source_cut: bool,
) -> (String, Truncation) {
    // Room for the widest marker these numbers can give: `kept` and `omitted` are each at most
    // `total_lines`, so the marker for `kept == total_lines`, with `omitted`'s digits counted
    // as `total_lines`'s, and its newline, is never shorter.
    let widest = truncation_marker(Truncation {
        kept_lines: total_lines,
        total_lines,
        source_cut,
    })
    .len()
        + total_lines.to_string().len()
        + 1;
    let fit = room.saturating_sub(widest).min(text.len());
    let cut = text.as_bytes()[..fit]
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |i| i + 1);
    let prefix = &text[..cut];
    let t = Truncation {
        kept_lines: crate::util::text::count_lines(prefix),
        total_lines,
        source_cut,
    };
    (format!("{prefix}{}\n", truncation_marker(t)), t)
}

/// The streams of a `@cmd_*` entry cut to fit `max` bytes together, with the record of each
/// cut. `stderr`'s room is what `stdout` leaves, but at least half the limit; `stdout`'s room is
/// what `stderr` then holds. A stream is cut only past its room, so streams that fit together
/// are never cut. Each cut is a marked prefix ([`marked_prefix`]). `truncated` is the record
/// `stdout` already carries: a capture cut before it was stored keeps counting the lines of the
/// whole capture.
fn fit_streams(
    max: usize,
    stdout: String,
    stderr: String,
    truncated: Option<Truncation>,
) -> (String, String, Option<Truncation>, Option<Truncation>) {
    let stderr_room = max.saturating_sub(stdout.len()).max(max / 2);
    let (stderr, stderr_truncated) = if stderr.len() > stderr_room {
        let (cut, t) = marked_prefix(
            &stderr,
            stderr_room,
            crate::util::text::count_lines(&stderr),
            false,
        );
        (cut, Some(t))
    } else {
        (stderr, None)
    };
    let stdout_room = max - stderr.len();
    let (stdout, truncated) = if stdout.len() > stdout_room {
        let total = truncated.map_or_else(
            || crate::util::text::count_lines(&stdout),
            |t| t.total_lines,
        );
        let source_cut = truncated.is_some_and(|t| t.source_cut);
        let (cut, t) = marked_prefix(&stdout, stdout_room, total, source_cut);
        (cut, Some(t))
    } else {
        (stdout, truncated)
    };
    (stdout, stderr, truncated, stderr_truncated)
}

/// The bytes an entry holds, as `total_bytes` counts them.
fn entry_bytes(entry: &BufferEntry) -> usize {
    entry.stdout.len() + entry.stderr.len()
}

/// What [`OutputBuffer::resolve`] checks is unchanged between its two lock holds: the stamp,
/// whether the entry is demoted, and the hash of its text.
fn file_state(entry: &BufferEntry) -> (u64, bool, Option<String>) {
    (entry.timestamp, entry.demoted, entry.text_hash.clone())
}

/// A dangerous command held pending agent acknowledgment.
#[derive(Debug, Clone)]
pub struct PendingAckCommand {
    pub command: String,
    pub cwd: Option<String>,
    pub timeout_secs: u64,
    /// Carried so an ack re-dispatch honours it. Dropping it made
    /// `run_command(run_in_background: true)` on a dangerous command run
    /// FOREGROUND after the ack, with nothing saying so
    /// (`docs/issues/archive/2026-09-15-acking-a-dangerous-command-drops-run-in-background.md`).
    pub run_in_background: bool,
}
/// A pending out-of-scope write held for acknowledgment. Carries the full
/// original tool input so replay needs no re-sent content.
#[derive(Debug, Clone)]
pub struct PendingAckWrite {
    /// Minting tool name — guards against replaying a handle through a
    /// different write tool than the one that created it.
    pub tool_name: String,
    /// The original tool input, verbatim (includes the large content payload).
    pub input: serde_json::Value,
    /// Directory granted as a session write root when the handle is replayed.
    pub approve_dir: PathBuf,
    /// `Some(root)` marks a handle minted by a refusal that a `workspace=<root>` pin
    /// answers: a read-only activation. The server
    /// replays it by pinning the call to `root` (consent for that call alone),
    /// not by approving a directory, so the session state stays as it was.
    /// `None` is an out-of-scope-write handle, replayed by the tool itself.
    pub pin_root: Option<PathBuf>,
    /// `Some(guard)` marks a handle minted by `create_file` refusing an existing path. The
    /// server replays it with `overwrite=true`, after checking the file is still as the guard
    /// recorded it. Exclusive with `pin_root`.
    pub overwrite_guard: Option<OverwriteGuard>,
}

/// A pending acknowledgment — either a dangerous command or an out-of-scope
/// write. Both share the buffer's `pending_acks` LRU store and `@ack_` handles.
#[derive(Debug, Clone)]
pub enum PendingAck {
    Command(PendingAckCommand),
    Write(PendingAckWrite),
}
/// What an existing file looked like when `create_file` refused to overwrite it.
///
/// A handle that replays the refused write with `overwrite=true` must not replace a file that
/// changed in between: the caller agreed to replace THAT file, not whatever is there later.
/// Size and modification time are the identity; either differing makes the replay refuse.
#[derive(Debug, Clone)]
pub struct OverwriteGuard {
    pub path: PathBuf,
    pub len: u64,
    pub modified: Option<std::time::SystemTime>,
    /// `true` when the refusal was the shrink guard's: the replay then adds `force=true` as well
    /// as `overwrite=true`, because the caller is told how much the replacement would cut and
    /// the handle is how they agree to it.
    /// docs/issues/archive/2026-11-08-create-file-shrink-guard-refusal-makes-the-agent-resend-the-whole-write.md
    pub force: bool,
}

impl OverwriteGuard {
    /// Read the file's current identity, or `None` when it cannot be read.
    pub fn of(path: &std::path::Path) -> Option<Self> {
        let meta = std::fs::metadata(path).ok()?;
        Some(Self {
            path: path.to_path_buf(),
            len: meta.len(),
            modified: meta.modified().ok(),
            force: false,
        })
    }

    /// True while the file still has the size and modification time it had at the refusal.
    pub fn still_holds(&self) -> bool {
        Self::of(&self.path).is_some_and(|now| now.len == self.len && now.modified == self.modified)
    }

    /// How long ago the file was last modified, for the refusal's text.
    pub fn age_secs(&self) -> Option<u64> {
        self.modified?.elapsed().ok().map(|d| d.as_secs())
    }
}

/// Observed lifecycle state of a background job.
///
/// Every variant is an OBSERVATION, never an assumption. `Running` means the
/// supervisor task spawned in `spawn_background_command` has not yet had
/// `wait()` return — it is not a default and not a placeholder for "unknown".
/// That distinction is the whole defect this type exists to close: the previous
/// model had nowhere to record an outcome, so the response asserted a running
/// state it had never checked.
///
/// docs/issues/archive/2026-09-13-background-command-loses-terminal-status.md
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobState {
    /// Spawned; the supervisor has not observed it exit.
    Running,
    /// Child reaped. `code` is `None` when the process was terminated by a
    /// signal and therefore has no exit code — reported as absent rather than
    /// as `0`, which is the same conflation `format_run_command` was fixed for
    /// at `cc57cd28`.
    Exited { code: Option<i32> },
    /// The supervisor could not reap the child at all. Distinct from
    /// `Exited`: nothing is known about how the job ended.
    Failed { error: String },
}

impl JobState {
    /// Whether the job may still be writing to its log. Used by eviction, which
    /// must not unlink a file a live process still holds open.
    ///
    /// **`Failed` answers `true`, and that is the whole point of this function.**
    /// `Failed` does not mean "terminated" — it means the supervisor's `wait()`
    /// returned `Err`, so nothing observed the child exit and it may still hold
    /// the log's fd open. Its own renderer says `unobservable`. Retaining it
    /// costs a dropped handle, a case `store_background` already handles;
    /// evicting it strands a live process's output in an unlinked inode, which
    /// nothing recovers and nothing reports.
    ///
    /// Exhaustive match rather than `matches!` deliberately: a fifth variant must
    /// be classified here rather than inherit the evictable default. Inheriting it
    /// is exactly the defect this replaced, and the name was half of it — a
    /// predicate called `is_running` reads as answering a question about the
    /// process, so the one state where liveness is UNKNOWN got the answer for
    /// "not running" instead of the answer for "may still be writing".
    ///
    /// docs/issues/archive/2026-09-15-eviction-unlinks-the-log-of-a-job-whose-liveness-is-unknown.md
    pub fn may_still_be_writing(&self) -> bool {
        match self {
            JobState::Running | JobState::Failed { .. } => true,
            JobState::Exited { .. } => false,
        }
    }

    /// One-line rendering for the response envelope.
    pub fn summary(&self) -> String {
        match self {
            JobState::Running => "running".to_string(),
            JobState::Exited { code: Some(c) } => format!("exited {c}"),
            JobState::Exited { code: None } => "terminated by signal".to_string(),
            JobState::Failed { error } => format!("unobservable: {error}"),
        }
    }
}

/// A backgrounded command.
///
/// Replaces the bare `PathBuf` this map used to hold. A path cannot answer
/// "did it finish, and how" — which is the only question a background job is
/// ever asked — so eviction had no liveness predicate to consult and the
/// response had no outcome to report. Both fell out of the type, not out of
/// the call sites.
#[derive(Debug, Clone)]
pub struct BackgroundJob {
    /// Log file receiving the job's merged stdout+stderr. This is what a
    /// `@bg_*` handle substitutes to in a shell command.
    pub log_path: PathBuf,
    /// The resolved command, retained so the envelope can name what a handle
    /// refers to without the caller having to remember.
    pub command: String,
    /// Last observed state. Written once by the supervisor task.
    pub state: JobState,
    /// The `@cmd_*` handle holding the producer's whole stream, for a pipe the capture serves.
    /// Set by the supervisor when the job ends, before its state; `None` until then and for a job
    /// with no capture. The log holds the filter's output.
    pub unfiltered_output: Option<String>,
}

/// Thread-safe LRU buffer for command output.
///
/// `store()` inserts an entry and returns an opaque `@cmd_<8hex>` handle.
/// `get()` retrieves it and refreshes the LRU position.
/// When capacity is reached the least-recently-used entry is evicted. The bytes held are
/// bounded too ([`MAX_POOL_BYTES`]): a store that would pass the limit first demotes
/// least-recently-used whole-file entries, then evicts least-recently-used others; the text of
/// a whole file never evicts anything, because it is on disk.
pub struct OutputBuffer {
    inner: Mutex<BufferInner>,
    /// The byte limit, within [`MIN_POOL_BYTES`, `MAX_POOL_BYTES`]. Fixed at construction, so
    /// a store can size its entry before it takes the lock.
    max_bytes: usize,
    /// Run between the two lock holds of [`Self::resolve`], where it touches the disk: lets a
    /// test hold a read there and show the pool is not locked meanwhile.
    #[cfg(test)]
    disk_hook: Mutex<Option<std::sync::Arc<dyn Fn() + Send + Sync>>>,
    /// Run in [`Self::resolve`] after the disk was read and before the lock is taken again: lets a
    /// test change the entry between a read's stat and its re-check.
    #[cfg(test)]
    read_done_hook: Mutex<Option<std::sync::Arc<dyn Fn() + Send + Sync>>>,
    /// How many times a whole-file store copied its text into an existing entry: lets a test
    /// show text that can never be kept is not copied.
    #[cfg(test)]
    retained_copies: std::sync::atomic::AtomicUsize,
    /// Where this buffer's background jobs write their completion records.
    record_dir: PathBuf,
    /// Random 8-hex token in every record file name, so two runs that reuse one pid
    /// cannot collide.
    record_token: String,
    /// Runs the housekeeping (record and log sweeps) once, on the first `store_background`.
    record_sweep: std::sync::Once,
    /// The directory background logs are written to, which the loose-log sweep may scan:
    /// `Some(std::env::temp_dir())` in a server, `None` in a test build (see
    /// [`default_log_dir`]), so no test can reach the real temp directory.
    log_dir: Option<PathBuf>,
    /// The time (`HH:MM`) at which this server took over from another one. Unset in a server
    /// that took nobody's place.
    swapped_since: std::sync::OnceLock<String>,
    /// The low 32 bits of the clock in ms when this buffer first made a handle or compared one
    /// with a swap. See [`Self::first_use_ms`].
    first_use_ms: std::sync::OnceLock<u32>,
}

struct BufferInner {
    entries: HashMap<String, BufferEntry>,
    /// LRU order: index 0 = oldest (evict first), last = most recently used.
    order: Vec<String>,
    max_entries: usize,
    /// `stdout.len() + stderr.len()` summed over `entries`, never above
    /// [`OutputBuffer::max_bytes`]. Every change to an entry's text or to `entries` goes through
    /// a helper that keeps this in step: [`OutputBuffer::admit_locked`],
    /// [`OutputBuffer::remove_locked`], [`OutputBuffer::demote_locked`] and
    /// [`OutputBuffer::retain_file_text_locked`].
    total_bytes: usize,
    counter: u64,
    /// Content-hash → handle id, for `@tool_*` dedup. Kept in sync with
    /// `entries` by `evict_oldest_locked`.
    content_index: HashMap<String, String>,
    /// `@file_*` handles whose content changed in a whole-file store or disk refresh
    /// since the handle last reported it. Even a silent `get` records a disk change:
    /// a later mtime check cannot see it after the refresh advances the read stamp.
    /// Consumed by `get_with_refresh_flag` only, so the next read that
    /// can tell a holder (`resolve_refs`: `↻ <handle> refreshed from disk`) does, once; a
    /// plain `get()` leaves it in place. Cleared on eviction.
    refresh_pending: std::collections::HashSet<String>,
    // --- pending-ack store (commands and writes) ---
    pending_acks: HashMap<String, PendingAck>,
    pending_order: Vec<String>,
    max_pending: usize,
    // --- background job store ---
    background_jobs: HashMap<String, BackgroundJob>,
    background_order: Vec<String>,
    /// The jobs whose end was not seen yet, the ones whose handle was dropped included.
    running_jobs: std::collections::HashSet<String>,
}

impl OutputBuffer {
    /// Create a new buffer with the given maximum capacity and the default byte limit,
    /// [`MAX_POOL_BYTES`].
    pub fn new(max_entries: usize) -> Self {
        Self::with_byte_limit(max_entries, MAX_POOL_BYTES)
    }

    /// Create a new buffer holding at most `max_entries` handles and `max_bytes` bytes of text.
    ///
    /// `max_bytes` can only LOWER the limit: a value above [`MAX_POOL_BYTES`] is clamped to it,
    /// and one below [`MIN_POOL_BYTES`] is raised to that floor. Either clamp is logged.
    pub fn with_byte_limit(max_entries: usize, max_bytes: usize) -> Self {
        let clamped = max_bytes.clamp(MIN_POOL_BYTES, MAX_POOL_BYTES);
        if clamped != max_bytes {
            tracing::warn!(
                requested = max_bytes,
                used = clamped,
                "output buffer byte limit clamped to [MIN_POOL_BYTES, MAX_POOL_BYTES]"
            );
        }
        Self {
            inner: Mutex::new(BufferInner {
                entries: HashMap::new(),
                order: Vec::new(),
                max_entries,
                total_bytes: 0,
                counter: 0,
                content_index: HashMap::new(),
                refresh_pending: std::collections::HashSet::new(),
                pending_acks: HashMap::new(),
                pending_order: Vec::new(),
                max_pending: 20,
                background_jobs: HashMap::new(),
                background_order: Vec::new(),
                running_jobs: std::collections::HashSet::new(),
            }),
            max_bytes: clamped,
            #[cfg(test)]
            disk_hook: Mutex::new(None),
            #[cfg(test)]
            read_done_hook: Mutex::new(None),
            #[cfg(test)]
            retained_copies: std::sync::atomic::AtomicUsize::new(0),
            record_dir: crate::tools::job_record::default_record_dir(),
            record_token: uuid::Uuid::new_v4().simple().to_string()[..8].to_string(),
            record_sweep: std::sync::Once::new(),
            log_dir: default_log_dir(),
            swapped_since: std::sync::OnceLock::new(),
            first_use_ms: std::sync::OnceLock::new(),
        }
    }

    /// Where this server's ids start. A new server under the launcher gets no tool call before
    /// it takes over, so every handle of the old one was made before this.
    fn first_use_ms(&self) -> u32 {
        *self.first_use_ms.get_or_init(|| now_ms() as u32)
    }

    /// The next handle of `kind`: the low 32 bits of the clock in ms plus the counter, so an
    /// id tells about when it was made.
    fn mint_id(&self, inner: &mut BufferInner, kind: &str) -> String {
        // Before the clock is read, so no id of this buffer is below it.
        self.first_use_ms();
        inner.counter = inner.counter.wrapping_add(1);
        format!(
            "@{kind}_{:08x}",
            now_ms().wrapping_add(inner.counter) as u32
        )
    }

    /// This server took over from another one at `since`.
    pub(crate) fn note_swap(&self, since: String) {
        let _ = self.swapped_since.set(since);
    }

    /// That `handle` is from before the swap: in a server that took over from another one, a
    /// word of the form of a handle whose id was made before this server's first. Else `None`.
    ///
    /// The error of the compare: an id holds the counter too, so a handle that the old server
    /// gave less than its counter in ms before this server's first use reads as new and keeps
    /// the present hint, and an id more than 24.8 days away reads on the wrong side.
    fn swap_fact(&self, handle: &str) -> Option<String> {
        let since = self.swapped_since.get()?;
        let handle = in_handle_form(handle)?;
        let id = u32::from_str_radix(&handle[handle.len() - 8..], 16).ok()?;
        made_before(id, self.first_use_ms())
            .then(|| format!("from before the swap to a new codescout at {since}"))
    }

    /// What the hint about a handle from before the swap starts with, see [`Self::swap_fact`].
    pub(crate) fn before_swap(&self, handle: &str) -> Option<String> {
        let fact = self.swap_fact(handle)?;
        // A file handle came from a read, so the way back is a read (see [`ref_gone_hint`]).
        let way = if handle.starts_with("@file_") {
            "read the file again"
        } else {
            "run the command again"
        };
        Some(format!("{fact}; {way}. "))
    }

    /// The hint of a "buffer reference not found" refusal of `handle`.
    pub(crate) fn gone_hint(&self, handle: &str) -> String {
        if handle.starts_with("@bg_") {
            return self.gone_job_hint(handle);
        }
        format!(
            "{}{}",
            self.before_swap(handle).unwrap_or_default(),
            ref_gone_hint(handle)
        )
    }

    /// The hint about a `@bg_` handle that this server does not hold, for each path that refuses
    /// one: the jobs that a server which is gone left under it, after a swap the fact of the swap.
    fn gone_job_hint(&self, handle: &str) -> String {
        let handle = handle.strip_suffix(".err").unwrap_or(handle);
        let fact = self.swap_fact(handle);
        let jobs = crate::tools::job_record::expired_jobs(
            &self.record_dir,
            handle,
            pid_alive,
            fact.is_some(),
        );
        let no_job = jobs.running.is_empty() && jobs.ended.is_empty() && jobs.finished.is_empty();
        let lead = match fact {
            None => String::new(),
            Some(_) if no_job => self.before_swap(handle).unwrap_or_default(),
            // A job that runs or is done: the lead asks for no second run.
            Some(fact) => format!("{fact}. "),
        };
        format!(
            "{lead}{}",
            expired_background_hint(&jobs.running, &jobs.ended, &jobs.finished)
        )
    }

    /// Let the loose-log sweep scan `dir` (a test's own temp dir). Test builds default to no
    /// log directory, so a test must opt in, and only ever with a directory it created.
    #[cfg(test)]
    pub fn with_log_dir(mut self, dir: PathBuf) -> Self {
        self.log_dir = Some(dir);
        self
    }

    /// Write this buffer's job records under `dir` instead of the default directory.
    pub fn with_record_dir(mut self, dir: PathBuf) -> Self {
        self.record_dir = dir;
        self
    }

    /// The directory this buffer's background jobs write completion records into.
    pub fn record_dir(&self) -> &Path {
        &self.record_dir
    }

    /// The random token that is part of every record file name this buffer writes.
    pub fn record_token(&self) -> &str {
        &self.record_token
    }

    /// The most bytes one entry may hold: half the pool's limit. A `@cmd_*`, `@tool_*` or
    /// snapshot entry above it is stored as a marked prefix; a whole file above it is demoted.
    pub(crate) fn entry_cap(&self) -> usize {
        self.max_bytes / 2
    }

    /// Evict the least-recently-used entry from the shared `entries`/`order`
    /// maps when at capacity ([`Self::remove_locked`]). Shared by every store_* method that
    /// mints into those maps (`store`, `store_file`, `store_tool`) through
    /// [`Self::admit_locked`].
    fn evict_oldest_locked(inner: &mut BufferInner) {
        if inner.entries.len() >= inner.max_entries {
            if let Some(oldest_id) = inner.order.first().cloned() {
                Self::remove_locked(inner, &oldest_id);
            }
        }
    }

    /// Remove `id` from `entries`, `order` and `refresh_pending`, take its bytes off
    /// `total_bytes`, and clear its `content_index` slot if it had one, so a tool entry
    /// evicted by a shell `store` never leaves a dangling index slot. Every removal of an
    /// entry goes through here.
    fn remove_locked(inner: &mut BufferInner, id: &str) {
        inner.order.retain(|k| k != id);
        inner.refresh_pending.remove(id);
        if let Some(entry) = inner.entries.remove(id) {
            inner.total_bytes = inner.total_bytes.saturating_sub(entry_bytes(&entry));
            if let Some(h) = entry.content_hash {
                // Only clear the slot if it still points at the evicted
                // id — never invalidate a live, re-pointed slot.
                if inner.content_index.get(&h).map(String::as_str) == Some(id) {
                    inner.content_index.remove(&h);
                }
            }
        }
    }

    /// Drop the text of the whole-file entry `id`, keeping its id, path, stamp and `text_hash`:
    /// every later read of the handle takes the text from disk ([`Self::resolve`]). Nothing is
    /// hashed here, under the lock: the hash was taken when the text was stored.
    fn demote_locked(inner: &mut BufferInner, id: &str) {
        if let Some(entry) = inner.entries.get_mut(id) {
            let text = std::mem::take(&mut entry.stdout);
            entry.demoted = true;
            inner.total_bytes = inner.total_bytes.saturating_sub(text.len());
        }
    }

    /// Bring `total_bytes + need` within `max`, and say whether it now fits. FIRST demote
    /// least-recently-used whole-file entries, whose text is on disk. Only for a store whose text
    /// exists nowhere else (`evict`: a `@cmd_*`, `@tool_*` or snapshot) then evict
    /// least-recently-used entries of those kinds; the text of a whole file never evicts anything.
    ///
    /// A whole file's text (`!evict`) that would not fit even with EVERY other file demoted
    /// demotes none of them: it is kept demoted whatever they do, and each of them would then be
    /// read and hashed from disk on every read for nothing (review F3: an unfittable path read
    /// demoted the one resident file and gained no room).
    ///
    /// The ceiling is checked, not assumed. If evicting everything evictable still leaves no room,
    /// `total_bytes` has drifted from the entries; it is logged and recounted. The recount can
    /// only repair an OVER-count (a counter above the real sum, which refuses room the pool has).
    /// An under-count lets the pool pass its ceiling unseen, and nothing here can notice it: only
    /// [`Self::assert_accounting`], in the tests, catches one.
    fn make_room_locked(inner: &mut BufferInner, max: usize, need: usize, evict: bool) -> bool {
        let fits = |inner: &BufferInner| inner.total_bytes.saturating_add(need) <= max;
        if fits(inner) {
            return true;
        }
        if !evict {
            let resident_files: usize = inner
                .entries
                .values()
                .filter(|e| e.source_path.is_some())
                .map(entry_bytes)
                .sum();
            if inner
                .total_bytes
                .saturating_sub(resident_files)
                .saturating_add(need)
                > max
            {
                return false;
            }
        }
        let lru: Vec<String> = inner.order.clone();
        for id in &lru {
            if fits(inner) {
                return true;
            }
            if inner
                .entries
                .get(id)
                .is_some_and(|e| e.source_path.is_some() && !e.stdout.is_empty())
            {
                Self::demote_locked(inner, id);
            }
        }
        if !evict {
            return fits(inner);
        }
        for id in &lru {
            if fits(inner) {
                return true;
            }
            if inner
                .entries
                .get(id)
                .is_some_and(|e| e.source_path.is_none() && entry_bytes(e) > 0)
            {
                Self::remove_locked(inner, id);
            }
        }
        if !fits(inner) {
            tracing::error!(
                total_bytes = inner.total_bytes,
                need,
                max,
                "output buffer byte accounting drifted; recounting from the entries"
            );
            inner.total_bytes = inner.entries.values().map(entry_bytes).sum();
        }
        fits(inner)
    }

    /// Insert a new entry under `id` as the most recently used, within both limits: evict the
    /// least-recently-used entry at the entry cap, then make room for its bytes. A caller cuts a
    /// bigger entry to [`Self::entry_cap`] first. A whole file that finds no room is kept demoted;
    /// any other entry that finds none (only a caller bug or drift the recount cannot repair, see
    /// [`Self::make_room_locked`]) keeps no text and records the cut of EACH stream, so the
    /// ceiling holds and no read, of the handle or of its `.err`, takes it for complete.
    ///
    /// Returns the `stdout` cut record the entry was kept with, under the same lock hold, so a
    /// caller can report it even if a later store evicts the entry before it looks.
    fn admit_locked(
        inner: &mut BufferInner,
        max: usize,
        id: String,
        mut entry: BufferEntry,
    ) -> Option<Truncation> {
        Self::evict_oldest_locked(inner);
        let is_file = entry.source_path.is_some();
        let mut bytes = entry_bytes(&entry);
        if !Self::make_room_locked(inner, max, bytes, !is_file) {
            if !is_file {
                tracing::error!(bytes, max, "output buffer entry stored without its text");
                let none_of = |text: &str, cut: Option<Truncation>| Truncation {
                    kept_lines: 0,
                    total_lines: cut
                        .map_or_else(|| crate::util::text::count_lines(text), |t| t.total_lines),
                    source_cut: cut.is_some_and(|t| t.source_cut),
                };
                entry.truncated = Some(none_of(&entry.stdout, entry.truncated));
                if !entry.stderr.is_empty() {
                    entry.stderr_truncated = Some(none_of(&entry.stderr, entry.stderr_truncated));
                }
                entry.stderr.clear();
            }
            entry.stdout.clear();
            entry.demoted = is_file;
            bytes = 0;
        }
        inner.total_bytes += bytes;
        let kept = entry.truncated;
        inner.entries.insert(id.clone(), entry);
        inner.order.push(id);
        kept
    }

    /// Replace the text of the whole-file entry `id` with `content`: the one place an existing
    /// entry's text changes size. The text is kept only if it is within one entry's share (half of
    /// `max`) and fits the room left: a store (`displace`) may demote OTHER files for it; a read's
    /// refresh from disk displaces nothing. Neither evicts any entry. Text that is not kept leaves
    /// the entry demoted and is handed back to the caller.
    fn retain_file_text_locked(
        inner: &mut BufferInner,
        max: usize,
        id: &str,
        content: String,
        displace: bool,
    ) -> Option<String> {
        let old = std::mem::take(&mut inner.entries.get_mut(id)?.stdout);
        inner.total_bytes = inner.total_bytes.saturating_sub(old.len());
        let kept = content.len() <= max / 2
            && if displace {
                Self::make_room_locked(inner, max, content.len(), false)
            } else {
                inner.total_bytes.saturating_add(content.len()) <= max
            };
        let entry = inner.entries.get_mut(id)?;
        if kept {
            inner.total_bytes += content.len();
            entry.stdout = content;
            entry.demoted = false;
            None
        } else {
            entry.demoted = true;
            Some(content)
        }
    }

    /// Move `id` to the most-recently-used end of `order`.
    fn bump_lru_locked(inner: &mut BufferInner, id: &str) {
        if let Some(pos) = inner.order.iter().position(|k| k == id) {
            inner.order.remove(pos);
            inner.order.push(id.to_string());
        }
    }

    #[cfg(test)]
    fn content_index_len(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .content_index
            .len()
    }
    /// How many handles the pool holds (every kind sharing `entries`).
    #[cfg(test)]
    pub(crate) fn entry_count(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entries
            .len()
    }

    /// Every live handle in the shared `entries` map (`@cmd_*`, `@file_*`, `@tool_*`), sorted.
    ///
    /// For tests that must show a call minted nothing. A count alone cannot: at capacity a mint
    /// evicts the least-recently-used entry, so the count holds while the set changes.
    #[cfg(test)]
    pub(crate) fn handles(&self) -> Vec<String> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut ids: Vec<String> = inner.entries.keys().cloned().collect();
        ids.sort();
        ids
    }

    /// The bytes the pool says it holds (`total_bytes`).
    #[cfg(test)]
    pub(crate) fn total_bytes(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .total_bytes
    }

    /// The byte limit this pool enforces.
    #[cfg(test)]
    pub(crate) fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    /// The bytes the entry `id` holds (`stdout` and `stderr`), or `None` when the pool has no
    /// such entry. Read without [`get`](Self::get), so a demoted file is not read from disk.
    pub(crate) fn bytes_of(&self, id: &str) -> Option<usize> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.entries.get(id).map(entry_bytes)
    }

    /// The stdout cut record of the entry `id`, as stored: `None` when it is complete or absent.
    /// A store's own caller takes the record from the store ([`Self::store_truncated_kept`]).
    #[cfg(test)]
    pub(crate) fn stored_truncation(&self, id: &str) -> Option<Truncation> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.entries.get(id).and_then(|e| e.truncated)
    }

    /// Set (or clear) the hook [`Self::resolve`] runs while it touches the disk.
    #[cfg(test)]
    pub(crate) fn set_disk_hook(&self, hook: Option<std::sync::Arc<dyn Fn() + Send + Sync>>) {
        *self.disk_hook.lock().unwrap_or_else(|e| e.into_inner()) = hook;
    }

    /// Set (or clear) the hook [`Self::resolve`] runs after it read the disk, before its re-check.
    #[cfg(test)]
    pub(crate) fn set_read_done_hook(&self, hook: Option<std::sync::Arc<dyn Fn() + Send + Sync>>) {
        *self
            .read_done_hook
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = hook;
    }

    /// Run the test hook in `slot`, if one is set, with the slot unlocked while it runs.
    #[cfg(test)]
    fn run_hook(slot: &Mutex<Option<std::sync::Arc<dyn Fn() + Send + Sync>>>) {
        let hook = slot.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(hook) = hook {
            hook();
        }
    }

    /// How many times a whole-file store copied its text into an existing entry.
    #[cfg(test)]
    pub(crate) fn retained_copies(&self) -> usize {
        self.retained_copies
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Whether the entry `id` is a whole-file entry demoted to keep the pool under its limit.
    #[cfg(test)]
    pub(crate) fn is_demoted(&self, id: &str) -> bool {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.entries.get(id).is_some_and(|e| e.demoted)
    }

    /// Panic unless the byte accounting holds: `total_bytes` equals the sum over the entries,
    /// it is within the limit, no entry holds more than one entry's share, and a demoted entry
    /// holds no text. A drift between the counter and the entries is the defect class the budget
    /// can hide, so the tests call this after every scenario.
    #[cfg(test)]
    pub(crate) fn assert_accounting(&self) {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let sum: usize = inner.entries.values().map(entry_bytes).sum();
        assert_eq!(
            inner.total_bytes, sum,
            "total_bytes drifted from the entries"
        );
        assert!(
            inner.total_bytes <= self.max_bytes,
            "{} bytes held over the limit of {}",
            inner.total_bytes,
            self.max_bytes
        );
        for (id, e) in &inner.entries {
            assert!(
                entry_bytes(e) <= self.entry_cap(),
                "{id} holds {} bytes, over one entry's share of {}",
                entry_bytes(e),
                self.entry_cap()
            );
            assert!(
                !e.demoted || e.stdout.is_empty(),
                "{id} is demoted but holds text"
            );
        }
    }

    /// Store command output and return an opaque handle (`@cmd_<8hex>`).
    pub fn store(&self, command: String, stdout: String, stderr: String, exit_code: i32) -> String {
        self.store_truncated(command, stdout, stderr, exit_code, None)
    }

    /// Store command output that may be a **prefix** of what was captured.
    ///
    /// `truncated_from_lines` is `Some(total)` when `stdout` was cut down to fit
    /// the inline budget, `None` when it is complete. Recording it on the entry —
    /// rather than only on the response that minted the handle — is what lets a
    /// later read of the same handle, in any tool and any turn, say so.
    ///
    /// Streams bigger together than one entry's share of the pool ([`Self::entry_cap`]) are stored
    /// as marked prefixes that fit it ([`fit_streams`]), cut before the lock is taken and recorded
    /// the same way, so every read of the handle (and of its `.err`) says what was dropped. A
    /// caller reports it with [`truncation_notices_in`](Self::truncation_notices_in) on the
    /// returned handle, or takes the record from [`Self::store_truncated_kept`].
    pub fn store_truncated(
        &self,
        command: String,
        stdout: String,
        stderr: String,
        exit_code: i32,
        truncated: Option<Truncation>,
    ) -> String {
        self.store_truncated_kept(command, stdout, stderr, exit_code, truncated)
            .0
    }

    /// [`Self::store_truncated`], also returning the `stdout` cut record the entry was KEPT with,
    /// read under the same lock hold as the store. Asked for afterwards
    /// ([`Self::stored_truncation`]), the record is gone if another store evicted the entry in
    /// between, and a caller would report no cut for a handle that was cut.
    pub fn store_truncated_kept(
        &self,
        command: String,
        stdout: String,
        stderr: String,
        exit_code: i32,
        truncated: Option<Truncation>,
    ) -> (String, Option<Truncation>) {
        let (stdout, stderr, truncated, stderr_truncated) =
            fit_streams(self.entry_cap(), stdout, stderr, truncated);
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let id = self.mint_id(&mut inner, "cmd");

        let entry = BufferEntry {
            command,
            stdout,
            stderr,
            exit_code,
            timestamp: now,
            source_path: None,
            content_hash: None,
            truncated,
            stderr_truncated,
            text_hash: None,
            demoted: false,
        };

        let kept = Self::admit_locked(&mut inner, self.max_bytes, id.clone(), entry);
        (id, kept)
    }

    /// The truncation notice for one handle, or `None` when its buffer is complete.
    ///
    /// Reads the ENTRY, deliberately, not a response field. `unfiltered_truncated`
    /// is minted once — on the response that created the handle — and is gone by
    /// the next turn, while the handle keeps working for the rest of the session.
    /// A caller who greps the ref three turns later has no response to consult.
    ///
    /// The stream is the one the handle names: `@cmd_x.err` reports the cut of `stderr`. The
    /// entry is looked up without [`get`](Self::get), which would read a demoted file whole from
    /// disk to answer a question no file entry can say yes to.
    pub fn truncation_notice(&self, id: &str) -> Option<String> {
        let canonical = id.strip_suffix(".err").unwrap_or(id);
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let entry = inner.entries.get(canonical)?;
        let t = if canonical == id {
            entry.truncated
        } else {
            entry.stderr_truncated
        }?;
        Some(cut_notice(id, t))
    }

    /// Truncation notices for every buffer handle named in a command string.
    ///
    /// Kept separate from [`resolve_refs`](Self::resolve_refs) rather than added to
    /// its return tuple: that tuple is destructured at ~20 call sites, and widening
    /// it would spend the whole diff on churn that has nothing to do with the
    /// defect. The regex is the same one `resolve_refs` uses.
    ///
    /// Each handle reports both of its streams, so a cut `stderr` is never silent. A command
    /// string that is one handle (a store's own result) gets that handle's notices.
    pub fn truncation_notices_in(&self, command: &str) -> Vec<String> {
        static REF_RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        let re = REF_RE
            .get_or_init(|| Regex::new(r"@(?:cmd|file|tool|bg)_[0-9a-f]{8}").expect("valid regex"));
        let mut seen = std::collections::HashSet::new();
        re.find_iter(command)
            .map(|m| m.as_str())
            .filter(|tok| seen.insert(*tok))
            .flat_map(|tok| {
                [
                    self.truncation_notice(tok),
                    self.truncation_notice(&format!("{tok}.err")),
                ]
            })
            .flatten()
            .collect()
    }

    /// Get an entry by handle, refreshing its LRU position.
    ///
    /// For `@file_*` handles (entries with `source_path` set), checks the file's
    /// mtime against the stored timestamp. If the file is newer, re-reads its content
    /// and updates the entry in-place. If the file is gone or unreadable, returns `None`.
    /// A pending in-place change stays pending: only [`get_with_refresh_flag`] reports it.
    ///
    /// Supports a `.err` suffix on the handle (e.g. `@cmd_xxx.err`),
    /// which returns the same entry (caller decides what to extract).
    pub fn get(&self, id: &str) -> Option<BufferEntry> {
        self.resolve(id, false).map(|(entry, _)| entry)
    }

    /// Resolve `id` and return **the stream the handle names**, applying the `.err`
    /// policy once so a caller cannot forget it.
    ///
    /// [`get`] returns the whole [`BufferEntry`] because several consumers legitimately
    /// want `exit_code`, `command`, `timestamp` or `truncated`. The cost of that shape is
    /// that **stream selection became every caller's job, and they did not agree**:
    /// measured 2026-09-14 across the five resolvers of a buffer handle, four distinct
    /// policies were in force — select-on-suffix (the interpolation path), `.stdout`
    /// unconditionally (`read_file`, `grep`), attach-stderr-separately
    /// (`run_command/output.rs`), and concatenate-both (`peer/server.rs`). Two of those
    /// **accepted** a `.err` token, resolved it, and answered from stdout with no error.
    ///
    /// This does not make the wrong path unavailable — `get()` still exists and must.
    /// It makes the right one shorter, and `stream_selection_is_not_reinvented_per_caller`
    /// (`tests/buffer_stream_policy.rs`) is what actually reds when a new site
    /// reintroduces the omission.
    ///
    /// BUG docs/issues/archive/2026-09-14-read-file-and-grep-accept-a-err-handle-and-silently-answer-from-stdout.md
    pub fn get_stream(&self, id: &str) -> Option<String> {
        let entry = self.get(id)?;
        if id.ends_with(".err") {
            Some(entry.stderr)
        } else {
            Some(entry.stdout)
        }
    }

    /// Like [`get`], but also returns whether the entry's content changed since the handle
    /// last reported it: refreshed from disk now, or changed in place by a whole-file store (a
    /// path read of the file) since. Only `@file_*` entries with `source_path` set can change;
    /// all others return `false`. Each change is reported once — this call consumes it — and
    /// `get` never does, so an internal lookup cannot swallow a holder's notice.
    ///
    /// A refreshed entry is stamped with the mtime observed BEFORE its re-read (capped at the
    /// clock, [`capped_stamp`]), the same rule
    /// a whole-file store follows ([`OutputBuffer::store_file_read`]): a write landing during
    /// the re-read leaves the file's mtime above the stamp, so the next read refreshes again
    /// instead of keeping the text read before that write.
    pub fn get_with_refresh_flag(&self, id: &str) -> Option<(BufferEntry, bool)> {
        self.resolve(id, true)
    }

    /// Shared body of [`get`] and [`get_with_refresh_flag`]: resolve `id`, refresh a stale
    /// whole-file entry from disk, bump LRU. `report` says whether a pending content change is
    /// consumed and reported.
    ///
    /// The disk is touched with the pool UNLOCKED: the entry's path, stamp and state are taken
    /// under the lock, the file is stat'ed, read and hashed without it, and the result is applied
    /// under the lock again only if the entry is still as it was seen; otherwise the read starts
    /// over. Before this, a read of a 300 MB demoted file held the one lock for 8.9 s and every
    /// other call on the pool waited (review probe RP8, debug build).
    ///
    /// Two bounds on starting over (review F2). A change that leaves the entry describing exactly
    /// the text just read (same demoted state, the hash of that text) is no change on disk, and
    /// the read applies: another read, or a path read, of the same text stamped it (every read of
    /// a file whose mtime is in the future stamps it with the clock, so 8 parallel reads made 36
    /// disk passes). The stamp that other read set is kept, in either direction: it was taken
    /// before a read of this same text, and this read changes nothing. And a read reads the file
    /// at most [`RESOLVE_READS`] times: if the entry changed under the last of them, the text it
    /// read is served WITHOUT being stored, and reported as a change when it differs from what
    /// the entry holds; a pending notice is consumed only when it is the entry's text. A pass
    /// that reads nothing (it only stat'ed the file) is not counted, and one that finds the entry
    /// only restamped (same text, same residency) serves it as it is.
    ///
    /// A demoted whole-file entry ([`BufferEntry::demoted`]) is read from disk on EVERY read and
    /// the text is served without being put back, so a read can never take the pool past its
    /// byte limit. Its change test is the hash of the text it last served, so unlike a resident
    /// entry it also sees a write that left the mtime at or below the stamp. A resident entry's
    /// refresh keeps the new text only if it fits in the room left, and is demoted otherwise; a
    /// read displaces no other entry.
    fn resolve(&self, id: &str, report: bool) -> Option<(BufferEntry, bool)> {
        let canonical = id.strip_suffix(".err").unwrap_or(id);
        let mut reads = 0;
        loop {
            let (path, seen) = {
                let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                let inner = &mut *guard;
                let entry = inner.entries.get(canonical)?;
                match entry.source_path.clone() {
                    None => return Some(Self::finish_locked(inner, canonical, report, None)),
                    Some(path) => (path, file_state(entry)),
                }
            };
            let (stamp, demoted, _) = &seen;

            #[cfg(test)]
            Self::run_hook(&self.disk_hook);
            // `None` = the file is gone or unreadable. `Some(m)` in `stale_at` = stale, with `m` the
            // mtime observed now, BEFORE the read below.
            let observed = std::fs::metadata(&path).ok().map(|meta| mtime_ms_of(&meta));
            let stale_at = observed.filter(|mtime| mtime > stamp);
            let read = if observed.is_some() && (stale_at.is_some() || *demoted) {
                reads += 1;
                std::fs::read_to_string(&path).ok().map(|content| {
                    let hash = content_hash(&content);
                    (content, hash)
                })
            } else {
                None
            };
            let gone = observed.is_none() || ((stale_at.is_some() || *demoted) && read.is_none());
            #[cfg(test)]
            Self::run_hook(&self.read_done_hook);

            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let inner = &mut *guard;
            // Gone from the pool while the disk was read.
            let current = file_state(inner.entries.get(canonical)?);
            // The entry changed while the disk was read, but only to describe exactly the text just
            // read (another read, or a path read, of that same text stamped it): nothing the read
            // saw is out of date, so starting over would only repeat the read.
            let settled = current != seen
                && current.1 == seen.1
                && read
                    .as_ref()
                    .is_some_and(|(_, hash)| current.2.as_ref() == Some(hash));
            // A pass that only stat'ed the file, while another caller only restamped the entry
            // (same text, same residency): the entry it would serve is the one it saw, so it is
            // served as it is now. Starting over let a stream of restamps keep one read going for
            // as long as it lasted (review F-C: 501 passes, none of them reading the disk).
            let restamped = read.is_none() && !gone && current.1 == seen.1 && current.2 == seen.2;
            if restamped {
                return Some(Self::finish_locked(inner, canonical, report, None));
            }
            if current != seen && !settled {
                // Changed while the disk was read: what was read may be older than what the entry
                // now holds, so look again, unless this was the last read allowed. That one is
                // served as read and not stored.
                //
                // The pending notice is consumed only when the text served IS the entry's text
                // (review F-A): a notice for text the entry holds and this read did not serve
                // stays, so the holder, served this text now, is told again when the handle
                // serves the entry's. A served text that is not the entry's is reported as a
                // change. Known limit (review F-B): the next read then reports a change again,
                // even when it serves the same text, because nothing records what this read
                // served; the holder sees one spurious `↻ … refreshed from disk`.
                if reads >= RESOLVE_READS {
                    if let Some((content, hash)) = read {
                        let is_entrys = current.2.as_deref() == Some(hash.as_str());
                        let (entry, pending) = Self::finish_locked(
                            inner,
                            canonical,
                            report && is_entrys,
                            Some(content),
                        );
                        return Some((entry, pending || (report && !is_entrys)));
                    }
                }
                continue;
            }
            if gone {
                // File gone or unreadable — evict and return None.
                Self::remove_locked(inner, canonical);
                return None;
            }
            let Some((content, hash)) = read else {
                return Some(Self::finish_locked(inner, canonical, report, None));
            };
            let entry = inner.entries.get_mut(canonical)?;
            let changed = entry.text_hash.as_deref() != Some(hash.as_str());
            entry.text_hash = Some(hash);
            // A stamp another read of this same text set is kept.
            if let Some(observed) = stale_at.filter(|_| !settled) {
                entry.timestamp = capped_stamp(Some(observed), now_ms());
            }
            if changed {
                inner.refresh_pending.insert(canonical.to_string());
            }
            // The text a demoted entry, or a refresh that did not fit, serves without retaining it.
            let served = if *demoted {
                Some(content)
            } else {
                Self::retain_file_text_locked(inner, self.max_bytes, canonical, content, false)
            };
            return Some(Self::finish_locked(inner, canonical, report, served));
        }
    }

    /// The end of [`Self::resolve`], under the lock: consume the pending change notice if
    /// `report`, bump `canonical` to most recently used, and clone it out, with `served` as its
    /// text when the entry does not hold it.
    fn finish_locked(
        inner: &mut BufferInner,
        canonical: &str,
        report: bool,
        served: Option<String>,
    ) -> (BufferEntry, bool) {
        let content_changed = report && inner.refresh_pending.remove(canonical);
        Self::bump_lru_locked(inner, canonical);
        let mut entry = inner.entries[canonical].clone();
        if let Some(text) = served {
            entry.stdout = text;
        }
        (entry, content_changed)
    }

    /// Store a file's WHOLE content under its ONE `@file_*` handle, for a caller that does
    /// not know when it read the file: it is taken to have read the file as it is now.
    /// Production reads of a real file use [`OutputBuffer::store_file_read`], which carries
    /// the mtime observed before the read; this stays for synthetic `@…` views and tests.
    ///
    /// Content goes in `stdout`; `stderr` is empty; `exit_code` is 0.
    /// The `command` field holds the source path for diagnostics.
    ///
    /// A path that already has a live handle gets that handle back, with its
    /// content brought up to `content`; nothing is minted, and an entry is evicted only to make
    /// room for text that grew (see [`OutputBuffer::store_file_inner`]). A `@`-prefixed synthetic path is a
    /// snapshot, and is reused only for byte-identical content.
    ///
    /// The entry auto-refreshes: `get_with_refresh_flag` re-reads `source_path`
    /// in full whenever the file's mtime advances. That is correct only because
    /// the stored content IS the file. A line range or a heading section of a
    /// real file is not stored on its own: its read names this whole-file handle
    /// and states every number in the file's line numbers (R3), so a refresh
    /// widens nothing — the handle never claimed to be the range. A derived value
    /// that is not a run of the file's lines (a `json_path` or `toml_key` value)
    /// is not stored at all: its read pages it on the file's own path. It must never
    /// be stored here under the file's path: the refresh would re-read the WHOLE file
    /// into a handle that claims to be the value (measured 2026-08-25, a handle minted
    /// as 12 lines served 41 after one append,
    /// `docs/issues/archive/2026-08-25-file-slice-handle-refreshes-to-whole-file.md`).
    ///
    /// `source_path` is set only when `path` is a real filesystem path (not a
    /// buffer ref like `@file_*` or `@tool_*`). Buffer refs are not on disk, so
    /// setting `source_path` to them would cause `get_with_refresh_flag` to call
    /// `fs::metadata("@file_...")`, get `Err`, and immediately evict the entry.
    pub fn store_file(&self, path: String, content: String) -> String {
        // Only track source_path for real filesystem paths. Buffer ref paths
        // (starting with '@') have no on-disk representation and must not be
        // stat-checked — doing so evicts the entry on the first get().
        if path.starts_with('@') {
            return self.store_file_inner(path.into(), content.into(), FileStore::Snapshot);
        }
        let source = PathBuf::from(&path);
        let mtime = file_mtime_ms(&source);
        self.store_file_inner(
            path.into(),
            content.into(),
            FileStore::Whole {
                source,
                read_mtime: mtime,
                now_mtime: mtime,
            },
        )
    }

    /// Store the WHOLE text of a real file a caller has just read, under the file's one
    /// handle. `read_mtime` is the file's mtime as [`file_mtime_ms`] observed it BEFORE the
    /// read; the entry is stamped with it (capped at the clock, [`capped_stamp`]), and it
    /// decides the race between two readers. Two readers that both stat'ed FUTURE mtimes are
    /// not ordered by it once capped: the later store wins, but the file's mtime is still past
    /// the capped stamp, so every read of the handle re-reads the file before serving it.
    ///
    /// The race (review RB-A7, 2026-10-07): reader A reads v1; the file is rewritten to v2;
    /// reader B reads v2 and stores it; then A stores v1. Without the read time the late store
    /// won, so the one handle every caller shares held v1 while the file held v2, and its stamp
    /// (the store time) was past the file's mtime, so no read of the handle ever repaired it.
    /// With it, A's store is refused: A stat'ed an older mtime than the entry carries, and the
    /// file is no longer at A's version. A gets the handle, which holds B's newer text.
    ///
    /// Borrowed rather than owned, so a store that finds the handle already holding `content`
    /// (an unchanged file read again, the common case) allocates nothing: the text is copied
    /// only when it is minted or changed.
    pub fn store_file_read(&self, path: &str, content: &str, read_mtime: Option<u64>) -> String {
        debug_assert!(!path.starts_with('@'), "a buffer ref is not a file: {path}");
        let source = PathBuf::from(path);
        let now_mtime = file_mtime_ms(&source);
        self.store_file_inner(
            Cow::Borrowed(path),
            Cow::Borrowed(content),
            FileStore::Whole {
                source,
                read_mtime,
                now_mtime,
            },
        )
    }

    /// Shared find-or-mint behind [`OutputBuffer::store_file`] and
    /// [`OutputBuffer::store_file_read`].
    ///
    /// **One live handle per source (R3).** Before this, every call minted, so an
    /// unchanged file read twice came back under two handles, and since each mint
    /// can evict the least-recently-used entry, repeated reads of one file flushed
    /// the pool. Measured on the live binary before the fix: two `read_file` calls
    /// on an unchanged 456-line file returned `@file_159e1949` and `@file_159e1a97`.
    ///
    /// - A whole-file store finds the live entry with the same `source_path`, and
    ///   brings it up to `content`, stamped with the reader's `read_mtime` (capped at the
    ///   clock) — unless
    ///   that reader stat'ed an OLDER mtime than the entry carries and the file is no
    ///   longer at the reader's version, in which case a newer reader already stored
    ///   newer text and the entry is kept (the stale-write race, see
    ///   [`OutputBuffer::store_file_read`]). An equal mtime overwrites: a file deleted
    ///   and recreated within one mtime tick is told apart only by its bytes. A file
    ///   restored to an older mtime (`cp -p`, `touch -d`) is at the reader's version,
    ///   so its text is taken too. A store that CHANGES the bytes marks the handle so its
    ///   holders are told once, by the next `get_with_refresh_flag` (review B2: the in-place
    ///   update had silently replaced the `↻ … refreshed from disk` notice a holder got when
    ///   the re-read minted a new handle and the old one refreshed itself). Bytes are compared
    ///   by `text_hash`, so a demoted entry compares too, and takes the text back when it fits.
    /// - A snapshot (`source_path` unset: a synthetic `@…` view, which today is the
    ///   `memory` tool's filtered view of a topic, `@memory:<topic>:filtered`) is
    ///   reused only when an entry of the same name was given byte-identical content (by
    ///   `text_hash`, so a view that was cut still dedups). Same name with different content is a
    ///   different view (two section filters of one memory topic), so it mints. A snapshot never
    ///   refreshes: it has no file behind it.
    ///
    /// The two kinds never match each other: a whole-file entry must keep refreshing,
    /// and a snapshot must never start. Text is copied only when it is minted, changes, or
    /// returns to a demoted entry, and in each case only when it is within one entry's share.
    ///
    /// One entry holds at most [`OutputBuffer::entry_cap`]. A whole file's text is kept only if
    /// it is within that share and fits the room left after demoting OLDER files: it never evicts
    /// an entry whose text exists nowhere else, and otherwise the file is minted or kept demoted
    /// (its disk copy serves every read). A snapshot, which has no disk copy, is stored as a
    /// marked prefix of the share ([`marked_prefix`]). The hash and the cut are computed before
    /// the lock is taken.
    fn store_file_inner(
        &self,
        path: Cow<'_, str>,
        content: Cow<'_, str>,
        kind: FileStore,
    ) -> String {
        let hash = content_hash(&content);
        let snapshot_cut =
            (matches!(kind, FileStore::Snapshot) && content.len() > self.entry_cap()).then(|| {
                marked_prefix(
                    &content,
                    self.entry_cap(),
                    crate::util::text::count_lines(&content),
                    false,
                )
            });
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let inner = &mut *guard;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        // A linear scan: the pool holds at most `max_entries` (50 in production), and a
        // separate path index would be one more map to keep in step with every eviction.
        let live = inner
            .entries
            .iter()
            .find(|(id, e)| {
                id.starts_with("@file_")
                    && match &kind {
                        FileStore::Whole { source, .. } => e.source_path.as_ref() == Some(source),
                        FileStore::Snapshot => {
                            e.source_path.is_none()
                                && e.command == *path
                                && e.text_hash.as_ref() == Some(&hash)
                        }
                    }
            })
            .map(|(id, _)| id.clone());
        if let Some(id) = live {
            if let FileStore::Whole {
                read_mtime,
                now_mtime,
                ..
            } = &kind
            {
                // `Some((changed, demoted))` when this store's text is taken.
                let taken = inner.entries.get_mut(&id).and_then(|entry| {
                    let stale_read =
                        read_mtime.is_some_and(|r| r < entry.timestamp && *now_mtime != Some(r));
                    if stale_read {
                        return None;
                    }
                    entry.timestamp = capped_stamp(*read_mtime, now);
                    let changed = entry.text_hash.as_ref() != Some(&hash);
                    entry.text_hash = Some(hash);
                    Some((changed, entry.demoted))
                });
                if let Some((changed, demoted)) = taken {
                    if content.len() > self.entry_cap() {
                        // Text over one entry's share is never kept, so it is not copied: the copy
                        // was made under the lock (review F4: path reads of a 200 MB demoted file
                        // kept another caller waiting 23.3 ms for the lock). The entry keeps none.
                        Self::demote_locked(inner, &id);
                    } else if changed || demoted {
                        #[cfg(test)]
                        self.retained_copies
                            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        Self::retain_file_text_locked(
                            inner,
                            self.max_bytes,
                            &id,
                            content.into_owned(),
                            true,
                        );
                    }
                    // A holder of the handle saw the old bytes; the next read that can tell them
                    // (`get_with_refresh_flag`) does. This store's own caller is handed the new
                    // bytes in its response and is not told.
                    if changed {
                        inner.refresh_pending.insert(id.clone());
                    }
                }
            }
            Self::bump_lru_locked(inner, &id);
            return id;
        }

        let id = self.mint_id(inner, "file");
        let (source_path, timestamp) = match kind {
            // An unknown read time stamps 0, so the first read of the handle re-checks the file.
            FileStore::Whole {
                source, read_mtime, ..
            } => (Some(source), capped_stamp(read_mtime, now)),
            FileStore::Snapshot => (None, now),
        };
        let (stdout, truncated, demoted) = match snapshot_cut {
            Some((cut, t)) => (cut, Some(t), false),
            None if source_path.is_some() && content.len() > self.entry_cap() => {
                (String::new(), None, true)
            }
            None => (content.into_owned(), None, false),
        };

        let entry = BufferEntry {
            command: path.into_owned(),
            stdout,
            stderr: String::new(),
            exit_code: 0,
            timestamp,
            source_path,
            content_hash: None,
            truncated,
            stderr_truncated: None,
            text_hash: Some(hash),
            demoted,
        };
        Self::admit_locked(inner, self.max_bytes, id.clone(), entry);
        id
    }

    /// Store tool output under a `@tool_*` handle, deduplicating by content.
    ///
    /// If `content` is byte-identical to a still-buffered tool entry, the
    /// existing handle is returned (and bumped to most-recently-used) instead
    /// of minting a new one. `command` holds the tool name for diagnostics.
    ///
    /// A result bigger than one entry's share ([`Self::entry_cap`]) cannot be held as JSON. It is
    /// stored in its line-addressable form ([`line_addressable_text`]), the line space every
    /// reader of the handle numbers: whole when that form fits the share, else as a marked prefix
    /// of it, so line N of the handle is line N of the whole result either way. Neither form is
    /// JSON, so `json_path` cannot read it ([`Self::entry_cap`] tells a caller when). A caller
    /// reports a cut with [`truncation_notices_in`](Self::truncation_notices_in) on the returned
    /// handle. The hash and the reshaping happen before the lock is taken.
    pub fn store_tool(&self, tool_name: &str, content: String) -> String {
        let hash = content_hash(&content);
        let cap = self.entry_cap();
        let (stdout, truncated) = if content.len() <= cap {
            // A @tool_* entry holds the complete serialized tool result.
            (content, None)
        } else {
            let lines = line_addressable_text("@tool_", content);
            if lines.len() <= cap {
                (lines, None)
            } else {
                let (cut, t) =
                    marked_prefix(&lines, cap, crate::util::text::count_lines(&lines), false);
                (cut, Some(t))
            }
        };
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());

        // Content-dedup: identical tool output already buffered → reuse handle.
        if let Some(existing) = inner.content_index.get(&hash).cloned() {
            if inner.entries.contains_key(&existing) {
                Self::bump_lru_locked(&mut inner, &existing); // re-access (ADR-3)
                return existing;
            }
            inner.content_index.remove(&hash); // defensive: stale slot, fall through
        }

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let id = self.mint_id(&mut inner, "tool");

        let entry = BufferEntry {
            command: tool_name.to_string(),
            stdout,
            stderr: String::new(),
            exit_code: 0,
            timestamp: now,
            source_path: None,
            content_hash: Some(hash.clone()),
            truncated,
            stderr_truncated: None,
            text_hash: None,
            demoted: false,
        };
        Self::admit_locked(&mut inner, self.max_bytes, id.clone(), entry);
        inner.content_index.insert(hash, id.clone());
        id
    }

    /// Mint a fresh `@ack_` handle and evict the oldest pending entry if at
    /// capacity. Caller then inserts into `pending_acks` and pushes to
    /// `pending_order`.
    fn mint_pending_handle(&self, inner: &mut BufferInner) -> String {
        let id = self.mint_id(inner, "ack");
        if inner.pending_acks.len() >= inner.max_pending {
            if let Some(oldest) = inner.pending_order.first().cloned() {
                inner.pending_order.remove(0);
                inner.pending_acks.remove(&oldest);
            }
        }
        id
    }

    /// Shared lock/mint-handle/insert/push/return skeleton behind
    /// `store_dangerous`/`store_pending_write` — they differ only in which
    /// `PendingAck` variant they construct.
    fn store_pending(&self, ack: PendingAck) -> String {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let id = self.mint_pending_handle(&mut inner);
        inner.pending_acks.insert(id.clone(), ack);
        inner.pending_order.push(id.clone());
        id
    }

    /// Store a dangerous command pending acknowledgment.
    ///
    /// Returns an opaque `@ack_<8hex>` handle. The handle carries the full
    /// execution context so the ack call needs no extra parameters — which
    /// includes `run_in_background`. That claim was false until 2026-09-16:
    /// the flag was accepted, dropped here, and the re-dispatch hardcoded
    /// foreground, so a backgrounded dangerous command blocked after its ack
    /// with nothing reporting the change.
    pub fn store_dangerous(
        &self,
        command: String,
        cwd: Option<String>,
        timeout_secs: u64,
        run_in_background: bool,
    ) -> String {
        self.store_pending(PendingAck::Command(PendingAckCommand {
            command,
            cwd,
            timeout_secs,
            run_in_background,
        }))
    }

    /// Retrieve a stored pending ack by handle.
    ///
    /// Does not consume the entry — LRU eviction handles cleanup.
    /// Returns `None` if the handle is unknown, evicted, or refers to a write
    /// rather than a command.
    pub fn get_dangerous(&self, handle: &str) -> Option<PendingAckCommand> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        match inner.pending_acks.get(handle) {
            Some(PendingAck::Command(c)) => Some(c.clone()),
            _ => None,
        }
    }
    /// Store an out-of-scope write pending acknowledgment.
    ///
    /// Returns an opaque `@ack_<8hex>` handle. The handle carries the full
    /// tool input (incl. content), so the ack call re-sends nothing.
    pub fn store_pending_write(
        &self,
        tool_name: String,
        input: serde_json::Value,
        approve_dir: PathBuf,
    ) -> String {
        self.store_pending(PendingAck::Write(PendingAckWrite {
            tool_name,
            input,
            approve_dir,
            pin_root: None,
            overwrite_guard: None,
        }))
    }
    /// Store a `create_file` write that refused an existing path, so the caller can replay it
    /// with `overwrite=true` by handle instead of sending the same content again.
    /// docs/issues/archive/2026-11-08-create-file-existing-path-refusal-makes-the-agent-resend-the-whole-write.md
    pub fn store_overwrite_replayable_write(
        &self,
        tool_name: String,
        input: serde_json::Value,
        guard: OverwriteGuard,
    ) -> String {
        self.store_pending(PendingAck::Write(PendingAckWrite {
            tool_name,
            input,
            approve_dir: guard.path.clone(),
            pin_root: None,
            overwrite_guard: Some(guard),
        }))
    }

    /// Store a write that a read-only activation refused, so the caller can replay
    /// it by handle instead of sending the same payload again.
    ///
    /// The handle carries the full tool input. Replaying it pins the call to
    /// `root`, which lifts the read-only activation for that call only
    /// (`Agent::security_config_for_write`); nothing process-wide changes.
    /// docs/issues/archive/2026-11-08-read-only-refusal-makes-the-agent-resend-the-whole-write.md
    pub fn store_pin_replayable_write(
        &self,
        tool_name: String,
        input: serde_json::Value,
        root: PathBuf,
    ) -> String {
        self.store_pending(PendingAck::Write(PendingAckWrite {
            tool_name,
            input,
            approve_dir: root.clone(),
            pin_root: Some(root),
            overwrite_guard: None,
        }))
    }

    /// Retrieve a stored pending write by handle. Returns `None` if the handle
    /// is unknown, evicted, or refers to a dangerous *command* rather than a
    /// write.
    pub fn get_pending_write(&self, handle: &str) -> Option<PendingAckWrite> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        match inner.pending_acks.get(handle) {
            Some(PendingAck::Write(w)) => Some(w.clone()),
            _ => None,
        }
    }

    /// Store a background job and return a `@bg_<8hex>` handle.
    ///
    /// **Eviction prefers a TERMINATED job and never unlinks a live job's log.**
    /// Evicting by insertion order alone deletes whatever was backgrounded
    /// first, which is on average the longest-running job — precisely the one
    /// still writing to the file being removed. The process keeps the unlinked
    /// inode open, so its output becomes unreachable while the handle reports
    /// `background job log unavailable`, sending the reader to inspect their own
    /// job when the cause was an unrelated 21st background command.
    ///
    /// When every retained job is still running there is no safe file to
    /// delete, so the oldest HANDLE is dropped and its log is left on disk for
    /// the owning process and the OS tempdir to deal with. Losing addressability
    /// is recoverable; unlinking a live log is not.
    ///
    /// docs/issues/archive/2026-09-15-background-log-eviction-deletes-a-running-jobs-log.md
    pub fn store_background(&self, job: BackgroundJob) -> String {
        // Housekeeping, once per buffer: the first spawn is the first moment the record
        // directory matters. Done before taking the pool lock, because it touches the disk.
        // A server runs it on a detached thread (a large temp directory must not delay the
        // first background spawn); a test build runs it inline, so a test can read its effect.
        self.record_sweep.call_once(|| {
            if cfg!(test) {
                run_housekeeping(&self.record_dir, self.log_dir.as_deref());
            } else {
                let record_dir = self.record_dir.clone();
                let log_dir = self.log_dir.clone();
                // A failed spawn is ignored: housekeeping is best effort and runs again at
                // the next server start.
                let _ = std::thread::Builder::new()
                    .name("bg-housekeeping".into())
                    .spawn(move || run_housekeeping(&record_dir, log_dir.as_deref()));
            }
        });
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let id = self.mint_id(&mut inner, "bg");

        if inner.background_jobs.len() >= inner.max_pending {
            // Oldest job that CANNOT still be writing, if any — see
            // `JobState::may_still_be_writing`, which answers `true` for the
            // unobservable state precisely so it is never selected here. A handle
            // present in `background_order` but absent from `background_jobs` is
            // already gone and is safe to drop.
            let terminated = inner
                .background_order
                .iter()
                .find(|oid| {
                    inner
                        .background_jobs
                        .get(*oid)
                        .is_none_or(|j| !j.state.may_still_be_writing())
                })
                .cloned();

            match terminated {
                Some(victim) => {
                    inner.background_order.retain(|oid| oid != &victim);
                    // Terminated-victim branch ONLY: a live job's record is its only
                    // channel to a waiter once the handle is gone.
                    crate::tools::job_record::remove_if_delivered(
                        &crate::tools::job_record::record_path(
                            &self.record_dir,
                            &self.record_token,
                            &victim,
                        ),
                    );
                    if let Some(job) = inner.background_jobs.remove(&victim) {
                        if let Err(e) = std::fs::remove_file(&job.log_path) {
                            tracing::debug!(
                                "failed to clean up evicted bg log {}: {}",
                                job.log_path.display(),
                                e
                            );
                        }
                    }
                }
                None => {
                    // Every retained job is live. Drop the oldest handle only.
                    if !inner.background_order.is_empty() {
                        let victim = inner.background_order.remove(0);
                        if let Some(job) = inner.background_jobs.remove(&victim) {
                            tracing::debug!(
                                "evicting live bg handle {} without unlinking {}",
                                victim,
                                job.log_path.display()
                            );
                        }
                    }
                }
            }
        }

        if job.state == JobState::Running {
            inner.running_jobs.insert(id.clone());
        }
        inner.background_jobs.insert(id.clone(), job);
        inner.background_order.push(id.clone());
        id
    }

    /// Whether a background job of this server still runs.
    pub fn has_running_job(&self) -> bool {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        !inner.running_jobs.is_empty()
    }

    /// Record a background job's observed state. Called by the supervisor task
    /// once `wait()` returns.
    ///
    /// Leaves the handles alone when this one has already been evicted: a job whose
    /// handle is gone has no reader left to inform, and the supervisor must not
    /// resurrect an entry the buffer deliberately dropped.
    pub fn set_job_state(&self, id: &str, state: JobState) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if state != JobState::Running {
            inner.running_jobs.remove(id);
        }
        if let Some(job) = inner.background_jobs.get_mut(id) {
            job.state = state;
        }
    }

    /// Name the `@cmd_*` handle that holds a background pipe's unfiltered stream. Called by the
    /// supervisor when the job ends, before `set_job_state`, so a read that sees the end state also
    /// sees the handle. Like `set_job_state`, it does nothing once the job's handle was evicted.
    pub fn set_job_unfiltered(&self, id: &str, handle: String) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(job) = inner.background_jobs.get_mut(id) {
            job.unfiltered_output = Some(handle);
        }
    }

    /// `(handle, state, command, unfiltered_output)` for every `@bg_*` handle named in a command.
    ///
    /// **This is the read path for job state, and it has to be the envelope.**
    /// A `@bg_*` handle is resolved by textual substitution into the shell
    /// command (`resolve_refs`), so it can only ever expand to a *filename* —
    /// the channel cannot carry a status, and the exit code the shell returns
    /// belongs to the reader (`tail`), not to the job. Mirrors
    /// [`Self::truncation_notices_in`], including its reason for not widening
    /// `resolve_refs`' return tuple.
    pub fn job_states_in(&self, command: &str) -> Vec<(String, JobState, String, Option<String>)> {
        static BG_RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        let re = BG_RE.get_or_init(|| Regex::new(r"@bg_[0-9a-f]{8}").expect("valid regex"));
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut seen = std::collections::HashSet::new();
        re.find_iter(command)
            .map(|m| m.as_str())
            .filter(|tok| seen.insert(*tok))
            .filter_map(|tok| {
                inner.background_jobs.get(tok).map(|j| {
                    (
                        tok.to_string(),
                        j.state.clone(),
                        j.command.clone(),
                        j.unfiltered_output.clone(),
                    )
                })
            })
            .collect()
    }

    /// Look up a background job by handle.
    pub fn get_background(&self, id: &str) -> Option<BackgroundJob> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.background_jobs.get(id).cloned()
    }

    /// Look up just the log path for a background job handle.
    ///
    /// Kept as a named accessor rather than leaving callers to reach through
    /// `get_background(..).log_path`: the substitution path in `resolve_refs`
    /// wants the path and nothing else, and saying so at the call site keeps
    /// that site from accidentally growing a dependency on job state it must
    /// not consult (it runs before the job is read, on every command).
    pub fn get_background_log(&self, id: &str) -> Option<PathBuf> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.background_jobs.get(id).map(|j| j.log_path.clone())
    }
    /// The text of `id` for a reader that addresses it by line (`read_file`, `grep`), or
    /// `Ok(None)` when the handle is not held.
    ///
    /// A pool handle is its stored stream. A `@bg_*` handle is not in the pool: its text is the
    /// job's log, read FRESH from disk on every call, because a snapshot would show a job that is
    /// still writing as it was at the first read (`resolve_refs` reads the live log for the same
    /// reason). A log over [`JOB_LOG_READ_LIMIT`] is refused with a route to `run_command`:
    /// reading it whole puts it in memory, and cutting it would show a prefix as the whole log.
    ///
    /// `docs/issues/archive/2026-10-26-grep-and-read-file-refuse-a-live-bg-handle-with-a-false-expired-message.md`
    pub fn get_stream_or_job_log(&self, id: &str) -> Result<Option<String>, RecoverableError> {
        if !id.starts_with("@bg_") {
            return Ok(self.get_stream(id));
        }
        let Some(log) = self.get_background_log(id) else {
            return Ok(None);
        };
        let through_the_shell = format!(
            "The shell reads the log on disk and needs no copy in memory: \
             run_command(\"tail -50 {id}\") or run_command(\"grep PATTERN {id}\")."
        );
        let unavailable = |e: std::io::Error| {
            RecoverableError::with_hint(
                format!("background job log unavailable: {}: {e}", log.display()),
                "Check if the process is still running; its log file no longer exists. \
                 Background logs are removed 1 h after their outcome is delivered, or 24 h \
                 after the job ended.",
            )
        };
        let len = std::fs::metadata(&log).map_err(unavailable)?.len();
        if len > JOB_LOG_READ_LIMIT {
            return Err(RecoverableError::with_hint(
                format!(
                    "background job log {id} is {len} bytes, over the {JOB_LOG_READ_LIMIT}-byte \
                     limit for reading a whole log"
                ),
                through_the_shell,
            ));
        }
        let bytes = std::fs::read(&log).map_err(unavailable)?;
        Ok(Some(String::from_utf8_lossy_owned(bytes)))
    }

    /// `"Closest live handle: <h>. "` when exactly one live handle of `handle`'s kind differs
    /// from it in at most two hex digits (a mistyped or transposed digit), else `""`. The note
    /// only names the handle: the caller still refuses, so a guess is never spliced into a
    /// command that may write. Two equally near handles name none, because either could be wrong.
    fn closest_live_note(&self, handle: &str) -> String {
        let Some((kind, digits)) = handle.rsplit_once('_') else {
            return String::new();
        };
        let prefix = format!("{kind}_");
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut near = inner.entries.keys().filter(|k| {
            k.strip_prefix(&prefix).is_some_and(|d| {
                d.len() == digits.len()
                    && d != digits
                    && d.chars()
                        .zip(digits.chars())
                        .filter(|(a, b)| a != b)
                        .count()
                        <= 2
            })
        });
        match (near.next(), near.next()) {
            (Some(one), None) => format!("Closest live handle: {one}. "),
            _ => String::new(),
        }
    }

    /// Resolve `@cmd_<8hex>` (and `@cmd_<8hex>.err`) references in a command string.
    ///
    /// Each reference is replaced with a path to a read-only temp file containing
    /// the corresponding stdout (or stderr for `.err` suffix). Returns:
    /// - The modified command string with references replaced by temp file paths
    /// - A list of temp file paths the caller must clean up via [`cleanup_temp_files`]
    /// - `is_buffer_only`: true if every file-path-like argument in the resulting
    ///   command is one of our temp files (i.e., the command operates solely on
    ///   buffered output, not real filesystem paths)
    /// - `refreshed_handles`: canonical handle IDs (e.g. `@file_abc123`) that were
    ///   auto-refreshed from disk because the underlying file had changed
    ///
    /// **A heredoc body is data: no handle inside one is read, refused or rewritten.**
    /// This was the sixth scanner over the same argument string in this process and the
    /// last one with no notion of a heredoc, so it misread a body in BOTH directions at
    /// once -- an expired handle merely *mentioned* in prose refused the whole call, and a
    /// LIVE one was silently rewritten to a temp path inside the content being written
    /// (exit 0, no warning), which is the same corruption `mask_heredoc_bodies` was written
    /// for one scanner over. See
    /// `docs/issues/archive/2026-09-21-a-buffer-handle-mentioned-in-a-heredoc-body-is-resolved-as-an-argument.md`
    /// and `CLAUDE.md` § *Parsers Over a Namespace*.
    ///
    /// Masking alone would have closed neither direction: `String::replace` rewrites
    /// *every* occurrence of a token and has no way to skip one, so offsets found on a
    /// masked copy buy nothing unless the substitution happens at those offsets too. The
    /// splice at the end of this function is the substantive half, and
    /// `mask_heredoc_bodies` (offset-preserving) rather than `strip_heredoc_bodies` (which
    /// moves every later index) is what makes those offsets addressable at all.
    pub fn resolve_refs(&self, command: &str) -> Result<(String, Vec<PathBuf>, bool, Vec<String>)> {
        // Blank heredoc bodies before ANY scan below. Byte offsets are preserved by
        // construction, so an offset found in `masked` addresses the same byte in
        // `command` -- the reason this is the masking sibling and not the stripping one.
        let masked = crate::util::path_security::mask_heredoc_bodies(command);

        // Guard: @ack_* handles are for deferred execution, not content interpolation.
        //
        // Gated on a LIVE handle lookup rather than on the token's SHAPE. `@ack_<8hex>` is
        // also a legal filename, and this check runs before shell parsing, so quoting,
        // `./` and backslashes are all invisible to it -- a shape-only refusal made such a
        // file unreachable through this tool with no way to name it, and rejected the whole
        // command over one mention anywhere in it (a heredoc body, a commit message, a
        // comment). `get_dangerous` is the same disambiguator the sibling `REF_RE` arm
        // below already applies to its own namespace.
        //
        // Anchoring the regex instead would have been dead code: run_command's early
        // dispatch (`looks_like_ack_handle`, run_command/mod.rs) returns before this
        // function is reached whenever the command IS a bare handle, so everything
        // arriving here mentions the token mid-string -- exactly the population that only
        // a lookup can classify.
        //
        // Scanned on the MASKED copy. "a heredoc body, a commit message, a comment" was
        // already this comment's own list of what must not be refused, and the first of the
        // three is the one a liveness lookup cannot reach: a LIVE ack quoted in a body is
        // refused by liveness alone, exactly as the sibling namespace was.
        static ACK_RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        if let Some(m) = ACK_RE
            .get_or_init(|| Regex::new(r"@ack_[0-9a-f]{8}").expect("valid regex"))
            .find(&masked)
        {
            let token = m.as_str();
            if self.get_dangerous(token).is_some() {
                return Err(RecoverableError::with_hint(
                    "ack handle cannot be used for interpolation",
                    format!(
                        "{token} names a pending acknowledgment, not a buffer — run it alone, \
                         run_command(\"{token}\"), to execute the command it holds. A file whose \
                         name merely looks like a handle is not refused; only a token matching a \
                         live pending ack is."
                    ),
                )
                .into());
            }
        }

        static REF_RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        let re = REF_RE.get_or_init(|| {
            Regex::new(r"@(?:cmd|file|tool|bg)_[0-9a-f]{8}(\.err)?").expect("valid regex")
        });

        // Right boundary, enforced here rather than in the pattern because `regex` has no
        // lookaround. `[0-9a-f]{8}` is not right-anchored, so `@cmd_deadbeef1` matched its
        // own 8-hex PREFIX: the call was refused naming a token SHORTER than the one typed,
        // and had that prefix been live it would instead have been spliced into the middle
        // of a longer word. A token that runs on into another word character was never this
        // handle, in either direction.
        let spans: Vec<(usize, usize)> = re
            .find_iter(&masked)
            .filter(|m| {
                !masked[m.end()..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
            })
            .map(|m| (m.start(), m.end()))
            .collect();

        if spans.is_empty() {
            return Ok((command.to_string(), vec![], false, vec![]));
        }

        // Deduplicate while preserving order (same ref token may appear twice).
        let mut seen = std::collections::HashSet::new();
        let unique_refs: Vec<&str> = spans
            .iter()
            .map(|&(start, end)| &command[start..end])
            .filter(|r| seen.insert(*r))
            .collect();

        let mut temp_paths: Vec<PathBuf> = Vec::new();
        let mut temp_path_strings: Vec<String> = Vec::new();
        let mut refreshed_handles: Vec<String> = Vec::new();
        // Token -> the text to splice in for it. Built once per UNIQUE token (a temp file
        // is materialised once however many times the handle is mentioned); the splice
        // below then walks every span.
        let mut substitutions: std::collections::HashMap<&str, String> =
            std::collections::HashMap::new();

        for token in &unique_refs {
            let is_stderr = token.ends_with(".err");
            let base_id = if is_stderr {
                &token[..token.len() - 4] // strip ".err"
            } else {
                token
            };

            // @bg_* refs always read fresh from disk — no snapshot caching.
            if base_id.starts_with("@bg_") {
                if is_stderr {
                    return Err(RecoverableError::with_hint(
                        format!("@bg_* refs do not support the .err suffix: {}", token),
                        "Background job logs capture stdout and stderr in one file. Use the bare handle (without .err).",
                    )
                    .into());
                }
                let log_path = self.get_background_log(base_id).ok_or_else(|| {
                    // Jobs of a server that is gone: the handle is dead, the job may not be.
                    let hint = self.gone_job_hint(base_id);
                    RecoverableError::with_hint(
                        format!("background job ref not found: {}", token),
                        mention_escape_hint(token, &hint),
                    )
                })?;
                // Substitute the LIVE log file directly, not a point-in-time
                // snapshot copy: a snapshot never grows, so `tail -f @bg_xxx`
                // would follow a dead file and block forever. The bg log is an
                // existing appendable file owned by the background job, so it is
                // recorded in `temp_path_strings` (for the buffer-only
                // classification) but NOT in `temp_paths` (it is not a temp to
                // delete after the command completes).
                if !log_path.exists() {
                    return Err(RecoverableError::with_hint(
                        format!("background job log unavailable: {}", log_path.display()),
                        "Check if the process is still running; its log file no longer exists. \
                         Background logs are removed 1 h after their outcome is delivered, or \
                         24 h after the job ended.",
                    )
                    .into());
                }
                // Forward-slash form, same reason as the snapshot branch below:
                // Git Bash executes the command and would eat the backslashes of
                // a native Windows path, so `cat @bg_x` would name a file that
                // does not exist and silently return nothing.
                let path_str = crate::platform::shell_path_str(&log_path);
                temp_path_strings.push(path_str.clone());
                substitutions.insert(*token, path_str);
                continue;
            }

            let (entry, was_refreshed) = self.get_with_refresh_flag(base_id).ok_or_else(|| {
                RecoverableError::with_hint(
                    format!("buffer reference not found: {}", token),
                    mention_escape_hint(
                        token,
                        &format!(
                            "{}{}",
                            // A handle near one from before a swap names other output.
                            self.before_swap(base_id)
                                .unwrap_or_else(|| self.closest_live_note(base_id)),
                            ref_gone_hint(base_id)
                        ),
                    ),
                )
            })?;

            if was_refreshed {
                refreshed_handles.push(token.to_string());
            }

            let content = if is_stderr {
                &entry.stderr
            } else {
                &entry.stdout
            };

            // Write content to a temp file.
            // @tool_* refs contain compact single-line JSON (tool result serialized
            // by serde_json::to_string).  Pretty-print it before writing so that
            // grep/sed on the temp file matches individual fields/values instead of
            // the entire JSON blob on one line.  Non-JSON content is written as-is.
            let pretty_content: String;
            let write_content: &str = if base_id.starts_with("@tool_") && !is_stderr {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(content) {
                    pretty_content =
                        serde_json::to_string_pretty(&v).unwrap_or_else(|_| content.to_string());
                    &pretty_content
                } else {
                    content
                }
            } else {
                content
            };
            let mut tmp = NamedTempFile::new()?;
            tmp.write_all(write_content.as_bytes())?;
            tmp.flush()?;

            // Make read-only on unix
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let perms = std::fs::Permissions::from_mode(0o444);
                std::fs::set_permissions(tmp.path(), perms)?;
            }

            // Persist the file — keep() is the idiomatic alternative to
            // into_temp_path() + mem::forget. Caller cleans up via cleanup_temp_files.
            let (_, path) = tmp
                .keep()
                .map_err(|e| anyhow::anyhow!("failed to persist temp file: {e}"))?;

            // Forward-slash form: the command is executed by a POSIX shell on
            // both platforms now, and Git Bash would eat the backslashes of a
            // native Windows path (`C:\a\b` -> `C:ab`). Pushed into
            // `temp_path_strings` in the same form so the `is_buffer_only`
            // match below still recognises these as our own temp files.
            let path_str = crate::platform::shell_path_str(&path);
            temp_path_strings.push(path_str.clone());
            substitutions.insert(*token, path_str);
            temp_paths.push(path);
        }

        // Splice at the offsets the masked scan returned, rather than replacing the token
        // text. `String::replace` rewrites EVERY occurrence and has no way to skip one, so
        // it would have put the temp path back into the heredoc body the mask exists to
        // exclude -- masking without this rewrite changes nothing in the silent direction.
        // Spans arrive from `find_iter` in ascending, non-overlapping order, which is what
        // lets a single forward cursor copy the gaps between them.
        let mut result = String::with_capacity(command.len());
        let mut cursor = 0usize;
        for &(start, end) in &spans {
            let token = &command[start..end];
            let path_str = substitutions.get(token).ok_or_else(|| {
                anyhow::anyhow!("internal: matched token {token} was never resolved")
            })?;
            result.push_str(&command[cursor..start]);
            result.push_str(path_str);
            cursor = end;
        }
        result.push_str(&command[cursor..]);

        // Determine is_buffer_only: true only when every path-like argument is one
        // of our own injected temp files. Relative paths without a ./ prefix (e.g.
        // "src/main.rs") are also treated as non-buffer-only.
        //
        // A token left literal by the mask above reaches here unsubstituted, and must be
        // inert for this classifier in BOTH directions: it is not in `temp_path_strings`
        // (nothing was materialised for it), and `is_path_like` is false for a bare
        // `@cmd_<8hex>` (no separator, no leading sigil), so it neither earns buffer-only
        // status nor revokes it. Asserted rather than assumed --
        // `a_handle_masked_out_of_substitution_is_inert_for_the_buffer_only_classifier`.
        let is_buffer_only = !shell_words(&result).iter().any(|word| {
            let is_temp = temp_path_strings
                .iter()
                .any(|tp| word.contains(tp.as_str()));
            if is_temp {
                return false;
            }
            is_path_like(word)
        });

        Ok((result, temp_paths, is_buffer_only, refreshed_handles))
    }

    /// Remove temp files created by [`resolve_refs`].
    pub fn cleanup_temp_files(paths: &[PathBuf]) {
        for path in paths {
            let _ = std::fs::remove_file(path);
        }
    }

    /// True when the command operates only on buffer refs (no bare filesystem paths).
    ///
    /// Buffer-only commands skip shell_command_mode checks and the
    /// dangerous-command speed bump because they cannot modify the real
    /// filesystem — they only read from in-memory output buffers materialized
    /// as read-only temp files.
    ///
    /// Splits with [`shell_words`], not `split_whitespace`. This function used to use
    /// the latter while its twin — the classifier inside [`Self::resolve_refs`] — used
    /// `shell_words`, so the two copies of this gate disagreed about quoted arguments.
    /// Both now route through [`is_path_like`].
    pub fn is_buffer_only(command: &str) -> bool {
        if !command.contains("@cmd_") && !command.contains("@file_") && !command.contains("@tool_")
        {
            return false;
        }
        !shell_words(command).iter().any(|w| is_path_like(w))
    }
}

/// The re-acquire half of the hint for an expired `@bg_` handle.
///
/// The handle table dies with the session, but a background job does not stop with it. When the
/// record directory names a job of this handle whose server is gone and which still runs
/// (`ExpiredJobs::running`), the hint lists it, so a caller does not start a second
/// copy of a long job beside the first. A job of this handle that ended while no server ran
/// (`ExpiredJobs::ended`) is listed in a sentence of its own: it is over, its exit
/// code was never recorded, and its log is the answer, so re-running would only repeat it. A job
/// whose end was recorded (`ExpiredJobs::finished`) is listed with its exit and its log, and
/// nothing asks to run it again. With no such job it is the plain re-run advice. At most three jobs
/// are listed per sentence. A record's text reaches the caller, so a command and an error are cut to
/// 100 characters, with their newlines and backticks replaced, and a log path is shown as one line.
fn expired_background_hint(
    running: &[crate::tools::job_record::JobRecord],
    ended: &[crate::tools::job_record::JobRecord],
    finished: &[crate::tools::job_record::JobRecord],
) -> String {
    use crate::tools::job_record::{JobRecord, RecordState};
    const PLAIN: &str = "Buffer refs expire when the session resets. Re-run the original command to get a fresh handle.";
    if running.is_empty() && ended.is_empty() && finished.is_empty() {
        return PLAIN.to_string();
    }
    let one_line = |s: &str| s.replace(['\n', '\r', '`'], " ");
    let short = |s: &str| one_line(s).chars().take(100).collect::<String>();
    let on_disk = |r: &JobRecord| {
        r.log_path
            .as_deref()
            .is_some_and(|p| std::path::Path::new(p).exists())
    };
    let list = |hint: &mut String, records: &[JobRecord]| {
        for r in records.iter().take(3) {
            let outcome = match r.state {
                RecordState::Running => String::new(),
                RecordState::Exited => r.exit_code.map_or_else(
                    || "killed by a signal · ".to_string(),
                    |code| format!("exit {code} · "),
                ),
                RecordState::Failed => {
                    format!("failed: {} · ", short(r.error.as_deref().unwrap_or("")))
                }
            };
            let log = match r.log_path.as_deref() {
                None => "no log recorded".to_string(),
                Some(_) if r.state != RecordState::Running && !on_disk(r) => {
                    "its log was removed".to_string()
                }
                Some(p) => format!("log {}", one_line(p)),
            };
            hint.push_str(&format!(
                "\n- pid {} · started {} · {outcome}{log} · command `{}`",
                r.job_pid.unwrap_or_default(),
                one_line(&r.started_at),
                short(&r.command)
            ));
        }
    };
    let mut hint = String::from("Buffer refs expire when the session resets");
    // What joins the next sentence: the first one is still open.
    let mut join = ". ";
    if !running.is_empty() {
        hint.push_str(
            ", but a background job does not stop with it. \
             A job under this handle may still run:",
        );
        list(&mut hint, running);
        join = "\n";
    }
    let over = [
        (
            ended,
            "A job under this handle ended while no server ran, so its exit code was not recorded:",
        ),
        (finished, "A job under this handle has ended:"),
    ];
    for (records, said) in over {
        if !records.is_empty() {
            hint.push_str(join);
            hint.push_str(said);
            list(&mut hint, records);
            join = "\n";
        }
    }
    if !running.is_empty() {
        hint.push_str(
            "\nWait for the job (its log holds the output) or stop it before you re-run the command, \
             or a second copy starts beside it.",
        );
    } else if !ended.is_empty() {
        hint.push_str(
            "\nRead its log for the output; re-run the command only if the job did not finish.",
        );
    } else if finished.iter().take(3).any(on_disk) {
        hint.push_str("\nRead its log for the output.");
    }
    hint
}

/// The escape clause carried by every "handle-shaped token did not resolve" refusal.
///
/// Shared by the two refusal sites so there is ONE place to change and ONE site to mutate;
/// two copies of a remedy sentence drift, and this file has already paid for that once
/// (`is_path_like`, whose two copies disagreed about `../`).
///
/// It exists because a guard's PREDICATE is what gets asserted and its REMEDY is untested
/// by construction unless someone writes for it. Before this, a caller who wanted to
/// *mention* a handle rather than resolve it had no answer at all — the refusal named the
/// token and offered only "re-run the command", which is advice for a different problem.
/// `CLAUDE.md` § *Parsers Over a Namespace*: where an escape exists, name it at the refusal
/// site; where one does not, say so there — "a documented limitation and a silent
/// reinterpretation cost a reader very different amounts". Both halves are here, because
/// both are true: a heredoc body IS an escape, and quoting is NOT one.
///
/// The second sentence is load-bearing and reads like a caveat: single-quoting is the first
/// thing a caller tries (it was hypothesis 1 in the bug file), it is invisible to this scan,
/// and making it an escape is not available — `cat '@cmd_1a2b3c4d'` is an ordinary, correct
/// way to name a buffer, so honouring the quotes would silently stop resolving it.
fn mention_escape_hint(token: &str, reacquire: &str) -> String {
    format!(
        "{reacquire} To MENTION {token} literally instead of resolving it, put it inside a \
         quoted heredoc body (`<<'EOF' … EOF`): a heredoc body is data, and no handle in one \
         is resolved, refused or rewritten — live or expired. Quoting alone is NOT an escape: \
         `'{token}'` is still resolved, because this scan runs before any shell parse."
    )
}

/// Whether the shell will turn `word` into a filesystem path.
///
/// Single source of truth for the buffer-only classifier. There were two copies of
/// this rule — the closure in [`OutputBuffer::resolve_refs`] and the body of
/// [`OutputBuffer::is_buffer_only`] — and they had already diverged: only one
/// recognised `../`, and only one split quote-aware. Both now call this.
///
/// The question is deliberately "will the SHELL make this a path", not "does this
/// look like a path to a reader". Those diverge exactly at tilde, parameter and glob
/// expansion, and treating `~`, `$HOME` and `*` as non-paths let a command carrying a
/// buffer ref skip BOTH the dangerous-command gate and the source-file block — `rm -rf
/// ~/x` next to a `@cmd_*` ref read as buffer-only. See
/// `docs/issues/archive/2026-08-08-buffer-only-gate-misses-tilde-and-home.md`.
///
/// **Sigils count only at the START of a word, not anywhere in it.** `contains` was
/// tried first and over-blocked the buffer workflows this classifier exists to serve:
/// `awk '{print $0}' @cmd_x` (the `$0` is single-quoted, so the shell never expands
/// it) and `grep '.*ERROR' @cmd_x` (a regex, not a glob) both became non-buffer-only,
/// which would make the documented `@ref` pipelines demand an acknowledgement. A word
/// that *begins* with `~`, `$` or `*` is being used as a path; one that merely
/// contains the character is usually data. Note that `shell_words` has already
/// stripped the quotes by this point, so quoting cannot be consulted here — the
/// leading-sigil rule is the available proxy.
///
/// Residual, accepted: `rm -rf x$HOME` and `--out=$HOME/x` are not flagged. Both are
/// contrived and neither is a regression — the first was never caught, and the second
/// is excluded by the pre-existing flag-sigil rule below.
///
/// Erring is otherwise one-directional: a false `true` only makes the gates RUN, a
/// false `false` skips them. `?` and `[` stay excluded for the same reason `contains`
/// was dropped — they are regex metacharacters far more often than path ones.
fn is_path_like(word: &str) -> bool {
    // Absolute or explicitly-relative paths.
    if word.starts_with('/') || word.starts_with("./") || word.starts_with("../") {
        return true;
    }
    // Words the shell expands into a path: `~/x`, `$HOME/x`, `$PROJECT_ROOT`, `*.rs`.
    if word.starts_with('~') || word.starts_with('$') || word.starts_with('*') {
        return true;
    }
    // Relative paths with a directory separator but no leading flag sigil
    // (e.g. "src/main.rs") — flags like "--format=a/b" are excluded by the '-' check.
    !word.starts_with('-') && word.contains('/')
}

/// Naive shell word splitter: splits on whitespace, respecting single/double quotes.
/// Used only for `is_buffer_only` heuristic — not a full POSIX parser.
fn shell_words(s: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escape_next = false;

    for ch in s.chars() {
        if escape_next {
            current.push(ch);
            escape_next = false;
            continue;
        }
        match ch {
            '\\' if !in_single => escape_next = true,
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            c if c.is_whitespace() && !in_single && !in_double => {
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}
/// Whether `id` was made before `at`, both the low 32 bits of a clock in ms. The difference
/// wraps and is read as signed, so the two sides of a wrap compare right.
fn made_before(id: u32, at: u32) -> bool {
    (id.wrapping_sub(at) as i32) < 0
}

/// `word` without its `.err`, when it has the form of a handle that a buffer gives.
fn in_handle_form(word: &str) -> Option<&str> {
    let word = word.trim();
    let handle = word.strip_suffix(".err").unwrap_or(word);
    let (kind, digits) = handle.split_once('_')?;
    let real = ["@cmd", "@tool", "@file", "@bg", "@ack"].contains(&kind)
        && digits.len() == 8
        && digits
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    real.then_some(handle)
}

/// Returns true when `s` is a bare `@ack_<8hex>` handle.
pub(crate) fn looks_like_ack_handle(s: &str) -> bool {
    let s = s.trim();
    if !s.starts_with("@ack_") {
        return false;
    }
    let suffix = &s[5..]; // after "@ack_"
    suffix.len() == 8 && suffix.chars().all(|c| c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_and_get() {
        let buf = OutputBuffer::new(10);
        let id = buf.store("echo hello".into(), "hello\n".into(), String::new(), 0);
        assert!(id.starts_with("@cmd_"));
        assert_eq!(id.len(), "@cmd_".len() + 8); // 8 hex chars

        let entry = buf.get(&id).expect("entry should exist");
        assert_eq!(entry.command, "echo hello");
        assert_eq!(entry.stdout, "hello\n");
        assert_eq!(entry.stderr, "");
        assert_eq!(entry.exit_code, 0);
    }
    #[cfg(unix)]
    #[test]
    fn pid_alive_tells_this_process_from_a_pid_nothing_can_hold() {
        assert!(pid_alive(std::process::id()), "this process is alive");
        // Above the kernel's pid_max (at most 2^22), so no process can hold it.
        assert!(!pid_alive(i32::MAX as u32), "no process holds i32::MAX");
    }

    /// A record directory under a tempdir subdirectory: `write_record` creates it owner-only,
    /// and refuses a pre-existing directory that others can reach (the tempdir itself is 0755).
    fn record_buffer(tmp: &tempfile::TempDir) -> OutputBuffer {
        OutputBuffer::new(20).with_record_dir(tmp.path().join("bg"))
    }

    fn exited_job(dir: &Path) -> BackgroundJob {
        BackgroundJob {
            log_path: dir.join("never-written.log"),
            command: "true".to_string(),
            state: JobState::Exited { code: Some(0) },
            unfiltered_output: None,
        }
    }

    fn running_job(dir: &Path) -> BackgroundJob {
        BackgroundJob {
            log_path: dir.join("never-written.log"),
            command: "sleep 1".to_string(),
            state: JobState::Running,
            unfiltered_output: None,
        }
    }

    /// Write the finished record the supervisor would have written for `handle`.
    fn write_exited_record(buf: &OutputBuffer, handle: &str) -> PathBuf {
        let path =
            crate::tools::job_record::record_path(buf.record_dir(), buf.record_token(), handle);
        let mut rec = crate::tools::job_record::JobRecord::running(handle, "true", None);
        rec.finish(&JobState::Exited { code: Some(0) });
        crate::tools::job_record::write_record(&path, &rec).unwrap();
        path
    }

    fn delivered_marker(record: &Path) -> PathBuf {
        let mut s = record.as_os_str().to_owned();
        s.push(".delivered");
        PathBuf::from(s)
    }

    const DAY: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

    /// Set `path`'s mtime to `age` ago.
    fn age_file(path: &Path, age: std::time::Duration) {
        std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - age)
            .unwrap();
    }

    /// Write `name` into `dir` with the given age.
    fn aged_file(dir: &Path, name: &str, age: std::time::Duration) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, b"output").unwrap();
        age_file(&path, age);
        path
    }

    #[test]
    fn housekeeping_removes_an_old_side_file_of_a_killed_servers_background_pipe() {
        let tmp = tempfile::tempdir().unwrap();
        let logs = tmp.path().join("logs");
        std::fs::create_dir(&logs).unwrap();
        let record_dir = tmp.path().join("bg");
        let capture = aged_file(&logs, "codescout-unfiltered-old", 30 * DAY);
        let status = aged_file(&logs, "codescout-producer-status-old", 30 * DAY);
        let pid = aged_file(&logs, "codescout-tee-pid-old", 30 * DAY);
        // A job may run past a day, and a running job holds neither its pid nor its status
        // file open: a file younger than a record retention stays.
        let young_pid = aged_file(&logs, "codescout-tee-pid-young", 3 * DAY);
        let foreign = aged_file(&logs, "codescout-unrelated-old", 30 * DAY);

        run_housekeeping(&record_dir, Some(&logs));

        assert!(
            !capture.exists() && !status.exists() && !pid.exists(),
            "the old side files of a pipe that no live server owns are reclaimed"
        );
        assert!(young_pid.exists(), "a side file under a week old is kept");
        assert!(
            foreign.exists(),
            "a file with another name is never touched"
        );
    }

    #[test]
    fn housekeeping_removes_an_old_loose_log_and_keeps_a_young_one() {
        let tmp = tempfile::tempdir().unwrap();
        let logs = tmp.path().join("logs");
        std::fs::create_dir(&logs).unwrap();
        let record_dir = tmp.path().join("bg");
        let old = aged_file(&logs, "codescout-bg-old.log", 30 * DAY);
        let young = aged_file(&logs, "codescout-bg-young.log", std::time::Duration::ZERO);
        let foreign = aged_file(&logs, "unrelated.log", 30 * DAY);

        run_housekeeping(&record_dir, Some(&logs));

        assert!(
            !old.exists(),
            "an old loose log no record names is reclaimed"
        );
        assert!(young.exists(), "a young loose log is kept");
        assert!(
            foreign.exists(),
            "a file that is not a codescout-bg log is never touched"
        );
    }

    #[test]
    fn housekeeping_keeps_a_running_jobs_logs() {
        use crate::tools::job_record::{record_path, write_record, JobRecord};
        let tmp = tempfile::tempdir().unwrap();
        let logs = tmp.path().join("logs");
        std::fs::create_dir(&logs).unwrap();
        let record_dir = tmp.path().join("bg");

        // A running job on a live server (this process): kept however old the files are.
        let live_log = aged_file(&logs, "codescout-bg-live.log", 30 * DAY);
        let live_rec = record_path(&record_dir, "00000001", "@bg_00000001");
        let rec = JobRecord::running("@bg_00000001", "sleep 1", None).with_log_path(&live_log);
        write_record(&live_rec, &rec).unwrap();
        age_file(&live_rec, 30 * DAY);

        // A running job whose server is gone, inside RECORD_MAX_AGE: it may be an orphan that
        // still writes, so its log is kept.
        let orphan_log = aged_file(&logs, "codescout-bg-orphan.log", 2 * DAY);
        let orphan_rec = record_path(&record_dir, "00000002", "@bg_00000002");
        let mut rec =
            JobRecord::running("@bg_00000002", "sleep 1", None).with_log_path(&orphan_log);
        rec.server_pid = i32::MAX as u32;
        write_record(&orphan_rec, &rec).unwrap();
        age_file(&orphan_rec, 2 * DAY);

        // The witness: an old unrecorded log goes, so the sweeps really ran.
        let witness = aged_file(&logs, "codescout-bg-witness.log", 30 * DAY);

        run_housekeeping(&record_dir, Some(&logs));

        assert!(!witness.exists(), "the housekeeping ran");
        assert!(
            live_log.exists() && live_rec.exists(),
            "a live running job keeps log and record"
        );
        assert!(
            orphan_log.exists() && orphan_rec.exists(),
            "a dead server's running job keeps its log"
        );
    }

    /// A record dir holding one exited record, a month old, that names a log in `logs` last
    /// written before it; the dir is then set to `mode`. Returns (record, log).
    #[cfg(unix)]
    fn old_record_naming_its_log(record_dir: &Path, logs: &Path, mode: u32) -> (PathBuf, PathBuf) {
        use crate::tools::job_record::{record_path, write_record, JobRecord};
        use std::os::unix::fs::PermissionsExt;
        let log = aged_file(logs, "codescout-bg-planted.log", 31 * DAY);
        let rec_path = record_path(record_dir, "00000001", "@bg_00000001");
        let mut rec = JobRecord::running("@bg_00000001", "true", None).with_log_path(&log);
        rec.finish(&JobState::Exited { code: Some(0) });
        write_record(&rec_path, &rec).unwrap();
        age_file(&rec_path, 30 * DAY);
        std::fs::set_permissions(record_dir, std::fs::Permissions::from_mode(mode)).unwrap();
        (rec_path, log)
    }

    /// Another local user can pre-create the fixed-name record dir open to all and plant a
    /// record naming one of OUR logs: `write_record` refuses such a dir, and so must the
    /// sweeps that act on what a record names.
    #[cfg(unix)]
    #[test]
    fn housekeeping_ignores_the_records_of_a_record_dir_others_can_reach() {
        let tmp = tempfile::tempdir().unwrap();
        let logs = tmp.path().join("logs");
        std::fs::create_dir(&logs).unwrap();
        let record_dir = tmp.path().join("bg");
        let (rec, log) = old_record_naming_its_log(&record_dir, &logs, 0o755);

        run_housekeeping(&record_dir, Some(&logs));

        assert!(
            log.exists(),
            "a record in a dir others can reach removed a log"
        );
        assert!(
            rec.exists(),
            "a record in a dir others can reach was acted on"
        );
    }

    /// The control for the test above: the same record in an owner-only dir is acted on.
    #[cfg(unix)]
    #[test]
    fn housekeeping_acts_on_the_records_of_an_owner_only_record_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let logs = tmp.path().join("logs");
        std::fs::create_dir(&logs).unwrap();
        let record_dir = tmp.path().join("bg");
        let (rec, log) = old_record_naming_its_log(&record_dir, &logs, 0o700);

        run_housekeeping(&record_dir, Some(&logs));

        assert!(!log.exists() && !rec.exists());
    }

    /// The loose sweep's `recorded` set is read AFTER the record sweeps: a record
    /// `sweep_stale` removed no longer shields the log it named. Here that log is newer than
    /// its record, so `sweep_stale` keeps it; old and held by nobody, the loose sweep takes it.
    #[test]
    fn housekeeping_reads_the_recorded_logs_after_the_record_sweeps() {
        use crate::tools::job_record::{record_path, write_record, JobRecord};
        let tmp = tempfile::tempdir().unwrap();
        let logs = tmp.path().join("logs");
        std::fs::create_dir(&logs).unwrap();
        let record_dir = tmp.path().join("bg");
        let log = aged_file(&logs, "codescout-bg-after.log", 10 * DAY);
        let rec_path = record_path(&record_dir, "00000001", "@bg_00000001");
        let mut rec = JobRecord::running("@bg_00000001", "true", None).with_log_path(&log);
        rec.finish(&JobState::Exited { code: Some(0) });
        write_record(&rec_path, &rec).unwrap();
        age_file(&rec_path, 30 * DAY);

        run_housekeeping(&record_dir, Some(&logs));

        assert!(!rec_path.exists(), "the stale record is swept");
        assert!(
            !log.exists(),
            "a log whose record was swept in this pass is a loose log in the same pass"
        );
    }

    #[test]
    fn the_loose_sweep_waits_a_whole_record_retention_without_the_open_file_scan() {
        use crate::tools::job_record::{LOG_MAX_AGE, RECORD_MAX_AGE};
        assert_eq!(loose_min_age(true), LOG_MAX_AGE);
        assert_eq!(loose_min_age(false), RECORD_MAX_AGE);
    }

    /// Removes the planted file even when an assertion fails first.
    struct Planted(PathBuf);
    impl Drop for Planted {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn a_test_built_output_buffer_never_scans_the_real_temp_dir() {
        // An old, unrecorded `codescout-bg-*.log` in the REAL temp dir: the loose sweep would
        // reclaim it if it ever ran against that directory.
        let planted = Planted(std::env::temp_dir().join(format!(
            "codescout-bg-reaper-isolation-{}.log",
            uuid::Uuid::new_v4().simple()
        )));
        std::fs::write(&planted.0, b"planted by a test; safe to delete").unwrap();
        age_file(&planted.0, 30 * DAY);

        let tmp = tempfile::tempdir().unwrap();
        let buf = record_buffer(&tmp);
        // The field is the guarantee; the planted file below only shows it held this time
        // (a real server's own housekeeping could race a bare file check).
        assert!(
            buf.log_dir.is_none(),
            "a test-built buffer has no log directory"
        );
        buf.store_background(exited_job(tmp.path()));

        assert!(
            planted.0.exists(),
            "a test-built buffer must not scan the real temp dir"
        );
    }

    #[test]
    fn store_background_runs_the_housekeeping_once() {
        let tmp = tempfile::tempdir().unwrap();
        let logs = tmp.path().join("logs");
        std::fs::create_dir(&logs).unwrap();
        let buf = record_buffer(&tmp).with_log_dir(logs.clone());
        let first = aged_file(&logs, "codescout-bg-first.log", 30 * DAY);

        buf.store_background(exited_job(tmp.path()));
        assert!(
            !first.exists(),
            "the first background store runs the housekeeping"
        );

        let second = aged_file(&logs, "codescout-bg-second.log", 30 * DAY);
        buf.store_background(exited_job(tmp.path()));
        assert!(second.exists(), "a later store does not run it again");
    }

    #[test]
    fn evicting_a_terminated_job_removes_its_record_only_when_delivered() {
        let tmp = tempfile::tempdir().unwrap();
        let buf = record_buffer(&tmp);
        let first = buf.store_background(exited_job(tmp.path()));
        let second = buf.store_background(exited_job(tmp.path()));
        let delivered = write_exited_record(&buf, &first);
        let undelivered = write_exited_record(&buf, &second);
        std::fs::write(delivered_marker(&delivered), b"").unwrap();
        // 18 live fillers bring the table to max_pending (20); two more stores evict the two
        // terminated jobs, oldest first.
        for _ in 0..18 {
            buf.store_background(running_job(tmp.path()));
        }
        assert!(delivered.exists() && undelivered.exists());
        buf.store_background(running_job(tmp.path()));
        buf.store_background(running_job(tmp.path()));
        assert!(
            buf.job_states_in(&first).is_empty() && buf.job_states_in(&second).is_empty(),
            "both terminated handles must have been evicted"
        );
        assert!(
            !delivered.exists() && !delivered_marker(&delivered).exists(),
            "an evicted job whose outcome was delivered loses its record"
        );
        assert!(
            undelivered.exists(),
            "an evicted job whose outcome was NOT delivered keeps its record"
        );
    }

    #[test]
    fn evicting_a_live_job_never_removes_its_record() {
        let tmp = tempfile::tempdir().unwrap();
        let buf = record_buffer(&tmp);
        let live = buf.store_background(running_job(tmp.path()));
        let path =
            crate::tools::job_record::record_path(buf.record_dir(), buf.record_token(), &live);
        let rec = crate::tools::job_record::JobRecord::running(&live, "sleep 1", None);
        crate::tools::job_record::write_record(&path, &rec).unwrap();
        std::fs::write(delivered_marker(&path), b"").unwrap();
        for _ in 0..20 {
            buf.store_background(running_job(tmp.path()));
        }
        assert!(
            buf.job_states_in(&live).is_empty(),
            "the live handle was evicted"
        );
        assert!(
            path.exists(),
            "a live job's record must survive its handle's eviction"
        );
    }

    /// A second server must not give the ids of the first one again: `@bg_` ids are made
    /// like the other handles.
    #[test]
    fn bg_ids_do_not_restart_from_one() {
        let tmp = tempfile::tempdir().unwrap();
        let first = record_buffer(&tmp).store_background(running_job(tmp.path()));
        std::thread::sleep(std::time::Duration::from_millis(5));
        let second = record_buffer(&tmp).store_background(running_job(tmp.path()));
        assert_ne!(first, second);
        let digits = first.strip_prefix("@bg_").unwrap();
        assert_eq!(digits.len(), 8, "{first}");
        let made_at = u32::from_str_radix(digits, 16).unwrap();
        let age = (now_ms() as u32).wrapping_sub(made_at);
        assert!(age < 60_000, "{first} is not made from the clock");
    }

    /// A handle of `kind` whose id was made `ago_ms` ago, as an earlier server makes it.
    fn made_ago(kind: &str, ago_ms: u64) -> String {
        format!("@{kind}_{:08x}", (now_ms() - ago_ms) as u32)
    }

    fn swapped(buf: OutputBuffer) -> OutputBuffer {
        buf.note_swap("14:05".into());
        buf
    }

    #[cfg(unix)]
    const FACT: &str = "from before the swap to a new codescout at 14:05";
    const RUN_AGAIN: &str =
        "from before the swap to a new codescout at 14:05; run the command again. ";

    const READ_AGAIN: &str =
        "from before the swap to a new codescout at 14:05; read the file again. ";

    fn refusal_hint(buf: &OutputBuffer, command: &str) -> String {
        let err = buf.resolve_refs(command).unwrap_err();
        let refusal = err.downcast_ref::<RecoverableError>().unwrap();
        refusal.hint().unwrap().to_string()
    }

    /// `--swapped-at` is the start of the new server, and the old one serves on after it: the
    /// line runs at the first handle of the new server, which comes after the change.
    #[test]
    fn a_handle_made_before_this_server_gave_or_saw_one_is_from_before_the_swap() {
        let buf = swapped(OutputBuffer::new(4));
        for ago in [50, 60_000, 86_400_000] {
            for kind in ["cmd", "file", "tool", "ack", "bg"] {
                let old = made_ago(kind, ago);
                let lead = if kind == "file" {
                    READ_AGAIN
                } else {
                    RUN_AGAIN
                };
                assert_eq!(buf.before_swap(&old).as_deref(), Some(lead), "{old}");
            }
        }
        assert_eq!(
            OutputBuffer::new(4).before_swap(&made_ago("cmd", 60_000)),
            None
        );
    }

    /// Each kind of id is made from the clock, and one that left the pool is not called old.
    #[test]
    fn an_id_of_this_server_that_is_gone_is_not_called_old() {
        let tmp = tempfile::tempdir().unwrap();
        let buf = swapped(record_buffer(&tmp));
        let text = |n: usize| format!("text {n}");
        let cmd = |n| buf.store(text(n), text(n), String::new(), 0);
        let file = |n: usize| buf.store_file(format!("/no/{n}"), text(n));
        let tool = |n| buf.store_tool("tree", text(n));
        let ack = |n| buf.store_dangerous(text(n), None, 1, false);
        let bg = |_| buf.store_background(running_job(tmp.path()));
        let kinds: [(&str, &dyn Fn(usize) -> String); 5] = [
            ("cmd", &cmd),
            ("file", &file),
            ("tool", &tool),
            ("ack", &ack),
            ("bg", &bg),
        ];
        for (kind, make) in kinds {
            let first = make(0);
            // More than each store holds.
            for n in 1..=25 {
                make(n);
            }
            let held = buf.get(&first).is_some()
                || buf.get_dangerous(&first).is_some()
                || buf.get_background(&first).is_some();
            assert!(!held, "{kind}: {first} is still held");
            let digits = first.strip_prefix(&format!("@{kind}_")).unwrap();
            let age = (now_ms() as u32).wrapping_sub(u32::from_str_radix(digits, 16).unwrap());
            // The counter is in the id, so it can be a little ahead of the clock.
            let ahead = age.wrapping_neg();
            assert!(age < 60_000 || ahead < 1_000, "{kind}: {first}");
            assert_eq!(buf.before_swap(&first), None, "{kind}");
        }
    }

    #[test]
    fn the_id_compare_holds_across_the_wrap_of_the_32_bits() {
        assert!(made_before(0xffff_fff0, 0x0000_0010));
        assert!(!made_before(0x0000_0010, 0xffff_fff0));
        assert!(made_before(0x0000_000f, 0x0000_0010));
        assert!(!made_before(0x0000_0010, 0x0000_0010));
        assert!(!made_before(0x0000_0011, 0x0000_0010));

        let buf = swapped(OutputBuffer::new(4));
        buf.first_use_ms.set(0x0000_0010).unwrap();
        assert!(buf.before_swap("@cmd_fffffff0").is_some());
        assert_eq!(buf.before_swap("@cmd_00000020"), None);
    }

    /// A mistyped new handle keeps the guess at the near one; an old one near it gets none,
    /// because the near handle names other output.
    #[test]
    fn the_guess_at_a_near_handle_stays_for_a_handle_of_this_server_only() {
        let near_of = |held: &str| {
            let other = if held.ends_with('0') { "1" } else { "0" };
            format!("{}{other}", &held[..held.len() - 1])
        };
        let buf = swapped(OutputBuffer::new(4));
        buf.before_swap(&made_ago("cmd", 60_000));
        std::thread::sleep(std::time::Duration::from_millis(30));
        let held = buf.store("cmd".into(), "out".into(), String::new(), 0);
        let hint = refusal_hint(&buf, &format!("cat {}", near_of(&held)));
        assert!(hint.starts_with("Closest live handle: "), "{hint}");
        assert!(!hint.contains("before the swap"), "{hint}");

        let buf = swapped(OutputBuffer::new(4));
        buf.first_use_ms.set((now_ms() + 60_000) as u32).unwrap();
        let held = buf.store("cmd".into(), "out".into(), String::new(), 0);
        let hint = refusal_hint(&buf, &format!("cat {}", near_of(&held)));
        assert!(hint.starts_with(RUN_AGAIN), "{hint}");
        assert!(!hint.contains("Closest live handle"), "{hint}");
    }

    /// A second run beside a job that still runs does harm, so the hint does not ask for one.
    #[cfg(unix)]
    #[test]
    fn an_old_job_handle_whose_job_still_runs_does_not_ask_for_a_second_run() {
        use crate::tools::job_record::{record_path, write_record, JobRecord};
        let tmp = tempfile::tempdir().unwrap();
        let buf = swapped(record_buffer(&tmp));
        let handle = made_ago("bg", 60_000);
        let gone = made_ago("bg", 90_000);

        let mut orphan = JobRecord::running(&handle, "cargo test", Some(std::process::id()));
        orphan.server_pid = i32::MAX as u32;
        let path = record_path(buf.record_dir(), "aaaaaaaa", &handle);
        write_record(&path, &orphan).unwrap();

        let by_the_shell = refusal_hint(&buf, &format!("tail {handle}"));
        for hint in [by_the_shell, buf.gone_hint(&handle)] {
            assert!(hint.starts_with(&format!("{FACT}. ")), "{hint}");
            assert!(!hint.contains("run the command again"), "{hint}");
            assert!(hint.contains("cargo test"), "the job is listed: {hint}");
        }
        for hint in [
            refusal_hint(&buf, &format!("tail {gone}")),
            buf.gone_hint(&gone),
        ] {
            assert!(hint.starts_with(RUN_AGAIN), "{hint}");
        }
    }

    /// The usual case after a swap, since a running job holds one back: the job ended, its end
    /// is on record, and a second run would repeat a build or a deploy that is done.
    #[cfg(unix)]
    #[test]
    fn an_old_job_handle_whose_job_is_over_does_not_ask_for_a_second_run() {
        use crate::tools::job_record::{record_path, write_record, JobRecord};
        let tmp = tempfile::tempdir().unwrap();
        let buf = swapped(record_buffer(&tmp));
        let gone = i32::MAX as u32;
        let log = tmp.path().join("codescout-bg-done.log");
        std::fs::write(&log, "ok").unwrap();
        let log_text = log.display().to_string();
        let lost = tmp.path().join("codescout-bg-lost.log");

        let cases: [(u64, Option<JobState>, &Path, &[&str]); 5] = [
            (
                60_000,
                Some(JobState::Exited { code: Some(3) }),
                &log,
                &["has ended", " · exit 3 · ", &log_text],
            ),
            (
                61_000,
                Some(JobState::Exited { code: None }),
                &log,
                &["has ended", " · killed by a signal · "],
            ),
            (
                62_000,
                Some(JobState::Failed {
                    error: "no\nshell".into(),
                }),
                &log,
                &["has ended", " · failed: no shell · "],
            ),
            (
                63_000,
                Some(JobState::Exited { code: Some(0) }),
                &lost,
                &["has ended", " · exit 0 · its log was removed · "],
            ),
            // No record of the end: the job died after its server.
            (
                64_000,
                None,
                &log,
                &["ended while no server ran", &log_text],
            ),
        ];
        for (ago, end, log_path, says) in cases {
            let handle = made_ago("bg", ago);
            let mut record =
                JobRecord::running(&handle, "cargo build", Some(gone - 1)).with_log_path(log_path);
            record.server_pid = gone;
            if let Some(end) = &end {
                record.finish(end);
            }
            write_record(&record_path(buf.record_dir(), "aaaaaaaa", &handle), &record).unwrap();

            let by_read_file = buf.gone_hint(&handle);
            let by_the_shell = refusal_hint(&buf, &format!("tail {handle}"));
            assert!(
                by_the_shell.starts_with(&by_read_file),
                "one text for both paths:\n{by_the_shell}\n{by_read_file}"
            );
            assert_eq!(buf.gone_hint(&format!("{handle}.err")), by_read_file);
            assert!(
                by_read_file.starts_with(&format!("{FACT}. ")),
                "{by_read_file}"
            );
            assert!(
                !by_read_file.contains("run the command again"),
                "{by_read_file}"
            );
            assert!(!by_read_file.contains("Re-run"), "{by_read_file}");
            for said in says {
                assert!(by_read_file.contains(said), "{said}: {by_read_file}");
            }
        }

        // With no record left, and with one that this server wrote, the whole advice stays.
        let others = made_ago("bg", 70_000);
        let mut record = JobRecord::running(&others, "cargo build", None);
        record.finish(&JobState::Exited { code: Some(0) });
        write_record(&record_path(buf.record_dir(), "bbbbbbbb", &others), &record).unwrap();
        for handle in [others, made_ago("bg", 80_000)] {
            let hint = buf.gone_hint(&handle);
            assert!(hint.starts_with(RUN_AGAIN), "{hint}");
            assert!(hint.contains("Re-run the original command"), "{hint}");
        }
    }

    /// The launcher keeps the old server for a while after the change, so the end that it
    /// recorded is under a server that still lives.
    #[cfg(unix)]
    #[test]
    fn an_old_job_handle_is_answered_while_the_old_server_still_lives() {
        use crate::tools::job_record::{record_path, write_record, JobRecord};
        let tmp = tempfile::tempdir().unwrap();
        let buf = swapped(record_buffer(&tmp));
        let old_server = std::os::unix::process::parent_id();
        let record = |handle: &str, end: Option<JobState>| {
            let mut record = JobRecord::running(handle, "cargo build", None);
            record.server_pid = old_server;
            if let Some(end) = &end {
                record.finish(end);
            }
            write_record(&record_path(buf.record_dir(), "aaaaaaaa", handle), &record).unwrap();
        };
        let done = made_ago("bg", 60_000);
        record(&done, Some(JobState::Exited { code: Some(0) }));
        let hint = buf.gone_hint(&done);
        assert!(hint.starts_with(&format!("{FACT}. ")), "{hint}");
        assert!(hint.contains(" · exit 0 · "), "{hint}");

        // A job that runs under a server that lives is that server's to answer for.
        let running = made_ago("bg", 61_000);
        record(&running, None);
        let hint = buf.gone_hint(&running);
        assert!(hint.starts_with(RUN_AGAIN), "{hint}");
        assert!(!hint.contains("cargo build"), "{hint}");

        // Without a swap, a live server is another session's.
        let plain = record_buffer(&tmp);
        let hint = plain.gone_hint(&done);
        assert!(!hint.contains("cargo build"), "{hint}");
    }

    #[test]
    fn the_first_background_store_sweeps_stale_records_once() {
        let tmp = tempfile::tempdir().unwrap();
        let buf = record_buffer(&tmp);
        let old = write_exited_record(&buf, "@bg_00000aaa");
        let age = |p: &Path| {
            let f = std::fs::OpenOptions::new().write(true).open(p).unwrap();
            f.set_modified(
                SystemTime::now()
                    - crate::tools::job_record::RECORD_MAX_AGE
                    - std::time::Duration::from_secs(60),
            )
            .unwrap();
        };
        age(&old);
        assert!(old.exists());
        buf.store_background(running_job(tmp.path()));
        assert!(!old.exists(), "the first store must sweep a stale record");
        // A stale record that appears later is not swept: the sweep runs once per buffer.
        let later = write_exited_record(&buf, "@bg_00000bbb");
        age(&later);
        buf.store_background(running_job(tmp.path()));
        assert!(later.exists(), "the sweep must not run on a second store");
    }

    #[test]
    fn get_missing_returns_none() {
        let buf = OutputBuffer::new(10);
        assert!(buf.get("@cmd_deadbeef").is_none());
    }

    #[test]
    fn lru_eviction() {
        let buf = OutputBuffer::new(3);
        let id1 = buf.store("cmd1".into(), "out1".into(), String::new(), 0);
        let id2 = buf.store("cmd2".into(), "out2".into(), String::new(), 0);
        let _id3 = buf.store("cmd3".into(), "out3".into(), String::new(), 0);

        // At capacity (3). Storing a 4th should evict id1 (oldest).
        let _id4 = buf.store("cmd4".into(), "out4".into(), String::new(), 0);

        assert!(buf.get(&id1).is_none(), "oldest entry should be evicted");
        assert!(buf.get(&id2).is_some(), "second entry should survive");
    }

    #[test]
    fn get_refreshes_lru_order() {
        let buf = OutputBuffer::new(3);
        let id1 = buf.store("cmd1".into(), "out1".into(), String::new(), 0);
        let _id2 = buf.store("cmd2".into(), "out2".into(), String::new(), 0);
        let _id3 = buf.store("cmd3".into(), "out3".into(), String::new(), 0);

        // Access id1 to refresh its LRU position (move to end).
        buf.get(&id1);

        // Now store a 4th entry — should evict id2 (the true oldest after refresh).
        let _id4 = buf.store("cmd4".into(), "out4".into(), String::new(), 0);

        assert!(buf.get(&id1).is_some(), "refreshed entry should survive");
        assert!(
            buf.get(&_id2).is_none(),
            "un-refreshed oldest should be evicted"
        );
    }

    #[test]
    fn stderr_suffix() {
        let buf = OutputBuffer::new(10);
        let id = buf.store("failing".into(), String::new(), "error msg".into(), 1);

        let via_err = buf
            .get(&format!("{id}.err"))
            .expect(".err suffix should work");
        assert_eq!(via_err.stderr, "error msg");
        assert_eq!(via_err.command, "failing");
    }

    #[test]
    fn resolve_refs_no_refs() {
        let buf = OutputBuffer::new(20);
        let (cmd, files, is_buffer_only, _refreshed) = buf.resolve_refs("cargo test").unwrap();
        assert_eq!(cmd, "cargo test");
        assert!(files.is_empty());
        assert!(!is_buffer_only);
        OutputBuffer::cleanup_temp_files(&files);
    }

    #[test]
    fn resolve_refs_single_ref() {
        let buf = OutputBuffer::new(20);
        let id = buf.store("prev".into(), "hello world\n".into(), "".into(), 0);
        let (cmd, files, is_buffer_only, _refreshed) =
            buf.resolve_refs(&format!("grep hello {}", id)).unwrap();
        assert!(!cmd.contains(&id));
        // Forward slash on both platforms: substituted paths are rendered for a
        // POSIX shell (`shell_path_str`), so this is no longer MAIN_SEPARATOR on
        // Windows. The assertion's point is that the ref became a real path.
        assert!(cmd.contains('/')); // temp file path
        assert_eq!(files.len(), 1);
        assert!(is_buffer_only);
        let content = std::fs::read_to_string(&files[0]).unwrap();
        assert_eq!(content, "hello world\n");
        OutputBuffer::cleanup_temp_files(&files);
    }

    #[test]
    fn resolve_refs_stderr_suffix() {
        let buf = OutputBuffer::new(20);
        let id = buf.store("prev".into(), "stdout".into(), "stderr_content".into(), 1);
        let err_ref = format!("{}.err", id);
        let (cmd, files, _, _refreshed) = buf
            .resolve_refs(&format!("grep error {}", err_ref))
            .unwrap();
        assert!(!cmd.contains(&err_ref));
        let content = std::fs::read_to_string(&files[0]).unwrap();
        assert_eq!(content, "stderr_content");
        OutputBuffer::cleanup_temp_files(&files);
    }

    #[test]
    fn resolve_refs_multiple_refs() {
        let buf = OutputBuffer::new(20);
        let id1 = buf.store("cmd1".into(), "out1".into(), "".into(), 0);
        let id2 = buf.store("cmd2".into(), "out2".into(), "".into(), 0);
        let (cmd, files, is_buffer_only, _refreshed) =
            buf.resolve_refs(&format!("diff {} {}", id1, id2)).unwrap();
        assert_eq!(files.len(), 2);
        assert!(is_buffer_only);
        assert!(!cmd.contains(&id1));
        assert!(!cmd.contains(&id2));
        OutputBuffer::cleanup_temp_files(&files);
    }

    #[test]
    fn resolve_refs_missing_ref_errors() {
        let buf = OutputBuffer::new(20);
        let result = buf.resolve_refs("grep hello @cmd_deadbeef");
        assert!(result.is_err());
    }

    #[test]
    fn resolve_refs_not_buffer_only_with_real_paths() {
        let buf = OutputBuffer::new(20);
        let id = buf.store("prev".into(), "data".into(), "".into(), 0);
        let (_, files, is_buffer_only, _refreshed) = buf
            .resolve_refs(&format!("diff {} /etc/passwd", id))
            .unwrap();
        assert!(!is_buffer_only);
        OutputBuffer::cleanup_temp_files(&files);
    }

    #[test]
    fn resolve_refs_temp_files_are_readonly() {
        let buf = OutputBuffer::new(20);
        let id = buf.store("prev".into(), "data".into(), "".into(), 0);
        let (_, files, _, _refreshed) = buf.resolve_refs(&format!("cat {}", id)).unwrap();
        assert_eq!(files.len(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = std::fs::metadata(&files[0]).unwrap().permissions();
            assert_eq!(perms.mode() & 0o777, 0o444);
        }
        OutputBuffer::cleanup_temp_files(&files);
    }

    #[test]
    fn store_file_uses_file_prefix() {
        let buf = OutputBuffer::new(20);
        let id = buf.store_file("src/main.rs".into(), "fn main() {}\n".into());
        assert!(id.starts_with("@file_"), "got: {}", id);
        let entry = buf.get(&id).unwrap();
        assert_eq!(entry.stdout, "fn main() {}\n");
        assert_eq!(entry.stderr, "");
    }

    /// Regression: storing derived content with a buffer-ref path must survive
    /// the first `get()` call. Before the fix, `source_path` was set to
    /// `PathBuf::from("@file_abc")`, `get_with_refresh_flag` called
    /// `fs::metadata("@file_abc")`, got Err, and immediately evicted the entry.
    #[test]
    fn store_file_with_buffer_ref_path_survives_get() {
        let buf = OutputBuffer::new(20);

        // Step 1: store with a buffer ref path — simulates read_file extracting
        // a portion of an existing @file_* buffer (the regression scenario)
        let derived_id = buf.store_file("@file_abc123".into(), "derived content".into());

        // Step 2 (stale assertion proving the bug existed):
        // Before the fix, source_path was PathBuf::from("@file_abc123"),
        // get_with_refresh_flag called fs::metadata on it, got Err (no such
        // file), and evicted the entry immediately. The next get() returned None.
        // With the fix, source_path is None for buffer-ref paths, so the refresh
        // check is skipped and the entry survives.

        // Step 3: the derived entry must survive get()
        let entry = buf.get(&derived_id);
        assert!(
            entry.is_some(),
            "buffer-ref-sourced entry must survive get() (was immediately evicted before fix)"
        );
        assert_eq!(entry.unwrap().stdout, "derived content");
    }

    #[test]
    fn resolve_refs_substitutes_cmd_ref() {
        let buf = OutputBuffer::new(20);
        let id = buf.store("echo hi".into(), "hello\n".into(), "".into(), 0);
        let (resolved, files, _, _refreshed) =
            buf.resolve_refs(&format!("grep hello {}", id)).unwrap();
        assert!(!resolved.contains('@'), "got: {}", resolved);
        assert!(resolved.starts_with("grep hello "));
        let after = &resolved["grep hello ".len()..];
        // The substituted token should be an absolute path. On Unix it starts
        // with the separator; on Windows it starts with a drive letter (`C:\`).
        let is_absolute_path = after.starts_with(std::path::MAIN_SEPARATOR)
            || (after.len() >= 2
                && after.as_bytes()[0].is_ascii_alphabetic()
                && after.as_bytes()[1] == b':');
        assert!(
            is_absolute_path,
            "expected path-substituted prefix, got: {}",
            resolved
        );
        OutputBuffer::cleanup_temp_files(&files);
    }

    #[test]
    fn resolve_refs_substitutes_file_ref() {
        let buf = OutputBuffer::new(20);
        let id = buf.store_file("README.md".into(), "# Hello\n".into());
        let (resolved, files, _, _refreshed) = buf.resolve_refs(&format!("wc -l {}", id)).unwrap();
        assert!(!resolved.contains('@'), "got: {}", resolved);
        OutputBuffer::cleanup_temp_files(&files);
    }

    #[test]
    fn resolve_refs_err_suffix_writes_stderr() {
        let buf = OutputBuffer::new(20);
        let id = buf.store("cmd".into(), "out".into(), "err_text".into(), 0);
        let err_ref = format!("{}.err", id);
        let (resolved, files, _, _refreshed) =
            buf.resolve_refs(&format!("grep x {}", err_ref)).unwrap();
        let tmp_path = resolved.split_whitespace().last().unwrap();
        let content = std::fs::read_to_string(tmp_path).unwrap();
        assert_eq!(content, "err_text");
        OutputBuffer::cleanup_temp_files(&files);
    }

    #[test]
    fn resolve_refs_unknown_ref_returns_error() {
        let buf = OutputBuffer::new(20);
        let result = buf.resolve_refs("grep foo @cmd_deadbeef");
        assert!(result.is_err());
    }

    /// A handle one hex digit off a live handle of the same kind names that handle in the
    /// refusal, so the fix takes one call. The refusal still refuses: a guessed handle is never
    /// spliced into a command that may write.
    #[test]
    fn resolve_refs_unknown_ref_names_the_closest_live_handle() {
        let buf = OutputBuffer::new(20);
        let live = buf.store("cmd".into(), "data".into(), "".into(), 0);
        let last = live.chars().last().unwrap();
        let other = if last == '0' { '1' } else { '0' };
        let typo = format!("{}{}", &live[..live.len() - 1], other);

        let err = buf.resolve_refs(&format!("grep x {typo}")).unwrap_err();
        let rec = err.downcast_ref::<RecoverableError>().expect("recoverable");
        let hint = rec.hint().unwrap_or_default();

        assert!(
            rec.message.starts_with("buffer reference not found"),
            "{}",
            rec.message
        );
        assert!(
            hint.contains(&format!("Closest live handle: {live}")),
            "{hint}"
        );
    }

    /// No live handle near: the refusal names none, so no hint misleads.
    #[test]
    fn resolve_refs_unknown_ref_names_no_handle_when_none_is_near() {
        let buf = OutputBuffer::new(20);
        buf.store("cmd".into(), "data".into(), "".into(), 0);

        let err = buf.resolve_refs("grep x @cmd_ffffffff").unwrap_err();
        let rec = err.downcast_ref::<RecoverableError>().expect("recoverable");
        let hint = rec.hint().unwrap_or_default();

        assert!(!hint.contains("Closest live handle"), "{hint}");
    }

    #[test]
    fn is_buffer_only_true_for_unix_tools_on_refs() {
        let buf = OutputBuffer::new(20);
        let id = buf.store("cmd".into(), "data".into(), "".into(), 0);
        let cmd = format!("grep foo {}", id);
        let (resolved, files, is_buf_only, _refreshed) = buf.resolve_refs(&cmd).unwrap();
        assert!(is_buf_only, "resolved: {}", resolved);
        OutputBuffer::cleanup_temp_files(&files);
    }

    #[test]
    fn is_buffer_only_false_for_plain_commands() {
        assert!(!OutputBuffer::is_buffer_only("grep foo /etc/passwd"));
    }

    #[test]
    fn is_buffer_only_false_for_relative_path_without_dot_prefix() {
        // Baseline: pure buffer reference with no real paths → IS buffer-only
        assert!(
            OutputBuffer::is_buffer_only("grep pattern @cmd_abc1234"),
            "pure buffer command must be classified as buffer-only"
        );

        // Stale (the bug): old code only checked '/' and './' prefixes, so
        // 'src/main.rs' (no leading '.') passed through and the command was
        // wrongly classified as buffer-only, bypassing safety checks.
        // Fixed: any word containing '/' that isn't a flag is treated as a real path.
        assert!(
            !OutputBuffer::is_buffer_only("grep pattern @cmd_abc1234 src/main.rs"),
            "relative path without ./ prefix must NOT be classified as buffer-only"
        );

        // Fresh: other real-path forms are also correctly handled
        assert!(
            !OutputBuffer::is_buffer_only("grep pattern @cmd_abc1234 ./src/main.rs"),
            "./ prefix must NOT be classified as buffer-only"
        );
        assert!(
            !OutputBuffer::is_buffer_only("grep pattern @cmd_abc1234 /tmp/file.rs"),
            "absolute path must NOT be classified as buffer-only"
        );
    }

    /// The bypass this classifier had: a command carrying a buffer ref alongside a
    /// shell-expanded path read as buffer-only, and buffer-only skips BOTH the
    /// dangerous-command gate and the source-file block. `~`, `$HOME` and `*` are
    /// not paths to a reader; they are paths to the shell.
    ///
    /// Each case is destructive-or-source-reading against a REAL path once the shell
    /// expands it, so a regression here reopens the gate skip, not just a heuristic.
    #[test]
    fn is_buffer_only_false_for_shell_expanded_paths() {
        for cmd in [
            "rm -rf ~/scratch @cmd_abc1234",
            "cat @cmd_abc1234 $HOME/.ssh/id_rsa",
            "rm -rf $PROJECT_ROOT @cmd_abc1234",
            "cat @cmd_abc1234 *.rs",
            "grep pattern @cmd_abc1234 ../src/main.rs",
        ] {
            assert!(
                !OutputBuffer::is_buffer_only(cmd),
                "shell expands this into a real path, so the gates must run: {cmd}"
            );
        }
    }

    /// Control for the case above, and it did its job: an earlier `contains('$')` /
    /// `contains('*')` rule over-blocked the `awk` and `grep` cases here, which are the
    /// documented `@ref` pipelines this classifier exists to serve. The eager
    /// path-likeness list must not swallow genuinely buffer-only commands, or every
    /// buffer workflow starts demanding an acknowledgement.
    ///
    /// The `$` and `*` here are quoted regex/awk syntax, not expansions — the shell
    /// never turns them into paths.
    #[test]
    fn is_buffer_only_still_true_for_genuine_ref_only_commands() {
        for cmd in [
            "grep ERROR @cmd_abc1234",
            "wc -l @cmd_abc1234",
            "diff @cmd_abc1234 @cmd_def5678",
            r#"awk '{print $0}' @cmd_abc1234"#,
            r#"awk '{print $1, $3}' @cmd_abc1234"#,
            r#"grep '.*ERROR' @cmd_abc1234"#,
            r#"grep 'a*b' @cmd_abc1234"#,
            "sed -n '1,20p' @cmd_abc1234",
        ] {
            assert!(
                OutputBuffer::is_buffer_only(cmd),
                "no real path here; must stay buffer-only: {cmd}"
            );
        }
    }

    /// The two copies of this rule had diverged — `is_buffer_only` split with
    /// `split_whitespace` while `resolve_refs`'s classifier used `shell_words`, so a
    /// quoted argument was read differently by the two gates. Both now go through
    /// `is_path_like` after `shell_words`; this pins the quote-aware behaviour.
    #[test]
    fn is_buffer_only_splits_quote_aware() {
        assert!(
            !OutputBuffer::is_buffer_only(r#"grep "a b" @cmd_abc1234 /tmp/x"#),
            "a quoted argument must not hide the real path that follows it"
        );
        assert!(
            OutputBuffer::is_buffer_only(r#"grep "some pattern" @cmd_abc1234"#),
            "a quoted pattern containing a space is not a path"
        );
    }

    #[test]
    fn resolve_refs_not_buffer_only_when_relative_path_arg_present() {
        let buf = OutputBuffer::new(20);
        let id = buf.store("cmd".into(), "output".into(), "".into(), 0);

        // Baseline: command with only a buffer ref → IS buffer-only (safe to skip checks)
        let (_, files, is_buf_only, _) = buf.resolve_refs(&format!("cat {id}")).unwrap();
        OutputBuffer::cleanup_temp_files(&files);
        assert!(
            is_buf_only,
            "command with only buffer refs must be buffer-only"
        );

        // Stale (the bug): old resolve_refs also classified 'grep foo @cmd src/main.rs'
        // as buffer-only because it only checked '/' and './' prefixes on real args.
        // Fixed: relative path 'src/main.rs' now marks the command as NOT buffer-only.
        let cmd = format!("grep foo {id} src/main.rs");
        let (_, files, is_buf_only, _) = buf.resolve_refs(&cmd).unwrap();
        OutputBuffer::cleanup_temp_files(&files);
        assert!(
            !is_buf_only,
            "relative path arg must not classify command as buffer-only"
        );

        // Fresh: absolute-path arg also correctly prevents buffer-only classification
        let cmd = format!("diff {id} /etc/passwd");
        let (_, files, is_buf_only, _) = buf.resolve_refs(&cmd).unwrap();
        OutputBuffer::cleanup_temp_files(&files);
        assert!(
            !is_buf_only,
            "absolute path arg must not classify command as buffer-only"
        );
    }

    #[test]
    fn store_tool_generates_tool_ref() {
        let buf = OutputBuffer::new(10);
        let id = buf.store_tool("symbols", "{\"symbols\":[]}".to_string());
        assert!(
            id.starts_with("@tool_"),
            "expected @tool_ prefix, got {}",
            id
        );
    }

    #[test]
    fn store_tool_stores_as_stdout_no_stderr() {
        let buf = OutputBuffer::new(10);
        let json = "{\"symbols\":[1,2,3]}".to_string();
        let id = buf.store_tool("symbols", json.clone());
        let entry = buf.get(&id).unwrap();
        assert_eq!(entry.stdout, json);
        assert_eq!(entry.stderr, "");
        assert_eq!(entry.exit_code, 0);
        assert_eq!(entry.command, "symbols");
    }

    #[test]
    fn resolve_refs_substitutes_tool_ref() {
        let buf = OutputBuffer::new(10);
        let json = "{\"symbols\":[]}".to_string();
        let id = buf.store_tool("symbols", json);
        let cmd = format!("jq '.symbols' {}", id);
        let (resolved, _paths, _is_buf_only, _refreshed) = buf.resolve_refs(&cmd).unwrap();
        assert!(
            !resolved.contains("@tool_"),
            "ref should be substituted, got: {}",
            resolved
        );
    }

    #[test]
    fn store_dangerous_returns_ack_handle() {
        let buf = OutputBuffer::new(10);
        let handle = buf.store_dangerous(
            "rm -rf /dist".to_string(),
            Some("frontend/".to_string()),
            30,
            false,
        );
        assert!(
            handle.starts_with("@ack_"),
            "handle should start with @ack_, got: {handle}"
        );
    }

    #[test]
    fn get_dangerous_returns_stored_command() {
        let buf = OutputBuffer::new(10);
        let handle = buf.store_dangerous(
            "rm -rf /dist".to_string(),
            Some("frontend/".to_string()),
            10,
            false,
        );
        let cmd = buf
            .get_dangerous(&handle)
            .expect("should find stored command");
        assert_eq!(cmd.command, "rm -rf /dist");
        assert_eq!(cmd.cwd, Some("frontend/".to_string()));
        assert_eq!(cmd.timeout_secs, 10);
    }

    #[test]
    fn get_dangerous_returns_none_for_unknown_handle() {
        let buf = OutputBuffer::new(10);
        assert!(buf.get_dangerous("@ack_deadbeef").is_none());
    }

    #[test]
    fn pending_acks_lru_eviction() {
        let buf = OutputBuffer::new(10);
        let mut handles = Vec::new();
        for i in 0..21u64 {
            handles.push(buf.store_dangerous(format!("cmd_{}", i), None, 30, false));
        }
        assert!(
            buf.get_dangerous(&handles[0]).is_none(),
            "oldest ack should be evicted"
        );
        assert!(
            buf.get_dangerous(&handles[20]).is_some(),
            "newest ack should survive"
        );
    }

    #[test]
    fn resolve_refs_rejects_ack_handle_interpolation() {
        let buf = OutputBuffer::new(10);
        let handle = buf.store_dangerous("rm -rf /dist".to_string(), None, 30, false);
        let result = buf.resolve_refs(&format!("grep pattern {handle}"));
        assert!(
            result.is_err(),
            "interpolating an @ack_ handle should return an error"
        );
        let msg = result.unwrap_err().to_string();
        assert!(
            msg.contains("ack handle"),
            "error should mention 'ack handle', got: {msg}"
        );
    }

    #[test]
    fn resolve_refs_distinguishes_a_live_ack_handle_from_a_file_of_the_same_name() {
        // The SAME token, twice, with only the buffer's state differing: refused when it
        // names a live pending ack, passed through when it does not. Pinning both
        // branches on ONE token is what makes this a test of the DISCRIMINATOR rather
        // than of either arm -- two tests with two different tokens would let a
        // shape-only check keep passing, because shape cannot separate them.
        let live = OutputBuffer::new(10);
        let handle = live.store_dangerous("rm -rf /dist".to_string(), None, 30, false);
        let cmd = format!("stat -c %s {handle}");

        assert!(
            live.resolve_refs(&cmd).is_err(),
            "a token naming a LIVE pending ack must still be refused"
        );

        // Same command string; a buffer that never stored that ack. Here the token is a
        // filename. The shape is byte-identical -- only the lookup tells them apart.
        let empty = OutputBuffer::new(10);
        let (resolved, temps, _is_buffer_only, _refreshed) = empty
            .resolve_refs(&cmd)
            .expect("an ack-shaped token with no live handle is a filename, not interpolation");
        assert_eq!(
            resolved, cmd,
            "the command must pass through byte-identical -- no substitution, no rewrite"
        );
        assert!(temps.is_empty(), "nothing should have been materialised");
    }

    #[test]
    fn resolve_refs_allows_a_script_that_merely_mentions_an_ack_shaped_filename() {
        // The reported failure was not a bare argument: an eight-line script carrying the
        // token on one `stat` line was refused whole, so nothing ran. Asserting on the
        // SUCCESS direction is deliberate -- an assertion that the refusal fires is
        // monotone under keeping the bug, per the bug file's "Tests added" note.
        let buf = OutputBuffer::new(10);
        let script = "echo start\nstat -c '%y  %n' ./@ack_639fc11a\necho done";
        let (resolved, _temps, _is_buffer_only, _refreshed) = buf
            .resolve_refs(script)
            .expect("a script mentioning an ack-shaped filename must be allowed to run");
        assert_eq!(resolved, script, "command must pass through unchanged");
    }

    // --- A heredoc body is data -------------------------------------------------------
    //
    // One test per guarded SITE, not one per feature: the mask feeding the REF scan, the
    // mask feeding the ACK scan, the right-boundary filter, the offset splice and the remedy
    // text are five separate lines, and a mutation killed at one says nothing about the other
    // four. Each also names the DIRECTION it is monotone under, because the loud half of this
    // bug (a refusal) and the silent half (a rewrite) are satisfied by opposite mutations.
    //
    // Bug: docs/issues/archive/2026-09-21-a-buffer-handle-mentioned-in-a-heredoc-body-is-resolved-as-an-argument.md

    #[test]
    fn an_expired_handle_mentioned_in_a_quoted_heredoc_body_is_not_refused() {
        // Mode 1 -- the loud half, and the one that cost the parent session a commit: a
        // `git commit -F -` whose PROSE quoted a handle that had expired at an MCP reconnect
        // was refused whole, and the workaround was to stop using a heredoc at all.
        let buf = OutputBuffer::new(10);
        let cmd = "cat <<'MSG'\nprose citing @cmd_deadbeef as a measurement\nMSG";
        let (resolved, temps, _is_buffer_only, _refreshed) = buf
            .resolve_refs(cmd)
            .expect("a handle mentioned in a heredoc body must not refuse the call");
        assert_eq!(resolved, cmd, "the body must pass through byte-identical");
        assert!(temps.is_empty(), "nothing should have been materialised");
    }

    #[test]
    fn a_live_handle_mentioned_in_a_quoted_heredoc_body_is_not_substituted() {
        // Mode 4 -- the silent half, and the only one that can lose data: exit 0, no warning,
        // and a temp path that will never exist written into whatever the heredoc was
        // feeding. Asserting on THIS direction is what the bug file's "Tests added" note
        // asks for; the refusal test above is monotone under keeping half the bug.
        let buf = OutputBuffer::new(10);
        let id = buf.store("prev".into(), "hello\n".into(), String::new(), 0);
        let cmd = format!("cat <<'MSG'\nprose citing the live handle {id} in a body\nMSG");
        let (resolved, temps, is_buffer_only, _refreshed) = buf.resolve_refs(&cmd).unwrap();
        assert_eq!(
            resolved, cmd,
            "a LIVE handle inside a body must not be rewritten"
        );
        assert!(
            temps.is_empty(),
            "no temp file should be materialised: {temps:?}"
        );
        assert!(
            !is_buffer_only,
            "nothing was substituted, so nothing is buffer-only"
        );
    }

    #[test]
    fn the_same_handle_is_substituted_in_command_text_and_left_literal_in_the_body() {
        // The discriminator for the SPLICE, and the only test here that a masking call alone
        // would fail. `String::replace` rewrites EVERY occurrence of a token and has no way
        // to skip one, so with the mask in place and the old substitution kept, the body
        // occurrence is still rewritten -- the two halves of the fix are separable and this
        // pins the second. ONE token in TWO positions is what makes it a test of the
        // position rather than of the token; two different handles would pass either way.
        let buf = OutputBuffer::new(10);
        let id = buf.store("prev".into(), "hello\n".into(), String::new(), 0);
        let cmd = format!("cat {id} && cat <<'MSG'\ncitation: {id}\nMSG");
        let (resolved, temps, _is_buffer_only, _refreshed) = buf.resolve_refs(&cmd).unwrap();
        assert_eq!(temps.len(), 1, "one temp file for the one real use");
        let path = crate::platform::shell_path_str(&temps[0]);
        assert!(
            resolved.contains(&format!("cat {path} &&")),
            "the command-position handle must still resolve: {resolved}"
        );
        assert_eq!(
            resolved.matches(id.as_str()).count(),
            1,
            "exactly one occurrence -- the body one -- must survive literally: {resolved}"
        );
        assert!(
            resolved.contains(&format!("citation: {id}")),
            "and it must be the body occurrence, not the argument: {resolved}"
        );
        OutputBuffer::cleanup_temp_files(&temps);
    }

    #[test]
    fn a_handle_on_the_heredoc_opener_line_is_still_resolved() {
        // The fix's ceiling, and why it is `mask_heredoc_bodies` rather than the cheaper
        // "skip the scan whenever `<<` appears": that form would trade a corruption bug for
        // silently refusing to resolve a handle in any command that happens to carry a
        // heredoc. Sibling of `mask_heredoc_bodies_keeps_a_pipe_outside_the_body`.
        let buf = OutputBuffer::new(10);
        let id = buf.store("prev".into(), "pattern\n".into(), String::new(), 0);
        let cmd = format!("grep -f {id} <<'EOF'\nhaystack line\nEOF");
        let (resolved, temps, _is_buffer_only, _refreshed) = buf.resolve_refs(&cmd).unwrap();
        assert_eq!(temps.len(), 1, "the opener-line handle must still resolve");
        assert!(
            !resolved.contains(id.as_str()),
            "opener line should have been substituted: {resolved}"
        );
        assert!(
            resolved.contains("haystack line"),
            "the body must survive verbatim: {resolved}"
        );
        OutputBuffer::cleanup_temp_files(&temps);
    }

    #[test]
    fn a_token_that_runs_on_into_another_word_character_is_not_this_handle() {
        // Mode 2, loud half. `[0-9a-f]{8}` is not right-anchored, so `@cmd_deadbeef1` matched
        // its own 8-hex PREFIX and the refusal named a token SHORTER than the one typed --
        // the tell that made the report legible in the first place.
        let buf = OutputBuffer::new(10);
        let cmd = "echo harmless @cmd_deadbeef1";
        let (resolved, temps, _is_buffer_only, _refreshed) = buf
            .resolve_refs(cmd)
            .expect("a nine-character suffix is not an eight-hex handle");
        assert_eq!(resolved, cmd);
        assert!(temps.is_empty());
    }

    #[test]
    fn a_live_handle_is_not_spliced_into_the_middle_of_a_longer_token() {
        // Mode 2, silent half -- unreported, and the half that corrupts rather than refuses.
        // The loud test above is also satisfied by a lookup-gated pass-through that has no
        // right boundary at all; only a LIVE prefix separates "not refused" from "not
        // rewritten", which is why the boundary needs a case of its own in this direction.
        let buf = OutputBuffer::new(10);
        let id = buf.store("prev".into(), "hello\n".into(), String::new(), 0);
        let cmd = format!("echo {id}9");
        let (resolved, temps, _is_buffer_only, _refreshed) = buf.resolve_refs(&cmd).unwrap();
        assert_eq!(
            resolved, cmd,
            "the live 8-hex PREFIX of a longer token must not be substituted"
        );
        assert!(temps.is_empty(), "nothing should have been materialised");
    }

    #[test]
    fn the_not_found_refusal_names_the_escape_and_names_quoting_as_a_non_escape() {
        // A suite that tests only WHO IS REFUSED leaves the remedy untested by construction,
        // and the remedy is exactly what the bug file asks for: "a word at the refusal site
        // about what a caller can do, since today the answer is 'nothing'". Asserted as
        // SHAPE, never as prose -- each needle is an ENTITY the clause must name (`<<'`, and
        // the quoted form of the token), so a rewording survives and a deletion reds.
        let buf = OutputBuffer::new(10);
        let err = buf
            .resolve_refs("grep hello @cmd_deadbeef")
            .expect_err("an unresolvable handle in command position is still refused");
        let msg = err.to_string();
        assert!(
            msg.contains("<<'"),
            "the refusal must name the heredoc escape a caller can act on, got: {msg}"
        );
        assert!(
            msg.contains("'@cmd_deadbeef'"),
            "the refusal must show the quoted form and say it is not an escape, got: {msg}"
        );
        assert!(
            msg.contains("Re-run the command"),
            "the pre-existing re-acquire advice must survive the rewrite, got: {msg}"
        );
    }

    #[test]
    fn single_quoting_is_deliberately_not_an_escape_and_the_refusal_says_so() {
        // Mode 3 of the report, NOT closed, and not closed deliberately -- this test exists
        // so nobody credits the fix with coverage it does not provide. Honouring the quotes
        // would be a silent regression in the opposite direction: `cat '@cmd_1a2b3c4d'` is
        // an ordinary, correct way to name a buffer, and a quote-aware scan would quietly
        // stop resolving it. So the limitation stands and is stated at the refusal site
        // instead. Both halves are pinned: the quoted LIVE handle still resolves, and the
        // quoted dead one is refused WITH the escape that does work named.
        let buf = OutputBuffer::new(10);
        let id = buf.store("prev".into(), "hello\n".into(), String::new(), 0);
        let (resolved, temps, _is_buffer_only, _refreshed) =
            buf.resolve_refs(&format!("cat '{id}'")).unwrap();
        assert!(
            !resolved.contains(id.as_str()),
            "a single-quoted LIVE handle must keep resolving: {resolved}"
        );
        OutputBuffer::cleanup_temp_files(&temps);

        let err = buf
            .resolve_refs("echo '@cmd_deadbeef'")
            .expect_err("a single-quoted expired handle is still refused");
        assert!(
            err.to_string().contains("<<'"),
            "...but the refusal now names the escape that does work: {err}"
        );
    }

    #[test]
    fn a_handle_masked_out_of_substitution_is_inert_for_the_buffer_only_classifier() {
        // `is_buffer_only` consumes the RESOLVED string, so a token the mask kept out of
        // substitution reaches it literally. It must be inert in BOTH directions: it cannot
        // EARN buffer-only status (nothing was materialised for it, so it is not one of our
        // temp files) and it cannot REVOKE it (a bare `@cmd_<8hex>` has no separator and no
        // leading sigil, so `is_path_like` is false). The direction that matters is the
        // first: a false `true` here SKIPS the dangerous-command and source-file gates.
        let buf = OutputBuffer::new(10);
        let id = buf.store("prev".into(), "hello\n".into(), String::new(), 0);

        let cmd = format!("wc -l {id} <<'EOF'\n{id}\nEOF");
        let (_resolved, temps, is_buffer_only, _refreshed) = buf.resolve_refs(&cmd).unwrap();
        assert!(
            is_buffer_only,
            "a literal handle left in the body must not revoke buffer-only status"
        );
        OutputBuffer::cleanup_temp_files(&temps);

        let cmd = format!("wc -l /etc/passwd <<'EOF'\n{id}\nEOF");
        let (_resolved, temps, is_buffer_only, _refreshed) = buf.resolve_refs(&cmd).unwrap();
        assert!(
            !is_buffer_only,
            "a literal handle in the body must not earn buffer-only status for a real path"
        );
        OutputBuffer::cleanup_temp_files(&temps);
    }

    #[test]
    fn a_live_ack_handle_quoted_in_a_heredoc_body_is_not_refused() {
        // The sibling namespace at the same call site. Its guard is already lookup-gated, so
        // a DEAD ack in a body was never the problem -- a LIVE one was, and liveness is the
        // one thing that cannot separate a mention from an interpolation. The guard's own
        // comment already listed "a heredoc body" among what must not be refused; the mask
        // is what makes that sentence true. Second half asserts the mask NARROWS the guard
        // rather than defeating it.
        let buf = OutputBuffer::new(10);
        let handle = buf.store_dangerous("rm -rf /dist".to_string(), None, 30, false);
        let cmd = format!("cat <<'MSG'\nthe pending ack was {handle}\nMSG");
        let (resolved, temps, _is_buffer_only, _refreshed) = buf
            .resolve_refs(&cmd)
            .expect("a live ack MENTIONED in a heredoc body is prose, not interpolation");
        assert_eq!(resolved, cmd);
        assert!(temps.is_empty());
        assert!(
            buf.resolve_refs(&format!("grep pattern {handle}")).is_err(),
            "a live ack in command position must still be refused"
        );
    }

    #[test]
    fn store_file_sets_source_path() {
        use std::fs;

        // Use a real file — get() stats it and evicts non-existent paths.
        let dir = tempfile::tempdir().unwrap();
        let file_path = dir.path().join("foo.rs");
        fs::write(&file_path, "content").unwrap();

        let buf = OutputBuffer::new(10);
        let path_str = file_path.to_string_lossy().to_string();
        let id = buf.store_file(path_str.clone(), "content".to_string());
        let entry = buf.get(&id).unwrap();
        assert_eq!(entry.source_path, Some(file_path));
    }

    #[test]
    fn store_cmd_has_no_source_path() {
        let buf = OutputBuffer::new(10);
        let id = buf.store("echo hi".to_string(), "hi".to_string(), "".to_string(), 0);
        let entry = buf.get(&id).unwrap();
        assert_eq!(entry.source_path, None);
    }

    #[test]
    fn store_tool_has_no_source_path() {
        let buf = OutputBuffer::new(10);
        let id = buf.store_tool("my_tool", "output".to_string());
        let entry = buf.get(&id).unwrap();
        assert_eq!(entry.source_path, None);
    }

    #[test]
    fn get_file_handle_refreshes_when_file_modified() {
        use std::fs;

        let dir = tempfile::tempdir().unwrap();
        let file_path = dir.path().join("test.txt");

        // Write initial content and store it
        fs::write(&file_path, "original content").unwrap();

        let buf = OutputBuffer::new(10);
        let id = buf.store_file(
            file_path.to_string_lossy().to_string(),
            "original content".to_string(),
        );

        // Step 1 (baseline): verify cached content is returned
        assert_eq!(buf.get(&id).unwrap().stdout, "original content");

        // Step 2: write new content to disk BUT set mtime to the past (before entry.timestamp)
        // This simulates a file change that shouldn't trigger a refresh yet.
        fs::write(&file_path, "updated content").unwrap();
        let past = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1);
        filetime::set_file_mtime(&file_path, filetime::FileTime::from_system_time(past)).unwrap();

        // Step 3 (stale-assert): mtime is in the past — must still return cached content
        assert_eq!(
            buf.get(&id).unwrap().stdout,
            "original content",
            "expected cached content when mtime has not advanced"
        );

        // Step 4: now advance mtime past entry.timestamp (trigger condition)
        let future = std::time::SystemTime::now() + std::time::Duration::from_secs(2);
        filetime::set_file_mtime(&file_path, filetime::FileTime::from_system_time(future)).unwrap();

        // Step 5 (fresh-assert): mtime is newer — must return updated content
        let entry = buf.get(&id).unwrap();
        assert_eq!(entry.stdout, "updated content");
    }

    #[test]
    fn get_file_handle_returns_none_when_file_deleted() {
        use std::fs;

        let dir = tempfile::tempdir().unwrap();
        let file_path = dir.path().join("test.txt");
        fs::write(&file_path, "hello").unwrap();

        let buf = OutputBuffer::new(10);
        let id = buf.store_file(file_path.to_string_lossy().to_string(), "hello".to_string());

        assert!(buf.get(&id).is_some());

        fs::remove_file(&file_path).unwrap();

        assert!(buf.get(&id).is_none());
    }

    #[test]
    fn get_file_handle_unmodified_returns_cached() {
        use std::fs;

        let dir = tempfile::tempdir().unwrap();
        let file_path = dir.path().join("test.txt");
        fs::write(&file_path, "stable content").unwrap();

        let buf = OutputBuffer::new(10);
        let id = buf.store_file(
            file_path.to_string_lossy().to_string(),
            "stable content".to_string(),
        );

        // Two gets without touching the file — both return cached content
        assert_eq!(buf.get(&id).unwrap().stdout, "stable content");
        assert_eq!(buf.get(&id).unwrap().stdout, "stable content");
    }

    #[test]
    fn get_cmd_handle_not_affected_by_refresh_logic() {
        let buf = OutputBuffer::new(10);
        let id = buf.store("echo hi".to_string(), "hi".to_string(), "".to_string(), 0);
        let entry = buf.get(&id).unwrap();
        assert_eq!(entry.stdout, "hi");
    }

    #[test]
    fn get_with_refresh_flag_returns_true_when_file_changed() {
        use std::fs;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.txt");
        fs::write(&path, "original").unwrap();

        let buf = OutputBuffer::new(10);
        let id = buf.store_file(path.to_string_lossy().to_string(), "original".to_string());

        // Overwrite file and bump mtime so it's definitely newer
        fs::write(&path, "modified").unwrap();
        let future = std::time::SystemTime::now() + std::time::Duration::from_secs(2);
        filetime::set_file_mtime(&path, filetime::FileTime::from_system_time(future)).unwrap();

        let (entry, was_refreshed) = buf.get_with_refresh_flag(&id).unwrap();
        assert!(was_refreshed, "should report refresh when file changed");
        assert_eq!(entry.stdout, "modified");
    }

    #[test]
    fn get_with_refresh_flag_returns_false_when_file_unchanged() {
        use std::fs;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.txt");
        fs::write(&path, "content").unwrap();

        let buf = OutputBuffer::new(10);
        let id = buf.store_file(path.to_string_lossy().to_string(), "content".to_string());

        let (entry, was_refreshed) = buf.get_with_refresh_flag(&id).unwrap();
        assert!(
            !was_refreshed,
            "should not report refresh when file unchanged"
        );
        assert_eq!(entry.stdout, "content");
    }

    #[test]
    fn get_with_refresh_flag_returns_false_for_cmd_entries() {
        let buf = OutputBuffer::new(10);
        let id = buf.store("echo hi".to_string(), "hi".to_string(), String::new(), 0);

        let (entry, was_refreshed) = buf.get_with_refresh_flag(&id).unwrap();
        assert!(!was_refreshed, "cmd entries never refresh");
        assert_eq!(entry.stdout, "hi");
    }

    #[test]
    fn resolve_refs_reports_refreshed_file_handle() {
        use std::fs;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.txt");
        fs::write(&path, "original").unwrap();

        let buf = OutputBuffer::new(10);
        let id = buf.store_file(path.to_string_lossy().to_string(), "original".to_string());

        // Modify the file so it looks newer
        fs::write(&path, "updated").unwrap();
        let future = std::time::SystemTime::now() + std::time::Duration::from_secs(2);
        filetime::set_file_mtime(&path, filetime::FileTime::from_system_time(future)).unwrap();

        let cmd = format!("cat {}", id);
        let (_resolved, _temps, _buffer_only, refreshed) = buf.resolve_refs(&cmd).unwrap();
        assert_eq!(refreshed, vec![id], "should report the refreshed handle");
    }

    #[test]
    fn resolve_refs_no_refresh_for_unchanged_file() {
        use std::fs;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.txt");
        fs::write(&path, "content").unwrap();

        let buf = OutputBuffer::new(10);
        let id = buf.store_file(path.to_string_lossy().to_string(), "content".to_string());

        let cmd = format!("cat {}", id);
        let (_resolved, _temps, _buffer_only, refreshed) = buf.resolve_refs(&cmd).unwrap();
        assert!(refreshed.is_empty(), "no refresh when file unchanged");
    }

    #[test]
    fn resolve_refs_no_refresh_for_cmd_handle() {
        let buf = OutputBuffer::new(10);
        let id = buf.store("cmd".to_string(), "output".to_string(), String::new(), 0);

        let cmd = format!("grep foo {}", id);
        let (_resolved, _temps, _buffer_only, refreshed) = buf.resolve_refs(&cmd).unwrap();
        assert!(refreshed.is_empty(), "cmd handles never refresh");
    }

    /// Background-job fixture for tests that care only about the LOG PATH —
    /// ref resolution, missing-file handling, suffix rejection.
    ///
    /// **State is `Exited` deliberately.** A `Running` fixture would route every
    /// one of those tests through `store_background`'s live-job eviction branch,
    /// which keeps a handle's log on disk instead of unlinking it — so an
    /// eviction regression would be masked here and left to the tests below,
    /// which set state explicitly. Change this and those stop being the only
    /// thing asserting that branch.
    fn bg_job(log_path: std::path::PathBuf) -> BackgroundJob {
        BackgroundJob {
            log_path,
            command: "test-cmd".to_string(),
            state: JobState::Exited { code: Some(0) },
            unfiltered_output: None,
        }
    }

    /// Same fixture, still running. The state is the entire point here.
    fn bg_job_running(log_path: std::path::PathBuf) -> BackgroundJob {
        BackgroundJob {
            log_path,
            command: "test-cmd".to_string(),
            state: JobState::Running,
            unfiltered_output: None,
        }
    }

    /// Same fixture, unobservable: the supervisor's `wait()` returned `Err`, so
    /// nothing observed the child exit and it may still hold the log open. The
    /// `Failed` state is the entire point here — swap it for `Exited` and the two
    /// eviction tests below stop reaching the branch they exist to pin and pass
    /// by asserting the already-correct case.
    fn bg_job_failed(log_path: std::path::PathBuf) -> BackgroundJob {
        BackgroundJob {
            log_path,
            command: "test-cmd".to_string(),
            state: JobState::Failed {
                error: "no child processes".to_string(),
            },
            unfiltered_output: None,
        }
    }

    /// `max_pending`, mirrored from `OutputBuffer::new`. If that changes and this
    /// does not, the eviction tests below stop reaching the eviction branch at
    /// all and pass by never filling the buffer.
    ///
    // cap-class: NOT_A_CAP — a test-local mirror of a production literal, read only by
    // the two eviction tests below to decide how many fixtures to store. It bounds no
    // caller's result and is compiled out of every non-test build.
    const TEST_MAX_PENDING: usize = 20;

    #[test]
    fn eviction_prefers_a_terminated_job_over_an_older_running_one() {
        let buf = OutputBuffer::new(10);
        let dir = tempfile::tempdir().unwrap();

        // 19 running jobs, then one that has exited. FIFO would evict the first
        // running one; liveness-aware eviction must take the terminated one.
        let mut running_ids = Vec::new();
        for i in 0..(TEST_MAX_PENDING - 1) {
            let p = dir.path().join(format!("run{i}.log"));
            std::fs::write(&p, "x").unwrap();
            running_ids.push((buf.store_background(bg_job_running(p.clone())), p));
        }
        let done_path = dir.path().join("done.log");
        std::fs::write(&done_path, "x").unwrap();
        let done_id = buf.store_background(bg_job(done_path.clone()));

        // Trip eviction.
        let new_path = dir.path().join("new.log");
        std::fs::write(&new_path, "x").unwrap();
        buf.store_background(bg_job_running(new_path));

        assert!(
            buf.get_background_log(&done_id).is_none(),
            "the terminated job should have been evicted"
        );
        assert!(
            !done_path.exists(),
            "a terminated job's log is safe to unlink and should be"
        );
        let (oldest_running_id, oldest_running_path) = &running_ids[0];
        assert!(
            buf.get_background_log(oldest_running_id).is_some(),
            "the oldest RUNNING job must survive while a terminated one exists"
        );
        assert!(
            oldest_running_path.exists(),
            "its log must still be on disk"
        );
    }

    #[test]
    fn eviction_never_unlinks_a_live_jobs_log() {
        // When every retained job is still running there is no safe file to
        // delete. The handle may go; the file may not — the process still holds
        // it open and unlinking strands its output.
        // docs/issues/archive/2026-09-15-background-log-eviction-deletes-a-running-jobs-log.md
        let buf = OutputBuffer::new(10);
        let dir = tempfile::tempdir().unwrap();

        let mut ids = Vec::new();
        for i in 0..TEST_MAX_PENDING {
            let p = dir.path().join(format!("live{i}.log"));
            std::fs::write(&p, "x").unwrap();
            ids.push((buf.store_background(bg_job_running(p.clone())), p));
        }

        let new_path = dir.path().join("new.log");
        std::fs::write(&new_path, "x").unwrap();
        buf.store_background(bg_job_running(new_path));

        let (evicted_id, evicted_path) = &ids[0];
        assert!(
            buf.get_background_log(evicted_id).is_none(),
            "the oldest handle should be dropped when nothing has terminated"
        );
        assert!(
            evicted_path.exists(),
            "a LIVE job's log must survive eviction of its handle"
        );
    }

    #[test]
    fn eviction_never_unlinks_the_log_of_an_unobservable_job() {
        // `Failed` is not "terminated" — it is "the supervisor could not reap the
        // child, so nothing observed it exit". The process may still be alive and
        // still writing into the log's fd, which it inherited at spawn. Unknown
        // liveness must be treated as live: the handle may go, the file may not.
        // docs/issues/archive/2026-09-15-eviction-unlinks-the-log-of-a-job-whose-liveness-is-unknown.md
        let buf = OutputBuffer::new(10);
        let dir = tempfile::tempdir().unwrap();

        let mut ids = Vec::new();
        for i in 0..TEST_MAX_PENDING {
            let p = dir.path().join(format!("unobservable{i}.log"));
            std::fs::write(&p, "x").unwrap();
            ids.push((buf.store_background(bg_job_failed(p.clone())), p));
        }

        let new_path = dir.path().join("new.log");
        std::fs::write(&new_path, "x").unwrap();
        buf.store_background(bg_job_running(new_path));

        let (evicted_id, evicted_path) = &ids[0];
        assert!(
            buf.get_background_log(evicted_id).is_none(),
            "the oldest handle should be dropped when nothing is KNOWN to have terminated"
        );
        assert!(
            evicted_path.exists(),
            "an unobservable job's log must survive eviction of its handle"
        );
    }

    #[test]
    fn eviction_takes_a_newer_exited_job_over_older_unobservable_ones() {
        // Pins the direction the test above is monotone under. That one is
        // satisfied by a fix that simply stops unlinking anything, ever — which
        // would leak a log file per background command. Here the only evictable
        // job sits BEHIND nineteen unobservable ones in the queue, so the victim
        // search must skip past them and still reclaim it.
        let buf = OutputBuffer::new(10);
        let dir = tempfile::tempdir().unwrap();

        let mut unobservable = Vec::new();
        for i in 0..(TEST_MAX_PENDING - 1) {
            let p = dir.path().join(format!("unobservable{i}.log"));
            std::fs::write(&p, "x").unwrap();
            unobservable.push((buf.store_background(bg_job_failed(p.clone())), p));
        }
        let done_path = dir.path().join("done.log");
        std::fs::write(&done_path, "x").unwrap();
        let done_id = buf.store_background(bg_job(done_path.clone()));

        // Trip eviction.
        let new_path = dir.path().join("new.log");
        std::fs::write(&new_path, "x").unwrap();
        buf.store_background(bg_job_running(new_path));

        assert!(
            buf.get_background_log(&done_id).is_none(),
            "the job observed to have exited should have been evicted"
        );
        assert!(
            !done_path.exists(),
            "an exited job's log is safe to unlink and must still be reclaimed"
        );
        let (oldest_id, oldest_path) = &unobservable[0];
        assert!(
            buf.get_background_log(oldest_id).is_some(),
            "the oldest UNOBSERVABLE job must survive while an exited one exists"
        );
        assert!(oldest_path.exists(), "its log must still be on disk");
    }

    #[test]
    fn job_states_in_reports_the_observed_outcome() {
        let buf = OutputBuffer::new(10);
        let id = buf.store_background(bg_job_running(std::path::PathBuf::from("/tmp/x.log")));

        let before = buf.job_states_in(&format!("tail -50 {id}"));
        assert_eq!(before.len(), 1, "the handle should be found in the command");
        assert_eq!(before[0].1, JobState::Running);

        buf.set_job_state(&id, JobState::Exited { code: Some(7) });

        let after = buf.job_states_in(&format!("tail -50 {id}"));
        assert_eq!(after[0].1, JobState::Exited { code: Some(7) });
        assert_eq!(
            after[0].2, "test-cmd",
            "the envelope names the command the handle refers to"
        );
    }

    #[test]
    fn job_states_in_is_silent_for_commands_naming_no_background_handle() {
        // The negative half: a plain command must not grow a `jobs` field.
        let buf = OutputBuffer::new(10);
        buf.store_background(bg_job_running(std::path::PathBuf::from("/tmp/x.log")));
        assert!(buf.job_states_in("cargo test").is_empty());
    }

    #[test]
    fn a_signal_killed_job_reports_no_exit_code_rather_than_zero() {
        // `Exited { code: None }` is the honest rendering of "terminated by a
        // signal, so no exit code exists". Rendering it as 0 is the same
        // absence-as-success conflation fixed at cc57cd28.
        assert_eq!(
            JobState::Exited { code: None }.summary(),
            "terminated by signal"
        );
        assert_eq!(JobState::Exited { code: Some(0) }.summary(), "exited 0");
    }

    #[test]
    fn store_background_returns_bg_prefix() {
        let buf = OutputBuffer::new(10);
        let path = std::path::PathBuf::from("/tmp/test-codescout.log");
        let id = buf.store_background(bg_job(path.clone()));
        assert!(id.starts_with("@bg_"), "expected @bg_ prefix, got {id}");
        assert_eq!(buf.get_background_log(&id), Some(path));
    }
    #[test]
    fn resolve_refs_bg_substitutes_live_log_not_snapshot() {
        // A @bg_ ref must resolve to the LIVE log file so `tail -f @bg_xxx`
        // follows the growing log, not a static point-in-time snapshot copy
        // (which never grows and makes tail -f block forever).
        let buf = OutputBuffer::new(10);
        let dir = tempfile::tempdir().unwrap();
        let log_path = dir.path().join("bg.log");
        std::fs::write(&log_path, "line1\n").unwrap();
        let id = buf.store_background(bg_job(log_path.clone()));

        let (resolved, temp_paths, is_buffer_only, _refreshed) =
            buf.resolve_refs(&format!("tail -f {id}")).unwrap();

        // Compare against the shell-rendered form, which is what gets
        // interpolated into the command; on Windows that is the forward-slash
        // spelling, because Git Bash would eat a native path's backslashes.
        assert!(
            resolved.contains(&crate::platform::shell_path_str(&log_path)),
            "expected the LIVE log path in the resolved command, got: {resolved}"
        );
        assert!(
            !temp_paths.contains(&log_path),
            "the live bg log must NOT be scheduled for temp cleanup"
        );
        assert!(
            is_buffer_only,
            "tail -f on a @bg_ ref should be buffer-only"
        );
    }

    #[test]
    fn get_background_missing_returns_none() {
        let buf = OutputBuffer::new(10);
        assert_eq!(buf.get_background_log("@bg_00000000"), None);
    }

    #[test]
    fn resolve_refs_bg_reads_fresh_from_disk() {
        use std::io::Write;
        let buf = OutputBuffer::new(10);

        let mut tmp = tempfile::NamedTempFile::new().unwrap();
        write!(tmp, "first content").unwrap();
        tmp.flush().unwrap();
        let log_path = tmp.path().to_path_buf();

        let id = buf.store_background(bg_job(log_path.clone()));

        // First resolve — reads "first content"
        let (resolved1, temps1, _, _) = buf.resolve_refs(&id).unwrap();
        let got1 = std::fs::read_to_string(&resolved1).unwrap();
        OutputBuffer::cleanup_temp_files(&temps1);
        assert_eq!(got1.trim(), "first content");

        // Overwrite log — simulates process writing more output
        std::fs::write(&log_path, "second content").unwrap();

        // Second resolve — must read fresh "second content", not the snapshot
        let (resolved2, temps2, _, _) = buf.resolve_refs(&id).unwrap();
        let got2 = std::fs::read_to_string(&resolved2).unwrap();
        OutputBuffer::cleanup_temp_files(&temps2);
        assert_eq!(got2.trim(), "second content");
    }

    #[test]
    fn resolve_refs_bg_missing_file_errors() {
        let buf = OutputBuffer::new(10);
        let id = buf.store_background(bg_job(std::path::PathBuf::from(
            "/tmp/nonexistent-codescout-bg-test-xyz.log",
        )));
        let err = buf.resolve_refs(&id).unwrap_err();
        assert!(
            err.to_string().contains("background job log unavailable"),
            "unexpected error: {err}"
        );
        let rec = err
            .downcast_ref::<crate::error::RecoverableError>()
            .expect("a RecoverableError");
        assert!(
            rec.hint().unwrap_or("").contains(LOG_RETENTION_SENTENCE),
            "the hint must say when background logs are removed: {:?}",
            rec.hint()
        );
    }

    /// Both "log unavailable" errors name the reaper's lifetimes: a reader whose log was
    /// reclaimed must not be sent to look for a process that ended long ago.
    const LOG_RETENTION_SENTENCE: &str = "Background logs are removed 1 h after their outcome \
                                          is delivered, or 24 h after the job ended.";

    #[test]
    fn get_stream_or_job_log_names_the_log_lifetimes_when_the_log_is_gone() {
        let buf = OutputBuffer::new(10);
        let id = buf.store_background(bg_job(std::path::PathBuf::from(
            "/tmp/nonexistent-codescout-bg-test-xyz.log",
        )));
        let err = buf.get_stream_or_job_log(&id).unwrap_err();
        assert!(
            err.hint().unwrap_or("").contains(LOG_RETENTION_SENTENCE),
            "the hint must say when background logs are removed: {:?}",
            err.hint()
        );
    }

    #[test]
    fn resolve_refs_bg_rejects_err_suffix() {
        let buf = OutputBuffer::new(10);
        let id = buf.store_background(bg_job(std::path::PathBuf::from("/tmp/fake.log")));
        let err_ref = format!("{}.err", id);
        let err = buf.resolve_refs(&err_ref).unwrap_err();
        assert!(
            err.to_string().contains("do not support the .err suffix"),
            "unexpected error: {err}"
        );
    }

    /// Stale @bg_* refs (from a previous session) must return a RecoverableError,
    /// not panic or crash the server. This is the most common scenario after /mcp restart.
    #[test]
    fn resolve_refs_bg_stale_ref_returns_recoverable_error() {
        let buf = OutputBuffer::new(10);
        // This ref was never stored — simulates a ref from a previous server session.
        let result = buf.resolve_refs("tail -20 @bg_00000007");
        assert!(result.is_err(), "stale @bg_ ref must error");
        let err = result.unwrap_err();
        let rec = err
            .downcast_ref::<crate::error::RecoverableError>()
            .expect("must be RecoverableError, not a panic or anyhow");
        assert!(
            rec.message.contains("not found"),
            "error should mention 'not found', got: {}",
            rec.message
        );
        assert!(
            rec.hint().unwrap_or("").contains("session resets"),
            "hint should mention session resets"
        );
    }
    /// FR "an expired `@bg_` handle says re-run": after a restart the handle table is empty but a
    /// job the old server started may still run, and the hint says so, with what a caller needs
    /// to find it. A record of a live server (another session's, here this process) is not listed.
    #[cfg(unix)]
    #[test]
    fn an_expired_background_handle_names_the_job_of_a_dead_server_that_still_runs() {
        use crate::tools::job_record::{record_path, write_record, JobRecord};
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let me = std::process::id();
        let dead_server = i32::MAX as u32;
        let handle = "@bg_00000053";

        // The orphan: a dead server, a job that lives (this process stands in for it).
        let mut orphan = JobRecord::running(handle, "cargo test --workspace", Some(me))
            .with_log_path(std::path::Path::new("/tmp/codescout-bg-orphan.log"));
        orphan.server_pid = dead_server;
        write_record(&record_path(dir.path(), "aaaaaaaa", handle), &orphan).unwrap();
        // Another live session's job under the same handle number: not listed.
        let mut other = JobRecord::running(handle, "sleep 999", Some(me));
        other.server_pid = me;
        write_record(&record_path(dir.path(), "bbbbbbbb", handle), &other).unwrap();

        let buf = OutputBuffer::new(10).with_record_dir(dir.path().to_path_buf());
        let err = buf.resolve_refs("tail -1 @bg_00000053").unwrap_err();
        let hint = err
            .downcast_ref::<crate::error::RecoverableError>()
            .expect("a RecoverableError")
            .hint()
            .unwrap_or("")
            .to_string();
        assert!(hint.contains("may still run"), "{hint}");
        assert!(hint.contains(&format!("pid {me}")), "{hint}");
        assert!(hint.contains("/tmp/codescout-bg-orphan.log"), "{hint}");
        assert!(hint.contains("cargo test --workspace"), "{hint}");
        assert!(
            !hint.contains("sleep 999"),
            "another session's job was listed: {hint}"
        );
    }

    /// A job that ended while no server ran leaves a `running` record whose job is gone, and the plain
    /// re-run advice would start a second copy of a job that is already over. The hint says it ended,
    /// that its exit code was not recorded, and where its log is; it does not say the job may still run.
    #[cfg(unix)]
    #[test]
    fn an_expired_background_handle_names_a_job_that_ended_while_no_server_ran() {
        use crate::tools::job_record::{record_path, write_record, JobRecord};
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let (dead_server, dead_job) = (i32::MAX as u32, i32::MAX as u32 - 1);
        let handle = "@bg_00000053";
        let mut ended = JobRecord::running(handle, "cargo nextest run --workspace", Some(dead_job))
            .with_log_path(std::path::Path::new("/tmp/codescout-bg-ended.log"));
        ended.server_pid = dead_server;
        write_record(&record_path(dir.path(), "aaaaaaaa", handle), &ended).unwrap();

        let buf = OutputBuffer::new(10).with_record_dir(dir.path().to_path_buf());
        let err = buf.resolve_refs("tail -1 @bg_00000053").unwrap_err();
        let hint = err
            .downcast_ref::<crate::error::RecoverableError>()
            .expect("a RecoverableError")
            .hint()
            .unwrap_or("")
            .to_string();
        assert!(hint.contains("ended while no server ran"), "{hint}");
        assert!(hint.contains("exit code was not recorded"), "{hint}");
        assert!(hint.contains("/tmp/codescout-bg-ended.log"), "{hint}");
        assert!(hint.contains("cargo nextest run --workspace"), "{hint}");
        assert!(
            !hint.contains("may still run"),
            "a job that is over was said to run: {hint}"
        );
    }

    /// A running orphan and an ended job under one handle number are both named, each under its own
    /// sentence, so neither claim covers the other.
    #[test]
    fn the_expired_handle_hint_keeps_a_running_job_and_an_ended_job_apart() {
        use crate::tools::job_record::JobRecord;
        let running = [JobRecord::running("@bg_00000053", "sleep 999", Some(111))];
        let ended = [JobRecord::running("@bg_00000053", "cargo test", Some(222))];
        let hint = expired_background_hint(&running, &ended, &[]);
        let (still, over) = hint
            .split_once("ended while no server ran")
            .expect("the ended sentence");
        assert!(
            still.contains("may still run") && still.contains("sleep 999"),
            "{hint}"
        );
        assert!(!still.contains("cargo test"), "{hint}");
        assert!(
            over.contains("cargo test") && !over.contains("sleep 999"),
            "{hint}"
        );
    }

    /// With no job to name, the hint stays the plain re-run advice, so the new text never claims
    /// a job that is not there.
    #[test]
    fn an_expired_background_handle_with_no_orphan_keeps_the_plain_hint() {
        let dir = tempfile::tempdir().unwrap();
        let buf = OutputBuffer::new(10).with_record_dir(dir.path().to_path_buf());
        let err = buf.resolve_refs("tail -1 @bg_00000053").unwrap_err();
        let hint = err
            .downcast_ref::<crate::error::RecoverableError>()
            .expect("a RecoverableError")
            .hint()
            .unwrap_or("")
            .to_string();
        assert!(hint.contains("Re-run the original command"), "{hint}");
        assert!(!hint.contains("may still run"), "{hint}");
    }

    /// A record's text reaches the caller, so the hint lists at most three jobs, cuts a command
    /// to 100 characters, and keeps each job on one line with no backtick of its own.
    #[test]
    fn the_expired_handle_hint_bounds_and_flattens_what_a_record_says() {
        use crate::tools::job_record::JobRecord;
        let long = format!("echo `x`\nrm -rf /{}", "y".repeat(300));
        let records: Vec<JobRecord> = (0..5)
            .map(|i| {
                let mut r = JobRecord::running("@bg_00000053", &long, Some(100 + i));
                r.log_path = Some("/tmp/a\nb.log".to_string());
                r
            })
            .collect();
        let hint = expired_background_hint(&records, &[], &[]);
        assert_eq!(hint.matches("\n- pid ").count(), 3, "{hint}");
        for line in hint.lines().filter(|l| l.starts_with("- pid ")) {
            // The command sits between one pair of backticks and holds none of its own.
            assert_eq!(line.matches('`').count(), 2, "{line}");
            assert!(line.chars().count() < 260, "{line}");
        }
        assert!(!hint.contains("a\nb.log"), "{hint}");
    }

    #[test]
    fn store_tool_dedups_identical_content() {
        let buf = OutputBuffer::new(10);
        let id1 = buf.store_tool("symbols", "{\"symbols\":[1,2,3]}".to_string());
        let id2 = buf.store_tool("symbols", "{\"symbols\":[1,2,3]}".to_string());
        assert_eq!(id1, id2, "identical tool content must reuse the handle");
        assert_eq!(
            buf.content_index_len(),
            1,
            "one unique content → one index slot"
        );
        assert_eq!(buf.get(&id1).unwrap().stdout, "{\"symbols\":[1,2,3]}");
    }

    #[test]
    fn store_tool_distinct_content_distinct_handles() {
        let buf = OutputBuffer::new(10);
        let id1 = buf.store_tool("symbols", "A".to_string());
        let id2 = buf.store_tool("symbols", "B".to_string());
        assert_ne!(id1, id2, "different content must mint different handles");
        assert_eq!(buf.content_index_len(), 2);
    }

    #[test]
    fn store_tool_dedup_hit_bumps_lru() {
        let buf = OutputBuffer::new(2);
        let a = buf.store_tool("t", "A".to_string()); // order [a]
        let b = buf.store_tool("t", "B".to_string()); // order [a, b], at capacity
        let a2 = buf.store_tool("t", "A".to_string()); // dedup hit → bump a → [b, a]
        assert_eq!(a, a2);
        let c = buf.store_tool("t", "C".to_string()); // evicts order.first() = b
        assert!(buf.get(&b).is_none(), "b was LRU and should be evicted");
        assert!(
            buf.get(&a).is_some(),
            "a survived because the hit bumped it"
        );
        assert!(buf.get(&c).is_some());
    }

    #[test]
    fn eviction_clears_content_index() {
        let buf = OutputBuffer::new(1);
        let _a = buf.store_tool("t", "A".to_string());
        assert_eq!(buf.content_index_len(), 1);
        // A shell store shares entries/order and evicts the tool entry at cap 1.
        let _c = buf.store("echo hi".to_string(), "hi".to_string(), String::new(), 0);
        assert_eq!(
            buf.content_index_len(),
            0,
            "evicting the tool entry must clear its index slot"
        );
    }

    #[test]
    fn content_dedup_never_crosses_a_path() {
        let buf = OutputBuffer::new(10);
        // Shell output: identical stdout must NOT dedup.
        let c1 = buf.store("cmd".to_string(), "SAME".to_string(), String::new(), 0);
        let c2 = buf.store("cmd".to_string(), "SAME".to_string(), String::new(), 0);
        assert_ne!(c1, c2, "store (@cmd_) must not dedup");
        // File content: identical content under different paths must NOT dedup. A @file_
        // handle is keyed by its path first; content only decides reuse within one path.
        // (Do not call get() on these — the fake paths would stat-evict.)
        let f1 = buf.store_file("/tmp/codescout-a".to_string(), "SAME".to_string());
        let f2 = buf.store_file("/tmp/codescout-b".to_string(), "SAME".to_string());
        assert_ne!(f1, f2, "two files with equal content are still two files");
        let e1 = buf.store_file("@memory:a:filtered".to_string(), "PART".to_string());
        let e2 = buf.store_file("@memory:b:filtered".to_string(), "PART".to_string());
        assert_ne!(e1, e2, "equal views of two topics are two snapshots");
    }
    /// R3: one real file has one live handle. A second whole-file store of the same path
    /// and the same content returns the first handle and mints nothing.
    #[test]
    fn store_file_returns_the_live_handle_for_the_same_path_and_content() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.txt");
        std::fs::write(&p, "body").unwrap();
        let path = p.to_string_lossy().to_string();
        let buf = OutputBuffer::new(10);
        let first = buf.store_file(path.clone(), "body".into());
        let again = buf.store_file(path.clone(), "body".into());
        assert_eq!(first, again, "an unchanged file must keep its handle");
        assert_eq!(buf.entry_count(), 1, "the second store minted an entry");
        let (entry, refreshed) = buf.get_with_refresh_flag(&first).unwrap();
        assert_eq!(entry.stdout, "body");
        assert!(!refreshed);
    }

    /// The changed-file case. The handle a whole-file store returns is the file's one handle,
    /// so a store of NEW content for the same path updates that entry in place: the same
    /// handle, now holding the new content, which is exactly what `get_with_refresh_flag`
    /// would have served from it after the mtime advanced. Minting instead would leave two live
    /// handles for one file (the old one auto-refreshes to the same bytes).
    #[test]
    fn store_file_of_changed_content_updates_the_one_handle_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.txt");
        std::fs::write(&p, "old").unwrap();
        let path = p.to_string_lossy().to_string();
        let buf = OutputBuffer::new(10);
        let first = buf.store_file(path.clone(), "old".into());
        std::fs::write(&p, "new").unwrap();
        let past = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1);
        // An mtime in the past (a file restored to an older time): the store stamps the entry
        // with it, so a read of the handle does not re-read the file, and what the handle holds
        // below is what the store put there.
        filetime::set_file_mtime(&p, filetime::FileTime::from_system_time(past)).unwrap();
        let again = buf.store_file(path.clone(), "new".into());
        assert_eq!(first, again, "a changed file must keep its one handle");
        assert_eq!(buf.entry_count(), 1);
        let (entry, refreshed) = buf.get_with_refresh_flag(&first).unwrap();
        assert!(
            refreshed,
            "the store changed the bytes behind the handle; its holder must be told (review B2)"
        );
        assert_eq!(
            entry.stdout, "new",
            "the handle must hold the content just read"
        );
        assert_eq!(
            entry.source_path.as_deref(),
            Some(p.as_path()),
            "the entry still refreshes from its file"
        );
    }
    /// The store that finds the live entry also stamps it with the mtime of the version it
    /// just stored, so a later read does not re-read from disk an entry that already holds the
    /// file's bytes. Without the stamp, a file written between the first store and the second
    /// makes the next read re-read it. Observed through the content: after the second store the
    /// file's bytes are swapped at the SAME mtime, which only a re-read from disk would pick up.
    /// The refresh FLAG is a different question (review B2): it is raised once when the store
    /// changed the bytes, for the handle's holders, and never for an unchanged store.
    #[test]
    fn a_store_hit_leaves_nothing_for_a_later_read_to_refresh() {
        let dir = tempfile::tempdir().unwrap();
        let ago = |secs| {
            filetime::FileTime::from_system_time(
                std::time::SystemTime::now() - std::time::Duration::from_secs(secs),
            )
        };
        for (first_body, second_body) in [("old", "new"), ("same", "same")] {
            let p = dir.path().join(format!("{first_body}-{second_body}.txt"));
            std::fs::write(&p, first_body).unwrap();
            filetime::set_file_mtime(&p, ago(100)).unwrap();
            let path = p.to_string_lossy().to_string();
            let buf = OutputBuffer::new(10);
            let first = buf.store_file(path.clone(), first_body.into());
            // One instant, reused: `ago` read twice would differ by the time between the calls.
            let t2 = ago(50);
            std::fs::write(&p, second_body).unwrap();
            filetime::set_file_mtime(&p, t2).unwrap();
            assert_eq!(buf.store_file(path, second_body.into()), first);
            // Other bytes, same mtime: invisible to the stamp check, visible to a re-read.
            std::fs::write(&p, "DISK").unwrap();
            filetime::set_file_mtime(&p, t2).unwrap();
            let (entry, refreshed) = buf.get_with_refresh_flag(&first).unwrap();
            assert_eq!(
                entry.stdout, second_body,
                "{first_body}->{second_body}: the store left the entry stale, and a read re-read it"
            );
            assert_eq!(
                refreshed,
                first_body != second_body,
                "{first_body}->{second_body}: the holder's notice"
            );
            let (_, again) = buf.get_with_refresh_flag(&first).unwrap();
            assert!(!again, "{first_body}->{second_body}: reported twice");
        }
    }
    /// A change a store made in place is reported by `get_with_refresh_flag` only, once. A plain
    /// `get()` (what `is_markdown_target`, `truncation_notice` and the buffer readers call
    /// before the read that can show a notice) must not swallow it.
    #[test]
    fn an_in_place_change_is_reported_once_and_only_by_the_reporting_read() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("n.txt");
        let ago = |secs| {
            filetime::FileTime::from_system_time(
                std::time::SystemTime::now() - std::time::Duration::from_secs(secs),
            )
        };
        std::fs::write(&p, "old").unwrap();
        filetime::set_file_mtime(&p, ago(100)).unwrap();
        let path = p.to_string_lossy().to_string();
        let buf = OutputBuffer::new(10);
        let h = buf.store_file(path.clone(), "old".into());
        std::fs::write(&p, "new").unwrap();
        filetime::set_file_mtime(&p, ago(50)).unwrap();
        assert_eq!(buf.store_file(path, "new".into()), h);
        assert_eq!(buf.get(&h).unwrap().stdout, "new");
        assert_eq!(buf.get_stream(&h).as_deref(), Some("new"));
        let (_, first) = buf.get_with_refresh_flag(&h).unwrap();
        assert!(first, "a silent get swallowed the holder's notice");
        let (_, second) = buf.get_with_refresh_flag(&h).unwrap();
        assert!(!second, "the notice was reported twice");
    }

    #[test]
    fn refresh_notice_ignores_identical_bytes_and_advances_the_read_stamp() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("unchanged.txt");
        let old = filetime::FileTime::from_unix_time(1_700_000_000, 0);
        let newer = filetime::FileTime::from_unix_time(1_700_000_050, 0);
        std::fs::write(&p, "same bytes\n").unwrap();
        filetime::set_file_mtime(&p, old).unwrap();
        let buf = OutputBuffer::new(10);
        let h = buf.store_file_read(&p.to_string_lossy(), "same bytes\n", file_mtime_ms(&p));
        // A git operation may recreate a dirty file without changing its bytes.
        std::fs::write(&p, "same bytes\n").unwrap();
        filetime::set_file_mtime(&p, newer).unwrap();
        let (entry, changed) = buf.get_with_refresh_flag(&h).unwrap();
        assert_eq!(entry.stdout, "same bytes\n");
        assert_eq!(entry.timestamp, 1_700_000_050_000);
        assert!(!changed, "an mtime-only rewrite is not a content change");
        assert!(!buf.get_with_refresh_flag(&h).unwrap().1);
        std::fs::write(&p, "real edit\n").unwrap();
        filetime::set_file_mtime(&p, filetime::FileTime::from_unix_time(1_700_000_100, 0)).unwrap();
        let (entry, changed) = buf.get_with_refresh_flag(&h).unwrap();
        assert_eq!(entry.stdout, "real edit\n");
        assert!(changed, "a later edit must still be detected");
        assert!(!buf.get_with_refresh_flag(&h).unwrap().1);
    }

    #[test]
    fn refresh_notice_survives_a_silent_disk_refresh() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("silent.txt");
        std::fs::write(&p, "old").unwrap();
        filetime::set_file_mtime(&p, filetime::FileTime::from_unix_time(1_700_000_000, 0)).unwrap();
        let buf = OutputBuffer::new(10);
        let h = buf.store_file_read(&p.to_string_lossy(), "old", file_mtime_ms(&p));
        std::fs::write(&p, "changed").unwrap();
        filetime::set_file_mtime(&p, filetime::FileTime::from_unix_time(1_700_000_050, 0)).unwrap();
        assert_eq!(buf.get(&h).unwrap().stdout, "changed");
        assert_eq!(buf.get_stream(&h).as_deref(), Some("changed"));
        assert!(
            buf.get_with_refresh_flag(&h).unwrap().1,
            "silent reads swallowed a content-change notice"
        );
        assert!(
            !buf.get_with_refresh_flag(&h).unwrap().1,
            "notice reported twice"
        );
    }

    #[test]
    fn refresh_notice_preserves_a_pending_store_change_after_identical_disk_rewrite() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("pending.txt");
        std::fs::write(&p, "old").unwrap();
        filetime::set_file_mtime(&p, filetime::FileTime::from_unix_time(1_700_000_000, 0)).unwrap();
        let buf = OutputBuffer::new(10);
        let h = buf.store_file_read(&p.to_string_lossy(), "old", file_mtime_ms(&p));
        std::fs::write(&p, "changed").unwrap();
        filetime::set_file_mtime(&p, filetime::FileTime::from_unix_time(1_700_000_050, 0)).unwrap();
        assert_eq!(
            buf.store_file_read(&p.to_string_lossy(), "changed", file_mtime_ms(&p)),
            h
        );
        std::fs::write(&p, "changed").unwrap();
        filetime::set_file_mtime(&p, filetime::FileTime::from_unix_time(1_700_000_100, 0)).unwrap();
        assert_eq!(buf.get_stream(&h).as_deref(), Some("changed"));
        assert!(
            buf.get_with_refresh_flag(&h).unwrap().1,
            "the unchanged re-read cleared a real pending change"
        );
        assert!(!buf.get_with_refresh_flag(&h).unwrap().1);
    }

    #[test]
    fn refresh_notice_does_not_repeat_for_an_unchanged_future_mtime() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("future-notice.txt");
        std::fs::write(&p, "same").unwrap();
        let future = filetime::FileTime::from_system_time(
            std::time::SystemTime::now() + std::time::Duration::from_secs(86_400),
        );
        filetime::set_file_mtime(&p, future).unwrap();
        let buf = OutputBuffer::new(10);
        let h = buf.store_file_read(&p.to_string_lossy(), "same", file_mtime_ms(&p));
        for _ in 0..3 {
            let (entry, changed) = buf.get_with_refresh_flag(&h).unwrap();
            assert_eq!(entry.stdout, "same");
            assert!(
                entry.timestamp < file_mtime_ms(&p).unwrap(),
                "future mtime must stay capped"
            );
            assert!(
                !changed,
                "unchanged bytes under a future mtime must stay silent"
            );
        }
        std::fs::write(&p, "edited").unwrap();
        filetime::set_file_mtime(&p, future).unwrap();
        let (entry, changed) = buf.get_with_refresh_flag(&h).unwrap();
        assert_eq!(entry.stdout, "edited");
        assert!(changed);
        assert!(!buf.get_with_refresh_flag(&h).unwrap().1);
    }

    /// A refresh in `get_with_refresh_flag` is stamped with the mtime it observed before
    /// re-reading, not with the clock. A write whose mtime falls between the two (one landing
    /// during the re-read, or a file restored to a time before the refresh) must still be
    /// picked up by the next read; stamped with the clock, the entry would keep the text of the
    /// refresh for good.
    #[test]
    fn a_refresh_is_stamped_with_the_mtime_it_read_not_the_clock() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("r.txt");
        let ago = |secs| {
            filetime::FileTime::from_system_time(
                std::time::SystemTime::now() - std::time::Duration::from_secs(secs),
            )
        };
        std::fs::write(&p, "v1").unwrap();
        filetime::set_file_mtime(&p, ago(100)).unwrap();
        let buf = OutputBuffer::new(10);
        let h = buf.store_file(p.to_string_lossy().to_string(), "v1".into());
        std::fs::write(&p, "v2").unwrap();
        filetime::set_file_mtime(&p, ago(50)).unwrap();
        let (entry, refreshed) = buf.get_with_refresh_flag(&h).unwrap();
        assert_eq!((entry.stdout.as_str(), refreshed), ("v2", true), "fixture");
        // Newer than the mtime the refresh saw, older than the clock at the refresh.
        std::fs::write(&p, "v3").unwrap();
        filetime::set_file_mtime(&p, ago(20)).unwrap();
        let (entry, refreshed) = buf.get_with_refresh_flag(&h).unwrap();
        assert_eq!(
            (entry.stdout.as_str(), refreshed),
            ("v3", true),
            "the refresh stamp hid a later write"
        );
    }
    /// Every whole-file stamp is capped at the wall clock. A file whose mtime is in the FUTURE
    /// (clock skew, an archive from a machine ahead, `touch -d tomorrow`) must not stamp its
    /// handle in the future: every ordinary edit after that has an mtime below the stamp, and
    /// the handle served the pre-edit text with no notice until someone read the path again.
    /// Baseline stamped the clock and followed the edit (review M, 2026-10-07). An entry gets a
    /// stamp three ways — minted, a store hit, a refresh — so three cases.
    #[test]
    fn a_future_mtime_never_hides_a_later_edit() {
        let dir = tempfile::tempdir().unwrap();
        let at = |secs: i64| {
            let now = std::time::SystemTime::now();
            let d = std::time::Duration::from_secs(secs.unsigned_abs());
            filetime::FileTime::from_system_time(if secs >= 0 { now + d } else { now - d })
        };
        let set = |p: &std::path::Path, body: &str, secs: i64| {
            std::fs::write(p, body).unwrap();
            filetime::set_file_mtime(p, at(secs)).unwrap();
        };
        const TOMORROW: i64 = 86_400;
        // An edit made after the store: its mtime is past the store time and before tomorrow.
        const EDIT: i64 = 1;

        // Minted from a read under a future mtime.
        let p = dir.path().join("mint.txt");
        set(&p, "v1", TOMORROW);
        let buf = OutputBuffer::new(10);
        let h = buf.store_file_read(&p.to_string_lossy(), "v1", file_mtime_ms(&p));
        set(&p, "v2", EDIT);
        assert_eq!(
            buf.get_stream(&h).as_deref(),
            Some("v2"),
            "minted: the edit was hidden"
        );

        // A store hit under a future mtime.
        let p = dir.path().join("hit.txt");
        set(&p, "v0", -100);
        let path = p.to_string_lossy().to_string();
        let buf = OutputBuffer::new(10);
        let h = buf.store_file_read(&path, "v0", file_mtime_ms(&p));
        set(&p, "v1", TOMORROW);
        assert_eq!(buf.store_file_read(&path, "v1", file_mtime_ms(&p)), h);
        set(&p, "v2", EDIT);
        assert_eq!(
            buf.get_stream(&h).as_deref(),
            Some("v2"),
            "store hit: the edit was hidden"
        );

        // A refresh under a future mtime.
        let p = dir.path().join("refresh.txt");
        set(&p, "v0", -100);
        let buf = OutputBuffer::new(10);
        let h = buf.store_file_read(&p.to_string_lossy(), "v0", file_mtime_ms(&p));
        set(&p, "v1", TOMORROW);
        assert_eq!(
            buf.get_stream(&h).as_deref(),
            Some("v1"),
            "fixture: the refresh"
        );
        set(&p, "v2", EDIT);
        assert_eq!(
            buf.get_stream(&h).as_deref(),
            Some("v2"),
            "refresh: the edit was hidden"
        );

        // The residual edge: two readers that both stat'ed FUTURE mtimes are not ordered by the
        // capped stamp, so the late store of the older read (A, v1 at T+1d) is taken over B's
        // newer one (v2 at T+2d). It is never SERVED: the file's mtime is past the capped stamp,
        // so the read of the handle re-reads the file first.
        let p = dir.path().join("two-futures.txt");
        set(&p, "v2", 2 * TOMORROW);
        let path = p.to_string_lossy().to_string();
        let buf = OutputBuffer::new(10);
        let h = buf.store_file_read(&path, "v2", file_mtime_ms(&p));
        let a_read = file_mtime_ms(&p).map(|ms| ms - TOMORROW as u64 * 1000);
        assert_eq!(buf.store_file_read(&path, "v1", a_read), h);
        assert_eq!(
            buf.get_stream(&h).as_deref(),
            Some("v2"),
            "two future reads: the handle served the older text"
        );
    }

    /// An EQUAL mtime overwrites, even when the file has since moved to another (older) mtime:
    /// the second reader stat'ed the very mtime the entry carries, so its text is not older than
    /// the entry's and nothing orders the two but the bytes. From review M (mutant M8, the race
    /// test's `<` made `<=`, which refused it and survived the suite).
    #[test]
    fn an_equal_mtime_overwrites_even_after_the_file_moved() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("eq.txt");
        let ago = |s: u64| {
            filetime::FileTime::from_system_time(
                std::time::SystemTime::now() - std::time::Duration::from_secs(s),
            )
        };
        std::fs::write(&p, "A").unwrap();
        filetime::set_file_mtime(&p, ago(100)).unwrap();
        let t = file_mtime_ms(&p).unwrap();
        let path = p.to_string_lossy().to_string();
        let buf = OutputBuffer::new(50);
        let h = buf.store_file_read(&path, "A", Some(t));
        // The file moves to an OLDER mtime before the second reader (which stat'ed `t`) stores.
        std::fs::write(&p, "C").unwrap();
        filetime::set_file_mtime(&p, ago(200)).unwrap();
        assert_eq!(buf.store_file_read(&path, "B", Some(t)), h);
        assert_eq!(
            buf.get_stream(&h).as_deref(),
            Some("B"),
            "an equal-mtime store was refused"
        );
    }

    /// The stale-write race (review RB-A7) at the store API, with explicit mtimes. Reader B read
    /// v2 when the file's mtime was T2 and stored first; reader A read v1 earlier, at T1 < T2,
    /// and stores late. The file is at T2, not at A's version, so A's text is older than the
    /// entry's: the store is refused and A gets the one handle, holding v2, stamped T2.
    #[test]
    fn a_store_of_text_read_under_an_older_mtime_never_overwrites_a_newer_one() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("race.txt");
        std::fs::write(&p, "v2").unwrap();
        let ago = |secs| {
            filetime::FileTime::from_system_time(
                std::time::SystemTime::now() - std::time::Duration::from_secs(secs),
            )
        };
        filetime::set_file_mtime(&p, ago(50)).unwrap();
        let path = p.to_string_lossy().to_string();
        let t2 = file_mtime_ms(&p).unwrap();
        let t1 = t2 - 50_000;

        let buf = OutputBuffer::new(10);
        let hb = buf.store_file_read(&path, "v2", Some(t2));
        let ha = buf.store_file_read(&path, "v1", Some(t1));
        assert_eq!(ha, hb, "the late reader got a second handle");
        let (entry, refreshed) = buf.get_with_refresh_flag(&hb).unwrap();
        assert_eq!(entry.stdout, "v2", "the late store of an older read won");
        assert_eq!(entry.timestamp, t2, "the stamp regressed to the older read");
        assert!(!refreshed);
        assert_eq!(buf.entry_count(), 1);

        // The same two stores in the order they happened: the newer read wins as it should.
        let buf = OutputBuffer::new(10);
        let h = buf.store_file_read(&path, "v1", Some(t1));
        assert_eq!(buf.store_file_read(&path, "v2", Some(t2)), h);
        assert_eq!(buf.get_stream(&h).as_deref(), Some("v2"));
    }

    /// The race rule must not refuse a file that legitimately went BACK to an older mtime
    /// (`cp -p`, `touch -d`, an archive extract): the reader stat'ed the file at that older
    /// mtime and it is still there, so its text is the file's. And an EQUAL mtime overwrites:
    /// a file deleted and recreated within one mtime tick is told apart only by its bytes.
    #[test]
    fn an_older_mtime_the_file_still_has_and_an_equal_mtime_both_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("back.txt");
        let path = p.to_string_lossy().to_string();
        let ago = |secs| {
            filetime::FileTime::from_system_time(
                std::time::SystemTime::now() - std::time::Duration::from_secs(secs),
            )
        };
        std::fs::write(&p, "new").unwrap();
        filetime::set_file_mtime(&p, ago(10)).unwrap();
        let buf = OutputBuffer::new(10);
        let h = buf.store_file_read(&path, "new", file_mtime_ms(&p));

        std::fs::write(&p, "restored").unwrap();
        filetime::set_file_mtime(&p, ago(1000)).unwrap();
        let restored_at = file_mtime_ms(&p);
        assert_eq!(buf.store_file_read(&path, "restored", restored_at), h);
        let entry = buf.get(&h).unwrap();
        assert_eq!(
            entry.stdout, "restored",
            "a file restored to an older mtime was refused"
        );
        assert_eq!(Some(entry.timestamp), restored_at);

        // Same mtime, other bytes.
        std::fs::write(&p, "recreated").unwrap();
        let tick = restored_at.map(|ms| {
            filetime::FileTime::from_unix_time((ms / 1000) as i64, ((ms % 1000) * 1_000_000) as u32)
        });
        filetime::set_file_mtime(&p, tick.unwrap()).unwrap();
        assert_eq!(file_mtime_ms(&p), restored_at, "fixture: same mtime");
        assert_eq!(buf.store_file_read(&path, "recreated", restored_at), h);
        assert_eq!(buf.get_stream(&h).as_deref(), Some("recreated"));
    }

    /// A snapshot (a synthetic `@…` view) is reused only when it is byte-identical:
    /// the same name with other content is another view, and must not overwrite the first.
    #[test]
    fn a_snapshot_is_reused_only_for_identical_content() {
        let buf = OutputBuffer::new(10);
        let a = buf.store_file("@memory:t:filtered".into(), "## A\nx".into());
        let a2 = buf.store_file("@memory:t:filtered".into(), "## A\nx".into());
        assert_eq!(a, a2, "an identical view must keep its handle");
        let b = buf.store_file("@memory:t:filtered".into(), "## B\ny".into());
        assert_ne!(a, b, "another view under the same name is another snapshot");
        assert_eq!(
            buf.get(&a).unwrap().stdout,
            "## A\nx",
            "the first view was overwritten"
        );
        assert_eq!(buf.entry_count(), 2);
    }

    /// A whole-file entry and a snapshot holding the same bytes never stand in for each other:
    /// the whole-file handle must keep refreshing and the snapshot must never start to. Since
    /// `store_file_excerpt` is gone, a snapshot is always a `@`-named synthetic view, so the
    /// two kinds cannot share a name; what remains to pin is that neither store returns the
    /// other kind's entry for identical content.
    ///
    /// Each direction gets a buffer where the OTHER kind is the only candidate. With both
    /// present, a scan that crossed kinds could still pick the right one by `HashMap` order
    /// (measured: such a mutant survived one run and was killed by the next).
    #[test]
    fn a_whole_file_handle_and_a_snapshot_of_its_path_stay_apart() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.txt");
        std::fs::write(&p, "same").unwrap();
        let path = p.to_string_lossy().to_string();
        let view = "@memory:a:filtered".to_string();

        // A whole-file store when only a snapshot of the same bytes exists.
        let buf = OutputBuffer::new(10);
        let snap = buf.store_file(view.clone(), "same".into());
        let whole = buf.store_file(path.clone(), "same".into());
        assert_ne!(snap, whole, "a whole-file store reused a snapshot");
        assert!(buf.get(&snap).unwrap().source_path.is_none());
        assert!(buf.get(&whole).unwrap().source_path.is_some());

        // A snapshot store when only the whole-file entry exists.
        let buf = OutputBuffer::new(10);
        let whole = buf.store_file(path.clone(), "same".into());
        let snap = buf.store_file(view.clone(), "same".into());
        assert_ne!(snap, whole, "a snapshot store reused the whole-file entry");
        assert_eq!(buf.store_file(view, "same".into()), snap);
        assert_eq!(buf.store_file(path, "same".into()), whole);
    }
    /// A `@file_` store only ever reuses a `@file_` entry. `@cmd_` and `@tool_` entries share
    /// the same map, with `source_path` unset and a `command` of their own, so a scan that
    /// ignored the kind could hand a file read back a `@cmd_` handle whose command string and
    /// stdout happened to equal the file store's path and content.
    #[test]
    fn a_file_store_never_reuses_another_kinds_entry() {
        let buf = OutputBuffer::new(10);
        let cmd = buf.store("x.json".into(), "SAME".into(), String::new(), 0);
        let tool = buf.store_tool("@x.json", "SAME".into());
        let synthetic = buf.store_file("@x.json".into(), "SAME".into());
        assert!(
            synthetic.starts_with("@file_"),
            "got {synthetic} beside {tool} and {cmd}"
        );
        assert_eq!(buf.entry_count(), 3);
    }

    /// A dedup hit is a use: it bumps the entry to most-recently-used, so the file a caller keeps
    /// reading is not the one evicted.
    #[test]
    fn a_store_file_hit_bumps_lru() {
        let dir = tempfile::tempdir().unwrap();
        let pa = dir.path().join("a.txt");
        std::fs::write(&pa, "A").unwrap();
        let a_path = pa.to_string_lossy().to_string();
        let buf = OutputBuffer::new(2);
        let a = buf.store_file(a_path.clone(), "A".into()); // [a]
        let b = buf.store_tool("t", "B".into()); // [a, b]
        assert_eq!(buf.store_file(a_path, "A".into()), a); // hit -> [b, a]
        let _c = buf.store_tool("t", "C".into()); // evicts b
        assert!(buf.get(&b).is_none(), "b was LRU and should be evicted");
        assert!(
            buf.get(&a).is_some(),
            "a survived because the hit bumped it"
        );
    }
    /// A SNAPSHOT dedup hit (a memory view) is a use and bumps LRU exactly like a whole-file
    /// hit; `a_store_file_hit_bumps_lru` covers only that kind.
    /// From review RB (mutant M3b: bump only on whole-file hits, which survived the suite).
    #[test]
    fn a_snapshot_hit_bumps_lru() {
        let buf = OutputBuffer::new(2);
        let e = buf.store_file("@memory:t:filtered".into(), "[1]".into()); // [e]
        let b = buf.store_tool("t", "B".into()); // [e, b]
        assert_eq!(buf.store_file("@memory:t:filtered".into(), "[1]".into()), e); // hit -> [b, e]
        let _c = buf.store_tool("t", "C".into()); // evicts the LRU
        assert!(buf.get(&b).is_none(), "b was LRU and should be evicted");
        assert!(buf.get(&e).is_some(), "the snapshot hit must have bumped e");
    }

    #[test]
    fn store_pending_write_returns_ack_handle_and_round_trips() {
        let buf = OutputBuffer::new(10);
        let input = serde_json::json!({ "path": "/out/plan.md", "content": "big content" });
        let handle = buf.store_pending_write(
            "create_file".to_string(),
            input.clone(),
            std::path::PathBuf::from("/out"),
        );
        assert!(handle.starts_with("@ack_"), "got: {handle}");
        let got = buf
            .get_pending_write(&handle)
            .expect("write handle should resolve");
        assert_eq!(got.tool_name, "create_file");
        assert_eq!(got.input, input);
        assert_eq!(got.approve_dir, std::path::PathBuf::from("/out"));
    }

    #[test]
    fn get_dangerous_returns_none_for_write_handle() {
        let buf = OutputBuffer::new(10);
        let handle = buf.store_pending_write(
            "create_file".to_string(),
            serde_json::json!({ "path": "/out/x", "content": "c" }),
            std::path::PathBuf::from("/out"),
        );
        assert!(buf.get_dangerous(&handle).is_none());
    }

    #[test]
    fn get_pending_write_returns_none_for_command_handle() {
        let buf = OutputBuffer::new(10);
        let handle = buf.store_dangerous("rm -rf /x".to_string(), None, 30, false);
        assert!(buf.get_pending_write(&handle).is_none());
    }

    #[test]
    fn looks_like_ack_handle_recognizes_format() {
        assert!(looks_like_ack_handle("@ack_1a2b3c4d"));
        assert!(!looks_like_ack_handle("@cmd_1a2b3c4d"));
        assert!(!looks_like_ack_handle("@ack_short"));
    }
}

#[cfg(test)]
#[path = "output_buffer_budget_tests.rs"]
mod budget_tests;
