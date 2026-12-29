//! The completion record of a background `run_command` job.
//!
//! A background job's outcome lives in the server's memory (`JobState`), where nothing
//! outside the server process can wait on it. This module writes the same outcome to a
//! small JSON file so a watcher that does not share the process can observe completion
//! by reading a file. One record per job: `<server pid>-<token>-<handle>.json`.
//!
//! Records are written atomically (temp file in the same directory, then `rename`), so a
//! reader sees either no file or a complete one, never a half-written record. The
//! directory is owner-only (`0700`): a record carries a redacted command line, which is
//! still nobody else's business on a shared machine.
//!
//! Sidecars sit next to the record and are named by appending to its full path:
//! `<record>.watch` (a watcher is attached), `<record>.delivered` (the watcher has
//! reported the outcome) and `<record>.wake-owner.json` (the wake plugin records which engine,
//! `legacy` or `v1`, owns the record). Only `*.json` files are records. The first two sidecars and
//! temp files never match that filter. The owner sidecar does match it, because its name ends
//! in `.json`, but its body is not a `JobRecord`, so `read_record` returns `None` and no sweep
//! reads it as a record. `remove_with_sidecars` removes all three with their record, and
//! `sweep_stale` removes an owner sidecar whose record is already gone once it is
//! `RECORD_MAX_AGE` old.
//!
//! docs/trackers/archive/bug-fix-session-log.md F-201;
//! docs/superpowers/specs/2026-10-29-background-job-wake-design.md

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::tools::output_buffer::JobState;
use crate::util::redact::redact_credentials;

/// Version of the on-disk record format. A reader that sees a different value must not
/// guess at the fields.
pub const RECORD_SCHEMA: u32 = 1;

/// How long a finished record may sit before `sweep_stale` removes it.
/// cap-class: NOT_A_CAP — retention age for stale job records, not a bound on returned output.
pub const RECORD_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// How long a finished job's log outlives the moment its outcome was delivered (the
/// `.delivered` sidecar's mtime); the agent reads the log right after the wake.
/// cap-class: NOT_A_CAP — retention age for a delivered job's log file, not a bound on returned output.
pub const LOG_GRACE_AFTER_DELIVERY: Duration = Duration::from_secs(60 * 60);

/// How long a finished job's log may sit when its outcome was never delivered or read
/// (measured from the record file's mtime, which is the moment the job ended).
/// cap-class: NOT_A_CAP — retention age for an undelivered job's log file, not a bound on returned output.
pub const LOG_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// Where records live. Test builds get a different directory so that the many existing
/// tests which spawn background jobs never write into the real one.
pub fn default_record_dir() -> PathBuf {
    let name = if cfg!(test) {
        "codescout-bg-test"
    } else {
        "codescout-bg"
    };
    std::env::temp_dir().join(name)
}

/// Lifecycle state as recorded on disk. Mirrors `JobState`, but is its own type: the
/// file format must not change because an in-memory enum gained a variant.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum RecordState {
    Running,
    Exited,
    Failed,
}

/// One background job's record. `exit_code` is `None` for a job killed by a signal (no
/// code exists) and for a job still running; `state` is what tells those apart.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct JobRecord {
    pub schema: u32,
    pub handle: String,
    /// Credential-redacted: the record outlives the process that wrote it, so it must
    /// not carry a secret from the command line.
    pub command: String,
    pub server_pid: u32,
    pub job_pid: Option<u32>,
    pub state: RecordState,
    pub exit_code: Option<i32>,
    pub error: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
    /// The file the job's output goes to. A record written before this field existed has
    /// none, and so does one for a job whose log is not known: absent, never `null`, so a
    /// record that names no log is byte-identical to an old one. `RECORD_SCHEMA` stays 1
    /// on purpose: the wake hook ignores any other schema.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_path: Option<String>,
    /// The `@cmd_*` handle that holds the producer's stream up to where the filter stopped (one the
    /// filter cut short ends in the truncation marker), for a job whose command is a pipe the capture
    /// serves (`tee_splice_point`); the log holds the filter's output. Set when the job ends. Absent, never `null`, for every other job, as `log_path` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unfiltered_output: Option<String>,
    /// The exit status of the pipe's producer, beside `exit_code`, which is the filter's. Set when
    /// the job ends, only for a job whose producer the splice wrapped to record it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub producer_exit_code: Option<i32>,
}

impl JobRecord {
    /// A record for a job that has just been spawned by this process.
    pub fn running(handle: &str, command: &str, job_pid: Option<u32>) -> Self {
        Self {
            schema: RECORD_SCHEMA,
            handle: handle.to_string(),
            command: redact_credentials(command).text.into_owned(),
            server_pid: std::process::id(),
            job_pid,
            state: RecordState::Running,
            exit_code: None,
            error: None,
            started_at: chrono::Utc::now().to_rfc3339(),
            finished_at: None,
            log_path: None,
            unfiltered_output: None,
            producer_exit_code: None,
        }
    }

    /// Name the file this job's output goes to. Kept apart from `running` so that
    /// constructor keeps its signature; a record built without this names no log.
    pub fn with_log_path(mut self, path: &Path) -> Self {
        self.log_path = Some(path.display().to_string());
        self
    }

    /// Fold an observed terminal `JobState` into the record. A `Running` state leaves
    /// the record untouched: finishing is the act of recording an outcome, and none
    /// has been observed.
    pub fn finish(&mut self, state: &JobState) {
        match state {
            JobState::Running => return,
            JobState::Exited { code } => {
                self.state = RecordState::Exited;
                self.exit_code = *code;
            }
            JobState::Failed { error } => {
                self.state = RecordState::Failed;
                self.error = Some(error.clone());
            }
        }
        self.finished_at = Some(chrono::Utc::now().to_rfc3339());
    }
}

/// `<dir>/<server pid>-<token>-<handle without '@'>.json`. The `@` is dropped because it
/// is meaningful to shells and to codescout's own buffer-ref syntax; the pid and token
/// keep records of two servers (or two runs of one pid) from colliding.
pub fn record_path(dir: &Path, token: &str, handle: &str) -> PathBuf {
    let handle = handle.strip_prefix('@').unwrap_or(handle);
    dir.join(format!("{}-{token}-{handle}.json", std::process::id()))
}

/// Append `suffix` to the full path (`a.json` -> `a.json.watch`), not to the stem.
fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

fn remove_with_sidecars(path: &Path) {
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_file(sidecar(path, ".delivered"));
    let _ = std::fs::remove_file(sidecar(path, ".watch"));
    let _ = std::fs::remove_file(sidecar(path, ".wake-owner.json"));
}

fn read_record(path: &Path) -> Option<JobRecord> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}
/// What the records say of the jobs behind an expired `@bg_` handle, each list newest first.
#[derive(Debug, Default)]
pub struct ExpiredJobs {
    /// Still run, though their server is gone.
    pub running: Vec<JobRecord>,
    /// Ended while no server ran. Only a live server writes `exited` or `failed`
    /// (`JobRecord::finish`), so their record still says `running` and holds no exit code.
    pub ended: Vec<JobRecord>,
    /// Done: the server that ran them recorded `exited` or `failed`.
    pub finished: Vec<JobRecord>,
}

/// The jobs of `handle` that a caller of the expired handle must hear of.
///
/// A caller whose `@bg_N` handle has expired (the server restarted, so its handle table is empty)
/// has no other way to learn that a job still runs or is over, and would start a second copy. A
/// record is listed when it names `handle` and its server is gone (`!is_alive(server_pid)`): under
/// `running` when its job is alive (`is_alive(job_pid)`), under `ended` when its job is gone too,
/// under `finished` when it records an end. A record that says `running` and has no `job_pid`
/// cannot be checked and is not listed. A record whose server is alive belongs to another session
/// that issued the same handle number, so it is not listed either, with one exception:
/// `after_swap` says that this server took the place of another one, which the launcher keeps
/// alive for a while, so an end recorded by a live server that is not this process is listed.
///
/// The records are read once, and only when `dir` is owner-only ([`is_private_dir`]), the test the
/// sweeps apply: the directory name is fixed and predictable, and the text of a record reaches the
/// caller's screen, so a record another user could have planted is not read.
pub fn expired_jobs(
    dir: &Path,
    handle: &str,
    is_alive: impl Fn(u32) -> bool,
    after_swap: bool,
) -> ExpiredJobs {
    let mut jobs = ExpiredJobs::default();
    if !is_private_dir(dir) {
        return jobs;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return jobs;
    };
    let mut records: Vec<JobRecord> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
        .filter_map(|p| read_record(&p))
        .filter(|r| r.handle == handle)
        .collect();
    records.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    for record in records {
        let gone = !is_alive(record.server_pid);
        if record.state != RecordState::Running {
            if gone || (after_swap && record.server_pid != std::process::id()) {
                jobs.finished.push(record);
            }
            continue;
        }
        match record.job_pid {
            Some(pid) if gone && is_alive(pid) => jobs.running.push(record),
            Some(_) if gone => jobs.ended.push(record),
            _ => {}
        }
    }
    jobs
}

