//! The derived index's SQLite file: its schema, how it is opened, and a canonical dump.

#[cfg(test)]
use std::collections::BTreeMap;
use std::path::Path;

use rusqlite::Connection;

/// The schema version stored in `PRAGMA user_version`.
pub const SCHEMA_VERSION: i64 = 5;
/// The path of the derived catalog under the root of a checkout. A path relative to the root,
/// so no text built from it names an absolute path.
pub const DERIVED_CATALOG_REL: &str = ".codescout/derived.db";

/// The derived catalog of the checkout at `checkout_root`: one file per checkout, git-ignored
/// (E1-R1, E1-R2).
pub fn derived_catalog_in(checkout_root: &Path) -> std::path::PathBuf {
    checkout_root.join(DERIVED_CATALOG_REL)
}

/// Milliseconds a connection waits on a lock held by another process.
pub(super) const BUSY_TIMEOUT_MS: i64 = 5000;

#[cfg(test)]
thread_local! {
    /// A test's busy timeout for the connections opened on this thread ([`with_busy_timeout`]).
    static BUSY_TIMEOUT_OVERRIDE_MS: std::cell::Cell<Option<i64>> =
        const { std::cell::Cell::new(None) };
}

/// The busy timeout a new connection gets: [`BUSY_TIMEOUT_MS`], or in a test the timeout
/// [`with_busy_timeout`] set on this thread.
pub(super) fn busy_timeout_ms() -> i64 {
    #[cfg(test)]
    if let Some(ms) = BUSY_TIMEOUT_OVERRIDE_MS.with(std::cell::Cell::get) {
        return ms;
    }
    BUSY_TIMEOUT_MS
}

/// Run `f` with `ms` as the busy timeout of every connection [`open`] makes on this thread, and
/// restore the previous one afterwards, also on a panic: a test of a lock held past the timeout
/// need not wait the 5 s of production. Thread-local, so tests that run in parallel are not
/// touched; `f` must open the connection on the calling thread.
#[cfg(test)]
pub(crate) fn with_busy_timeout<T>(ms: i64, f: impl FnOnce() -> T) -> T {
    struct Restore(Option<i64>);
    impl Drop for Restore {
        fn drop(&mut self) {
            BUSY_TIMEOUT_OVERRIDE_MS.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(BUSY_TIMEOUT_OVERRIDE_MS.with(|c| c.replace(Some(ms))));
    f()
}

/// Every table of schema version 4. All rows are deterministic: no default is a clock or a random
/// value. Every table except `checkout` (one row by the writer's convention), `history_meta` (at
/// most one row: its `one` column is the primary key and must be 1) and `problem` (a rowid table)
/// has a natural key naming its rows, not a generated id; `dump_all` sorts the rows of every table
/// it dumps, so no dump depends on a rowid or an insert order.
///
/// `checkout.inputs_digest` is `BuildInput::inputs_digest` of the build that wrote the index: the
/// schema version, parser version, rules, key space and repo name that the rows were built under.
/// It is the LAST column of `checkout`: a reader selects the row by position. `problem.origin` is
/// the `rel_path` of the document that alone decides a problem (`entry_unparsed`,
/// `augmentation_unparseable`, `sidecar_invalid`, `sidecar_missing`) and NULL for a problem of the
/// key index (`invalid_key`, `duplicate_key`).
///
/// `skipped` is keyed on `(rel_path, reason)`: a lossy `not_utf8` path (U+FFFD is valid UTF-8) can
/// equal a real path's `rel_path`, so `rel_path` alone is not unique.
///
/// `edge.target_key` is the key as the citation wrote it, and for a malformed citation it holds
/// the target's raw text (which need not be a key at all): a reader that joins `target_key` to
/// `document.key` must filter on `kind != 'malformed'`. `edge.dst_key` is the key of the document
/// the citation resolved to (`kind` `file` or `entry`; NULL for every other kind), which for an
/// entry cited through a folder index is the owned document that defines the token, not the key
/// the citation named.
///
/// `edge.rel` is the canonical relation label of a citation written in a relation paragraph
/// (NULL for any other citation). `event` holds one row per event section, `entry_doc` one per
/// entry document, `augmentation` one per document that declares an augmentation, `doc_history`
/// the commits that changed each document and `history_meta` what that history was walked from;
/// `history_meta.shallow` is 1 when that history is bounded (a shallow clone, or a partial clone
/// whose walk stopped at an object it lacks), and a bounded history is never reused;
/// `worktree_layer` records the working-tree files laid over a commit.
///
/// `parse_cache.metadata_json` is the document's `kind`, `status`, `title`, ... as parsed;
/// `parse_cache.facts_json` holds the facts the parse produces that no other column holds.
const SCHEMA_SQL: &str = r#"
CREATE TABLE checkout (
    root          TEXT NOT NULL,
    repo_name     TEXT NOT NULL,
    name_source   TEXT NOT NULL,
    rules_source  TEXT NOT NULL,
    commit_sha    TEXT NOT NULL,
    inputs_digest TEXT NOT NULL
);
CREATE TABLE document (
    rel_path   TEXT NOT NULL PRIMARY KEY,
    "key"      TEXT,
    key_error  TEXT,
    kind       TEXT NOT NULL,
    status     TEXT NOT NULL,
    title      TEXT,
    owners     TEXT NOT NULL,
    tags       TEXT NOT NULL,
    topic      TEXT,
    time_scope TEXT,
    confidence REAL NOT NULL,
    sha256     TEXT NOT NULL,
    owner_key  TEXT,
    parse_note TEXT
) WITHOUT ROWID;
CREATE TABLE entry (
    rel_path     TEXT NOT NULL,
    token        TEXT NOT NULL,
    level        INTEGER NOT NULL,
    heading_line INTEGER NOT NULL,
    end_line     INTEGER NOT NULL,
    PRIMARY KEY (rel_path, token, heading_line)
) WITHOUT ROWID;
CREATE TABLE edge (
    src_rel_path  TEXT NOT NULL,
    ord           INTEGER NOT NULL,
    line          INTEGER NOT NULL,
    kind          TEXT NOT NULL,
    target_repo   TEXT,
    target_key    TEXT,
    target_token  TEXT,
    dst_key       TEXT,
    rel           TEXT,
    origin        TEXT NOT NULL,
    canonical_rel TEXT,
    direction     TEXT,
    PRIMARY KEY (src_rel_path, ord)
) WITHOUT ROWID;
CREATE INDEX edge_dst_canonical ON edge (dst_key, canonical_rel);
CREATE TABLE anchor (
    src_rel_path    TEXT NOT NULL,
    ord             INTEGER NOT NULL,
    target_path     TEXT NOT NULL,
    target_fragment TEXT,
    kind            TEXT NOT NULL,
    anchor_scope    TEXT NOT NULL,
    recorded_sha256 TEXT,
    PRIMARY KEY (src_rel_path, ord)
) WITHOUT ROWID;
CREATE INDEX anchor_target_fragment ON anchor (target_path, target_fragment);
CREATE INDEX anchor_target_path ON anchor (target_path);
CREATE TABLE chunk (
    chunk_id     TEXT NOT NULL PRIMARY KEY,
    rel_path     TEXT NOT NULL,
    chunk_ix     INTEGER NOT NULL,
    start_line   INTEGER NOT NULL,
    end_line     INTEGER NOT NULL,
    entry_token  TEXT,
    entry_part   INTEGER,
    entry_parts  INTEGER,
    content      TEXT NOT NULL,
    content_hash TEXT NOT NULL
) WITHOUT ROWID;
CREATE TABLE problem (
    kind      TEXT NOT NULL,
    "key"     TEXT,
    rel_paths TEXT NOT NULL,
    origin    TEXT
);
CREATE TABLE skipped (
    rel_path TEXT NOT NULL,
    reason   TEXT NOT NULL,
    PRIMARY KEY (rel_path, reason)
) WITHOUT ROWID;
CREATE TABLE parse_cache (
    sha256         TEXT NOT NULL,
    rel_path       TEXT NOT NULL,
    rules_hash     TEXT NOT NULL,
    parser_version TEXT NOT NULL,
    parse_note     TEXT,
    metadata_json  TEXT NOT NULL,
    entries_json   TEXT NOT NULL,
    citations_json TEXT NOT NULL,
    chunks_json    TEXT NOT NULL,
    facts_json     TEXT NOT NULL,
    PRIMARY KEY (sha256, rel_path, rules_hash, parser_version)
) WITHOUT ROWID;
CREATE TABLE event (
    rel_path       TEXT NOT NULL,
    heading_line   INTEGER NOT NULL,
    end_line       INTEGER NOT NULL,
    event_id       TEXT NOT NULL,
    kind           TEXT NOT NULL,
    created_at_ms  INTEGER NOT NULL,
    author         TEXT,
    anchor_commit  TEXT,
    head_commit    TEXT,
    parent         TEXT,
    resolves       TEXT,
    source_json    TEXT,
    mutates        TEXT NOT NULL,
    payload_json   TEXT NOT NULL,
    PRIMARY KEY (rel_path, heading_line)
) WITHOUT ROWID;
CREATE TABLE entry_doc (
    rel_path     TEXT NOT NULL PRIMARY KEY,
    entry_kind   TEXT NOT NULL,
    status_since TEXT NOT NULL,
    created      TEXT NOT NULL,
    closed       TEXT,
    revisit_by   TEXT,
    valid        TEXT,
    fields_json  TEXT NOT NULL
) WITHOUT ROWID;
CREATE TABLE augmentation (
    rel_path         TEXT NOT NULL PRIMARY KEY,
    sidecar_rel_path TEXT,
    schema_version   INTEGER,
    prompt           TEXT,
    entry_collection TEXT,
    params_schema    TEXT,
    append_mode      INTEGER,
    history_cap      INTEGER
) WITHOUT ROWID;
CREATE TABLE history_meta (
    one            INTEGER PRIMARY KEY CHECK (one = 1),
    commit_sha     TEXT NOT NULL,
    parser_version TEXT NOT NULL,
    shallow        INTEGER NOT NULL
);
CREATE TABLE doc_history (
    rel_path     TEXT NOT NULL,
    walk_pos     INTEGER NOT NULL,
    commit_sha   TEXT NOT NULL,
    committed_at INTEGER NOT NULL,
    author       TEXT NOT NULL,
    change_kind  TEXT NOT NULL,
    status       TEXT,
    PRIMARY KEY (rel_path, walk_pos)
) WITHOUT ROWID;
CREATE TABLE worktree_layer (
    rel_path TEXT NOT NULL PRIMARY KEY,
    state    TEXT NOT NULL,
    sha256   TEXT
) WITHOUT ROWID;
"#;

/// The tables of schema version 2, sorted (versions 3 and 4 have the same tables, with other
/// columns): a file at `user_version` 2, 3 or 4 with exactly these is a derived file this build can
/// drop and rebuild.
const V2_TABLES: [&str; 14] = [
    "augmentation",
    "checkout",
    "chunk",
    "doc_history",
    "document",
    "edge",
    "entry",
    "entry_doc",
    "event",
    "history_meta",
    "parse_cache",
    "problem",
    "skipped",
    "worktree_layer",
];

/// The tables of schema version 5, sorted.
#[cfg(test)]
const V5_TABLES: [&str; 15] = [
    "anchor",
    "augmentation",
    "checkout",
    "chunk",
    "doc_history",
    "document",
    "edge",
    "entry",
    "entry_doc",
    "event",
    "history_meta",
    "parse_cache",
    "problem",
    "skipped",
    "worktree_layer",
];

/// The tables of schema version 1, sorted: a file at `user_version` 1 with exactly these is a
/// derived file this build can drop and rebuild.
const V1_TABLES: [&str; 8] = [
    "checkout",
    "chunk",
    "document",
    "edge",
    "entry",
    "parse_cache",
    "problem",
    "skipped",
];

/// Columns the dump leaves out. The root is a path: two clones of one commit lie at different
/// paths and must dump equal. The commit sha is not what two clones differ in (they share it); it
/// is what one tree committed twice differs in, and that tree must dump equal too.
#[cfg(test)]
const DUMP_EXCLUDED_COLUMNS: [(&str, &str); 2] = [("checkout", "root"), ("checkout", "commit_sha")];

/// The one table the dump leaves out: a cache of parse products, not an answer.
#[cfg(test)]
const DUMP_EXCLUDED_TABLE: &str = "parse_cache";

/// The tables [`dump_tree`] leaves out beside `parse_cache`: what a commit's history says is not
/// what its tree says.
#[cfg(test)]
const DUMP_TREE_EXCLUDED_TABLES: [&str; 2] = ["history_meta", "doc_history"];

/// Open (creating the file and its parent directories) the derived index at `path`, with WAL, a
/// busy timeout and foreign keys on, its schema applied when the file is new, refused when the
/// file carries a newer `user_version`, and refused when it is another program's database
/// (`user_version` 0 with a table in it). A file at `user_version` 1, 2 or 3 whose tables are exactly
/// the eight of version 1, or the fourteen of version 2 and 3, is emptied and rebuilt with the current
/// schema (its rows are derived, and the next build fills them); any other older file is refused
/// unchanged.
pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| {
            failure(
                rusqlite::ffi::SQLITE_CANTOPEN,
                format!("create_dir_all({}): {e}", parent.display()),
            )
        })?;
    }
    configure_and_init(Connection::open(path)?, Some(path))
}

