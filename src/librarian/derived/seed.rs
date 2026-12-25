//! Seeding (E4b1-R10): a new linked worktree copies the main checkout's derived index before its
//! first refresh, so that the refresh costs what differs between the two checkouts (a root
//! rewrite, a tree diff, a history extension) and not a cold build.
//!
//! The main checkout's index belongs to another checkout, and maybe to a live server: it is
//! opened read-only only (never with `schema::open`, which would empty an older-schema index, and
//! never read-write, whose close checkpoints that checkout's WAL and deletes it). The copy is
//! taken in one read transaction by the online backup API, into a fresh temporary file beside the
//! target that is then hard-linked to the target, so a seed never replaces an index that another
//! opener created meanwhile. Before the copy, the temporaries a killed seeder left beside the
//! target (each the size of the index) are removed when their process is dead
//! ([`sweep_dead_temporaries`]). The caller passes the catalog path of a checkout (`catalog_of`), so
//! this file names no catalog path of its own (the tripwire
//! `only_the_reader_uses_the_checkouts_catalog_path`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context};
use rusqlite::backup::{Backup, StepResult};
use rusqlite::{Connection, OpenFlags};

use super::guard::{refuse_unsafe_catalog_path, CATALOG_NAMES};
use super::schema::{self, BUSY_TIMEOUT_MS, SCHEMA_VERSION};

/// What [`seed_from_main`] did. Every outcome but `Seeded` leaves the target as it was, and the
/// refresh then builds as without a seed.
#[derive(Debug, PartialEq, Eq)]
#[expect(
    clippy::enum_variant_names,
    reason = "the names are the plan's (E4b1-R10): `Seeded::Seeded` reads as the outcome"
)]
pub(super) enum Seeded {
    /// The main checkout's index was copied to this worktree's index path.
    Seeded,
    /// This repository is not a linked worktree: it is a main checkout, or a clone.
    NotLinked,
    /// This worktree already has an index or one of its side files (a stale `-wal` or `-shm`
    /// beside a deleted index would be replayed onto a seed).
    TargetExists,
    /// There is no main working tree (a bare repository's worktree) or no index in it.
    NoSource,
    /// The seed cannot be taken, and why: the main checkout's index cannot serve as a seed, or git
    /// does not ignore the temporary copy's name in this worktree.
    SourceUnusable(&'static str),
    /// The copy failed; the text is the cause. The temporary file is removed.
    Failed(String),
}

/// Seed the index of the linked worktree at `root` (canonical; `repo` is its repository) from the
/// main working tree's index; `catalog_of` gives the index path of a checkout root. Seeds only
/// when `repo` is a linked worktree, none of the index's names ([`CATALOG_NAMES`]) exists under
/// `root`, the main working tree holds a regular-file index at this build's
/// [`SCHEMA_VERSION`] that passes that checkout's own guard, and git ignores the temporary copy's
/// name in this worktree. Before it copies, it removes the temporaries a dead process left
/// ([`sweep_dead_temporaries`]). Synchronous; it takes no lock.
pub(super) fn seed_from_main(
    repo: &git2::Repository,
    root: &Path,
    catalog_of: fn(&Path) -> PathBuf,
) -> Seeded {
    seed_from_main_with(repo, root, catalog_of, &|| {})
}

/// [`seed_from_main`] with a test seam: `between_copy_and_link` runs once the temporary copy is
/// complete and synced, before it is linked at the target (E4b1-R17).
pub(super) fn seed_from_main_with(
    repo: &git2::Repository,
    root: &Path,
    catalog_of: fn(&Path) -> PathBuf,
    between_copy_and_link: &dyn Fn(),
) -> Seeded {
    if !repo.is_worktree() {
        return Seeded::NotLinked;
    }
    for name in CATALOG_NAMES {
        match std::fs::symlink_metadata(root.join(name)) {
            Ok(_) => return Seeded::TargetExists,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Seeded::Failed(format!("{name} cannot be inspected: {}", e.kind())),
        }
    }
    let main = match main_working_tree(repo) {
        Ok(Some(main)) => main,
        Ok(None) => return Seeded::NoSource,
        Err(e) => return Seeded::Failed(format!("{e:#}")),
    };
    if main.root == root {
        return Seeded::NotLinked;
    }
    let source = catalog_of(&main.root);
    match std::fs::symlink_metadata(&source) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Seeded::SourceUnusable("the main checkout's index is a link")
        }
        Ok(meta) if !meta.is_file() => {
            return Seeded::SourceUnusable("the main checkout's index is not a regular file")
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Seeded::NoSource,
        Err(e) => {
            return Seeded::Failed(format!(
                "the main checkout's index cannot be inspected: {}",
                e.kind()
            ))
        }
    }
    // The main checkout's own guard: SQLite opens the side files by name (the `-shm` read-write
    // even from a read-only connection), so a link at one of them is refused here as there.
    if refuse_unsafe_catalog_path(&main.repo, &main.root).is_err() {
        return Seeded::SourceUnusable("the main checkout's index fails its checkout guard");
    }
    let target = catalog_of(root);
    // The copy is written beside the index under its own name, which git must ignore as it ignores
    // the index (the guard checks only the index's four names): a `git add -A` while the copy exists
    // would otherwise stage it.
    let temporary = temporary_path(&target);
    match temporary
        .strip_prefix(root)
        .map(|rel| repo.is_path_ignored(rel))
    {
        Ok(Ok(true)) => {}
        Ok(Ok(false)) => {
            return Seeded::SourceUnusable(
                "git does not ignore the seed's temporary name in this worktree",
            )
        }
        Ok(Err(e)) => {
            return Seeded::Failed(format!(
                "git cannot tell whether the seed's temporary name is ignored: {}",
                e.message()
            ))
        }
        Err(_) => return Seeded::Failed("the index path is not under the worktree".to_owned()),
    }
    sweep_dead_temporaries(&target);
    match copy_and_link(&source, &target, temporary, between_copy_and_link) {
        Ok(seeded) => seeded,
        Err(e) => Seeded::Failed(format!("{e:#}")),
    }
}

