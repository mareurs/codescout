//! RAII guard held by the write-tool gate in `CodeScoutServer::call_tool_inner`.
//!
//! Two layers:
//! 1. Async `tokio::sync::Mutex<()>` — serializes writes inside a single
//!    codescout process. Acquired FIRST.
//! 2. `flock` (via `fs4`) on `.codescout/write.lock` — serializes writes
//!    across codescout processes on the same project. Acquired SECOND.
//!
//! Order matters: always inner mutex → outer flock. Releasing happens in
//! reverse order on drop (flock released first, then async mutex).

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use fs4::fs_std::FileExt;
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

use crate::error::RecoverableError;

/// Held for the duration of a single write-tool call.
/// Drop order: `_async_guard` drops last (Rust drops struct fields in
/// declaration order), so we declare the file-lock handle first.
pub struct WriteGuard {
    file: Arc<File>,
    /// Sidecar carrying the holder record. NOT the lock file — see
    /// `holder_record_path` for why they must be different files.
    holder_path: PathBuf,
    _async_guard: OwnedMutexGuard<()>,
}

impl Drop for WriteGuard {
    fn drop(&mut self) {
        // Release the flock explicitly — documents intent. Closing the fd
        // would also release it, but we keep the File alive in an Arc across
        // calls, so an explicit unlock is required.
        // Clear the record BEFORE unlocking. The reverse order leaves a window in which
        // the next holder has already taken the flock and written its record,
        // and this clear erases it — reporting a live holder as anonymous.
        // Through `open_holder_record`, like the write: a plain `fs::write("")` follows a
        // planted link (empties a file outside the root) and blocks on a FIFO. A refusal is
        // ignored, and the unlock below runs either way.
        let _ = open_holder_record(&self.holder_path);
        let _ = FileExt::unlock(&*self.file);
    }
}

/// Milliseconds since the Unix epoch, or 0 if the clock is before it.
fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// The holder record: `<epoch_ms>\t<holder>`, written to `holder_record_path`.
///
/// `IC-17` layer 2 — a shared resource carries an owner. The model is
/// `.git/session-stage-log`, which answered in one command a question three
/// sessions had been answering from memory.
///
/// ORDERING IS THE CORRECTNESS ARGUMENT, not the format or the location: the
/// record is written AFTER the flock is taken and cleared BEFORE it is
/// released, so the only process that can have written it is the one holding
/// the lock. That is what makes it trustworthy without a second lock protecting
/// it, and moving the bytes out of the lock file does not weaken it.
fn write_holder_record(path: &Path, holder: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = open_holder_record(path)?;
    file.write_all(format!("{}\t{}", now_ms(), holder).as_bytes())
}

/// Open the holder record for writing, emptied: created if absent, not through a link AT THE
/// LEAF, never blocking, and only if it is a regular file.
///
/// The record sits at `.codescout/write.lock.holder` inside the repository, so the path can be a
/// planted link. `std::fs::write` follows it: to a FIFO it blocks in `open` (on the acquire path,
/// with the in-process mutex held), and to a regular file outside the root it overwrites that file
/// while the lock is held and empties it on release. On unix the open is `O_NOFOLLOW |
/// O_NONBLOCK` (a link at the leaf is `ELOOP`, a FIFO nobody reads is `ENXIO`), the opened
/// descriptor is `fstat`ed and anything but a regular file is refused, and truncation happens
/// only after that check: `O_TRUNC` on open would empty a hard-linked or otherwise regular
/// target before the check could look at it. **Only the leaf is protected**: `O_NOFOLLOW` does not
/// look at parent directories, so if `.codescout` itself is a link to a directory elsewhere, both
/// `write.lock` and `write.lock.holder` are created and written there (damage limited to those two
/// fixed names). A hard link to a file elsewhere is also still followed (it is the same inode);
/// that is not detectable here, and refusing on a link count above one would break `cp -al` /
/// snapshot copies. Other platforms keep the plain open.
/// Callers treat a refusal as best effort, as they treat any failed write of the record.
/// docs/issues/archive/2026-10-20-the-write-lock-holder-record-is-written-through-a-link.md
fn open_holder_record(path: &Path) -> std::io::Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(not(unix))]
    options.truncate(true);
    let file = options.open(path)?;
    #[cfg(unix)]
    {
        if !file.metadata()?.file_type().is_file() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "holder record is not a regular file",
            ));
        }
        file.set_len(0)?;
    }
    Ok(file)
}

/// The most bytes the holder record (`<epoch_ms>\t<holder>`) may hold. The holder is a short label
/// for the process that took the lock; a record past this is not one, and reads as "no usable
/// owner information" like any other unparseable record, never as a free lock.
// cap-class: NOT_A_CAP — bounds how many bytes of an INPUT file are read; a file over it is treated as unparseable, no result is shortened and nothing is presented as complete
const MAX_HOLDER_RECORD_BYTES: u64 = 64 * 1024;

/// Read the holder record, or `None` when it is absent, empty or unparseable.
///
/// Every `None` branch means "no usable owner information" and NEVER "no
/// holder" — the flock already established that someone holds it. The caller
/// must not turn a `None` into a claim that the lock is free.
fn read_holder_record(path: &Path) -> Option<(u128, String)> {
    let buf = crate::util::fs::read_regular_text(path, MAX_HOLDER_RECORD_BYTES).ok()?;
    let (ts, holder) = buf.trim_end().split_once('\t')?;
    let holder = holder.trim();
    if holder.is_empty() {
        return None;
    }
    Some((ts.parse().ok()?, holder.to_string()))
}

