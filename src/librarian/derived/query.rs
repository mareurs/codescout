//! Read-only row queries over the derived index.
//!
//! Nothing here writes. The times follow E4a-R15. Record: for an entry document (a row in
//! `entry_doc`) `created_at_ms` is its frontmatter `created` date at 00:00:00 UTC in milliseconds,
//! whatever the history says, a shallow clone included. Cache: every other `created_at_ms` and
//! every `updated_at_ms` are milliseconds since the epoch from `doc_history.committed_at`
//! (seconds), `updated_at_ms` from the document's newest row (the smallest `walk_pos`) and
//! `created_at_ms` from its `added` row. A cache value is `None` when there is no such row, and the
//! cache `created_at_ms` is `None` whenever the history is bounded (`history_meta.shallow = 1`):
//! the `added` row at a shallow boundary is the graft commit, not a creation. Nothing reads
//! `doc_history.author` or `doc_history.status`: authorship and status history live in the entry
//! file, because a squash merge destroys them in git. A document with a row in `worktree_layer` is
//! `uncommitted`.

use rusqlite::{params, Connection, OptionalExtension, Row};

use super::scan::Skip;
use crate::librarian::identity::key::key_of;

/// One `document` row, with the times its history gives and whether the working tree changed it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DocumentRow {
    pub rel_path: String,
    pub key: Option<String>,
    pub kind: String,
    pub status: String,
    pub title: Option<String>,
    /// Sorted, as the build stores them.
    pub owners: Vec<String>,
    /// Sorted, as the build stores them.
    pub tags: Vec<String>,
    pub topic: Option<String>,
    pub time_scope: Option<String>,
    pub confidence: f64,
    /// The working tree's file is laid over the commit's (`worktree_layer` has a row for it).
    pub uncommitted: bool,
    pub created_at_ms: Option<i64>,
    pub updated_at_ms: Option<i64>,
}

/// The columns of a [`DocumentRow`], in field order. The `added` row is taken at the largest
/// `walk_pos` (the oldest), so that the choice is fixed should a history hold two.
///
/// Both times are seconds here, and [`millis`] makes them milliseconds. `created_at` has two
/// sources. A document with an `entry_doc` row is an entry document, and its creation is a fact its
/// file records: the `created` date (`%Y-%m-%d`, UTC midnight), whatever the history says and in a
/// bounded history too. The `CASE` is decided by the `entry_doc` row, not by the date's value:
/// should `strftime` give NULL for such a row, `created_at` is NULL and does not fall through to
/// the history, which a squash merge or a shallow clone makes wrong. Every other document takes the
/// history rule (the `added` row, NULL in a bounded history). `updated_at` is the newest history
/// row for every document.
const DOCUMENT_SELECT: &str = "SELECT d.rel_path, d.\"key\", d.kind, d.status, d.title, \
     d.owners, d.tags, d.topic, d.time_scope, d.confidence, \
     EXISTS (SELECT 1 FROM worktree_layer w WHERE w.rel_path = d.rel_path), \
     CASE WHEN EXISTS (SELECT 1 FROM entry_doc e WHERE e.rel_path = d.rel_path) \
          THEN (SELECT CAST(strftime('%s', e.created) AS INTEGER) FROM entry_doc e \
                WHERE e.rel_path = d.rel_path) \
          WHEN EXISTS (SELECT 1 FROM history_meta WHERE shallow = 1) THEN NULL \
          ELSE (SELECT h.committed_at FROM doc_history h \
                WHERE h.rel_path = d.rel_path AND h.change_kind = 'added' \
                ORDER BY h.walk_pos DESC LIMIT 1) END, \
     (SELECT h.committed_at FROM doc_history h WHERE h.rel_path = d.rel_path \
      ORDER BY h.walk_pos ASC LIMIT 1) \
     FROM document d";

/// The document at `rel_path`, or `None` when the index holds none there.
pub(crate) fn document_at(
    conn: &Connection,
    rel_path: &str,
) -> rusqlite::Result<Option<DocumentRow>> {
    conn.prepare_cached(&format!("{DOCUMENT_SELECT} WHERE d.rel_path = ?1"))?
        .query_row(params![rel_path], document_row)
        .optional()
}

