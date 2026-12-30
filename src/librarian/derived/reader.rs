//! The derived reader: open a checkout's derived index, check that it is current, and refresh it
//! when it is not.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::Context;
use rusqlite::{Connection, DropBehavior};

use super::build::{BuildInput, BuildReport, HistoryWork, RefreshWork, PARSER_VERSION};
use super::build_lock;
use super::guard::{open_refusal, refuse_unless_ignored, refuse_unsafe_catalog_path};
use super::memory_copy::{current_copy, stamp};
use super::schema::{self, derived_catalog_in};
use super::seed::{main_catalog, seed_from_main, Seeded};
use super::worktree::{layer_matches, update_with_working_tree};
use crate::librarian::tools::LibrarianRecoverableError;

/// The refusal of a checkout whose `HEAD` is unborn.
const NO_COMMIT: &str =
    "this checkout has no commit yet, so it has no committed documents; commit once, then retry";
/// The refusal of a path that is not the root of a working tree.
const NOT_A_CHECKOUT_ROOT: &str =
    "this directory is not the root of a git working tree, so it has no derived index";
/// The refusal of a refresh during which `HEAD` moved (E4a-R20).
const HEAD_MOVED: &str = "HEAD moved during the read; retry";
/// What a refusal of the checkout guard is prefixed with: the guard's own texts say "build".
const GUARD_PREFIX: &str = "the derived index of this checkout cannot be written: ";
/// What a refusal of `schema::open` is prefixed with; the text after it is `guard::open_refusal`'s,
/// which names the catalog by its relative path and never by an absolute one.
const OPEN_PREFIX: &str = "the derived index of this checkout cannot be opened: ";

/// An open derived index that was current, or was made current, when [`open_fresh`] returned.
pub(crate) struct Fresh {
    /// It is in a read transaction that began before [`open_fresh`] returned, so every query
    /// answers from one state of the index, whatever another process refreshes meanwhile. Only
    /// read on it: a write is rolled back when it is dropped.
    pub conn: Connection,
    /// The checkout's canonical root, the text `checkout.root` holds.
    pub root: PathBuf,
    /// What [`open_fresh`] did; it logs an update itself.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "read by the reader's tests and the timing measurement only"
        )
    )]
    pub refresh: Refresh,
}

/// What [`open_fresh`] did to the index.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refresh {
    /// The index was current: nothing was written.
    Current,
    /// The index was brought to `HEAD` with the working tree laid over it. `history` and `work`
    /// are what the update reported (how it got the history, and whether it rewrote every table
    /// or reread the changed documents), diagnostics only.
    Updated {
        history: HistoryWork,
        work: RefreshWork,
    },
}

/// Open the derived index of the checkout at `git_root`, and refresh it unless it is current
/// (E4a-R5, E4a-R6).
///
/// In order: canonicalize `git_root`; open the repository there and refuse unless its working
/// directory is `git_root`; resolve `HEAD` (an unborn one is refused); run the checkout guard,
/// whose refusals are prefixed with "the derived index of this checkout cannot be written: ";
/// seed a linked worktree that has no index yet from the main checkout's ([`seed_from_main`],
/// E4b1-R10: a seed that was not taken for want of a usable source, or that failed, is logged at
/// once, and the refresh then builds as without one);
/// open the index (`schema::open` creates the file, so the guard runs before every open), a
/// refusal of the open prefixed with "the derived index of this checkout cannot be opened: ". The
/// index is current when `checkout` has one row, for this root and `HEAD`, `history_meta` has one
/// row, for `HEAD` and this build's `PARSER_VERSION`, and the stored working-tree layer is the
/// working tree's ([`layer_matches`]); the checks read one snapshot. Otherwise
/// [`update_with_working_tree`] refreshes it.
///
/// Every state-driven refusal is a [`LibrarianRecoverableError`] that names no absolute path: not
/// a checkout root, no commit, a guard refusal, a refusal of the open (a file that is not a
/// derived index, one made by a newer schema, one that cannot be created), and a `HEAD` that
/// moved during the refresh. Synchronous, and it takes no
/// catalog lock: a caller on the async runtime runs it on `spawn_blocking` (E4a-R20).
pub(crate) fn open_fresh(git_root: &Path) -> anyhow::Result<Fresh> {
    open_fresh_body(git_root, true)
}

/// Bring the derived index of the checkout at `git_root` up to date, for a caller that is about to
/// take a write lock. A write that finds the index cold builds it inside the call, and so inside
/// the locks it holds: a build takes 12 to 26 s on a repository of 9,000 files, and a second writer
/// waits only `write_lock_timeout_secs` (5 s by default) before it is refused. The caller builds
/// first, takes the locks, and the write finds the index current, or one commit behind at about
/// 0.4 s.
///
/// Best effort, and it never fails the call: a checkout that has not opted in has no index to
/// build, and any refusal of [`open_fresh`] is left for the write's own read, which names it to
/// its caller. Two builders are safe: the build lock serializes them, and the second finds the
/// index built. A write that lands between this build and the caller's lock costs the next reader
/// an incremental refresh, nothing more. Runs [`open_fresh`] on a blocking thread, holding no
/// catalog lock.
pub(crate) async fn warm(git_root: &Path) {
    let root = git_root.to_path_buf();
    let outcome = tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        if !super::guard::opted_in(&root)? {
            return Ok(());
        }
        open_fresh(&root).map(|_| ())
    })
    .await;
    match outcome {
        Ok(Ok(())) => {}
        // The write's own read meets the same refusal and names it to its caller.
        Ok(Err(e)) => tracing::debug!("derived index warm-up refused: {e:#}"),
        Err(e) => tracing::warn!("derived index warm-up did not finish: {e}"),
    }
}

/// Whether the derived index of the checkout at `git_root` is built, or none is wanted. A cold index
/// (no file, or one whose build never finished: `history_meta` holds no row of this build's parse
/// version) costs a full build of 12 to 26 s on a repository of 9,000 files, and a build on a
/// blocking thread cannot be cancelled: a caller that needs to answer within seconds asks first
/// and skips what would build it. An index that is built but behind `HEAD`, or the working tree,
/// counts as built: [`open_fresh`] brings it forward in about 0.4 s.
///
/// A read-only probe: it takes no lock, writes nothing and builds nothing. A checkout that has not
/// opted in has no index to build (as [`warm`]), and counts as built; so does one whose opt-in git
/// cannot read, which [`warm`] leaves to the write's own read.
pub(crate) fn is_built(git_root: &Path) -> bool {
    if !super::guard::opted_in(git_root).unwrap_or(false) {
        return true;
    }
    open_sqlite_readonly_no_sidefiles(&derived_catalog_in(git_root))
        .and_then(|conn| {
            conn.query_row(
                "SELECT count(*) FROM history_meta WHERE parser_version = ?1",
                [PARSER_VERSION],
                |row| row.get::<_, i64>(0),
            )
            .ok()
        })
        .is_some_and(|rows| rows > 0)
}

/// How much of an index a read-only connection maps. The `facts_json` of a parse-cache row lies behind
/// its cached chunks, so a read of that column for every document walks 80 MB of overflow pages, which
/// costs one system call a page without a map. No writer shortens the file (none runs `VACUUM`).
pub(super) const MMAP_BYTES: i64 = 1 << 30;

/// The URIs to open the SQLite file at `path` with, strictly read-only, best first: with an active
/// (non-empty) `-wal` beside it the plain read-only open, which sees the WAL; and `immutable`, which
/// makes no `-shm` or `-wal`.
pub(super) fn readonly_uris(path: &Path) -> Vec<String> {
    let Some(url) = std::path::absolute(path)
        .ok()
        .and_then(|abs| url::Url::from_file_path(abs).ok())
    else {
        return Vec::new();
    };
    let mut wal = path.as_os_str().to_os_string();
    wal.push("-wal");
    let has_active_wal =
        std::fs::symlink_metadata(PathBuf::from(wal)).is_ok_and(|m| m.is_file() && m.len() > 0);
    let with = |query: &str| {
        let mut url = url.clone();
        url.set_query(Some(query));
        url.into()
    };
    has_active_wal
        .then(|| with("mode=ro"))
        .into_iter()
        .chain([with("immutable=1")])
        .collect()
}

/// The size and the time of a checkout's index and of its WAL. A writer that commits changes the
/// WAL, and a checkpoint changes the index.
pub(super) type IndexFiles = [Option<(u64, SystemTime)>; 2];

pub(super) fn index_files(git_root: &Path) -> IndexFiles {
    let index = derived_catalog_in(git_root);
    let mut wal = index.as_os_str().to_os_string();
    wal.push("-wal");
    // An empty WAL holds no rows: a process that only opens the index can leave one.
    let wal = stamp(Path::new(&wal)).ok().filter(|(len, _)| *len > 0);
    [stamp(&index).ok(), wal]
}

/// Open a SQLite file strictly read-only without creating `-shm` or `-wal` side files when no
/// active non-empty `<path>-wal` exists on disk.
pub(crate) fn open_sqlite_readonly_no_sidefiles(path: &Path) -> Option<Connection> {
    if !std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
        return None;
    }
    let conn = readonly_uris(path).iter().find_map(|uri| {
        Connection::open_with_flags(
            uri,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
                | rusqlite::OpenFlags::SQLITE_OPEN_URI
                | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .ok()
    })?;
    let _ = conn.busy_timeout(std::time::Duration::from_millis(250));
    let _ = conn.pragma_update(None, "mmap_size", MMAP_BYTES);
    Some(conn)
}

