//! The checkout guard: the refusals that run before the derived index (`.codescout/derived.db` in
//! a checkout), its vectors store or its build lock is opened for a write (E1-R12), which the
//! derived reader, the seed, the vectors store and the build lock run, and [`open_refusal`], the
//! text of an open that failed. Each refusal is one line and names no absolute path.

use std::path::Path;

use anyhow::{anyhow, bail, Result};

use super::schema::DERIVED_CATALOG_REL;

/// The line that makes git ignore the derived catalog and the three side files SQLite keeps beside
/// it.
pub(crate) const IGNORE_LINE: &str = "/.codescout/derived.db*";

/// Whether the repository at `git_root` has opted in to the derived read (E4a-R4, E4a-R17,
/// E4b2-R9): the root `.gitignore`, committed at `HEAD` or as it is in the checkout, has a line equal
/// to [`IGNORE_LINE`] once its trailing whitespace is trimmed. The line in the checkout counts before
/// its commit, so the first box write of a repository adds it and goes on
/// (`cli::boxes::files::add_opt_in`). `false` when neither has the line, and for a `git_root` with no
/// repository at it (git2's `NotFound`; the repository is opened at `git_root` itself, never searched
/// for upward).
///
/// The opt-in is that line, not what git ignores: libgit2's ignore rules also read the repository's
/// `info/exclude` and the machine's global excludes, and a server start or a broad `.codescout/*` is no
/// choice to keep an index in this repository.
///
/// A repository that git cannot open, or whose `HEAD` or committed `.gitignore` git cannot read,
/// for any other reason is a recoverable refusal: a fixed text with git2's class and code, never
/// git2's message (in a linked worktree the repository opens through the main checkout's `.git`,
/// so the message can name a path outside the git root).
pub(crate) fn opted_in(git_root: &Path) -> Result<bool> {
    opted_in_as(git_root, String::new, "this checkout")
}

/// [`opted_in`] for a member of an umbrella: a refusal starts `umbrella member `<name>`: ` (`name`
/// is called for a refusal only) and says "its checkout", where the session's own reads "this
/// checkout".
pub(crate) fn member_opted_in(git_root: &Path, name: impl Fn() -> String) -> Result<bool> {
    opted_in_as(
        git_root,
        || format!("umbrella member `{}`: ", name()),
        "its checkout",
    )
}

/// Whether `.gitignore`, whose bytes are `text`, has the line [`IGNORE_LINE`]. Compared as bytes, as git
/// reads the file: another line of it may be in any encoding.
fn has_ignore_line(text: &[u8]) -> bool {
    text.split(|&b| b == b'\n')
        .any(|line| line.trim_ascii_end() == IGNORE_LINE.as_bytes())
}

/// Whether the root `.gitignore` in the checkout at `git_root` has the line. Git reads no `.gitignore`
/// that is a link, so a link has not.
fn checkout_has_ignore_line(git_root: &Path) -> bool {
    let path = git_root.join(".gitignore");
    std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file())
        && crate::librarian::read_door::ReadDoor::new(vec![git_root.to_path_buf()])
            .bytes(&path)
            .is_ok_and(|bytes| has_ignore_line(&bytes))
}

/// Whether the opt-in of the repository at `git_root` stands only in the checkout: a commit of
/// `.gitignore` is still to carry it to every clone.
pub(crate) fn opt_in_is_uncommitted(git_root: &Path) -> bool {
    matches!(
        committed_opt_in(git_root, String::new, "this checkout"),
        Ok(Some(false))
    ) && checkout_has_ignore_line(git_root)
}

fn opted_in_as(git_root: &Path, lead: impl Fn() -> String, whose: &str) -> Result<bool> {
    Ok(match committed_opt_in(git_root, lead, whose)? {
        None => false,
        Some(committed) => committed || checkout_has_ignore_line(git_root),
    })
}

