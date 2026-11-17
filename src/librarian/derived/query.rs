//! Read-only row queries over the derived index.
//!
//! Nothing here writes. The times follow E4a-R15: `created_at_ms` and `updated_at_ms` are
//! milliseconds since the epoch from `doc_history.committed_at` (seconds), `updated_at_ms` from
//! the document's newest row (the smallest `walk_pos`) and `created_at_ms` from its `added` row.
//! Each is `None` when there is no such row, and `created_at_ms` is `None` whenever the history is
//! bounded (`history_meta.shallow = 1`): the `added` row at a shallow boundary is the graft commit,
//! not a creation. A document with a row in `worktree_layer` is `uncommitted`.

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
const DOCUMENT_SELECT: &str = "SELECT d.rel_path, d.\"key\", d.kind, d.status, d.title, \
     d.owners, d.tags, d.topic, d.time_scope, d.confidence, \
     EXISTS (SELECT 1 FROM worktree_layer w WHERE w.rel_path = d.rel_path), \
     CASE WHEN EXISTS (SELECT 1 FROM history_meta WHERE shallow = 1) THEN NULL \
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
}