/// The paths of the documents whose key is `key`, sorted (byte order).
pub(crate) fn documents_with_key(conn: &Connection, key: &str) -> rusqlite::Result<Vec<String>> {
    conn.prepare_cached("SELECT rel_path FROM document WHERE \"key\" = ?1 ORDER BY rel_path")?
        .query_map(params![key], |r| r.get(0))?
        .collect()
}

/// Every document, sorted by path (byte order).
pub(crate) fn documents(conn: &Connection) -> rusqlite::Result<Vec<DocumentRow>> {
    conn.prepare_cached(&format!("{DOCUMENT_SELECT} ORDER BY d.rel_path"))?
        .query_map([], document_row)?
        .collect()
}

/// The paths in `skipped` with reason `outside_key_space` whose key would be `key`, sorted: the
/// files the key space keeps out of the index under that key.
pub(crate) fn skipped_with_key(conn: &Connection, key: &str) -> rusqlite::Result<Vec<String>> {
    let paths: Vec<String> = conn
        .prepare_cached("SELECT rel_path FROM skipped WHERE reason = ?1 ORDER BY rel_path")?
        .query_map(params![Skip::OutsideKeySpace.reason()], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(paths
        .into_iter()
        .filter(|path| key_of(path).is_ok_and(|k| k.as_str() == key))
        .collect())
}

/// Whether `skipped` holds `rel_path`, for any reason: a file of the checkout (committed, or in
/// the working tree) that the index keeps no document for.
pub(crate) fn is_skipped(conn: &Connection, rel_path: &str) -> rusqlite::Result<bool> {
    conn.prepare_cached("SELECT EXISTS (SELECT 1 FROM skipped WHERE rel_path = ?1)")?
        .query_row(params![rel_path], |r| r.get(0))
}

/// The repository name the index was built with and its source: `committed` when the commit's
/// `.codescout/repo.toml` gave it, `unconfirmed` for the literal `repo` (`build::repo_name_of`).
pub(crate) fn checkout_name(conn: &Connection) -> rusqlite::Result<(String, String)> {
    conn.query_row("SELECT repo_name, name_source FROM checkout", [], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })
}

fn document_row(r: &Row) -> rusqlite::Result<DocumentRow> {
    Ok(DocumentRow {
        rel_path: r.get(0)?,
        key: r.get(1)?,
        kind: r.get(2)?,
        status: r.get(3)?,
        title: r.get(4)?,
        owners: json_list(r, 5)?,
        tags: json_list(r, 6)?,
        topic: r.get(7)?,
        time_scope: r.get(8)?,
        confidence: r.get(9)?,
        uncommitted: r.get(10)?,
        created_at_ms: r.get::<_, Option<i64>>(11)?.map(millis),
        updated_at_ms: r.get::<_, Option<i64>>(12)?.map(millis),
    })
}

/// Seconds to milliseconds, saturating: no commit carries a time past the range of `i64`
/// milliseconds, and such a value is not worth failing a read for.
fn millis(seconds: i64) -> i64 {
    seconds.saturating_mul(1000)
}

/// The JSON array of strings in column `i` (`owners`, `tags`).
fn json_list(r: &Row, i: usize) -> rusqlite::Result<Vec<String>> {
    let text: String = r.get(i)?;
    serde_json::from_str(&text).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
    })
}

#[cfg(test)]
mod tests {
    use rusqlite::{params, Connection};

    use super::*;
    use crate::librarian::derived::schema::open_in_memory;

    fn doc(conn: &Connection, rel: &str, key: Option<&str>, title: Option<&str>) {
        conn.execute(
            "INSERT INTO document (rel_path, \"key\", key_error, kind, status, title, owners, tags, \
             topic, time_scope, confidence, sha256, owner_key, parse_note) \
             VALUES (?1, ?2, NULL, 'tracker', 'active', ?3, '[\"amy\",\"bo\"]', '[\"x\"]', \
             'topic-t', 'scope-s', 0.5, '00', NULL, NULL)",
            params![rel, key, title],
        )
        .unwrap();
    }

    fn hist(conn: &Connection, rel: &str, walk_pos: i64, committed_at: i64, change_kind: &str) {
        conn.execute(
            "INSERT INTO doc_history (rel_path, walk_pos, commit_sha, committed_at, author, \
             change_kind, status) VALUES (?1, ?2, 'c', ?3, 'T', ?4, NULL)",
            params![rel, walk_pos, committed_at, change_kind],
        )
        .unwrap();
    }