fn failure(code: i32, message: String) -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(code), Some(message))
}

/// Set the pragmas, apply or refuse the schema, and only then switch a file to WAL.
///
/// WAL is recorded in the file header, so it is set after every refusal: a database that is
/// refused is left byte-for-byte as it was found. `path` is the path the caller gave (`None` for
/// an in-memory database, which has no journal mode to set).
fn configure_and_init(conn: Connection, path: Option<&Path>) -> rusqlite::Result<Connection> {
    conn.pragma_update(None, "busy_timeout", busy_timeout_ms())?;
    conn.pragma_update(None, "foreign_keys", true)?;
    init_schema(&conn, path)?;
    if path.is_some() {
        crate::sqlite_wal::switch_to_wal(
            &conn,
            std::time::Duration::from_millis(busy_timeout_ms().max(0) as u64),
        )?;
    }
    Ok(conn)
}

fn user_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.pragma_query_value(None, "user_version", |r| r.get(0))
}

fn refuse_if_newer(found: i64) -> rusqlite::Result<()> {
    if found > SCHEMA_VERSION {
        return Err(failure(
            rusqlite::ffi::SQLITE_SCHEMA,
            format!(
                "derived index has user_version {found}, newer than schema {SCHEMA_VERSION} \
                 this build understands; refusing to open it"
            ),
        ));
    }
    Ok(())
}