/// Write `record` to `path` atomically, creating the parent directory owner-only.
pub fn write_record(path: &Path, record: &JobRecord) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    create_private_dir(dir)?;
    // Unique per write: two threads of this server write the same record (spawn writes
    // the running one, the supervisor the finished one), and `create_new` below fails
    // on a name that already exists.
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = sidecar(path, &format!(".tmp-{}-{seq}", std::process::id()));
    let json = serde_json::to_vec_pretty(record).map_err(std::io::Error::other)?;
    let result = (|| {
        // O_EXCL: never follow a symlink planted at the temp name.
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(&json)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

#[cfg(unix)]
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    // `create` succeeds on a directory that already exists, whatever its owner or mode.
    // The name is fixed and predictable in a shared temp dir, so another user may have
    // made it first: refuse anything we do not own or that others can touch.
    if !is_private_dir(dir) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!(
                "record directory {} is not an owner-only directory owned by this user",
                dir.display()
            ),
        ));
    }
    Ok(())
}

#[cfg(not(unix))]
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)
}

/// Whether `dir` is a real directory (not a symlink) owned by this user that no other user
/// can read, write or enter. `write_record` refuses any other record directory, and the
/// sweeps that act on what a record names must refuse the same ones: a record in a directory
/// another user can write may be theirs, naming one of OUR logs. A path whose metadata
/// cannot be read is not private.
#[cfg(unix)]
pub(crate) fn is_private_dir(dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(meta) = std::fs::symlink_metadata(dir) else {
        return false;
    };
    // SAFETY: geteuid has no preconditions and cannot fail.
    let euid = unsafe { libc::geteuid() };
    meta.is_dir() && meta.uid() == euid && meta.mode() & 0o077 == 0
}

/// No owner or mode to check here; `create_private_dir` makes no such check either.
#[cfg(not(unix))]
pub(crate) fn is_private_dir(_dir: &Path) -> bool {
    true
}

/// Delete a record once its outcome has been delivered. Returns `true` only when the
/// record was removed. A record that is still `running`, or whose `.delivered` marker
/// is absent, is kept: deleting it would lose an outcome nobody has seen yet.
pub fn remove_if_delivered(path: &Path) -> bool {
    let finished = matches!(read_record(path), Some(r) if r.state != RecordState::Running);
    if !finished || !sidecar(path, ".delivered").exists() {
        return false;
    }
    remove_with_sidecars(path);
    true
}

/// Remove records that can no longer matter and return how many were removed. A record
/// is stale when its file is at least `max_age` old (mtime) and either it is finished,
/// or it is `running` but its server is gone (`is_alive(server_pid)` is false) so
/// nothing will ever finish it. Unreadable or unparsable files are skipped, never an
/// error: this is housekeeping, and a file it cannot judge is not its to delete. The one
/// exception is a `.wake-owner.json` sidecar whose record is gone: it is removed at the same
/// age and is not counted.
///
/// The log a removed record names goes with it when `unlink_log_if_ours` accepts it (a
/// regular `codescout-bg-*.log` file directly in `log_dir`, last written no later than the
/// record); a log it refuses is left for `sweep_loose_logs`.
pub fn sweep_stale(
    dir: &Path,
    log_dir: &Path,
    max_age: Duration,
    is_alive: impl Fn(u32) -> bool,
) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let (Ok(record_mtime), Some(age)) = (meta.modified(), mtime_age(&meta)) else {
            continue;
        };
        if age < max_age {
            continue;
        }
        // An owner sidecar parses as no record, so the read below would skip it for good. One whose
        // record is gone is an orphan: removing the record before this fix left it behind. One beside
        // its record stays: `remove_with_sidecars` takes it with the record. Not counted, since the
        // return value is the number of records removed.
        if let Some(record) = path
            .to_str()
            .and_then(|p| p.strip_suffix(".wake-owner.json"))
        {
            if !Path::new(record).exists() {
                let _ = std::fs::remove_file(&path);
            }
            continue;
        }
        let Some(rec) = read_record(&path) else {
            continue;
        };
        if rec.state == RecordState::Running && is_alive(rec.server_pid) {
            continue;
        }
        if let Some(log) = rec.log_path.as_deref() {
            unlink_log_if_ours(log_dir, log, record_mtime);
        }
        remove_with_sidecars(&path);
        removed += 1;
    }
    removed
}

/// Unlink the log a record names, but only when it is certainly one of ours: a regular
/// file (not a symlink, not a directory) whose parent is exactly `log_dir`, whose file
/// name starts with `codescout-bg-` and ends with `.log`, and whose mtime is no later than
/// `not_newer_than`. Returns whether a file was removed. A record is data on disk another
/// process could have written or damaged, so its `log_path` is never trusted: anything
/// that fails a check is left alone.
///
/// The record sweeps pass the record file's mtime as `not_newer_than`. A finished job's
/// last log write comes before its supervisor writes the `finished` record (a temp file,
/// then `rename`), so a record's own log is never newer than the record. A newer file is
/// someone else's: `tempfile` handed the name to a new job after an earlier sweep unlinked
/// the old log while the record kept naming it, or an orphan still writes it. That file is
/// kept, and once its record is gone `sweep_loose_logs` judges it (open-file scan, the
/// log's own age). An mtime that cannot be read keeps the file too.
///
/// The parent is compared to `log_dir` LITERALLY, with no `canonicalize` on either side:
/// canonicalizing would follow the very symlinks this rule exists to refuse. A temp dir
/// reached through a symlink therefore makes the log be KEPT, which is the safe
/// direction. The parent check is also what makes the lossy `display()` string stored by
/// `JobRecord::with_log_path` harmless: a path that does not round-trip cannot equal
/// `log_dir`, so it is skipped rather than resolved to some other file.
fn unlink_log_if_ours(log_dir: &Path, log_path: &str, not_newer_than: SystemTime) -> bool {
    unlink_if_ours(log_dir, log_path, not_newer_than, is_bg_log_name)
}

/// `name` is the file name of a background job's log: `codescout-bg-*.log`.
fn is_bg_log_name(name: &str) -> bool {
    name.starts_with("codescout-bg-") && name.ends_with(".log")
}

/// `name` is the file name of a side file of a background pipe (`inject_tee_in`): the
/// capture, the producer's status or `tee`'s pid file.
fn is_pipe_side_file_name(name: &str) -> bool {
    [
        "codescout-unfiltered-",
        "codescout-producer-status-",
        "codescout-tee-pid-",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix))
}