    fn meta(conn: &Connection, shallow: i64) {
        conn.execute(
            "INSERT INTO history_meta (commit_sha, parser_version, shallow) VALUES ('c', '2', ?1)",
            params![shallow],
        )
        .unwrap();
    }

    fn skipped(conn: &Connection, rel: &str, reason: &str) {
        conn.execute(
            "INSERT INTO skipped (rel_path, reason) VALUES (?1, ?2)",
            params![rel, reason],
        )
        .unwrap();
    }

    // mutation: read a column from the wrong index, or store the lists as text.
    #[test]
    fn a_row_reads_every_column_and_decodes_the_lists() {
        let conn = open_in_memory().unwrap();
        doc(&conn, "docs/a.md", Some("a"), Some("A title"));
        assert_eq!(
            document_at(&conn, "docs/a.md").unwrap(),
            Some(DocumentRow {
                rel_path: "docs/a.md".to_owned(),
                key: Some("a".to_owned()),
                kind: "tracker".to_owned(),
                status: "active".to_owned(),
                title: Some("A title".to_owned()),
                owners: vec!["amy".to_owned(), "bo".to_owned()],
                tags: vec!["x".to_owned()],
                topic: Some("topic-t".to_owned()),
                time_scope: Some("scope-s".to_owned()),
                confidence: 0.5,
                uncommitted: false,
                created_at_ms: None,
                updated_at_ms: None,
            })
        );
    }

    #[test]
    fn an_unknown_path_has_no_row() {
        let conn = open_in_memory().unwrap();
        doc(&conn, "docs/a.md", Some("a"), None);
        assert_eq!(document_at(&conn, "docs/b.md").unwrap(), None);
    }

    // mutation: take `updated_at` from the oldest row, or `created_at` from any row but `added`;
    // forget the factor 1000.
    #[test]
    fn times_come_from_the_newest_row_and_the_added_row() {
        let conn = open_in_memory().unwrap();
        meta(&conn, 0);
        doc(&conn, "docs/a.md", Some("a"), None);
        hist(&conn, "docs/a.md", 0, 300, "modified");
        hist(&conn, "docs/a.md", 1, 200, "renamed");
        hist(&conn, "docs/a.md", 2, 100, "added");
        let row = document_at(&conn, "docs/a.md").unwrap().unwrap();
        assert_eq!(row.updated_at_ms, Some(300_000));
        assert_eq!(row.created_at_ms, Some(100_000));
    }

    // mutation: take `created_at` from the oldest row when there is no `added` row.
    #[test]
    fn a_history_without_an_added_row_has_no_created_at() {
        let conn = open_in_memory().unwrap();
        meta(&conn, 0);
        doc(&conn, "docs/a.md", Some("a"), None);
        hist(&conn, "docs/a.md", 0, 300, "modified");
        let row = document_at(&conn, "docs/a.md").unwrap().unwrap();
        assert_eq!(row.updated_at_ms, Some(300_000));
        assert_eq!(row.created_at_ms, None);
    }

    // mutation: ignore `history_meta.shallow`.
    #[test]
    fn a_bounded_history_has_no_created_at() {
        let conn = open_in_memory().unwrap();
        meta(&conn, 1);
        doc(&conn, "docs/a.md", Some("a"), None);
        hist(&conn, "docs/a.md", 0, 300, "modified");
        hist(&conn, "docs/a.md", 1, 100, "added");
        let row = document_at(&conn, "docs/a.md").unwrap().unwrap();
        assert_eq!(row.updated_at_ms, Some(300_000));
        assert_eq!(row.created_at_ms, None);
    }

    // mutation: read `uncommitted` from anything but `worktree_layer`.
    #[test]
    fn a_document_in_the_layer_is_uncommitted() {
        let conn = open_in_memory().unwrap();
        doc(&conn, "docs/a.md", Some("a"), None);
        doc(&conn, "docs/b.md", Some("b"), None);
        conn.execute(
            "INSERT INTO worktree_layer (rel_path, state, sha256) VALUES ('docs/a.md', 'modified', 'ff')",
            [],
        )
        .unwrap();
        let rows = documents(&conn).unwrap();
        let flags: Vec<(&str, bool)> = rows
            .iter()
            .map(|r| (r.rel_path.as_str(), r.uncommitted))
            .collect();
        assert_eq!(flags, [("docs/a.md", true), ("docs/b.md", false)]);
    }