/// Whether the root `.gitignore` at `HEAD` has the line (an unborn `HEAD` has none); `None` when no
/// repository is at `git_root`.
fn committed_opt_in(
    git_root: &Path,
    lead: impl Fn() -> String,
    whose: &str,
) -> Result<Option<bool>> {
    use crate::librarian::tools::LibrarianRecoverableError;

    let refusal = |what: &str, e: &git2::Error| {
        LibrarianRecoverableError::new(format!(
            "{}git cannot {what} of {whose} (git2 error class {:?}, code {:?}), so it is not \
             known whether its documents are read from the derived index; repair the repository, \
             then retry",
            lead(),
            e.class(),
            e.code()
        ))
    };
    let repo = match git2::Repository::open(git_root) {
        Ok(repo) => repo,
        Err(e) if e.code() == git2::ErrorCode::NotFound => return Ok(None),
        Err(e) => return Err(refusal("open the repository", &e)),
    };
    let head = match repo.head() {
        Ok(head) => head,
        Err(e)
            if matches!(
                e.code(),
                git2::ErrorCode::UnbornBranch | git2::ErrorCode::NotFound
            ) =>
        {
            return Ok(Some(false))
        }
        Err(e) => return Err(refusal("read HEAD", &e)),
    };
    let tree = head
        .peel_to_tree()
        .map_err(|e| refusal("read the tree of HEAD", &e))?;
    // A committed `.gitignore` that is no file (a link, a folder) has no line that git reads.
    let committed = match tree.get_name(".gitignore") {
        Some(entry) if entry.kind() == Some(git2::ObjectType::Blob) => {
            let blob = repo
                .find_blob(entry.id())
                .map_err(|e| refusal("read the committed .gitignore", &e))?;
            has_ignore_line(blob.content())
        }
        _ => false,
    };
    Ok(Some(committed))
}

/// The derived catalog and its three side files, relative to the git root. SQLite opens a side file by
/// name, so a link or a tracked file at any of them is as unsafe as one at the catalog.
pub(crate) const CATALOG_NAMES: [&str; 4] = [
    ".codescout/derived.db",
    ".codescout/derived.db-wal",
    ".codescout/derived.db-shm",
    ".codescout/derived.db-journal",
];

/// The vectors sidecar and its three side files, relative to the git root; all under
/// [`IGNORE_LINE`]'s glob. Kept apart from [`CATALOG_NAMES`], which the seed and the catalog's
/// tests read as exactly `derived.db` and its side files.
pub(crate) const VECTORS_NAMES: [&str; 4] = [
    ".codescout/derived.db.vectors",
    ".codescout/derived.db.vectors-wal",
    ".codescout/derived.db.vectors-shm",
    ".codescout/derived.db.vectors-journal",
];

/// True when `canonical_dir`, the resolved `.codescout` of a checkout, is the one directory of that
/// name in the git root. A belt behind the link check: it needs `git_root` to be canonical.
fn catalog_dir_is_the_checkouts(git_root: &Path, canonical_dir: &Path) -> bool {
    canonical_dir == git_root.join(".codescout")
}