/// Why `read_holder_record` returned `None` — for DIAGNOSIS only, never for the
/// decision about whether the lock is free.
///
/// `read_holder_record` collapses *absent*, *empty* and *unparseable* into one
/// `None`, and that collapse is right for the safety decision it serves: no branch
/// of it may ever become "nobody holds this". It is wrong for the *message*, and
/// the two purposes shared one return value until this function existed. The
/// discriminator was never missing — `holder_path` is a live local in `acquire`,
/// thirty lines from the text that needed it.
///
/// LOAD-BEARING, and the reason the empty arm comes first: **`Drop` truncates the
/// record, it does not delete it** (it opens the record and sets its length to 0), so *exists, 0 bytes* is the
/// state left behind by every clean release. It is by far the commonest cause of an
/// anonymous refusal, and the superseded text named it "an older codescout" — the
/// rarest cause. That sent a peer to run `strings` on the running binary to check
/// its vintage; the binary was current and they had simply lost a benign race.
///
/// The re-read here can disagree with `read_holder_record`'s under a concurrent
/// release. That is acceptable, and specifically not the bug being fixed: every arm
/// below prescribes retry or investigation and **none of them claims the lock is
/// free**, so the safety property lives in the caller's `Err` rather than in this
/// text. A stale classification costs a reader one wrong sentence; the collapse it
/// replaces cost them a wrong hypothesis.
///
/// See `docs/issues/archive/2026-09-08-the-write-lock-refusal-cannot-tell-a-cleared-record-from-an-absent-one.md`.
fn why_no_holder_record(path: &Path) -> &'static str {
    match std::fs::metadata(path) {
        Ok(m) if m.len() == 0 => {
            "The holder cleared its record on release while you were acquiring — an \
             ordinary lost race, not a fault. Retry immediately; the next attempt \
             either succeeds or names the new holder."
        }
        Ok(_) => {
            "The holder record exists but does not parse — corruption, not a race. \
             Inspect `.codescout/write.lock.holder` rather than retrying; a retry \
             will report this same state."
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            "No holder record was ever written — an older codescout, or an exit \
             between taking the lock and writing the record. Check for a running \
             reindex before retrying."
        }
        Err(_) => {
            "The holder record could not be read — check permissions on \
             `.codescout/write.lock.holder`. The lock itself is held either way, so \
             this is a diagnosis failure rather than a lock failure."
        }
    }
}

/// Path of the holder-record sidecar: `.codescout/write.lock.holder`.
///
/// **It is a SEPARATE FILE from `write.lock`, and that is the entire point.**
/// The record used to live inside the lock file, which is correct on Unix and
/// inert on Windows: `flock(2)` is *advisory*, so a contending process opens and
/// reads the locked file freely, while `LockFileEx` is *mandatory*, so the
/// contender's read fails with `Os { code: 33 }` — "another process has locked a
/// portion of the file". That `Err` becomes `None`, `None` selects the anonymous
/// branch, and every Windows refusal read "The holder recorded no identity" no
/// matter who held it. The feature the record exists for never worked on a third
/// of the matrix, and three tests asserting it had never passed there.
///
/// Keeping the record outside the locked bytes restores it on every platform and
/// costs nothing on Unix.
/// See `docs/issues/archive/2026-09-08-the-write-guard-holder-tests-fail-on-every-windows-lane.md`.
pub fn holder_record_path(root: &Path) -> PathBuf {
    holder_record_path_named(root, LockFile::Write)
}

/// Which lock file of a root a guard takes: its file and holder record under `.codescout/`, and the
/// texts its refusals give.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockFile {
    /// `write.lock`: the project write lock the write-tool gate (MCP) and the CLI's write commands
    /// hold for a whole write call.
    Write,
    /// `checkout.lock`: the checkout write lock, held at a git root for the length of one
    /// document write on a checkout that has opted in to the derived index (E6b-R22, R27). Taken
    /// after the route's project lock.
    Checkout,
}

/// The hint of every refusal of the checkout lock: who holds it and for how long.
const CHECKOUT_LOCK_HINT: &str = "Another codescout process is writing a document of this \
     checkout; it holds this lock for the length of one doc write. Retry.";

/// The refusal of a checkout lock not taken in time, when no holder can be named.
const CHECKOUT_LOCK_TIMEOUT: &str = "timed out waiting for the checkout lock";

impl LockFile {
    fn file_name(self) -> &'static str {
        match self {
            Self::Write => "write.lock",
            Self::Checkout => "checkout.lock",
        }
    }

    fn holder_name(self) -> &'static str {
        match self {
            Self::Write => "write.lock.holder",
            Self::Checkout => "checkout.lock.holder",
        }
    }
}

/// [`holder_record_path`] for the lock file `which`: `.codescout/<file>.holder` under `root`.
pub fn holder_record_path_named(root: &Path, which: LockFile) -> PathBuf {
    root.join(".codescout").join(which.holder_name())
}

/// `12m10s` rather than `730s` — the measured hold in the bug this closes was
/// 12m10s, and a bare second count reads as an error at that magnitude.
fn human_elapsed(since_ms: u128) -> String {
    let secs = now_ms().saturating_sub(since_ms) / 1000;
    if secs < 60 {
        format!("{secs}s")
    } else {
        format!("{}m{:02}s", secs / 60, secs % 60)
    }
}

/// Acquire both locks. Returns `RecoverableError` on timeout so the caller
/// can surface it as `isError: false`.
///
/// `timeout` is a **total** budget covering both the in-process async-mutex
/// wait and the cross-process flock poll. Without wrapping the whole thing in
/// `tokio::time::timeout`, a queue of N tools waiting on the async mutex could
/// each consume up to `timeout` on the flock poll individually, giving an
/// effective ceiling of `timeout × queue_depth` — no overall deadline.
///
/// `holder_path` is the sidecar from `holder_record_path`, deliberately NOT the
/// lock file: on Windows the lock is mandatory, so a contender cannot read bytes
/// inside it. See that function for the measurement.
pub async fn acquire(
    async_mutex: Arc<AsyncMutex<()>>,
    file: Arc<File>,
    holder_path: PathBuf,
    timeout: Duration,
    holder: &str,
) -> Result<WriteGuard, RecoverableError> {
    acquire_named(
        LockFile::Write,
        async_mutex,
        file,
        holder_path,
        timeout,
        holder,
    )
    .await
}