    // mutation: drop an `ORDER BY`.
    #[test]
    fn documents_and_documents_with_key_are_sorted_by_path() {
        let conn = open_in_memory().unwrap();
        doc(&conn, "z/a.md", Some("a"), None);
        doc(&conn, "docs/b.md", Some("b"), None);
        doc(&conn, "m/a.md", Some("a"), None);
        assert_eq!(
            documents_with_key(&conn, "a").unwrap(),
            ["m/a.md".to_owned(), "z/a.md".to_owned()]
        );
        assert!(documents_with_key(&conn, "q").unwrap().is_empty());
        let all: Vec<String> = documents(&conn)
            .unwrap()
            .into_iter()
            .map(|r| r.rel_path)
            .collect();
        assert_eq!(all, ["docs/b.md", "m/a.md", "z/a.md"]);
    }

    // mutation: drop the reason filter, or the key filter.
    #[test]
    fn skipped_with_key_lists_only_outside_key_space_paths_of_that_key() {
        let conn = open_in_memory().unwrap();
        skipped(&conn, "x/c.md", "outside_key_space");
        skipped(&conn, "contrib/c.md", "outside_key_space");
        skipped(&conn, "contrib/d.md", "outside_key_space");
        skipped(&conn, "links/c.md", "symlink");
        assert_eq!(
            skipped_with_key(&conn, "c").unwrap(),
            ["contrib/c.md".to_owned(), "x/c.md".to_owned()]
        );
        assert!(skipped_with_key(&conn, "e").unwrap().is_empty());
    }

    // The tests below build a real index over a real repository: the entry date and the history
    // times are what the build wrote, not rows a test inserted.

    const T0: i64 = 1_700_000_000;
    /// `created: 2026-03-04` at 00:00:00 UTC, in milliseconds.
    const ENTRY_CREATED_MS: i64 = 1_772_582_400_000;
    const ENTRY: &str = "docs/entries/e.md";
    const PLAIN: &str = "docs/plain.md";

    /// An entry document `parse_entry` accepts, `created` 2026-03-04; `rev` varies the body.
    fn entry_text(rev: u8) -> String {
        format!(
            "---\nentry_kind: finding\ntitle: E\nstatus: open\nstatus_since: 2026-11-01\n\
             created: 2026-03-04\n---\n# E {rev}\n"
        )
    }

    fn plain_text(rev: u8) -> String {
        format!("---\ntitle: Plain\n---\n# Plain {rev}\n")
    }

