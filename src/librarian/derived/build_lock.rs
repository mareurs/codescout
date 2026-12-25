//! The lock that makes concurrent cold opens of one checkout build its derived index once.
//!
//! Without it every process that finds no current index runs the whole build outside any lock and
//! then waits for the one SQLite write lock, which a full build holds for about a second. SQLite's
//! busy handler polls rather than queues, so with five or more processes one of them can be passed
//! over until its busy timeout ends and exit with `database is locked`
//! (docs/boxes/quality/bugs/2026-12-01-concurrent-cold-codescout-doc-processes-on-one-opted-in.md).
//!
//! A process that finds the index not current takes this lock, looks again, and builds only if it
//! is still not current: the others wait here and find the index built. The lock is an `flock` on
//! [`BUILD_LOCK_NAME`](super::guard::BUILD_LOCK_NAME): the kernel releases it when its holder dies,
//! so a leftover file is inert. It only saves work. SQLite's own lock still decides what is
//! correct, so a process that cannot lock (a refused path, a file it cannot open, a wait that ran
//! out) builds anyway, as it did before.

use std::path::Path;
use std::time::{Duration, Instant};

use fs4::fs_std::FileExt;

use super::guard::{
    refuse_unsafe_build_lock_path, refuse_unsafe_vectors_lock_path,
    refuse_vectors_lock_unless_ignored, BUILD_LOCK_NAME, VECTORS_LOCK_NAME,
    VECTORS_QUEUE_LOCK_NAME,
};

/// How long a process waits for another one's build: the tool timeout, after which a call is
/// answered with an error whatever it was doing.
pub(super) const BUILD_LOCK_WAIT: Duration = Duration::from_secs(60);

/// How often a waiting process tries the lock again.
const POLL: Duration = Duration::from_millis(25);

/// The held lock; released on drop, and by the kernel if the process dies.
#[derive(Debug)]
pub(super) struct BuildLock {
    file: std::fs::File,
}

impl Drop for BuildLock {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.file);
    }
}

/// Take the build lock of the checkout at `root` (canonical; `repo` is its repository), waiting up
/// to `wait` for another process's build. `None` when it could not be taken: the file's path is
/// unsafe ([`refuse_unsafe_build_lock_path`]), the file cannot be opened or locked, or the wait ran
/// out. The caller builds without it then.
pub(super) fn acquire(repo: &git2::Repository, root: &Path, wait: Duration) -> Option<BuildLock> {
    if let Err(e) = refuse_unsafe_build_lock_path(repo, root) {
        tracing::info!("the derived index is built without its build lock: {e}");
        return None;
    }
    acquire_at(&root.join(BUILD_LOCK_NAME), wait)
}

/// [`acquire`] for the lock file at `path`.
///
/// Logs that it waited only when [`lock_at`] says another holder had the lock: a line that names a
/// build waited for must not be written for a lock that was free.
fn acquire_at(path: &Path, wait: Duration) -> Option<BuildLock> {
    let (lock, waited_ms) = lock_at(path, wait)?;
    if let Some(waited_ms) = waited_ms {
        tracing::info!(waited_ms, "waited for another build of this derived index");
    }
    Some(lock)
}

/// Take the lock file at `path`, and say how long another holder kept it from us. The wait is
/// `None` when the first try took the lock, and `Some(ms)` when at least one try met a holder: a
/// retry sleeps [`POLL`] first, so a wait is never under one poll. The time of a free lock is not
/// a wait: on a loaded machine the clock can read a millisecond between the try and its result.
fn lock_at(path: &Path, wait: Duration) -> Option<(BuildLock, Option<u64>)> {
    // `truncate(false)`: the file is a lock token with no content, and a process that holds the
    // lock must not have it truncated by another one's open.
    let file = match std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
    {
        Ok(file) => file,
        Err(e) => {
            tracing::info!(error = %e.kind(), "the derived index is built without its build lock: the lock file cannot be opened");
            return None;
        }
    };
    let started = Instant::now();
    let mut contended = false;
    loop {
        match file.try_lock_exclusive() {
            Ok(()) => {
                let waited_ms = contended.then(|| started.elapsed().as_millis() as u64);
                return Some((BuildLock { file }, waited_ms));
            }
            Err(e) if is_contended(&e) => {
                contended = true;
                if started.elapsed() >= wait {
                    tracing::info!(
                        waited_ms = wait.as_millis() as u64,
                        "the derived index is built without its build lock: another process holds it"
                    );
                    return None;
                }
                std::thread::sleep(POLL);
            }
            Err(e) => {
                tracing::info!(error = %e.kind(), "the derived index is built without its build lock: the lock failed");
                return None;
            }
        }
    }
}