/// The main checkout's index file, for a linked worktree `repo` at `root` that has none and will
/// only read; `None` when there is none, or it fails the main checkout's own guard. `catalog_of`
/// gives the index path of a checkout root.
pub(super) fn main_catalog(
    repo: &git2::Repository,
    root: &Path,
    catalog_of: fn(&Path) -> PathBuf,
) -> Option<PathBuf> {
    if !repo.is_worktree() {
        return None;
    }
    let main = main_working_tree(repo).ok()??;
    if main.root == root || refuse_unsafe_catalog_path(&main.repo, &main.root).is_err() {
        return None;
    }
    let source = catalog_of(&main.root);
    std::fs::symlink_metadata(&source)
        .is_ok_and(|m| m.is_file())
        .then_some(source)
}

/// The main working tree of a linked worktree: its repository and its canonical root.
struct MainTree {
    repo: git2::Repository,
    root: PathBuf,
}

/// The main working tree of the worktree `repo`: the repository at `repo`'s common directory,
/// when that has a working tree and the same canonical common directory. `None` when there is
/// none (a bare repository has no working tree).
fn main_working_tree(repo: &git2::Repository) -> anyhow::Result<Option<MainTree>> {
    let common = repo.commondir();
    let main = match git2::Repository::open(common) {
        Ok(main) => main,
        Err(e) if e.code() == git2::ErrorCode::NotFound => return Ok(None),
        Err(e) => return Err(e).context("opening the main checkout's repository"),
    };
    let Some(workdir) = main.workdir() else {
        return Ok(None);
    };
    let same_common = match (
        std::fs::canonicalize(main.commondir()),
        std::fs::canonicalize(common),
    ) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if !same_common {
        return Ok(None);
    }
    let Ok(root) = std::fs::canonicalize(workdir) else {
        return Ok(None);
    };
    Ok(Some(MainTree { repo: main, root }))
}

/// Copy `source` to `temporary`, a fresh file beside `target`, then link it at `target`.
///
/// The source is opened read-only, its `user_version` checked, and copied page by page by one
/// `sqlite3_backup_step(-1)`, which reads it in one read transaction: a transaction another
/// connection has open and not committed is not in the copy, even where its pages already spilled
/// into the WAL. The copy must hold exactly this build's schema objects
/// ([`schema::holds_the_current_schema`]: `schema::open` does not look at the tables of a file at
/// the current version). It is then opened once with `schema::open`, which refuses a copy whose
/// version changed after the check (the main checkout's server upgraded it during the copy) and
/// folds the copy's WAL into the file on close. Then it is synced and hard-linked to
/// `target`: the link fails when `target` exists, so a seed never replaces an index. The
/// temporary name is removed on every path, its side files with it. When that removal fails after
/// the link (a name another process already removed counts as removed), the target's new name is
/// removed too and the seed fails, so the index is never left
/// with two links.
fn copy_and_link(
    source: &Path,
    target: &Path,
    temporary: PathBuf,
    between_copy_and_link: &dyn Fn(),
) -> anyhow::Result<Seeded> {
    let src = Connection::open_with_flags(
        source,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .context("opening the main checkout's index read-only")?;
    src.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MS as u64))?;
    let version: i64 = src
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .context("reading the main checkout's index version")?;
    if version != SCHEMA_VERSION {
        return Ok(Seeded::SourceUnusable(
            "the main checkout's index is at another schema version",
        ));
    }
    let dir = target
        .parent()
        .context("the index path has no parent directory")?;
    std::fs::create_dir_all(dir).context("creating the worktree's .codescout directory")?;
    let temporary = Temporary::create(temporary)?;
    {
        let mut dst = Connection::open_with_flags(
            &temporary.path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .context("opening the temporary copy")?;
        let backup = Backup::new(&src, &mut dst).context("starting the copy")?;
        match backup
            .step(-1)
            .context("copying the main checkout's index")?
        {
            StepResult::Done => {}
            other => bail!("the copy did not finish in one step: {other:?}"),
        }
        drop(backup);
        if !schema::holds_the_current_schema(&dst).context("reading the copy's schema")? {
            return Ok(Seeded::SourceUnusable(
                "the main checkout's index is not a derived index of this schema",
            ));
        }
    }
    drop(src);
    drop(schema::open(&temporary.path).context("the copy is not a derived index")?);
    temporary
        .file
        .sync_all()
        .context("syncing the temporary copy")?;
    between_copy_and_link();
    match std::fs::hard_link(&temporary.path, target) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(Seeded::TargetExists),
        Err(e) => return Err(e).context("linking the copy at the index path"),
    }
    // A temporary name that stays would leave the index with two links for good, and the guard
    // refuses such an index on every later open: take the new name back and build without a seed.
    // A name already gone was removed by another process (a sweep that judged this process dead
    // from another PID namespace): that was the goal, and the index has one link.
    match unlink_temporary(&temporary.path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            let unlinked = std::fs::remove_file(target);
            bail!(
                "the temporary copy's name cannot be removed after the link ({}), so the linked \
                 index was {}",
                e.kind(),
                match unlinked {
                    Ok(()) => "removed again".to_owned(),
                    Err(e) => format!("left with two links ({})", e.kind()),
                }
            );
        }
    }
    drop(temporary);
    // The new name and the removed one are directory entries: sync them where that is possible.
    if let Ok(dir) = std::fs::File::open(dir) {
        let _ = dir.sync_all();
    }
    Ok(Seeded::Seeded)
}

/// Remove the temporary name after the link. A test makes it fail (`tests::FAIL_UNLINK`): no
/// unprivileged change to the file system lets the link succeed and this removal fail. Another
/// test has the name removed first (`tests::RACE_UNLINK`), as a sweep in another process would.
fn unlink_temporary(path: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    if tests::FAIL_UNLINK.with(std::cell::Cell::get) {
        return Err(std::io::Error::other("an injected failure"));
    }
    #[cfg(test)]
    if tests::RACE_UNLINK.with(std::cell::Cell::get) {
        std::fs::remove_file(path)?;
    }
    std::fs::remove_file(path)
}