/// Apply the schema when `user_version` is 0; rebuild a version-1, version-2 or version-3 file made of
/// exactly that version's tables; refuse a newer one and any other older one (a negative version
/// included); leave a current one alone.
///
/// The check is repeated inside an immediate transaction, so two processes opening a new file
/// cannot both create the tables, and a rebuild is all or nothing.
fn init_schema(conn: &Connection, path: Option<&Path>) -> rusqlite::Result<()> {
    let found = user_version(conn)?;
    refuse_if_newer(found)?;
    if found == SCHEMA_VERSION {
        return Ok(());
    }
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    let found = user_version(&tx)?;
    refuse_if_newer(found)?;
    if found == 0 {
        refuse_if_foreign(&tx, path)?;
        tx.execute_batch(SCHEMA_SQL)?;
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    } else if found != SCHEMA_VERSION {
        // Older than this build: only a file that is exactly the v1 or the v2 tables is derived
        // data this build may drop. Anything else is refused as "not a derived index", never as
        // "newer".
        let tables: &[&str] = match found {
            1 => &V1_TABLES,
            2..=4 => &V2_TABLES,
            _ => return Err(refuse_older(found, path)),
        };
        if !holds_exactly(&tx, tables)? {
            return Err(refuse_older(found, path));
        }
        for table in tables {
            tx.execute_batch(&format!("DROP TABLE \"{table}\";"))?;
        }
        tx.execute_batch(SCHEMA_SQL)?;
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    tx.commit()
}

/// Whether the file holds exactly `tables` (sorted): every `sqlite_master` entry (SQLite's own
/// `sqlite_` entries aside, the `_` escaped so that it is no wildcard) is one of them, each once.
/// Versions 1 and 2 made tables only, so a view, a trigger or an index is another program's
/// object.
fn holds_exactly(conn: &Connection, tables: &[&str]) -> rusqlite::Result<bool> {
    let entries: Vec<(String, String)> = conn
        .prepare(
            "SELECT type, name FROM sqlite_master WHERE name NOT LIKE 'sqlite\\_%' ESCAPE '\\' \
             ORDER BY name",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(entries.len() == tables.len()
        && entries
            .iter()
            .zip(tables)
            .all(|((kind, name), expected)| kind == "table" && name == expected))
}

/// The refusal of a file below this build's schema that the rebuild does not take. `SQLITE_NOTADB`,
/// so `guard::open_refusal` says the file is not a derived index and never that it is newer.
fn refuse_older(found: i64, path: Option<&Path>) -> rusqlite::Error {
    // The path the caller gave, not `conn.path()`: SQLite resolves symlinks in the latter.
    let name = path.map_or_else(
        || "this in-memory database".to_owned(),
        |p| p.display().to_string(),
    );
    failure(
        rusqlite::ffi::SQLITE_NOTADB,
        format!(
            "{name} is not a derived index this build can rebuild: it has user_version {found}, \
             below schema {SCHEMA_VERSION}, and only a version-1..4 file of exactly \
             that version's tables is rebuilt; refusing to change it"
        ),
    )
}

/// `user_version` 0 is the state of every SQLite file, so a version-0 file that already holds a
/// table is somebody else's database (the old `catalog.db`, say): the schema is not applied over it.
fn refuse_if_foreign(conn: &Connection, path: Option<&Path>) -> rusqlite::Result<()> {
    let tables: i64 = conn.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type = 'table'",
        [],
        |r| r.get(0),
    )?;
    if tables > 0 {
        // The path the caller gave, not `conn.path()`: SQLite resolves symlinks in the latter.
        let name = path.map_or_else(
            || "this in-memory database".to_owned(),
            |p| p.display().to_string(),
        );
        return Err(failure(
            rusqlite::ffi::SQLITE_NOTADB,
            format!(
                "{name} is not a derived index: it has user_version 0 and already holds {tables} \
                 table(s); refusing to apply the schema over it"
            ),
        ));
    }
    Ok(())
}

/// An in-memory derived index with the same schema, for tests.
pub fn open_in_memory() -> rusqlite::Result<Connection> {
    configure_and_init(Connection::open_in_memory()?, None)
}

/// True when the schema objects of `conn` (every `sqlite_master` row: its type, name, table and
/// SQL text) are exactly the ones this build's schema creates. `init_schema` leaves a file at
/// [`SCHEMA_VERSION`] alone without looking at its tables, so a file at this version that holds
/// another program's tables, or an extra object, opens. A caller that copies a file it did not
/// write (the seed of a linked worktree, E4b1-R10) asks this first.
pub(super) fn holds_the_current_schema(conn: &Connection) -> rusqlite::Result<bool> {
    type Object = (String, String, String, Option<String>);
    let objects = |c: &Connection| -> rusqlite::Result<Vec<Object>> {
        c.prepare("SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY type, name")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect()
    };
    Ok(objects(conn)? == objects(&open_in_memory()?)?)
}

/// Every table except `parse_cache`, as `table -> rows`; the one oracle for "these two indexes
/// are the same".
///
/// A row is its columns, in table order, each rendered with a type tag so that values of different
/// SQLite types never compare equal (a missing title and the text `NULL`, the integer 1 and the
/// text `1`): `N` for NULL, `I:<n>` for an integer, `R:<f>` for a real (Rust `{:?}`), `T:<text>`
/// for text, `B:<hex>` for a blob. `checkout.root` and `checkout.commit_sha` are left out (two
/// clones of one commit differ in the path, and one tree committed twice differs in the sha; the
/// dump of each pair must be equal). The rows of a table are sorted by their rendered text, so
/// the dump reads no rowid and no insert order. A table with no rows is present with an empty
/// list. A database that cannot be read panics: this is a test instrument, compiled only for
/// tests, not a production path.
#[cfg(test)]
pub(crate) fn dump_all(conn: &Connection) -> BTreeMap<String, Vec<Vec<String>>> {
    dump_tables(conn, &[])
}

/// [`dump_all`] without the history tables (`history_meta`, `doc_history`): the derived answer
/// about a tree, which two commits of one tree share whatever their histories are (E2-R11).
#[cfg(test)]
pub(crate) fn dump_tree(conn: &Connection) -> BTreeMap<String, Vec<Vec<String>>> {
    dump_tables(conn, &DUMP_TREE_EXCLUDED_TABLES)
}

/// The dump of every table except `parse_cache` and the tables in `skip`.
#[cfg(test)]
fn dump_tables(conn: &Connection, skip: &[&str]) -> BTreeMap<String, Vec<Vec<String>>> {
    let tables: Vec<String> = conn
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table' \
             AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY name",
        )
        .and_then(|mut s| s.query_map([], |r| r.get(0))?.collect())
        .expect("list the derived index's tables");
    let mut dump = BTreeMap::new();
    for table in tables
        .into_iter()
        .filter(|t| t != DUMP_EXCLUDED_TABLE && !skip.contains(&t.as_str()))
    {
        let columns: Vec<String> = conn
            .prepare(&format!(
                "SELECT name FROM pragma_table_info('{table}') ORDER BY cid"
            ))
            .and_then(|mut s| s.query_map([], |r| r.get(0))?.collect())
            .expect("list a derived table's columns");
        let columns: Vec<String> = columns
            .into_iter()
            .filter(|c| !DUMP_EXCLUDED_COLUMNS.contains(&(table.as_str(), c.as_str())))
            .collect();
        let select = columns
            .iter()
            .map(|c| format!("\"{c}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let mut stmt = conn
            .prepare(&format!("SELECT {select} FROM \"{table}\""))
            .expect("prepare a derived table's dump");
        let mut rows: Vec<Vec<String>> = stmt
            .query_map([], |row| {
                (0..columns.len())
                    .map(|i| row.get_ref(i).map(render))
                    .collect()
            })
            .and_then(|mapped| mapped.collect())
            .expect("read a derived table");
        rows.sort();
        dump.insert(table, rows);
    }
    dump
}

/// Render one SQLite value with its type tag (see [`dump_all`]).
#[cfg(test)]
fn render(value: rusqlite::types::ValueRef<'_>) -> String {
    use rusqlite::types::ValueRef;
    match value {
        ValueRef::Null => "N".to_owned(),
        ValueRef::Integer(i) => format!("I:{i}"),
        ValueRef::Real(f) => format!("R:{f:?}"),
        ValueRef::Text(t) => format!("T:{}", String::from_utf8_lossy(t)),
        ValueRef::Blob(b) => format!(
            "B:{}",
            b.iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;

    fn table_names(conn: &Connection) -> Vec<String> {
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .unwrap();
        stmt.query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    fn user_version(conn: &Connection) -> i64 {
        conn.pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap()
    }

    /// Every `sqlite_master` row, as `(type, name, sql)`, in a fixed order.
    fn master_snapshot(conn: &Connection) -> Vec<(String, String, Option<String>)> {
        let mut stmt = conn
            .prepare("SELECT type, name, sql FROM sqlite_master ORDER BY type, name")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    fn insert_document(conn: &Connection, rel_path: &str, key: &str) {
        conn.execute(
            "INSERT INTO document (rel_path, \"key\", key_error, kind, status, title, owners, \
             tags, topic, time_scope, confidence, sha256, owner_key, parse_note) \
             VALUES (?1, ?2, NULL, 'spec', 'draft', ?3, '[\"a\",\"b\"]', '[\"t\"]', NULL, NULL, \
             0.5, 'abc', NULL, NULL)",
            params![rel_path, key, format!("title of {rel_path}")],
        )
        .unwrap();
    }

    fn insert_edge(conn: &Connection, src: &str, ord: i64, line: i64) {
        conn.execute(
            "INSERT INTO edge (src_rel_path, ord, line, kind, target_repo, target_key, \
             target_token, origin) VALUES (?1, ?2, ?3, 'file', NULL, 'k', NULL, 'prose_cite')",
            params![src, ord, line],
        )
        .unwrap();
    }

    fn insert_problem(conn: &Connection, kind: &str, key: &str) {
        conn.execute(
            "INSERT INTO problem (kind, key, rel_paths) VALUES (?1, ?2, '[\"x.md\",\"y.md\"]')",
            params![kind, key],
        )
        .unwrap();
    }

    fn insert_skipped(conn: &Connection, rel_path: &str, reason: &str) -> rusqlite::Result<usize> {
        conn.execute(
            "INSERT INTO skipped (rel_path, reason) VALUES (?1, ?2)",
            params![rel_path, reason],
        )
    }

    #[test]
    fn open_creates_the_schema_once_and_a_second_open_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        // The parent directories do not exist yet: `open` must create them.
        let path = dir.path().join("a").join("b").join("derived.db");

        let conn = open(&path).unwrap();
        assert_eq!(user_version(&conn), SCHEMA_VERSION);
        assert_eq!(table_names(&conn), V5_TABLES);
        insert_document(&conn, "docs/a.md", "k-a");
        let before = master_snapshot(&conn);
        drop(conn);

        let conn = open(&path).unwrap();
        assert_eq!(user_version(&conn), SCHEMA_VERSION);
        assert_eq!(
            master_snapshot(&conn),
            before,
            "a second open must not touch the schema"
        );
        let rows: i64 = conn
            .query_row("SELECT count(*) FROM document", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 1, "a second open must keep the data");
    }

    /// Processes that start together on a derived index that does not exist yet must all get a
    /// connection. The WAL switch of a fresh file takes a lock the busy handler does not wait on;
    /// an unguarded switch fails with "database is locked" in a few of 480 opens.
    /// docs/boxes/quality/bugs/2026-11-23-two-codescout-cli-processes-that-start-together-can-fail.md
    #[test]
    fn simultaneous_opens_of_a_fresh_derived_index_all_succeed() {
        use crate::sqlite_wal::test_support::{assert_simultaneous_fresh_opens, PATIENT};
        assert_simultaneous_fresh_opens("derived index", |p| {
            with_busy_timeout(PATIENT.as_millis() as i64, || open(p)).map(drop)
        });
    }

    #[test]
    fn open_sets_the_pragmas() {
        let dir = tempfile::tempdir().unwrap();
        let conn = open(&dir.path().join("derived.db")).unwrap();
        let mode: String = conn
            .pragma_query_value(None, "journal_mode", |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
        let busy: i64 = conn
            .pragma_query_value(None, "busy_timeout", |r| r.get(0))
            .unwrap();
        assert_eq!(busy, 5000);
        let fk: i64 = conn
            .pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);
        let mem = open_in_memory().unwrap();
        assert_eq!(user_version(&mem), SCHEMA_VERSION);
    }

    #[test]
    fn a_newer_user_version_is_refused_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("derived.db");
        // Built by a plain connection (rollback journal, the SQLite default), so that a refused
        // `open` that switched the file to WAL would change its bytes.
        let newer = SCHEMA_VERSION + 6;
        {
            let raw = Connection::open(&path).unwrap();
            raw.pragma_update(None, "user_version", newer).unwrap();
        }
        let before = std::fs::read(&path).unwrap();
        assert_eq!(
            before[18..20],
            [1, 1],
            "a rollback-journal file to start from"
        );

        let err = open(&path).expect_err("a newer schema must be refused");
        let text = err.to_string();
        assert!(
            text.contains(&format!("user_version {newer}"))
                && text.contains(&format!("schema {SCHEMA_VERSION}")),
            "the refusal names both versions: {text}"
        );
        let raw = Connection::open(&path).unwrap();
        assert_eq!(
            user_version(&raw),
            newer,
            "the refused file is left as it was"
        );
        drop(raw);
        assert!(
            std::fs::read(&path).unwrap() == before,
            "a refused open leaves the file byte-for-byte unchanged"
        );
    }

    /// A rollback-journal file at `user_version` `version` holding one `CREATE TABLE <name> (x)`
    /// per table in `tables`: the bytes a refused `open` must leave alone.
    fn older_file(path: &Path, version: i64, tables: &[&str]) {
        let raw = Connection::open(path).unwrap();
        for table in tables {
            raw.execute_batch(&format!("CREATE TABLE {table} (x);"))
                .unwrap();
        }
        raw.pragma_update(None, "user_version", version).unwrap();
    }

    fn column_names(conn: &Connection, table: &str) -> Vec<String> {
        conn.prepare(&format!(
            "SELECT name FROM pragma_table_info('{table}') ORDER BY cid"
        ))
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
    }

    // mutation: leave a version-1 file as today (the table list stays at eight).
    #[test]
    fn a_version_1_derived_index_is_emptied_and_gets_the_current_schema() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("derived.db");
        older_file(&path, 1, &V1_TABLES);
        {
            let raw = Connection::open(&path).unwrap();
            raw.execute_batch("INSERT INTO document VALUES ('docs/a.md');")
                .unwrap();
        }

        let conn = open(&path).expect("a v1 file made of the v1 tables is rebuilt");
        assert_eq!(user_version(&conn), SCHEMA_VERSION);
        assert_eq!(table_names(&conn), V5_TABLES);
        let rows: i64 = conn
            .query_row("SELECT count(*) FROM document", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 0, "a v1 file's rows are discarded");
        assert!(
            column_names(&conn, "edge").contains(&"rel".to_owned()),
            "the rebuilt tables are the current ones"
        );
        drop(conn);

        // A second open keeps what the rebuild made.
        let conn = open(&path).unwrap();
        assert_eq!(table_names(&conn), V5_TABLES);
    }

    // mutation: drop the table-set comparison (any version-1 file is rebuilt).
    #[test]
    fn an_older_derived_index_with_another_table_is_refused_and_left_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("derived.db");
        let mut tables = V1_TABLES.to_vec();
        tables.push("notes");
        older_file(&path, 1, &tables);
        let before = std::fs::read(&path).unwrap();

        let err = open(&path).expect_err("an older file with another table is refused");
        assert_eq!(
            err.sqlite_error_code(),
            Some(rusqlite::ErrorCode::NotADatabase),
            "{err}"
        );
        let text = err.to_string();
        assert!(
            text.contains("user_version 1") && text.contains(&path.display().to_string()),
            "the refusal names the version and the path as spelled: {text}"
        );
        assert!(
            std::fs::read(&path).unwrap() == before,
            "a refused open leaves the file byte-for-byte unchanged"
        );
    }

    // mutation: refuse only versions 1 and 2 (a negative version falls through).
    #[test]
    fn a_negative_user_version_is_refused_and_left_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("derived.db");
        older_file(&path, -1, &[]);
        let before = std::fs::read(&path).unwrap();

        let err = open(&path).expect_err("a negative version is refused");
        assert_eq!(
            err.sqlite_error_code(),
            Some(rusqlite::ErrorCode::NotADatabase),
            "{err}"
        );
        let text = err.to_string();
        assert!(
            text.contains("user_version -1") && text.contains(&path.display().to_string()),
            "the refusal names the version and the path as spelled: {text}"
        );
        assert!(
            std::fs::read(&path).unwrap() == before,
            "a refused open leaves the file byte-for-byte unchanged"
        );
    }

    /// Open `path`, expect the refusal of an older file, and check that the file is untouched.
    fn assert_older_file_refused(path: &Path, what: &str) {
        let before = std::fs::read(path).unwrap();
        let err = open(path).expect_err(what);
        assert_eq!(
            err.sqlite_error_code(),
            Some(rusqlite::ErrorCode::NotADatabase),
            "{what}: {err}"
        );
        let text = err.to_string();
        assert!(
            text.contains(&path.display().to_string()),
            "{what}: the refusal names the path as spelled: {text}"
        );
        assert!(
            std::fs::read(path).unwrap() == before,
            "{what}: a refused open leaves the file byte-for-byte unchanged"
        );
    }

    // mutation: compare the table names only, not every schema entry.
    #[test]
    fn a_version_1_file_holding_another_schema_object_is_refused_and_left_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        // Version 1 created tables only (no view, trigger or explicit index), so each of these
        // is another program's object, and an index of a v1 table is no exception.
        let cases = [
            (
                "a view named like a v2 table",
                "CREATE VIEW event AS SELECT 1 AS x;",
            ),
            ("an unrelated view", "CREATE VIEW zz AS SELECT 1 AS x;"),
            (
                "an index of a v1 table",
                "CREATE INDEX document_x ON document (x);",
            ),
            (
                "a trigger",
                "CREATE TRIGGER tg AFTER INSERT ON document BEGIN SELECT 1; END;",
            ),
        ];
        for (i, (what, sql)) in cases.into_iter().enumerate() {
            let path = dir.path().join(format!("case{i}.db"));
            older_file(&path, 1, &V1_TABLES);
            Connection::open(&path).unwrap().execute_batch(sql).unwrap();
            assert_older_file_refused(&path, what);
            let raw = Connection::open(&path).unwrap();
            assert_eq!(user_version(&raw), 1, "{what}");
        }
    }

    // mutation: compare the number of tables only.
    #[test]
    fn a_version_1_file_with_as_many_tables_under_other_names_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("derived.db");
        let mut tables: Vec<&str> = V1_TABLES.into_iter().filter(|t| *t != "skipped").collect();
        tables.push("notes");
        assert_eq!(tables.len(), V1_TABLES.len());
        older_file(&path, 1, &tables);
        assert_older_file_refused(&path, "same count, one name changed");
    }

    // mutation: refuse only a version above 0 (a negative version holding the v1 tables falls
    // through to the rebuild).
    #[test]
    fn a_negative_user_version_holding_the_version_1_tables_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("derived.db");
        older_file(&path, -1, &V1_TABLES);
        assert_older_file_refused(&path, "version -1 over the v1 tables");
    }
    // mutation: either site's `NOT LIKE 'sqlite\_%' ESCAPE '\'` back to `NOT LIKE 'sqlite_%'`
    // (`_` matches any character, so `sqliteab` passes for one of SQLite's own entries).
    #[test]
    fn a_table_named_sqliteab_is_another_programs_and_the_dump_shows_it() {
        // The rebuild check: a v1 file holding it is refused, not rebuilt around it.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("derived.db");
        let mut tables = V1_TABLES.to_vec();
        tables.push("sqliteab");
        older_file(&path, 1, &tables);
        assert_older_file_refused(&path, "a v1 file holding a table named sqliteab");

        // The dump: every table except `parse_cache`, this one included.
        let conn = open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE sqliteab (x); INSERT INTO sqliteab VALUES (1);")
            .unwrap();
        assert_eq!(
            dump_all(&conn).get("sqliteab"),
            Some(&vec![vec!["I:1".to_owned()]])
        );
    }

    /// The DDL a real version-1 file was made with, as committed at 725eea39a.
    const V1_SCHEMA_SQL: &str = r#"