#[cfg(test)]
thread_local! {
    /// The calls of [`open_readonly`] on this thread: a command makes one.
    pub(crate) static READONLY_OPENS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The derived index of the checkout at `git_root` as it is now (`HEAD` with the working tree laid
/// over it), for a read that writes nothing: the stored index when it is current, else a copy of it
/// brought up to date in memory ([`current_copy`]). A linked worktree with no index of its own
/// starts from the main checkout's, as [`open_fresh`] seeds it.
///
/// `None` when there is no index to start from, or it is too far off to refresh in proportion
/// (another schema or parser version, other rules): the caller reads the documents itself. It never
/// creates `.codescout/`, never takes `.build-lock`, never seeds, and never writes `-shm` when
/// `-wal` is absent.
pub(super) fn open_readonly(git_root: &Path) -> Option<Connection> {
    #[cfg(test)]
    READONLY_OPENS.with(|n| n.set(n.get() + 1));
    if !super::guard::opted_in(git_root).unwrap_or(false) {
        return None;
    }
    let root = std::fs::canonicalize(git_root).ok()?;
    let repo = open_checkout(&root).ok()?;
    let head = head_commit(&repo).ok()?;
    let own = derived_catalog_in(&root);
    let source = if own.symlink_metadata().is_ok() {
        let conn = open_sqlite_readonly_no_sidefiles(&own)?;
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .ok()?;
        if version != schema::SCHEMA_VERSION {
            return None;
        }
        if is_current(&conn, &repo, &head, &root).unwrap_or(false) {
            return Some(conn);
        }
        own
    } else {
        main_catalog(&repo, &root, derived_catalog_in)?
    };
    current_copy(&source, &repo, &head, &root)
        .inspect_err(|e| tracing::debug!("derived index not refreshed in memory: {e:#}"))
        .ok()
        .flatten()
}

/// [`open_fresh`] with the seeding of a new linked worktree's index switched on or off: a test
/// builds the oracle of a worktree with it off.
#[cfg(test)]
pub(super) fn open_fresh_with(git_root: &Path, seeding: bool) -> anyhow::Result<Fresh> {
    open_fresh_body(git_root, seeding)
}

/// The body of [`open_fresh`]; `seeding` is true in production.
fn open_fresh_body(git_root: &Path, seeding: bool) -> anyhow::Result<Fresh> {
    let root = std::fs::canonicalize(git_root)
        .map_err(|_| LibrarianRecoverableError::new(NOT_A_CHECKOUT_ROOT))?;
    let repo = open_checkout(&root)?;
    let head = head_commit(&repo)?;
    refuse_unsafe_catalog_path(&repo, &root)
        .and_then(|()| refuse_unless_ignored(&repo))
        .map_err(|e| LibrarianRecoverableError::new(format!("{GUARD_PREFIX}{e}")))?;
    let seed_started = std::time::Instant::now();
    let seeded = seeding.then(|| seed_from_main(&repo, &root, derived_catalog_in));
    let seed_ms = seed_started.elapsed().as_millis() as u64;
    // A seed that was not taken is logged now, before an error below could return (E4b1-R10).
    if matches!(
        seeded,
        Some(Seeded::NoSource | Seeded::SourceUnusable(_) | Seeded::Failed(_))
    ) {
        tracing::info!(seed_ms, ?seeded, "derived index not seeded");
    }
    let mut conn = schema::open(&derived_catalog_in(&root)).map_err(|e| {
        LibrarianRecoverableError::new(format!("{OPEN_PREFIX}{}", open_refusal(&e)))
    })?;
    let mut current = pin_current(&conn, &repo, &head, &root)?;
    // An index that is not current is built by one process at a time: the others wait here, then
    // find it built (`build_lock`). The look after the lock is the one that matters: a process that
    // waited usually finds the index current.
    let _build_lock = if current {
        None
    } else {
        let lock = build_lock::acquire(&repo, &root, build_lock::BUILD_LOCK_WAIT);
        current = pin_current(&conn, &repo, &head, &root)?;
        lock
    };
    let refresh = if current {
        if seeded == Some(Seeded::Seeded) {
            tracing::info!(seed_ms, "derived index current after seeding");
        }
        Refresh::Current
    } else {
        let started = std::time::Instant::now();
        let report = refresh_at(&mut conn, &repo, &head, &root)?;
        let refresh = Refresh::Updated {
            history: report.history,
            work: report.work,
        };
        tracing::info!(
            refresh_ms = started.elapsed().as_millis() as u64,
            seed_ms,
            seeded = seeded == Some(Seeded::Seeded),
            ?refresh,
            "derived index refreshed"
        );
        // The state just written, or a newer one of another process that built without the lock.
        pin(&conn)?;
        refresh
    };
    Ok(Fresh {
        conn,
        root,
        refresh,
    })
}

/// The repository whose working directory is `root` (canonical), or the refusal of any other
/// path: one inside a checkout but not its root, a bare repository, a directory with no
/// repository. The repository is opened at `root` itself, never searched for upward.
pub(super) fn open_checkout(root: &Path) -> anyhow::Result<git2::Repository> {
    let repo = match git2::Repository::open(root) {
        Ok(repo) => repo,
        Err(e) if e.code() == git2::ErrorCode::NotFound => {
            return Err(LibrarianRecoverableError::new(NOT_A_CHECKOUT_ROOT))
        }
        Err(e) => return Err(e).context("opening the git repository of this checkout"),
    };
    let is_root = repo
        .workdir()
        .and_then(|workdir| std::fs::canonicalize(workdir).ok())
        .is_some_and(|workdir| workdir == root);
    if !is_root {
        return Err(LibrarianRecoverableError::new(NOT_A_CHECKOUT_ROOT));
    }
    Ok(repo)
}

/// `HEAD`'s commit, or the refusal of an unborn `HEAD`.
fn head_commit(repo: &git2::Repository) -> anyhow::Result<git2::Commit<'_>> {
    match repo.head() {
        Ok(head) => head.peel_to_commit().context("resolving HEAD to a commit"),
        Err(e) if e.code() == git2::ErrorCode::UnbornBranch => {
            Err(LibrarianRecoverableError::new(NO_COMMIT))
        }
        Err(e) => Err(e).context("reading HEAD"),
    }
}

/// Whether the index holds `head` at `root` with this build's parse version and the working
/// tree's layer. The rows are read in one read transaction, so the checks see one snapshot; the
/// transaction writes nothing and is rolled back when it is dropped.
fn is_current(
    conn: &Connection,
    repo: &git2::Repository,
    head: &git2::Commit,
    root: &Path,
) -> anyhow::Result<bool> {
    let tx = conn.unchecked_transaction()?;
    holds_current(&tx, repo, head, root)
}

/// [`is_current`], and when it is, `conn` stays in the read transaction of the check: what the
/// caller reads is the state that was checked.
fn pin_current(
    conn: &Connection,
    repo: &git2::Repository,
    head: &git2::Commit,
    root: &Path,
) -> anyhow::Result<bool> {
    let mut tx = conn.unchecked_transaction()?;
    let current = holds_current(&tx, repo, head, root)?;
    if current {
        tx.set_drop_behavior(DropBehavior::Ignore);
    }
    Ok(current)
}

/// Leave `conn` in a read transaction on the state of now. The transaction begins at its first
/// read, so it makes one.
fn pin(conn: &Connection) -> rusqlite::Result<()> {
    let mut tx = conn.unchecked_transaction()?;
    tx.query_row("SELECT count(*) FROM checkout", [], |_| Ok(()))?;
    tx.set_drop_behavior(DropBehavior::Ignore);
    Ok(())
}

/// The checks of [`is_current`], inside its transaction.
fn holds_current(
    tx: &Connection,
    repo: &git2::Repository,
    head: &git2::Commit,
    root: &Path,
) -> anyhow::Result<bool> {
    let head_sha = head.id().to_string();
    let checkouts: Vec<(String, String)> = tx
        .prepare("SELECT root, commit_sha FROM checkout")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    if checkouts != [(root.to_string_lossy().into_owned(), head_sha.clone())] {
        return Ok(false);
    }
    let history: Vec<(String, String)> = tx
        .prepare("SELECT commit_sha, parser_version FROM history_meta")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    if history != [(head_sha, PARSER_VERSION.to_owned())] {
        return Ok(false);
    }
    layer_matches(tx, repo, head)
}

/// Bring the index to `head` with the working tree laid over it; what the update reported.
///
/// [`update_with_working_tree`] re-reads `HEAD` and refuses a commit that is not it. When the
/// update fails and `HEAD` is no longer `head`, the failure is the recoverable "HEAD moved during
/// the read; retry" (E4a-R20); any other failure passes through unchanged.
fn refresh_at<'a>(
    conn: &mut Connection,
    repo: &'a git2::Repository,
    head: &'a git2::Commit<'a>,
    root: &'a Path,
) -> anyhow::Result<BuildReport> {
    let input = BuildInput::from_commit(repo, head, root)?;
    match update_with_working_tree(conn, &input) {
        Ok(report) => Ok(report),
        Err(_) if head_moved(repo, head) => Err(LibrarianRecoverableError::new(HEAD_MOVED)),
        Err(e) => Err(e),
    }
}

