//! A read of the derived index of another checkout that writes nothing there.
//!
//! The index of the checkout being read is opened `immutable=1`: SQLite reads the main file
//! only, takes no lock and creates no `-shm` or `-wal` file, so the open works in a folder the
//! user cannot write to and leaves every file of that checkout as it was. The price is that rows
//! still in the write-ahead log are not seen: the view is the last checkpointed commit. While the
//! owner of the index checkpoints, an immutable reader can read a torn file and SQLite may then
//! return wrong rows without an error, so a caller treats a missing answer as uncertain and
//! confirms it by a second read.
//! [`schema::open`] is never called here, because it creates the file, switches it to WAL and may
//! empty an index of an older schema.

use std::path::Path;

use rusqlite::{Connection, OpenFlags};

use super::schema::{derived_catalog_in, SCHEMA_VERSION};
use crate::librarian::identity::key::Key;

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
    let path = std::path::absolute(path).map_err(|_| not_served(UNREADABLE))?;
    let mut url = url::Url::from_file_path(&path).map_err(|()| not_served(UNREADABLE))?;
    url.set_query(Some("immutable=1"));
    Connection::open_with_flags(
        url.as_str(),
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| classify(&e))
}

/// What a key (and a token) names in an index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lookup {
    /// One document holds the key, and, when a token was asked, exactly one document defines it.
    Found,
    /// No document holds the key.
    NoKey,
    /// More than one document holds the key, or the index records a `duplicate_key` for it.
    AmbiguousKey,
    /// One document holds the key and neither it nor a document the key owns defines the token.
    NoToken,
    /// More than one document that the key names or owns defines the token.
    AmbiguousToken,
}

/// Look `key` up in the index of `conn`, and `token` as the home resolver does: the token is
/// defined by the document that holds the key or by a document the key owns (`owner_key`).
///
/// Reads `document`, `problem` and `entry` only.
pub(crate) fn lookup(
    conn: &Connection,
    key: &Key,
    token: Option<&str>,
) -> rusqlite::Result<Lookup> {
    let mut stmt = conn.prepare("SELECT rel_path FROM document WHERE \"key\" = ?1 LIMIT 2")?;
    let holders: Vec<String> = stmt
        .query_map([key.as_str()], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let collision: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM problem WHERE kind = 'duplicate_key' AND \"key\" = ?1)",
        [key.as_str()],
        |r| r.get(0),
    )?;
    if collision || holders.len() > 1 {
        return Ok(Lookup::AmbiguousKey);
    }
    let Some(rel_path) = holders.first() else {
        return Ok(Lookup::NoKey);
    };
    let Some(token) = token else {
        return Ok(Lookup::Found);
    };
    let defined: i64 = conn.query_row(
        "SELECT count(*) FROM (\
           SELECT d.rel_path FROM document d JOIN entry e ON e.rel_path = d.rel_path \
             WHERE e.token = ?2 AND (d.rel_path = ?1 OR d.owner_key = ?3) \
           GROUP BY d.rel_path)",
        rusqlite::params![rel_path, token, key.as_str()],
        |r| r.get(0),
    )?;
    Ok(match defined {
        0 => Lookup::NoToken,
        1 => Lookup::Found,
        _ => Lookup::AmbiguousToken,
    })
}