/// Refuse before anything is opened when a write of one of `names` could land outside the
/// checkout or on a committed file (E1-R12): a link at `.codescout`, a `.codescout` that is not a
/// directory or resolves to another directory, a link, a directory, a hard link (on Unix) or an
/// uninspectable file at one of `names` (a file and its side files), or one of `names` in the git
/// index (any stage). The ignore rules cannot see any of these: they match patterns only. A hard
/// link is a name for a file that another path also names, so a write through it changes that
/// other file (E1-R12 says "link"; a hard link is one). On a platform without a link count, a hard
/// link is not refused (see [`has_other_hard_links`]).
///
/// `what` names the file the caller writes (`the derived index`, `the vectors store`) in the refusals.
fn refuse_unsafe_paths(
    repo: &git2::Repository,
    git_root: &Path,
    names: &[&str],
    what: &str,
) -> Result<()> {
    let dir = git_root.join(".codescout");
    match std::fs::symlink_metadata(&dir) {
        Ok(meta) if meta.file_type().is_symlink() => bail!(
            ".codescout in this checkout is a link, and {what} is written only inside the \
             checkout. Replace the link with a directory, then run this again"
        ),
        Ok(meta) if !meta.is_dir() => bail!(
            ".codescout in this checkout is not a directory. Replace it with a directory, then \
             run this again"
        ),
        Ok(_) => {
            let canonical = std::fs::canonicalize(&dir)
                .map_err(|_| anyhow!(".codescout in this checkout cannot be resolved"))?;
            if !catalog_dir_is_the_checkouts(git_root, &canonical) {
                bail!(
                    ".codescout in this checkout resolves to another directory; {what} is \
                     written only inside the checkout"
                );
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => bail!(
            ".codescout in this checkout cannot be inspected: {}",
            e.kind()
        ),
    }
    for name in names.iter().copied() {
        match std::fs::symlink_metadata(git_root.join(name)) {
            Ok(meta) if meta.file_type().is_symlink() => bail!(
                "{name} is a link, and a write does not go through a link. Remove it, then run \
                 this again"
            ),
            Ok(meta) if meta.is_dir() => bail!(
                "{name} is a directory, and {what} is a file at that name. Remove the \
                 directory, then run this again"
            ),
            Ok(meta) if has_other_hard_links(&meta) => bail!(
                "{name} has more than one hard link, and a write would reach the same file under \
                 its other name. Remove it, then run this again"
            ),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => bail!("{name} cannot be inspected: {}", e.kind()),
        }
    }
    let index = repo
        .index()
        .map_err(|_| anyhow!("git cannot read the index of this checkout"))?;
    for name in names.iter().copied() {
        // Stage 0 is a tracked file; stages 1 to 3 are a conflicted merge entry.
        if (0..=3).any(|stage| index.get_path(Path::new(name), stage).is_some()) {
            bail!(
                "{name} is tracked by git, and a write would overwrite a committed file. Run git \
                 rm --cached {name}, commit, then run this again"
            );
        }
    }
    Ok(())
}

/// [`refuse_unsafe_paths`] for [`CATALOG_NAMES`]: the refusals before the checkout's derived
/// catalog is opened.
pub(crate) fn refuse_unsafe_catalog_path(repo: &git2::Repository, git_root: &Path) -> Result<()> {
    refuse_unsafe_paths(repo, git_root, &CATALOG_NAMES, "the derived index")
}

/// The file a cold open locks so that concurrent opens of one checkout build its index once
/// ([`BuildLock`](super::build_lock::BuildLock)), relative to the git root. Under [`IGNORE_LINE`]'s
/// glob, so git ignores it with the index. Kept apart from [`CATALOG_NAMES`], which the seed and the
/// catalog's tests read as exactly `derived.db` and its side files.
pub(crate) const BUILD_LOCK_NAME: &str = ".codescout/derived.db.build-lock";

/// [`refuse_unsafe_catalog_path`] for the build lock file ([`BUILD_LOCK_NAME`]): a link there would
/// make the open create and lock a file outside the checkout.
pub(crate) fn refuse_unsafe_build_lock_path(
    repo: &git2::Repository,
    git_root: &Path,
) -> Result<()> {
    refuse_unsafe_paths(repo, git_root, &[BUILD_LOCK_NAME], "the build lock")
}

/// The file the derived vectors phase locks so that only one vector reindex runs at a time per
/// checkout ([`VectorsLock`](super::build_lock::VectorsLock)), relative to the git root. Under
/// [`IGNORE_LINE`]'s glob, so git ignores it with the index.
pub(crate) const VECTORS_LOCK_NAME: &str = ".codescout/derived.db.vectors.lock";

/// The file that the one background sync locks while it waits for [`VECTORS_LOCK_NAME`]
/// ([`queue_for_vectors_lock`](super::build_lock::queue_for_vectors_lock)). Under
/// [`IGNORE_LINE`]'s glob.
pub(crate) const VECTORS_QUEUE_LOCK_NAME: &str = ".codescout/derived.db.vectors.queue.lock";

/// The two lock files of the derived vectors phase.
const VECTORS_LOCK_NAMES: [&str; 2] = [VECTORS_LOCK_NAME, VECTORS_QUEUE_LOCK_NAME];

/// [`refuse_unsafe_catalog_path`] for the vectors lock files ([`VECTORS_LOCK_NAMES`]): a link there
/// would make the reindex create and lock a file outside the checkout.
pub(crate) fn refuse_unsafe_vectors_lock_path(
    repo: &git2::Repository,
    git_root: &Path,
) -> Result<()> {
    refuse_unsafe_paths(repo, git_root, &VECTORS_LOCK_NAMES, "the vectors lock")
}

/// [`refuse_unsafe_catalog_path`] for the vectors sidecar and its side files ([`VECTORS_NAMES`]).
pub(crate) fn refuse_unsafe_vectors_path(repo: &git2::Repository, git_root: &Path) -> Result<()> {
    refuse_unsafe_paths(repo, git_root, &VECTORS_NAMES, "the vectors store")
}

/// True when the file has another name. On a platform without a link count in its metadata the
/// answer is always `false`: a hard link at the catalog is not refused there (known gap).
fn has_other_hard_links(meta: &std::fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.nlink() > 1
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        false
    }
}

/// Refuse unless git ignores the derived index and its three side files, from any source
/// (`.gitignore`, the repository's `info/exclude`, `core.excludesFile`). A build writes them in the
/// working tree, and a file that git does not ignore can be committed by the next `git add -A`.
pub(crate) fn refuse_unless_ignored(repo: &git2::Repository) -> Result<()> {
    refuse_names_unless_ignored(repo, &CATALOG_NAMES)
}

/// [`refuse_unless_ignored`] for the vectors sidecar and its side files ([`VECTORS_NAMES`]); the
/// same [`IGNORE_LINE`] covers them.
pub(crate) fn refuse_vectors_unless_ignored(repo: &git2::Repository) -> Result<()> {
    refuse_names_unless_ignored(repo, &VECTORS_NAMES)
}

/// [`refuse_unless_ignored`] for [`VECTORS_LOCK_NAMES`]; the same [`IGNORE_LINE`] covers them.
pub(crate) fn refuse_vectors_lock_unless_ignored(repo: &git2::Repository) -> Result<()> {
    refuse_names_unless_ignored(repo, &VECTORS_LOCK_NAMES)
}

fn refuse_names_unless_ignored(repo: &git2::Repository, names: &[&str]) -> Result<()> {
    for name in names.iter().copied() {
        let ignored = repo.is_path_ignored(name).map_err(|_| {
            anyhow!("git cannot tell whether {DERIVED_CATALOG_REL} is ignored in this checkout")
        })?;
        if !ignored {
            bail!(
                "git does not ignore {DERIVED_CATALOG_REL} and its side files in this checkout, \
                 and codescout writes them there. Add the line {IGNORE_LINE} to .gitignore or to the \
                 repository's info/exclude (git rev-parse --git-path info/exclude prints it), then \
                 run this again"
            );
        }
    }
    Ok(())
}

/// Why the derived catalog could not be opened, on one line that names no absolute path: the text
/// of `schema::open` names the file as the caller spelled it.
pub(crate) fn open_refusal(e: &rusqlite::Error) -> anyhow::Error {
    use rusqlite::ErrorCode;
    match e.sqlite_error_code() {
        Some(ErrorCode::NotADatabase) => anyhow!(
            "{DERIVED_CATALOG_REL} is not a derived index: it is not a database, or it holds \
             another database's tables. Move it away, then run this again"
        ),
        Some(ErrorCode::SchemaChanged) => {
            anyhow!("{DERIVED_CATALOG_REL} was made by a newer codescout than this one")
        }
        Some(ErrorCode::CannotOpen) => anyhow!(
            "{DERIVED_CATALOG_REL} cannot be created or opened: check that this checkout's \
             .codescout directory is writable"
        ),
        Some(code) => anyhow!("{DERIVED_CATALOG_REL} cannot be opened: {code:?}"),
        None => anyhow!("{DERIVED_CATALOG_REL} cannot be opened"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::derived::testkit::{repo_with, FILE};

    // mutation: return `true`.
    #[test]
    fn the_catalog_directory_must_be_the_checkouts_own() {
        assert!(catalog_dir_is_the_checkouts(
            Path::new("/r"),
            Path::new("/r/.codescout")
        ));
        assert!(!catalog_dir_is_the_checkouts(
            Path::new("/r"),
            Path::new("/elsewhere/.codescout")
        ));
        assert!(!catalog_dir_is_the_checkouts(
            Path::new("/r"),
            Path::new("/r/sub/.codescout")
        ));
    }

    // mutation: change a name or the ignore line without the other (each follows the one path).
    #[test]
    fn the_catalog_names_and_the_ignore_line_follow_the_one_relative_path() {
        assert_eq!(CATALOG_NAMES[0], DERIVED_CATALOG_REL);
        // The files SQLite keeps beside a database while a process has it open or after one
        // stopped without closing it.
        let sides: Vec<String> = ["-wal", "-shm", "-journal"]
            .iter()
            .map(|suffix| format!("{DERIVED_CATALOG_REL}{suffix}"))
            .collect();
        assert_eq!(&CATALOG_NAMES[1..], sides.as_slice());
        assert_eq!(IGNORE_LINE, format!("/{DERIVED_CATALOG_REL}*"));
    }

    /// The refusals name what the caller writes: a directory at a vectors name is "the vectors
    /// store", one at the catalog name is "the derived index".
    #[test]
    fn a_refusal_names_what_the_caller_writes() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let repo = repo_with(&root, &[("a.md", FILE, b"# A\n")]);
        std::fs::create_dir_all(root.join(VECTORS_NAMES[0])).unwrap();
        std::fs::create_dir_all(root.join(CATALOG_NAMES[0])).unwrap();
        let vectors = refuse_unsafe_vectors_path(&repo, &root)
            .unwrap_err()
            .to_string();
        assert_eq!(
            vectors,
            ".codescout/derived.db.vectors is a directory, and the vectors store is a file at \
             that name. Remove the directory, then run this again"
        );
        let catalog = refuse_unsafe_catalog_path(&repo, &root)
            .unwrap_err()
            .to_string();
        assert_eq!(
            catalog,
            ".codescout/derived.db is a directory, and the derived index is a file at that \
             name. Remove the directory, then run this again"
        );
    }

    // mutation: change one character of the `.gitignore` line or of `IGNORE_LINE`.
    #[test]
    fn the_repositorys_gitignore_holds_the_ignore_line() {
        let gitignore = include_str!("../../../.gitignore");
        assert!(
            gitignore.lines().any(|line| line == IGNORE_LINE),
            "the root .gitignore has no line equal to {IGNORE_LINE}: the derived index refuses \
             this repository until git ignores it"
        );
    }

    // mutation: treat an error other than NotFound at `.codescout` as "absent".
    #[cfg(unix)]
    #[test]
    fn a_codescout_that_cannot_be_inspected_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        use std::path::PathBuf;
        struct Restore(PathBuf);
        impl Drop for Restore {
            fn drop(&mut self) {
                let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
            }
        }
        let repo_dir = tempfile::tempdir().unwrap();
        let repo = repo_with(repo_dir.path(), &[("a.md", FILE, b"# A\n")]);
        // A root that cannot be searched: its `.codescout` entry cannot be inspected.
        let locked_dir = tempfile::tempdir().unwrap();
        let locked = std::fs::canonicalize(locked_dir.path()).unwrap();
        let _restore = Restore(locked.clone());
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        let denied = std::fs::symlink_metadata(locked.join(".codescout"))
            .is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied);
        if !denied {
            return; // running as root: a mode does not stop the stat
        }

        let err = refuse_unsafe_catalog_path(&repo, &locked).unwrap_err();
        assert_eq!(
            err.to_string(),
            ".codescout in this checkout cannot be inspected: permission denied"
        );
    }

    /// A one-commit checkout at a canonical root with an empty `.codescout`, and git's global
    /// excludes pointed at an empty file, so only the rules a test writes count.
    fn checkout() -> (tempfile::TempDir, std::path::PathBuf, git2::Repository) {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let repo = repo_with(&root, &[("a.md", FILE, b"# A\n")]);
        let empty = root.join(".git/no-global-excludes");
        std::fs::write(&empty, "").unwrap();
        repo.config()
            .unwrap()
            .set_str("core.excludesFile", empty.to_str().unwrap())
            .unwrap();
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        (dir, root, repo)
    }

    /// The refusal `refuse_unsafe_catalog_path` gives for `root`.
    fn unsafe_refusal(repo: &git2::Repository, root: &Path) -> String {
        refuse_unsafe_catalog_path(repo, root)
            .expect_err("the path is refused")
            .to_string()
    }

    // mutation: drop the directory link check, or the `is_dir` arm for `.codescout`.
    #[cfg(unix)]
    #[test]
    fn a_codescout_that_is_a_link_or_a_file_is_refused() {
        let (_dir, root, repo) = checkout();
        let outside = tempfile::tempdir().unwrap();
        let codescout = root.join(".codescout");
        std::fs::remove_dir(&codescout).unwrap();
        std::os::unix::fs::symlink(outside.path(), &codescout).unwrap();
        assert_eq!(
            unsafe_refusal(&repo, &root),
            ".codescout in this checkout is a link, and the derived index is written only inside \
             the checkout. Replace the link with a directory, then run this again"
        );

        std::fs::remove_file(&codescout).unwrap();
        std::fs::write(&codescout, b"not a directory").unwrap();
        assert_eq!(
            unsafe_refusal(&repo, &root),
            ".codescout in this checkout is not a directory. Replace it with a directory, then \
             run this again"
        );
        assert_eq!(std::fs::read(&codescout).unwrap(), b"not a directory");
    }

    // mutation: check the catalog file only, not its side files (a side-file name passes).
    #[cfg(unix)]
    #[test]
    fn a_link_or_a_hard_link_at_any_catalog_name_is_refused() {
        for name in CATALOG_NAMES {
            let (_dir, root, repo) = checkout();
            let outside = tempfile::tempdir().unwrap();
            let target = outside.path().join("target");
            std::os::unix::fs::symlink(&target, root.join(name)).unwrap();
            assert_eq!(
                unsafe_refusal(&repo, &root),
                format!(
                    "{name} is a link, and a write does not go through a link. Remove it, then \
                     run this again"
                )
            );
            std::fs::remove_file(root.join(name)).unwrap();

            std::fs::write(&target, b"outside").unwrap();
            if std::fs::hard_link(&target, root.join(name)).is_err() {
                continue; // the file systems refuse a hard link across them
            }
            assert_eq!(
                unsafe_refusal(&repo, &root),
                format!(
                    "{name} has more than one hard link, and a write would reach the same file \
                     under its other name. Remove it, then run this again"
                )
            );
            assert_eq!(std::fs::read(&target).unwrap(), b"outside");
        }
    }

    // mutation: treat an error other than NotFound at a catalog name as "absent".
    #[cfg(unix)]
    #[test]
    fn a_catalog_name_that_cannot_be_inspected_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        struct Restore(std::path::PathBuf);
        impl Drop for Restore {
            fn drop(&mut self) {
                let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
            }
        }
        let (_dir, root, repo) = checkout();
        let codescout = root.join(".codescout");
        let _restore = Restore(codescout.clone());
        std::fs::set_permissions(&codescout, std::fs::Permissions::from_mode(0o000)).unwrap();
        let denied = std::fs::symlink_metadata(root.join(CATALOG_NAMES[0]))
            .is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied);
        if !denied {
            return; // running as root: a mode does not stop the stat
        }
        assert_eq!(
            unsafe_refusal(&repo, &root),
            ".codescout/derived.db cannot be inspected: permission denied"
        );
    }

    // mutation: limit the index check to the first name, or read stage 0 of the index only.
    #[test]
    fn a_tracked_or_conflicted_catalog_name_is_refused() {
        for name in CATALOG_NAMES {
            let (_dir, root, repo) = checkout();
            std::fs::write(root.join(name), b"committed").unwrap();
            let mut index = repo.index().unwrap();
            index.add_path(Path::new(name)).unwrap();
            index.write().unwrap();
            assert_eq!(
                unsafe_refusal(&repo, &root),
                format!(
                    "{name} is tracked by git, and a write would overwrite a committed file. Run \
                     git rm --cached {name}, commit, then run this again"
                )
            );
            assert_eq!(std::fs::read(root.join(name)).unwrap(), b"committed");
        }

        // A merge that stopped on the catalog leaves it at stages 2 and 3 and no stage 0.
        let (_dir, root, repo) = checkout();
        let mut index = repo.index().unwrap();
        for (stage, bytes) in [(2u16, &b"ours"[..]), (3, b"theirs")] {
            index
                .add(&git2::IndexEntry {
                    ctime: git2::IndexTime::new(0, 0),
                    mtime: git2::IndexTime::new(0, 0),
                    dev: 0,
                    ino: 0,
                    mode: 0o100644,
                    uid: 0,
                    gid: 0,
                    file_size: bytes.len() as u32,
                    id: repo.blob(bytes).unwrap(),
                    flags: stage << 12,
                    flags_extended: 0,
                    path: DERIVED_CATALOG_REL.as_bytes().to_vec(),
                })
                .unwrap();
        }
        index.write().unwrap();
        let index = repo.index().unwrap();
        let stages: Vec<i32> = (0..=3)
            .filter(|s| index.get_path(Path::new(DERIVED_CATALOG_REL), *s).is_some())
            .collect();
        assert_eq!(stages, [2, 3], "the index holds a conflict and no stage 0");
        assert!(
            unsafe_refusal(&repo, &root).starts_with(
                ".codescout/derived.db is tracked by git, and a write would overwrite"
            ),
            "{}",
            unsafe_refusal(&repo, &root)
        );
    }

    // mutation: check `derived.db` only, not its side files; read a git error as "ignored".
    #[test]
    fn the_catalog_and_every_side_file_must_be_ignored_and_a_git_error_is_refused() {
        let (_dir, root, repo) = checkout();
        let not_ignored = "git does not ignore .codescout/derived.db and its side files in this \
                           checkout, and codescout writes them there. Add the line \
                           /.codescout/derived.db* to .gitignore or to the repository's \
                           info/exclude (git rev-parse --git-path info/exclude prints it), then \
                           run this again";
        let refusal = |repo: &git2::Repository| {
            refuse_unless_ignored(repo)
                .expect_err("not ignored")
                .to_string()
        };
        // No rule at all.
        assert_eq!(refusal(&repo), not_ignored);
        // A rule for the file alone: its side files are not ignored.
        let exclude = root.join(".git/info/exclude");
        std::fs::create_dir_all(exclude.parent().unwrap()).unwrap();
        std::fs::write(&exclude, "/.codescout/derived.db\n").unwrap();
        let repo = git2::Repository::open(&root).unwrap();
        assert_eq!(refusal(&repo), not_ignored);
        // The line the refusal names, in the repository's own `info/exclude`.
        std::fs::write(&exclude, format!("{IGNORE_LINE}\n")).unwrap();
        let repo = git2::Repository::open(&root).unwrap();
        refuse_unless_ignored(&repo).expect("the line ignores all four names");

        // libgit2 reads `core.ignorecase` for every ignore lookup and fails on a value that is
        // not a boolean.
        repo.config()
            .unwrap()
            .set_str("core.ignorecase", "maybe")
            .unwrap();
        let repo = git2::Repository::open(&root).unwrap();
        assert_eq!(
            refusal(&repo),
            "git cannot tell whether .codescout/derived.db is ignored in this checkout"
        );
    }

    // mutation: rename a name of `VECTORS_LOCK_NAMES` out of `IGNORE_LINE`'s glob.
    #[test]
    fn the_vectors_lock_names_are_under_the_ignore_line_and_ignored_by_git() {
        let glob_prefix = IGNORE_LINE.trim_start_matches('/').trim_end_matches('*');

        let (_dir, root, _repo) = checkout();
        let exclude = root.join(".git/info/exclude");
        std::fs::create_dir_all(exclude.parent().unwrap()).unwrap();
        std::fs::write(&exclude, format!("{IGNORE_LINE}\n")).unwrap();
        let repo = git2::Repository::open(&root).unwrap();
        for name in VECTORS_LOCK_NAMES {
            assert!(
                name.starts_with(glob_prefix),
                "{name} must match {IGNORE_LINE}"
            );
            assert!(
                repo.is_path_ignored(name).unwrap(),
                "{name} must be ignored by {IGNORE_LINE}"
            );
        }
    }

    #[test]
    fn refuse_unsafe_vectors_lock_path_refuses_directory_and_tracked_file() {
        let (_dir, root, repo) = checkout();
        std::fs::create_dir_all(root.join(VECTORS_LOCK_NAME)).unwrap();
        let err = refuse_unsafe_vectors_lock_path(&repo, &root)
            .unwrap_err()
            .to_string();
        assert_eq!(
            err,
            ".codescout/derived.db.vectors.lock is a directory, and the vectors lock is a file \
             at that name. Remove the directory, then run this again"
        );

        std::fs::remove_dir(root.join(VECTORS_LOCK_NAME)).unwrap();
        std::fs::write(root.join(VECTORS_LOCK_NAME), b"").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new(VECTORS_LOCK_NAME)).unwrap();
        index.write().unwrap();
        let err = refuse_unsafe_vectors_lock_path(&repo, &root)
            .unwrap_err()
            .to_string();
        assert!(
            err.starts_with(".codescout/derived.db.vectors.lock is tracked by git"),
            "{err}"
        );
    }
}
