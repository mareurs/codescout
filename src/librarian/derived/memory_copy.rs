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

use anyhow::Context;
use rusqlite::{params, Connection};

use super::build::{BuildInput, PARSER_VERSION};
use super::reader::{readonly_uris, MMAP_BYTES};
use super::schema;
use super::worktree::update_unless_full;

/// The tables a copy does not take whole.
const NOT_COPIED: [&str; 4] = ["chunk", "parse_cache", "doc_history", "history_meta"];

/// The index at `source` in memory, brought to `head` with the working tree of `root` laid over
/// it; `None` when the refresh would have to rewrite every table, which costs more than the
/// caller's own scan. `source` is the index of this checkout, or the main checkout's for a linked
/// worktree that has none. It is opened read-only and no side file is made beside it.
pub(super) fn current_copy(
    source: &Path,
    repo: &git2::Repository,
    head: &git2::Commit,
    root: &Path,
) -> anyhow::Result<Option<Connection>> {
    let mut conn = schema::open_in_memory()?;
    copy_rows(&mut conn, source, head)?;
    let input = BuildInput::from_commit(repo, head, root)?;
    Ok(update_unless_full(&mut conn, &input)?.map(|_| conn))
}

fn copy_rows(conn: &mut Connection, source: &Path, head: &git2::Commit) -> anyhow::Result<()> {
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
    // One transaction, so every table is read from one snapshot.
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
    // The history is not copied; this row keeps the refresh from walking it.
    tx.execute(
        "INSERT INTO main.history_meta (one, commit_sha, parser_version, shallow) \
         VALUES (1, ?1, ?2, 0)",
        params![head.id().to_string(), PARSER_VERSION],
    )?;
    tx.commit()?;
    conn.execute("DETACH DATABASE stored", [])?;
    Ok(())
}