/// [`acquire`] for the lock file `which`, whose refusals give that lock's texts: the project write
/// lock's name its holder's elapsed hold and what may legitimately hold it; the checkout lock's
/// name the checkout lock and never `reindex`.
async fn acquire_named(
    which: LockFile,
    async_mutex: Arc<AsyncMutex<()>>,
    file: Arc<File>,
    holder_path: PathBuf,
    timeout: Duration,
    holder: &str,
) -> Result<WriteGuard, RecoverableError> {
    let start = Instant::now();

    // Phase 1: in-process async mutex, bounded by the total budget.
    let async_guard = match tokio::time::timeout(timeout, async_mutex.lock_owned()).await {
        Ok(g) => g,
        Err(_) => {
            return Err(match which {
                LockFile::Write => RecoverableError::with_hint(
                    "timed out waiting for in-process write lock",
                    "Another tool call is holding the project's write lock. Retry shortly.",
                ),
                LockFile::Checkout => {
                    RecoverableError::with_hint(CHECKOUT_LOCK_TIMEOUT, CHECKOUT_LOCK_HINT)
                }
            });
        }
    };

    // Phase 2: cross-process flock, bounded by whatever remains of the budget. An empty budget
    // still tries the flock once: a free lock is taken, a held one is refused with its holder.
    let remaining = timeout.saturating_sub(start.elapsed());

    let file_clone = file.clone();
    let acquired = tokio::task::spawn_blocking(move || {
        let start = Instant::now();
        loop {
            match file_clone.try_lock_exclusive() {
                Ok(()) => return true,
                Err(e) if e.raw_os_error() == fs4::lock_contended_error().raw_os_error() => {
                    if start.elapsed() >= remaining {
                        return false;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(_) => return false,
            }
        }
    })
    .await
    .unwrap_or(false);

    if !acquired {
        return Err(match (which, read_holder_record(&holder_path)) {
            (LockFile::Write, Some((since_ms, held_by)))
                if held_by.starts_with("codescout-cli ") =>
            {
                RecoverableError::with_hint(
                    format!("write lock held by {held_by}"),
                    format!(
                        "Held for {}. A short codescout CLI command holds this and has no \
                         inbox; retry in a few seconds. If it is still held after a minute, \
                         message the holder.",
                        human_elapsed(since_ms)
                    ),
                )
            }
            (LockFile::Write, Some((since_ms, held_by))) => RecoverableError::with_hint(
                format!("write lock held by {held_by}"),
                format!(
                    "Held for {}. Message the holder rather than retrying — a \
                     `librarian(reindex, reembed=true)` legitimately holds this for \
                     minutes, so waiting is not different from asking. If no such \
                     call is running, the holder has exited and the lock clears with \
                     its process.",
                    human_elapsed(since_ms)
                ),
            ),
            (LockFile::Write, None) => RecoverableError::with_hint(
                "another codescout instance is writing to this project",
                why_no_holder_record(&holder_path),
            ),
            (LockFile::Checkout, Some((_, held_by))) => RecoverableError::with_hint(
                format!("checkout lock held by {held_by}"),
                CHECKOUT_LOCK_HINT,
            ),
            (LockFile::Checkout, None) => {
                RecoverableError::with_hint(CHECKOUT_LOCK_TIMEOUT, CHECKOUT_LOCK_HINT)
            }
        });
    }

    // Best effort, and deliberately not fatal: the lock IS held, and failing a
    // granted acquisition because its metadata did not land would trade a real
    // capability for a diagnostic. A failed write degrades the NEXT refusal to
    // the `None` branch above, which says so rather than inventing a holder.
    let _ = write_holder_record(&holder_path, holder);

    Ok(WriteGuard {
        file,
        holder_path,
        _async_guard: async_guard,
    })
}

/// Take the checkout write lock of the checkout at `git_root` (E6b-R22): `.codescout/checkout.lock`
/// there, waiting up to `timeout`, which the caller takes from the project's
/// `security.write_lock_timeout_secs` (R27). The in-process mutex is fresh: the flock is the
/// exclusion, and a second open of the lock file in this process waits on the first as another
/// process does. The guard releases the lock when dropped.
pub(crate) async fn acquire_checkout_lock(
    git_root: &Path,
    timeout: Duration,
    holder: &str,
) -> Result<WriteGuard, RecoverableError> {
    let file = open_lock_file_named(git_root, LockFile::Checkout).map_err(|e| {
        RecoverableError::with_hint(
            format!(
                "the checkout lock `.codescout/checkout.lock` cannot be opened ({:?})",
                e.kind()
            ),
            "Nothing has been written. `.codescout/checkout.lock` must be a regular file \
             codescout can create and lock; a link there is refused.",
        )
    })?;
    acquire_named(
        LockFile::Checkout,
        Arc::new(AsyncMutex::new(())),
        file,
        holder_record_path_named(git_root, LockFile::Checkout),
        timeout,
        holder,
    )
    .await
}

/// Open (or create) the lock file at `.codescout/write.lock` under `root`.
/// Idempotent; safe to call on an existing file (never truncated). Returns an `Arc<File>` so
/// the descriptor can be shared by every tool call without re-opening.
///
/// `.codescout/` is committed content, so the leaf can be a planted link. A plain create-open
/// follows it: a link to a path that does not exist CREATES an empty file there, outside the
/// root. On unix the open is `O_NOFOLLOW | O_NONBLOCK` (a link at the leaf is refused; a
/// FIFO or device leaf cannot hold the open), and the opened descriptor is `fstat`ed and
/// refused unless it is a regular file. The `flock` is unaffected by `O_NONBLOCK`.
///
/// **Policy: a link is never unlinked or replaced** (codescout does not delete user data); the
/// open is refused with an error naming the path. Every caller turns a failed open into a failed
/// call, not into running without the lock, and one of them is `Agent::new` (`agent/mod.rs:943`),
/// which `server::run` calls at startup with the launch directory as the project: a link at
/// `.codescout/write.lock` there makes the MCP SERVER FAIL TO START, and `load_project_resources`
/// (`agent/mod.rs:1095`, reached from `ensure_resident`) fails the first pinned call to such a
/// project. The old plain open followed a link to a regular file without complaint, so this is a
/// deliberate behaviour change for anyone who linked `write.lock` on purpose. Only
/// the LEAF is checked: a link in a parent directory (`.codescout` itself) is still followed.
/// docs/issues/archive/2026-10-20-the-write-lock-holder-record-is-written-through-a-link.md
pub fn open_lock_file(root: &Path) -> std::io::Result<Arc<File>> {
    open_lock_file_named(root, LockFile::Write)
}

/// [`open_lock_file`] for the lock file `which` under `root`'s `.codescout/`, by the same rules.
pub fn open_lock_file_named(root: &Path, which: LockFile) -> std::io::Result<Arc<File>> {
    let dir = root.join(".codescout");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(which.file_name());
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(&path);
    // The friendly refusal exists only where `O_NOFOLLOW` does (unix); elsewhere the result is
    // used as is, with no identity mapping for clippy to flag.
    #[cfg(unix)]
    let file = file.map_err(|e| {
        if e.raw_os_error() == Some(libc::ELOOP) {
            return std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!(
                    "{} is a link; codescout does not follow or replace it. Remove it so the lock file can be created",
                    path.display()
                ),
            );
        }
        e
    });
    let file = file?;
    #[cfg(unix)]
    if !file.metadata()?.file_type().is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("{} is not a regular file", path.display()),
        ));
    }
    Ok(Arc::new(file))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn acquire_returns_guard_when_uncontended() {
        let dir = tempdir().unwrap();
        let fd = open_lock_file(dir.path()).unwrap();
        let m = Arc::new(AsyncMutex::new(()));
        let g = acquire(
            m,
            fd,
            holder_record_path(dir.path()),
            Duration::from_secs(1),
            "codescout:t x",
        )
        .await
        .unwrap();
        drop(g); // released
    }

    #[tokio::test]
    async fn acquire_times_out_on_cross_process_contention() {
        // Emulate a second process by opening a SEPARATE File handle on the
        // same path (flock is per-open-file-description, not per-fd).
        let dir = tempdir().unwrap();
        let fd_a = open_lock_file(dir.path()).unwrap();
        let fd_b = open_lock_file(dir.path()).unwrap();
        // Sanity: they must be different File handles.
        assert!(!Arc::ptr_eq(&fd_a, &fd_b));

        let m_a = Arc::new(AsyncMutex::new(()));
        let m_b = Arc::new(AsyncMutex::new(()));

        let _held = acquire(
            m_a,
            fd_a,
            holder_record_path(dir.path()),
            Duration::from_secs(1),
            "codescout:t x",
        )
        .await
        .unwrap();

        let r = acquire(
            m_b,
            fd_b,
            holder_record_path(dir.path()),
            Duration::from_millis(200),
            "codescout:t y",
        )
        .await;
        assert!(r.is_err(), "second process should time out");
    }

    #[tokio::test]
    async fn guard_drop_releases_lock() {
        let dir = tempdir().unwrap();
        let fd_a = open_lock_file(dir.path()).unwrap();
        let fd_b = open_lock_file(dir.path()).unwrap();

        {
            let _g = acquire(
                Arc::new(AsyncMutex::new(())),
                fd_a,
                holder_record_path(dir.path()),
                Duration::from_secs(1),
                "codescout:t x",
            )
            .await
            .unwrap();
        } // guard drops here → flock released

        let r = acquire(
            Arc::new(AsyncMutex::new(())),
            fd_b,
            holder_record_path(dir.path()),
            Duration::from_millis(500),
            "codescout:t y",
        )
        .await;
        assert!(r.is_ok(), "second acquire should succeed after first drops");
    }

    #[tokio::test]
    async fn open_lock_file_creates_codescout_dir() {
        let dir = tempdir().unwrap();
        let _ = open_lock_file(dir.path()).unwrap();
        assert!(dir.path().join(".codescout/write.lock").exists());
    }

    /// A refused party must be able to ACT, and the only action available is to
    /// message the holder — so the refusal has to name them.
    ///
    /// LOAD-BEARING: `fd_a` and `fd_b` are SEPARATE `open_lock_file` calls. flock
    /// is per-open-file-description, so cloning one `Arc` would not contend, the
    /// second acquire would succeed, and this test would assert nothing.
    #[tokio::test]
    async fn a_contended_acquire_names_the_holder_not_merely_that_someone_holds_it() {
        let dir = tempdir().unwrap();
        let fd_a = open_lock_file(dir.path()).unwrap();
        let fd_b = open_lock_file(dir.path()).unwrap();
        let m_a = Arc::new(AsyncMutex::new(()));
        let m_b = Arc::new(AsyncMutex::new(()));

        let _held = acquire(
            m_a,
            fd_a,
            holder_record_path(dir.path()),
            Duration::from_secs(1),
            "codescout:sid-alpha reindex",
        )
        .await
        .unwrap();

        let err = acquire(
            m_b,
            fd_b,
            holder_record_path(dir.path()),
            Duration::from_millis(200),
            "codescout:sid-beta edit_file",
        )
        .await;
        let err = match err {
            Ok(_) => panic!("a second open-file-description must contend"),
            Err(e) => e,
        };

        let rendered = format!("{} {:?}", err.message, err.guidance);
        assert!(
            rendered.contains("sid-alpha"),
            "the refusal must name the HOLDER — a refused party cannot message an \
             unnamed one: {rendered}"
        );
        // Discriminator: kills an implementation that echoes the CALLER's own
        // holder string back, which would satisfy the assertion above.
        assert!(
            !rendered.contains("sid-beta"),
            "must name the holder, not the refused caller: {rendered}"
        );
    }

    /// Releasing must clear the record. Otherwise the NEXT holder — one whose own
    /// record write failed — is reported under the PREVIOUS holder's name, which
    /// is strictly worse than anonymous: it sends a refused party to message
    /// someone who has already exited.
    ///
    /// LOAD-BEARING: the pre-drop assertion is the control. Without it, a build
    /// in which the record is never written at all would satisfy the post-drop
    /// assertion and this test would be monotone under the feature's removal.
    #[tokio::test]
    async fn releasing_the_lock_clears_the_holder_record() {
        let dir = tempdir().unwrap();
        let record = holder_record_path(dir.path());
        let fd = open_lock_file(dir.path()).unwrap();
        let m = Arc::new(AsyncMutex::new(()));

        let g = acquire(
            m,
            fd,
            holder_record_path(dir.path()),
            Duration::from_secs(1),
            "codescout:sid-gamma reindex",
        )
        .await
        .unwrap();
        assert!(
            std::fs::read_to_string(&record)
                .unwrap()
                .contains("sid-gamma"),
            "control: the record must exist WHILE held, or the assertion below \
             passes against a build that never writes one"
        );

        drop(g);
        assert_eq!(
            std::fs::read_to_string(&record).unwrap(),
            "",
            "the record must be cleared on release"
        );
    }

    /// The hint must report the elapsed hold and must not promise a short one.
    ///
    /// The superseded text said "the holder should release shortly" against a
    /// measured 12m10s reindex — a claim, and a false one. Both assertions are
    /// needed: the absence check alone is monotone under deleting the whole
    /// message, so the positive one carries the discrimination.
    #[tokio::test]
    async fn the_refusal_reports_elapsed_hold_and_promises_no_deadline() {
        let dir = tempdir().unwrap();
        let fd_a = open_lock_file(dir.path()).unwrap();
        let fd_b = open_lock_file(dir.path()).unwrap();
        let m_a = Arc::new(AsyncMutex::new(()));
        let m_b = Arc::new(AsyncMutex::new(()));

        let _held = acquire(
            m_a,
            fd_a,
            holder_record_path(dir.path()),
            Duration::from_secs(1),
            "codescout:sid-delta reindex",
        )
        .await
        .unwrap();
        let r = acquire(
            m_b,
            fd_b,
            holder_record_path(dir.path()),
            Duration::from_millis(200),
            "codescout:sid-eps edit_file",
        )
        .await;
        let err = match r {
            Ok(_) => panic!("a second open-file-description must contend"),
            Err(e) => e,
        };

        let rendered = format!("{} {:?}", err.message, err.guidance);
        assert!(
            rendered.contains("Held for"),
            "the hint must report elapsed hold: {rendered}"
        );
        assert!(
            !rendered.contains("shortly"),
            "must not promise a deadline it cannot know — the superseded text was \
             wrong by two orders of magnitude against a 12m10s reindex: {rendered}"
        );
    }

    /// Holder `held_by` takes the write lock of `dir`; a second open-file-description then asks with
    /// a 200 ms budget. Returns the refusal as `message guidance`.
    async fn refusal_against_holder(dir: &std::path::Path, held_by: &str) -> String {
        let fd_a = open_lock_file(dir).unwrap();
        let fd_b = open_lock_file(dir).unwrap();
        let _held = acquire(
            Arc::new(AsyncMutex::new(())),
            fd_a,
            holder_record_path(dir),
            Duration::from_secs(1),
            held_by,
        )
        .await
        .unwrap();
        let err = match acquire(
            Arc::new(AsyncMutex::new(())),
            fd_b,
            holder_record_path(dir),
            Duration::from_millis(200),
            "codescout:sid-asker edit_file",
        )
        .await
        {
            Ok(_) => panic!("a second open-file-description must contend"),
            Err(e) => e,
        };
        format!("{} {:?}", err.message, err.guidance)
    }

    /// A CLI holder is a short call with no inbox: the refusal says retry, not message the holder.
    /// A session holder keeps the message-the-holder advice. Both halves discriminate the branch.
    #[tokio::test]
    async fn a_cli_holder_is_told_to_retry_and_a_session_holder_to_be_messaged() {
        let dir = tempdir().unwrap();
        let cli = refusal_against_holder(dir.path(), "codescout-cli box bugs edit").await;
        assert!(cli.contains("codescout-cli box bugs edit"), "{cli}");
        assert!(cli.contains("Held for"), "{cli}");
        assert!(cli.contains("retry"), "a CLI holder is short: {cli}");
        assert!(
            !cli.contains("Message the holder"),
            "a short CLI call has no inbox to message: {cli}"
        );
        assert!(!cli.contains("shortly"), "{cli}");

        let dir = tempdir().unwrap();
        let session = refusal_against_holder(dir.path(), "codescout:sid-zeta reindex").await;
        assert!(session.contains("Message the holder"), "{session}");
    }

    /// A zero budget still tries the lock once: a free lock is taken, and a held lock is refused
    /// with its holder, not with a refusal that never looked.
    #[tokio::test]
    async fn a_zero_budget_still_tries_the_flock_once() {
        let dir = tempdir().unwrap();
        let fd = open_lock_file(dir.path()).unwrap();
        let free = acquire(
            Arc::new(AsyncMutex::new(())),
            fd,
            holder_record_path(dir.path()),
            Duration::ZERO,
            "codescout:t zero",
        )
        .await;
        assert!(
            free.is_ok(),
            "a free lock must be taken even with no budget: {:?}",
            free.err().map(|e| e.message)
        );
        drop(free);

        let fd_a = open_lock_file(dir.path()).unwrap();
        let fd_b = open_lock_file(dir.path()).unwrap();
        let _held = acquire(
            Arc::new(AsyncMutex::new(())),
            fd_a,
            holder_record_path(dir.path()),
            Duration::from_secs(1),
            "codescout:sid-eta reindex",
        )
        .await
        .unwrap();
        let err = match acquire(
            Arc::new(AsyncMutex::new(())),
            fd_b,
            holder_record_path(dir.path()),
            Duration::ZERO,
            "codescout:sid-theta edit_file",
        )
        .await
        {
            Ok(_) => panic!("a held lock must refuse"),
            Err(e) => e,
        };
        assert!(
            err.message.contains("write lock held by codescout:sid-eta"),
            "the refusal must name the holder: {}",
            err.message
        );
    }

    /// A CLEARED record and an ABSENT one have opposite remedies — retry right
    /// now, or go looking for an old binary — and the superseded text served the
    /// second one for both. This is the case that actually occurred in the field.
    ///
    /// LOAD-BEARING: the record is **truncated, not deleted**. `Drop` clears it
    /// (`open_holder_record` sets its length to 0), so *exists, 0 bytes* is what every clean release
    /// leaves behind, and is therefore the commonest cause of an anonymous
    /// refusal. A tidy-up that `remove_file`s it here instead leaves this test
    /// passing against the ABSENT state — which the next test already covers, so
    /// the pair would assert one thing twice and nothing at all about this one.
    ///
    /// LOAD-BEARING: the flock is taken DIRECTLY, never through `acquire`.
    /// `acquire` writes a holder record on success, so a contender against it
    /// takes the *named* branch and never reaches the anonymous one under test.
    #[tokio::test]
    async fn a_cleared_holder_record_reports_a_lost_race_not_an_old_binary() {
        let dir = tempdir().unwrap();
        let record = holder_record_path(dir.path());

        let holder_fd = open_lock_file(dir.path()).unwrap();
        holder_fd.try_lock_exclusive().unwrap();
        // The post-release state, written explicitly: cleared, NOT removed.
        std::fs::write(&record, "").unwrap();

        let err = acquire(
            Arc::new(AsyncMutex::new(())),
            open_lock_file(dir.path()).unwrap(),
            record.clone(),
            Duration::from_millis(200),
            "codescout:sid-zeta edit_file",
        )
        .await;
        let err = match err {
            Ok(_) => panic!("a second open-file-description must contend"),
            Err(e) => e,
        };

        let rendered = format!("{} {:?}", err.message, err.guidance);
        assert!(
            rendered.contains("cleared its record on release"),
            "a truncated record is a lost race and the hint must say so: {rendered}"
        );
        // The regression itself. This sentence is correct for an ABSENT record and
        // was being served for a cleared one — which is what sent a reader to run
        // `strings` on the running binary to check a vintage that was fine.
        assert!(
            !rendered.contains("an older codescout"),
            "must not blame the binary's vintage for the state every clean release \
             leaves behind: {rendered}"
        );
    }

    /// The control for the test above, and NOT mere symmetry — this is the one
    /// that can red. Without it the pair is monotone under a change that makes
    /// *every* anonymous refusal say "released, retry": the same defect inverted,
    /// with the cleared-case assertion still green and nothing else in the suite
    /// reaching this arm.
    ///
    /// LOAD-BEARING: the record file is never created. `holder_record_path` only
    /// computes a path, so declining to write it IS the absent state — there is no
    /// setup line to delete here, which is exactly why the sibling test above
    /// carries the annotation about truncation instead.
    #[tokio::test]
    async fn an_absent_holder_record_still_reports_a_missing_writer() {
        let dir = tempdir().unwrap();
        let record = holder_record_path(dir.path());

        let holder_fd = open_lock_file(dir.path()).unwrap();
        holder_fd.try_lock_exclusive().unwrap();
        assert!(
            !record.exists(),
            "control: this test is about the ABSENT state, so nothing may have \
             written the record — `open_lock_file` must not create it"
        );

        let err = acquire(
            Arc::new(AsyncMutex::new(())),
            open_lock_file(dir.path()).unwrap(),
            record.clone(),
            Duration::from_millis(200),
            "codescout:sid-eta edit_file",
        )
        .await;
        let err = match err {
            Ok(_) => panic!("a second open-file-description must contend"),
            Err(e) => e,
        };

        let rendered = format!("{} {:?}", err.message, err.guidance);
        assert!(
            rendered.contains("No holder record was ever written"),
            "an absent record means nothing current wrote one, and the hint that \
             was wrong for the cleared case is right here: {rendered}"
        );
        assert!(
            !rendered.contains("cleared its record on release"),
            "must not report a lost race when no record was ever written — that is \
             the fix applied in the wrong direction: {rendered}"
        );
    }

    /// The checkout lock (E6b-R22) is its own file with its own holder record: holding the
    /// project write lock does not hold it, and the reverse.
    #[tokio::test]
    async fn the_checkout_lock_and_the_write_lock_are_different_files() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        assert_ne!(
            holder_record_path_named(root, LockFile::Write),
            holder_record_path_named(root, LockFile::Checkout)
        );
        assert_eq!(
            holder_record_path_named(root, LockFile::Write),
            holder_record_path(root),
            "the old function is the Write case"
        );
        assert_eq!(
            holder_record_path_named(root, LockFile::Checkout),
            root.join(".codescout/checkout.lock.holder")
        );

        let _write = acquire(
            Arc::new(AsyncMutex::new(())),
            open_lock_file(root).unwrap(),
            holder_record_path(root),
            Duration::from_secs(1),
            "codescout:sid-w edit_file",
        )
        .await
        .unwrap();
        assert!(root.join(".codescout/write.lock").is_file());
        let checkout = acquire_checkout_lock(root, Duration::from_millis(200), "codescout:sid-c")
            .await
            .unwrap_or_else(|e| panic!("the checkout lock is free: {}", e.message));
        assert!(root.join(".codescout/checkout.lock").is_file());
        // And the write lock is still held by the first guard: a second open contends.
        let contended = acquire(
            Arc::new(AsyncMutex::new(())),
            open_lock_file_named(root, LockFile::Write).unwrap(),
            holder_record_path(root),
            Duration::from_millis(200),
            "codescout:sid-x",
        )
        .await;
        assert!(contended.is_err(), "the write lock is held");
        drop(checkout);
    }

    /// A held checkout lock refuses with its own text: it names the holder and the checkout
    /// lock, and never `reindex` (the write lock's hint does).
    #[tokio::test]
    async fn a_held_checkout_lock_refuses_with_its_own_text() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let _held =
            acquire_checkout_lock(root, Duration::from_secs(1), "codescout:sid-a doc.update")
                .await
                .unwrap_or_else(|e| panic!("uncontended: {}", e.message));

        let err = match acquire_checkout_lock(root, Duration::from_millis(200), "codescout:sid-b")
            .await
        {
            Ok(_) => panic!("a second open-file-description must contend"),
            Err(e) => e,
        };

        assert_eq!(
            err.message,
            "checkout lock held by codescout:sid-a doc.update"
        );
        assert_eq!(
            err.hint(),
            Some(
                "Another codescout process is writing a document of this checkout; it holds \
                 this lock for the length of one doc write. Retry."
            )
        );
        assert!(!format!("{} {:?}", err.message, err.guidance).contains("reindex"));

        // With no holder record, the timeout text.
        std::fs::write(holder_record_path_named(root, LockFile::Checkout), "").unwrap();
        let err = match acquire_checkout_lock(root, Duration::from_millis(100), "codescout:sid-b")
            .await
        {
            Ok(_) => panic!("still held"),
            Err(e) => e,
        };
        assert_eq!(err.message, "timed out waiting for the checkout lock");
        assert!(!format!("{} {:?}", err.message, err.guidance).contains("reindex"));
    }
}
/// `.codescout/write.lock.holder` is written by this process, but the path is inside the repository
/// and can be a planted link to a FIFO or a device.
/// docs/issues/2026-10-20-reads-of-repository-files-that-remain-unbounded-after-the-config-loader-fix.md
#[cfg(all(test, unix))]
mod holder_record_bounded_tests {
    use super::*;
    use crate::util::fs::special_file_fixtures::{make_fifo, within_deadline};