    fn sig_at(seconds: i64) -> git2::Signature<'static> {
        git2::Signature::new("T", "t@example.invalid", &git2::Time::new(seconds, 0)).unwrap()
    }

    /// An origin with two commits, the entry document and the ordinary document in both: added at
    /// `T0`, changed at `T0 + 100`. `HEAD` is the second.
    fn origin_with_two_commits(dir: &std::path::Path) -> git2::Repository {
        use crate::librarian::derived::testkit::{commit_files_at, repo_with_commit};

        let first_sig = sig_at(T0);
        let (e1, p1) = (entry_text(1), plain_text(1));
        let origin = repo_with_commit(
            dir,
            &[
                (ENTRY, 0o100644, e1.as_bytes()),
                (PLAIN, 0o100644, p1.as_bytes()),
            ],
            &first_sig,
            &first_sig,
            "first",
        );
        let first = origin.head().unwrap().peel_to_commit().unwrap();
        let second_sig = sig_at(T0 + 100);
        let (e2, p2) = (entry_text(2), plain_text(2));
        let second = commit_files_at(
            &origin,
            &[(ENTRY, e2.as_bytes()), (PLAIN, p2.as_bytes())],
            &[&first],
            "second",
            &second_sig,
            &second_sig,
        );
        let branch = origin
            .find_reference("HEAD")
            .unwrap()
            .symbolic_target()
            .unwrap()
            .to_owned();
        origin.reference(&branch, second, true, "fixture").unwrap();
        drop(first);
        origin
    }

    /// The full build over `repo`'s `HEAD`.
    fn built_over(repo: &git2::Repository) -> Connection {
        use crate::librarian::derived::build::{build_full, BuildInput};
        use crate::librarian::derived::scan::open_commit;

        let commit = open_commit(repo, "HEAD").unwrap();
        let input =
            BuildInput::from_commit(repo, &commit, std::path::Path::new("/fixture")).unwrap();
        let mut conn = open_in_memory().unwrap();
        build_full(&mut conn, &input).unwrap();
        conn
    }

    /// The same origin cloned with `--depth 1` and built: a bounded history.
    fn shallow_build_of(parent: &std::path::Path, origin: &std::path::Path) -> Connection {
        use crate::librarian::derived::testkit::git;

        let clone_path = parent.join("clone");
        let url = format!("file://{}", origin.display());
        git(
            parent,
            &[
                "clone",
                "--quiet",
                "--depth",
                "1",
                &url,
                clone_path.to_str().unwrap(),
            ],
        );
        let clone = git2::Repository::open(&clone_path).unwrap();
        assert!(clone.is_shallow(), "precondition: the clone is shallow");
        let conn = built_over(&clone);
        let shallow: i64 = conn
            .query_row("SELECT shallow FROM history_meta", [], |r| r.get(0))
            .unwrap();
        assert_eq!(shallow, 1, "precondition: the history is bounded");
        conn
    }

    fn row_of(conn: &Connection, rel: &str) -> DocumentRow {
        document_at(conn, rel).unwrap().unwrap()
    }

    fn assert_entry_doc_row(conn: &Connection, rel: &str, created: &str) {
        let stored: String = conn
            .query_row(
                "SELECT created FROM entry_doc WHERE rel_path = ?1",
                params![rel],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stored, created, "precondition: the entry_doc row");
    }

    // mutation: ignore the entry date and keep the history rule; take the history value in a
    // bounded history; give the entry date an offset or forget the factor 1000.
    #[test]
    fn an_entry_documents_created_at_is_its_frontmatter_date() {
        let parent = tempfile::tempdir().unwrap();
        let origin_path = parent.path().join("origin");
        let origin = origin_with_two_commits(&origin_path);

        // Full history: the `added` row says `T0`, and the record says 2026-03-04.
        let full = built_over(&origin);
        assert_entry_doc_row(&full, ENTRY, "2026-03-04");
        assert_eq!(row_of(&full, ENTRY).created_at_ms, Some(ENTRY_CREATED_MS));
        assert_ne!(ENTRY_CREATED_MS, T0 * 1000, "the history says another time");

        // A shallow clone: the history rule gives null, the record is still there.
        let shallow = shallow_build_of(parent.path(), &origin_path);
        assert_entry_doc_row(&shallow, ENTRY, "2026-03-04");
        assert_eq!(
            row_of(&shallow, ENTRY).created_at_ms,
            Some(ENTRY_CREATED_MS)
        );
    }

    // mutation: apply the entry date to every document (a document with no `entry_doc` row gets
    // NULL or the date); drop the history rule for an ordinary document.
    #[test]
    fn an_ordinary_documents_created_at_still_comes_from_the_added_row() {
        let parent = tempfile::tempdir().unwrap();
        let origin_path = parent.path().join("origin");
        let origin = origin_with_two_commits(&origin_path);

        let full = built_over(&origin);
        let count: i64 = full
            .query_row(
                "SELECT COUNT(*) FROM entry_doc WHERE rel_path = ?1",
                params![PLAIN],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0, "precondition: an ordinary document");
        assert_eq!(row_of(&full, PLAIN).created_at_ms, Some(T0 * 1000));

        // In a bounded history it stays the history rule's null.
        let shallow = shallow_build_of(parent.path(), &origin_path);
        assert_eq!(row_of(&shallow, PLAIN).created_at_ms, None);
    }

    // mutation: take `updated_at` from the entry date, or from the `added` row, for an entry
    // document.
    #[test]
    fn updated_at_is_still_the_newest_history_row_for_an_entry_document() {
        let parent = tempfile::tempdir().unwrap();
        let origin_path = parent.path().join("origin");
        let origin = origin_with_two_commits(&origin_path);

        let full = built_over(&origin);
        assert_entry_doc_row(&full, ENTRY, "2026-03-04");
        assert_eq!(row_of(&full, ENTRY).updated_at_ms, Some((T0 + 100) * 1000));

        // The bounded history's newest row is the clone's one commit, which is the second.
        let shallow = shallow_build_of(parent.path(), &origin_path);
        assert_entry_doc_row(&shallow, ENTRY, "2026-03-04");
        assert_eq!(
            row_of(&shallow, ENTRY).updated_at_ms,
            Some((T0 + 100) * 1000)
        );
    }
}
