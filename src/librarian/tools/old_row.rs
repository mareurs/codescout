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
use crate::librarian::catalog::{artifact, Catalog};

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
/// `updated_at`, from the file as it is on disk now (read here, so the caller needs to have
/// written it). A field the file does not state keeps the row's value: no `status` line keeps the
/// status, no title (neither frontmatter nor a first heading) keeps the title, and a file with no
/// frontmatter block keeps the owners and tags. A tag the row holds that the index never saw in
/// the file (one a classifier rule added) stays; one the write removed from the file goes.
/// Holds the catalog lock only for the update, never across the file read.
pub(crate) fn refresh_old_row_if_present(ctx: &ToolContext, target: &WriteTarget) -> Result<bool> {
    let bytes = crate::librarian::read_door::ReadDoor::new(super::managed_roots(ctx))
        .bytes(&target.abs_path)
        .map_err(crate::librarian::read_door::ReadError::into_anyhow)
        .with_context(|| format!("reading `{}` to refresh its old row", target.rel_path))?;
    let text = String::from_utf8_lossy(&bytes);
    let (fm, body) = crate::librarian::frontmatter::parse(&text).unwrap_or((None, ""));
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
    let Some(row) = artifact::get(&cat, &id)? else {
        return Ok(false);
    };
    let status = fm
        .as_ref()
        .and_then(|f| f.status.clone())
        .unwrap_or(row.status.clone());
    let title = fm
        .as_ref()
        .and_then(|f| f.title.clone())
        .or_else(|| crate::librarian::indexer::first_h1(body))
        .or(row.title.clone());
    let owners = fm.as_ref().map_or(row.owners.clone(), |f| f.owners.clone());
    let tags = fm.as_ref().map_or(row.tags.clone(), |f| {
        merged_tags(&f.tags, &row.tags, &target.row.tags)
    });
    let changed = cat.conn.execute(
        "UPDATE artifact SET status = ?2, title = ?3, owners = ?4, tags = ?5,
            file_sha256 = ?6, file_mtime = ?7, updated_at = ?8
         WHERE id = ?1",
        params![
            id,
            status,
            title,
            serde_json::to_string(&owners)?,
            serde_json::to_string(&tags)?,
            sha,
            file_mtime.unwrap_or(now),
            now,
        ],
    )?;
    Ok(changed > 0)
}

/// The row's tags after a write: the tags the file now states, then the row's tags that the file
/// never stated (`indexed` is what the index read from the file before the write). A write that
/// leaves the file's tags as they were leaves the row's as they are.
fn merged_tags(file_now: &[String], row: &[String], indexed: &[String]) -> Vec<String> {
    let same_set = file_now.len() == indexed.len() && file_now.iter().all(|t| indexed.contains(t));
    if same_set {
        return row.to_vec();
    }
    let mut tags = file_now.to_vec();
    for tag in row {
        if !indexed.contains(tag) && !tags.contains(tag) {
            tags.push(tag.clone());
        }
    }
    tags
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::TestArtifactRowBuilder;
    use crate::librarian::derived::query::DocumentRow;
    use crate::librarian::tools::TestToolContextBuilder;

    fn target_of(abs_path: &Path, tags: &[&str]) -> WriteTarget {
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
                tags: tags.iter().map(|t| t.to_string()).collect(),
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

        let target = target_of(&path, &["old"]);
        assert!(refresh_old_row_if_present(&ctx, &target).unwrap());

        let cat = ctx.catalog.lock();
        let row = artifact::get(&cat, "aaaaaaaaaaaaaaaa").unwrap().unwrap();
        assert_eq!(row.status, "active");
        assert_eq!(row.title.as_deref(), Some("New title"));
        assert_eq!(row.owners, vec!["zed".to_string()]);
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

        assert!(!refresh_old_row_if_present(&ctx, &target_of(&path, &[])).unwrap());

        let count: i64 = ctx
            .catalog
            .lock()
            .conn
            .query_row("SELECT count(*) FROM artifact", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1, "no row was inserted");
    }

    /// A file that states no status keeps the row's, one with no frontmatter keeps the owners and
    /// tags, and a heading titles a file whose frontmatter has none.
    #[test]
    fn a_field_the_file_does_not_state_keeps_the_rows_value() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("a.md");
        std::fs::write(&path, "# Only a heading\n\nbody\n").unwrap();
        let ctx = ctx_with(&[row_at("aaaaaaaaaaaaaaaa", &path)]);

        assert!(refresh_old_row_if_present(&ctx, &target_of(&path, &["old"])).unwrap());

        let row = artifact::get(&ctx.catalog.lock(), "aaaaaaaaaaaaaaaa")
            .unwrap()
            .unwrap();
        assert_eq!(row.status, "draft", "no status line keeps the status");
        assert_eq!(row.title.as_deref(), Some("Only a heading"));
        assert_eq!(row.tags, vec!["rule-tag".to_string(), "old".to_string()]);
    }

    /// A tag the write removed from the file goes; one a rule added (never in the file) stays.
    #[test]
    fn a_removed_tag_goes_and_a_rule_tag_stays() {
        let now = vec!["fresh".to_string()];
        let row = vec!["rule-tag".to_string(), "old".to_string()];
        let indexed = vec!["old".to_string()];
        assert_eq!(
            merged_tags(&now, &row, &indexed),
            vec!["fresh".to_string(), "rule-tag".to_string()]
        );
        assert_eq!(
            merged_tags(&indexed, &row, &indexed),
            row,
            "an unchanged file keeps the row as it is"
        );
    }
}