CREATE TABLE checkout (
    root         TEXT NOT NULL,
    repo_name    TEXT NOT NULL,
    name_source  TEXT NOT NULL,
    rules_source TEXT NOT NULL,
    commit_sha   TEXT NOT NULL
);
CREATE TABLE document (
    rel_path   TEXT NOT NULL PRIMARY KEY,
    "key"      TEXT,
    key_error  TEXT,
    kind       TEXT NOT NULL,
    status     TEXT NOT NULL,
    title      TEXT,
    owners     TEXT NOT NULL,
    tags       TEXT NOT NULL,
    topic      TEXT,
    time_scope TEXT,
    confidence REAL NOT NULL,
    sha256     TEXT NOT NULL,
    owner_key  TEXT,
    parse_note TEXT
) WITHOUT ROWID;
CREATE TABLE entry (
    rel_path     TEXT NOT NULL,
    token        TEXT NOT NULL,
    level        INTEGER NOT NULL,
    heading_line INTEGER NOT NULL,
    end_line     INTEGER NOT NULL,
    PRIMARY KEY (rel_path, token, heading_line)
) WITHOUT ROWID;
CREATE TABLE edge (
    src_rel_path TEXT NOT NULL,
    ord          INTEGER NOT NULL,
    line         INTEGER NOT NULL,
    kind         TEXT NOT NULL,
    target_repo  TEXT,
    target_key   TEXT,
    target_token TEXT,
    dst_key      TEXT,
    PRIMARY KEY (src_rel_path, ord)
) WITHOUT ROWID;
CREATE TABLE chunk (
    chunk_id     TEXT NOT NULL PRIMARY KEY,
    rel_path     TEXT NOT NULL,
    chunk_ix     INTEGER NOT NULL,
    start_line   INTEGER NOT NULL,
    end_line     INTEGER NOT NULL,
    entry_token  TEXT,
    entry_part   INTEGER,
    entry_parts  INTEGER,
    content      TEXT NOT NULL,
    content_hash TEXT NOT NULL
) WITHOUT ROWID;
CREATE TABLE problem (
    kind      TEXT NOT NULL,
    "key"     TEXT,
    rel_paths TEXT NOT NULL
);
CREATE TABLE skipped (
    rel_path TEXT NOT NULL,
    reason   TEXT NOT NULL,
    PRIMARY KEY (rel_path, reason)
) WITHOUT ROWID;
CREATE TABLE parse_cache (
    sha256         TEXT NOT NULL,
    rel_path       TEXT NOT NULL,
    rules_hash     TEXT NOT NULL,
    parser_version TEXT NOT NULL,
    parse_note     TEXT,
    metadata_json  TEXT NOT NULL,
    entries_json   TEXT NOT NULL,
    citations_json TEXT NOT NULL,
    chunks_json    TEXT NOT NULL,
    PRIMARY KEY (sha256, rel_path, rules_hash, parser_version)
) WITHOUT ROWID;
"#;

    /// The DDL a real version-2 file was made with, as committed at 4fea971a1.
    const V2_SCHEMA_SQL: &str = r#"
