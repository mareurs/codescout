//! The old catalog's row of a document the derived arm wrote (E6a-R4, E6b-R19).
//!
//! A derived write edits the file and leaves the old catalog alone, except for one row: the one
//! whose `abs_path` is the file just written. [`refresh_old_row_if_present`] keeps that row in step
//! with the file (its status, title, owners, tags, content hash and times), so doctor's
//! `row_behind_file` stays quiet and an old-path answer of a mixed umbrella is fresh. It never
//! inserts a row, never touches a row at another path (in a linked-worktree session, never the
//! main checkout's row) and never deletes one.
//!
//! A typed write whose state still lives in rows (events, links, params, citations) needs a row for
//! its document: [`ensure_old_row`] finds it, forks it with lineage from the main checkout's row in
//! a linked worktree, or inserts it, from [`OldRowFacts`] read before the catalog lock. It is the
//! one creator of rows for derived writes.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};

use super::write_target::WriteTarget;
use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::augmentation_sidecar::{
    parse_declaration, read_in, AugmentationSidecar, Declaration,
};
use crate::librarian::catalog::artifact::{self, ArtifactRow, InsertError};
use crate::librarian::catalog::Catalog;
use crate::librarian::derived::build::DocMetadata;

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
/// `updated_at`, from the file as it is on disk now ([`OldRowFacts::read`], so the caller needs to
/// have written it): [`refresh_old_row_at`]. The four metadata columns are what the derived build
/// derives from the file's text and the classification rules (`derive_metadata`), which is the
/// indexer's formula: the status is the file's, else the matching rule's, else `draft`; the title
/// is the file's, else its first heading; the tags are the file's, then those of the matching rule
/// (`ctx.rules`, the rules the old indexer applies), so a tag a rule adds stays on the row. Owners
/// and tags are stored sorted. Holds the catalog lock only for the update.
pub(crate) fn refresh_old_row_if_present(ctx: &ToolContext, target: &WriteTarget) -> Result<bool> {
    let facts = OldRowFacts::read(ctx, &target.abs_path, &target.rel_path, "repo")?;
    let cat = ctx.catalog.lock();
    refresh_old_row_at(&cat, &facts)
}

/// What the old catalog's row of the file at `abs_path` holds, read from the file as it is on disk
/// with no lock held ([`OldRowFacts::read`]); [`ensure_old_row`] and [`refresh_old_row_at`] write
/// it under the lock.
#[derive(Debug, Clone)]
pub(crate) struct OldRowFacts {
    /// The file, in the session's own checkout.
    pub abs_path: PathBuf,
    /// The file's path below its git root.
    pub rel_path: String,
    /// `derive_metadata` of the file's text under `ctx.rules`: the indexer's formula.
    pub meta: DocMetadata,
    pub sha256: String,
    /// The file's modification time, or the time of the read when the file system gives none.
    pub mtime_ms: i64,
    /// The `source` column of a row this inserts: `"generated"` for `create`, `"repo"` (the
    /// indexer's) for every other caller.
    pub source: &'static str,
    /// The committed sidecar the file declares in `expects_augmentation:`, when it declares one
    /// that reads.
    pub sidecar: Option<AugmentationSidecar>,
}

impl OldRowFacts {
    /// Read the facts of the file at `abs_path` (`rel_path` below its git root) through the read
    /// door, with no catalog lock: its bytes, `derive_metadata`, hash and mtime, and the sidecar
    /// its frontmatter declares (`parse_declaration`, then `read_in` confined to the file's git
    /// root). A declared sidecar that does not read is logged and left out: doctor reports it, and
    /// no augmentation is attached from it.
    pub(crate) fn read(
        ctx: &ToolContext,
        abs_path: &Path,
        rel_path: &str,
        source: &'static str,
    ) -> Result<Self> {
        let bytes = crate::librarian::read_door::ReadDoor::new(super::managed_roots(ctx))
            .bytes(abs_path)
            .map_err(crate::librarian::read_door::ReadError::into_anyhow)
            .with_context(|| format!("reading `{rel_path}` to refresh its old row"))?;
        let text = String::from_utf8_lossy(&bytes);
        let (fm, body) = crate::librarian::frontmatter::parse(&text).unwrap_or((None, ""));
        let meta = crate::librarian::derived::build::derive_metadata(
            rel_path,
            fm.as_ref(),
            body,
            &ctx.rules,
        );
        let sidecar = fm
            .as_ref()
            .and_then(|fm| fm.extra.get("expects_augmentation"))
            .and_then(|raw| declared_sidecar(abs_path, rel_path, raw));
        let mtime_ms = std::fs::metadata(abs_path)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or_else(|| chrono::Utc::now().timestamp_millis());
        Ok(Self {
            abs_path: abs_path.to_path_buf(),
            rel_path: rel_path.to_string(),
            meta,
            sha256: crate::librarian::util::sha_of_bytes(&bytes),
            mtime_ms,
            source,
            sidecar,
        })
    }