/// The checks of [`unlink_log_if_ours`] with the file-name rule as a parameter: the sweep of
/// a pipe's side files keeps the same regular-file, direct-child, not-a-symlink and age rules.
fn unlink_if_ours(
    log_dir: &Path,
    log_path: &str,
    not_newer_than: SystemTime,
    name_ok: fn(&str) -> bool,
) -> bool {
    let path = Path::new(log_path);
    if path.parent() != Some(log_dir) {
        return false;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if !name_ok(name) {
        return false;
    }
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.file_type().is_file() {
        return false;
    }
    if meta.modified().map_or(true, |m| m > not_newer_than) {
        return false;
    }
    std::fs::remove_file(path).is_ok()
}

/// How long ago the file `meta` describes was last modified. A modification time in the
/// future (clock skew) is age zero, never "very old"; `None` when the platform reports no
/// mtime. Each caller picks `stat` or `lstat` for `meta` itself.
fn mtime_age(meta: &std::fs::Metadata) -> Option<Duration> {
    let modified = meta.modified().ok()?;
    Some(modified.elapsed().unwrap_or(Duration::ZERO))
}

/// Unlink the logs of finished jobs and return how many were removed. The record stays
/// (`sweep_stale` owns it). For each finished record naming a log, the log goes when its
/// `.delivered` sidecar is at least `grace` old, or the record file is at least `max_age`
/// old, and `unlink_log_if_ours` accepts it (a log newer than the record is not the
/// record's own, so it is kept). A missing or unreadable `.delivered` sidecar means "not
/// delivered"; a record whose metadata cannot be read is skipped.
///
/// A `running` record is never acted on, whether or not its server is alive: with a live
/// server the job is writing its log, and with a dead server the job may be an orphan that
/// still writes, so that log is left to `sweep_stale` at `RECORD_MAX_AGE` (which keeps a
/// log written after the record) and then to `sweep_loose_logs`. No liveness test is taken
/// for that reason.
pub(crate) fn sweep_logs(
    record_dir: &Path,
    log_dir: &Path,
    grace: Duration,
    max_age: Duration,
) -> usize {
    let Ok(entries) = std::fs::read_dir(record_dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let (Ok(record_mtime), Some(record_age)) = (meta.modified(), mtime_age(&meta)) else {
            continue;
        };
        let Some(rec) = read_record(&path) else {
            continue;
        };
        if rec.state == RecordState::Running {
            continue;
        }
        let Some(log) = rec.log_path.as_deref() else {
            continue;
        };
        // `stat`, as `remove_if_delivered`'s `exists()` does: the marker only ever widens
        // when a log may go, and the record dir is owner-only (`is_private_dir`).
        let delivered_long_enough = std::fs::metadata(sidecar(&path, ".delivered"))
            .ok()
            .as_ref()
            .and_then(mtime_age)
            .is_some_and(|a| a >= grace);
        if (delivered_long_enough || record_age >= max_age)
            && unlink_log_if_ours(log_dir, log, record_mtime)
        {
            removed += 1;
        }
    }
    removed
}
/// The `log_path` of every record in `record_dir` that names one. Unreadable or malformed
/// records and non-record files are skipped; an unlistable directory yields an empty set.
/// The strings are taken as written, with no normalisation, so `sweep_loose_logs` compares
/// them exactly against `log_dir.join(name)`.
pub(crate) fn recorded_log_paths(record_dir: &Path) -> HashSet<PathBuf> {
    let Ok(entries) = std::fs::read_dir(record_dir) else {
        return HashSet::new();
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
        .filter_map(|p| read_record(&p))
        .filter_map(|rec| rec.log_path)
        .map(PathBuf::from)
        .collect()
}

/// Unlink the `codescout-bg-*.log` files directly in `log_dir` that no record names: logs
/// from before records carried a `log_path`, or whose record was swept. Returns how many
/// were removed.
///
/// A file goes only when (a) its exact path is not in `recorded` (a log a record names is
/// left to the record rules), (b) its mtime is at least `min_age` old (a future mtime is age
/// zero; a file whose metadata cannot be read is skipped) and (c) no process holds it open.
/// When `open` is `None` (the open-file scan was impossible) the caller passes the larger
/// age; this function only compares ages.
///
/// "Held open" is judged against both `log_dir.join(name)` and the same name under the
/// canonical `log_dir`: `/proc/<pid>/fd` links resolve to real paths, while `log_dir` may be
/// reached through a symlink. When `log_dir` cannot be canonicalized the held-open test
/// could miss a file, so nothing is removed; a mismatch can therefore only make a file be
/// KEPT. The unlink itself goes through `unlink_log_if_ours` with `now - min_age` as the
/// newest mtime it accepts, so the age in (b) is judged on the same `lstat` that applies the
/// regular-file, not-a-symlink, direct-child, prefix and suffix rules.
pub(crate) fn sweep_loose_logs(
    log_dir: &Path,
    recorded: &HashSet<PathBuf>,
    min_age: Duration,
    open: Option<&HashSet<PathBuf>>,
) -> usize {
    sweep_loose(log_dir, recorded, min_age, open, is_bg_log_name)
}

/// Unlink the side files of a background pipe (`codescout-unfiltered-*`,
/// `codescout-producer-status-*`, `codescout-tee-pid-*`) directly in `log_dir`, which a server
/// that was killed before its job ended left behind: only a drop of the supervisor's
/// `TmpfileGuard` removes them, and no record names them. Returns how many were removed.
///
/// The rules are those of [`sweep_loose_logs`] with nothing recorded: a file goes only when it
/// is at least `min_age` old and no process holds it open. The caller passes a whole record
/// retention: a running job holds its capture open through `tee`, but neither its pid file
/// nor its status file, so a shorter age could take them from a job that runs past a day.
pub(crate) fn sweep_loose_side_files(
    log_dir: &Path,
    min_age: Duration,
    open: Option<&HashSet<PathBuf>>,
) -> usize {
    sweep_loose(
        log_dir,
        &HashSet::new(),
        min_age,
        open,
        is_pipe_side_file_name,
    )
}

/// The loop of [`sweep_loose_logs`] and [`sweep_loose_side_files`], which differ in the file
/// names they take.
fn sweep_loose(
    log_dir: &Path,
    recorded: &HashSet<PathBuf>,
    min_age: Duration,
    open: Option<&HashSet<PathBuf>>,
    name_ok: fn(&str) -> bool,
) -> usize {
    // No file can be `min_age` old when that reaches back past the clock's origin.
    let Some(cutoff) = SystemTime::now().checked_sub(min_age) else {
        return 0;
    };
    let Ok(entries) = std::fs::read_dir(log_dir) else {
        return 0;
    };
    // Computed once. Without it a held file under a symlinked `log_dir` would not be
    // recognised, so with an open set to consult, a failure stops the sweep.
    let canonical_dir = log_dir.canonicalize().ok();
    if open.is_some() && canonical_dir.is_none() {
        return 0;
    }
    let mut removed = 0;
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if !name_ok(name) {
            continue;
        }
        let path = log_dir.join(name);
        if recorded.contains(&path) {
            continue;
        }
        if let Some(open) = open {
            let held = open.contains(&path)
                || canonical_dir
                    .as_ref()
                    .is_some_and(|dir| open.contains(&dir.join(name)));
            if held {
                continue;
            }
        }
        if path
            .to_str()
            .is_some_and(|p| unlink_if_ours(log_dir, p, cutoff, name_ok))
        {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::output_buffer::JobState;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    #[test]
    fn a_running_record_redacts_its_command_and_names_this_process() {
        let rec = JobRecord::running(
            "@bg_00000001",
            "TOKEN=ghp_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa make",
            Some(42),
        );
        assert_eq!(rec.state, RecordState::Running);
        assert_eq!(rec.server_pid, std::process::id());
        assert_eq!(rec.job_pid, Some(42));
        assert!(!rec.command.contains("ghp_aaaa"), "{}", rec.command);
        assert!(rec.finished_at.is_none() && rec.exit_code.is_none());
    }

    #[test]
    fn finish_maps_every_job_state() {
        let mut r = JobRecord::running("@bg_00000001", "true", None);
        r.finish(&JobState::Exited { code: Some(3) });
        assert_eq!(
            (r.state.clone(), r.exit_code),
            (RecordState::Exited, Some(3))
        );
        assert!(r.finished_at.is_some());
        let mut s = JobRecord::running("@bg_00000002", "true", None);
        s.finish(&JobState::Exited { code: None });
        assert_eq!((s.state.clone(), s.exit_code), (RecordState::Exited, None));
        let mut f = JobRecord::running("@bg_00000003", "true", None);
        f.finish(&JobState::Failed {
            error: "boom".into(),
        });
        assert_eq!(
            (f.state.clone(), f.error.as_deref()),
            (RecordState::Failed, Some("boom"))
        );
    }

    #[test]
    fn record_path_strips_the_at_sign_and_carries_pid_and_token() {
        let p = record_path(Path::new("/d"), "9f3a1c07", "@bg_00000001");
        assert_eq!(
            p,
            PathBuf::from(format!(
                "/d/{}-9f3a1c07-bg_00000001.json",
                std::process::id()
            ))
        );
    }

    #[test]
    fn write_record_round_trips_and_leaves_no_temp_file() {
        let dir = private_tempdir();
        let path = record_path(dir.path(), "00000000", "@bg_00000001");
        let rec = JobRecord::running("@bg_00000001", "true", Some(1));
        write_record(&path, &rec).unwrap();
        let back: JobRecord =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(back, rec);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
    /// The ten fields an old (pre-`log_path`) writer produced. A record written before the
    /// log was named must still parse: the plugin and the sweep read records of any age.
    #[test]
    fn a_record_without_log_path_still_parses() {
        let old = r#"{
            "schema": 1,
            "handle": "@bg_00000001",
            "command": "true",
            "server_pid": 4242,
            "job_pid": 4243,
            "state": "running",
            "exit_code": null,
            "error": null,
            "started_at": "2026-10-29T00:00:00+00:00",
            "finished_at": null
        }"#;
        let rec: JobRecord = serde_json::from_str(old).unwrap();
        assert_eq!(rec.log_path, None);
        assert_eq!(rec.handle, "@bg_00000001");
    }

    /// The wake hook ignores any record whose `schema` is not 1, so naming the log must not
    /// bump it: a bump would silence the wake for every new job.
    #[test]
    fn a_record_with_log_path_round_trips_and_stays_schema_1() {
        let dir = private_tempdir();
        let path = record_path(dir.path(), "00000000", "@bg_00000001");
        let rec = JobRecord::running("@bg_00000001", "true", Some(1))
            .with_log_path(Path::new("/x/codescout-bg-abc.log"));
        write_record(&path, &rec).unwrap();
        let back = read_record(&path).expect("record reads back");
        assert_eq!(back.log_path.as_deref(), Some("/x/codescout-bg-abc.log"));
        assert_eq!(back.schema, 1);
        assert_eq!(back, rec);
    }

    /// A record that names no log writes no `log_path` key at all (not `null`), so its bytes
    /// are what an old writer would have produced.
    #[test]
    fn a_record_without_log_path_serialises_no_log_path_key() {
        let rec = JobRecord::running("@bg_00000001", "true", None);
        assert_eq!(rec.log_path, None);
        let json = serde_json::to_string(&rec).unwrap();
        assert!(!json.contains("log_path"), "{json}");
    }

    #[cfg(unix)]
    #[test]
    fn write_record_creates_its_directory_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let base = tempfile::tempdir().unwrap();
        let dir = base.path().join("codescout-bg");
        write_record(
            &record_path(&dir, "00000000", "@bg_00000001"),
            &JobRecord::running("@bg_00000001", "true", None),
        )
        .unwrap();
        assert_eq!(
            std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }

    /// A temp dir the record-directory check accepts: `tempdir()` follows the umask (0755
    /// here), and `write_record` refuses a directory other users can reach.
    fn private_tempdir() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        dir
    }

    fn sidecar(path: &Path, ext: &str) -> PathBuf {
        let mut s = path.as_os_str().to_owned();
        s.push(ext);
        PathBuf::from(s)
    }

    /// Write a record in `state` plus both sidecars; returns the record path.
    fn seed(dir: &Path, token: &str, handle: &str, state: RecordState, delivered: bool) -> PathBuf {
        let path = record_path(dir, token, handle);
        let mut rec = JobRecord::running(handle, "true", None);
        rec.state = state;
        write_record(&path, &rec).unwrap();
        std::fs::write(sidecar(&path, ".watch"), b"").unwrap();
        if delivered {
            std::fs::write(sidecar(&path, ".delivered"), b"").unwrap();
        }
        path
    }
    /// Write a record with chosen pids, for the orphan lookup.
    fn seed_job(
        dir: &Path,
        token: &str,
        handle: &str,
        state: RecordState,
        server_pid: u32,
        job_pid: Option<u32>,
        started_at: &str,
    ) -> PathBuf {
        let path = record_path(dir, token, handle);
        let mut rec = JobRecord::running(handle, "cargo test", job_pid);
        rec.state = state;
        rec.server_pid = server_pid;
        rec.started_at = started_at.to_string();
        write_record(&path, &rec).unwrap();
        path
    }

    /// An expired handle needs to learn that its job may still run. A record is listed only for
    /// the handle asked, while `running`, with a server that is gone and a job that lives; the
    /// newest comes first. A live server's record is another session's, a finished job is
    /// finished, a dead job is dead, and a record with no job pid cannot be judged.
    #[test]
    fn orphaned_running_jobs_lists_only_a_running_job_of_a_dead_server() {
        let dir = private_tempdir();
        let (dead_server, live_server) = (900, 222);
        let alive = |pid: u32| pid == 111 || pid == 222;
        let h = "@bg_00000053";
        let (t0, t1) = ("2026-11-21T10:00:00+00:00", "2026-11-21T11:00:00+00:00");
        seed_job(
            dir.path(),
            "a",
            h,
            RecordState::Running,
            dead_server,
            Some(111),
            t0,
        );
        seed_job(dir.path(), "b", h, RecordState::Running, 901, Some(222), t1);
        // Excluded, one reason each.
        seed_job(
            dir.path(),
            "c",
            h,
            RecordState::Running,
            live_server,
            Some(111),
            t1,
        );
        seed_job(
            dir.path(),
            "d",
            h,
            RecordState::Exited,
            dead_server,
            Some(111),
            t1,
        );
        seed_job(
            dir.path(),
            "e",
            h,
            RecordState::Running,
            dead_server,
            Some(999),
            t1,
        );
        seed_job(
            dir.path(),
            "f",
            h,
            RecordState::Running,
            dead_server,
            None,
            t1,
        );
        seed_job(
            dir.path(),
            "g",
            "@bg_00000054",
            RecordState::Running,
            dead_server,
            Some(111),
            t1,
        );

        let got = expired_jobs(dir.path(), h, alive, false).running;
        let pids: Vec<Option<u32>> = got.iter().map(|r| r.job_pid).collect();
        assert_eq!(
            pids,
            vec![Some(222), Some(111)],
            "newest first, and only the two orphans"
        );
        assert!(got.iter().all(|r| r.handle == h));
    }

    /// A directory other users can reach may hold a record they planted, and the text of a record
    /// reaches the caller's screen: it is not read.
    #[cfg(unix)]
    #[test]
    fn orphaned_running_jobs_does_not_read_a_directory_others_can_reach() {
        use std::os::unix::fs::PermissionsExt;
        let dir = private_tempdir();
        let h = "@bg_00000053";
        seed_job(
            dir.path(),
            "a",
            h,
            RecordState::Running,
            900,
            Some(111),
            "2026-11-21T10:00:00+00:00",
        );
        assert_eq!(
            expired_jobs(dir.path(), h, |p| p == 111, false)
                .running
                .len(),
            1
        );

        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(expired_jobs(dir.path(), h, |p| p == 111, false)
            .running
            .is_empty());
    }

    /// A job that ended while no server ran leaves a `running` record behind: only a live server writes
    /// `exited` (`JobRecord::finish`), and the next server's sweep removes the record and the log later.
    /// An expired handle needs to learn that this job is over and where its log is. Listed: the handle
    /// asked, `running`, a server that is gone and a job that is gone too, newest first. Not listed: a
    /// job that lives (`running` names it), a live server's record (another session's),
    /// a finished record, a record with no job pid (it cannot be judged) and another handle.
    #[test]
    fn ended_unrecorded_jobs_lists_only_a_running_record_of_a_dead_server_whose_job_is_dead() {
        let dir = private_tempdir();
        let (dead_server, live_server) = (900, 222);
        let alive = |pid: u32| pid == 111 || pid == 222;
        let h = "@bg_00000053";
        let (t0, t1) = ("2026-11-21T10:00:00+00:00", "2026-11-21T11:00:00+00:00");
        // Listed: two dead jobs of dead servers.
        seed_job(
            dir.path(),
            "a",
            h,
            RecordState::Running,
            dead_server,
            Some(998),
            t0,
        );
        seed_job(dir.path(), "b", h, RecordState::Running, 901, Some(999), t1);
        // Excluded, one reason each.
        seed_job(
            dir.path(),
            "c",
            h,
            RecordState::Running,
            dead_server,
            Some(111),
            t1,
        );
        seed_job(
            dir.path(),
            "d",
            h,
            RecordState::Running,
            live_server,
            Some(999),
            t1,
        );
        seed_job(
            dir.path(),
            "e",
            h,
            RecordState::Exited,
            dead_server,
            Some(999),
            t1,
        );
        seed_job(
            dir.path(),
            "f",
            h,
            RecordState::Running,
            dead_server,
            None,
            t1,
        );
        seed_job(
            dir.path(),
            "g",
            "@bg_00000054",
            RecordState::Running,
            dead_server,
            Some(999),
            t1,
        );

        let got = expired_jobs(dir.path(), h, alive, false).ended;
        let pids: Vec<Option<u32>> = got.iter().map(|r| r.job_pid).collect();
        assert_eq!(
            pids,
            vec![Some(999), Some(998)],
            "newest first, and only the two ended jobs"
        );
        // The same records split cleanly between the two lookups: no job is in both.
        let running = expired_jobs(dir.path(), h, alive, false).running;
        assert_eq!(running.len(), 1);
        assert!(got.iter().all(|r| r.job_pid != running[0].job_pid));
    }

    /// What a server that is gone did record: the handle asked and an end, `exited` or `failed`.
    /// Not listed: a record that says `running`, a live server's record and another handle.
    #[test]
    fn finished_jobs_lists_only_an_ended_record_of_a_dead_server() {
        let dir = private_tempdir();
        let h = "@bg_00000053";
        let (t0, t1) = ("2026-11-21T10:00:00+00:00", "2026-11-21T11:00:00+00:00");
        let seed = |token, handle, state, server, pid, at| {
            seed_job(dir.path(), token, handle, state, server, pid, at)
        };
        seed("a", h, RecordState::Exited, 900, Some(998), t0);
        seed("b", h, RecordState::Failed, 901, None, t1);
        seed("c", h, RecordState::Running, 900, Some(999), t1);
        // Its own start time: two listed records with one time come in the order of `read_dir`,
        // which differs between tmpfs and btrfs.
        let between = "2026-11-21T10:30:00+00:00";
        seed("d", h, RecordState::Exited, 222, Some(997), between);
        seed("e", "@bg_00000054", RecordState::Exited, 900, Some(996), t1);

        let got = expired_jobs(dir.path(), h, |pid| pid == 222, false).finished;
        let pids: Vec<Option<u32>> = got.iter().map(|r| r.job_pid).collect();
        assert_eq!(pids, vec![None, Some(998)], "newest first");

        // After a swap, a live server can be the one that this server took the place of; this
        // process is not it.
        seed(
            "f",
            h,
            RecordState::Exited,
            std::process::id(),
            Some(995),
            t1,
        );
        seed("g", h, RecordState::Running, 222, Some(994), t1);
        let me = std::process::id();
        let got = expired_jobs(dir.path(), h, |pid| pid == 222 || pid == me, true);
        let pids: Vec<Option<u32>> = got.finished.iter().map(|r| r.job_pid).collect();
        assert_eq!(pids, vec![None, Some(997), Some(998)]);
        // "g" runs under the live server, so that server answers for it.
        let ended: Vec<Option<u32>> = got.ended.iter().map(|r| r.job_pid).collect();
        assert_eq!(ended, vec![Some(999)]);
        assert!(got.running.is_empty());
    }

    /// The directory is read only when others cannot reach it, for each of the three lists.
    #[cfg(unix)]
    #[test]
    fn ended_unrecorded_jobs_does_not_read_a_directory_others_can_reach() {
        use std::os::unix::fs::PermissionsExt;
        let dir = private_tempdir();
        let h = "@bg_00000053";
        seed_job(
            dir.path(),
            "a",
            h,
            RecordState::Running,
            900,
            Some(999),
            "2026-11-21T10:00:00+00:00",
        );
        assert_eq!(expired_jobs(dir.path(), h, |_| false, false).ended.len(), 1);

        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(expired_jobs(dir.path(), h, |_| false, false)
            .ended
            .is_empty());
    }

    #[test]
    fn remove_if_delivered_keeps_undelivered_and_running_records() {
        let dir = private_tempdir();
        // running + .delivered -> kept
        let running = seed(
            dir.path(),
            "00000001",
            "@bg_00000001",
            RecordState::Running,
            true,
        );
        assert!(!remove_if_delivered(&running));
        assert!(running.exists() && sidecar(&running, ".delivered").exists());
        // exited without .delivered -> kept
        let undelivered = seed(
            dir.path(),
            "00000002",
            "@bg_00000002",
            RecordState::Exited,
            false,
        );
        assert!(!remove_if_delivered(&undelivered));
        assert!(undelivered.exists() && sidecar(&undelivered, ".watch").exists());
        // exited + .delivered -> record, .delivered and .watch all removed, returns true
        let done = seed(
            dir.path(),
            "00000003",
            "@bg_00000003",
            RecordState::Exited,
            true,
        );
        assert!(remove_if_delivered(&done));
        assert!(!done.exists());
        assert!(!sidecar(&done, ".delivered").exists());
        assert!(!sidecar(&done, ".watch").exists());
    }

    #[test]
    fn sweep_keeps_young_records_and_live_running_ones() {
        let dir = private_tempdir();
        let exited = seed(
            dir.path(),
            "00000001",
            "@bg_00000001",
            RecordState::Exited,
            false,
        );
        let live = seed(
            dir.path(),
            "00000002",
            "@bg_00000002",
            RecordState::Running,
            false,
        );
        let dead = seed(
            dir.path(),
            "00000003",
            "@bg_00000003",
            RecordState::Running,
            false,
        );
        // Distinguish live from dead by server_pid: rewrite the dead record with pid 7.
        let mut rec: JobRecord =
            serde_json::from_str(&std::fs::read_to_string(&dead).unwrap()).unwrap();
        rec.server_pid = 7;
        write_record(&dead, &rec).unwrap();
        let me = std::process::id();

        // A real max_age keeps every young record, whatever its state.
        assert_eq!(
            sweep_stale(dir.path(), dir.path(), RECORD_MAX_AGE, |_| false),
            0
        );
        assert!(exited.exists() && live.exists() && dead.exists());

        // max_age = 0: exited removed; running with a live pid kept; dead pid removed.
        let n = sweep_stale(dir.path(), dir.path(), Duration::ZERO, |pid| pid == me);
        assert_eq!(n, 2);
        assert!(!exited.exists() && !sidecar(&exited, ".watch").exists());
        assert!(live.exists());
        assert!(!dead.exists() && !sidecar(&dead, ".watch").exists());
    }
    /// Engine v1 of the wake plugin writes `<record>.wake-owner.json` beside a record
    /// (`background-wake/intake.mjs`). Its name ends in `.json`, so the sweeps list it, but its
    /// body is not a `JobRecord`, so they skip it. Removing the record must remove it too, or one
    /// file per armed job stays for good (bug eaf02545987b4bc5).
    #[test]
    fn a_record_leaves_no_wake_owner_sidecar_behind_by_either_removal_path() {
        let dir = private_tempdir();
        let owner = |rec: &Path| {
            let side = sidecar(rec, ".wake-owner.json");
            std::fs::write(&side, br#"{"version":1,"engine":"v1","target":null}"#).unwrap();
            side
        };
        let delivered = seed(
            dir.path(),
            "00000001",
            "@bg_00000001",
            RecordState::Exited,
            true,
        );
        let delivered_owner = owner(&delivered);
        assert!(remove_if_delivered(&delivered));
        assert!(
            !delivered_owner.exists(),
            "remove_if_delivered left the owner sidecar"
        );

        let stale = seed(
            dir.path(),
            "00000002",
            "@bg_00000002",
            RecordState::Exited,
            false,
        );
        let stale_owner = owner(&stale);
        let n = sweep_stale(dir.path(), dir.path(), Duration::ZERO, |_| false);
        assert_eq!(n, 1, "the sidecar is not a record and is not counted");
        assert!(!stale.exists());
        assert!(!stale_owner.exists(), "sweep_stale left the owner sidecar");
    }

    /// Records removed before the fix above left their owner sidecar behind (224 of 786 on the
    /// first machine measured, 2026-11-01), and the sweeps never read an unparsable `*.json`.
    /// An owner sidecar with no record and at least `RECORD_MAX_AGE` old is removed. A young
    /// one may belong to a record about to be armed, and one beside its record is the record's
    /// to remove (bug eaf02545987b4bc5).
    #[test]
    fn sweep_stale_removes_an_old_wake_owner_sidecar_whose_record_is_gone_and_only_that() {
        let dir = private_tempdir();
        let body = br#"{"version":1,"engine":"legacy","target":null}"#;
        let orphan = |name: &str| {
            let path = dir.path().join(format!("{name}.json.wake-owner.json"));
            std::fs::write(&path, body).unwrap();
            path
        };
        let old_orphan = orphan("1-aaaaaaaa-@bg_00000001");
        set_mtime(&old_orphan, ago(RECORD_MAX_AGE + HOUR));
        let young_orphan = orphan("1-aaaaaaaa-@bg_00000002");
        let live = seed(
            dir.path(),
            "00000003",
            "@bg_00000003",
            RecordState::Running,
            false,
        );
        let live_owner = sidecar(&live, ".wake-owner.json");
        std::fs::write(&live_owner, body).unwrap();
        set_mtime(&live_owner, ago(RECORD_MAX_AGE + HOUR));

        let n = sweep_stale(dir.path(), dir.path(), RECORD_MAX_AGE, |_| true);
        assert_eq!(n, 0, "no record was removed");
        assert!(!old_orphan.exists(), "an old orphan owner sidecar stayed");
        assert!(young_orphan.exists(), "a young orphan was removed");
        assert!(
            live.exists() && live_owner.exists(),
            "a sidecar beside its record was removed"
        );
    }

    #[cfg(unix)]
    #[test]
    fn write_record_refuses_a_pre_existing_directory_others_can_reach() {
        use std::os::unix::fs::PermissionsExt;
        for mode in [0o755, 0o777] {
            let base = tempfile::tempdir().unwrap();
            let dir = base.path().join("codescout-bg");
            std::fs::create_dir(&dir).unwrap();
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
            let path = record_path(&dir, "00000000", "@bg_00000001");
            let err = write_record(&path, &JobRecord::running("@bg_00000001", "true", None))
                .expect_err("a directory open to others must be refused");
            assert_eq!(err.kind(), std::io::ErrorKind::PermissionDenied, "{err}");
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "mode {mode:o}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn is_private_dir_accepts_only_an_owner_only_directory_that_is_not_a_symlink() {
        use std::os::unix::fs::PermissionsExt;
        let base = tempfile::tempdir().unwrap();
        let dir = base.path().join("bg");
        std::fs::create_dir(&dir).unwrap();
        for (mode, want) in [
            (0o700, true),
            (0o750, false),
            (0o755, false),
            (0o777, false),
        ] {
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
            assert_eq!(is_private_dir(&dir), want, "mode {mode:o}");
        }
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let link = base.path().join("link");
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        assert!(!is_private_dir(&link), "a symlink to a private dir");
        assert!(!is_private_dir(&base.path().join("missing")));
        let file = base.path().join("file");
        std::fs::write(&file, b"x").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(!is_private_dir(&file), "a regular file");
    }

    #[cfg(unix)]
    #[test]
    fn write_record_does_not_follow_a_symlink_at_the_temp_name() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        std::fs::write(&victim, "precious").unwrap();
        let sub = dir.path().join("bg");
        let path = record_path(&sub, "00000000", "@bg_00000001");
        let rec = JobRecord::running("@bg_00000001", "true", None);
        write_record(&path, &rec).unwrap(); // creates `sub` 0700
                                            // Plant a symlink at every temp name the next writes could pick.
                                            // (The counter is process-wide, so plant far past anything the suite reaches.)
        for seq in 0..5000 {
            let tmp = sidecar(&path, &format!(".tmp-{}-{seq}", std::process::id()));
            let _ = std::os::unix::fs::symlink(&victim, tmp);
        }
        assert!(
            write_record(&path, &rec).is_err(),
            "O_EXCL must hit the planted name"
        );
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "precious");
    }

    #[test]
    fn concurrent_writers_of_one_record_both_succeed_and_leave_no_temp_file() {
        let dir = private_tempdir();
        let path = record_path(dir.path(), "00000000", "@bg_00000001");
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    for _ in 0..50 {
                        let rec = JobRecord::running("@bg_00000001", "true", None);
                        write_record(&path, &rec).unwrap();
                    }
                });
            }
        });
        let back: JobRecord =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(back.handle, "@bg_00000001");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn sweep_skips_what_it_cannot_judge_and_a_missing_directory_is_zero() {
        let dir = tempfile::tempdir().unwrap();
        let garbage = dir.path().join("x.json");
        std::fs::write(&garbage, "not json {").unwrap();
        let json_dir = dir.path().join("dir.json");
        std::fs::create_dir(&json_dir).unwrap();
        assert_eq!(
            sweep_stale(dir.path(), dir.path(), Duration::ZERO, |_| false),
            0
        );
        assert!(garbage.exists() && json_dir.exists());
        assert_eq!(
            sweep_stale(
                &dir.path().join("absent"),
                dir.path(),
                Duration::ZERO,
                |_| false
            ),
            0
        );
    }

    #[test]
    fn remove_if_delivered_is_false_for_a_missing_or_malformed_record() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("none.json");
        std::fs::write(sidecar(&missing, ".delivered"), b"").unwrap();
        assert!(!remove_if_delivered(&missing));
        let bad = dir.path().join("bad.json");
        std::fs::write(&bad, "garbage").unwrap();
        std::fs::write(sidecar(&bad, ".delivered"), b"").unwrap();
        assert!(!remove_if_delivered(&bad));
        assert!(bad.exists() && sidecar(&bad, ".delivered").exists());
    }
    /// Like `seed`, plus a `codescout-bg-<handle>.log` in `log_dir` that the record names.
    /// Returns (record path, log path).
    fn seed_with_log(
        dir: &Path,
        log_dir: &Path,
        token: &str,
        handle: &str,
        state: RecordState,
        delivered: bool,
    ) -> (PathBuf, PathBuf) {
        let log = log_dir.join(format!(
            "codescout-bg-{}.log",
            handle.trim_start_matches('@')
        ));
        std::fs::write(&log, b"output").unwrap();
        let path = record_path(dir, token, handle);
        let mut rec = JobRecord::running(handle, "true", None).with_log_path(&log);
        rec.state = state;
        write_record(&path, &rec).unwrap();
        std::fs::write(sidecar(&path, ".watch"), b"").unwrap();
        if delivered {
            std::fs::write(sidecar(&path, ".delivered"), b"").unwrap();
        }
        (path, log)
    }

    fn set_mtime(path: &Path, when: std::time::SystemTime) {
        std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(when)
            .unwrap();
    }

    fn ago(d: Duration) -> std::time::SystemTime {
        std::time::SystemTime::now() - d
    }

    const HOUR: Duration = Duration::from_secs(60 * 60);

    #[test]
    fn sweep_logs_removes_the_log_one_grace_after_delivery_and_keeps_the_record() {
        let dir = private_tempdir();
        let logs = tempfile::tempdir().unwrap();
        let (rec, log) = seed_with_log(
            dir.path(),
            logs.path(),
            "00000001",
            "@bg_00000001",
            RecordState::Exited,
            true,
        );
        set_mtime(&sidecar(&rec, ".delivered"), ago(2 * HOUR));
        let n = sweep_logs(
            dir.path(),
            logs.path(),
            LOG_GRACE_AFTER_DELIVERY,
            LOG_MAX_AGE,
        );
        assert_eq!(n, 1);
        assert!(!log.exists());
        assert!(rec.exists());
        assert!(sidecar(&rec, ".delivered").exists() && sidecar(&rec, ".watch").exists());
    }

    #[test]
    fn sweep_logs_keeps_a_delivered_log_inside_the_grace() {
        let dir = private_tempdir();
        let logs = tempfile::tempdir().unwrap();
        let (rec, log) = seed_with_log(
            dir.path(),
            logs.path(),
            "00000001",
            "@bg_00000001",
            RecordState::Exited,
            true,
        );
        set_mtime(&sidecar(&rec, ".delivered"), ago(HOUR / 6));
        let n = sweep_logs(
            dir.path(),
            logs.path(),
            LOG_GRACE_AFTER_DELIVERY,
            LOG_MAX_AGE,
        );
        assert_eq!(n, 0);
        assert!(log.exists() && rec.exists());
    }

    #[test]
    fn sweep_logs_removes_an_undelivered_finished_log_after_max_age_and_keeps_it_before() {
        let dir = private_tempdir();
        let logs = tempfile::tempdir().unwrap();
        let (old_rec, old_log) = seed_with_log(
            dir.path(),
            logs.path(),
            "00000001",
            "@bg_00000001",
            RecordState::Exited,
            false,
        );
        set_mtime(&old_rec, ago(LOG_MAX_AGE + HOUR));
        // Each log was last written before its record, as a real job's is.
        set_mtime(&old_log, ago(LOG_MAX_AGE + 2 * HOUR));
        let (young_rec, young_log) = seed_with_log(
            dir.path(),
            logs.path(),
            "00000002",
            "@bg_00000002",
            RecordState::Failed,
            false,
        );
        set_mtime(&young_rec, ago(LOG_MAX_AGE - HOUR));
        set_mtime(&young_log, ago(LOG_MAX_AGE));
        let n = sweep_logs(
            dir.path(),
            logs.path(),
            LOG_GRACE_AFTER_DELIVERY,
            LOG_MAX_AGE,
        );
        assert_eq!(n, 1);
        assert!(!old_log.exists() && old_rec.exists());
        assert!(young_log.exists() && young_rec.exists());
    }

    #[test]
    fn sweep_logs_never_touches_a_running_jobs_log_with_a_live_server() {
        let dir = private_tempdir();
        let logs = tempfile::tempdir().unwrap();
        // Old record and old .delivered: both finished-record rules would fire if the
        // state were not consulted.
        let (rec, log) = seed_with_log(
            dir.path(),
            logs.path(),
            "00000001",
            "@bg_00000001",
            RecordState::Running,
            true,
        );
        set_mtime(&rec, ago(10 * LOG_MAX_AGE));
        set_mtime(&sidecar(&rec, ".delivered"), ago(10 * LOG_MAX_AGE));
        let n = sweep_logs(dir.path(), logs.path(), Duration::ZERO, Duration::ZERO);
        assert_eq!(n, 0);
        assert!(log.exists() && rec.exists());
    }

    #[test]
    fn sweep_logs_leaves_a_dead_servers_running_log_to_the_record_rule() {
        let dir = private_tempdir();
        let logs = tempfile::tempdir().unwrap();
        let (rec, log) = seed_with_log(
            dir.path(),
            logs.path(),
            "00000001",
            "@bg_00000001",
            RecordState::Running,
            true,
        );
        let mut r: JobRecord =
            serde_json::from_str(&std::fs::read_to_string(&rec).unwrap()).unwrap();
        r.server_pid = 7;
        write_record(&rec, &r).unwrap();
        set_mtime(&rec, ago(2 * LOG_MAX_AGE));
        set_mtime(&sidecar(&rec, ".delivered"), ago(2 * LOG_MAX_AGE));
        // sweep_logs leaves it...
        let n = sweep_logs(
            dir.path(),
            logs.path(),
            LOG_GRACE_AFTER_DELIVERY,
            LOG_MAX_AGE,
        );
        assert_eq!(n, 0);
        assert!(log.exists() && rec.exists());
        // ...and sweep_stale before RECORD_MAX_AGE leaves it too...
        assert_eq!(
            sweep_stale(dir.path(), logs.path(), RECORD_MAX_AGE, |_| false),
            0
        );
        assert!(log.exists() && rec.exists());
        // ...until the record itself goes. Its log was written after the record (as a
        // running job's always is), so it may still be an orphan's: it is kept, and becomes a
        // loose log that `sweep_loose_logs` judges by the open-file scan and its own age.
        set_mtime(&rec, ago(RECORD_MAX_AGE + HOUR));
        assert_eq!(
            sweep_stale(dir.path(), logs.path(), RECORD_MAX_AGE, |_| false),
            1
        );
        assert!(!rec.exists());
        assert!(log.exists(), "a log newer than its running record is kept");
    }

    #[test]
    fn sweep_logs_skips_a_log_path_outside_the_log_dir_a_symlink_and_a_directory() {
        let dir = private_tempdir();
        let logs = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        // `max_age = ZERO` and records written AFTER every file they name: each record is old
        // enough and no named file is newer than its record, so only the path and type rules
        // can keep a file. (Aging the records instead would make every file newer than its
        // record, and the mtime rule alone would keep them all.)
        let finished_naming = |token: &str, handle: &str, named: &Path| -> PathBuf {
            let path = record_path(dir.path(), token, handle);
            let mut rec = JobRecord::running(handle, "true", None).with_log_path(named);
            rec.state = RecordState::Exited;
            write_record(&path, &rec).unwrap();
            path
        };

        // 1. a well-named file, but in a different directory
        let elsewhere = outside.path().join("codescout-bg-out.log");
        std::fs::write(&elsewhere, b"x").unwrap();

        // 2. a symlink inside log_dir whose target is a file in the other directory
        let target = outside.path().join("target.txt");
        std::fs::write(&target, b"precious").unwrap();
        #[cfg(unix)]
        let link = {
            let link = logs.path().join("codescout-bg-link.log");
            std::os::unix::fs::symlink(&target, &link).unwrap();
            link
        };

        // 3. a directory with a log-like name
        let a_dir = logs.path().join("codescout-bg-x.log");
        std::fs::create_dir(&a_dir).unwrap();

        // 4. a regular file in log_dir with the wrong name
        let wrong = logs.path().join("notes.log");
        std::fs::write(&wrong, b"x").unwrap();

        // Positive control: a regular, well-named log in log_dir goes in the same call.
        let control = logs.path().join("codescout-bg-control.log");
        std::fs::write(&control, b"x").unwrap();

        finished_naming("00000001", "@bg_00000001", &elsewhere);
        #[cfg(unix)]
        finished_naming("00000002", "@bg_00000002", &link);
        finished_naming("00000003", "@bg_00000003", &a_dir);
        finished_naming("00000004", "@bg_00000004", &wrong);
        finished_naming("00000005", "@bg_00000005", &control);

        let n = sweep_logs(
            dir.path(),
            logs.path(),
            LOG_GRACE_AFTER_DELIVERY,
            Duration::ZERO,
        );
        assert_eq!(n, 1, "only the control log may be removed");
        assert!(!control.exists(), "the control log was kept");
        assert!(elsewhere.exists(), "a file outside log_dir was removed");
        #[cfg(unix)]
        assert!(link.symlink_metadata().is_ok(), "the symlink was removed");
        assert!(target.exists(), "the symlink target was removed");
        assert!(a_dir.is_dir(), "the directory was removed");
        assert!(wrong.exists(), "a wrongly named file was removed");
    }

    #[test]
    fn sweep_logs_treats_a_future_mtime_as_age_zero() {
        let dir = private_tempdir();
        let logs = tempfile::tempdir().unwrap();
        let future = std::time::SystemTime::now() + 3 * LOG_MAX_AGE;
        // undelivered: the record's mtime is in the future
        let (rec_a, log_a) = seed_with_log(
            dir.path(),
            logs.path(),
            "00000001",
            "@bg_00000001",
            RecordState::Exited,
            false,
        );
        set_mtime(&rec_a, future);
        // delivered: the .delivered mtime is in the future
        let (rec_b, log_b) = seed_with_log(
            dir.path(),
            logs.path(),
            "00000002",
            "@bg_00000002",
            RecordState::Exited,
            true,
        );
        set_mtime(&sidecar(&rec_b, ".delivered"), future);
        let n = sweep_logs(
            dir.path(),
            logs.path(),
            LOG_GRACE_AFTER_DELIVERY,
            LOG_MAX_AGE,
        );
        assert_eq!(n, 0);
        assert!(log_a.exists() && log_b.exists());
    }

    #[test]
    fn sweep_logs_treats_a_missing_delivered_sidecar_as_not_delivered() {
        let dir = private_tempdir();
        let logs = tempfile::tempdir().unwrap();
        let (rec, log) = seed_with_log(
            dir.path(),
            logs.path(),
            "00000001",
            "@bg_00000001",
            RecordState::Exited,
            false,
        );
        assert!(!sidecar(&rec, ".delivered").exists());
        // A zero grace would remove a log whose delivery age was taken as zero.
        let n = sweep_logs(dir.path(), logs.path(), Duration::ZERO, LOG_MAX_AGE);
        assert_eq!(n, 0);
        assert!(log.exists() && rec.exists());
    }

    #[test]
    fn sweep_stale_removes_the_log_with_its_record_and_survives_a_record_whose_log_is_gone() {
        let dir = private_tempdir();
        let logs = tempfile::tempdir().unwrap();
        let (rec_a, log_a) = seed_with_log(
            dir.path(),
            logs.path(),
            "00000001",
            "@bg_00000001",
            RecordState::Exited,
            true,
        );
        let (rec_b, log_b) = seed_with_log(
            dir.path(),
            logs.path(),
            "00000002",
            "@bg_00000002",
            RecordState::Exited,
            false,
        );
        std::fs::remove_file(&log_b).unwrap();
        let n = sweep_stale(dir.path(), logs.path(), Duration::ZERO, |_| false);
        assert_eq!(n, 2);
        assert!(!rec_a.exists() && !log_a.exists());
        assert!(!rec_b.exists());
    }

    /// A finished record whose outcome was delivered long ago, naming a log whose mtime is
    /// NEWER than the record's own. A finished job's last log write comes before the
    /// supervisor writes the `finished` record, so such a log is not this record's: the name
    /// was handed to a new job after an earlier sweep unlinked the old log (the record keeps
    /// naming it for `RECORD_MAX_AGE`). Returns (record path, log path).
    fn finished_record_naming_a_newer_log(dir: &Path, logs: &Path) -> (PathBuf, PathBuf) {
        let (rec, log) = seed_with_log(
            dir,
            logs,
            "00000001",
            "@bg_00000001",
            RecordState::Exited,
            true,
        );
        set_mtime(&rec, ago(RECORD_MAX_AGE + HOUR));
        set_mtime(&sidecar(&rec, ".delivered"), ago(RECORD_MAX_AGE + HOUR));
        set_mtime(&log, ago(HOUR));
        (rec, log)
    }

    /// The control: the same record, with its log last written before the record.
    fn finished_record_naming_an_older_log(dir: &Path, logs: &Path) -> (PathBuf, PathBuf) {
        let (rec, log) = finished_record_naming_a_newer_log(dir, logs);
        set_mtime(&log, ago(RECORD_MAX_AGE + 2 * HOUR));
        (rec, log)
    }

    #[test]
    fn sweep_logs_keeps_a_log_newer_than_the_record_that_names_it() {
        let dir = private_tempdir();
        let logs = tempfile::tempdir().unwrap();
        let (rec, log) = finished_record_naming_a_newer_log(dir.path(), logs.path());
        let n = sweep_logs(
            dir.path(),
            logs.path(),
            LOG_GRACE_AFTER_DELIVERY,
            LOG_MAX_AGE,
        );
        assert_eq!(n, 0);
        assert!(
            log.exists(),
            "a log newer than its record may be a new job's"
        );
        assert!(rec.exists());
    }

    #[test]
    fn sweep_logs_removes_a_log_older_than_the_record_that_names_it() {
        let dir = private_tempdir();
        let logs = tempfile::tempdir().unwrap();
        let (rec, log) = finished_record_naming_an_older_log(dir.path(), logs.path());
        let n = sweep_logs(
            dir.path(),
            logs.path(),
            LOG_GRACE_AFTER_DELIVERY,
            LOG_MAX_AGE,
        );
        assert_eq!(n, 1);
        assert!(!log.exists() && rec.exists());
    }

    #[test]
    fn sweep_stale_removes_the_record_but_keeps_a_log_newer_than_it() {
        let dir = private_tempdir();
        let logs = tempfile::tempdir().unwrap();
        let (rec, log) = finished_record_naming_a_newer_log(dir.path(), logs.path());
        let n = sweep_stale(dir.path(), logs.path(), RECORD_MAX_AGE, |_| false);
        assert_eq!(n, 1, "the stale record itself still goes");
        assert!(!rec.exists());
        assert!(
            log.exists(),
            "a log newer than its record may be a new job's"
        );
    }

    #[test]
    fn sweep_stale_removes_a_log_older_than_its_record_with_the_record() {
        let dir = private_tempdir();
        let logs = tempfile::tempdir().unwrap();
        let (rec, log) = finished_record_naming_an_older_log(dir.path(), logs.path());
        let n = sweep_stale(dir.path(), logs.path(), RECORD_MAX_AGE, |_| false);
        assert_eq!(n, 1);
        assert!(!rec.exists() && !log.exists());
    }

    /// `>=`, not `>`: a `.delivered` sidecar whose age is exactly the grace (here a future
    /// mtime, age zero, against a zero grace) lets the log go.
    #[test]
    fn sweep_logs_removes_the_log_when_the_delivery_age_equals_the_grace() {
        let dir = private_tempdir();
        let logs = tempfile::tempdir().unwrap();
        let (rec, log) = seed_with_log(
            dir.path(),
            logs.path(),
            "00000001",
            "@bg_00000001",
            RecordState::Exited,
            true,
        );
        set_mtime(
            &sidecar(&rec, ".delivered"),
            std::time::SystemTime::now() + 3 * LOG_MAX_AGE,
        );
        let n = sweep_logs(dir.path(), logs.path(), Duration::ZERO, LOG_MAX_AGE);
        assert_eq!(n, 1);
        assert!(!log.exists() && rec.exists());
    }

    /// The suffix rule on its own: a `codescout-bg-` file that does not end in `.log` is
    /// kept, while the `.log` twin in the same directory goes.
    #[test]
    fn unlink_log_if_ours_keeps_a_file_without_the_log_suffix() {
        let logs = tempfile::tempdir().unwrap();
        let txt = logs.path().join("codescout-bg-x.txt");
        std::fs::write(&txt, b"x").unwrap();
        let log = logs.path().join("codescout-bg-x.log");
        std::fs::write(&log, b"x").unwrap();
        let now = std::time::SystemTime::now() + HOUR;
        assert!(!unlink_log_if_ours(logs.path(), txt.to_str().unwrap(), now));
        assert!(txt.exists());
        assert!(unlink_log_if_ours(logs.path(), log.to_str().unwrap(), now));
        assert!(!log.exists());
    }

    /// A `codescout-bg-<n>.log` in `dir`, last modified `age` ago.
    fn loose_log(dir: &Path, n: u32, age: Duration) -> PathBuf {
        let log = dir.join(format!("codescout-bg-{n:08}.log"));
        std::fs::write(&log, b"output").unwrap();
        set_mtime(&log, ago(age));
        log
    }

    const DAY: Duration = Duration::from_secs(24 * 60 * 60);

    /// The three side files of a background pipe (`inject_tee_in`): the capture, the
    /// producer's status and `tee`'s pid file, each last modified `age` ago.
    fn loose_side_files(dir: &Path, age: Duration) -> [PathBuf; 3] {
        [
            "codescout-unfiltered-aB3xY9",
            "codescout-producer-status-k2Lm0P",
            "codescout-tee-pid-Qw8eRt",
        ]
        .map(|name| {
            let path = dir.join(name);
            std::fs::write(&path, b"x").unwrap();
            set_mtime(&path, ago(age));
            path
        })
    }

    #[test]
    fn sweep_loose_side_files_removes_an_old_capture_status_and_pid_file_nobody_holds() {
        let dir = tempfile::tempdir().unwrap();
        let files = loose_side_files(dir.path(), 2 * DAY);
        let n = sweep_loose_side_files(dir.path(), DAY, Some(&HashSet::new()));
        assert_eq!(n, 3);
        assert!(files.iter().all(|f| !f.exists()), "{files:?}");
    }

    #[test]
    fn sweep_loose_side_files_keeps_a_file_younger_than_min_age() {
        let dir = tempfile::tempdir().unwrap();
        let files = loose_side_files(dir.path(), DAY - HOUR);
        let n = sweep_loose_side_files(dir.path(), DAY, Some(&HashSet::new()));
        assert_eq!(n, 0);
        assert!(files.iter().all(|f| f.exists()), "{files:?}");
    }

    #[test]
    fn sweep_loose_side_files_keeps_a_file_a_process_holds_open() {
        let dir = tempfile::tempdir().unwrap();
        let [held, free_status, free_pid] = loose_side_files(dir.path(), 10 * DAY);
        let _handle = std::fs::File::open(&held).unwrap();
        let open: HashSet<PathBuf> = [held.clone()].into_iter().collect();
        let n = sweep_loose_side_files(dir.path(), DAY, Some(&open));
        assert_eq!(n, 2);
        assert!(held.exists());
        assert!(!free_status.exists() && !free_pid.exists());
    }

    #[test]
    fn sweep_loose_side_files_ignores_other_names_symlinks_and_directories() {
        let dir = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        // `min_age = ZERO`: every entry is old enough, so only the name rule, the symlink
        // rule and the directory rule can keep one.
        let other = dir.path().join("codescout-unrelated-aB3xY9");
        std::fs::write(&other, b"x").unwrap();
        let bg_log = dir.path().join("codescout-bg-00000009.log");
        std::fs::write(&bg_log, b"x").unwrap();
        let sub = dir.path().join("codescout-unfiltered-adir");
        std::fs::create_dir(&sub).unwrap();
        let target = elsewhere.path().join("precious");
        std::fs::write(&target, b"keep me").unwrap();
        #[cfg(unix)]
        let link = {
            let link = dir.path().join("codescout-tee-pid-alink");
            std::os::unix::fs::symlink(&target, &link).unwrap();
            link
        };
        // Positive control: a plain capture is removed by the same call, so the sweep ran.
        let control = dir.path().join("codescout-producer-status-control");
        std::fs::write(&control, b"x").unwrap();
        let n = sweep_loose_side_files(dir.path(), Duration::ZERO, Some(&HashSet::new()));
        assert_eq!(n, 1, "only the control file may be removed");
        assert!(!control.exists());
        assert!(other.exists() && bg_log.exists() && sub.is_dir());
        assert_eq!(std::fs::read(&target).unwrap(), b"keep me");
        #[cfg(unix)]
        assert!(link.symlink_metadata().is_ok());
    }

    #[test]
    fn sweep_loose_side_files_takes_nothing_when_the_dir_cannot_be_canonicalized_and_an_open_set_exists(
    ) {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("no-such-dir");
        let n = sweep_loose_side_files(&gone, Duration::ZERO, Some(&HashSet::new()));
        assert_eq!(n, 0);
    }

    #[test]
    fn sweep_loose_logs_removes_an_old_log_nobody_names() {
        let logs = tempfile::tempdir().unwrap();
        let log = loose_log(logs.path(), 1, 2 * DAY);
        let n = sweep_loose_logs(logs.path(), &HashSet::new(), DAY, Some(&HashSet::new()));
        assert_eq!(n, 1);
        assert!(!log.exists());
    }

    #[test]
    fn sweep_loose_logs_keeps_a_young_log() {
        let logs = tempfile::tempdir().unwrap();
        let log = loose_log(logs.path(), 1, DAY - HOUR);
        let n = sweep_loose_logs(logs.path(), &HashSet::new(), DAY, Some(&HashSet::new()));
        assert_eq!(n, 0);
        assert!(log.exists());
    }

    #[test]
    fn sweep_loose_logs_treats_a_future_mtime_as_age_zero() {
        let logs = tempfile::tempdir().unwrap();
        let log = logs.path().join("codescout-bg-00000001.log");
        std::fs::write(&log, b"output").unwrap();
        set_mtime(&log, std::time::SystemTime::now() + 10 * DAY);
        let n = sweep_loose_logs(logs.path(), &HashSet::new(), DAY, Some(&HashSet::new()));
        assert_eq!(n, 0);
        assert!(log.exists());
    }

    #[test]
    fn sweep_loose_logs_keeps_a_log_a_record_names() {
        let logs = tempfile::tempdir().unwrap();
        let named = loose_log(logs.path(), 1, 10 * DAY);
        let loose = loose_log(logs.path(), 2, 10 * DAY);
        let recorded: HashSet<PathBuf> = [named.clone()].into_iter().collect();
        let n = sweep_loose_logs(logs.path(), &recorded, DAY, Some(&HashSet::new()));
        assert_eq!(n, 1);
        assert!(named.exists());
        assert!(!loose.exists());
    }

    #[test]
    fn sweep_loose_logs_keeps_a_log_a_process_holds_open() {
        let logs = tempfile::tempdir().unwrap();
        let held = loose_log(logs.path(), 1, 10 * DAY);
        let free = loose_log(logs.path(), 2, 10 * DAY);
        let _handle = std::fs::File::open(&held).unwrap();
        let open: HashSet<PathBuf> = [held.clone()].into_iter().collect();
        let n = sweep_loose_logs(logs.path(), &HashSet::new(), DAY, Some(&open));
        assert_eq!(n, 1);
        assert!(held.exists());
        assert!(!free.exists());
    }

    #[cfg(unix)]
    #[test]
    fn sweep_loose_logs_matches_the_open_set_through_a_symlinked_log_dir() {
        // /proc reports canonical paths; the caller's log dir may be a symlink to the real one.
        let base = tempfile::tempdir().unwrap();
        let real = base.path().join("real");
        std::fs::create_dir(&real).unwrap();
        let link = base.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let log = loose_log(&real, 1, 10 * DAY);
        let real = real.canonicalize().unwrap();
        let open: HashSet<PathBuf> = [real.join("codescout-bg-00000001.log")]
            .into_iter()
            .collect();
        let n = sweep_loose_logs(&link, &HashSet::new(), DAY, Some(&open));
        assert_eq!(n, 0);
        assert!(log.exists());
    }

    #[test]
    fn sweep_loose_logs_ignores_other_names_symlinks_and_directories() {
        let logs = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        // The sweep runs with `min_age = ZERO`, so every entry is old enough: only the name
        // rule, the symlink rule and the directory rule can keep one. (With a real age, the
        // freshly created symlink and directory would be skipped for being young, and the
        // type rules would never be reached.)
        let other = logs.path().join("notes.log");
        std::fs::write(&other, b"x").unwrap();
        let no_suffix = logs.path().join("codescout-bg-00000009.txt");
        std::fs::write(&no_suffix, b"x").unwrap();
        let no_prefix = logs.path().join("other-bg-00000009.log");
        std::fs::write(&no_prefix, b"x").unwrap();
        let dir = logs.path().join("codescout-bg-00000003.log");
        std::fs::create_dir(&dir).unwrap();
        let target = elsewhere.path().join("precious");
        std::fs::write(&target, b"keep me").unwrap();
        #[cfg(unix)]
        let link = {
            let link = logs.path().join("codescout-bg-00000004.log");
            std::os::unix::fs::symlink(&target, &link).unwrap();
            link
        };
        // Positive control: a plain regular log is removed by the same call, so the sweep ran.
        let control = logs.path().join("codescout-bg-00000005.log");
        std::fs::write(&control, b"x").unwrap();
        let n = sweep_loose_logs(
            logs.path(),
            &HashSet::new(),
            Duration::ZERO,
            Some(&HashSet::new()),
        );
        assert_eq!(n, 1, "only the control log may be removed");
        assert!(!control.exists());
        assert!(other.exists() && no_suffix.exists() && no_prefix.exists());
        assert!(dir.is_dir());
        assert_eq!(std::fs::read(&target).unwrap(), b"keep me");
        #[cfg(unix)]
        assert!(link.symlink_metadata().is_ok());
    }

    #[test]
    fn sweep_loose_logs_without_an_open_set_still_applies_the_age_it_is_given() {
        let logs = tempfile::tempdir().unwrap();
        let mid = loose_log(logs.path(), 1, 3 * DAY);
        let old = loose_log(logs.path(), 2, 8 * DAY);
        let n = sweep_loose_logs(logs.path(), &HashSet::new(), RECORD_MAX_AGE, None);
        assert_eq!(n, 1);
        assert!(mid.exists() && !old.exists());
    }

    #[test]
    fn recorded_log_paths_collects_every_named_log_and_skips_garbage() {
        let dir = private_tempdir();
        let logs = tempfile::tempdir().unwrap();
        let (_, log_a) = seed_with_log(
            dir.path(),
            logs.path(),
            "00000001",
            "@bg_00000001",
            RecordState::Exited,
            false,
        );
        let (_, log_b) = seed_with_log(
            dir.path(),
            logs.path(),
            "00000002",
            "@bg_00000002",
            RecordState::Running,
            false,
        );
        // A record without a log_path, a garbage record, and a non-record file.
        write_record(
            &record_path(dir.path(), "00000003", "@bg_00000003"),
            &JobRecord::running("@bg_00000003", "true", None),
        )
        .unwrap();
        std::fs::write(dir.path().join("garbage.json"), "not json").unwrap();
        std::fs::write(dir.path().join("x.json.watch"), b"").unwrap();
        let got = recorded_log_paths(dir.path());
        let want: HashSet<PathBuf> = [log_a, log_b].into_iter().collect();
        assert_eq!(got, want);
        assert!(recorded_log_paths(&dir.path().join("missing")).is_empty());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn open_file_paths_contains_a_file_this_process_holds_open() {
        let logs = tempfile::tempdir().unwrap();
        let held = loose_log(logs.path(), 1, Duration::ZERO);
        let _handle = std::fs::File::open(&held).unwrap();
        let open = crate::platform::open_file_paths().expect("/proc is listable on linux");
        let canonical = held.canonicalize().unwrap();
        assert!(open.contains(&canonical), "{canonical:?} not in open set");
    }
}