/// True when `HEAD` no longer resolves to `head`, an unreadable `HEAD` included.
fn head_moved(repo: &git2::Repository, head: &git2::Commit) -> bool {
    repo.head()
        .ok()
        .and_then(|r| r.peel_to_commit().ok())
        .is_none_or(|now| now.id() != head.id())
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Barrier};
    use std::time::Duration;

    use rusqlite::Connection;

    use super::*;
    use crate::librarian::derived::build::{
        build_full, BuildInput, FullReason, HistoryWork, PARSER_VERSION,
    };
    use crate::librarian::derived::query::document_at;
    use crate::librarian::derived::scan::open_commit;
    use crate::librarian::derived::schema::{
        self, derived_catalog_in, dump_all, open_in_memory, with_busy_timeout,
    };
    use crate::librarian::derived::testkit::{clone_repo, commit_files_at, git};
    use crate::librarian::derived::worktree::update_with_working_tree;
    use crate::librarian::tools::LibrarianRecoverableError;
    use crate::sqlite_wal::test_support::PATIENT;

    /// The committer time of the origin's first commit; each later one is 100 s after the last.
    const T0: i64 = 1_700_000_000;
    const PREFIX: &str = "the derived index of this checkout cannot be written: ";
    const IGNORE: (&str, &str) = (".gitignore", "/.codescout/derived.db*\n");
    const A_V1: &str = "---\ntitle: First title\n---\n# A\n";
    const A_V2: &str = "---\ntitle: Second title\n---\n# A\n";

    /// Two commits: `docs/a.md` added in the first and retitled in the second.
    fn two_commits() -> Vec<Vec<(&'static str, &'static str)>> {
        vec![
            vec![IGNORE, ("docs/a.md", A_V1), ("docs/b.md", "# B\n")],
            vec![IGNORE, ("docs/a.md", A_V2), ("docs/b.md", "# B\n")],
        ]
    }

    /// A clone (with a working tree) of an origin, both in one temp directory.
    struct Fixture {
        _dir: tempfile::TempDir,
        parent: PathBuf,
        origin: PathBuf,
        /// The clone's canonical root.
        root: PathBuf,
    }

    fn sig_at(secs: i64) -> git2::Signature<'static> {
        git2::Signature::new("Test", "test@example.invalid", &git2::Time::new(secs, 0)).unwrap()
    }

    /// An origin repository whose first-parent line is `commits` (each the whole tree), the
    /// commit `i` at `T0 + 100 * i`, with its `HEAD` branch at the last.
    fn origin_at(dir: &Path, commits: &[Vec<(&str, &str)>]) {
        let repo = git2::Repository::init(dir).unwrap();
        let mut last: Option<git2::Oid> = None;
        for (i, files) in commits.iter().enumerate() {
            let files: Vec<(&str, &[u8])> = files.iter().map(|&(p, t)| (p, t.as_bytes())).collect();
            let sig = sig_at(T0 + 100 * i as i64);
            let parents: Vec<git2::Commit> = last
                .iter()
                .map(|id| repo.find_commit(*id).unwrap())
                .collect();
            let parents: Vec<&git2::Commit> = parents.iter().collect();
            last = Some(commit_files_at(
                &repo, &files, &parents, "fixture", &sig, &sig,
            ));
        }
        let branch = repo
            .find_reference("HEAD")
            .unwrap()
            .symbolic_target()
            .unwrap()
            .to_owned();
        repo.reference(&branch, last.unwrap(), true, "fixture")
            .unwrap();
    }

    /// libgit2 reads the machine's git configuration: no line-ending conversion and no global
    /// ignore file, so what the status and the ignore check see does not depend on the machine.
    fn pin_config(path: &Path) {
        git(path, &["config", "core.autocrlf", "false"]);
        git(path, &["config", "core.excludesFile", "/dev/null"]);
    }

    fn checkout_of(commits: &[Vec<(&str, &str)>]) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let parent = std::fs::canonicalize(dir.path()).unwrap();
        let origin = parent.join("origin-3c1d");
        origin_at(&origin, commits);
        let root = clone_at(&parent, &origin, "clone-alpha");
        Fixture {
            _dir: dir,
            parent,
            origin,
            root,
        }
    }

    /// A full clone of `origin` at `parent/name`, its config pinned; its canonical root.
    fn clone_at(parent: &Path, origin: &Path, name: &str) -> PathBuf {
        let path = parent.join(name);
        clone_repo(origin, &path);
        pin_config(&path);
        std::fs::canonicalize(&path).unwrap()
    }

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn commit_all(root: &Path, message: &str) {
        git(root, &["add", "-A"]);
        git(
            root,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "-q",
                "-m",
                message,
            ],
        );
    }

    fn refresh_of(root: &Path) -> Refresh {
        open_fresh(root).unwrap().refresh
    }

    /// The commit oracle: `build_full` at `HEAD`, reading no working-tree file.
    fn commit_dump(root: &Path) -> std::collections::BTreeMap<String, Vec<Vec<String>>> {
        let repo = git2::Repository::open(root).unwrap();
        let commit = open_commit(&repo, "HEAD").unwrap();
        let input = BuildInput::from_commit(&repo, &commit, root).unwrap();
        let mut conn = open_in_memory().unwrap();
        build_full(&mut conn, &input).unwrap();
        dump_all(&conn)
    }

    /// The layered oracle: one `update_with_working_tree` at `HEAD` into an empty index.
    fn layered_dump(root: &Path) -> std::collections::BTreeMap<String, Vec<Vec<String>>> {
        let repo = git2::Repository::open(root).unwrap();
        let commit = open_commit(&repo, "HEAD").unwrap();
        let input = BuildInput::from_commit(&repo, &commit, root).unwrap();
        let mut conn = open_in_memory().unwrap();
        update_with_working_tree(&mut conn, &input).unwrap();
        dump_all(&conn)
    }

    /// The refusal of `open_fresh(root)`: a recoverable error, as its text.
    fn refusal(root: &Path) -> String {
        let err = match open_fresh(root) {
            Ok(_) => panic!("open_fresh opened {}", root.display()),
            Err(err) => err,
        };
        assert!(
            err.downcast_ref::<LibrarianRecoverableError>().is_some(),
            "not a recoverable error: {err:#}"
        );
        err.to_string()
    }

    /// Whether anything exists at `path`, a link included.
    fn exists(path: &Path) -> bool {
        std::fs::symlink_metadata(path).is_ok()
    }

    /// The index file of the checkout at `root`.
    fn index_file(root: &Path) -> PathBuf {
        root.join(".codescout").join("derived.db")
    }

    // mutation: make `warm` do nothing, or build only when the index is already there.
    #[tokio::test]
    async fn warm_builds_the_index_of_an_opted_in_checkout_so_the_next_open_is_current() {
        let fx = checkout_of(&two_commits());
        assert!(!exists(&index_file(&fx.root)), "the fixture starts cold");
        warm(&fx.root).await;
        assert!(exists(&index_file(&fx.root)), "warm built the index");
        assert_eq!(refresh_of(&fx.root), Refresh::Current);
    }

    // mutation: drop the opt-in check in `warm`.
    #[tokio::test]
    async fn warm_leaves_a_checkout_that_has_not_opted_in_alone() {
        let fx = checkout_of(&[vec![("docs/a.md", A_V1)]]);
        // The catalog path is ignored here, but not by a committed `.gitignore` line, so the
        // checkout has not opted in and `open_fresh` alone would build the index.
        write(&fx.root, ".git/info/exclude", "/.codescout/derived.db*\n");
        warm(&fx.root).await;
        assert!(!exists(&index_file(&fx.root)), "no opt-in, no index");
        assert!(
            !exists(&fx.root.join(".codescout")),
            "and nothing else is created either"
        );
    }

    // mutation: count a missing file, a catalog with no history row, or a catalog of another parse
    // version as built; or let the probe build, or refuse a checkout that has not opted in.
    #[test]
    fn is_built_reads_the_catalog_and_builds_nothing() {
        let fx = checkout_of(&two_commits());
        assert!(!is_built(&fx.root), "no file: cold");
        assert!(!exists(&index_file(&fx.root)), "the probe built nothing");
        open_fresh(&fx.root).unwrap();
        assert!(is_built(&fx.root), "a built index");
        // A commit that leaves the index behind does not make it cold: a refresh brings it forward.
        write(&fx.root, "docs/b.md", A_V1);
        commit_all(&fx.root, "more");
        assert!(is_built(&fx.root), "behind HEAD still counts as built");
        let conn = Connection::open(index_file(&fx.root)).unwrap();
        conn.execute("UPDATE history_meta SET parser_version = 'older'", [])
            .unwrap();
        assert!(
            !is_built(&fx.root),
            "another parse version is rebuilt: cold"
        );
        conn.execute("DELETE FROM history_meta", []).unwrap();
        assert!(!is_built(&fx.root), "a build that never finished: cold");
    }

    // mutation: refuse a checkout that has not opted in; nothing builds it, so nothing waits.
    #[test]
    fn is_built_is_true_where_nothing_would_be_built() {
        let fx = checkout_of(&[vec![("docs/a.md", A_V1)]]);
        write(&fx.root, ".git/info/exclude", "/.codescout/derived.db*\n");
        assert!(is_built(&fx.root), "not opted in");
        assert!(is_built(&fx.root.join("nowhere")), "not a checkout");
    }

    // mutation: let `warm` panic on the refusal of the open, or of the opt-in check.
    #[tokio::test]
    async fn warm_never_fails_on_a_refusal_or_on_a_directory_that_is_no_checkout() {
        let dir = tempfile::tempdir().unwrap();
        let plain = std::fs::canonicalize(dir.path()).unwrap();
        warm(&plain).await;
        warm(&plain.join("no-such-directory")).await;
        assert_eq!(
            std::fs::read_dir(&plain).unwrap().count(),
            0,
            "nothing is created"
        );
        // An opted-in checkout whose index file is not a database: `open_fresh` refuses it.
        let fx = checkout_of(&two_commits());
        write(&fx.root, ".codescout/derived.db", "not a database");
        warm(&fx.root).await;
        assert_eq!(
            std::fs::read_to_string(index_file(&fx.root)).unwrap(),
            "not a database",
            "the refusal is the write's to report; warm leaves the file as it was"
        );
    }

    // mutation: report `Current` without checking, or always rebuild.
    #[test]
    fn a_first_open_builds_and_a_second_is_current() {
        let fx = checkout_of(&two_commits());
        let first = open_fresh(&fx.root).unwrap();
        assert_eq!(
            first.refresh,
            Refresh::Updated {
                history: HistoryWork::Walked,
                work: RefreshWork::Full(FullReason::NoCheckout),
            }
        );
        assert_eq!(first.root, fx.root);
        assert_eq!(dump_all(&first.conn), commit_dump(&fx.root));
        let a = document_at(&first.conn, "docs/a.md").unwrap().unwrap();
        assert_eq!(a.title.as_deref(), Some("Second title"));
        assert_eq!(a.created_at_ms, Some(T0 * 1000));
        assert_eq!(a.updated_at_ms, Some((T0 + 100) * 1000));
        assert!(!a.uncommitted);
        drop(first);
        let second = open_fresh(&fx.root).unwrap();
        assert_eq!(second.refresh, Refresh::Current);
        assert_eq!(dump_all(&second.conn), commit_dump(&fx.root));
    }

    // mutation: leave the `HEAD` comparison out of the currency check.
    #[test]
    fn a_new_commit_is_seen_and_extends_the_history() {
        let fx = checkout_of(&two_commits());
        drop(open_fresh(&fx.root).unwrap());
        write(&fx.root, "docs/b.md", "---\ntitle: New B\n---\n# B\n");
        commit_all(&fx.root, "retitle b");
        let fresh = open_fresh(&fx.root).unwrap();
        assert_eq!(
            fresh.refresh,
            Refresh::Updated {
                history: HistoryWork::Extended { commits: 1 },
                work: RefreshWork::Incremental { reread: 1 },
            }
        );
        let b = document_at(&fresh.conn, "docs/b.md").unwrap().unwrap();
        assert_eq!(b.title.as_deref(), Some("New B"));
        assert!(!b.uncommitted);
        assert_eq!(dump_all(&fresh.conn), commit_dump(&fx.root));
        drop(fresh);
        assert_eq!(refresh_of(&fx.root), Refresh::Current);
    }

    // mutation: `layer_matches` returns true.
    #[test]
    fn a_working_tree_edit_is_seen_without_a_commit() {
        let fx = checkout_of(&two_commits());
        drop(open_fresh(&fx.root).unwrap());
        write(
            &fx.root,
            "docs/a.md",
            "---\ntitle: Edited title\n---\n# A\n",
        );
        let fresh = open_fresh(&fx.root).unwrap();
        assert_eq!(
            fresh.refresh,
            Refresh::Updated {
                history: HistoryWork::Reused,
                work: RefreshWork::Incremental { reread: 1 },
            }
        );
        let a = document_at(&fresh.conn, "docs/a.md").unwrap().unwrap();
        assert_eq!(a.title.as_deref(), Some("Edited title"));
        assert!(a.uncommitted);
        assert_eq!(a.updated_at_ms, Some((T0 + 100) * 1000));
        drop(fresh);
        assert_eq!(refresh_of(&fx.root), Refresh::Current);

        write(&fx.root, "docs/a.md", A_V2);
        let fresh = open_fresh(&fx.root).unwrap();
        assert!(matches!(fresh.refresh, Refresh::Updated { .. }));
        let a = document_at(&fresh.conn, "docs/a.md").unwrap().unwrap();
        assert_eq!(a.title.as_deref(), Some("Second title"));
        assert!(!a.uncommitted);
        assert_eq!(dump_all(&fresh.conn), commit_dump(&fx.root));
        drop(fresh);
        assert_eq!(refresh_of(&fx.root), Refresh::Current);
    }

    fn text(conn: &Connection, sql: &str) -> String {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    fn title(conn: &Connection) -> String {
        text(
            conn,
            "SELECT title FROM document WHERE rel_path = 'docs/a.md'",
        )
    }

    fn cited(conn: &Connection) -> String {
        text(
            conn,
            "SELECT target_key FROM edge WHERE src_rel_path = 'docs/a.md'",
        )
    }

    /// `docs/a.md` with the title and the citation of state `n`, uncommitted.
    fn write_state(root: &Path, n: usize) {
        let text = format!("---\ntitle: Title {n}\n---\n# A\n\nSee [[b{n}]].\n");
        write(root, "docs/a.md", &text);
    }

    /// A reader asks several questions of one [`Fresh`]. A refresh by another process between two of
    /// them must not show: the new citation beside the old title is a state that never was.
    #[test]
    fn a_fresh_index_answers_from_one_state_while_another_process_refreshes_it() {
        for was_current in [true, false] {
            let fx = checkout_of(&two_commits());
            write_state(&fx.root, 0);
            if was_current {
                drop(open_fresh(&fx.root).unwrap());
            }
            let fresh = open_fresh(&fx.root).unwrap();
            assert_eq!(fresh.refresh == Refresh::Current, was_current);
            assert_eq!(title(&fresh.conn), "Title 0");
            write_state(&fx.root, 1);
            // The refresh is not held back by the reader: it returns with the new state.
            let other = open_fresh(&fx.root).unwrap();
            assert_ne!(other.refresh, Refresh::Current);
            assert_eq!(cited(&other.conn), "b1");
            assert_eq!(cited(&fresh.conn), "b0", "was current: {was_current}");
            drop(fresh);
            assert_eq!(title(&open_fresh(&fx.root).unwrap().conn), "Title 1");
        }
    }

    /// The state is the one that was checked, so it is taken before [`open_fresh`] returns and not at
    /// the caller's first query.
    #[test]
    fn a_fresh_index_holds_its_state_from_before_the_first_query() {
        for was_current in [true, false] {
            let fx = checkout_of(&two_commits());
            write_state(&fx.root, 0);
            if was_current {
                drop(open_fresh(&fx.root).unwrap());
            }
            let fresh = open_fresh(&fx.root).unwrap();
            write_state(&fx.root, 1);
            drop(open_fresh(&fx.root).unwrap());
            assert_eq!(title(&fresh.conn), "Title 0", "was current: {was_current}");
        }
    }

    // mutation: leave untracked files out of the layer comparison.
    #[test]
    fn an_untracked_markdown_file_is_a_document() {
        let fx = checkout_of(&two_commits());
        drop(open_fresh(&fx.root).unwrap());
        write(&fx.root, "docs/new.md", "# New\n");
        let fresh = open_fresh(&fx.root).unwrap();
        assert!(matches!(fresh.refresh, Refresh::Updated { .. }));
        let new = document_at(&fresh.conn, "docs/new.md").unwrap().unwrap();
        assert!(new.uncommitted);
        assert_eq!(new.created_at_ms, None);
        assert_eq!(new.updated_at_ms, None);
        assert_eq!(dump_all(&fresh.conn), layered_dump(&fx.root));
        drop(fresh);
        assert_eq!(refresh_of(&fx.root), Refresh::Current);
    }

    // mutation: leave the root comparison out of the currency check.
    #[test]
    fn a_copied_index_from_another_checkout_is_rebuilt() {
        let fx = checkout_of(&two_commits());
        drop(open_fresh(&fx.root).unwrap());
        // The last connection closed, so SQLite has folded the WAL into the file.
        assert!(!exists(&fx.root.join(".codescout/derived.db-wal")));
        let beta = clone_at(&fx.parent, &fx.origin, "clone-beta");
        std::fs::create_dir_all(beta.join(".codescout")).unwrap();
        std::fs::copy(derived_catalog_in(&fx.root), derived_catalog_in(&beta)).unwrap();
        let fresh = open_fresh(&beta).unwrap();
        assert!(matches!(fresh.refresh, Refresh::Updated { .. }));
        let root: String = fresh
            .conn
            .query_row("SELECT root FROM checkout", [], |r| r.get(0))
            .unwrap();
        assert_eq!(root, beta.to_string_lossy());
        assert_eq!(dump_all(&fresh.conn), commit_dump(&beta));
        drop(fresh);
        assert_eq!(refresh_of(&beta), Refresh::Current);
    }

    // mutation: leave the parser version out of the currency check.
    #[test]
    fn an_index_from_another_parser_version_is_rebuilt() {
        let fx = checkout_of(&two_commits());
        drop(open_fresh(&fx.root).unwrap());
        // Not through the `Fresh`: what is written on its connection is rolled back.
        Connection::open(index_file(&fx.root))
            .unwrap()
            .execute("UPDATE history_meta SET parser_version = 'older'", [])
            .unwrap();
        let fresh = open_fresh(&fx.root).unwrap();
        assert!(matches!(fresh.refresh, Refresh::Updated { .. }));
        let version: String = fresh
            .conn
            .query_row("SELECT parser_version FROM history_meta", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, PARSER_VERSION);
        drop(fresh);
        assert_eq!(refresh_of(&fx.root), Refresh::Current);
    }

    // mutation: run the guard after `schema::open`, or drop the prefix.
    #[cfg(unix)]
    #[test]
    fn a_linked_or_tracked_catalog_path_is_refused_and_nothing_is_written() {
        // A link at the catalog path, to a file outside the checkout.
        let fx = checkout_of(&two_commits());
        std::fs::create_dir_all(fx.root.join(".codescout")).unwrap();
        let outside = fx.parent.join("outside.db");
        std::fs::write(&outside, b"precious bytes").unwrap();
        std::os::unix::fs::symlink(&outside, derived_catalog_in(&fx.root)).unwrap();
        let message = refusal(&fx.root);
        assert!(message.starts_with(PREFIX), "{message}");
        assert!(message.contains("is a link"), "{message}");
        assert_eq!(std::fs::read(&outside).unwrap(), b"precious bytes");
        assert!(!exists(&fx.root.join(".codescout/derived.db-wal")));
        assert!(!exists(&fx.parent.join("outside.db-wal")));

        // A tracked catalog path: the committed file is left as it is.
        let tracked = vec![vec![
            IGNORE,
            ("docs/a.md", A_V1),
            (".codescout/derived.db", "committed bytes"),
        ]];
        let fx = checkout_of(&tracked);
        let message = refusal(&fx.root);
        assert!(message.starts_with(PREFIX), "{message}");
        assert!(message.contains("tracked by git"), "{message}");
        assert_eq!(
            std::fs::read(derived_catalog_in(&fx.root)).unwrap(),
            b"committed bytes"
        );
        assert!(!exists(&fx.root.join(".codescout/derived.db-wal")));
    }

    // mutation: skip `refuse_unless_ignored`.
    #[test]
    fn an_unignored_catalog_path_is_refused() {
        let fx = checkout_of(&[vec![("docs/a.md", A_V1)]]);
        let message = refusal(&fx.root);
        assert!(message.starts_with(PREFIX), "{message}");
        assert!(message.contains("does not ignore"), "{message}");
        assert!(!exists(&derived_catalog_in(&fx.root)));
    }

    // mutation: let an unborn `HEAD` through as an anyhow error.
    #[test]
    fn a_checkout_with_no_commit_is_refused_with_a_remedy() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        git(&root, &["init", "-q"]);
        write(&root, ".gitignore", IGNORE.1);
        assert_eq!(
            refusal(&root),
            "this checkout has no commit yet, so it has no committed documents; commit once, \
             then retry"
        );
        assert!(!exists(&root.join(".codescout")));
    }

    // mutation: open with `Repository::discover`, or accept a directory below the root.
    #[test]
    fn a_directory_that_is_not_a_checkout_root_is_refused() {
        let fx = checkout_of(&two_commits());
        let message = refusal(&fx.root.join("docs"));
        assert!(
            message.contains("not the root of a git working tree"),
            "{message}"
        );
        let plain = tempfile::tempdir().unwrap();
        let message = refusal(plain.path());
        assert!(
            message.contains("not the root of a git working tree"),
            "{message}"
        );
        assert!(!exists(&fx.root.join("docs/.codescout")));
        assert!(!exists(&derived_catalog_in(&fx.root)));
    }

    // mutation: pass a raw error through when HEAD moved.
    #[test]
    fn a_head_that_moves_during_the_read_is_a_recoverable_retry() {
        let fx = checkout_of(&two_commits());
        let repo = git2::Repository::open(&fx.root).unwrap();
        let read = repo.head().unwrap().peel_to_commit().unwrap();
        write(&fx.root, "docs/b.md", "# B moved\n");
        commit_all(&fx.root, "move HEAD");
        let mut conn = schema::open(&derived_catalog_in(&fx.root)).unwrap();
        let err = refresh_at(&mut conn, &repo, &read, &fx.root).unwrap_err();
        assert!(
            err.downcast_ref::<LibrarianRecoverableError>().is_some(),
            "not a recoverable error: {err:#}"
        );
        assert_eq!(err.to_string(), "HEAD moved during the read; retry");
    }

    /// The refusal of `open_fresh(root)` when the file at the catalog path is refused by
    /// `schema::open`: recoverable, prefixed, naming the relative path and no absolute one.
    fn open_refusal_of(fx: &Fixture) -> String {
        let message = refusal(&fx.root);
        assert!(message.starts_with(OPEN_PREFIX), "{message}");
        assert!(
            !message.contains(&*fx.parent.to_string_lossy()),
            "the refusal names an absolute path: {message}"
        );
        message
    }

    const OPEN_PREFIX: &str = "the derived index of this checkout cannot be opened: ";

    // mutation: pass the `schema::open` error through, or drop the prefix.
    #[test]
    fn a_file_that_is_not_a_database_is_refused_and_names_no_path() {
        let fx = checkout_of(&two_commits());
        let path = derived_catalog_in(&fx.root);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let bytes = vec![b'x'; 4096];
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(
            open_refusal_of(&fx),
            format!(
                "{OPEN_PREFIX}.codescout/derived.db is not a derived index: it is not a database, \
                 or it holds another database's tables. Move it away, then run this again"
            )
        );
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }

    // mutation: pass the `schema::open` error through for a foreign database.
    #[test]
    fn another_programs_database_is_refused_and_names_no_path() {
        let fx = checkout_of(&two_commits());
        let path = derived_catalog_in(&fx.root);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        Connection::open(&path)
            .unwrap()
            .execute_batch("CREATE TABLE artifact (id TEXT);")
            .unwrap();
        assert_eq!(
            open_refusal_of(&fx),
            format!(
                "{OPEN_PREFIX}.codescout/derived.db is not a derived index: it is not a database, \
                 or it holds another database's tables. Move it away, then run this again"
            )
        );
    }

    // mutation: pass the `schema::open` error through for a newer schema.
    #[test]
    fn a_catalog_from_a_newer_schema_is_refused_and_names_no_path() {
        let fx = checkout_of(&two_commits());
        let path = derived_catalog_in(&fx.root);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", schema::SCHEMA_VERSION + 1)
            .unwrap();
        assert_eq!(
            open_refusal_of(&fx),
            format!(
                "{OPEN_PREFIX}.codescout/derived.db was made by a newer codescout than this one"
            )
        );
        let version: i64 = Connection::open(&path)
            .unwrap()
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, schema::SCHEMA_VERSION + 1, "the file was changed");
    }

    // mutation: pass the `schema::open` error through when the file cannot be created.
    #[cfg(unix)]
    #[test]
    fn a_catalog_that_cannot_be_created_is_refused_and_names_no_path() {
        use std::os::unix::fs::PermissionsExt;
        struct Restore(PathBuf);
        impl Drop for Restore {
            fn drop(&mut self) {
                let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
            }
        }
        let fx = checkout_of(&two_commits());
        let dir = fx.root.join(".codescout");
        std::fs::create_dir_all(&dir).unwrap();
        let _restore = Restore(dir.clone());
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let probe = dir.join("probe");
        if std::fs::write(&probe, b"").is_ok() {
            // Permissions are not enforced (a root user): nothing to test here.
            let _ = std::fs::remove_file(&probe);
            return;
        }
        assert_eq!(
            open_refusal_of(&fx),
            format!(
                "{OPEN_PREFIX}.codescout/derived.db cannot be created or opened: check that this \
                 checkout's .codescout directory is writable"
            )
        );
    }

    /// Two `open_fresh` calls of `root` at once. A third connection holds the write lock
    /// (`BEGIN IMMEDIATE`) while both threads start; it is released only once both have been
    /// running for a while and neither has finished, so both reach the lock while it is held.
    fn race(root: &Path) -> Vec<Refresh> {
        let path = derived_catalog_in(root);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let holder = Connection::open(&path).unwrap();
        holder.execute_batch("BEGIN IMMEDIATE").unwrap();
        let barrier = Arc::new(Barrier::new(3));
        let readers: Vec<_> = (0..2)
            .map(|_| {
                let barrier = Arc::clone(&barrier);
                let root = root.to_path_buf();
                std::thread::spawn(move || {
                    barrier.wait();
                    with_busy_timeout(PATIENT.as_millis() as i64, || open_fresh(&root))
                        .map(|fresh| fresh.refresh)
                })
            })
            .collect();
        barrier.wait();
        std::thread::sleep(Duration::from_millis(500));
        assert!(
            readers.iter().all(|r| !r.is_finished()),
            "a reader finished while another connection held the write lock"
        );
        holder.execute_batch("ROLLBACK").unwrap();
        drop(holder);
        readers
            .into_iter()
            .map(|r| r.join().unwrap().expect("a reader failed"))
            .collect()
    }

    // mutation: drop the busy timeout, or open the index without the schema's immediate check.
    #[test]
    fn two_readers_refreshing_at_once_both_succeed() {
        // From an absent index: both readers wait on the schema's immediate transaction, and the
        // file is switched to WAL while the other reader is open. The second to get the lock may
        // find the index already built by the first (`Current`); one of them built it.
        let fx = checkout_of(&two_commits());
        assert!(!exists(&derived_catalog_in(&fx.root)));
        let refreshes = race(&fx.root);
        assert!(
            refreshes
                .iter()
                .any(|r| matches!(r, Refresh::Updated { .. })),
            "{refreshes:?}"
        );
        let fresh = open_fresh(&fx.root).unwrap();
        assert_eq!(fresh.refresh, Refresh::Current);
        assert_eq!(dump_all(&fresh.conn), layered_dump(&fx.root));
        drop(fresh);

        // From a built index: a working-tree edit makes the index stale, and both readers check
        // it while the write lock is held (a read does not wait on it in WAL). Usually both
        // update, but under load one reader can commit its update before the other reads, and
        // the second then finds the index `Current`. So: at least one updated, neither finished
        // while the lock was held (`race`), and the index after both is the layered oracle's.
        write(&fx.root, "docs/a.md", "---\ntitle: Raced title\n---\n# A\n");
        let refreshes = race(&fx.root);
        assert!(
            refreshes
                .iter()
                .any(|r| matches!(r, Refresh::Updated { .. })),
            "{refreshes:?}"
        );
        let fresh = open_fresh(&fx.root).unwrap();
        assert_eq!(fresh.refresh, Refresh::Current);
        assert_eq!(dump_all(&fresh.conn), layered_dump(&fx.root));
        let a = document_at(&fresh.conn, "docs/a.md").unwrap().unwrap();
        assert_eq!(a.title.as_deref(), Some("Raced title"));
    }

    /// Cold opens of one checkout that start together build its index once: the open that takes
    /// the build lock builds, and the others wait for it and find the index current. Without the
    /// lock each builds the whole index and waits for the one write lock, and from five processes
    /// one can be passed over until its busy timeout ends and fail with `database is locked`
    /// (docs/boxes/quality/bugs/2026-12-01-concurrent-cold-codescout-doc-processes-on-one-opted-in.md).
    // mutation: take no build lock; look again for a current index before the lock, not after it;
    // look with `is_current` after the lock.
    #[test]
    fn concurrent_cold_opens_build_the_index_once() {
        const OPENS: usize = 6;
        let fx = checkout_of(&two_commits());
        assert!(!exists(&derived_catalog_in(&fx.root)));
        let barrier = Arc::new(Barrier::new(OPENS));
        let opens: Vec<_> = (0..OPENS)
            .map(|_| {
                let barrier = Arc::clone(&barrier);
                let root = fx.root.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    with_busy_timeout(PATIENT.as_millis() as i64, || open_fresh(&root)).map(
                        |fresh| {
                            // An open that waited for the lock holds its state as the others do.
                            assert!(!fresh.conn.is_autocommit(), "{:?}", fresh.refresh);
                            fresh.refresh
                        },
                    )
                })
            })
            .collect();
        let refreshes: Vec<Refresh> = opens
            .into_iter()
            .map(|open| open.join().unwrap().expect("an open failed"))
            .collect();

        let built = refreshes
            .iter()
            .filter(|r| matches!(r, Refresh::Updated { .. }))
            .count();
        assert_eq!(
            built, 1,
            "one open builds, the others find it: {refreshes:?}"
        );
    }

    // mutation: take `created_at` from the graft's `added` row.
    #[test]
    fn created_at_is_null_in_a_bounded_history_without_an_added_row() {
        let fx = checkout_of(&two_commits());
        let shallow = fx.parent.join("clone-shallow");
        let url = format!("file://{}", fx.origin.display());
        git(
            &fx.parent,
            &[
                "clone",
                "--quiet",
                "--depth",
                "1",
                &url,
                shallow.to_str().unwrap(),
            ],
        );
        pin_config(&shallow);
        let shallow = std::fs::canonicalize(&shallow).unwrap();
        let fresh = open_fresh(&shallow).unwrap();
        let bounded: i64 = fresh
            .conn
            .query_row("SELECT shallow FROM history_meta", [], |r| r.get(0))
            .unwrap();
        assert_eq!(bounded, 1, "the clone's history is not bounded");
        let a = document_at(&fresh.conn, "docs/a.md").unwrap().unwrap();
        assert_eq!(a.created_at_ms, None);
        assert_eq!(a.updated_at_ms, Some((T0 + 100) * 1000));

        // The full clone of the same origin knows when `docs/a.md` was created.
        let full = open_fresh(&fx.root).unwrap();
        let a = document_at(&full.conn, "docs/a.md").unwrap().unwrap();
        assert_eq!(a.created_at_ms, Some(T0 * 1000));
    }

    /// The timings of the refresh paths on a real repository (E4a Task 7, E4b-1 Task 8; the
    /// thresholds are E4b1-R12): (a) the cold build, (b) a current index, (c) one new commit, (d)
    /// one working-tree edit, (e) a linked worktree at `HEAD` seeded from the clone's index (the
    /// seed copy timed alone, then the refresh after it), (f) a linked worktree at `HEAD~1` with
    /// no seed, (g) one at `HEAD~1` seeded. By hand, in a release build:
    /// `CODESCOUT_MEASURE_REPO=<scratch clone> cargo test --release --lib measure_refresh_timings
    /// -- --ignored --nocapture`. The clone must be a fresh scratch clone (no
    /// `.codescout/derived.db` yet, so the first open builds) and must carry the committed ignore
    /// line `/.codescout/derived.db*`. The test writes into it (one commit and one edit of an
    /// existing `.md` file), adds linked worktrees beside it (`<clone>-wt-<name>`, which the caller
    /// removes with the clone), and refuses a path that holds this crate.
    #[test]
    #[ignore = "measurement: needs CODESCOUT_MEASURE_REPO, a scratch clone it may write to"]
    fn measure_refresh_timings() {
        let Some(path) = std::env::var_os("CODESCOUT_MEASURE_REPO") else {
            println!("CODESCOUT_MEASURE_REPO is not set: nothing measured");
            return;
        };
        let root = std::fs::canonicalize(&path).unwrap();
        let this_crate = std::fs::canonicalize(env!("CARGO_MANIFEST_DIR")).unwrap();
        if this_crate.starts_with(&root) {
            println!("CODESCOUT_MEASURE_REPO holds this crate: refusing to write into it");
            return;
        }
        // Process CPU time (user + system) in ms, from `/proc/self/stat` (Linux; None elsewhere):
        // a cpu time well above the wall time shows the history walk ran on several threads. The
        // stat fields are clock ticks, taken as 100 a second (`sysconf(_SC_CLK_TCK)`, 100 on Linux).
        let cpu_ms = || -> Option<u64> {
            let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
            let after_comm = stat.rsplit_once(')')?.1;
            let mut fields = after_comm.split_whitespace();
            let utime: u64 = fields.nth(11)?.parse().ok()?;
            let stime: u64 = fields.next()?.parse().ok()?;
            Some((utime + stime) * 10)
        };
        let timed = |label: &str,
                     at: &Path,
                     limit: Option<Duration>,
                     open: &dyn Fn(&Path) -> anyhow::Result<Fresh>|
         -> Refresh {
            let cpu_before = cpu_ms();
            let start = std::time::Instant::now();
            let fresh = open(at).unwrap();
            let elapsed = start.elapsed();
            let cpu = cpu_before.zip(cpu_ms()).map(|(a, b)| b.saturating_sub(a));
            assert_eq!(fresh.root, at, "open_fresh read another root");
            let verdict = match limit {
                None => "reported only".to_owned(),
                Some(limit) if elapsed < limit => format!("under {limit:?}"),
                Some(limit) => format!("MISSED {limit:?}"),
            };
            println!(
                "{label}: {elapsed:?} (cpu {cpu:?} ms) {:?} ({verdict})",
                fresh.refresh
            );
            fresh.refresh
        };
        // What a case's label says it did: a seeded or proportional case must not have fallen back
        // to a full build (which would still print "under 8s"), a no-seed case must have built.
        let expect_incremental = |label: &str, refresh: &Refresh| {
            assert!(
                matches!(
                    refresh,
                    Refresh::Updated {
                        work: RefreshWork::Incremental { .. },
                        ..
                    }
                ),
                "{label}: expected an incremental refresh, got {refresh:?}"
            );
        };
        let expect_full = |label: &str, refresh: &Refresh| {
            assert!(
                matches!(
                    refresh,
                    Refresh::Updated {
                        work: RefreshWork::Full(_),
                        ..
                    }
                ),
                "{label}: expected a full build, got {refresh:?}"
            );
        };
        let tracked = git(&root, &["ls-files", "--", "*.md"]);
        let doc = tracked
            .lines()
            .find(|l| *l == "README.md")
            .or_else(|| tracked.lines().next())
            .expect("the clone tracks no .md file")
            .to_owned();
        let append = |line: &str| {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .open(root.join(&doc))
                .unwrap();
            writeln!(f, "{line}").unwrap();
        };
        // A linked worktree of the clone at `rev`, in a sibling directory of the clone (so the
        // clone's own scan never sees it), detached.
        let add_worktree = |name: &str, rev: &str| -> PathBuf {
            let mut dir = root.as_os_str().to_owned();
            dir.push(format!("-wt-{name}"));
            let dir = PathBuf::from(dir);
            git(
                &root,
                &[
                    "worktree",
                    "add",
                    "--quiet",
                    "--detach",
                    dir.to_str().unwrap(),
                    rev,
                ],
            );
            std::fs::canonicalize(&dir).unwrap()
        };
        // The seed copy alone: what `open_fresh` does first in a linked worktree with no index.
        let seed_alone = |label: &str, wt: &Path| -> Seeded {
            let repo = git2::Repository::open(wt).unwrap();
            let start = std::time::Instant::now();
            let seeded = seed_from_main(&repo, wt, derived_catalog_in);
            println!("{label}: seed copy {:?} {seeded:?}", start.elapsed());
            seeded
        };
        let plain: &dyn Fn(&Path) -> anyhow::Result<Fresh> = &|p| open_fresh(p);
        let unseeded: &dyn Fn(&Path) -> anyhow::Result<Fresh> = &|p| open_fresh_with(p, false);
        println!("repository: {} (edited file: {doc})", root.display());

        // Thresholds: E4b1-R12.
        timed(
            "(a) first open_fresh (builds)",
            &root,
            Some(Duration::from_secs(8)),
            plain,
        );
        timed(
            "(b) second open_fresh (current)",
            &root,
            Some(Duration::from_millis(100)),
            plain,
        );
        append("<!-- measured: committed edit -->");
        git(
            &root,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-q",
                "-am",
                "m",
            ],
        );
        timed(
            "(c) after one new commit",
            &root,
            Some(Duration::from_millis(300)),
            plain,
        );
        append("<!-- measured: uncommitted edit -->");
        timed(
            "(d) after one working-tree edit",
            &root,
            Some(Duration::from_millis(300)),
            plain,
        );

        // (e) a linked worktree at HEAD: the seed copy timed alone, then the refresh after it; and
        // a second one through `open_fresh` alone (seed and refresh together), reported only.
        let at_head = add_worktree("e-head", "HEAD");
        assert_eq!(
            seed_alone("(e) linked worktree at HEAD", &at_head),
            Seeded::Seeded
        );
        let label = "(e) refresh after the seed";
        let refresh = timed(label, &at_head, Some(Duration::from_millis(300)), plain);
        expect_incremental(label, &refresh);
        let at_head_whole = add_worktree("e-whole", "HEAD");
        let label = "(e') seed and refresh in one open_fresh";
        let refresh = timed(label, &at_head_whole, None, plain);
        expect_incremental(label, &refresh);

        // (f) a linked worktree at HEAD~1 with no seed; (g) one at HEAD~1 seeded (the seed's history
        // is at a descendant).
        let at_parent = add_worktree("f-parent", "HEAD~1");
        let label = "(f) linked worktree at HEAD~1, no seed";
        let refresh = timed(label, &at_parent, Some(Duration::from_secs(8)), unseeded);
        expect_full(label, &refresh);
        let at_parent_seeded = add_worktree("g-parent", "HEAD~1");
        assert_eq!(
            seed_alone("(g) linked worktree at HEAD~1", &at_parent_seeded),
            Seeded::Seeded
        );
        let label = "(g) refresh after the seed";
        let refresh = timed(
            label,
            &at_parent_seeded,
            Some(Duration::from_secs(8)),
            plain,
        );
        expect_incremental(label, &refresh);
        let at_parent_whole = add_worktree("g-whole", "HEAD~1");
        let label = "(g') seed and refresh in one open_fresh";
        let refresh = timed(label, &at_parent_whole, None, plain);
        expect_incremental(label, &refresh);
    }
    /// The timings of the readers of E4b-2 on a real repository, against the soft time targets of
    /// E4b2-R14
    /// (E4b-2 Task 12): `event_list`, `graph` at depth 3, `state_at` by commit and by timestamp
    /// (at `HEAD`, `HEAD~2000` and a first-parent commit near the root; by commit also at the
    /// commit of a merged side branch, which no first-parent walk meets),
    /// `workspace_state_at` at project scope and over an umbrella of three clones, `find` at scope
    /// `repo` and over that umbrella, each through the tool's real entry point on a current index
    /// (the first call printed apart, then `RUNS` timed calls as min / median / max); and the number
    /// of cold clones (no index yet) whose first open fits in the fan-out budget (half the default
    /// tool timeout) before `find` at scope `umbrella` turns partial (printed, no target). A case
    /// over its target (its first call or its slowest) prints `SOFT MISS` with its median and
    /// target at the end, then `soft misses: N of M`; a miss never fails the test, a wrong answer
    /// does. By hand, in
    /// a release build: `CODESCOUT_MEASURE_REPO=<scratch clone> TMPDIR=/dev/shm cargo test --release
    /// --lib measure_reader_timings -- --ignored --nocapture`.
    ///
    /// The clone must be a fresh scratch clone that carries the committed ignore line
    /// `/.codescout/derived.db*`. The test commits a fixture into it (under `docs/measure-e4b2/` a
    /// document with 50 event sections, one with a chain of intents and verdicts and a citation
    /// tree of depth 3 of 156 documents, and `MEASURE_ENTRIES` entry documents with a `log` under
    /// `docs/trackers/ledgers/measure-entries/`), then merges a side branch that adds one document
    /// (`--no-ff`, on a branch `measure-side`),
    /// clones it beside itself (`<clone>-u1`, `<clone>-u2`, `<clone>-cold-<round>-<i>`, which the
    /// caller removes with the clone), writes `<clone>-workspace.toml` for the umbrella of three, and
    /// refuses a path that holds this crate. `CODESCOUT_MEASURE_COLD_MAX` caps the cold clones of one
    /// round (32; the rounds double from 4 until one turns partial, then bisect).
    #[test]
    #[ignore = "measurement: needs CODESCOUT_MEASURE_REPO, a scratch clone it may write to"]
    fn measure_reader_timings() {
        use crate::config::project::DEFAULT_TOOL_TIMEOUT_SECS;
        use crate::librarian::current_project::CurrentProject;
        use crate::librarian::derived::fanout::fanout_budget;
        use crate::librarian::text::event_text::{render_event_section, EventText};
        use crate::librarian::tools::artifact::Artifact;
        use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};
        use crate::librarian::tools::{
            workspace_state_at, TestToolContextBuilder, Tool, ToolContext,
        };
        use crate::librarian::workspace::{self, Root, Umbrella};
        use serde_json::{json, Value};
        use std::cell::RefCell;

        /// Timed calls per case, after the first.
        const RUNS: usize = 7;
        /// The entry documents with a `log` the fixture adds (the clone holds 29, 22 with a log).
        const MEASURE_ENTRIES: usize = 200;
        /// The first-parent depth of the older cutoff.
        const OLD: &str = "HEAD~2000";
        /// The time of the fixture's first event section, in milliseconds.
        const E0: i64 = 1_794_000_000_000;
        const EVENTS: &str = "docs/measure-e4b2/measure-events-50.md";
        const VERDICTS: &str = "docs/measure-e4b2/measure-verdicts.md";
        const OLD_DOC: &str = "docs/ROADMAP.md";
        /// The document of the merged side branch the fixture adds.
        const SIDE_DOC: &str = "docs/measure-e4b2/measure-side.md";
        /// The first-parent commits from the root searched for the near-root cutoff.
        const NEAR_ROOT: usize = 50;
        const GRAPH_ROOT: &str = "measure-graph";

        let Some(path) = std::env::var_os("CODESCOUT_MEASURE_REPO") else {
            println!("CODESCOUT_MEASURE_REPO is not set: nothing measured");
            return;
        };
        let root = std::fs::canonicalize(&path).unwrap();
        let this_crate = std::fs::canonicalize(env!("CARGO_MANIFEST_DIR")).unwrap();
        if this_crate.starts_with(&root) {
            println!("CODESCOUT_MEASURE_REPO holds this crate: refusing to write into it");
            return;
        }
        let cold_max: usize = std::env::var("CODESCOUT_MEASURE_COLD_MAX")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(32);
        // A path beside the clone (so the clone's own scan never sees it).
        let sibling = |suffix: &str| -> PathBuf {
            let mut dir = root.as_os_str().to_owned();
            dir.push(suffix);
            PathBuf::from(dir)
        };
        let write_at = |at: &Path, rel: &str, text: &str| {
            let file = at.join(rel);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        };
        let commit_all = |at: &Path, message: &str| {
            git(at, &["add", "-A"]);
            git(
                at,
                &[
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "commit",
                    "-q",
                    "-m",
                    message,
                ],
            );
        };
        let clone_of = |dst: &Path| -> PathBuf {
            git(
                root.parent().unwrap(),
                &["clone", "-q", root.to_str().unwrap(), dst.to_str().unwrap()],
            );
            std::fs::canonicalize(dst).unwrap()
        };
        let timed_open = |label: &str, at: &Path| {
            let start = std::time::Instant::now();
            let fresh = open_fresh(at).unwrap();
            println!("{label}: {:?} {:?}", start.elapsed(), fresh.refresh);
            fresh
        };

        // The fixture: 50 event sections; a chain of ten intents, each resolved by a verdict that
        // mutates the first document, the next intent the verdict's child; the entry documents.
        let event = |id: String, kind: &str, at: i64, payload: Value| EventText {
            id,
            kind: kind.to_owned(),
            created_at_ms: E0 + at * 60_000,
            author: Some("measure".to_owned()),
            anchor_commit: None,
            head_commit: None,
            parent: None,
            resolves: None,
            source: None,
            mutates: Vec::new(),
            payload,
        };
        let with_events = |title: &str, body: &str, events: &[EventText]| -> String {
            let mut text = format!(
                "---\nkind: spec\nstatus: active\ntitle: {title}\n---\n# {title}\n\n{body}\n\n\
                 ## Events\n\n"
            );
            for e in events {
                text.push_str(&render_event_section(e));
            }
            text
        };
        let fifty: Vec<EventText> = (0..50)
            .map(|i| {
                let kind = if i % 5 == 0 { "reviewed" } else { "note" };
                event(
                    format!("measure-ev-{i:02}"),
                    kind,
                    i,
                    json!({"text": format!("event {i}")}),
                )
            })
            .collect();
        let mut chain = Vec::new();
        for k in 0..10 {
            let mut intent = event(
                format!("measure-intent-{k}"),
                "intent",
                2 * k,
                json!({"hypothesis": format!("hypothesis {k}")}),
            );
            if k > 0 {
                intent.parent = Some(format!("measure-verdict-{}", k - 1));
            }
            let mut verdict = event(
                format!("measure-verdict-{k}"),
                "verdict",
                2 * k + 1,
                json!({"outcome": "held"}),
            );
            verdict.parent = Some(intent.id.clone());
            verdict.resolves = Some(intent.id.clone());
            verdict.mutates = vec!["[[measure-events-50]]".to_owned()];
            chain.push(intent);
            chain.push(verdict);
        }
        write_at(
            &root,
            EVENTS,
            &with_events("Measure events 50", "Fifty event sections.", &fifty),
        );
        write_at(
            &root,
            VERDICTS,
            &with_events(
                "Measure verdicts",
                "**Rests on:** [[measure-events-50]]",
                &chain,
            ),
        );
        for i in 0..MEASURE_ENTRIES {
            write_at(
                &root,
                &format!(
                    "docs/trackers/ledgers/measure-entries/2026-11-01-measure-entry-{i:03}.md"
                ),
                &format!(
                    "---\nkind: entry\nstatus: fixed\ntitle: Measure entry {i}\nclosed: 2026-11-03\n\
                     created: 2026-11-01\nentry_kind: bug\nlog:\n\
                     - '2026-11-01 open created measure'\n- '2026-11-02 open -> known measure'\n\
                     - '2026-11-03 known -> fixed measure'\nseverity: low\n\
                     status_since: 2026-11-03\n---\n\nEntry {i} of the measurement fixture.\n"
                ),
            );
        }
        // A citation tree of depth 3 (fan-out 5, 156 documents): this repository's own documents
        // hold few resolved citations, so its densest one reaches little at depth 3.
        let mut tree = vec![(GRAPH_ROOT.to_owned(), 0usize)];
        while let Some((name, depth)) = tree.pop() {
            let children: Vec<String> = if depth == 3 {
                Vec::new()
            } else {
                (0..5).map(|i| format!("{name}-{i}")).collect()
            };
            let cites: Vec<String> = children.iter().map(|c| format!("[[{c}]]")).collect();
            write_at(
                &root,
                &format!("docs/measure-e4b2/graph/{name}.md"),
                &format!(
                    "---\nkind: spec\nstatus: active\ntitle: {name}\n---\n# {name}\n\n\
                     **Rests on:** {}\n",
                    cites.join(", ")
                ),
            );
            tree.extend(children.into_iter().map(|c| (c, depth + 1)));
        }
        commit_all(&root, "measure fixture");
        // A merged side branch: one commit off the first-parent line, its document merged.
        let branch = git(&root, &["rev-parse", "--abbrev-ref", "HEAD"])
            .trim()
            .to_owned();
        git(&root, &["checkout", "-q", "-b", "measure-side"]);
        write_at(
            &root,
            SIDE_DOC,
            "---\nkind: spec\nstatus: active\ntitle: Measure side\n---\n# Measure side\n\n\
             A document of a merged side branch.\n",
        );
        commit_all(&root, "measure side branch");
        git(&root, &["checkout", "-q", &branch]);
        git(
            &root,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "merge",
                "-q",
                "--no-ff",
                "-m",
                "merge the measure side branch",
                "measure-side",
            ],
        );
        println!("repository: {}", root.display());

        // The clone's index, built and then current; the shape of what it holds.
        timed_open(
            "first open_fresh of the clone (builds; reported only)",
            &root,
        );
        let fresh = timed_open("second open_fresh (current; reported only)", &root);
        let count = |sql: &str| -> i64 { fresh.conn.query_row(sql, [], |r| r.get(0)).unwrap() };
        println!(
            "index: {} documents, {} entry documents, {} events, {} resolved edges",
            count("SELECT COUNT(*) FROM document"),
            count("SELECT COUNT(*) FROM entry_doc"),
            count("SELECT COUNT(*) FROM event"),
            count("SELECT COUNT(*) FROM edge WHERE dst_key IS NOT NULL"),
        );
        // A graph's start: the repository's own document with the most resolved citations.
        let hub: String = fresh
            .conn
            .query_row(
                "SELECT src_rel_path FROM edge WHERE dst_key IS NOT NULL \
                 AND src_rel_path NOT LIKE 'docs/measure-e4b2/%' \
                 GROUP BY src_rel_path ORDER BY COUNT(*) DESC, src_rel_path LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        drop(fresh);

        // The umbrella of three: the clone and two clones of it, each with its own repo name, in
        // a constructed `workspace.toml`, all current.
        let mut members = vec![root.clone()];
        for name in ["u1", "u2"] {
            let member = clone_of(&sibling(&format!("-{name}")));
            write_at(
                &member,
                ".codescout/repo.toml",
                &format!("name = \"codescout-{name}\"\n"),
            );
            commit_all(&member, "rename the member");
            timed_open(
                &format!("member {name}: first open (reported only)"),
                &member,
            );
            members.push(member);
        }
        let toml_path = sibling("-workspace.toml");
        let listed: Vec<String> = members
            .iter()
            .map(|m| format!("{:?}", m.display().to_string()))
            .collect();
        std::fs::write(
            &toml_path,
            format!(
                "[[umbrella]]\nname = \"measure\"\nmembers = [{}]\n",
                listed.join(", ")
            ),
        )
        .unwrap();
        let umbrellas = workspace::load(&toml_path).unwrap().umbrellas;
        assert_eq!(umbrellas[0].members.len(), 3, "{umbrellas:?}");

        let umbrella_ctx = |umbrellas: Vec<Umbrella>| -> ToolContext {
            let name = umbrellas[0].name.clone();
            let member_roots = umbrellas[0].members.clone();
            let mut builder = TestToolContextBuilder::new()
                .with_umbrellas(umbrellas)
                .with_current_project(Arc::new(CurrentProject {
                    umbrella: Some(name),
                    ..plain(&root)
                }));
            for (n, m) in member_roots.into_iter().enumerate() {
                builder = builder.with_root(Root {
                    name: format!("m{n}"),
                    path: m,
                });
            }
            builder.build()
        };
        let project = derived_ctx(plain(&root));
        let umbrella = umbrella_ctx(umbrellas);

        let rev = |spec: &str| git(&root, &["rev-parse", spec]).trim().to_owned();
        let time_ms = |spec: &str| -> i64 {
            let secs = git(&root, &["log", "-1", "--format=%ct", spec]);
            secs.trim().parse::<i64>().unwrap() * 1000
        };
        let (head, old) = (rev("HEAD"), rev(OLD));
        let (head_ms, old_ms) = (time_ms("HEAD"), time_ms(OLD));
        assert!(
            !git(&root, &["ls-tree", "--name-only", &old, "--", OLD_DOC])
                .trim()
                .is_empty(),
            "{OLD_DOC} is not in the tree of {OLD}"
        );
        println!(
            "cutoffs: HEAD {} ({head_ms} ms), {OLD} {} ({old_ms} ms); graph start {hub}",
            &head[..12],
            &old[..12]
        );
        // Near the root: the oldest first-parent commit of the first `NEAR_ROOT` that holds
        // `OLD_DOC`, so a first-parent walk from HEAD goes almost to the root. Off the line: the
        // side branch's commit, the merge's second parent, which a first-parent walk never meets.
        let first_parent = git(&root, &["rev-list", "--first-parent", "--reverse", "HEAD"]);
        let line: Vec<&str> = first_parent.lines().collect();
        let near_root = line
            .iter()
            .take(NEAR_ROOT)
            .find(|c| {
                !git(&root, &["ls-tree", "--name-only", c, "--", OLD_DOC])
                    .trim()
                    .is_empty()
            })
            .map(|c| (*c).to_owned())
            .unwrap_or_else(|| {
                panic!("no first-parent commit of the first {NEAR_ROOT} holds {OLD_DOC}")
            });
        let near_root_ms = time_ms(&near_root);
        let side = rev("HEAD^2");
        assert!(
            !line.contains(&side.as_str()),
            "the side commit is on the first-parent line"
        );
        println!(
            "cutoffs: near the root {} ({} first-parent steps from HEAD, {near_root_ms} ms), side \
             branch {}",
            &near_root[..12],
            line.len() - 1 - line.iter().position(|c| *c == near_root).unwrap(),
            &side[..12]
        );

        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap();
        let call = |ctx: &ToolContext, action: &str, args: &Value| -> (Duration, Value) {
            let mut args = args.clone();
            if action != "workspace_state_at" {
                args["action"] = json!(action);
            }
            let start = std::time::Instant::now();
            let result = rt.block_on(async {
                if action == "workspace_state_at" {
                    workspace_state_at::call(ctx, args).await
                } else {
                    Artifact.call(ctx, args).await
                }
            });
            let elapsed = start.elapsed();
            (
                elapsed,
                result.unwrap_or_else(|e| panic!("{action}: {e:#}")),
            )
        };
        // Each time target missed: the case, its median and its target. The targets are soft: a
        // miss is printed, never a failure.
        let misses: RefCell<Vec<(String, Duration, Duration)>> = RefCell::new(Vec::new());
        let cases = std::cell::Cell::new(0usize);
        // One case: the first call (its answer checked and described), then `RUNS` timed calls.
        let measure = |label: &str,
                       target: Duration,
                       ctx: &ToolContext,
                       action: &str,
                       args: Value,
                       check: &dyn Fn(&Value) -> String| {
            let (first, v) = call(ctx, action, &args);
            let shape = check(&v);
            let mut times: Vec<Duration> = (0..RUNS).map(|_| call(ctx, action, &args).0).collect();
            times.sort();
            let (min, median, max) = (times[0], times[RUNS / 2], times[RUNS - 1]);
            cases.set(cases.get() + 1);
            let verdict = if max < target && first < target {
                format!("under the target {target:?}")
            } else {
                misses.borrow_mut().push((label.to_owned(), median, target));
                format!("over the target {target:?}")
            };
            println!(
                "{label}: first {first:?}; min {min:?} median {median:?} max {max:?} over {RUNS} \
                 ({verdict}) [{shape}]"
            );
        };
        let ms = Duration::from_millis;
        let unpartial = |v: &Value| {
            assert!(v.get("partial").is_none(), "partial: {v}");
            assert!(v["hints"].get("scope_store").is_none(), "old catalog: {v}");
        };

        let events_id = id_at(&root, EVENTS);
        measure(
            "event_list (50 sections)",
            ms(100),
            &project,
            "event_list",
            json!({"id": events_id}),
            &|v| {
                assert_eq!(v["count"], 50, "{v}");
                "50 events".to_owned()
            },
        );
        let graph_shape = |v: &Value| {
            let nodes = v["nodes"].as_array().map_or(0, Vec::len);
            let edges = v["edges"].as_array().map_or(0, Vec::len);
            assert!(nodes > 1, "{v}");
            format!("{nodes} nodes, {edges} edges")
        };
        measure(
            &format!("graph depth 3 from {hub}"),
            ms(200),
            &project,
            "graph",
            json!({"id": id_at(&root, &hub), "depth": 3}),
            &graph_shape,
        );
        let tree_id = id_at(&root, &format!("docs/measure-e4b2/graph/{GRAPH_ROOT}.md"));
        measure(
            "graph depth 3 from the citation tree (156 documents)",
            ms(200),
            &project,
            "graph",
            json!({"id": tree_id, "depth": 3}),
            &graph_shape,
        );
        measure(
            "graph depth 3 from the citation tree, with events",
            ms(200),
            &project,
            "graph",
            json!({"id": tree_id, "depth": 3, "include_events": true}),
            &graph_shape,
        );
        measure(
            "graph depth 3 with events from the verdict chain",
            ms(200),
            &project,
            "graph",
            json!({"id": id_at(&root, VERDICTS), "depth": 3, "include_events": true}),
            &graph_shape,
        );
        let at_commit = |commit: &str| {
            let commit = commit.to_owned();
            move |v: &Value| {
                assert_eq!(v["as_of_commit"], json!(commit), "{v}");
                format!("status {}", v["status_at_as_of"])
            }
        };
        for (label, rel, commit) in [
            ("HEAD", EVENTS, &head),
            (OLD, OLD_DOC, &old),
            ("a first-parent commit near the root", OLD_DOC, &near_root),
            ("a merged side branch's commit", SIDE_DOC, &side),
        ] {
            measure(
                &format!("state_at by commit, {rel} at {label}"),
                ms(150),
                &project,
                "state_at",
                json!({"id": id_at(&root, rel), "commit": &commit[..12]}),
                &at_commit(commit),
            );
        }
        for (label, rel, commit, at_ms) in [
            ("HEAD", EVENTS, &head, head_ms),
            (OLD, OLD_DOC, &old, old_ms),
            (
                "a first-parent commit near the root",
                OLD_DOC,
                &near_root,
                near_root_ms,
            ),
        ] {
            measure(
                &format!("state_at by timestamp, {rel} at {label}"),
                ms(400),
                &project,
                "state_at",
                json!({"id": id_at(&root, rel), "timestamp": at_ms}),
                &at_commit(commit),
            );
        }
        let state_shape = |v: &Value| {
            unpartial(v);
            assert!(v["as_of_commit"].is_string(), "{v}");
            format!(
                "{} artifacts, more_in_scope {}, cutoffs {}",
                v["artifacts"].as_array().map_or(0, Vec::len),
                v["hints"]["more_in_scope"],
                v["cutoffs"].as_array().map_or(0, Vec::len)
            )
        };
        for (label, args) in [
            ("commit HEAD", json!({"commit": &head[..12]})),
            ("timestamp HEAD", json!({"timestamp": head_ms})),
            (OLD, json!({"commit": &old[..12]})),
            ("commit near the root", json!({"commit": &near_root[..12]})),
            ("commit of the side branch", json!({"commit": &side[..12]})),
        ] {
            measure(
                &format!("workspace_state_at project scope, {label}"),
                Duration::from_millis(2_500),
                &project,
                "workspace_state_at",
                args,
                &state_shape,
            );
        }
        for (label, args) in [
            (
                "commit HEAD",
                json!({"commit": &head[..12], "scope": "umbrella"}),
            ),
            (
                "timestamp HEAD",
                json!({"timestamp": head_ms, "scope": "umbrella"}),
            ),
        ] {
            measure(
                &format!("workspace_state_at umbrella of three, {label}"),
                Duration::from_secs(6),
                &umbrella,
                "workspace_state_at",
                args,
                &|v| {
                    assert_eq!(v["cutoffs"].as_array().map_or(0, Vec::len), 3, "{v}");
                    state_shape(v)
                },
            );
        }
        let find_shape = |v: &Value| {
            unpartial(v);
            let repos: std::collections::BTreeSet<&str> = v["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|i| i["repo"].as_str())
                .collect();
            format!(
                "{} items, count {}, repos {repos:?}",
                v["items"].as_array().map_or(0, Vec::len),
                v["count"]
            )
        };
        measure(
            "find scope=repo",
            ms(150),
            &project,
            "find",
            json!({"scope": "repo"}),
            &find_shape,
        );
        measure(
            "find scope=umbrella, three current clones",
            ms(400),
            &umbrella,
            "find",
            json!({"scope": "umbrella"}),
            &|v| {
                assert_eq!(v["scope"]["applied"], "umbrella", "{v}");
                find_shape(v)
            },
        );

        // The cold clones that fit: rounds of fresh clones (no index), each read with the current
        // clone in one `find` at scope `umbrella` under the real budget; the rounds double from 4
        // until one turns partial, then bisect between the largest whole round and it. A partial
        // round is retried until whole (the registry reports a member pending while its open
        // runs), so no open of it still runs when the next round starts; each round's clones are
        // removed before the next.
        let budget = fanout_budget(DEFAULT_TOOL_TIMEOUT_SECS);
        let mut round = 0usize;
        let mut cold_round = |n: usize| -> usize {
            round += 1;
            let clones: Vec<PathBuf> = (0..n)
                .map(|i| {
                    let clone = clone_of(&sibling(&format!("-cold-{round}-{i}")));
                    // A name of its own, so a pending or failed clone is told from the current
                    // one (whose name every clone would otherwise share).
                    write_at(
                        &clone,
                        ".codescout/repo.toml",
                        &format!("name = \"cold-{round}-{i}\"\n"),
                    );
                    commit_all(&clone, "name the cold clone");
                    clone
                })
                .collect();
            let mut cold_members = vec![root.clone()];
            cold_members.extend(clones.iter().cloned());
            let ctx = umbrella_ctx(vec![Umbrella {
                name: "cold".into(),
                members: cold_members,
            }]);
            let args = json!({"scope": "umbrella"});
            let (elapsed, v) = call(&ctx, "find", &args);
            assert!(v["hints"].get("scope_store").is_none(), "old catalog: {v}");
            let names = |v: &Value, key: &str| v["hints"][key].as_array().map_or(0, Vec::len);
            let named: Vec<String> = ["checkouts_pending", "checkouts_failed"]
                .iter()
                .flat_map(|key| v["hints"][key].as_array().cloned().unwrap_or_default())
                .map(|item| {
                    item.as_str()
                        .or_else(|| item["repo"].as_str())
                        .unwrap_or_else(|| panic!("a member named by no repo: {v}"))
                        .to_owned()
                })
                .collect();
            assert!(
                named.iter().all(|name| name.starts_with("cold-")),
                "the current clone did not answer: {v}"
            );
            let (pending, failed) = (
                names(&v, "checkouts_pending"),
                names(&v, "checkouts_failed"),
            );
            let answered = n
                .checked_sub(named.len())
                .unwrap_or_else(|| panic!("more cold clones named than opened: {v}"));
            println!(
                "cold round {round}: {n} clones (+ the current clone), one find at scope umbrella: \
                 {answered} answered, {pending} pending, {failed} failed, in {elapsed:?} (budget \
                 {budget:?}; partial {}; failed {})",
                v["partial"], v["hints"]["checkouts_failed"]
            );
            if pending > 0 {
                let start = std::time::Instant::now();
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                    let (_, again) = call(&ctx, "find", &args);
                    if names(&again, "checkouts_pending") == 0 {
                        break;
                    }
                    assert!(
                        start.elapsed() < Duration::from_secs(600),
                        "still pending: {again}"
                    );
                }
                println!(
                    "  retried until no member was pending: {:?} after the first answer",
                    start.elapsed()
                );
            }
            for clone in &clones {
                std::fs::remove_dir_all(clone).unwrap();
            }
            answered
        };
        let mut whole = 0usize;
        let mut turned: Option<(usize, usize)> = None;
        let mut n = 4usize;
        while n <= cold_max {
            let answered = cold_round(n);
            if answered < n {
                turned = Some((n, answered));
                break;
            }
            whole = n;
            n *= 2;
        }
        if let Some((mut over, _)) = turned {
            while over - whole > 1 {
                let mid = (whole + over) / 2;
                let answered = cold_round(mid);
                if answered == mid {
                    whole = mid;
                } else {
                    over = mid;
                    turned = Some((mid, answered));
                }
            }
        }
        match turned {
            Some((over, answered)) => println!(
                "cold clones that fit before the answer turns partial: {whole} (the smallest \
                 partial round: {over} opened at once, {answered} answered)"
            ),
            None => println!(
                "cold clones that fit before the answer turns partial: at least {whole} (no round \
                 up to {cold_max} turned partial)"
            ),
        }
        for (label, median, target) in misses.borrow().iter() {
            println!(
                "SOFT MISS: {label} {} ms (target {} ms)",
                median.as_millis(),
                target.as_millis()
            );
        }
        println!("soft misses: {} of {}", misses.borrow().len(), cases.get());
        rt.shutdown_background();
    }
}
