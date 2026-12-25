//! A derived index brought up to date in memory, for a read that writes nothing on disk.
//!
//! A read verb must create and change no file (`tests/cli_box.rs`,
//! `slice3_readonly_kg_verbs_create_zero_files_under_codescout_and_garden_emits_executable_commands`),
//! so it cannot refresh the index as `reader::open_fresh` does. An index is behind after every edit
//! and every commit, and a read that then parsed every document again cost up to 60 times the read
//! of a current one. [`current_copy`] copies the stored rows into memory instead and runs the one
//! refresh ([`update_unless_full`]) on the copy.
//!
//! What the copy leaves out, because no reader of it asks: the `chunk` rows and the cached chunks
//! (200 of the 230 MB of an index of 5,700 documents), and the git history.

use std::path::Path;
use std::time::SystemTime;

use anyhow::Context;
use rusqlite::Connection;

use super::build::BuildInput;
use super::reader::{readonly_uris, MMAP_BYTES};
use super::schema;
use super::worktree::update_unless_full;

/// The tables a copy does not take whole.
const NOT_COPIED: [&str; 4] = ["chunk", "parse_cache", "doc_history", "history_meta"];

/// The index at `source` in memory, brought to `head` with the working tree of `root` laid over
/// it; `None` when the refresh would have to rewrite every table, which costs more than the
/// caller's own scan, or when other processes keep writing the index. `source` is the index of this checkout, or the main checkout's for a linked
/// worktree that has none. It is opened read-only and no side file is made beside it.
pub(super) fn current_copy(
    source: &Path,
    repo: &git2::Repository,
    head: &git2::Commit,
    root: &Path,
) -> anyhow::Result<Option<Connection>> {
    let Some(mut conn) = steady_copy(source, &|| {})? else {
        return Ok(None);
    };
    let input = BuildInput::from_commit(repo, head, root)?.without_history();
    Ok(update_unless_full(&mut conn, &input)?.map(|_| conn))
}

/// The stored rows in memory, all of one state of the file; `None` when it changed during both
/// tries. An `immutable` open takes no lock, so a writer that checkpoints meanwhile can leave the
/// old rows of one table beside the new rows of another, and the refresh would take the stored
/// layer for proof that the old documents are the new ones. `during` runs in the middle of each
/// copy: a test's place to write.
fn steady_copy(source: &Path, during: &dyn Fn()) -> anyhow::Result<Option<Connection>> {
    for _ in 0..2 {
        let before = stamp(source)?;
        let mut conn = schema::open_in_memory()?;
        let copied = copy_rows(&mut conn, source, during);
        if stamp(source)? == before {
            return copied.map(|()| Some(conn));
        }
    }
    Ok(None)
}

/// The size and the time of the file at `path`: another process that writes it changes them.
pub(super) fn stamp(path: &Path) -> anyhow::Result<(u64, SystemTime)> {
    let meta = std::fs::metadata(path).context("reading the index's file times")?;
    Ok((meta.len(), meta.modified()?))
}

