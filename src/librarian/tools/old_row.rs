//! The old catalog's row of a document the derived arm wrote (E6a-R4).
//!
//! A derived write edits the file and leaves the old catalog alone, except for one row: the one
//! whose `abs_path` is the file just written. [`refresh_old_row_if_present`] keeps that row in step
//! with the file (its status, title, owners, tags, content hash and times), so doctor's
//! `row_behind_file` stays quiet and an old-path answer of a mixed umbrella is fresh. It never
//! inserts a row, never touches a row at another path (in a linked-worktree session, never the
//! main checkout's row) and never deletes one.

use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};

use super::write_target::WriteTarget;
use super::ToolContext;
use crate::librarian::catalog::Catalog;

/// The id of the old catalog's row whose `abs_path` is `abs_path`, if the catalog has one. Takes
/// the catalog the caller already holds: the mutex is not reentrant.
pub(crate) fn row_id_at(cat: &Catalog, abs_path: &Path) -> Result<Option<String>> {
    cat.conn
        .query_row(
            "SELECT id FROM artifact WHERE abs_path = ?1",
            params![crate::util::fs::RepoPath::from(abs_path)],
            |r| r.get(0),
        )
        .optional()
        .context("reading the old catalog's row at the document's path")
}

/// Bring the old row at `target.abs_path` in step with the file there; `true` when a row was
/// there and was updated, `false` when the catalog holds none (nothing is inserted).
///
/// One `UPDATE` of `status`, `title`, `owners`, `tags`, `file_sha256`, `file_mtime` and
/// `updated_at`, from the file as it is on disk now (read here through the read door, so the
/// caller needs to have written it). The four metadata columns are what the derived build derives
/// from the file's text and the classification rules (`derive_metadata`), which is the indexer's
/// formula: the status is the file's, else the matching rule's, else `draft`; the title is the
/// file's, else its first heading; the tags are the file's, then those of the matching rule
/// (`ctx.rules`, the rules the old indexer applies), so a tag a rule adds stays on the row.
/// Owners and tags are stored sorted. Holds the catalog lock only for the update.
pub(crate) fn refresh_old_row_if_present(ctx: &ToolContext, target: &WriteTarget) -> Result<bool> {
    let bytes = crate::librarian::read_door::ReadDoor::new(super::managed_roots(ctx))
        .bytes(&target.abs_path)
        .map_err(crate::librarian::read_door::ReadError::into_anyhow)
        .with_context(|| format!("reading `{}` to refresh its old row", target.rel_path))?;
    let text = String::from_utf8_lossy(&bytes);
    let (fm, body) = crate::librarian::frontmatter::parse(&text).unwrap_or((None, ""));
    let meta = crate::librarian::derived::build::derive_metadata(
        &target.rel_path,
        fm.as_ref(),
        body,
        &ctx.rules,
    );
    let file_mtime = std::fs::metadata(&target.abs_path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64);
    let now = chrono::Utc::now().timestamp_millis();
    let sha = crate::librarian::util::sha_of_bytes(&bytes);

    let cat = ctx.catalog.lock();
    let Some(id) = row_id_at(&cat, &target.abs_path)? else {
        return Ok(false);
    };
    let changed = cat.conn.execute(
        "UPDATE artifact SET status = ?2, title = ?3, owners = ?4, tags = ?5,
            file_sha256 = ?6, file_mtime = ?7, updated_at = ?8
         WHERE id = ?1",
        params![
            id,
            meta.status,
            meta.title,
            serde_json::to_string(&meta.owners)?,
            serde_json::to_string(&meta.tags)?,
            sha,
            file_mtime.unwrap_or(now),
            now,
        ],
    )?;
    Ok(changed > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::{self, TestArtifactRowBuilder};
    use crate::librarian::derived::query::DocumentRow;
    use crate::librarian::tools::TestToolContextBuilder;

    fn target_of(abs_path: &Path) -> WriteTarget {
        WriteTarget {
            rel_path: "docs/a.md".into(),
            abs_path: abs_path.to_path_buf(),
            key: Some("a".into()),
            row: DocumentRow {
                rel_path: "docs/a.md".into(),
                key: Some("a".into()),
                kind: "spec".into(),
                status: "draft".into(),
                title: Some("A".into()),
                owners: vec![],
                tags: vec![],
                topic: None,
                time_scope: None,
                confidence: 1.0,
                uncommitted: false,
                created_at_ms: None,
                updated_at_ms: None,
            },
            old_id: "0123456789abcdef".into(),
        }
    }

    fn ctx_with(rows: &[artifact::ArtifactRow]) -> ToolContext {
        let cat = Catalog::open_in_memory().unwrap();
        for row in rows {
            artifact::upsert(&cat, row).unwrap();
        }
        TestToolContextBuilder::new(cat).build()
    }

    fn row_at(id: &str, path: &Path) -> artifact::ArtifactRow {
        TestArtifactRowBuilder::new(id)
            .with_abs_path(path)
            .with_kind("spec")
            .with_status("draft")
            .with_title("A")
            .with_tags(vec!["rule-tag".into(), "old".into()])
            .with_file_sha256("stale")
            .with_updated_at(1)
            .build()
    }

    const FILE: &str = "---\nkind: spec\ntitle: New title\nstatus: active\nowners:\n- zed\ntags:\n- fresh\n---\n\n# Heading\n\nbody\n";

    /// One `UPDATE` of the seven fields on the row at the target's path: the row moves, a row at
    /// another path does not, and the id and the other columns stay.
    #[test]
    fn the_row_at_the_targets_path_is_refreshed_and_no_other() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("a.md");
        let other = tmp.path().join("b.md");
        std::fs::write(&path, FILE).unwrap();
        std::fs::write(&other, FILE).unwrap();
        let ctx = ctx_with(&[
            row_at("aaaaaaaaaaaaaaaa", &path),
            row_at("bbbbbbbbbbbbbbbb", &other),
        ]);
        let other_before = artifact::get(&ctx.catalog.lock(), "bbbbbbbbbbbbbbbb")
            .unwrap()
            .unwrap();

        let target = target_of(&path);
        assert!(refresh_old_row_if_present(&ctx, &target).unwrap());

        let cat = ctx.catalog.lock();
        let row = artifact::get(&cat, "aaaaaaaaaaaaaaaa").unwrap().unwrap();
        assert_eq!(row.status, "active");
        assert_eq!(row.title.as_deref(), Some("New title"));
        assert_eq!(row.owners, vec!["zed".to_string()]);
        assert_eq!(row.tags, vec!["fresh".to_string()]);
        assert_eq!(
            row.file_sha256,
            crate::librarian::util::sha_of_bytes(FILE.as_bytes())
        );
        assert!(row.updated_at > 1, "updated_at moved");
        assert_eq!(row.kind, "spec", "the other columns stay");
        assert_eq!(
            artifact::get(&cat, "bbbbbbbbbbbbbbbb").unwrap().unwrap(),
            other_before,
            "a row at another path is not touched"
        );
    }

    /// No row at the path: nothing is inserted, whatever other rows exist.
    #[test]
    fn a_path_without_a_row_inserts_none() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("a.md");
        let other = tmp.path().join("b.md");
        std::fs::write(&path, FILE).unwrap();
        let ctx = ctx_with(&[row_at("bbbbbbbbbbbbbbbb", &other)]);

        assert!(!refresh_old_row_if_present(&ctx, &target_of(&path)).unwrap());

        let count: i64 = ctx
            .catalog
            .lock()
            .conn
            .query_row("SELECT count(*) FROM artifact", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1, "no row was inserted");
    }

    /// A file with no frontmatter gets what the indexer derives: the first heading titles it, and
    /// with no kind and no rule its status is `unknown` and it has no owners and no tags.
    #[test]
    fn a_file_without_frontmatter_gets_the_derived_metadata() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("a.md");
        std::fs::write(&path, "# Only a heading\n\nbody\n").unwrap();
        let ctx = ctx_with(&[row_at("aaaaaaaaaaaaaaaa", &path)]);

        assert!(refresh_old_row_if_present(&ctx, &target_of(&path)).unwrap());

        let row = artifact::get(&ctx.catalog.lock(), "aaaaaaaaaaaaaaaa")
            .unwrap()
            .unwrap();
        assert_eq!(row.status, "unknown");
        assert_eq!(row.title.as_deref(), Some("Only a heading"));
        assert!(row.owners.is_empty() && row.tags.is_empty());
    }
}
