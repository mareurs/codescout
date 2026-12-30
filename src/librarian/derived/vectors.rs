//! The vectors sidecar `.codescout/derived.db.vectors`, beside `derived.db`: which chunk was
//! embedded under which model and input hash (the markers). `derived.db`'s schema is not touched.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::Connection;

/// The sidecar's path relative to a checkout root.
pub const VECTORS_REL: &str = ".codescout/derived.db.vectors";

/// The sidecar of the checkout at `root`.
pub fn vectors_in(root: &Path) -> PathBuf {
    root.join(VECTORS_REL)
}

/// The sidecar's `PRAGMA user_version`. A newer file is refused; an older one is rebuilt empty.
const FORMAT_VERSION: i64 = 1;

const CREATE_MARKER: &str = "CREATE TABLE IF NOT EXISTS marker (chunk_id TEXT NOT NULL, \
     store_id TEXT NOT NULL, model_key TEXT NOT NULL, input_hash TEXT NOT NULL, \
     PRIMARY KEY (chunk_id, store_id)) WITHOUT ROWID";

/// The progress rows of a running derived phase (E5c-R2): the shape of `catalog_meta`, so
/// `reindex_progress` serves both. Added on every `open`, with no version bump: an E5a sidecar
/// keeps its markers, and an older binary still opens a file that holds the extra table.
const CREATE_PROGRESS: &str = "CREATE TABLE IF NOT EXISTS progress (key TEXT PRIMARY KEY, \
     value TEXT NOT NULL) WITHOUT ROWID";

fn read_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.pragma_query_value(None, "user_version", |r| r.get(0))
}

/// Open the sidecar at `path`, creating it when absent. `vec0` is registered first so a later
/// table of it opens. The version is read before any write: a newer file, a negative version and
/// another program's database (version 0 with a table in it) are refused and left unchanged.
pub fn open(path: &Path) -> anyhow::Result<Connection> {
    use anyhow::{bail, Context};
    crate::sqlite_vec_ext::register();
    let mut conn = Connection::open(path).context("the vectors sidecar cannot be opened")?;
    let busy = std::time::Duration::from_millis(super::schema::busy_timeout_ms().max(0) as u64);
    conn.busy_timeout(busy)?;
    let refuse = |version: i64| -> anyhow::Result<()> {
        if version > FORMAT_VERSION {
            bail!("{VECTORS_REL} was made by a newer codescout than this one");
        }
        if version < 0 {
            bail!("{VECTORS_REL} has an invalid version");
        }
        Ok(())
    };
    // One read snapshot for the version and the table count. A peer that opens the fresh file
    // creates its tables and sets the version in one commit, so two reads outside a transaction
    // can see version 0 and then its tables, and take the peer's sidecar for a foreign database.
    // The snapshot ends here, before the WAL switch, so a refused file is left unchanged.
    {
        let snapshot = conn.transaction()?;
        let version = read_version(&snapshot).context("the vectors sidecar is not a database")?;
        refuse(version)?;
        if version == 0 {
            let tables: i64 = snapshot.query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table'",
                [],
                |r| r.get(0),
            )?;
            if tables > 0 {
                bail!(
                    "{VECTORS_REL} is not a vectors sidecar: it is a database with tables of its own"
                );
            }
        }
    }
    crate::sqlite_wal::switch_to_wal(&conn, busy)?;
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let version = read_version(&tx)?;
    refuse(version)?;
    if version != FORMAT_VERSION {
        if version > 0 {
            // An older sidecar holds only derived rows: rebuild it empty.
            tx.execute_batch("DROP TABLE IF EXISTS marker")?;
        }
        tx.execute_batch(CREATE_MARKER)?;
        tx.pragma_update(None, "user_version", FORMAT_VERSION)?;
    }
    tx.execute_batch(CREATE_PROGRESS)?;
    tx.commit()?;
    Ok(conn)
}

