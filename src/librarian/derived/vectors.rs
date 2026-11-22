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
    conn.busy_timeout(std::time::Duration::from_millis(
        super::schema::BUSY_TIMEOUT_MS as u64,
    ))?;
    let refuse = |version: i64| -> anyhow::Result<()> {
        if version > FORMAT_VERSION {
            bail!("{VECTORS_REL} was made by a newer codescout than this one");
        }
        if version < 0 {
            bail!("{VECTORS_REL} has an invalid version");
        }
        Ok(())
    };
    let version = read_version(&conn).context("the vectors sidecar is not a database")?;
    refuse(version)?;
    if version == 0 {
        let tables: i64 = conn.query_row(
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
    conn.pragma_update(None, "journal_mode", "WAL")?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::derived::guard::IGNORE_LINE;
    use crate::librarian::derived::testkit::{committed_checkout, opted_in};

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