    /// A FIFO, or a link to one, is "no usable owner information" (`None`), never a hang and
    /// never a claim that the lock is free (that is the caller's `Err`, untouched).
    #[test]
    fn a_fifo_or_a_link_to_one_is_no_usable_record_and_never_a_hang() {
        for linked in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("write.lock.holder");
            if linked {
                let fifo = dir.path().join("elsewhere-pipe");
                make_fifo(&fifo);
                std::os::unix::fs::symlink(&fifo, &path).unwrap();
            } else {
                make_fifo(&path);
            }
            let got = within_deadline("read_holder_record on a FIFO", move || {
                let _keep = dir;
                read_holder_record(&path)
            });
            assert_eq!(got, None, "linked={linked}");
        }
    }

    /// Control: a regular record parses as before; absent, empty, unparseable and invalid UTF-8
    /// are `None`. Exactly at the limit is read; one byte over is `None` (the padding is
    /// trailing whitespace the parse trims, so a read without the limit would parse it).
    #[test]
    fn a_regular_record_parses_and_an_oversized_one_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("write.lock.holder");
        assert_eq!(read_holder_record(&path), None, "absent");
        std::fs::write(&path, "1700000000000\treindex pid 42").unwrap();
        assert_eq!(
            read_holder_record(&path),
            Some((1700000000000, "reindex pid 42".to_string()))
        );
        std::fs::write(&path, "").unwrap();
        assert_eq!(read_holder_record(&path), None, "empty");
        std::fs::write(&path, "no tab here").unwrap();
        assert_eq!(read_holder_record(&path), None, "unparseable");
        std::fs::write(&path, [0xff, 0xfe]).unwrap();
        assert_eq!(read_holder_record(&path), None, "invalid UTF-8");

        let limit = MAX_HOLDER_RECORD_BYTES as usize;
        let rec = "1700000000000\treindex";
        std::fs::write(&path, format!("{rec}{}", " ".repeat(limit - rec.len()))).unwrap();
        assert_eq!(
            read_holder_record(&path),
            Some((1700000000000, "reindex".to_string())),
            "at the limit"
        );
        std::fs::write(&path, format!("{rec}{}", " ".repeat(limit + 1 - rec.len()))).unwrap();
        assert_eq!(read_holder_record(&path), None, "over the limit");
    }

    /// Run `acquire` and the guard's drop to completion on a private runtime, on this thread (the
    /// caller wraps it in `within_deadline`). Returns whether the acquire succeeded and, while the
    /// guard is held, `during()`'s answer.
    fn acquire_hold_release<T>(
        root: &Path,
        during: impl FnOnce() -> T,
    ) -> (Result<(), RecoverableError>, Option<T>) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let file = open_lock_file(root).unwrap();
            let guard = acquire(
                Arc::new(AsyncMutex::new(())),
                file,
                holder_record_path(root),
                Duration::from_secs(5),
                "holder-x",
            )
            .await;
            match guard {
                Ok(guard) => {
                    let seen = during();
                    drop(guard);
                    (Ok(()), Some(seen))
                }
                Err(e) => (Err(e), None),
            }
        })
    }

    /// A record path that is a link to a FIFO (or a FIFO itself) made an uncontended acquire block
    /// in `write_holder_record` with the in-process mutex held; the release then blocked the same
    /// way in the clear. Both are now refused, best effort, and the acquire is granted.
    #[test]
    fn a_holder_record_that_is_a_fifo_or_a_link_to_one_does_not_hang_acquire_or_release() {
        for linked in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
            let record = holder_record_path(dir.path());
            if linked {
                let fifo = dir.path().join("elsewhere-pipe");
                make_fifo(&fifo);
                std::os::unix::fs::symlink(&fifo, &record).unwrap();
            } else {
                make_fifo(&record);
            }
            let root = dir.path().to_path_buf();
            let (granted, _) = within_deadline("acquire with a FIFO holder record", move || {
                let _keep = dir;
                acquire_hold_release(&root, || ())
            });
            assert!(
                granted.is_ok(),
                "linked={linked}: the lock is still granted"
            );
        }
    }

    /// A record path that is a link to a regular file outside the root: the outside file is not
    /// written while the lock is held and not emptied on release. A link to a path that does not
    /// exist does not create it.
    #[test]
    fn a_holder_record_that_is_a_link_to_an_outside_file_leaves_it_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let target = outside.path().join("precious.txt");
        std::fs::write(&target, "OUTSIDE-BYTES").unwrap();
        std::os::unix::fs::symlink(&target, holder_record_path(dir.path())).unwrap();

        let t = target.clone();
        let (granted, during) =
            acquire_hold_release(dir.path(), move || std::fs::read_to_string(&t).unwrap());
        assert!(granted.is_ok());
        assert_eq!(during.as_deref(), Some("OUTSIDE-BYTES"), "during the hold");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "OUTSIDE-BYTES");

        let dangling = outside.path().join("never-created.txt");
        std::fs::remove_file(holder_record_path(dir.path())).unwrap();
        std::os::unix::fs::symlink(&dangling, holder_record_path(dir.path())).unwrap();
        let (granted, _) = acquire_hold_release(dir.path(), || ());
        assert!(granted.is_ok());
        assert!(!dangling.exists(), "a dangling link target is not created");
    }

    /// Control: an ordinary record is written during the hold, byte for byte as before
    /// (`<epoch_ms>\t<holder>`), and emptied (not removed) on release.
    #[test]
    fn an_ordinary_holder_record_is_written_during_the_hold_and_cleared_on_release() {
        let dir = tempfile::tempdir().unwrap();
        let record = holder_record_path(dir.path());
        let r = record.clone();
        let (granted, during) = acquire_hold_release(dir.path(), move || read_holder_record(&r));
        assert!(granted.is_ok());
        let (ts, holder) = during.unwrap().expect("a parseable record during the hold");
        assert_eq!(holder, "holder-x");
        assert!(ts > 0);
        let meta = std::fs::metadata(&record).expect("emptied, not removed");
        assert!(meta.is_file());
        assert_eq!(meta.len(), 0);
        // A stale, longer record from a previous holder is fully replaced, not overlaid.
        std::fs::write(
            &record,
            "1\tan-old-holder-with-a-long-label-xxxxxxxxxxxxxxxxxxxxxxxxxxxx",
        )
        .unwrap();
        let r = record.clone();
        let (_, during) =
            acquire_hold_release(dir.path(), move || std::fs::read_to_string(&r).unwrap());
        let text = during.unwrap();
        assert!(
            text.ends_with("\tholder-x") && !text.contains("old-holder"),
            "{text:?}"
        );
    }

    /// The type check on the opened descriptor, pinned: a FIFO that HAS a reader opens fine for
    /// writing (`O_WRONLY | O_NONBLOCK`), so only the `fstat` stands between it and a write. The
    /// refusal must be ours (`not a regular file`), not the later `ftruncate` failing on its own
    /// (`Invalid argument`, which happens to be the same `ErrorKind` on Linux), and the reader
    /// must see no bytes.
    #[test]
    fn a_fifo_with_a_reader_is_refused_by_the_type_check_and_receives_nothing() {
        use std::io::Read;
        use std::os::unix::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("write.lock.holder");
        make_fifo(&path);
        let mut reader = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&path)
            .unwrap();
        let p = path.clone();
        let err = within_deadline("open_holder_record on a FIFO with a reader", move || {
            open_holder_record(&p)
        })
        .unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        assert!(err.to_string().contains("not a regular file"), "{err}");
        let mut buf = [0u8; 16];
        assert_eq!(
            reader.read(&mut buf).unwrap(),
            0,
            "no bytes, and no writer left"
        );
    }

    /// `open_lock_file` on `.codescout/write.lock`, which is committed content.
    fn lock_path(root: &Path) -> PathBuf {
        root.join(".codescout").join("write.lock")
    }

    /// A dangling link at `write.lock` created an empty file at its target, outside the root. It
    /// is now refused, naming the path, and nothing is created.
    #[test]
    fn a_dangling_link_at_the_lock_file_is_refused_and_creates_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let target = outside.path().join("created-by-the-lock.txt");
        std::os::unix::fs::symlink(&target, lock_path(dir.path())).unwrap();
        let root = dir.path().to_path_buf();
        let err = within_deadline("open_lock_file on a dangling link", move || {
            open_lock_file(&root)
        })
        .unwrap_err();
        assert!(!target.exists(), "no file is created at the link's target");
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        let msg = err.to_string();
        assert!(
            msg.contains("write.lock") && msg.contains("is a link"),
            "{msg}"
        );
        assert!(
            std::fs::symlink_metadata(lock_path(dir.path()))
                .unwrap()
                .file_type()
                .is_symlink(),
            "the link itself is left in place, never unlinked or replaced"
        );
    }

    /// A link to an existing file outside the root is refused too, and the file is not modified.
    #[test]
    fn a_link_to_an_outside_file_at_the_lock_file_is_refused_and_left_unmodified() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let target = outside.path().join("precious.txt");
        std::fs::write(&target, "OUTSIDE-BYTES").unwrap();
        std::os::unix::fs::symlink(&target, lock_path(dir.path())).unwrap();
        let root = dir.path().to_path_buf();
        let err = within_deadline("open_lock_file on a link to a file", move || {
            open_lock_file(&root)
        })
        .unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "OUTSIDE-BYTES");
    }

    /// A link to a FIFO is refused without a hang; so is a FIFO itself (type check on the
    /// descriptor: a read+write open of a FIFO does not block, so only that check refuses it).
    #[test]
    fn a_fifo_or_a_link_to_one_at_the_lock_file_is_refused_without_a_hang() {
        for linked in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
            let lock = lock_path(dir.path());
            if linked {
                let fifo = dir.path().join("elsewhere-pipe");
                make_fifo(&fifo);
                std::os::unix::fs::symlink(&fifo, &lock).unwrap();
            } else {
                make_fifo(&lock);
            }
            let root = dir.path().to_path_buf();
            let err = within_deadline("open_lock_file on a FIFO", move || {
                let _keep = dir;
                open_lock_file(&root)
            })
            .unwrap_err();
            assert_eq!(
                err.kind(),
                std::io::ErrorKind::InvalidInput,
                "linked={linked}"
            );
            if !linked {
                assert!(
                    err.to_string().contains("not a regular file"),
                    "the type check refused it: {err}"
                );
            }
        }
    }

    /// Control: an ordinary lock file is created and the flock can be taken; an existing one is
    /// reused across two opens, never truncated, and a second handle sees the first's lock.
    #[test]
    fn an_ordinary_lock_file_is_created_locked_and_reused_not_truncated() {
        let dir = tempfile::tempdir().unwrap();
        let first = open_lock_file(dir.path()).unwrap();
        assert!(lock_path(dir.path()).is_file());
        FileExt::try_lock_exclusive(&*first).unwrap();

        std::fs::write(lock_path(dir.path()), "kept").unwrap();
        let second = open_lock_file(dir.path()).unwrap();
        assert_eq!(
            std::fs::read_to_string(lock_path(dir.path())).unwrap(),
            "kept"
        );
        assert!(
            FileExt::try_lock_exclusive(&*second).is_err(),
            "the second handle is excluded by the first's lock"
        );
        FileExt::unlock(&*first).unwrap();
        FileExt::try_lock_exclusive(&*second).unwrap();
    }
}