CREATE TABLE checkout (
    root         TEXT NOT NULL,
    repo_name    TEXT NOT NULL,
    name_source  TEXT NOT NULL,
    rules_source TEXT NOT NULL,
    commit_sha   TEXT NOT NULL
);
CREATE TABLE document (
    rel_path   TEXT NOT NULL PRIMARY KEY,
    "key"      TEXT,
    key_error  TEXT,
    kind       TEXT NOT NULL,
    status     TEXT NOT NULL,
    title      TEXT,
    owners     TEXT NOT NULL,
    tags       TEXT NOT NULL,
    topic      TEXT,
    time_scope TEXT,
    confidence REAL NOT NULL,
    sha256     TEXT NOT NULL,
    owner_key  TEXT,
    parse_note TEXT
) WITHOUT ROWID;
CREATE TABLE entry (
    rel_path     TEXT NOT NULL,
    token        TEXT NOT NULL,
    level        INTEGER NOT NULL,
    heading_line INTEGER NOT NULL,
    end_line     INTEGER NOT NULL,
    PRIMARY KEY (rel_path, token, heading_line)
) WITHOUT ROWID;
CREATE TABLE edge (
    src_rel_path TEXT NOT NULL,
    ord          INTEGER NOT NULL,
    line         INTEGER NOT NULL,
    kind         TEXT NOT NULL,
    target_repo  TEXT,
    target_key   TEXT,
    target_token TEXT,
    dst_key      TEXT,
    rel          TEXT,
    PRIMARY KEY (src_rel_path, ord)
) WITHOUT ROWID;
CREATE TABLE chunk (
    chunk_id     TEXT NOT NULL PRIMARY KEY,
    rel_path     TEXT NOT NULL,
    chunk_ix     INTEGER NOT NULL,
    start_line   INTEGER NOT NULL,
    end_line     INTEGER NOT NULL,
    entry_token  TEXT,
    entry_part   INTEGER,
    entry_parts  INTEGER,
    content      TEXT NOT NULL,
    content_hash TEXT NOT NULL
) WITHOUT ROWID;
CREATE TABLE problem (
    kind      TEXT NOT NULL,
    "key"     TEXT,
    rel_paths TEXT NOT NULL
);
CREATE TABLE skipped (
    rel_path TEXT NOT NULL,
    reason   TEXT NOT NULL,
    PRIMARY KEY (rel_path, reason)
) WITHOUT ROWID;
CREATE TABLE parse_cache (
    sha256         TEXT NOT NULL,
    rel_path       TEXT NOT NULL,
    rules_hash     TEXT NOT NULL,
    parser_version TEXT NOT NULL,
    parse_note     TEXT,
    metadata_json  TEXT NOT NULL,
    entries_json   TEXT NOT NULL,
    citations_json TEXT NOT NULL,
    chunks_json    TEXT NOT NULL,
    facts_json     TEXT NOT NULL,
    PRIMARY KEY (sha256, rel_path, rules_hash, parser_version)
) WITHOUT ROWID;
CREATE TABLE event (
    rel_path       TEXT NOT NULL,
    heading_line   INTEGER NOT NULL,
    end_line       INTEGER NOT NULL,
    event_id       TEXT NOT NULL,
    kind           TEXT NOT NULL,
    created_at_ms  INTEGER NOT NULL,
    author         TEXT,
    anchor_commit  TEXT,
    head_commit    TEXT,
    parent         TEXT,
    resolves       TEXT,
    source_json    TEXT,
    mutates        TEXT NOT NULL,
    payload_json   TEXT NOT NULL,
    PRIMARY KEY (rel_path, heading_line)
) WITHOUT ROWID;
CREATE TABLE entry_doc (
    rel_path     TEXT NOT NULL PRIMARY KEY,
    entry_kind   TEXT NOT NULL,
    status_since TEXT NOT NULL,
    created      TEXT NOT NULL,
    closed       TEXT,
    revisit_by   TEXT,
    valid        TEXT,
    fields_json  TEXT NOT NULL
) WITHOUT ROWID;
CREATE TABLE augmentation (
    rel_path         TEXT NOT NULL PRIMARY KEY,
    sidecar_rel_path TEXT,
    schema_version   INTEGER,
    prompt           TEXT,
    entry_collection TEXT,
    params_schema    TEXT,
    render_template  TEXT,
    append_mode      INTEGER,
    history_cap      INTEGER
) WITHOUT ROWID;
CREATE TABLE history_meta (
    commit_sha     TEXT NOT NULL,
    parser_version TEXT NOT NULL,
    shallow        INTEGER NOT NULL
);
CREATE TABLE doc_history (
    rel_path     TEXT NOT NULL,
    walk_pos     INTEGER NOT NULL,
    commit_sha   TEXT NOT NULL,
    committed_at INTEGER NOT NULL,
    author       TEXT NOT NULL,
    change_kind  TEXT NOT NULL,
    status       TEXT,
    PRIMARY KEY (rel_path, walk_pos)
) WITHOUT ROWID;
CREATE TABLE worktree_layer (
    rel_path TEXT NOT NULL PRIMARY KEY,
    state    TEXT NOT NULL,
    sha256   TEXT
) WITHOUT ROWID;
"#;

    // mutation: leave a version-2 file as it is (return before the drop), or refuse it.
    #[test]
    fn a_version_two_file_is_emptied_and_rebuilt() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("derived.db");
        {
            let raw = Connection::open(&path).unwrap();
            let mode: String = raw
                .pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get(0))
                .unwrap();
            assert_eq!(mode, "wal");
            raw.execute_batch(V2_SCHEMA_SQL).unwrap();
            raw.execute_batch(
                "INSERT INTO checkout VALUES ('/r', 'n', 'committed', 'committed+builtin', 'abc'); \
                 INSERT INTO document (rel_path, \"key\", kind, status, owners, tags, confidence, \
                 sha256) VALUES ('docs/a.md', 'k-a', 'spec', 'draft', '[]', '[]', 0.5, 'abc'); \
                 INSERT INTO problem VALUES ('invalid_key', NULL, '[]'); \
                 INSERT INTO history_meta VALUES ('abc', '3', 0); \
                 PRAGMA user_version = 2;",
            )
            .unwrap();
        }

        let conn = open(&path).expect("a v2 file made of the v2 tables is rebuilt");
        assert_eq!(user_version(&conn), SCHEMA_VERSION);
        assert_eq!(SCHEMA_VERSION, 5);
        assert!(
            !column_names(&conn, "augmentation").contains(&"render_template".to_owned()),
            "the augmentation table has no render_template column"
        );
        assert_eq!(table_names(&conn), V5_TABLES);
        for table in V5_TABLES {
            let rows: i64 = conn
                .query_row(&format!("SELECT count(*) FROM \"{table}\""), [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(rows, 0, "{table} is empty after the rebuild");
        }
        assert_eq!(
            column_names(&conn, "checkout").last().map(String::as_str),
            Some("inputs_digest"),
            "inputs_digest is the last column of checkout"
        );
        assert!(column_names(&conn, "problem").contains(&"origin".to_owned()));
        let mode: String = conn
            .pragma_query_value(None, "journal_mode", |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
        let after_first = master_snapshot(&conn);
        drop(conn);

        let conn = open(&path).unwrap();
        assert_eq!(
            master_snapshot(&conn),
            after_first,
            "a second open changes nothing"
        );
    }

    // mutation: leave a version-3 file as it is, or refuse it as older.
    #[test]
    fn a_version_three_file_with_a_render_template_column_is_emptied_and_rebuilt() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("derived.db");
        {
            let raw = Connection::open(&path).unwrap();
            // Version 3 has the version-2 tables; its augmentation table carries render_template.
            raw.execute_batch(V2_SCHEMA_SQL).unwrap();
            raw.execute_batch(
                "INSERT INTO augmentation (rel_path, prompt, render_template) \
                 VALUES ('docs/a.md', 'p', 'tpl'); PRAGMA user_version = 3;",
            )
            .unwrap();
        }
        let conn = open(&path).expect("a version-3 derived index is rebuilt on open");
        assert_eq!(user_version(&conn), SCHEMA_VERSION);
        assert!(!column_names(&conn, "augmentation").contains(&"render_template".to_owned()));
        let rows: i64 = conn
            .query_row("SELECT count(*) FROM augmentation", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 0, "the old rows are dropped, not read");
    }

    #[test]
    fn a_version_four_file_is_emptied_and_rebuilt() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("derived.db");
        {
            let raw = Connection::open(&path).unwrap();
            raw.execute_batch(V2_SCHEMA_SQL).unwrap();
            raw.execute_batch(
                "INSERT INTO edge VALUES ('docs/a.md', 0, 3, 'file', NULL, 'b', NULL, 'b', 'depends_on'); \
                 PRAGMA user_version = 4;",
            )
            .unwrap();
        }
        let conn = open(&path).expect("a version-4 derived index is rebuilt on open");
        assert_eq!(user_version(&conn), SCHEMA_VERSION);
        assert_eq!(table_names(&conn), V5_TABLES);
        assert!(column_names(&conn, "edge").contains(&"origin".to_owned()));
        assert!(column_names(&conn, "edge").contains(&"canonical_rel".to_owned()));
        assert!(column_names(&conn, "edge").contains(&"direction".to_owned()));
        let rows: i64 = conn
            .query_row("SELECT count(*) FROM edge", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 0, "the old v4 rows are dropped and rebuilt cleanly");
    }

    // mutation: compare only the table count of a version-2 file, or rebuild any version 2.
    #[test]
    fn a_version_two_file_holding_another_schema_object_is_refused_and_left_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let cases = [
            ("another table", "CREATE TABLE notes (x);"),
            ("a view", "CREATE VIEW zz AS SELECT 1 AS x;"),
            (
                "an index of a v2 table",
                "CREATE INDEX problem_k ON problem (kind);",
            ),
        ];
        for (i, (what, sql)) in cases.into_iter().enumerate() {
            let path = dir.path().join(format!("case{i}.db"));
            {
                let raw = Connection::open(&path).unwrap();
                raw.execute_batch(V2_SCHEMA_SQL).unwrap();
                raw.execute_batch(sql).unwrap();
                raw.pragma_update(None, "user_version", 2).unwrap();
            }
            assert_older_file_refused(&path, what);
            let raw = Connection::open(&path).unwrap();
            assert_eq!(user_version(&raw), 2, "{what}");
        }
    }

    // mutation: drop the `one = 1` check, or the primary key that holds one row.
    #[test]
    fn history_meta_holds_one_row() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO history_meta (one, commit_sha, parser_version, shallow) \
             VALUES (1, 'a', '3', 0)",
            [],
        )
        .unwrap();
        let again = conn
            .execute(
                "INSERT INTO history_meta (one, commit_sha, parser_version, shallow) \
                 VALUES (1, 'b', '3', 0)",
                [],
            )
            .expect_err("a second row with one = 1 is a duplicate");
        assert!(again.to_string().contains("UNIQUE"), "{again}");
        let other = conn
            .execute(
                "INSERT INTO history_meta (one, commit_sha, parser_version, shallow) \
                 VALUES (2, 'c', '3', 0)",
                [],
            )
            .expect_err("`one` other than 1 breaks the CHECK");
        assert!(other.to_string().contains("CHECK"), "{other}");
        let rows: i64 = conn
            .query_row("SELECT count(*) FROM history_meta", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 1);
    }

    // mutation: leave a version-1 file as it is (return before the drop).
    #[test]
    fn a_real_version_1_file_in_wal_mode_with_rows_is_rebuilt_empty_and_then_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("derived.db");
        {
            let raw = Connection::open(&path).unwrap();
            let mode: String = raw
                .pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get(0))
                .unwrap();
            assert_eq!(mode, "wal");
            raw.execute_batch(V1_SCHEMA_SQL).unwrap();
            raw.execute_batch(
                "INSERT INTO document (rel_path, \"key\", kind, status, owners, tags, confidence, \
                 sha256) VALUES ('docs/a.md', 'k-a', 'spec', 'draft', '[]', '[]', 0.5, 'abc'); \
                 INSERT INTO edge (src_rel_path, ord, line, kind) VALUES ('docs/a.md', 0, 1, 'file'); \
                 INSERT INTO skipped (rel_path, reason) VALUES ('z.md', 'symlink'); \
                 INSERT INTO parse_cache VALUES ('abc', 'docs/a.md', 'r', '1', NULL, '{}', '[]', \
                 '[]', '[]'); \
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        }

        let conn = open(&path).expect("a real v1 file is rebuilt");
        assert_eq!(user_version(&conn), SCHEMA_VERSION);
        assert_eq!(table_names(&conn), V5_TABLES);
        for table in V5_TABLES {
            let rows: i64 = conn
                .query_row(&format!("SELECT count(*) FROM \"{table}\""), [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(rows, 0, "{table} is empty after the rebuild");
        }
        assert!(column_names(&conn, "edge").contains(&"rel".to_owned()));
        assert!(column_names(&conn, "parse_cache").contains(&"facts_json".to_owned()));
        let mode: String = conn
            .pragma_query_value(None, "journal_mode", |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
        let after_first = master_snapshot(&conn);
        drop(conn);

        let conn = open(&path).unwrap();
        assert_eq!(user_version(&conn), SCHEMA_VERSION);
        assert_eq!(
            master_snapshot(&conn),
            after_first,
            "a second open changes nothing"
        );
    }

    #[test]
    fn dump_all_is_sorted_and_stable_across_insert_order() {
        let fill = |conn: &Connection, reverse: bool| {
            let mut docs = vec![
                ("docs/b.md", "k-b"),
                ("docs/a.md", "k-a"),
                ("docs/c.md", "k-c"),
            ];
            let mut edges = vec![
                ("docs/a.md", 1_i64, 7_i64),
                ("docs/a.md", 0, 3),
                ("docs/b.md", 0, 9),
            ];
            let mut problems = vec![("key_collision", "k-a"), ("key_collision", "k-b")];
            if reverse {
                docs.reverse();
                edges.reverse();
                problems.reverse();
            }
            for (p, k) in docs {
                insert_document(conn, p, k);
            }
            for (s, o, l) in edges {
                insert_edge(conn, s, o, l);
            }
            for (k, key) in problems {
                insert_problem(conn, k, key);
            }
            insert_skipped(conn, "z.md", "symlink").unwrap();
            insert_skipped(conn, "y.md", "not_utf8").unwrap();
        };
        let forward = open_in_memory().unwrap();
        fill(&forward, false);
        let backward = open_in_memory().unwrap();
        fill(&backward, true);

        let (a, b) = (dump_all(&forward), dump_all(&backward));
        assert_eq!(a, b, "the dump must not depend on insert order or rowids");

        // Sorted: document rows by their rendered text, edge rows likewise.
        let docs: Vec<&str> = a["document"].iter().map(|r| r[0].as_str()).collect();
        assert_eq!(docs, ["T:docs/a.md", "T:docs/b.md", "T:docs/c.md"]);
        let mut sorted = a["edge"].clone();
        sorted.sort();
        assert_eq!(a["edge"], sorted);
        assert_eq!(a["edge"][0][..3], ["T:docs/a.md", "I:0", "I:3"]);
        // Every table but parse_cache is present, empty ones included.
        let tables: Vec<&str> = a.keys().map(String::as_str).collect();
        assert_eq!(
            tables,
            [
                "anchor",
                "augmentation",
                "checkout",
                "chunk",
                "doc_history",
                "document",
                "edge",
                "entry",
                "entry_doc",
                "event",
                "history_meta",
                "problem",
                "skipped",
                "worktree_layer"
            ]
        );
        assert!(a["checkout"].is_empty() && a["chunk"].is_empty());

        // The tree dump is the same minus the two history tables, whatever they hold.
        let tree = dump_tree(&forward);
        let tree_tables: Vec<&str> = tree.keys().map(String::as_str).collect();
        assert_eq!(
            tree_tables,
            tables
                .iter()
                .copied()
                .filter(|t| *t != "history_meta" && *t != "doc_history")
                .collect::<Vec<_>>()
        );
        assert_eq!(tree["document"], a["document"]);
        assert_eq!(tree["edge"], a["edge"]);
    }

    #[test]
    fn the_dump_leaves_out_the_clone_identity_columns() {
        let make = |root: &str, sha: &str| {
            let conn = open_in_memory().unwrap();
            conn.execute(
                "INSERT INTO checkout (root, repo_name, name_source, rules_source, commit_sha, \
                 inputs_digest) VALUES (?1, 'repo-x', 'committed', 'committed+builtin', ?2, 'digest-x')",
                params![root, sha],
            )
            .unwrap();
            conn
        };
        let one = dump_all(&make("/clone/one", "1111"));
        let two = dump_all(&make("/clone/two", "2222"));
        assert_eq!(
            one, two,
            "root and commit_sha are left out of the dump: two clones differ in the root, and one \
             tree committed twice differs in the commit_sha"
        );
        assert_eq!(
            one["checkout"],
            [[
                "T:repo-x",
                "T:committed",
                "T:committed+builtin",
                "T:digest-x"
            ]]
        );
    }
    #[test]
    fn an_edge_has_a_nullable_dst_key_after_the_target_columns_and_the_dump_shows_it() {
        let conn = open_in_memory().unwrap();
        let columns: Vec<(String, i64)> = conn
            .prepare("SELECT name, \"notnull\" FROM pragma_table_info('edge') ORDER BY cid")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let names: Vec<&str> = columns.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            [
                "src_rel_path",
                "ord",
                "line",
                "kind",
                "target_repo",
                "target_key",
                "target_token",
                "dst_key",
                "rel",
                "origin",
                "canonical_rel",
                "direction"
            ]
        );
        let dst_at = names.iter().position(|n| *n == "dst_key").unwrap();
        assert_eq!(columns[dst_at].1, 0, "dst_key may be NULL");
        assert_eq!(columns[8].1, 0, "rel may be NULL");
        assert_eq!(columns[9].1, 1, "origin is NOT NULL");
        assert_eq!(columns[10].1, 0, "canonical_rel may be NULL");
        assert_eq!(columns[11].1, 0, "direction may be NULL");

        for (ord, dst) in [(0_i64, Some("dst-doc")), (1, None)] {
            conn.execute(
                "INSERT INTO edge (src_rel_path, ord, line, kind, target_repo, target_key, \
                 target_token, dst_key, origin) VALUES ('a.md', ?1, 1, 'file', NULL, 'k', NULL, ?2, 'prose_cite')",
                params![ord, dst],
            )
            .unwrap();
        }
        let dump = dump_all(&conn);
        let dst: Vec<&str> = dump["edge"].iter().map(|r| r[dst_at].as_str()).collect();
        assert_eq!(dst, ["T:dst-doc", "N"]);
        assert!(
            dump["edge"].iter().all(|r| r[8] == "N"),
            "rel is NULL when no relation label gives it"
        );
    }

    #[test]
    fn a_version_four_file_is_emptied_and_rebuilt_with_anchor_and_kg_edge_indexes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("derived.db");
        older_file(&path, 4, &V2_TABLES);
        {
            let raw = Connection::open(&path).unwrap();
            raw.execute_batch("INSERT INTO document VALUES ('docs/a.md');")
                .unwrap();
        }

        let conn = open(&path).expect("a v4 file made of the v2..v4 tables is rebuilt");
        assert_eq!(user_version(&conn), 5);
        assert_eq!(table_names(&conn), V5_TABLES);
        assert_eq!(
            column_names(&conn, "anchor"),
            [
                "src_rel_path",
                "ord",
                "target_path",
                "target_fragment",
                "kind",
                "anchor_scope",
                "recorded_sha256",
            ]
        );
        let indexes: Vec<String> = conn
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = 'index' \
                 AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY name",
            )
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(
            indexes,
            [
                "anchor_target_fragment",
                "anchor_target_path",
                "edge_dst_canonical",
            ]
        );
    }

    #[test]
    fn no_table_has_a_timestamp_or_random_default() {
        let conn = open_in_memory().unwrap();
        let mut found = Vec::new();

        // Strong form: the schema has no default and no generated column at all, so nothing in a
        // row can come from a clock or a random source. `table_xinfo` (not `table_info`) lists
        // generated columns too.
        for table in table_names(&conn) {
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT name, dflt_value, hidden FROM pragma_table_xinfo('{table}')"
                ))
                .unwrap();
            let cols: Vec<(String, Option<String>, i64)> = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            for (col, dflt, hidden) in cols {
                if let Some(dflt) = dflt {
                    found.push(format!("{table}.{col} has DEFAULT {dflt}"));
                }
                if hidden != 0 {
                    found.push(format!("{table}.{col} is hidden or generated ({hidden})"));
                }
            }
        }
        // No trigger at all.
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'trigger'")
            .unwrap();
        let triggers: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        found.extend(triggers.into_iter().map(|t| format!("trigger {t}")));

        // Second check: no clock or random function named anywhere in the stored schema text.
        let banned = [
            "datetime",
            "random",
            "uuid",
            "current_timestamp",
            "current_date",
            "current_time",
            "strftime",
            "julianday",
            "unixepoch",
            "'now'",
        ];
        let mut stmt = conn
            .prepare("SELECT name, sql FROM sqlite_master WHERE sql IS NOT NULL")
            .unwrap();
        let objects: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        for (name, sql) in objects {
            let sql = sql.to_lowercase();
            if let Some(word) = banned.iter().find(|b| sql.contains(**b)) {
                found.push(format!("{name} mentions {word}"));
            }
        }
        assert!(
            found.is_empty(),
            "a derived row must be deterministic: {found:?}"
        );
    }

    #[test]
    fn skipped_is_keyed_on_path_and_reason() {
        let conn = open_in_memory().unwrap();
        // A lossy `not_utf8` path (U+FFFD) can equal a real path: both rows must fit.
        insert_skipped(&conn, "docs/a\u{FFFD}.md", "not_utf8").unwrap();
        insert_skipped(&conn, "docs/a\u{FFFD}.md", "outside_key_space").unwrap();
        let err = insert_skipped(&conn, "docs/a\u{FFFD}.md", "not_utf8")
            .expect_err("the same (rel_path, reason) twice is a duplicate");
        assert!(err.to_string().contains("UNIQUE"), "{err}");
        assert_eq!(dump_all(&conn)["skipped"].len(), 2);
    }
    /// A document row whose only variable column is `title` (nullable TEXT).
    fn document_with_title(title: Option<&str>) -> Connection {
        let conn = open_in_memory().unwrap();
        insert_document(&conn, "docs/a.md", "k-a");
        conn.execute("UPDATE document SET title = ?1", params![title])
            .unwrap();
        conn
    }

    #[test]
    fn the_dump_tells_a_missing_value_from_the_text_null() {
        let missing = dump_all(&document_with_title(None));
        let text_null = dump_all(&document_with_title(Some("NULL")));
        let empty = dump_all(&document_with_title(Some("")));
        assert_ne!(
            missing, text_null,
            "NULL and the text NULL must dump differently"
        );
        assert_ne!(missing, empty);
        assert_ne!(text_null, empty);
        assert_eq!(missing["document"][0][5], "N");
        assert_eq!(text_null["document"][0][5], "T:NULL");
    }

    #[test]
    fn the_dump_tells_every_sqlite_type_apart() {
        use rusqlite::types::ValueRef;
        // No column of the schema keeps integer 1 and text "1" apart (type affinity converts
        // one into the other on insert), so the renderer is checked directly.
        let rendered = [
            render(ValueRef::Null),
            render(ValueRef::Integer(1)),
            render(ValueRef::Real(1.0)),
            render(ValueRef::Text(b"1")),
            render(ValueRef::Text(b"NULL")),
            render(ValueRef::Blob(&[1])),
        ];
        let distinct: std::collections::BTreeSet<&String> = rendered.iter().collect();
        assert_eq!(distinct.len(), rendered.len(), "{rendered:?}");
        assert_eq!(rendered, ["N", "I:1", "R:1.0", "T:1", "T:NULL", "B:01"]);
    }

    #[test]
    fn open_refuses_a_foreign_database_by_name_and_leaves_it_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("catalog.db");
        {
            let raw = Connection::open(&path).unwrap();
            raw.execute_batch("CREATE TABLE chunks (id TEXT); INSERT INTO chunks VALUES ('x');")
                .unwrap();
        }
        let before = std::fs::read(&path).unwrap();
        assert_eq!(
            before[18..20],
            [1, 1],
            "a rollback-journal file to start from"
        );

        let err = open(&path).expect_err("a foreign database must be refused");
        let text = err.to_string();
        assert!(
            text.contains(&path.display().to_string()) && text.contains("not a derived index"),
            "the refusal names the file: {text}"
        );
        assert!(
            std::fs::read(&path).unwrap() == before,
            "a refused open leaves the file byte-for-byte unchanged"
        );
        let raw = Connection::open(&path).unwrap();
        assert_eq!(table_names(&raw), ["chunks"], "no derived table was added");
        assert_eq!(user_version(&raw), 0);
        let rows: i64 = raw
            .query_row("SELECT count(*) FROM chunks", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 1);
    }
    #[cfg(unix)]
    #[test]
    fn the_refusal_names_the_path_as_the_caller_spelled_it() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real");
        std::fs::create_dir(&real).unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        {
            let raw = Connection::open(real.join("catalog.db")).unwrap();
            raw.execute_batch("CREATE TABLE chunks (id TEXT);").unwrap();
        }

        // SQLite reports the resolved path (`real/catalog.db`); the message must not.
        let spelled = link.join("catalog.db");
        let err = open(&spelled).expect_err("a foreign database must be refused");
        let text = err.to_string();
        assert!(
            text.contains(&spelled.display().to_string()),
            "the refusal names the path the caller gave ({}): {text}",
            spelled.display()
        );
    }

    #[test]
    fn a_fresh_file_and_an_empty_existing_file_still_open() {
        let dir = tempfile::tempdir().unwrap();

        let fresh = dir.path().join("fresh.db");
        assert_eq!(user_version(&open(&fresh).unwrap()), SCHEMA_VERSION);

        // A zero-byte file.
        let zero = dir.path().join("zero.db");
        std::fs::write(&zero, b"").unwrap();
        assert_eq!(user_version(&open(&zero).unwrap()), SCHEMA_VERSION);

        // A real SQLite file with no table (one was created and dropped).
        let emptied = dir.path().join("emptied.db");
        {
            let raw = Connection::open(&emptied).unwrap();
            raw.execute_batch("CREATE TABLE t (x); DROP TABLE t;")
                .unwrap();
        }
        let conn = open(&emptied).unwrap();
        assert_eq!(user_version(&conn), SCHEMA_VERSION);
        assert_eq!(table_names(&conn).len(), V5_TABLES.len());
    }

    // mutation: return the old directory (`root.join("derived.db")`).
    #[test]
    fn the_new_catalog_is_in_the_checkouts_codescout_directory() {
        assert_eq!(
            derived_catalog_in(Path::new("/r")),
            Path::new("/r/.codescout/derived.db")
        );
    }
}