    /// The row [`ensure_old_row`] inserts for these facts: the id `artifact_id_from_abs` of the
    /// session's path, the indexer's columns, created and updated now.
    pub(crate) fn new_row(&self) -> ArtifactRow {
        let now = chrono::Utc::now().timestamp_millis();
        ArtifactRow {
            id: crate::librarian::ids::artifact_id_from_abs(&self.abs_path),
            abs_path: self.abs_path.clone(),
            kind: self.meta.kind.clone(),
            status: self.meta.status.clone(),
            title: self.meta.title.clone(),
            owners: self.meta.owners.clone(),
            tags: self.meta.tags.clone(),
            topic: self.meta.topic.clone(),
            time_scope: self.meta.time_scope.clone(),
            source: Some(self.source.to_string()),
            created_at: now,
            updated_at: now,
            file_mtime: self.mtime_ms,
            file_sha256: self.sha256.clone(),
            confidence: self.meta.confidence,
        }
    }
}

/// The sidecar `raw` (an `expects_augmentation:` value of the file `rel_path`) declares, read
/// confined to the file's git root; `None` for a declaration with no sidecar path and, logged, for
/// one that does not read.
fn declared_sidecar(
    abs_path: &Path,
    rel_path: &str,
    raw: &serde_json::Value,
) -> Option<AugmentationSidecar> {
    let Declaration::Declared {
        sidecar: Some(sidecar_rel),
    } = parse_declaration(raw)
    else {
        return None;
    };
    let root = crate::librarian::current_project::lookup_git_root(abs_path)?;
    match read_in(&root, &sidecar_rel) {
        Ok(sidecar) => Some(sidecar),
        Err(e) => {
            tracing::warn!(
                "`{rel_path}` declares the augmentation sidecar `{sidecar_rel}`, which does not \
                 read; no augmentation is attached from it: {e:#}"
            );
            None
        }
    }
}

/// The `UPDATE` of [`refresh_old_row_if_present`] on the catalog the caller holds: the row whose
/// `abs_path` is `facts.abs_path` takes the facts' `status`, `title`, `owners`, `tags`, hash and
/// mtime, `updated_at` now. `true` when a row was there and was updated; nothing is inserted.
pub(crate) fn refresh_old_row_at(cat: &Catalog, facts: &OldRowFacts) -> Result<bool> {
    let Some(id) = row_id_at(cat, &facts.abs_path)? else {
        return Ok(false);
    };
    let changed = cat.conn.execute(
        "UPDATE artifact SET status = ?2, title = ?3, owners = ?4, tags = ?5,
            file_sha256 = ?6, file_mtime = ?7, updated_at = ?8
         WHERE id = ?1",
        params![
            id,
            facts.meta.status,
            facts.meta.title,
            serde_json::to_string(&facts.meta.owners)?,
            serde_json::to_string(&facts.meta.tags)?,
            facts.sha256,
            facts.mtime_ms,
            chrono::Utc::now().timestamp_millis(),
        ],
    )?;
    Ok(changed > 0)
}

/// How [`ensure_old_row`] came by the row it names.
// One value lives per call and is matched at once, so the size of the variant costs nothing worth
// a `Box` in every caller's pattern (as `DeleteResolution`).
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RowMade {
    /// A row was at the file's path: it keeps its id and was refreshed.
    Found,
    /// The main checkout's row of the document was forked with lineage into a shadow at the
    /// worktree's path, then refreshed from the worktree's file.
    Forked,
    /// A new row, as inserted: `artifact::delete_inserted(cat, &row)` takes it back.
    Inserted(ArtifactRow),
}

/// The row [`ensure_old_row`] names: its id and how it came by it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EnsuredRow {
    pub id: String,
    pub made: RowMade,
}

/// The old catalog's row of the file `facts` describe, made when there is none (E6b-R19): the one
/// creator of rows for derived writes. Called on the catalog the caller holds, with no transaction
/// open: it commits its own row work. Three cases:
///
/// 1. A row at `facts.abs_path`: it keeps its id and is refreshed ([`refresh_old_row_at`]).
/// 2. A linked-worktree session whose main checkout has a row at `<main_root>/<rel_path>`: it is
///    forked as the overlay forks (`worktree::resolve_write_target`: a shadow at the worktree path
///    seeded from the main row, its augmentation copied, a `worktree_fork` event, a `worktree_of`
///    link, the registration), so `merge_worktree` folds it; the shadow is then refreshed from the
///    worktree's file. The main row is not changed.
/// 3. Otherwise `guard_temp_workspace_write` first, then one transaction: `artifact::insert_new`
///    (never `upsert`) of [`OldRowFacts::new_row`] (the hash of the session's path), its slug
///    minted, the worktree session registered. An id another path's row holds is refused naming
///    both paths below the session's checkout, and nothing is written.
///
/// In every case a declared sidecar is attached when the row has no augmentation
/// ([`attach_declared_augmentation`]).
pub(crate) fn ensure_old_row(
    cat: &mut Catalog,
    ctx: &ToolContext,
    facts: &OldRowFacts,
) -> Result<EnsuredRow> {
    let Some(project) = ctx.current_project.as_deref() else {
        anyhow::bail!("internal: a row is ensured only in a session with a current project");
    };

    if let Some(id) = row_id_at(cat, &facts.abs_path)? {
        let tx = cat.conn.unchecked_transaction()?;
        refresh_old_row_at(cat, facts)?;
        attach_sidecar(cat, &id, facts)?;
        tx.commit()?;
        return Ok(EnsuredRow {
            id,
            made: RowMade::Found,
        });
    }

    if let Some(main_root) = project.main_root.as_deref() {
        if let Some(main_id) = row_id_at(cat, &main_root.join(&facts.rel_path))? {
            let shadow_id = super::worktree::resolve_write_target(cat, ctx, &main_id)?;
            let tx = cat.conn.unchecked_transaction()?;
            refresh_old_row_at(cat, facts)?;
            attach_sidecar(cat, &shadow_id, facts)?;
            tx.commit()?;
            return Ok(EnsuredRow {
                id: shadow_id,
                made: RowMade::Forked,
            });
        }
    }

    super::temp_write_guard::guard_temp_workspace_write(
        &project.git_root,
        &cat.conn,
        &ctx.temp_guard,
    )?;
    let row = facts.new_row();
    let tx = cat.conn.unchecked_transaction()?;
    match artifact::insert_new(cat, &row) {
        Ok(()) => {}
        Err(InsertError::Exists) => return Err(id_held_elsewhere(cat, project, facts, &row.id)),
        Err(InsertError::Other(e)) => return Err(e),
    }
    artifact::ensure_slug(&cat.conn, &row.id)?;
    super::worktree::ensure_registration(cat, project)?;
    attach_sidecar(cat, &row.id, facts)?;
    tx.commit()?;
    Ok(EnsuredRow {
        id: row.id.clone(),
        made: RowMade::Inserted(row),
    })
}

