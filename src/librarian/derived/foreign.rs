//! A read of the derived index of another checkout that writes nothing there.
//!
//! The index of the checkout being read is opened `immutable=1`: SQLite reads the main file
//! only, takes no lock and creates no `-shm` or `-wal` file, so the open works in a folder the
//! user cannot write to and leaves every file of that checkout as it was. The price is that rows
//! still in the write-ahead log are not seen: the view is the last checkpointed commit.
//! [`schema::open`] is never called here, because it creates the file, switches it to WAL and may
//! empty an index of an older schema.

use std::path::Path;

use rusqlite::{Connection, OpenFlags};

use super::schema::{derived_catalog_in, SCHEMA_VERSION};

/// The derived index of another checkout, opened for reading only.
pub(crate) struct Foreign {
    /// The read-only connection. Its view is the main index file, as of the last checkpoint.
    pub conn: Connection,
    /// The name the index holds for the checkout (`repo_name` of its `checkout` row).
    pub repo_name: String,
    /// The commit the index was built at (`commit_sha` of its `checkout` row).
    pub commit_sha: String,
}

/// Why the index of a checkout is not served: a fixed text that names no path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotServed(pub String);

impl std::fmt::Display for NotServed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

const NO_INDEX: &str = "no derived index";
const NOT_AN_INDEX: &str = "not a derived index";
const OTHER_SCHEMA: &str = "index of another schema";
const UNREADABLE: &str = "index could not be read";

fn not_served(reason: &str) -> NotServed {
    NotServed(reason.to_owned())
}