/// Whether `e` says another process holds the lock, as against a failure of the lock call itself.
fn is_contended(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::WouldBlock
        || e.raw_os_error() == fs4::lock_contended_error().raw_os_error()
}

/// The held single-flight lock for derived vector reindexing; released on drop, and by the kernel
/// if the process dies.
#[derive(Debug)]
pub(crate) struct VectorsLock {
    file: std::fs::File,
}

impl Drop for VectorsLock {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.file);
    }
}

/// Outcome of [`try_acquire_vectors_lock`]: acquired, already held by another process, or
/// unavailable (unsafe path or filesystem error).
#[derive(Debug)]
pub(crate) enum VectorsLockAttempt {
    Acquired(VectorsLock),
    Contended,
    Unavailable(String),
}

/// Take the derived-vectors lock of the checkout at `root` (canonical; `repo` is its repository),
/// waiting up to `wait` for another holder to finish.
///
/// Pass `Duration::ZERO` to probe without waiting, or a short timeout for explicit `reindex` calls
/// that fail with a clear contention error when another vector reindex is already running. A
/// background sync takes [`queue_for_vectors_lock`] instead.
pub(crate) fn try_acquire_vectors_lock(
    repo: &git2::Repository,
    root: &Path,
    wait: Duration,
) -> VectorsLockAttempt {
    if let Err(e) = refuse_unsafe_vectors_lock_path(repo, root) {
        return VectorsLockAttempt::Unavailable(e.to_string());
    }
    if let Err(e) = refuse_vectors_lock_unless_ignored(repo) {
        return VectorsLockAttempt::Unavailable(e.to_string());
    }
    if let Err(e) = std::fs::create_dir_all(root.join(".codescout")) {
        return VectorsLockAttempt::Unavailable(format!(
            ".codescout directory cannot be created: {}",
            e.kind()
        ));
    }
    try_acquire_vectors_lock_at(&root.join(VECTORS_LOCK_NAME), wait)
}

/// Take the vectors lock for a background sync, and wait for its holder without a limit when no
/// other sync waits already.
///
/// `Contended` means that another sync waits. That one has not read the checkout yet: it gives up
/// its place in the queue only once it holds the vectors lock, and the caller reads the checkout
/// after this returns. So it covers every write made before this call, and the caller can exit.
/// One holder and one waiter are therefore enough for any number of writes, and none is lost.
///
/// The kernel frees both locks when a process dies, so a crash leaves nothing behind.
pub(crate) fn queue_for_vectors_lock(repo: &git2::Repository, root: &Path) -> VectorsLockAttempt {
    match try_acquire_vectors_lock(repo, root, Duration::ZERO) {
        VectorsLockAttempt::Contended => {}
        settled => return settled,
    }
    let place =
        match try_acquire_vectors_lock_at(&root.join(VECTORS_QUEUE_LOCK_NAME), Duration::ZERO) {
            VectorsLockAttempt::Acquired(place) => place,
            settled => return settled,
        };
    let attempt = wait_for_vectors_lock_at(&root.join(VECTORS_LOCK_NAME));
    drop(place);
    attempt
}

/// Open the lock file at `path`, made when missing and never truncated.
fn open_vectors_lock_at(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
}

/// Take the lock file at `path` and block until its holder lets go: a sync can hold it for many
/// minutes, so the waiter sleeps in the kernel instead of polling.
fn wait_for_vectors_lock_at(path: &Path) -> VectorsLockAttempt {
    let unavailable = |e: &std::io::Error| {
        VectorsLockAttempt::Unavailable(format!("the vectors lock failed: {}", e.kind()))
    };
    let file = match open_vectors_lock_at(path) {
        Ok(file) => file,
        Err(e) => return unavailable(&e),
    };
    loop {
        match FileExt::lock_exclusive(&file) {
            Ok(()) => return VectorsLockAttempt::Acquired(VectorsLock { file }),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return unavailable(&e),
        }
    }
}