/// [`attach_declared_augmentation`] of the sidecar `facts` carry, if any.
fn attach_sidecar(cat: &Catalog, id: &str, facts: &OldRowFacts) -> Result<()> {
    if let Some(sidecar) = &facts.sidecar {
        attach_declared_augmentation(cat, id, sidecar)?;
    }
    Ok(())
}

/// The refusal of an insert whose id (the hash of the session's path) a row at another path holds:
/// both paths named below the session's checkout, or the other as outside it.
fn id_held_elsewhere(
    cat: &Catalog,
    project: &crate::librarian::current_project::CurrentProject,
    facts: &OldRowFacts,
    id: &str,
) -> anyhow::Error {
    let held_at = artifact::get(cat, id)
        .ok()
        .flatten()
        .map(|row| row.abs_path);
    let other = held_at
        .as_deref()
        .and_then(|path| {
            std::iter::once(project.git_root.as_path())
                .chain(project.main_root.as_deref())
                .find_map(|root| path.strip_prefix(root).ok())
        })
        .map(|rel| format!("`{}`", crate::util::fs::RepoPath::from(rel).into_string()))
        .unwrap_or_else(|| "a path outside this checkout".to_string());
    LibrarianRecoverableError::with_hint(
        format!(
            "`{}` cannot get an old-catalog row: its id `{id}` is held by the row of {other}",
            facts.rel_path
        ),
        format!(
            "Nothing has been written to the old catalog. See the other row with \
             doc(action=\"get\", id=\"{id}\")."
        ),
    )
}

/// Attach `sidecar` as the augmentation of the row `id` when the row has none; `true` when it was
/// attached. Attach-only-when-absent: a live augmentation's `params` are this machine's state, so
/// an existing augmentation is never overwritten from the committed shape. Reads no file.
pub(crate) fn attach_declared_augmentation(
    cat: &Catalog,
    id: &str,
    sidecar: &AugmentationSidecar,
) -> Result<bool> {
    if crate::librarian::catalog::augmentation::get(cat, id)?.is_some() {
        return Ok(false);
    }
    crate::librarian::catalog::augmentation::upsert(cat, &sidecar.to_row(id))?;
    Ok(true)
}

/// The refusal of a typed write from a linked worktree whose state `named` lives in the old
/// catalog and is applied only from the main checkout (E6b-R21): `action` is the `doc` action,
/// `rel` the document's path. Nothing has been written when it is returned.
pub(crate) fn refuse_catalog_only_in_worktree(
    action: &str,
    rel: &str,
    named: &str,
) -> anyhow::Error {
    LibrarianRecoverableError::with_hint(
        format!(
            "doc(action=\"{action}\") on `{rel}` from a linked worktree cannot apply {named}: it \
             is kept in the old catalog and applied only from the main checkout"
        ),
        "Run it in the main checkout. Nothing has been written.",
    )
}

/// The refusal of a typed write in the main checkout whose state lives in an augmentation the
/// document `target` does not have (E6b-R21): `action` is the `doc` action, `needs` what it needs
/// (`an augmentation to merge into`). Named by `rel_path`; the hint addresses the
/// document by key, else by its old id. Nothing has been written to the file when it is returned.
pub(crate) fn refuse_without_augmentation(
    action: &str,
    target: &super::write_target::WriteTarget,
    needs: &str,
) -> anyhow::Error {
    let address = target.key.as_deref().unwrap_or(&target.old_id);
    LibrarianRecoverableError::with_hint(
        format!(
            "doc(action=\"{action}\") on `{}` needs {needs}, and the document has none",
            target.rel_path
        ),
        format!(
            "Give it one: doc(action=\"augment\", id=\"{address}\", augment={{\"prompt\": \"…\"}}), or \
             declare a committed sidecar with expects_augmentation: <path>.yaml. Nothing has been \
             written."
        ),
    )
}