/// [`open`] for the sidecar of the checkout at `git_root`, after the refusals that guard
/// `derived.db` (a link, a directory, a hard link or a tracked file at the sidecar or its side
/// files, and a checkout that does not ignore them).
pub fn open_in(git_root: &Path) -> anyhow::Result<Connection> {
    use super::guard::{refuse_unsafe_vectors_path, refuse_vectors_unless_ignored};
    let root = std::fs::canonicalize(git_root)
        .map_err(|_| anyhow::anyhow!("the checkout root cannot be resolved"))?;
    let repo = super::reader::open_checkout(&root)?;
    refuse_unsafe_vectors_path(&repo, &root)?;
    refuse_vectors_unless_ignored(&repo)?;
    std::fs::create_dir_all(root.join(".codescout"))?;
    open(&vectors_in(&root))
}

/// The markers of `store_id` made under `model_key`: chunk id to input hash.
pub fn markers(
    conn: &Connection,
    store_id: &str,
    model_key: &str,
) -> anyhow::Result<HashMap<String, String>> {
    let mut stmt = conn.prepare_cached(
        "SELECT chunk_id, input_hash FROM marker WHERE store_id = ?1 AND model_key = ?2",
    )?;
    let rows = stmt.query_map([store_id, model_key], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The chunk ids of every marker of `store_id`, whatever model made it: what the store may hold a
/// vector for, so a chunk that died under an older model is still found and its vector removed.
pub fn marked_ids(conn: &Connection, store_id: &str) -> anyhow::Result<HashSet<String>> {
    let mut stmt = conn.prepare_cached("SELECT chunk_id FROM marker WHERE store_id = ?1")?;
    let rows = stmt.query_map([store_id], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// How many markers `store_id` has, whatever model made them.
pub fn marked_count(conn: &Connection, store_id: &str) -> anyhow::Result<u64> {
    let n: i64 = conn.query_row(
        "SELECT count(*) FROM marker WHERE store_id = ?1",
        [store_id],
        |r| r.get(0),
    )?;
    Ok(n as u64)
}

/// Upsert `rows` (chunk id, input hash) as markers of `store_id` under `model_key`, in one
/// transaction.
pub fn record(
    conn: &mut Connection,
    store_id: &str,
    model_key: &str,
    rows: &[(String, String)],
) -> anyhow::Result<()> {
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    {
        let mut stmt = tx.prepare_cached(
            "INSERT OR REPLACE INTO marker (chunk_id, store_id, model_key, input_hash) \
             VALUES (?1, ?2, ?3, ?4)",
        )?;
        for (chunk_id, input_hash) in rows {
            stmt.execute([chunk_id, store_id, model_key, input_hash])?;
        }
    }
    Ok(tx.commit()?)
}

/// Delete the markers of `chunk_ids` in `store_id`; the number deleted.
pub fn forget(conn: &mut Connection, store_id: &str, chunk_ids: &[String]) -> anyhow::Result<u64> {
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut n = 0u64;
    {
        let mut stmt =
            tx.prepare_cached("DELETE FROM marker WHERE store_id = ?1 AND chunk_id = ?2")?;
        for chunk_id in chunk_ids {
            n += stmt.execute([store_id, chunk_id.as_str()])? as u64;
        }
    }
    tx.commit()?;
    Ok(n)
}

/// Delete every marker of `store_id` (a dimension change); the number deleted.
pub fn forget_model(conn: &mut Connection, store_id: &str) -> anyhow::Result<u64> {
    let n = conn.execute("DELETE FROM marker WHERE store_id = ?1", [store_id])?;
    Ok(n as u64)
}

/// How long [`read_progress`] waits on a locked file. Short: the reader is a diagnostic and a
/// WAL reader is not blocked by a writer, so a wait means something unusual.
const READ_PROGRESS_BUSY_MS: u64 = 500;

/// The derived-phase progress rows of the checkout at `git_root`, read-only (E5c-R3).
///
/// Opens the sidecar `SQLITE_OPEN_READ_ONLY`, so it takes no write lock and creates neither the
/// file, its directory nor the table: `Ok(None)` when there is no sidecar, an empty snapshot when
/// the file has no `progress` table (an E5a sidecar no derived phase has run on since). A sidecar
/// that is not a regular file is refused. Errors name no path.
pub fn read_progress(
    git_root: &Path,
) -> anyhow::Result<Option<crate::librarian::reindex_progress::Snapshot>> {
    use crate::librarian::reindex_progress::{read_all, Snapshot};
    use anyhow::Context;
    use rusqlite::OpenFlags;

    let path = vectors_in(git_root);
    let meta = match std::fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => anyhow::bail!("the vectors sidecar cannot be inspected"),
    };
    if !meta.is_file() {
        anyhow::bail!("the vectors sidecar is not a regular file");
    }
    let conn = Connection::open_with_flags(
        &path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .context("the vectors sidecar cannot be opened for reading")?;
    conn.busy_timeout(std::time::Duration::from_millis(READ_PROGRESS_BUSY_MS))?;
    let has_table: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'progress'",
            [],
            |r| r.get(0),
        )
        .context("the vectors sidecar is not readable as a database")?;
    if has_table == 0 {
        return Ok(Some(Snapshot::default()));
    }
    Ok(Some(read_all(&conn).context(
        "the vectors sidecar progress rows cannot be read",
    )?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::derived::guard::IGNORE_LINE;

    /// The sidecar of a checkout is opened by every process that indexes it; processes that start
    /// together must all get a connection. An open that switches to WAL unguarded fails with
    /// "database is locked" in a few of 480.
    /// docs/boxes/quality/bugs/2026-11-23-two-codescout-cli-processes-that-start-together-can-fail.md
    #[test]
    fn simultaneous_opens_of_a_fresh_vectors_sidecar_all_succeed() {
        use crate::librarian::derived::schema::with_busy_timeout;
        use crate::sqlite_wal::test_support::{assert_simultaneous_fresh_opens, PATIENT};
        assert_simultaneous_fresh_opens("vectors sidecar", |p| {
            with_busy_timeout(PATIENT.as_millis() as i64, || open(p)).map(drop)
        });
    }
    #[cfg(unix)]
    use crate::librarian::derived::testkit::committed_checkout;
    use crate::librarian::derived::testkit::opted_in;

    fn git(root: &Path, args: &[&str]) -> std::process::Output {
        std::process::Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap()
    }

    fn row(a: &str, b: &str) -> (String, String) {
        (a.to_string(), b.to_string())
    }

    // mutation: bump FORMAT_VERSION for the new table (the markers would be dropped), or create
    // `progress` only on a fresh file.
    #[test]
    fn an_e5a_sidecar_keeps_its_markers_and_gains_the_progress_table() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v");
        {
            // As E5a's `open` made it: version 1, the marker table only, one row.
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(CREATE_MARKER).unwrap();
            conn.execute(
                "INSERT INTO marker (chunk_id, store_id, model_key, input_hash) \
                 VALUES ('c1', 's', 'm', 'h1')",
                [],
            )
            .unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
            let has: i64 = conn
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE name = 'progress'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(has, 0, "precondition: an E5a sidecar has no progress table");
        }
        let conn = open(&path).unwrap();
        let got = markers(&conn, "s", "m").unwrap();
        assert_eq!(got.get("c1").map(String::as_str), Some("h1"));
        let has: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name = 'progress'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(has, 1);
        assert_eq!(read_version(&conn).unwrap(), 1);
    }

    #[test]
    fn read_progress_creates_nothing_and_answers_none_without_a_file() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read_progress(dir.path()).unwrap().is_none());
        assert!(
            !dir.path().join(".codescout").exists(),
            "a read must create no directory"
        );
        // A sidecar that predates the table: no rows, and still no table afterwards.
        let path = vectors_in(dir.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(CREATE_MARKER).unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
        }
        let snap = read_progress(dir.path()).unwrap().unwrap();
        assert!(snap.runs.is_empty() && snap.unparseable.is_empty());
        let conn = Connection::open(&path).unwrap();
        let has: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name = 'progress'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(has, 0, "the reader must not add the table");
    }

    // mutation: open the reader read-write, or take an immediate transaction.
    #[test]
    fn read_progress_reads_while_a_writer_holds_the_write_lock() {
        let dir = tempfile::tempdir().unwrap();
        let path = vectors_in(dir.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let writer = open(&path).unwrap();
        crate::librarian::reindex_progress::publish(
            &writer,
            &crate::librarian::reindex_progress::ReindexProgress {
                pid: 7,
                started_ms: 1,
                heartbeat_ms: 2,
                done: 3,
                total: 4,
                scope: "derived".into(),
            },
        )
        .unwrap();
        writer.execute_batch("BEGIN IMMEDIATE").unwrap();
        let started = std::time::Instant::now();
        let snap = read_progress(dir.path()).unwrap().unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        assert_eq!(snap.runs.len(), 1);
        assert_eq!(snap.runs[0].done, 3);
        writer.execute_batch("ROLLBACK").unwrap();
    }

    // mutation: create the table on every open without IF NOT EXISTS, or drop rows on reopen.
    #[test]
    fn open_creates_the_marker_table_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = vectors_in(dir.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut conn = open(&path).unwrap();
        record(&mut conn, "s", "m", &[row("c1", "h1")]).unwrap();
        drop(conn);
        let conn = open(&path).unwrap();
        let got = markers(&conn, "s", "m").unwrap();
        assert_eq!(got.get("c1").map(String::as_str), Some("h1"));
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, 1);
    }

    // mutation: drop the store_id or model_key filter.
    #[test]
    fn markers_of_another_model_or_store_are_not_returned() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = open(&dir.path().join("v")).unwrap();
        record(&mut conn, "s1", "m1", &[row("c", "h")]).unwrap();
        record(&mut conn, "s2", "m1", &[row("d", "h")]).unwrap();
        assert!(markers(&conn, "s1", "m2").unwrap().is_empty());
        assert!(markers(&conn, "s3", "m1").unwrap().is_empty());
        let got = markers(&conn, "s1", "m1").unwrap();
        assert_eq!(got.len(), 1);
        assert!(got.contains_key("c"));
    }

    // mutation: filter by a model too, or drop the store_id filter.
    #[test]
    fn marked_ids_are_every_marker_of_the_store_whatever_its_model() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = open(&dir.path().join("v")).unwrap();
        record(&mut conn, "s1", "m1", &[row("a", "h")]).unwrap();
        record(&mut conn, "s1", "m2", &[row("b", "h")]).unwrap();
        record(&mut conn, "s2", "m1", &[row("c", "h")]).unwrap();
        let got = marked_ids(&conn, "s1").unwrap();
        assert_eq!(
            got,
            ["a", "b"]
                .into_iter()
                .map(String::from)
                .collect::<HashSet<_>>()
        );
        assert!(marked_ids(&conn, "s3").unwrap().is_empty());
    }

    // mutation: forget deletes across stores, or record inserts instead of upserting.
    #[test]
    fn record_then_forget_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = open(&dir.path().join("v")).unwrap();
        record(&mut conn, "s", "m", &[row("a", "1"), row("b", "2")]).unwrap();
        record(&mut conn, "s", "m", &[row("a", "3")]).unwrap();
        record(&mut conn, "other", "m", &[row("a", "9")]).unwrap();
        let got = markers(&conn, "s", "m").unwrap();
        assert_eq!(got.get("a").map(String::as_str), Some("3"));
        assert_eq!(forget(&mut conn, "s", &["a".to_string()]).unwrap(), 1);
        assert_eq!(markers(&conn, "s", "m").unwrap().len(), 1);
        assert_eq!(markers(&conn, "other", "m").unwrap().len(), 1);
        assert_eq!(forget_model(&mut conn, "s").unwrap(), 1);
        assert!(markers(&conn, "s", "m").unwrap().is_empty());
        assert_eq!(markers(&conn, "other", "m").unwrap().len(), 1);
    }

    // mutation: write a pragma or create the table before reading the version.
    #[test]
    fn a_newer_sidecar_is_refused_and_left_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v");
        {
            let c = Connection::open(&path).unwrap();
            c.pragma_update(None, "user_version", 2).unwrap();
        }
        let before = std::fs::read(&path).unwrap();
        assert!(open(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(!dir.path().join("v-wal").exists());
    }

    // mutation: skip the other-program check (version 0 with a table in it).
    #[test]
    fn another_programs_database_is_refused_and_left_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v");
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch("CREATE TABLE other(x)").unwrap();
        }
        let before = std::fs::read(&path).unwrap();
        assert!(open(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    // mutation: skip `refuse_unsafe_vectors_path` or `refuse_vectors_unless_ignored` in `open_in`.
    #[cfg(unix)]
    #[test]
    fn the_guard_refuses_a_sidecar_that_is_a_link_or_tracked() {
        // A clean opted-in checkout opens.
        let (_tmp, root) = opted_in(&[("a.md", "# A\n")]);
        assert!(open_in(&root).is_ok());

        for name in crate::librarian::derived::guard::VECTORS_NAMES {
            // A link at the name.
            let (_tmp, root) = opted_in(&[("a.md", "# A\n")]);
            std::fs::create_dir_all(root.join(".codescout")).unwrap();
            let target = root.join("elsewhere");
            std::fs::write(&target, b"x").unwrap();
            std::os::unix::fs::symlink(&target, root.join(name)).unwrap();
            let err = open_in(&root).unwrap_err().to_string();
            assert!(err.contains("is a link"), "{name}: {err}");
            assert_eq!(std::fs::read(&target).unwrap(), b"x");

            // A tracked file at the name.
            let (_tmp, root) = opted_in(&[("a.md", "# A\n")]);
            std::fs::create_dir_all(root.join(".codescout")).unwrap();
            std::fs::write(root.join(name), b"tracked").unwrap();
            assert!(git(&root, &["add", "-f", name]).status.success());
            let err = open_in(&root).unwrap_err().to_string();
            assert!(err.contains("is tracked by git"), "{name}: {err}");
            assert_eq!(std::fs::read(root.join(name)).unwrap(), b"tracked");
        }

        // A hard link at the sidecar.
        let (_tmp, root) = opted_in(&[("a.md", "# A\n")]);
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        std::fs::write(root.join("other"), b"x").unwrap();
        std::fs::hard_link(root.join("other"), vectors_in(&root)).unwrap();
        let err = open_in(&root).unwrap_err().to_string();
        assert!(err.contains("hard link"), "{err}");

        // A checkout that does not ignore the sidecar.
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        committed_checkout(&root, &[("a.md", "# A\n")]);
        let err = open_in(&root).unwrap_err().to_string();
        assert!(err.contains("does not ignore"), "{err}");
        assert!(!vectors_in(&root).exists());
    }

    // mutation: change the sidecar name so the committed glob no longer covers it.
    #[test]
    fn the_committed_ignore_line_covers_the_sidecar() {
        let (_tmp, root) = opted_in(&[("a.md", "# A\n")]);
        let out = git(&root, &["check-ignore", VECTORS_REL]);
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), VECTORS_REL);
        assert!(IGNORE_LINE.starts_with('/'));
        for name in crate::librarian::derived::guard::VECTORS_NAMES {
            assert!(git(&root, &["check-ignore", "-q", name]).status.success());
        }
    }
}