fn try_acquire_vectors_lock_at(path: &Path, wait: Duration) -> VectorsLockAttempt {
    let file = match open_vectors_lock_at(path) {
        Ok(file) => file,
        Err(e) => {
            return VectorsLockAttempt::Unavailable(format!(
                "the vectors lock file cannot be opened: {}",
                e.kind()
            ));
        }
    };
    let started = Instant::now();
    loop {
        match file.try_lock_exclusive() {
            Ok(()) => return VectorsLockAttempt::Acquired(VectorsLock { file }),
            Err(e) if is_contended(&e) => {
                if started.elapsed() >= wait {
                    return VectorsLockAttempt::Contended;
                }
                std::thread::sleep(POLL);
            }
            Err(e) => {
                return VectorsLockAttempt::Unavailable(format!(
                    "the vectors lock failed: {}",
                    e.kind()
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lock_file() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("derived.db.build-lock");
        (dir, path)
    }

    /// A free lock is taken at once and reports no wait. `acquire_at` logs "waited for another
    /// build" from this report, so a free lock must not carry one: the clock can read a millisecond
    /// or more between the first try and its result on a loaded machine, and a log line that says a
    /// build was waited for then names a build that never ran (the `cli_box` stderr check, bug
    /// `2026-12-13-cli-box-the-json-skeleton-view-carries-the-lines-in-one`). The test cannot slow
    /// the clock, so it pins the report, not the old timing: the wait is `None` because no try met a
    /// holder, whatever the elapsed time was.
    // mutation: report a wait for a lock that was free (`Some(elapsed)` on every success).
    #[test]
    fn a_free_lock_reports_no_wait_however_long_the_clock_says_it_took() {
        let (_dir, path) = lock_file();

        let (lock, waited_ms) = lock_at(&path, Duration::ZERO).expect("a free lock is taken");

        assert_eq!(waited_ms, None, "nothing held the lock: {lock:?}");
    }

    /// A lock another holder had is reported as waited for, and the wait is at least one poll: the
    /// retry sleeps first.
    // mutation: never report the wait.
    #[test]
    fn a_lock_taken_after_a_holder_let_go_reports_the_wait() {
        let (_dir, path) = lock_file();
        let holder = acquire_at(&path, Duration::ZERO).expect("a free lock is taken");
        let waiter_path = path.clone();
        let waiter = std::thread::spawn(move || {
            lock_at(&waiter_path, Duration::from_secs(30)).map(|(_lock, waited_ms)| waited_ms)
        });
        std::thread::sleep(Duration::from_millis(200));
        drop(holder);

        let waited_ms = waiter.join().unwrap().expect("the waiter took the lock");

        let waited_ms = waited_ms.expect("a held lock is a wait");
        assert!(
            waited_ms >= POLL.as_millis() as u64,
            "a wait lasts at least one poll: {waited_ms} ms"
        );
    }

    /// A lock another holder has is waited for up to `wait`, and then given up: the caller builds
    /// without it, where a wait with no end would hang a call on a holder that never lets go.
    // mutation: wait with no end; return a lock that was not taken.
    #[test]
    fn a_held_lock_is_waited_for_and_then_given_up() {
        let (_dir, path) = lock_file();
        let holder = acquire_at(&path, Duration::ZERO).expect("a free lock is taken");

        let started = Instant::now();
        let second = acquire_at(&path, Duration::from_millis(150));

        assert!(second.is_none(), "the lock is held: {second:?}");
        assert!(
            started.elapsed() >= Duration::from_millis(150),
            "the wait lasted its length: {:?}",
            started.elapsed()
        );
        drop(holder);
    }

    /// A waiting process gets the lock when its holder lets go, without waiting out the rest of
    /// its time.
    // mutation: never retry after the first refusal; unlock only when the process exits.
    #[test]
    fn a_waiter_takes_the_lock_when_its_holder_drops_it() {
        let (_dir, path) = lock_file();
        let holder = acquire_at(&path, Duration::ZERO).expect("a free lock is taken");
        let waiter_path = path.clone();
        let waiter = std::thread::spawn(move || {
            let started = Instant::now();
            let lock = acquire_at(&waiter_path, Duration::from_secs(30));
            (lock.is_some(), started.elapsed())
        });
        std::thread::sleep(Duration::from_millis(200));
        drop(holder);

        let (got, waited) = waiter.join().unwrap();

        assert!(got, "the waiter took the lock once it was free");
        assert!(
            waited < Duration::from_secs(10),
            "it did not wait out its time: {waited:?}"
        );
    }

    /// A lock file the open cannot create is no lock, and no failure.
    #[test]
    fn a_lock_file_that_cannot_be_opened_is_no_lock() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("no-such-dir").join("derived.db.build-lock");
        assert!(acquire_at(&path, Duration::ZERO).is_none());
    }

    /// A link at the lock file's name is refused before anything is created: the open would
    /// otherwise create and lock a file outside the checkout. The build goes on without the lock.
    // mutation: skip `refuse_unsafe_build_lock_path` in `acquire`.
    #[cfg(unix)]
    #[test]
    fn a_link_at_the_lock_name_is_no_lock_and_creates_nothing() {
        use crate::librarian::derived::guard::IGNORE_LINE;
        use crate::librarian::derived::testkit::committed_checkout;

        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        let ignore = format!("{IGNORE_LINE}\n");
        committed_checkout(&root, &[(".gitignore", ignore.as_str())]);
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        let outside = tmp.path().join("outside");
        std::os::unix::fs::symlink(&outside, root.join(BUILD_LOCK_NAME)).unwrap();
        let repo = git2::Repository::open(&root).unwrap();

        assert!(acquire(&repo, &root, Duration::ZERO).is_none());
        assert!(!outside.exists(), "nothing was created through the link");
    }

    /// The lock file is under the glob of the ignore line an opted-in checkout commits, so git
    /// ignores it with the index and the open needs no second line.
    // mutation: rename the lock file out of the `derived.db*` glob.
    #[test]
    fn the_lock_name_is_under_the_ignore_line() {
        use crate::librarian::derived::guard::IGNORE_LINE;

        let glob_prefix = IGNORE_LINE.trim_start_matches('/').trim_end_matches('*');
        assert!(
            BUILD_LOCK_NAME.starts_with(glob_prefix),
            "{BUILD_LOCK_NAME}"
        );
        assert!(
            VECTORS_LOCK_NAME.starts_with(glob_prefix),
            "{VECTORS_LOCK_NAME}"
        );
    }

    #[test]
    fn vectors_lock_contends_immediately_with_zero_wait_and_acquires_after_drop() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("derived.db.vectors.lock");

        let holder = match try_acquire_vectors_lock_at(&path, Duration::ZERO) {
            VectorsLockAttempt::Acquired(lock) => lock,
            other => panic!("free vectors lock should be acquired, got {other:?}"),
        };

        let started = Instant::now();
        let second = try_acquire_vectors_lock_at(&path, Duration::ZERO);
        assert!(
            matches!(second, VectorsLockAttempt::Contended),
            "held lock must report Contended, got {second:?}"
        );
        assert!(
            started.elapsed() < Duration::from_millis(100),
            "Duration::ZERO wait must not sleep: {:?}",
            started.elapsed()
        );

        let waiter_path = path.clone();
        let waiter = std::thread::spawn(move || {
            matches!(
                try_acquire_vectors_lock_at(&waiter_path, Duration::from_secs(5)),
                VectorsLockAttempt::Acquired(_)
            )
        });
        std::thread::sleep(Duration::from_millis(80));
        drop(holder);

        assert!(
            waiter.join().unwrap(),
            "waiter must acquire vectors lock once holder drops it"
        );
    }

    #[test]
    fn vectors_lock_unavailable_when_parent_directory_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir
            .path()
            .join("no-such-dir")
            .join("derived.db.vectors.lock");
        assert!(matches!(
            try_acquire_vectors_lock_at(&path, Duration::ZERO),
            VectorsLockAttempt::Unavailable(_)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_at_the_vectors_lock_name_is_unavailable_and_creates_nothing() {
        use crate::librarian::derived::guard::IGNORE_LINE;
        use crate::librarian::derived::testkit::committed_checkout;

        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        let ignore = format!("{IGNORE_LINE}\n");
        committed_checkout(&root, &[(".gitignore", ignore.as_str())]);
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        let outside = tmp.path().join("outside");
        std::os::unix::fs::symlink(&outside, root.join(VECTORS_LOCK_NAME)).unwrap();
        let repo = git2::Repository::open(&root).unwrap();

        assert!(matches!(
            try_acquire_vectors_lock(&repo, &root, Duration::ZERO),
            VectorsLockAttempt::Unavailable(_)
        ));
        assert!(!outside.exists(), "nothing was created through the link");
    }

    #[test]
    fn vectors_lock_refuses_unignored_checkout_without_creating_files() {
        use crate::librarian::derived::testkit::committed_checkout;

        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        committed_checkout(&root, &[("README.md", "# hi\n")]);
        let repo = git2::Repository::open(&root).unwrap();

        assert!(matches!(
            try_acquire_vectors_lock(&repo, &root, Duration::ZERO),
            VectorsLockAttempt::Unavailable(_)
        ));
        assert!(
            !root.join(".codescout").exists(),
            "must not create .codescout or lock file in an un-ignored checkout"
        );
    }
}