/// The step that does the work of a call that needs an old-catalog row, on a checkout whose rows
/// are not kept (E6b-R25, E7c-1 R4): the call has no row to work on, and a reindex makes none
/// there. The files are changed directly; a move is `git mv`, then `codescout box repoint` for its
/// citations. It names no environment variable.
pub(crate) const ROWS_STOPPED_REMEDY: &str =
    "edit the files directly (for a move: `git mv`, then `codescout box repoint`)";

/// The refusal of an R14 verb (`move`, `rekey_prefix`, `gather`, `graft`) whose document has no
/// old-catalog row on a checkout whose rows are not kept (E6b-R25): `action` is the `doc` action,
/// `named` the document as the caller named it. Nothing has been written when it is returned.
pub(crate) fn rowless_refusal(action: &str, named: &str) -> anyhow::Error {
    LibrarianRecoverableError::with_hint(
        format!(
            "doc(action=\"{action}\"): the old catalog has no row for {named}, and this \
             checkout's rows are not kept: every checkout of its umbrellas reads its derived index"
        ),
        format!(
            "`{action}` needs an old-catalog row, and a reindex makes none here: \
             {ROWS_STOPPED_REMEDY}. Nothing has been written."
        ),
    )
}

/// [`rowless_refusal`] of the hex id `id`, which the old catalog holds no row for, when the
/// session's checkout keeps no rows ([`old_rows_maintained`](super::row_upkeep::old_rows_maintained)
/// is `false`); `Ok` otherwise, so the caller gives its own refusal. Asked only once the row is
/// known to be missing, with no catalog lock held: the upkeep rule opens git repositories.
pub(crate) fn refuse_rowless_if_stopped(ctx: &ToolContext, action: &str, id: &str) -> Result<()> {
    let Some(project) = ctx.current_project.as_deref() else {
        return Ok(());
    };
    if super::row_upkeep::old_rows_maintained(ctx, &project.git_root) {
        return Ok(());
    }
    Err(rowless_refusal(action, &format!("the id `{id}`")))
}