/// The suffixes of the side files SQLite may leave beside a seed's temporary copy.
const SIDE_SUFFIXES: [&str; 3] = ["-journal", "-wal", "-shm"];

/// The process id in `name` when `name` is exactly a seed temporary of the index file named
/// `index_name` ([`temporary_path`]: `<index_name>.seed-<pid>-<nanos>`, both ASCII digits), or one
/// of its side files (one of [`SIDE_SUFFIXES`] after it). Any other name is `None`.
fn temporary_pid(name: &str, index_name: &str) -> Option<u32> {
    let rest = name.strip_prefix(index_name)?.strip_prefix(".seed-")?;
    let rest = SIDE_SUFFIXES
        .iter()
        .find_map(|suffix| rest.strip_suffix(suffix))
        .unwrap_or(rest);
    let (pid, nanos) = rest.split_once('-')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(pid) || !digits(nanos) {
        return None;
    }
    pid.parse().ok()
}

/// Remove the seed temporaries of `target` that a killed seeder left beside it, each the size of
/// the whole index. Only the entries of `target`'s own directory are looked at, with no recursion;
/// only a regular file (never a link or a directory) whose name is exactly a temporary's
/// ([`temporary_pid`]) and whose process is dead is removed. A process is alive while `/proc`
/// names it; where there is no `/proc`, nothing is swept. This process's own pid is never swept. A
/// removal that fails is logged and the seed goes on.
///
/// Liveness is judged in this process's PID namespace: a seeder alive in another one (a container
/// sharing the worktree) may look dead and lose its temporary, which [`copy_and_link`] then counts
/// as removed (a `NotFound` there is not a failure), so its seed still stands. That `.codescout` is
/// not a link out of the checkout is the caller's check: `open_fresh` runs
/// `refuse_unsafe_catalog_path` before it seeds.
fn sweep_dead_temporaries(target: &Path) {
    let proc = Path::new("/proc");
    if !proc.join("self").exists() {
        return;
    }
    let (Some(dir), Some(index_name)) = (
        target.parent(),
        target.file_name().and_then(|name| name.to_str()),
    ) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let own = std::process::id();
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(|n| temporary_pid(n, index_name)) else {
            continue;
        };
        if pid == own || proc.join(pid.to_string()).exists() {
            continue;
        }
        let path = dir.join(&name);
        if !std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_file()) {
            continue;
        }
        match std::fs::remove_file(&path) {
            Ok(()) => removed += 1,
            Err(e) => tracing::info!(
                name = %name.to_string_lossy(),
                error = %e.kind(),
                "a seed temporary a dead process left cannot be removed"
            ),
        }
    }
    if removed > 0 {
        tracing::info!(removed, "removed the seed temporaries a dead process left");
    }
}

/// The name of a seed's temporary copy beside `target`: `<target>.seed-<pid>-<nanos>`.
fn temporary_path(target: &Path) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let mut name = target.as_os_str().to_owned();
    name.push(format!(".seed-{}-{nanos}", std::process::id()));
    PathBuf::from(name)
}

/// A temporary copy at a [`temporary_path`], created new (never an existing file), and removed
/// with its SQLite side files when dropped. `file` is the handle the create returned: its
/// `sync_all` syncs whatever SQLite wrote to the same file.
struct Temporary {
    path: PathBuf,
    file: std::fs::File,
}