/// The commit `HEAD` of the checkout at `git_root`, read from its repository; `None` on any error.
pub(crate) fn head_sha(git_root: &Path) -> Option<String> {
    let repo = git2::Repository::open(git_root).ok()?;
    let id = repo.head().ok()?.peel_to_commit().ok()?.id();
    Some(id.to_string())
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
    use crate::librarian::identity::key::Key;

    /// A checkout named `target` whose index is built.
    fn target() -> (tempfile::TempDir, std::path::PathBuf) {
        let (tmp, root) = testkit::opted_in(&[
            (".codescout/repo.toml", "name = \"target\"\n"),
            ("docs/a.md", "# A\n"),
        ]);
        drop(reader::open_fresh(&root).unwrap());
        (tmp, root)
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
        let dir = std::fs::metadata(root.join(".codescout")).unwrap();
        out.push((".".to_owned(), 0, dir.modified().unwrap()));
        out
    }

    fn key(s: &str) -> Key {
        Key::parse(s).unwrap()
    }

    /// Two documents (`alpha`, `beta`); `alpha` holds the entry `F-3`.
    fn two_documents() -> testkit::Built {
        testkit::build_files(&[
            ("docs/alpha.md", "## F-3 — first\n\ntext\n"),
            ("docs/trackers/beta.md", "# Beta\n"),
        ])
    }

    #[test]
    fn a_document_key_is_found() {
        let b = two_documents();
        assert_eq!(lookup(&b.conn, &key("alpha"), None).unwrap(), Lookup::Found);
        assert_eq!(lookup(&b.conn, &key("beta"), None).unwrap(), Lookup::Found);
    }

    #[test]
    fn an_unknown_key_is_no_key() {
        let b = two_documents();
        assert_eq!(lookup(&b.conn, &key("gamma"), None).unwrap(), Lookup::NoKey);
        assert_eq!(
            lookup(&b.conn, &key("gamma"), Some("F-3")).unwrap(),
            Lookup::NoKey
        );
    }

    #[test]
    fn a_token_of_the_document_is_found() {
        let b = two_documents();
        assert_eq!(
            lookup(&b.conn, &key("alpha"), Some("F-3")).unwrap(),
            Lookup::Found
        );
    }

    #[test]
    fn an_unknown_token_is_no_token() {
        let b = two_documents();
        assert_eq!(
            lookup(&b.conn, &key("alpha"), Some("F-9")).unwrap(),
            Lookup::NoToken
        );
        assert_eq!(
            lookup(&b.conn, &key("beta"), Some("F-3")).unwrap(),
            Lookup::NoToken,
            "the token belongs to another document"
        );
    }

    #[test]
    fn a_key_that_two_documents_hold_is_ambiguous() {
        let b = testkit::build_files(&[
            ("docs/alpha.md", "## F-3 — first\n"),
            ("docs/x/alpha.md", "# Alpha two\n"),
        ]);
        let problems: i64 = b
            .conn
            .query_row(
                "SELECT count(*) FROM problem WHERE kind = 'duplicate_key' AND \"key\" = 'alpha'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(problems, 1, "precondition: the index records the collision");
        assert_eq!(
            lookup(&b.conn, &key("alpha"), None).unwrap(),
            Lookup::AmbiguousKey
        );
        assert_eq!(
            lookup(&b.conn, &key("alpha"), Some("F-3")).unwrap(),
            Lookup::AmbiguousKey
        );
    }

    /// A folder index `frictions` that defines `FR-1`, two entry documents it owns and a second
    /// folder index `other` that owns one document.
    fn owned() -> testkit::Built {
        testkit::build_files(&[
            ("docs/frictions/README.md", "# Frictions\n\n## FR-1 — one\n"),
            ("docs/frictions/2026-10-01-fr-three.md", "## FR-3 — three\n"),
            ("docs/frictions/2026-11-11-fr-two.md", "## FR-2 — two\n"),
            ("docs/other/README.md", "# Other\n"),
            ("docs/other/2026-01-01-o.md", "## O-1 — o\n"),
        ])
    }

    #[test]
    fn a_token_defined_only_in_an_owned_document_is_found() {
        let b = owned();
        assert_eq!(
            lookup(&b.conn, &key("frictions"), Some("FR-3")).unwrap(),
            Lookup::Found
        );
        assert_eq!(
            lookup(&b.conn, &key("frictions"), Some("FR-2")).unwrap(),
            Lookup::Found
        );
        assert_eq!(
            lookup(&b.conn, &key("frictions"), Some("FR-1")).unwrap(),
            Lookup::Found,
            "the keyed document itself"
        );
    }

    #[test]
    fn a_token_in_two_owned_documents_is_ambiguous() {
        let b = testkit::build_files(&[
            ("docs/logs/README.md", "# Logs\n"),
            ("docs/logs/a-log.md", "## F-1 — a\n"),
            ("docs/logs/b-log.md", "## F-1 — b\n"),
        ]);
        assert_eq!(
            lookup(&b.conn, &key("logs"), Some("F-1")).unwrap(),
            Lookup::AmbiguousToken
        );
    }

    #[test]
    fn a_token_in_the_keyed_document_and_an_owned_one_is_ambiguous() {
        let b = testkit::build_files(&[
            ("docs/logs/README.md", "# Logs\n\n## F-1 — index\n"),
            ("docs/logs/a-log.md", "## F-1 — a\n"),
        ]);
        assert_eq!(
            lookup(&b.conn, &key("logs"), Some("F-1")).unwrap(),
            Lookup::AmbiguousToken
        );
    }

    #[test]
    fn a_token_of_a_document_owned_by_another_key_is_no_token() {
        let b = owned();
        assert_eq!(
            lookup(&b.conn, &key("other"), Some("FR-2")).unwrap(),
            Lookup::NoToken
        );
        assert_eq!(
            lookup(&b.conn, &key("frictions"), Some("O-1")).unwrap(),
            Lookup::NoToken
        );
    }

    #[test]
    fn a_collision_problem_row_alone_makes_the_key_ambiguous() {
        let b = two_documents();
        b.conn
            .execute(
                "INSERT INTO problem (kind, \"key\", rel_paths, origin) \
                 VALUES ('duplicate_key', 'alpha', '[]', 'x')",
                [],
            )
            .unwrap();
        assert_eq!(
            lookup(&b.conn, &key("alpha"), None).unwrap(),
            Lookup::AmbiguousKey
        );
    }

    #[test]
    fn head_sha_reads_the_commit_of_a_checkout() {
        let (_tmp, root) = target();
        let expected = testkit::git(&root, &["rev-parse", "HEAD"]);
        assert_eq!(super::head_sha(&root).as_deref(), Some(expected.trim()));
        let plain = tempfile::tempdir().unwrap();
        assert_eq!(super::head_sha(plain.path()), None);
    }

    /// `#[serial]`: reads the process cwd, which `agent::tests::new_with_relative_path_canonicalizes_home_root`
    /// changes.
    #[test]
    #[serial_test::serial]
    fn a_relative_git_root_is_served() {
        let (_tmp, root) = target();
        let cwd = std::env::current_dir().unwrap();
        let rel = pathdiff_relative(&cwd, &root);
        assert!(rel.is_relative(), "precondition: {rel:?}");
        assert_eq!(open(&rel).unwrap().repo_name, "target");
    }

    /// `to` as a path relative to `from`, both absolute.
    fn pathdiff_relative(from: &Path, to: &Path) -> std::path::PathBuf {
        let from: Vec<_> = from.components().collect();
        let to: Vec<_> = to.components().collect();
        let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
        let mut out = std::path::PathBuf::new();
        for _ in common..from.len() {
            out.push("..");
        }
        for c in &to[common..] {
            out.push(c);
        }
        out
    }

    #[test]
    fn open_names_the_repository_and_the_commit() {
        let (_tmp, root) = target();
        let foreign = open(&root).unwrap();
        assert_eq!(foreign.repo_name, "target");
        assert_eq!(foreign.commit_sha.len(), 40);
        assert_eq!(foreign.commit_sha, super::head_sha(&root).unwrap());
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
        let old = super::head_sha(&root).unwrap();
        let writer = Connection::open(root.join(".codescout/derived.db")).unwrap();
        writer.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
        let changed = writer
            .execute("UPDATE checkout SET commit_sha = ?1", [&"f".repeat(40)])
            .unwrap();
        assert_eq!(changed, 1, "precondition: the update touched the one row");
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
