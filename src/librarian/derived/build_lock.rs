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

use std::fs::{File, OpenOptions};
use std::path::Path;
use std::time::{Duration, Instant};

use fs4::fs_std::FileExt;

use super::guard::{refuse_unsafe_build_lock_path, BUILD_LOCK_NAME};

/// How long a process waits for another one's build: the tool timeout, after which a call is
/// answered with an error whatever it was doing.
pub(super) const BUILD_LOCK_WAIT: Duration = Duration::from_secs(60);

/// How often a waiting process tries the lock again.
const POLL: Duration = Duration::from_millis(25);

/// The held lock; released on drop, and by the kernel if the process dies.
#[derive(Debug)]
pub(super) struct BuildLock {
    file: File,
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
fn acquire_at(path: &Path, wait: Duration) -> Option<BuildLock> {
    // `truncate(false)`: the file is a lock token with no content, and a process that holds the
    // lock must not have it truncated by another one's open.
    let file = match OpenOptions::new()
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
    loop {
        match file.try_lock_exclusive() {
            Ok(()) => {
                let waited_ms = started.elapsed().as_millis() as u64;
                if waited_ms > 0 {
                    tracing::info!(waited_ms, "waited for another build of this derived index");
                }
                return Some(BuildLock { file });
            }
            Err(e) if is_contended(&e) => {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn lock_file() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("derived.db.build-lock");
        (dir, path)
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
    }
}