impl Temporary {
    fn create(path: PathBuf) -> anyhow::Result<Self> {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .context("creating the temporary copy")?;
        Ok(Self { path, file })
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        for suffix in ["", "-journal", "-wal", "-shm"] {
            let mut name = self.path.as_os_str().to_owned();
            name.push(suffix);
            let _ = std::fs::remove_file(PathBuf::from(name));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use rusqlite::{Connection, OpenFlags};

    use super::*;
    use crate::librarian::derived::build::{BuildInput, FullReason, HistoryWork, RefreshWork};
    use crate::librarian::derived::reader::{open_fresh, open_fresh_with, Refresh};
    use crate::librarian::derived::scan::open_commit;
    use crate::librarian::derived::schema::{derived_catalog_in, dump_all, open_in_memory};
    use crate::librarian::derived::testkit::{committed_checkout, git, linked_worktree, opted_in};
    use crate::librarian::derived::worktree::update_with_working_tree;

    const FILES: [(&str, &str); 2] = [
        ("docs/a.md", "---\ntitle: First title\n---\n# A\n"),
        ("docs/b.md", "# B\n\nSee [a](a.md).\n"),
    ];

    thread_local! {
        /// Set by a test to make [`unlink_temporary`] fail on this thread.
        pub(super) static FAIL_UNLINK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        /// Set by a test to have the temporary name removed by "another process" just before
        /// [`unlink_temporary`] removes it, on this thread.
        pub(super) static RACE_UNLINK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    type Dump = BTreeMap<String, Vec<Vec<String>>>;

    /// The oracle: one `update_with_working_tree` at `HEAD` of `root` into an empty index.
    fn fresh_dump(root: &Path) -> Dump {
        let repo = git2::Repository::open(root).unwrap();
        let commit = open_commit(&repo, "HEAD").unwrap();
        let input = BuildInput::from_commit(&repo, &commit, root).unwrap();
        let mut conn = open_in_memory().unwrap();
        update_with_working_tree(&mut conn, &input).unwrap();
        dump_all(&conn)
    }

    fn seed(root: &Path) -> Seeded {
        let repo = git2::Repository::open(root).unwrap();
        seed_from_main(&repo, root, derived_catalog_in)
    }

    /// `open_fresh` of `root` succeeds and leaves an index dump-equal to a fresh one; what it did.
    fn opens_equal(root: &Path) -> Refresh {
        let fresh = open_fresh(root).unwrap();
        assert_eq!(dump_all(&fresh.conn), fresh_dump(root));
        fresh.refresh
    }

    /// The names in `root/.codescout` that a seed's temporary file would have.
    fn seed_temporaries(root: &Path) -> Vec<String> {
        match std::fs::read_dir(root.join(".codescout")) {
            Ok(dir) => dir
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with("derived.db.seed-"))
                .collect(),
            Err(_) => Vec::new(),
        }
    }

    fn side(path: &Path, suffix: &str) -> PathBuf {
        let mut s = path.as_os_str().to_owned();
        s.push(suffix);
        PathBuf::from(s)
    }

    fn exists(path: &Path) -> bool {
        std::fs::symlink_metadata(path).is_ok()
    }

    /// A second linked worktree of `main` at `<main>/.worktrees/<name>` on a new branch from `at`.
    fn add_worktree(main: &Path, name: &str, at: &str) -> PathBuf {
        let wt = main.join(".worktrees").join(name);
        git(
            main,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                name,
                wt.to_str().unwrap(),
                at,
            ],
        );
        std::fs::canonicalize(&wt).unwrap()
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

    // mutation: never seed from `open_fresh`, or seed and then rebuild in full.
    #[test]
    fn a_new_linked_worktree_is_seeded_and_refreshes_proportionally() {
        let (_tmp, main, wt, _) = linked_worktree(&FILES);
        assert_eq!(
            opens_equal(&main),
            Refresh::Updated {
                history: HistoryWork::Walked,
                work: RefreshWork::Full(FullReason::NoCheckout),
            }
        );
        // Through `open_fresh`: the first open of the worktree refreshes a seed.
        assert_eq!(
            opens_equal(&wt),
            Refresh::Updated {
                history: HistoryWork::Reused,
                work: RefreshWork::Incremental { reread: 0 },
            }
        );
        assert_eq!(opens_equal(&wt), Refresh::Current);
        assert!(seed_temporaries(&wt).is_empty());

        // Directly: a second worktree at `HEAD` is seeded, and its first open refreshes the seed.
        let second = add_worktree(&main, "second", "HEAD");
        assert_eq!(seed(&second), Seeded::Seeded);
        assert!(seed_temporaries(&second).is_empty());
        let fresh = open_fresh(&second).unwrap();
        assert_eq!(
            fresh.refresh,
            Refresh::Updated {
                history: HistoryWork::Reused,
                work: RefreshWork::Incremental { reread: 0 },
            }
        );
        assert_eq!(dump_all(&fresh.conn), fresh_dump(&second));
        let root: String = fresh
            .conn
            .query_row("SELECT root FROM checkout", [], |r| r.get(0))
            .unwrap();
        assert_eq!(root, second.to_string_lossy());
    }

    // mutation: seed only a worktree at the main checkout's commit, or skip the tree diff.
    #[test]
    fn a_worktree_behind_the_seed_refreshes_equal() {
        let (_tmp, main, wt, _) = linked_worktree(&FILES);
        std::fs::write(
            main.join("docs/a.md"),
            "---\ntitle: Second title\n---\n# A\n",
        )
        .unwrap();
        std::fs::write(main.join("docs/c.md"), "# C\n\nSee [b](b.md).\n").unwrap();
        commit_all(&main, "second");
        drop(open_fresh_with(&main, false).unwrap());
        assert_eq!(
            git(&wt, &["rev-parse", "HEAD"]),
            git(&main, &["rev-parse", "HEAD~1"]),
            "precondition: the worktree is one commit behind the main checkout"
        );
        assert_eq!(seed(&wt), Seeded::Seeded);
        let refresh = opens_equal(&wt);
        assert!(
            matches!(
                refresh,
                Refresh::Updated {
                    work: RefreshWork::Incremental { .. },
                    ..
                }
            ),
            "{refresh:?}"
        );
        assert_eq!(opens_equal(&wt), Refresh::Current);
    }
    // mutation: seed only from a main index with no working-tree layer, or keep the seed's layer
    // rows in the worktree: its index holds the main checkout's uncommitted edits.
    #[test]
    fn a_seed_from_a_main_checkout_with_uncommitted_edits_refreshes_equal() {
        let (_tmp, main) = opted_in(&FILES);
        std::fs::write(
            main.join("docs/a.md"),
            "---\ntitle: Uncommitted title\n---\n# A\n\nSee [b](b.md).\n",
        )
        .unwrap();
        std::fs::write(main.join("docs/c.md"), "# C\n\nSee [a](a.md).\n").unwrap();
        assert_eq!(
            opens_equal(&main),
            Refresh::Updated {
                history: HistoryWork::Walked,
                work: RefreshWork::Full(FullReason::NoCheckout),
            }
        );
        let layer_rows = |root: &Path| -> i64 {
            Connection::open_with_flags(derived_catalog_in(root), OpenFlags::SQLITE_OPEN_READ_ONLY)
                .unwrap()
                .query_row("SELECT count(*) FROM worktree_layer", [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(
            layer_rows(&main),
            2,
            "precondition: the main checkout's index holds a working-tree layer"
        );

        let wt = add_worktree(&main, "clean", "HEAD");
        assert_eq!(
            opens_equal(&wt),
            Refresh::Updated {
                history: HistoryWork::Reused,
                work: RefreshWork::Incremental { reread: 2 },
            },
            "the seed is refreshed, and the main checkout's two layer paths are read again"
        );
        assert_eq!(layer_rows(&wt), 0);
        assert!(seed_temporaries(&wt).is_empty());
        assert_eq!(opens_equal(&wt), Refresh::Current);
    }

    // mutation: drop the check that git ignores the temporary name: the seed writes, in the
    // worktree, a file that git does not ignore. Or sweep before that check: the leaked file of a
    // dead process goes although nothing is seeded.
    #[test]
    fn no_seed_when_git_does_not_ignore_the_temporary_name() {
        let tmp = tempfile::tempdir().unwrap();
        let main = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        // The index's four names, each on its own line: no glob covers the temporary name.
        let ignore: String = CATALOG_NAMES.iter().map(|n| format!("/{n}\n")).collect();
        let mut files = vec![(".gitignore", ignore.as_str())];
        files.extend_from_slice(&FILES);
        committed_checkout(&main, &files);
        drop(open_fresh(&main).unwrap());
        let wt = add_worktree(&main, "explicit", "HEAD");
        // The sweep runs after the ignore check: a dead process's temporary stays.
        #[cfg(target_os = "linux")]
        let leaked = {
            proc_names_the_dead_pid_dead();
            let name = format!("derived.db.seed-{DEAD_PID}-7");
            leak(&wt, &name);
            vec![name]
        };
        #[cfg(not(target_os = "linux"))]
        let leaked: Vec<String> = Vec::new();

        assert_eq!(
            seed(&wt),
            Seeded::SourceUnusable(
                "git does not ignore the seed's temporary name in this worktree"
            )
        );
        assert_eq!(seed_temporaries(&wt), leaked);
        assert!(!exists(&derived_catalog_in(&wt)));
        assert_eq!(
            opens_equal(&wt),
            Refresh::Updated {
                history: HistoryWork::Walked,
                work: RefreshWork::Full(FullReason::NoCheckout),
            },
            "the open builds as without a seed"
        );
        assert_eq!(seed_temporaries(&wt), leaked);
        assert_eq!(opens_equal(&wt), Refresh::Current);
    }
    /// A pid above every `pid_max`: no process holds it.
    #[cfg(target_os = "linux")]
    const DEAD_PID: u32 = u32::MAX;

    /// The precondition of the sweep tests: `/proc` names live processes, and [`DEAD_PID`] is not
    /// one of them.
    #[cfg(target_os = "linux")]
    fn proc_names_the_dead_pid_dead() {
        assert!(Path::new("/proc/self").exists(), "precondition: /proc");
        assert!(
            !Path::new(&format!("/proc/{DEAD_PID}")).exists(),
            "precondition: no process {DEAD_PID}"
        );
    }

    /// `name` in `root/.codescout`, written with a few bytes.
    #[cfg(target_os = "linux")]
    fn leak(root: &Path, name: &str) -> PathBuf {
        let path = root.join(".codescout").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "leaked").unwrap();
        path
    }

    // mutation: no sweep: the temporary copy and the `-wal` a killed seeder left stay at full size.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_seed_removes_the_temporaries_a_dead_process_left() {
        proc_names_the_dead_pid_dead();
        let (_tmp, main, wt, _) = linked_worktree(&FILES);
        drop(open_fresh_with(&main, false).unwrap());
        let copy = leak(&wt, &format!("derived.db.seed-{DEAD_PID}-17"));
        let wal = leak(&wt, &format!("derived.db.seed-{DEAD_PID}-17-wal"));
        assert_eq!(seed(&wt), Seeded::Seeded);
        assert!(!exists(&copy) && !exists(&wal));
        assert!(seed_temporaries(&wt).is_empty());
        assert_eq!(
            opens_equal(&wt),
            Refresh::Updated {
                history: HistoryWork::Reused,
                work: RefreshWork::Incremental { reread: 0 },
            }
        );
    }

    // mutation: skip the liveness check (`/proc/<pid>`): a live process's temporary (the parent's
    // here) is removed under it. Two checks are belts no test here can fail without, equivalent
    // mutants on Linux: the own-pid check (this process is always in `/proc`) and the `/proc/self`
    // gate (on a machine with `/proc`). The own-pid case still pins that this process's own files
    // stay.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_seed_keeps_the_temporaries_of_a_live_process() {
        proc_names_the_dead_pid_dead();
        // The parent of this process is alive and, unlike process 1, visible under `hidepid`.
        let parent = std::os::unix::process::parent_id();
        assert!(
            Path::new(&format!("/proc/{parent}")).exists(),
            "precondition: the parent process {parent} is alive"
        );
        let (_tmp, main, wt, _) = linked_worktree(&FILES);
        drop(open_fresh_with(&main, false).unwrap());
        let own = leak(&wt, &format!("derived.db.seed-{}-17", std::process::id()));
        let own_wal = leak(
            &wt,
            &format!("derived.db.seed-{}-17-wal", std::process::id()),
        );
        let parents = leak(&wt, &format!("derived.db.seed-{parent}-17-shm"));
        assert_eq!(seed(&wt), Seeded::Seeded);
        assert!(exists(&own) && exists(&own_wal) && exists(&parents));
    }

    // mutation: sweep a name that only starts like a temporary, or another index's, or follow a
    // link (`metadata` in place of `symlink_metadata`): a file that is not ours is removed.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_seed_leaves_alone_what_is_not_exactly_a_dead_temporary() {
        proc_names_the_dead_pid_dead();
        let (tmp, main, wt, _) = linked_worktree(&FILES);
        drop(open_fresh_with(&main, false).unwrap());
        let kept: Vec<PathBuf> = [
            "derived.db.seed-abc".to_owned(),
            format!("derived.db.seed-{DEAD_PID}"),
            format!("derived.db.seed-{DEAD_PID}-2-other"),
            format!("derived.db.seed-{DEAD_PID}-2-wal-wal"),
            format!("derived.db.seed--{DEAD_PID}-2"),
            format!("derived.db.seed-{DEAD_PID}-"),
            format!("other.db.seed-{DEAD_PID}-2"),
            format!("derived.dbx.seed-{DEAD_PID}-2"),
        ]
        .iter()
        .map(|name| leak(&wt, name))
        .collect();
        let dir = wt
            .join(".codescout")
            .join(format!("derived.db.seed-{DEAD_PID}-3"));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("inside"), "x").unwrap();
        let victim = tmp.path().join("victim");
        std::fs::write(&victim, "not the seed's").unwrap();
        let link = wt
            .join(".codescout")
            .join(format!("derived.db.seed-{DEAD_PID}-4"));
        std::os::unix::fs::symlink(&victim, &link).unwrap();

        assert_eq!(seed(&wt), Seeded::Seeded);
        for path in &kept {
            assert!(exists(path), "{} was removed", path.display());
        }
        assert!(dir.join("inside").exists(), "the directory was touched");
        assert!(
            std::fs::symlink_metadata(&link).is_ok_and(|m| m.file_type().is_symlink()),
            "the link was removed"
        );
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "not the seed's");
    }

    // mutation: sweep before the cheap checks: a checkout that does not seed loses its files.
    #[cfg(target_os = "linux")]
    #[test]
    fn no_sweep_when_the_checkout_does_not_seed() {
        proc_names_the_dead_pid_dead();
        let (_tmp, main, wt, _) = linked_worktree(&FILES);
        drop(open_fresh_with(&main, false).unwrap());
        let in_main = leak(&main, &format!("derived.db.seed-{DEAD_PID}-5"));
        assert_eq!(seed(&main), Seeded::NotLinked);
        assert!(
            exists(&in_main),
            "the main checkout is not seeded, so not swept"
        );

        drop(open_fresh(&wt).unwrap());
        let in_wt = leak(&wt, &format!("derived.db.seed-{DEAD_PID}-6"));
        assert_eq!(seed(&wt), Seeded::TargetExists);
        assert!(
            exists(&in_wt),
            "a worktree with an index is not seeded, so not swept"
        );
    }

    // mutation: open the source read-write or with `schema::open`; seed the main checkout itself;
    // follow a link at the source; seed over an existing index; link a copy that is not a
    // derived index.
    #[test]
    fn no_seed_when_the_source_cannot_serve() {
        // The main checkout itself.
        let (_tmp, main, _wt, _) = linked_worktree(&FILES);
        assert_eq!(seed(&main), Seeded::NotLinked);
        assert!(!exists(&derived_catalog_in(&main)));
        opens_equal(&main);

        // No index in the main checkout: nothing is created there either.
        let (_tmp, main, wt, _) = linked_worktree(&FILES);
        assert_eq!(seed(&wt), Seeded::NoSource);
        for suffix in ["", "-wal", "-shm", "-journal"] {
            assert!(
                !exists(&side(&derived_catalog_in(&main), suffix)),
                "{suffix}"
            );
        }
        assert!(!exists(&derived_catalog_in(&wt)));
        opens_equal(&wt);

        // A source at an older schema version, with committed frames in its `-wal`: refused, and
        // neither file changes (a read-write close would checkpoint the WAL and delete it).
        let (tmp, main, wt, _) = linked_worktree(&FILES);
        drop(open_fresh(&main).unwrap());
        let src = derived_catalog_in(&main);
        let wal = side(&src, "-wal");
        let stash = tmp.path().join("stash");
        std::fs::create_dir(&stash).unwrap();
        {
            let writer = Connection::open(&src).unwrap();
            writer.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
            writer.pragma_update(None, "user_version", 2).unwrap();
            std::fs::copy(&src, stash.join("db")).unwrap();
            std::fs::copy(&wal, stash.join("wal")).unwrap();
        }
        std::fs::copy(stash.join("db"), &src).unwrap();
        std::fs::copy(stash.join("wal"), &wal).unwrap();
        let _ = std::fs::remove_file(side(&src, "-shm"));
        let before = (std::fs::read(&src).unwrap(), std::fs::read(&wal).unwrap());
        assert!(!before.1.is_empty(), "precondition: the WAL holds frames");
        assert_eq!(
            seed(&wt),
            Seeded::SourceUnusable("the main checkout's index is at another schema version")
        );
        assert_eq!(
            (std::fs::read(&src).unwrap(), std::fs::read(&wal).unwrap()),
            before,
            "the source changed"
        );
        let version: i64 = Connection::open_with_flags(&src, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 2, "precondition: the source reads as version 2");
        assert!(!exists(&derived_catalog_in(&wt)));
        assert!(seed_temporaries(&wt).is_empty());
        opens_equal(&wt);

        // A source that is a link to a real index.
        #[cfg(unix)]
        {
            let (tmp, main, wt, _) = linked_worktree(&FILES);
            drop(open_fresh(&main).unwrap());
            let src = derived_catalog_in(&main);
            let real = tmp.path().join("real.db");
            std::fs::rename(&src, &real).unwrap();
            std::os::unix::fs::symlink(&real, &src).unwrap();
            assert_eq!(
                seed(&wt),
                Seeded::SourceUnusable("the main checkout's index is a link")
            );
            assert!(!exists(&derived_catalog_in(&wt)));
            opens_equal(&wt);
        }

        // A link at a side file of the source: SQLite would open the `-shm` through it, read-write
        // even from a read-only connection, so the main checkout's own guard refuses it.
        #[cfg(unix)]
        {
            let (tmp, main, wt, _) = linked_worktree(&FILES);
            drop(open_fresh(&main).unwrap());
            let shm = side(&derived_catalog_in(&main), "-shm");
            let _ = std::fs::remove_file(&shm);
            let elsewhere = tmp.path().join("elsewhere-shm");
            std::fs::write(&elsewhere, b"").unwrap();
            std::os::unix::fs::symlink(&elsewhere, &shm).unwrap();
            assert_eq!(
                seed(&wt),
                Seeded::SourceUnusable("the main checkout's index fails its checkout guard")
            );
            assert_eq!(std::fs::read(&elsewhere).unwrap(), b"");
            assert!(!exists(&derived_catalog_in(&wt)));
            opens_equal(&wt);
        }

        // An existing index in the worktree.
        let (_tmp, main, wt, _) = linked_worktree(&FILES);
        drop(open_fresh(&main).unwrap());
        drop(open_fresh_with(&wt, false).unwrap());
        let target = derived_catalog_in(&wt);
        let before = std::fs::read(&target).unwrap();
        assert_eq!(seed(&wt), Seeded::TargetExists);
        assert_eq!(std::fs::read(&target).unwrap(), before);
        assert_eq!(opens_equal(&wt), Refresh::Current);

        // A source at this schema version that is not a derived index (`schema::open` leaves a
        // current-version file alone): refused, and neither the copy nor a linked index is left.
        let (_tmp, main, wt, _) = linked_worktree(&FILES);
        let src = derived_catalog_in(&main);
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();
        {
            let other = Connection::open(&src).unwrap();
            other
                .execute_batch("CREATE TABLE notes (x); INSERT INTO notes VALUES (1);")
                .unwrap();
            other
                .pragma_update(None, "user_version", SCHEMA_VERSION)
                .unwrap();
        }
        assert_eq!(
            seed(&wt),
            Seeded::SourceUnusable(
                "the main checkout's index is not a derived index of this schema"
            )
        );
        assert!(seed_temporaries(&wt).is_empty());
        assert!(!exists(&derived_catalog_in(&wt)));
        opens_equal(&wt);

        // A worktree of a bare repository: there is no main working tree.
        let (tmp, origin) = opted_in(&FILES);
        let parent = std::fs::canonicalize(tmp.path()).unwrap();
        let bare = parent.join("bare.git");
        git(
            &parent,
            &[
                "clone",
                "--quiet",
                "--bare",
                origin.to_str().unwrap(),
                bare.to_str().unwrap(),
            ],
        );
        git(&bare, &["config", "core.autocrlf", "false"]);
        git(&bare, &["config", "core.excludesFile", "/dev/null"]);
        let wt = parent.join("bare-wt");
        git(
            &bare,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                "feat",
                wt.to_str().unwrap(),
            ],
        );
        let wt = std::fs::canonicalize(&wt).unwrap();
        drop(open_fresh(&origin).unwrap());
        assert_eq!(seed(&wt), Seeded::NoSource);
        assert!(!exists(&derived_catalog_in(&wt)));
        opens_equal(&wt);
    }

    // mutation: ignore a failed removal of the temporary name after the link.
    #[test]
    fn a_temporary_name_that_cannot_be_removed_leaves_no_index_with_two_links() {
        let (_tmp, main, wt, _) = linked_worktree(&FILES);
        drop(open_fresh(&main).unwrap());
        FAIL_UNLINK.with(|f| f.set(true));
        let seeded = seed(&wt);
        assert!(matches!(seeded, Seeded::Failed(_)), "{seeded:?}");
        assert!(!exists(&derived_catalog_in(&wt)));
        assert!(seed_temporaries(&wt).is_empty());
        // `open_fresh` meets the same failure, on this thread, and builds as without a seed.
        let fresh = open_fresh(&wt).unwrap();
        FAIL_UNLINK.with(|f| f.set(false));
        assert_eq!(
            fresh.refresh,
            Refresh::Updated {
                history: HistoryWork::Walked,
                work: RefreshWork::Full(FullReason::NoCheckout),
            }
        );
        assert_eq!(dump_all(&fresh.conn), fresh_dump(&wt));
        drop(fresh);
        assert!(seed_temporaries(&wt).is_empty());
        assert_eq!(opens_equal(&wt), Refresh::Current);
    }
    // mutation: treat a temporary name that another process removed first as a failed removal: the
    // seed then removes a valid index that has one link.
    #[test]
    fn a_temporary_name_another_process_removed_first_leaves_the_seed() {
        let (_tmp, main, wt, _) = linked_worktree(&FILES);
        drop(open_fresh(&main).unwrap());
        RACE_UNLINK.with(|f| f.set(true));
        let seeded = seed(&wt);
        RACE_UNLINK.with(|f| f.set(false));
        assert_eq!(seeded, Seeded::Seeded);
        let target = derived_catalog_in(&wt);
        assert!(exists(&target));
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(std::fs::metadata(&target).unwrap().nlink(), 1);
        }
        assert!(seed_temporaries(&wt).is_empty());
        assert_eq!(
            opens_equal(&wt),
            Refresh::Updated {
                history: HistoryWork::Reused,
                work: RefreshWork::Incremental { reread: 0 },
            }
        );
    }

    // mutation: check only `derived.db`, not its side files, before seeding.
    #[test]
    fn no_seed_over_a_stale_wal() {
        let (_tmp, main, wt, _) = linked_worktree(&FILES);
        drop(open_fresh(&main).unwrap());
        let target = derived_catalog_in(&wt);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(side(&target, "-wal"), b"stale wal").unwrap();
        std::fs::write(side(&target, "-shm"), b"stale shm").unwrap();
        assert_eq!(seed(&wt), Seeded::TargetExists);
        assert!(!exists(&target));
        assert_eq!(std::fs::read(side(&target, "-wal")).unwrap(), b"stale wal");
        assert_eq!(std::fs::read(side(&target, "-shm")).unwrap(), b"stale shm");
        assert!(seed_temporaries(&wt).is_empty());
        opens_equal(&wt);
    }

    // mutation: rename the copy onto the target instead of linking it.
    #[test]
    fn seeding_never_replaces_an_index_that_appeared_meanwhile() {
        let (_tmp, main, wt, _) = linked_worktree(&FILES);
        drop(open_fresh(&main).unwrap());
        let target = derived_catalog_in(&wt);
        let repo = git2::Repository::open(&wt).unwrap();
        let appear = || std::fs::write(&target, b"another opener's index").unwrap();
        assert_eq!(
            seed_from_main_with(&repo, &wt, derived_catalog_in, &appear),
            Seeded::TargetExists
        );
        assert_eq!(std::fs::read(&target).unwrap(), b"another opener's index");
        assert!(seed_temporaries(&wt).is_empty());
        for suffix in ["-wal", "-shm", "-journal"] {
            assert!(!exists(&side(&target, suffix)), "{suffix}");
        }
    }

    // mutation: copy the source's file instead of reading it through SQLite.
    #[test]
    fn a_seed_taken_during_an_open_write_transaction_is_consistent() {
        let (_tmp, main, wt, _) = linked_worktree(&FILES);
        drop(open_fresh(&main).unwrap());
        let src = derived_catalog_in(&main);
        let writer = Connection::open(&src).unwrap();
        // A committed change that stays in the WAL (no checkpoint until the writer closes): the
        // copy must hold it. `root` is outside the dump, and the refresh rewrites it.
        writer.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
        writer
            .execute("UPDATE checkout SET root = '/committed/in/the/wal'", [])
            .unwrap();
        let committed = dump_all(&writer);
        // A one-page cache spills the uncommitted pages into the WAL before the commit.
        writer.pragma_update(None, "cache_size", 1).unwrap();
        writer.execute_batch("BEGIN IMMEDIATE").unwrap();
        writer.execute("DELETE FROM document", []).unwrap();
        let filler = "u".repeat(4000);
        for _ in 0..200 {
            writer
                .execute(
                    "INSERT INTO problem (kind, rel_paths) VALUES ('uncommitted', ?1)",
                    [&filler],
                )
                .unwrap();
        }
        let wal_len = std::fs::metadata(side(&src, "-wal")).unwrap().len();
        assert!(
            wal_len > 200 * 4000,
            "precondition: the uncommitted transaction spilled into the WAL ({wal_len} bytes)"
        );
        assert_eq!(seed(&wt), Seeded::Seeded);
        writer.execute_batch("ROLLBACK").unwrap();
        drop(writer);
        {
            let copy = Connection::open_with_flags(
                derived_catalog_in(&wt),
                OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .unwrap();
            assert_eq!(dump_all(&copy), committed);
            let root: String = copy
                .query_row("SELECT root FROM checkout", [], |r| r.get(0))
                .unwrap();
            assert_eq!(root, "/committed/in/the/wal");
        }
        assert_eq!(
            opens_equal(&wt),
            Refresh::Updated {
                history: HistoryWork::Reused,
                work: RefreshWork::Incremental { reread: 0 },
            }
        );
    }

    /// The copy of the seed on a real repository (Task 6 step 1): `VACUUM INTO` from a read-only
    /// connection against the online backup API. By hand, in a release build:
    /// `CODESCOUT_MEASURE_REPO=<scratch clone> cargo test --release --lib measure_seed_copy --
    /// --ignored --nocapture`. The clone must carry the committed ignore line
    /// `/.codescout/derived.db*`; the test builds its index when it has none, adds a linked
    /// worktree beside the clone (`<clone>/../seed-measure-wt-<nanos>`) to time the seed and the
    /// refresh after it, and refuses a path that holds this crate.
    #[test]
    #[ignore = "measurement: needs CODESCOUT_MEASURE_REPO, a scratch clone it may write to"]
    fn measure_seed_copy() {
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
        let start = Instant::now();
        let fresh = open_fresh(&root).unwrap();
        println!("open_fresh: {:?} {:?}", start.elapsed(), fresh.refresh);
        drop(fresh);
        let src = derived_catalog_in(&root);
        println!(
            "index size: {} bytes",
            std::fs::metadata(&src).unwrap().len()
        );
        let out = root.join(".codescout");
        let open_ro = || {
            let c = Connection::open_with_flags(
                &src,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )
            .unwrap();
            c.busy_timeout(Duration::from_secs(5)).unwrap();
            c
        };
        for round in 0..3 {
            let dst = out.join(format!("derived.db.vacuum-{round}"));
            let _ = std::fs::remove_file(&dst);
            let start = Instant::now();
            let c = open_ro();
            c.execute("VACUUM INTO ?1", [dst.to_str().unwrap()])
                .unwrap();
            drop(c);
            std::fs::File::open(&dst).unwrap().sync_all().unwrap();
            println!(
                "VACUUM INTO round {round}: {:?} ({} bytes)",
                start.elapsed(),
                std::fs::metadata(&dst).unwrap().len()
            );
            std::fs::remove_file(&dst).unwrap();

            let dst = out.join(format!("derived.db.backup-{round}"));
            let _ = std::fs::remove_file(&dst);
            let start = Instant::now();
            let c = open_ro();
            let mut d = Connection::open(&dst).unwrap();
            {
                let b = rusqlite::backup::Backup::new(&c, &mut d).unwrap();
                assert_eq!(b.step(-1).unwrap(), rusqlite::backup::StepResult::Done);
            }
            drop(d);
            drop(c);
            std::fs::File::open(&dst).unwrap().sync_all().unwrap();
            println!(
                "backup round {round}: {:?} ({} bytes)",
                start.elapsed(),
                std::fs::metadata(&dst).unwrap().len()
            );
            std::fs::remove_file(&dst).unwrap();
        }

        // The production path: a new linked worktree of the clone, seeded, then refreshed.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let wt = root
            .parent()
            .unwrap()
            .join(format!("seed-measure-wt-{nanos}"));
        git(
            &root,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                &format!("seed-measure-{nanos}"),
                wt.to_str().unwrap(),
            ],
        );
        let wt = std::fs::canonicalize(&wt).unwrap();
        let repo = git2::Repository::open(&wt).unwrap();
        let start = Instant::now();
        let seeded = seed_from_main(&repo, &wt, derived_catalog_in);
        println!("seed_from_main: {:?} {seeded:?}", start.elapsed());
        let start = Instant::now();
        let fresh = open_fresh(&wt).unwrap();
        println!(
            "first open_fresh of the seeded worktree: {:?} {:?}",
            start.elapsed(),
            fresh.refresh
        );
        drop(fresh);
        let start = Instant::now();
        let fresh = open_fresh(&wt).unwrap();
        println!(
            "second open_fresh of the worktree: {:?} {:?}",
            start.elapsed(),
            fresh.refresh
        );
    }
}