/// The row [`ensure_old_row`] would name for `facts`, without writing: `(id, made)` where `made`
/// is `"found"` (a row is at the file's path), `"forked"` (a linked worktree forks the main
/// checkout's row into a shadow) or `"inserted"` (a new row, the hash of the session's path). For a
/// dry run that says which row a write would make. Takes the catalog the caller holds.
pub(crate) fn planned_old_row(
    cat: &Catalog,
    ctx: &ToolContext,
    facts: &OldRowFacts,
) -> Result<(String, &'static str)> {
    if let Some(id) = row_id_at(cat, &facts.abs_path)? {
        return Ok((id, "found"));
    }
    if let Some(project) = ctx.current_project.as_deref() {
        if let Some(main_root) = project.main_root.as_deref() {
            if let Some(main_id) = row_id_at(cat, &main_root.join(&facts.rel_path))? {
                if let Some(row) = artifact::get(cat, &main_id)? {
                    let (shadow_id, _) =
                        super::worktree::shadow_coordinates(project, main_root, &row);
                    return Ok((shadow_id, "forked"));
                }
            }
        }
    }
    Ok((facts.new_row().id, "inserted"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::{self, TestArtifactRowBuilder};
    use crate::librarian::derived::query::DocumentRow;
    use crate::librarian::tools::TestToolContextBuilder;

    /// The four verbs that need an old-catalog row (E7c-1 R4; E7c-2 removes the need).
    const ROW_VERBS: [&str; 4] = ["move", "rekey_prefix", "gather", "graft"];

    /// The message and hint of `rowless_refusal`, as one text.
    fn rowless_text(action: &str) -> (String, String) {
        let err = rowless_refusal(action, "the id `0123456789abcdef`");
        let rec = err
            .downcast::<LibrarianRecoverableError>()
            .expect("a rowless refusal is recoverable");
        (rec.message, rec.hint.expect("a rowless refusal has a hint"))
    }

    /// R4: the remedy is a step the agent can take today, never a switch of the server: neither the
    /// text of the refusal nor its remedy names an environment variable or a server restart.
    #[test]
    fn the_rowless_refusal_names_no_environment_variable() {
        for text in ROW_VERBS
            .iter()
            .flat_map(|action| {
                let (message, hint) = rowless_text(action);
                [message, hint]
            })
            .chain([ROWS_STOPPED_REMEDY.to_string()])
        {
            assert!(!text.contains("CODESCOUT_DERIVED_WRITES"), "{text}");
            assert!(!text.to_lowercase().contains("rollback"), "{text}");
            assert!(!text.contains("environment"), "{text}");
            assert!(!text.contains("start the server"), "{text}");
        }
    }

    /// R4: per verb, the refusal's hint names the step that does the work without a row: the files
    /// are edited directly, and a move is `git mv` then `codescout box repoint`. The refusal is
    /// one recoverable error whose message names the verb, so no verb answers a bare "no row".
    // mutation: reword `ROWS_STOPPED_REMEDY` to the old "start the server with ..." text.
    #[test]
    fn the_rowless_refusal_of_each_row_verb_names_a_step() {
        for action in ROW_VERBS {
            let (message, hint) = rowless_text(action);
            assert!(
                message.contains(&format!("doc(action=\"{action}\")")),
                "{message}"
            );
            assert!(hint.contains(&format!("`{action}`")), "{hint}");
            assert!(hint.contains("edit the files directly"), "{action}: {hint}");
            assert!(
                hint.contains("`git mv`") && hint.contains("`codescout box repoint`"),
                "{action}: {hint}"
            );
            assert!(
                hint.contains("Nothing has been written."),
                "{action}: {hint}"
            );
        }
    }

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

    // ---- rows on demand (E6b-R19) ----

    use crate::librarian::catalog::augmentation::{self, AugmentationRow};
    use crate::librarian::catalog::events;
    use crate::librarian::current_project::CurrentProject;
    use crate::librarian::derived::testkit::{committed_checkout, linked_worktree};
    use crate::librarian::tools::testfixture::{id_at, plain};
    use std::sync::Arc;

    const PLAN: &str = "docs/plan.md";
    const SPEC: &str = "---\nkind: spec\ntitle: Plan\nstatus: draft\n---\n\n# Plan\n\nbody\n";
    const SIDECAR: &str = "docs/augmentations/plan.yaml";

    /// A plain checkout with `files` committed at `<tmp>/checkout`.
    fn checkout(files: &[(&str, &str)]) -> (tempfile::TempDir, std::path::PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        committed_checkout(&root, files);
        (tmp, root)
    }

    /// The session in `project`, its old catalog holding `rows`.
    fn session(project: CurrentProject, rows: &[artifact::ArtifactRow]) -> ToolContext {
        let cat = Catalog::open_in_memory().unwrap();
        for row in rows {
            artifact::upsert(&cat, row).unwrap();
        }
        TestToolContextBuilder::new(cat)
            .with_current_project(Arc::new(project))
            .build()
    }

    /// `ensure_old_row` for the session's file `rel`, its facts read first, as a caller does.
    fn ensure(ctx: &ToolContext, rel: &str) -> Result<EnsuredRow> {
        let root = ctx.current_project.as_deref().unwrap().git_root.clone();
        let facts = OldRowFacts::read(ctx, &root.join(rel), rel, "repo")?;
        let mut cat = ctx.catalog.lock();
        ensure_old_row(&mut cat, ctx, &facts)
    }

    fn count(ctx: &ToolContext, sql: &str) -> i64 {
        ctx.catalog
            .lock()
            .conn
            .query_row(sql, [], |r| r.get(0))
            .unwrap()
    }

    fn slug_of(ctx: &ToolContext, id: &str) -> Option<String> {
        ctx.catalog
            .lock()
            .conn
            .query_row("SELECT slug FROM artifact WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap()
    }

    fn main_row(main: &Path, rel: &str) -> artifact::ArtifactRow {
        TestArtifactRowBuilder::new(&id_at(main, rel))
            .with_abs_path(main.join(rel))
            .with_kind("spec")
            .with_status("draft")
            .with_title("Plan")
            .build()
    }

    fn aug(id: &str, prompt: &str) -> AugmentationRow {
        AugmentationRow {
            artifact_id: id.into(),
            prompt: prompt.into(),
            params: r#"{"items":[]}"#.into(),
            last_refreshed_at: None,
            refresh_count: 0,
            created_at: "2026-01-01T00:00:00.000Z".into(),
            updated_at: "2026-01-01T00:00:00.000Z".into(),
            render_template: None,
            params_schema: None,
            append_mode: false,
            history_cap: None,
            entry_collection: Some("items".into()),
            refreshed_at_commit: None,
        }
    }

    fn declaring(status: &str) -> String {
        format!(
            "---\nkind: tracker\ntitle: Plan\nstatus: {status}\nexpects_augmentation: {SIDECAR}\n---\n\n# Plan\n"
        )
    }

    #[test]
    fn ensure_old_row_inserts_the_hash_of_the_session_path_with_a_slug() {
        let (_tmp, root) = checkout(&[(PLAN, SPEC)]);
        let ctx = session(plain(&root), &[]);

        let ensured = ensure(&ctx, PLAN).unwrap();

        assert_eq!(ensured.id, id_at(&root, PLAN));
        let RowMade::Inserted(inserted) = &ensured.made else {
            panic!("expected an inserted row, got {:?}", ensured.made);
        };
        let row = artifact::get(&ctx.catalog.lock(), &ensured.id)
            .unwrap()
            .unwrap();
        assert_eq!(&row, inserted, "the row as inserted");
        assert_eq!(row.abs_path, root.join(PLAN));
        assert_eq!(
            (row.kind.as_str(), row.status.as_str(), row.title.as_deref()),
            ("spec", "draft", Some("Plan"))
        );
        assert_eq!(row.source.as_deref(), Some("repo"));
        assert_eq!(slug_of(&ctx, &ensured.id).as_deref(), Some("plan"));
    }

    #[test]
    fn ensure_old_row_is_idempotent_and_refreshes_the_row_it_finds() {
        let (_tmp, root) = checkout(&[(PLAN, SPEC)]);
        let ctx = session(plain(&root), &[]);
        let first = ensure(&ctx, PLAN).unwrap();

        std::fs::write(
            root.join(PLAN),
            SPEC.replace("status: draft", "status: active"),
        )
        .unwrap();
        let second = ensure(&ctx, PLAN).unwrap();

        assert_eq!(second.made, RowMade::Found);
        assert_eq!(second.id, first.id);
        assert_eq!(count(&ctx, "SELECT count(*) FROM artifact"), 1);
        let row = artifact::get(&ctx.catalog.lock(), &first.id)
            .unwrap()
            .unwrap();
        assert_eq!(row.status, "active", "the status follows the edited file");
        assert_eq!(
            row.file_sha256,
            crate::librarian::util::sha_of_bytes(&std::fs::read(root.join(PLAN)).unwrap())
        );
    }

    #[test]
    fn ensure_old_row_keeps_the_id_of_a_row_already_at_the_path() {
        let (_tmp, root) = checkout(&[(PLAN, SPEC)]);
        let held = TestArtifactRowBuilder::new("aaaaaaaaaaaaaaaa")
            .with_abs_path(root.join(PLAN))
            .with_status("stale")
            .build();
        let ctx = session(plain(&root), &[held]);

        let ensured = ensure(&ctx, PLAN).unwrap();

        assert_eq!(
            (ensured.id.as_str(), &ensured.made),
            ("aaaaaaaaaaaaaaaa", &RowMade::Found)
        );
        assert_eq!(count(&ctx, "SELECT count(*) FROM artifact"), 1);
        let row = artifact::get(&ctx.catalog.lock(), "aaaaaaaaaaaaaaaa")
            .unwrap()
            .unwrap();
        assert_eq!(row.status, "draft", "refreshed from the file");
    }

    #[test]
    fn ensure_old_row_in_a_worktree_forks_with_lineage_when_main_has_a_row() {
        let (_tmp, main, wt, project) = linked_worktree(&[(PLAN, SPEC)]);
        let main_id = id_at(&main, PLAN);
        let ctx = session(project, &[main_row(&main, PLAN)]);
        augmentation::upsert(&ctx.catalog.lock(), &aug(&main_id, "main prompt")).unwrap();
        std::fs::write(
            wt.join(PLAN),
            SPEC.replace("status: draft", "status: active"),
        )
        .unwrap();

        let ensured = ensure(&ctx, PLAN).unwrap();

        assert_eq!(ensured.made, RowMade::Forked);
        assert_eq!(ensured.id, id_at(&wt, PLAN));
        let cat = ctx.catalog.lock();
        let shadow = artifact::get(&cat, &ensured.id).unwrap().unwrap();
        assert_eq!(shadow.abs_path, wt.join(PLAN));
        assert_eq!(
            shadow.status, "active",
            "the shadow follows the worktree file"
        );
        let forks: Vec<String> = events::timeline_for_artifact(&cat, &ensured.id, None, None, 100)
            .unwrap()
            .into_iter()
            .filter(|e| e.kind == super::super::worktree::FORK_EVENT_KIND)
            .map(|e| e.artifact_id)
            .collect();
        assert_eq!(forks, vec![ensured.id.clone()], "one worktree_fork event");
        let lineage: i64 = cat
            .conn
            .query_row(
                "SELECT count(*) FROM artifact_link WHERE src_id = ?1 AND dst_id = ?2 AND rel = ?3",
                rusqlite::params![ensured.id, main_id, super::super::worktree::LINEAGE_REL],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(lineage, 1, "one worktree_of link to the main row");
        assert_eq!(
            augmentation::get(&cat, &ensured.id)
                .unwrap()
                .unwrap()
                .prompt,
            "main prompt",
            "the main row's augmentation is copied"
        );
    }

    #[test]
    fn ensure_old_row_in_a_worktree_inserts_without_lineage_when_main_has_no_row() {
        let (_tmp, _main, wt, project) = linked_worktree(&[(PLAN, SPEC)]);
        let ctx = session(project, &[]);

        let ensured = ensure(&ctx, PLAN).unwrap();

        assert!(matches!(ensured.made, RowMade::Inserted(_)), "{ensured:?}");
        assert_eq!(ensured.id, id_at(&wt, PLAN));
        assert_eq!(count(&ctx, "SELECT count(*) FROM events"), 0);
        assert_eq!(count(&ctx, "SELECT count(*) FROM artifact_link"), 0);
        let wt_key = crate::util::fs::RepoPath::from(wt.as_path()).into_string();
        assert!(
            crate::librarian::catalog::worktree::get(&ctx.catalog.lock(), &wt_key)
                .unwrap()
                .is_some(),
            "the worktree session is registered"
        );
    }

    #[test]
    fn ensure_old_row_in_a_worktree_leaves_the_main_row_byte_identical() {
        const OTHER: &str = "docs/other.md";
        let (_tmp, main, _wt, project) = linked_worktree(&[(PLAN, SPEC), (OTHER, SPEC)]);
        let main_id = id_at(&main, PLAN);
        let ctx = session(project, &[main_row(&main, PLAN)]);
        {
            let cat = ctx.catalog.lock();
            augmentation::upsert(&cat, &aug(&main_id, "main prompt")).unwrap();
            events::insert(
                &cat,
                &events::TestEventRowBuilder::new(&main_id, "note").build(),
            )
            .unwrap();
        }
        let main_state = |ctx: &ToolContext| {
            let cat = ctx.catalog.lock();
            format!(
                "{:?}",
                (
                    artifact::get(&cat, &main_id).unwrap(),
                    augmentation::get(&cat, &main_id).unwrap(),
                    events::timeline_for_artifact(&cat, &main_id, None, None, 100).unwrap(),
                )
            )
        };
        let before = main_state(&ctx);

        // A fork of the main row, and an insert beside it for a document main has no row for.
        assert_eq!(ensure(&ctx, PLAN).unwrap().made, RowMade::Forked);
        assert_eq!(main_state(&ctx), before, "after the fork");
        assert!(matches!(
            ensure(&ctx, OTHER).unwrap().made,
            RowMade::Inserted(_)
        ));
        assert_eq!(main_state(&ctx), before, "after the insert");
    }

    #[test]
    fn ensure_old_row_attaches_a_declared_sidecar_augmentation_once() {
        let text = declaring("active");
        let (_tmp, root) = checkout(&[(PLAN, text.as_str()), (SIDECAR, "prompt: P1\n")]);
        let ctx = session(plain(&root), &[]);

        let ensured = ensure(&ctx, PLAN).unwrap();
        let prompt = |ctx: &ToolContext| {
            augmentation::get(&ctx.catalog.lock(), &ensured.id)
                .unwrap()
                .map(|a| a.prompt)
        };
        assert_eq!(prompt(&ctx).as_deref(), Some("P1"));

        std::fs::write(root.join(SIDECAR), "prompt: P2\n").unwrap();
        assert_eq!(ensure(&ctx, PLAN).unwrap().made, RowMade::Found);
        assert_eq!(
            prompt(&ctx).as_deref(),
            Some("P1"),
            "an edited sidecar does not overwrite the attached augmentation"
        );
    }

    #[test]
    fn ensure_old_row_attaches_a_sidecar_declared_after_the_row_was_made() {
        let (_tmp, root) = checkout(&[(PLAN, SPEC)]);
        let ctx = session(plain(&root), &[]);
        let ensured = ensure(&ctx, PLAN).unwrap();
        assert!(augmentation::get(&ctx.catalog.lock(), &ensured.id)
            .unwrap()
            .is_none());

        std::fs::write(root.join(PLAN), declaring("draft")).unwrap();
        std::fs::create_dir_all(root.join("docs/augmentations")).unwrap();
        std::fs::write(root.join(SIDECAR), "prompt: later\n").unwrap();
        assert_eq!(ensure(&ctx, PLAN).unwrap().made, RowMade::Found);

        assert_eq!(
            augmentation::get(&ctx.catalog.lock(), &ensured.id)
                .unwrap()
                .map(|a| a.prompt)
                .as_deref(),
            Some("later")
        );
    }

    #[test]
    fn ensure_old_row_refuses_a_temp_checkout_on_the_shared_catalog() {
        let (_scratch, env, inside, outside) =
            crate::librarian::tools::temp_write_guard::synthetic_temp();
        let root = inside.join("checkout");
        committed_checkout(&root, &[(PLAN, SPEC)]);
        let ctx = TestToolContextBuilder::new(Catalog::open(&outside.join("catalog.db")).unwrap())
            .with_current_project(Arc::new(plain(&root)))
            .with_temp_guard(env)
            .build();

        let err = ensure(&ctx, PLAN).expect_err("a temp checkout on the shared catalog");

        let refusal = err
            .downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
            .unwrap_or_else(|| panic!("a recoverable refusal: {err:#}"));
        assert!(
            refusal
                .message
                .contains("refusing to write an artifact rooted under the system temp dir"),
            "{}",
            refusal.message
        );
        assert_eq!(count(&ctx, "SELECT count(*) FROM artifact"), 0);
    }

    #[test]
    fn ensure_old_row_refuses_an_id_held_at_another_path_naming_rel_paths_only() {
        let (tmp, root) = checkout(&[(PLAN, SPEC), ("docs/old.md", SPEC)]);
        let holder = TestArtifactRowBuilder::new(&id_at(&root, PLAN))
            .with_abs_path(root.join("docs/old.md"))
            .build();
        let ctx = session(plain(&root), std::slice::from_ref(&holder));

        let err = ensure(&ctx, PLAN).expect_err("the id is held at another path");

        let text = format!("{err:#}");
        assert!(
            err.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
                .is_some(),
            "{text}"
        );
        assert!(
            text.contains("`docs/plan.md`") && text.contains("`docs/old.md`"),
            "{text}"
        );
        assert!(!text.contains("reindex"), "{text}");
        for path in [root.as_path(), tmp.path()] {
            assert!(!text.contains(&path.display().to_string()), "{text}");
        }
        assert_eq!(count(&ctx, "SELECT count(*) FROM artifact"), 1);
        assert_eq!(
            artifact::get(&ctx.catalog.lock(), &holder.id).unwrap(),
            Some(holder),
            "the holder is unchanged"
        );
    }

    #[test]
    fn refresh_old_row_at_writes_what_refresh_old_row_if_present_wrote() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("a.md");
        std::fs::write(&path, FILE).unwrap();
        let by_target = ctx_with(&[row_at("aaaaaaaaaaaaaaaa", &path)]);
        let by_facts = ctx_with(&[row_at("aaaaaaaaaaaaaaaa", &path)]);

        assert!(refresh_old_row_if_present(&by_target, &target_of(&path)).unwrap());
        let facts = OldRowFacts::read(&by_facts, &path, "docs/a.md", "repo").unwrap();
        assert!(refresh_old_row_at(&by_facts.catalog.lock(), &facts).unwrap());

        let read = |ctx: &ToolContext| {
            let mut row = artifact::get(&ctx.catalog.lock(), "aaaaaaaaaaaaaaaa")
                .unwrap()
                .unwrap();
            assert!(row.updated_at > 1, "updated_at moved");
            row.updated_at = 0;
            row
        };
        assert_eq!(read(&by_facts), read(&by_target));
        let missing = OldRowFacts::read(&by_facts, &path, "docs/a.md", "repo").unwrap();
        let empty = ctx_with(&[]);
        assert!(!refresh_old_row_at(&empty.catalog.lock(), &missing).unwrap());
    }

    #[test]
    fn the_worktree_builder_gives_the_r21_text() {
        let err = refuse_catalog_only_in_worktree("append_entry", "docs/plan.md", "params");
        let refusal = err
            .downcast::<crate::librarian::tools::LibrarianRecoverableError>()
            .expect("a recoverable refusal");
        assert_eq!(
            refusal.message,
            "doc(action=\"append_entry\") on `docs/plan.md` from a linked worktree cannot apply \
             params: it is kept in the old catalog and applied only from the main checkout"
        );
        assert_eq!(
            refusal.hint.as_deref(),
            Some("Run it in the main checkout. Nothing has been written.")
        );
    }

    /// E6b-R25 (E4a-R10): no new text names an absolute path or a temp directory: the rowless
    /// refusal of each R14 verb (message and hint), the by-key refusal with the remedy of a
    /// checkout that keeps no rows, the refusal of a delete with nothing to delete, and the new
    /// fields of a graft's dry run into a path with no row (`into_id`, `would_survive`,
    /// `would_make_row`, `hint`). The rowless hint says a reindex makes no row, so the word
    /// `reindex` is not checked here.
    #[tokio::test]
    async fn refusals_name_no_absolute_path() {
        use crate::librarian::derived::testkit::opted_in;
        use crate::librarian::tools::testfixture::derived_ctx;
        use crate::librarian::tools::Tool;
        use serde_json::json;

        let (tmp, root) = opted_in(&[(PLAN, SPEC), ("docs/gone.md", "# Gone\n")]);
        std::fs::remove_file(root.join("docs/gone.md")).unwrap();
        let (hex, plan) = ("0123456789abcdef", id_at(&root, PLAN));
        let from = id_at(&root, "docs/old.md");
        let ctx = derived_ctx(
            plain(&root),
            &[TestArtifactRowBuilder::new(&from)
                .with_abs_path(root.join("docs/old.md"))
                .build()],
        );
        let doc = |args: serde_json::Value| {
            let ctx = &ctx;
            async move {
                crate::librarian::tools::artifact::Artifact
                    .call(ctx, args)
                    .await
            }
        };

        let mut texts: Vec<String> = Vec::new();
        for args in [
            json!({"action": "move", "id": hex, "new_rel_path": "docs/x.md"}),
            json!({"action": "graft", "from_id": hex, "into_id": plan, "force": true}),
            json!({"action": "gather", "id": hex}),
            json!({"action": "rekey_prefix", "id": hex, "from": "T", "to": "U"}),
            json!({"action": "move", "id": "nothing-has-this", "new_rel_path": "docs/x.md"}),
            json!({"action": "gather", "id": "nothing-has-this"}),
            json!({"action": "delete", "id": "gone", "force": true}),
            json!({"action": "delete", "id": "gone"}),
        ] {
            let err = doc(args.clone()).await.expect_err("refused");
            let rec = err
                .downcast::<LibrarianRecoverableError>()
                .unwrap_or_else(|e| panic!("{args}: not recoverable: {e:#}"));
            texts.push(rec.message);
            texts.extend(rec.hint);
        }
        let dry = doc(json!({"action": "graft", "from_id": from, "into_id": plan}))
            .await
            .unwrap();
        assert_eq!(dry["would_make_row"]["rel_path"], json!(PLAN), "{dry}");
        assert_eq!(
            dry["would_delete_row"],
            json!({"id": from, "key": "old", "rel_path": "docs/old.md", "title": null}),
            "the source row is named by key and rel_path: {dry}"
        );
        // The whole answer, every field.
        texts.push(dry.to_string());

        let tmp_path = tmp.path().display().to_string();
        for text in &texts {
            for path in [root.display().to_string(), tmp_path.clone()] {
                assert!(!text.contains(&path), "names a path: {text}");
            }
            assert!(
                !text.contains("/tmp") && !text.contains("/dev/shm"),
                "{text}"
            );
        }
    }
}