/// Open the derived index of the checkout at `git_root` for reading, writing nothing.
///
/// Served only when `<git_root>/.codescout/derived.db` is a regular file, a SQLite database whose
/// `user_version` is this build's [`SCHEMA_VERSION`] and which holds a `checkout` row. Every other
/// state is a [`NotServed`] with a fixed text, never a path.
pub(crate) fn open(git_root: &Path) -> Result<Foreign, NotServed> {
    let path = derived_catalog_in(git_root);
    match std::fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return Err(not_served(NOT_AN_INDEX)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(not_served(NO_INDEX)),
        Err(_) => return Err(not_served(UNREADABLE)),
    }
    let conn = open_immutable(&path)?;
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(|e| classify(&e))?;
    if version == 0 {
        return Err(not_served(NOT_AN_INDEX));
    }
    if version != SCHEMA_VERSION {
        return Err(not_served(OTHER_SCHEMA));
    }
    let (repo_name, commit_sha) = conn
        .query_row("SELECT repo_name, commit_sha FROM checkout", [], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(|_| not_served(UNREADABLE))?;
    Ok(Foreign {
        conn,
        repo_name,
        commit_sha,
    })
}

/// The index file at `path` as a read-only, immutable connection.
fn open_immutable(path: &Path) -> Result<Connection, NotServed> {
    let mut url = url::Url::from_file_path(path).map_err(|()| not_served(UNREADABLE))?;
    url.set_query(Some("immutable=1"));
    Connection::open_with_flags(
        url.as_str(),
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| classify(&e))
}

/// A file SQLite reads as no database is "not a derived index"; any other failure is unreadable.
fn classify(e: &rusqlite::Error) -> NotServed {
    match e {
        rusqlite::Error::SqliteFailure(f, _)
            if f.code == rusqlite::ffi::ErrorCode::NotADatabase =>
        {
            not_served(NOT_AN_INDEX)
        }
        _ => not_served(UNREADABLE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::derived::{reader, testkit};

    /// A checkout named `target` whose index is built.
    fn target() -> (tempfile::TempDir, std::path::PathBuf) {
        let (tmp, root) = testkit::opted_in(&[
            (".codescout/repo.toml", "name = \"target\"\n"),
            ("docs/a.md", "# A\n"),
        ]);
        drop(reader::open_fresh(&root).unwrap());
        (tmp, root)
    }

    fn head_sha(root: &Path) -> String {
        let repo = git2::Repository::open(root).unwrap();
        let id = repo.head().unwrap().peel_to_commit().unwrap().id();
        id.to_string()
    }

    /// `(name, len, mtime)` of every entry of `<root>/.codescout/`, sorted.
    fn listing(root: &Path) -> Vec<(String, u64, std::time::SystemTime)> {
        let mut out: Vec<_> = std::fs::read_dir(root.join(".codescout"))
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                let m = e.metadata().unwrap();
                (
                    e.file_name().to_string_lossy().into_owned(),
                    m.len(),
                    m.modified().unwrap(),
                )
            })
            .collect();
        out.sort();
        out
    }

    #[test]
    fn open_names_the_repository_and_the_commit() {
        let (_tmp, root) = target();
        let foreign = open(&root).unwrap();
        assert_eq!(foreign.repo_name, "target");
        assert_eq!(foreign.commit_sha.len(), 40);
        assert_eq!(foreign.commit_sha, head_sha(&root));
    }

    #[test]
    fn open_changes_nothing_in_the_target() {
        let (_tmp, root) = target();
        let before = listing(&root);
        let foreign = open(&root).unwrap();
        assert_eq!(listing(&root), before, "files changed while open");
        drop(foreign);
        let after = listing(&root);
        assert_eq!(after, before, "files changed after drop");
        assert!(
            after
                .iter()
                .all(|(n, _, _)| !n.ends_with("-wal") && !n.ends_with("-shm")),
            "a WAL side file exists: {after:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_target_folder_the_user_cannot_write_is_served() {
        use std::os::unix::fs::PermissionsExt;

        /// Restores the mode so the temp dir can be removed.
        struct Restore(std::path::PathBuf);
        impl Drop for Restore {
            fn drop(&mut self) {
                let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
            }
        }

        let (_tmp, root) = target();
        let dir = root.join(".codescout");
        let _restore = Restore(dir.clone());
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let probe = dir.join("probe");
        if std::fs::write(&probe, b"x").is_ok() {
            let _ = std::fs::remove_file(&probe);
            eprintln!("skipped: the mode 555 does not bind this user (root)");
            return;
        }
        assert!(open(&root).is_ok());
    }

    #[test]
    fn an_absent_index_is_not_served() {
        let (_tmp, root) = target();
        std::fs::remove_file(root.join(".codescout/derived.db")).unwrap();
        let err = open(&root).err().expect("not served");
        assert!(err.to_string().contains("no derived index"), "{err}");
        assert!(!err.to_string().contains(root.to_str().unwrap()), "{err}");
    }

    #[test]
    fn a_file_that_is_not_an_index_is_not_served() {
        let (_tmp, root) = target();
        std::fs::write(
            root.join(".codescout/derived.db"),
            "this is plain text and not a sqlite database file at all, 64 bytes".as_bytes(),
        )
        .unwrap();
        let err = open(&root).err().expect("not served");
        assert!(err.to_string().contains("not a derived index"), "{err}");
        assert!(!err.to_string().contains(root.to_str().unwrap()), "{err}");
    }

    #[test]
    fn a_newer_schema_is_not_served() {
        let (_tmp, root) = target();
        let path = root.join(".codescout/derived.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
                .unwrap();
        }
        let err = open(&root).err().expect("not served");
        assert!(err.to_string().contains("schema"), "{err}");
        assert!(!err.to_string().contains(root.to_str().unwrap()), "{err}");
    }

    #[test]
    fn rows_still_in_the_wal_are_not_seen() {
        let (_tmp, root) = target();
        let old = head_sha(&root);
        let writer = Connection::open(root.join(".codescout/derived.db")).unwrap();
        writer.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
        writer
            .execute("UPDATE checkout SET commit_sha = ?1", [&"f".repeat(40)])
            .unwrap();
        let foreign = open(&root).unwrap();
        assert_eq!(foreign.commit_sha, old);
        drop(writer);
    }

    #[test]
    fn a_path_with_uri_metacharacters_is_served() {
        let tmp = tempfile::tempdir().unwrap();
        let odd = tmp.path().join("a b%41?c#d");
        std::fs::create_dir_all(&odd).unwrap();
        let (_t, root) = target();
        std::fs::create_dir_all(odd.join(".codescout")).unwrap();
        std::fs::copy(
            root.join(".codescout/derived.db"),
            odd.join(".codescout/derived.db"),
        )
        .unwrap();
        assert_eq!(open(&odd).unwrap().repo_name, "target");
    }
}