fn copy_rows(conn: &mut Connection, source: &Path, during: &dyn Fn()) -> anyhow::Result<()> {
    let mut attached = Err(anyhow::anyhow!("the index has no file URI"));
    for uri in readonly_uris(source) {
        attached = conn
            .execute("ATTACH DATABASE ?1 AS stored", [&uri])
            .map(|_| ())
            .context("attaching the index read-only");
        if attached.is_ok() {
            break;
        }
    }
    attached?;
    conn.pragma_update(Some("stored"), "mmap_size", MMAP_BYTES)?;
    // One snapshot when the index has an active WAL; `steady_copy` covers an `immutable` open.
    let tx = conn.transaction()?;
    let version: i64 = tx.query_row("PRAGMA stored.user_version", [], |r| r.get(0))?;
    anyhow::ensure!(
        version == schema::SCHEMA_VERSION,
        "the index has another schema version"
    );
    let tables: Vec<String> = tx
        .prepare("SELECT name FROM main.sqlite_master WHERE type = 'table'")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for table in tables.iter().filter(|t| !NOT_COPIED.contains(&t.as_str())) {
        tx.execute(
            &format!("INSERT INTO main.\"{table}\" SELECT * FROM stored.\"{table}\""),
            [],
        )
        .with_context(|| format!("copying the {table} rows"))?;
        if table == "document" {
            during();
        }
    }
    // Readers ask `facts_json`. With no chunks a row does not decode, so a document the refresh
    // rereads is parsed again.
    tx.execute(
        "INSERT INTO main.parse_cache (sha256, rel_path, rules_hash, parser_version, parse_note, \
         metadata_json, entries_json, citations_json, chunks_json, facts_json) \
         SELECT sha256, rel_path, rules_hash, parser_version, parse_note, metadata_json, \
         entries_json, citations_json, '', facts_json FROM stored.parse_cache",
        [],
    )
    .context("copying the parse cache")?;
    tx.commit()?;
    conn.execute("DETACH DATABASE stored", [])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::librarian::derived::reader::{open_fresh, open_readonly};
    use crate::librarian::derived::schema::derived_catalog_in;
    use crate::librarian::derived::testkit::{clone_repo, git, opted_in};

    fn count(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    /// Another process edits a document and refreshes the index.
    fn write_and_refresh(root: &Path, title: &str) {
        std::fs::write(root.join("docs/a.md"), format!("# {title}\n")).unwrap();
        drop(open_fresh(root).unwrap());
    }

    #[test]
    fn a_refresh_during_the_copy_is_seen_and_the_copy_is_made_again() {
        let (_tmp, root) = opted_in(&[("docs/a.md", "# Old\n"), ("docs/b.md", "# B\n")]);
        drop(open_fresh(&root).unwrap());
        let source = derived_catalog_in(&root);
        let copies = Cell::new(0);
        let conn = steady_copy(&source, &|| {
            copies.set(copies.get() + 1);
            if copies.get() == 1 {
                write_and_refresh(&root, "New");
            }
        })
        .unwrap()
        .expect("the second try is steady");
        assert_eq!(copies.get(), 2);
        // The layer row says that the document is the file on disk, so the title must be its own.
        assert_eq!(count(&conn, "SELECT count(*) FROM worktree_layer"), 1);
        assert_eq!(
            count(&conn, "SELECT count(*) FROM document WHERE title = 'New'"),
            1
        );
    }

    #[test]
    fn an_index_that_changes_during_each_copy_gives_none() {
        let (_tmp, root) = opted_in(&[("docs/a.md", "# Old\n")]);
        drop(open_fresh(&root).unwrap());
        let copies = Cell::new(0);
        let copy = steady_copy(&derived_catalog_in(&root), &|| {
            copies.set(copies.get() + 1);
            write_and_refresh(&root, &format!("Title {}", copies.get()));
        });
        assert!(copy.unwrap().is_none());
        assert_eq!(copies.get(), 2);
    }

    #[test]
    fn a_read_walks_no_history_even_in_a_shallow_clone() {
        let (tmp, root) = opted_in(&[("docs/a.md", "# A\n")]);
        let shallow = tmp.path().join("shallow");
        clone_repo(&root, &shallow);
        let head = git(&shallow, &["rev-parse", "HEAD"]);
        std::fs::write(shallow.join(".git/shallow"), head).unwrap();
        assert!(git2::Repository::open(&shallow).unwrap().is_shallow());
        for checkout in [&root, &shallow] {
            drop(open_fresh(checkout).unwrap());
            std::fs::write(checkout.join("docs/a.md"), "# Edited\n").unwrap();
            let conn = open_readonly(checkout).expect("a copy in memory");
            assert_eq!(
                count(
                    &conn,
                    "SELECT count(*) FROM document WHERE title = 'Edited'"
                ),
                1
            );
            assert_eq!(count(&conn, "SELECT count(*) FROM history_meta"), 0);
            assert_eq!(count(&conn, "SELECT count(*) FROM doc_history"), 0);
        }
    }

    #[test]
    fn an_index_of_other_rules_is_not_rebuilt_in_memory() {
        let (_tmp, root) = opted_in(&[("docs/a.md", "# A\n")]);
        drop(open_fresh(&root).unwrap());
        rusqlite::Connection::open(derived_catalog_in(&root))
            .unwrap()
            .execute("UPDATE checkout SET inputs_digest = 'other'", [])
            .unwrap();
        std::fs::write(root.join("docs/a.md"), "# Edited\n").unwrap();
        assert!(open_readonly(&root).is_none());
    }
}
