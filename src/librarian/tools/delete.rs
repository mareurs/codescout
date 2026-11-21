use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};

use super::ToolContext;
use crate::librarian::catalog::artifact;
use crate::util::git_env::GIT_REDIRECTING_ENV;

#[derive(Deserialize)]
struct Args {
    id: String,
    /// Omitted or false = dry run. See the gate in `call`.
    #[serde(default)]
    force: Option<bool>,
}

/// Argument parse for `delete`: pure, no catalog or filesystem access. `call` runs it first, and
/// [`preflight`] runs it alone so the worktree write guard can sit behind it.
fn parse_args(args: Value) -> Result<Args> {
    serde_json::from_value(args).map_err(|e| {
        super::deser_error(
            e,
            "delete",
            "doc(action=\"delete\") requires 'id'",
            "e.g. doc(action=\"delete\", id=\"<key>\") previews; add force=true to apply. Get the key from doc(action=\"find\", ...), which shows the id only where a key cannot name the document.",
        )
    })
}

/// The part of `call` that cannot write: refuses a malformed call with the tool's own error.
/// See `artifact::preflight`.
pub(crate) fn preflight(args: &Value) -> Result<()> {
    parse_args(args.clone()).map(|_| ())
}

/// Delete an artifact: remove its file from disk, its catalog row, and its
/// chunk vectors.
///
/// The catalog delete cascades (FK `ON DELETE CASCADE`, with
/// `PRAGMA foreign_keys = ON`) to the artifact's augmentation, links,
/// observations, and events — so no orphaned catalog rows remain (closes
/// metadata-filtering F-6, which noted that `rm` + `reindex` left the
/// catalog-only augmentation behind). The artifact must live under a managed
/// workspace root; out-of-tree paths are refused. A missing file is not fatal —
/// the catalog row is still dropped, so `delete` also repairs a stale entry for
/// an already-removed file.
///
/// **The vectors need an explicit delete, and only on Qdrant.** This comment
/// claimed until 2026-09-04 that "the `artifact_vec` trigger drops its embedding
/// — so no orphaned rows remain". That was true of the sqlite backend and false
/// of the default one: `artifact_chunk`'s cascade plus
/// `artifact_vec_v2_cascade_delete` do handle sqlite, while Qdrant has no
/// foreign keys and kept every point. The claim was correct about the backend
/// the tests exercise, which is why it read as complete.
pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let a = parse_args(args)?;

    // The catalog guard lives in an EXPLICIT BLOCK, and the block is the fix rather
    // than a tidy-up. The vector delete below is `async`, and this guard is a
    // `parking_lot::MutexGuard` -- not `Send`, so holding it across that `.await` does
    // not compile. `drop(cat)` does NOT satisfy that: the binding stays in scope for
    // the generator's state machine even once moved, so only ending the scope works.
    // The `Send` error is the surface symptom; the substance is that
    // `SqliteVecArtifactStore::delete` re-acquires THIS mutex and parking_lot's is not
    // reentrant. Same shape as `mv` (`049c6c97`); see the note on
    // `SqliteVecArtifactStore` for the two ways this enforcement disappears silently.
    let (abs_path, existed) = {
        let cat = ctx.catalog.lock();
        let row = artifact::get(&cat, &a.id)?.ok_or_else(|| {
            super::LibrarianRecoverableError::new(format!("unknown id `{}`", a.id))
        })?;

        // Fork-on-first-write gate: a worktree session may not delete an artifact
        // that belongs to the main checkout — that would delete the shared row/file
        // out from under the main checkout. Merge first, or run from the main
        // checkout.
        if let Some(cp) = ctx.current_project.as_deref() {
            if super::worktree::is_main_checkout_artifact(cp, &row.abs_path) {
                return Err(super::LibrarianRecoverableError::new(
                "refused from a worktree session: this artifact belongs to the main checkout. \
                 Merge the worktree (librarian action=\"merge_worktree\") or run this from the main checkout.",
            ));
            }
        }

        // Guard: only delete artifacts under a managed root — a workspace
        // `[[roots]]` entry or the active project. See `super::managed_roots`. The root is named
        // by `util::managed_base`, the function the door uses, not the lexical `containing_root`:
        // that one did not know a row spelled through a link to the project, which `doc(update)`
        // wrote and `doc(delete)` called "outside every managed root".
        let abs_path = row.abs_path.clone();
        let roots = super::managed_roots(ctx);
        if crate::librarian::util::managed_base(&roots, &abs_path).is_none() {
            return Err(super::LibrarianRecoverableError::new(format!(
                "artifact '{}' is outside every managed root — refusing to delete {}",
                a.id,
                abs_path.display()
            )));
        }
        // `remove_file` on a path whose PARENT is a link out of the managed root deletes the
        // OUTSIDE file, and the guard above names a root but does not resolve links, so it cannot see
        // that. A row born through
        // `force_include` on a symlinked anchor, or a directory swapped for a link after indexing,
        // is exactly this shape. The check is on the parent so that a LEAF link (an outward-link
        // row) still deletes: unlinking drops the link and never touches its target. It is the
        // SAME decision `doc(update)`, `doc(create)` and `doc(move)` make
        // (`refuse_catalogued_dir_outside_repo`), so the four verbs cannot disagree about what
        // is outside.
        if let Some(parent) = abs_path.parent() {
            crate::librarian::util::refuse_catalogued_dir_outside_repo(
                &roots,
                parent,
                "delete from",
            )?;
        }

        // Dry-run gate. The catalog delete cascades to this artifact's augmentation, links,
        // observations, events and outgoing entry citations — and those are CATALOG-ONLY.
        // `reindex` rebuilds the row from the file, but nothing rebuilds an augmentation's
        // params, an event log or an `origin='write'` entry citation, and none is in git.
        // So the FILE is recoverable and the HISTORY is not, which is the asymmetry a
        // caller cannot see from the id alone.
        //
        // Preview first; `force=true` applies. Modelled on `librarian(doctor, fix=…)`, which
        // is a dry run until `confirm=true`. Measured 2026-09-03: `delete` runs ~15 times per
        // 30 days, so the round-trip is cheap — that frequency is why this gate is here and
        // not on `update` (2,555 calls).
        if !a.force.unwrap_or(false) {
            use crate::librarian::catalog::{
                augmentation, entry_cite, events, links, observations,
            };
            // `entry_cite` is keyed by the artifact's SLUG, not its id, and only the
            // outgoing side cascades: `src_slug REFERENCES artifact(slug) ON DELETE CASCADE`,
            // while `dst_ref` is plain text with no FK, so rows citing this artifact survive
            // it. A NULL slug holds no outgoing rows. Read directly rather than through
            // `ensure_slug`, which MINTS one — a write this dry run must not make.
            let slug: Option<String> =
                cat.conn
                    .query_row("SELECT slug FROM artifact WHERE id = ?1", [&a.id], |r| {
                        r.get(0)
                    })?;
            let cites_out = match slug.as_deref() {
                Some(s) => entry_cite::outgoing(&cat, s)?,
                None => Vec::new(),
            };
            // `origin='scan'` rows are re-derived from prose by a write-mode `link_scan`;
            // every other origin (`append_entry(cites=…)` writes `write`) is rebuilt by
            // nothing, which makes it the one irreversible casualty a caller must see. On a
            // checkout that reads its derived index `link_scan` writes nothing (E4d-R5): the
            // index reads the citations from the files, so no scan row comes back.
            let cites_unrebuildable = cites_out
                .iter()
                .filter(|c| c.origin != entry_cite::ORIGIN_SCAN)
                .count();
            // The FILE half of `recoverable` is measured, not asserted — see `file_git_state`.
            let git_state = file_git_state(&abs_path);
            let file_half = file_half(git_state);
            let scan_half = if matches!(super::derived_checkout(ctx), Ok(Some(_))) {
                "origin='scan' rows are not rebuilt on this checkout, whose derived index reads \
                 citations from the files"
            } else {
                "origin='scan' rows are re-derived by a write-mode link_scan"
            };
            return Ok(json!({
                "dry_run": true,
                "deleted": false,
                "id": a.id,
                "would_delete_abs_path": abs_path.display().to_string(),
                "file_git_state": git_state,
                "cascades": {
                    "augmentation": augmentation::get(&cat, &a.id)?.is_some(),
                    "links_out": links::outgoing(&cat, &a.id)?.len(),
                    "links_in": links::incoming(&cat, &a.id)?.len(),
                    "observations": observations::list_for_artifact(&cat, &a.id)?.len(),
                    "has_events": events::latest_for_artifact(&cat, &a.id)?.is_some(),
                    "entry_cite_out": cites_out.len(),
                    "entry_cite_out_unrebuildable": cites_unrebuildable,
                },
                "recoverable": format!(
                    "{file_half}; the augmentation, events, links and observations are \
                     catalog-only and are not recoverable. Of the outgoing entry citations, \
                     {scan_half}; the \
                     entry_cite_out_unrebuildable ones are rebuilt by nothing"
                ),
                "hint": format!("re-run with force=true to apply: doc(action=\"delete\", id=\"{}\", force=true)", a.id),
            }));
        }

        // Remove the file. A missing file is not fatal — still drop the catalog row
        // so a stale entry for an already-deleted file is cleaned up.
        match std::fs::remove_file(&abs_path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(anyhow::anyhow!(
                    "failed to remove {}: {e}",
                    abs_path.display()
                ))
            }
        }

        let existed = artifact::delete(&cat, &a.id)?;

        (abs_path, existed)
    };

    // Drop the artifact's chunk vectors. Only Qdrant needs this: on sqlite the
    // catalog delete above already cascaded through `artifact_chunk` and its
    // `artifact_vec_v2_cascade_delete` trigger. Qdrant has no foreign keys, so
    // the same delete left every point behind — answering KNN, resolving to
    // nothing at hydration, forever.
    //
    // AFTER the catalog delete, not before: if the vector delete fails, the
    // caller gets an error and the artifact is already gone from the catalog,
    // which is recoverable by re-running. The other order can delete vectors
    // for a row that then survives, which reindex would have to notice and
    // does not.
    let vectors_deleted = match ctx.artifact_store.as_ref() {
        Some(store) => {
            store.delete(&a.id).await?;
            true
        }
        // No backend reachable. Reported rather than silently skipped, because
        // "no store to ask" and "asked, nothing there" are different facts and
        // this response is the only place a caller can tell them apart.
        None => false,
    };

    Ok(json!({
        "id": a.id,
        "deleted_abs_path": abs_path.display().to_string(),
        "deleted": existed,
        "vectors_deleted": vectors_deleted,
    }))
}

/// The file half of the dry run's `recoverable` sentence for a `file_git_state` value.
fn file_half(state: &str) -> &'static str {
    match state {
        "committed_clean" => "the file is committed and git can restore it exactly",
        "committed_with_uncommitted_edits" => {
            "the file is committed but has UNCOMMITTED edits: git restores the last \
             commit and those edits are lost"
        }
        "not_committed" => {
            "the file was NEVER COMMITTED (untracked, ignored or only staged): git \
             cannot restore it, and this delete destroys the only copy"
        }
        "missing" => {
            "there is no file at this path (it is not on disk and git does not track it): \
             this delete drops only the catalog row, and git cannot restore anything"
        }
        _ => {
            "git did not give an answer about this file, so whether it can be restored \
             is UNKNOWN — check `git status` before authorising"
        }
    }
}

/// The three pathspec variables that change how a name is read. Measured with git 2.56.1 on
/// `git --literal-pathspecs status --porcelain=v1 -- a.md` (a command with a pathspec; without one
/// git never parses a pathspec and exits 0 for all three): `GIT_GLOB_PATHSPECS=1` and
/// `GIT_ICASE_PATHSPECS=1` exit 128 ("global 'literal' pathspec setting is incompatible with all
/// other global pathspec settings"), so every state would be `unknown`; `GIT_NOGLOB_PATHSPECS=1`
/// exits 0 and does not fail the call. All three are removed anyway, because none of them may
/// change how the file name is read: `--literal-pathspecs` must be the only pathspec setting in
/// force, and the exit code of one variable on one git version is not a contract. The six variables that
/// redirect git are [`GIT_REDIRECTING_ENV`](crate::util::git_env::GIT_REDIRECTING_ENV), chained at
/// the use site in [`git_command`].
const GIT_PATHSPEC_ENV_TO_REMOVE: [&str; 3] = [
    "GIT_GLOB_PATHSPECS",
    "GIT_NOGLOB_PATHSPECS",
    "GIT_ICASE_PATHSPECS",
];

/// `git --literal-pathspecs -C <dir>` with [`GIT_REDIRECTING_ENV`] and [`GIT_PATHSPEC_ENV_TO_REMOVE`] removed: the one place
/// `file_git_state` builds a git command, so both its calls act on `dir`'s own repository and read
/// the file name literally. `--literal-pathspecs` is a GLOBAL option, so it precedes the
/// subcommand; without it `a*.md` would describe its sibling `ab.md` and `[b].md` would describe
/// `b.md`.
fn git_command(dir: &std::path::Path) -> std::process::Command {
    let mut cmd = std::process::Command::new("git");
    cmd.arg("--literal-pathspecs").arg("-C").arg(dir);
    for var in GIT_REDIRECTING_ENV
        .iter()
        .chain(GIT_PATHSPEC_ENV_TO_REMOVE.iter())
    {
        cmd.env_remove(var);
    }
    cmd
}

/// What git can restore of `path` if it is deleted: `committed_clean` (all of it),
/// `committed_with_uncommitted_edits` (the last commit — the edits are gone), `not_committed`
/// (nothing: untracked, ignored, or added but never committed), `missing` (nothing: the path is
/// not on disk and git does not track it), or `unknown` (git could not be
/// asked, or answered with an error: no repository, no git binary, a corrupt index). The file name
/// is read literally (`--literal-pathspecs`): `a*.md` is that file, not a pattern. One
/// `git status --porcelain --ignored` call, plus one `git ls-files --error-unmatch` call when
/// status prints nothing. Both are built by [`git_command`], which also removes the variables that
/// would redirect git.
///
/// Exists because the dry run's `recoverable` sentence used to be an unconditional literal —
/// *"the file is git-tracked and restorable"* — composed from the gate's design rationale
/// rather than from the file's state. For a scratch artifact that was never committed, which is
/// the modal caller of `delete`, it was false, and the force-delete that followed destroyed the
/// only copy. docs/issues/archive/2026-09-21-the-delete-preview-calls-an-untracked-file-git-restorable.md
///
/// Synchronous on purpose: the dry run calls this while holding the catalog's
/// `parking_lot::MutexGuard` (see `call`), which must not cross an `.await`.
fn file_git_state(path: &std::path::Path) -> &'static str {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return "unknown";
    };
    let Ok(out) = git_command(dir)
        .args(["status", "--porcelain=v1", "--ignored", "--"])
        .arg(name)
        .output()
    else {
        return "unknown";
    };
    if !out.status.success() {
        return "unknown";
    }
    let status = String::from_utf8_lossy(&out.stdout);
    let Some(xy) = status.lines().next().and_then(|l| l.get(..2)) else {
        // Git prints nothing for a tracked path identical to HEAD AND for a path that is neither
        // on disk nor tracked; only the index tells them apart.
        let Ok(tracked) = git_command(dir)
            .args(["ls-files", "--error-unmatch", "--"])
            .arg(name)
            .output()
        else {
            return "unknown";
        };
        return silent_status_state(tracked.status.code(), path.symlink_metadata().is_ok());
    };
    match xy {
        "??" | "!!" => "not_committed",
        // Added to the index, never committed: HEAD holds no copy to restore.
        x if x.starts_with('A') => "not_committed",
        _ => "committed_with_uncommitted_edits",
    }
}

/// The state after a silent `git status`, from the exit code of `git ls-files --error-unmatch --
/// <name>` and whether the path exists on disk: 0 is tracked (`committed_clean`), 1 is git's answer
/// "not tracked" (`not_committed` on disk, `missing` off it), and anything else (128 for no
/// repository or a corrupt index, or no code at all after a signal) is `unknown`, because git did
/// not answer and the caller must not guess. A pure function of the code, so the branch is testable
/// without staging a git failure that `git status` would hit first.
fn silent_status_state(ls_files_code: Option<i32>, on_disk: bool) -> &'static str {
    match ls_files_code {
        Some(0) => "committed_clean",
        // Git answered "not tracked". On disk, status stayed silent (for example
        // `status.showUntrackedFiles=no`) and git holds no copy of the file; off disk, there is
        // no file at all.
        Some(1) if on_disk => "not_committed",
        Some(1) => "missing",
        // 128 (no repository, corrupt index) or no code (a signal): git did not answer.
        _ => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::librarian::{
        catalog::{
            artifact,
            artifact::{ArtifactRow, TestArtifactRowBuilder},
            augmentation::{self, AugmentationRow},
            Catalog,
        },
        tools::{delete, TestToolContextBuilder, ToolContext},
        workspace::{Root, WorkspaceConfig},
    };

    const ID: &str = "dddd11112222eeee";

    fn mk_ctx(tmp: &std::path::Path) -> ToolContext {
        mk_ctx_with_store(tmp, None)
    }

    /// `mk_ctx`'s store-aware twin. Parameterised rather than duplicated so the
    /// vector tests cannot drift from the fixture every other test in this module
    /// asserts against -- a second copy would let them disagree silently about what
    /// a "doomed" artifact looks like.
    fn mk_ctx_with_store(
        tmp: &std::path::Path,
        store: Option<Arc<dyn crate::librarian::artifact_store::ArtifactVectorStore>>,
    ) -> ToolContext {
        let cat = Catalog::open_in_memory().unwrap();

        let row = ArtifactRow {
            id: ID.into(),
            abs_path: tmp.join("docs/trackers/doomed.md"),
            kind: "tracker".into(),
            status: "active".into(),
            title: Some("Doomed Tracker".into()),
            owners: vec![],
            tags: vec![],
            topic: None,
            time_scope: None,
            source: None,
            created_at: 0,
            updated_at: 0,
            file_mtime: 0,
            file_sha256: String::new(),
            confidence: 1.0,
        };
        artifact::upsert(&cat, &row).unwrap();

        // Attach an augmentation to prove the FK ON DELETE CASCADE drops it.
        augmentation::upsert(
            &cat,
            &AugmentationRow {
                artifact_id: ID.into(),
                prompt: "maintain".into(),
                params: "{}".into(),
                last_refreshed_at: None,
                refresh_count: 0,
                created_at: "0".into(),
                updated_at: "0".into(),
                render_template: None,
                params_schema: None,
                append_mode: false,
                history_cap: None,
                entry_collection: None,
                refreshed_at_commit: None,
            },
        )
        .unwrap();

        let src = tmp.join("docs/trackers/doomed.md");
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();
        std::fs::write(
            &src,
            "---\nid: dddd11112222eeee\nkind: tracker\n---\n# Doomed\n",
        )
        .unwrap();

        let builder = TestToolContextBuilder::new(cat).with_root(Root {
            name: "test-repo".into(),
            path: tmp.to_path_buf(),
        });
        match store {
            Some(s) => builder.with_artifact_store(s).build(),
            None => builder.build(),
        }
    }

    #[tokio::test]
    async fn delete_removes_file_catalog_row_and_augmentation() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());
        let file = tmp.path().join("docs/trackers/doomed.md");
        assert!(file.exists());

        let result = delete::call(
            &ctx,
            serde_json::json!({"action": "delete", "id": ID, "force": true}),
        )
        .await
        .unwrap();
        assert_eq!(result["deleted"], true);
        assert!(result["deleted_abs_path"]
            .as_str()
            .unwrap()
            .ends_with("docs/trackers/doomed.md"));

        assert!(!file.exists(), "file should be removed");
        let cat = ctx.catalog.lock();
        assert!(
            artifact::get(&cat, ID).unwrap().is_none(),
            "catalog row should be gone"
        );
        assert!(
            augmentation::get(&cat, ID).unwrap().is_none(),
            "augmentation should cascade-delete"
        );
    }

    /// `delete` drops the artifact's chunk vectors, not only its catalog row.
    ///
    /// The pre-2026-09-04 behaviour was correct on sqlite and wrong on the default
    /// backend, which is why it read as complete for so long: sqlite's
    /// `artifact_chunk` FK cascade plus `artifact_vec_v2_cascade_delete` already took
    /// the vectors, so a test on that path passes either way. Qdrant has no foreign
    /// keys and kept every point — answering KNN, resolving to nothing at hydration.
    /// The fixture here is backend-agnostic on purpose: it asserts the STORE was told,
    /// which is the fact both backends need and only one of them got.
    ///
    /// The surviving second artifact is load-bearing. `delete` fans out over every
    /// collection filtering on `artifact_id`, and a fan-out that dropped the filter
    /// would satisfy an assertion that only checked the target was gone.
    #[tokio::test]
    async fn delete_drops_the_artifacts_chunk_vectors() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
        use crate::librarian::artifact_store::ArtifactVectorStore;

        let tmp = tempfile::tempdir().unwrap();
        let store = Arc::new(InMemoryArtifactStore::default());
        // Three chunks: a per-chunk bug removing only the first is invisible against
        // a single-chunk fixture, which behaves identically under both.
        for c in ["c1", "c2", "c3"] {
            store.upsert("p", c, ID, &[1.0, 0.0]).await.unwrap();
        }
        store
            .upsert("p", "c9", "other-art", &[1.0, 0.0])
            .await
            .unwrap();

        let ctx = mk_ctx_with_store(tmp.path(), Some(store.clone()));

        let v = delete::call(&ctx, serde_json::json!({"id": ID, "force": true}))
            .await
            .unwrap();

        assert_eq!(v["deleted"], true);
        assert_eq!(
            v["vectors_deleted"], true,
            "reported so a caller can tell 'no store to ask' from 'asked, nothing there'"
        );
        assert_eq!(
            store.chunks_under(ID),
            0,
            "chunk vectors survived their artifact -- the Qdrant-shaped orphan"
        );
        assert_eq!(
            store.chunks_under("other-art"),
            1,
            "the fan-out dropped its artifact_id filter and took a bystander"
        );
    }

    /// With no vector backend reachable, `delete` still succeeds and says so.
    ///
    /// A lean build or an unreachable Qdrant leaves `ctx.artifact_store` as `None`.
    /// Turning that into a refusal would break `delete` for every offline caller, and
    /// reporting `vectors_deleted: true` would assert work that never happened.
    #[tokio::test]
    async fn delete_without_a_vector_backend_still_deletes_and_reports_it() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path()); // no store attached

        let v = delete::call(&ctx, serde_json::json!({"id": ID, "force": true}))
            .await
            .unwrap();

        assert_eq!(v["deleted"], true);
        assert_eq!(
            v["vectors_deleted"], false,
            "no backend was asked, so the response must not claim vectors were dropped"
        );
    }

    #[tokio::test]
    async fn delete_missing_file_still_drops_catalog_row() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());
        std::fs::remove_file(tmp.path().join("docs/trackers/doomed.md")).unwrap();

        let result = delete::call(&ctx, serde_json::json!({"id": ID, "force": true}))
            .await
            .unwrap();
        assert_eq!(result["deleted"], true);
        let cat = ctx.catalog.lock();
        assert!(artifact::get(&cat, ID).unwrap().is_none());
    }

    /// The gate, asserted on the EFFECT rather than on the flag.
    ///
    /// A dry run that reported `dry_run: true` and deleted anyway would satisfy a
    /// flag-only assertion, so the load-bearing checks here are that the file is still on
    /// disk and the catalog row still resolves. The flag is asserted too, but it is the
    /// weaker half.
    ///
    /// The preview must also report the augmentation, because `reindex` cannot rebuild
    /// it — whether the FILE is restorable depends on its git state (`file_git_state`), but an
    /// augmentation's params are catalog-only and never are. It is not the ONLY such casualty:
    /// outgoing `origin='write'` entry citations are another, covered separately below.
    #[tokio::test]
    async fn delete_without_force_is_a_dry_run_and_destroys_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());
        let file = tmp.path().join("docs/trackers/doomed.md");
        assert!(file.exists());

        let result = delete::call(&ctx, serde_json::json!({"id": ID}))
            .await
            .unwrap();

        assert_eq!(result["dry_run"], true);
        assert_eq!(result["deleted"], false);
        assert_eq!(
            result["cascades"]["augmentation"], true,
            "this fixture carries an augmentation, and reindex cannot rebuild one — a preview \
             that omits it hides an irreversible casualty (origin='write' entry citations are \
             the other, pinned by the test below)"
        );

        assert!(file.exists(), "dry run must not remove the file");
        let cat = ctx.catalog.lock();
        assert!(
            artifact::get(&cat, ID).unwrap().is_some(),
            "dry run must not drop the catalog row"
        );
        assert!(
            augmentation::get(&cat, ID).unwrap().is_some(),
            "dry run must not cascade-delete the augmentation"
        );
    }

    /// The preview names the `entry_cite` rows the cascade DESTROYS, split by whether
    /// anything can rebuild them.
    ///
    /// `entry_cite.src_slug` is `REFERENCES artifact(slug) ON DELETE CASCADE`, so deleting
    /// the artifact drops every OUTGOING entry citation — and the preview enumerated five
    /// relations and omitted this one. The half that matters: a write-mode `link_scan`
    /// re-derives `origin='scan'` rows from prose, and NOTHING rebuilds `origin='write'`
    /// rows (`append_entry(cites=…)`), so those are the preview's truly irreversible part.
    /// docs/issues/archive/2026-09-21-the-delete-preview-omits-the-entry-cite-rows-its-cascade-destroys.md
    ///
    /// Load-bearing fixture details:
    ///   * ONE row of each origin. An all-`write` fixture cannot tell the total from the
    ///     unrebuildable count, so a preview that reported one number twice would pass.
    ///   * The slug is set, and differs from the id. `entry_cite` is keyed by SLUG; a
    ///     preview that queried by id would find nothing here and report 0.
    ///   * An INCOMING row (dst_ref naming this artifact) is present and must NOT be
    ///     counted: `dst_ref` is plain text with no FK, so the cascade leaves it standing.
    #[tokio::test]
    async fn delete_preview_names_the_outgoing_entry_citations_the_cascade_destroys() {
        use crate::librarian::catalog::entry_cite::{self, EntryCiteRow, ORIGIN_SCAN};

        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());
        {
            let cat = ctx.catalog.lock();
            cat.conn
                .execute(
                    "UPDATE artifact SET slug = 'doomed-slug' WHERE id = ?1",
                    [ID],
                )
                .unwrap();
            let cite = |src: &str, local: &str, dst: &str, origin: &str| EntryCiteRow {
                src_slug: src.into(),
                src_local: local.into(),
                dst_ref: dst.into(),
                rel: "cites".into(),
                origin: origin.into(),
                created_at: 1,
            };
            for row in [
                cite("doomed-slug", "W-1", "elsewhere:X-1", "write"),
                cite("doomed-slug", "W-2", "elsewhere:X-2", ORIGIN_SCAN),
            ] {
                entry_cite::insert_with(&cat.conn, &row).unwrap();
            }
            // Incoming: another artifact citing this one. It gets a real source row so the
            // fixture is a state the catalog can actually hold.
            artifact::upsert(&cat, &TestArtifactRowBuilder::new("citer").build()).unwrap();
            cat.conn
                .execute(
                    "UPDATE artifact SET slug = 'citer-slug' WHERE id = 'citer'",
                    [],
                )
                .unwrap();
            entry_cite::insert_with(
                &cat.conn,
                &cite("citer-slug", "R-1", "doomed-slug:W-1", "write"),
            )
            .unwrap();
        }

        let v = delete::call(&ctx, serde_json::json!({"id": ID}))
            .await
            .unwrap();

        assert_eq!(v["dry_run"], true);
        assert_eq!(
            v["cascades"]["entry_cite_out"], 2,
            "both outgoing rows die with the artifact — and the incoming one must not be \
             counted, since dst_ref has no FK and survives: {v}"
        );
        assert_eq!(
            v["cascades"]["entry_cite_out_unrebuildable"], 1,
            "only the origin='write' row is beyond link_scan's reach: {v}"
        );
        let cat = ctx.catalog.lock();
        assert_eq!(
            entry_cite::outgoing(&cat, "doomed-slug").unwrap().len(),
            2,
            "a dry run must not cascade-delete the citations it previews"
        );
    }

    /// A temp git repository with one file in the requested state. Setup goes through `git_in`.
    fn repo_with_file(state: &str) -> (tempfile::TempDir, std::path::PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| git_in(tmp.path(), args);
        git(&["init", "-q"]);
        if state == "untracked_hidden" {
            // Config that makes `git status` omit untracked files: an existing, untracked file
            // then produces empty status output.
            git(&["config", "status.showUntrackedFiles", "no"]);
        }
        let f = tmp.path().join("doomed.md");
        if state == "missing" {
            // Never created, never tracked: the path exists nowhere.
            return (tmp, f);
        }
        std::fs::write(&f, "v1\n").unwrap();
        if state != "untracked" && state != "untracked_hidden" {
            git(&["add", "doomed.md"]);
            if state != "staged" {
                git(&["commit", "-q", "-m", "v1"]);
            }
        }
        if state == "dirty" {
            std::fs::write(&f, "v2 — never committed\n").unwrap();
        }
        if state == "tracked_deleted" {
            // Committed, then removed from the working tree only: `git status` prints ` D`.
            std::fs::remove_file(&f).unwrap();
        }
        (tmp, f)
    }

    /// The three states the dry run must tell apart, because the old sentence — "the file is
    /// git-tracked and restorable" — was an unconditional literal, true only of the middle one.
    /// Load-bearing: `dirty` is committed AND modified, the state where "restorable" is half
    /// true — git restores the last commit and the uncommitted edit is gone.
    /// docs/issues/archive/2026-09-21-the-delete-preview-calls-an-untracked-file-git-restorable.md
    #[test]
    fn file_git_state_separates_untracked_committed_and_dirty() {
        for (state, want) in [
            ("untracked", "not_committed"),
            // Added to the index, never committed: HEAD holds no copy, so still not restorable.
            ("staged", "not_committed"),
            ("clean", "committed_clean"),
            ("dirty", "committed_with_uncommitted_edits"),
            // Absent from disk and from the index: git prints nothing, and nothing is
            // committed either, so there is nothing to restore.
            ("missing", "missing"),
            // An existing, untracked file under `status.showUntrackedFiles=no`: status prints
            // nothing, but the file is on disk and git holds no copy.
            ("untracked_hidden", "not_committed"),
        ] {
            let (_tmp, f) = repo_with_file(state);
            assert_eq!(super::file_git_state(&f), want, "{state}");
        }
        let outside = tempfile::tempdir().unwrap();
        let f = outside.path().join("loose.md");
        std::fs::write(&f, "x\n").unwrap();
        assert_eq!(
            super::file_git_state(&f),
            "unknown",
            "outside any repository git cannot answer, and the preview must not guess"
        );
    }

    /// The reported case end to end: an artifact never committed must NOT be called restorable
    /// by the dry run. `mk_ctx`'s tempdir is not a repository, so this builds one and seeds the
    /// artifact inside it. Asserted on the wire field AND on the sentence's claim, since the
    /// sentence is what a caller reads before authorising.
    #[tokio::test]
    async fn delete_preview_does_not_call_a_never_committed_file_restorable() {
        let (tmp, _f) = repo_with_file("untracked");
        let ctx = mk_ctx(tmp.path());
        let doomed = tmp.path().join("docs/trackers/doomed.md");
        assert!(doomed.exists(), "mk_ctx writes the artifact file");

        let v = delete::call(&ctx, serde_json::json!({"id": ID}))
            .await
            .unwrap();
        assert_eq!(v["file_git_state"], "not_committed", "{v}");
        let rec = v["recoverable"].as_str().unwrap();
        assert!(
            rec.contains("NEVER COMMITTED") && !rec.contains("restore it exactly"),
            "must not reassure about a file git holds no copy of: {rec}"
        );
    }
    /// A path that exists nowhere (not on disk, not tracked) has nothing for git to restore, so the
    /// sentence must say so and must not claim an exact restore.
    #[test]
    fn dry_run_sentence_for_a_missing_file_says_there_is_nothing_to_restore() {
        let half = super::file_half("missing");
        assert!(
            half.contains("no file at this path"),
            "names the absence: {half}"
        );
        assert!(
            !half.contains("restore it exactly"),
            "must not reassure about a file that does not exist: {half}"
        );
    }

    /// Characterization: a TRACKED file deleted from the working tree prints ` D` in
    /// `git status`, so the output is not empty and the state is not `missing`.
    #[test]
    fn a_tracked_file_deleted_from_the_working_tree_is_not_missing() {
        let (_tmp, f) = repo_with_file("tracked_deleted");
        assert!(!f.exists());
        let got = super::file_git_state(&f);
        assert_ne!(got, "missing");
        assert_eq!(got, "committed_with_uncommitted_edits");
    }
    /// Setup git for the test repositories: `file_git_state`'s own builder (so the variables it
    /// removes are removed here by the same list) plus `-c` identities, because a CI runner has no
    /// global git user and `commit` would refuse.
    fn git_in(dir: &std::path::Path, args: &[&str]) {
        let out = super::git_command(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
    }

    /// A file name with glob characters is a name, not a pattern. As a pattern, `[b].md` matches the
    /// committed sibling `b.md`, so `git status -- [b].md` prints the SIBLING's line (` M b.md` when the
    /// sibling has uncommitted edits) and the preview described the wrong file. A clean sibling hides
    /// the bug: it has no status line, so status prints at most the odd file's own `??` line.
    /// The dirty rows are the ones that expose it. In them, git lists tracked changes before untracked
    /// files (` M ab.md` before `?? a*.md`), so the sibling's line is the first one the state reads;
    /// that sort order is what makes the bug visible for `a*.md` and `x?.md` too. Each row asserts
    /// both sides, so the test cannot pass by the sibling and the file swapping roles.
    #[test]
    fn file_git_state_does_not_expand_glob_characters_in_a_file_name() {
        for (tracked, odd, sibling_dirty) in [
            ("ab.md", "a*.md", false),
            ("b.md", "[b].md", false),
            ("xa.md", "x?.md", false),
            ("b.md", "[b].md", true),
            ("ab.md", "a*.md", true),
            ("xa.md", "x?.md", true),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            git_in(tmp.path(), &["init", "-q"]);
            std::fs::write(tmp.path().join(tracked), "v1\n").unwrap();
            git_in(tmp.path(), &["add", tracked]);
            git_in(tmp.path(), &["commit", "-q", "-m", "v1"]);
            if sibling_dirty {
                std::fs::write(tmp.path().join(tracked), "v2, uncommitted\n").unwrap();
            }
            std::fs::write(tmp.path().join(odd), "x\n").unwrap();
            assert_eq!(
                super::file_git_state(&tmp.path().join(odd)),
                "not_committed",
                "{odd} is an untracked file next to the committed {tracked} (dirty: {sibling_dirty})"
            );
            assert_eq!(
                super::file_git_state(&tmp.path().join(tracked)),
                if sibling_dirty {
                    "committed_with_uncommitted_edits"
                } else {
                    "committed_clean"
                },
                "{tracked} (dirty: {sibling_dirty})"
            );
        }
    }
    /// `file_git_state` builds both its git calls with `git_command`, so inspecting that one builder
    /// covers both (and `Command::new("git")` appears once in this file outside tests). The process
    /// environment is not touched: a test that sets `GIT_INDEX_FILE` is global and racy. The builder
    /// must name `--literal-pathspecs` as a global option before `-C`, and must remove every variable
    /// that redirects git or changes how pathspecs are read. Measured next to `--literal-pathspecs`:
    /// `GIT_GLOB_PATHSPECS` and `GIT_ICASE_PATHSPECS` make git exit 128 (every state would be
    /// `unknown`); `GIT_NOGLOB_PATHSPECS` exits 0. All three are removed, since none may change how a
    /// name is read.
    #[test]
    fn the_git_builder_removes_the_variables_that_redirect_git_and_reads_names_literally() {
        let cmd = super::git_command(std::path::Path::new("."));
        let args: Vec<_> = cmd.get_args().collect();
        assert_eq!(
            &args[..2],
            [
                std::ffi::OsStr::new("--literal-pathspecs"),
                std::ffi::OsStr::new("-C")
            ],
            "a global option goes before the subcommand"
        );
        for var in [
            "GIT_DIR",
            "GIT_INDEX_FILE",
            "GIT_WORK_TREE",
            "GIT_PREFIX",
            "GIT_COMMON_DIR",
            "GIT_OBJECT_DIRECTORY",
            "GIT_GLOB_PATHSPECS",
            "GIT_NOGLOB_PATHSPECS",
            "GIT_ICASE_PATHSPECS",
        ] {
            let entry = cmd
                .get_envs()
                .find(|(k, _)| *k == std::ffi::OsStr::new(var));
            assert_eq!(entry, Some((std::ffi::OsStr::new(var), None)), "{var}");
        }
    }

    /// Same, through the `ls-files` call: status stays silent (`showUntrackedFiles=no`), so the
    /// verdict comes from `ls-files --error-unmatch`, where `a*.md` would also match `ab.md` and
    /// call the untracked file tracked.
    #[test]
    fn file_git_state_reads_a_glob_name_literally_in_the_ls_files_call_too() {
        let tmp = tempfile::tempdir().unwrap();
        git_in(tmp.path(), &["init", "-q"]);
        git_in(tmp.path(), &["config", "status.showUntrackedFiles", "no"]);
        std::fs::write(tmp.path().join("ab.md"), "v1\n").unwrap();
        git_in(tmp.path(), &["add", "ab.md"]);
        git_in(tmp.path(), &["commit", "-q", "-m", "v1"]);
        std::fs::write(tmp.path().join("a*.md"), "x\n").unwrap();
        assert_eq!(
            super::file_git_state(&tmp.path().join("a*.md")),
            "not_committed"
        );
        // A glob name that exists nowhere must not be matched to its sibling either.
        assert_eq!(
            super::file_git_state(&tmp.path().join("a?.md")),
            "missing",
            "a?.md matches ab.md as a pattern; as a name it is absent and untracked"
        );
    }

    /// The exit code of `git ls-files --error-unmatch` is the only thing that separates "git answered:
    /// not tracked" (1) from "git failed" (128: no repository, corrupt index; or no code after a
    /// signal). Reaching the call with a failure takes a repository on which `git status` succeeded
    /// and `ls-files` then failed; a corrupt index fails `status` first (verified: `fatal: index file
    /// corrupt`, exit 128, so the state is `unknown` before `ls-files` runs), and the other
    /// differences tried (`core.fsmonitor`, `core.sparseCheckout`, `index.version`, `core.splitIndex`)
    /// let both succeed. So the mapping is pinned here as a pure function of the code.
    #[test]
    fn an_ls_files_exit_code_other_than_zero_or_one_is_not_an_answer() {
        for on_disk in [true, false] {
            assert_eq!(
                super::silent_status_state(Some(0), on_disk),
                "committed_clean"
            );
            for code in [Some(128), Some(2), Some(-1), Some(255), None] {
                assert_eq!(
                    super::silent_status_state(code, on_disk),
                    "unknown",
                    "{code:?} on_disk={on_disk}"
                );
            }
        }
        // Exit 1 is git's own "not tracked"; the disk splits the two states that follow from it.
        assert_eq!(super::silent_status_state(Some(1), true), "not_committed");
        assert_eq!(super::silent_status_state(Some(1), false), "missing");
    }

    /// A tracked, unmodified file under `status.showUntrackedFiles=no`: status prints nothing for it
    /// exactly as for an untracked file, and only `ls-files` tells them apart.
    #[test]
    fn a_tracked_clean_file_stays_committed_clean_when_status_hides_untracked() {
        let tmp = tempfile::tempdir().unwrap();
        git_in(tmp.path(), &["init", "-q"]);
        git_in(tmp.path(), &["config", "status.showUntrackedFiles", "no"]);
        let f = tmp.path().join("kept.md");
        std::fs::write(&f, "v1\n").unwrap();
        git_in(tmp.path(), &["add", "kept.md"]);
        git_in(tmp.path(), &["commit", "-q", "-m", "v1"]);
        assert_eq!(super::file_git_state(&f), "committed_clean");
    }

    /// The reported case through `call`, not just through the sentence builder: a catalog row whose
    /// file is gone from disk and was never tracked says there is nothing to restore.
    #[tokio::test]
    async fn a_dry_run_of_a_missing_never_tracked_file_says_there_is_nothing_to_restore_through_call(
    ) {
        let (tmp, _f) = repo_with_file("missing");
        let ctx = mk_ctx(tmp.path());
        let doomed = tmp.path().join("docs/trackers/doomed.md");
        std::fs::remove_file(&doomed).unwrap();
        assert!(!doomed.exists());

        let v = delete::call(&ctx, serde_json::json!({"id": ID}))
            .await
            .unwrap();
        assert_eq!(v["file_git_state"], "missing", "{v}");
        let rec = v["recoverable"].as_str().unwrap();
        assert!(
            rec.contains("no file at this path"),
            "names the absence: {rec}"
        );
        assert!(
            !rec.contains("restore it exactly"),
            "must not say git can restore a file that does not exist: {rec}"
        );
    }

    #[tokio::test]
    async fn delete_unknown_id_is_recoverable_error() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());
        let err = delete::call(&ctx, serde_json::json!({"id": "nope"}))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("unknown id"), "got: {err}");
    }

    #[tokio::test]
    async fn delete_succeeds_for_active_project_absent_from_legacy_roots() {
        // Regression for docs/issues/archive/2026-06-03-artifact-delete-refuses-in-workspace-artifact.md:
        // under the `[[project]]` model the active project lives in `current_project`,
        // not in `workspace.roots`. The guard must honor it, else every delete in such
        // a project fails with "outside every workspace root".
        let tmp = tempfile::tempdir().unwrap();
        let mut ctx = mk_ctx(tmp.path());
        ctx.workspace = Arc::new(WorkspaceConfig {
            roots: vec![],
            ignore: vec![],
            rules: vec![],
            umbrellas: vec![],
        });
        ctx.current_project = Some(Arc::new(
            crate::librarian::current_project::CurrentProject {
                abs_path: tmp.path().to_path_buf(),
                git_root: tmp.path().to_path_buf(),
                main_root: None,
                umbrella: None,
            },
        ));

        let file = tmp.path().join("docs/trackers/doomed.md");
        assert!(file.exists());

        // Before the fix this returned "outside every workspace root".
        let result = delete::call(&ctx, serde_json::json!({"id": ID, "force": true}))
            .await
            .unwrap();
        assert_eq!(result["deleted"], true);
        assert!(!file.exists(), "file should be removed");
        let cat = ctx.catalog.lock();
        assert!(artifact::get(&cat, ID).unwrap().is_none());
    }

    #[tokio::test]
    async fn delete_refuses_artifact_outside_all_managed_roots() {
        // Safety property preserved: with neither a legacy root nor an active
        // project covering the path, delete must refuse and leave the file intact.
        let tmp = tempfile::tempdir().unwrap();
        let mut ctx = mk_ctx(tmp.path());
        ctx.workspace = Arc::new(WorkspaceConfig {
            roots: vec![],
            ignore: vec![],
            rules: vec![],
            umbrellas: vec![],
        });
        ctx.current_project = None;

        let err = delete::call(&ctx, serde_json::json!({"id": ID}))
            .await
            .unwrap_err();
        assert!(
            err.to_string().contains("outside every managed root"),
            "got: {err}"
        );
        assert!(
            tmp.path().join("docs/trackers/doomed.md").exists(),
            "refused delete must not remove the file"
        );
    }

    #[tokio::test]
    async fn delete_of_main_artifact_from_worktree_is_refused() {
        let ctx = crate::librarian::tools::worktree::test_support::wt_ctx(
            Catalog::open_in_memory().unwrap(),
        );
        let main_id = {
            let c = ctx.catalog.lock();
            crate::librarian::tools::worktree::test_support::seed_main_tracker(&c)
        };

        let err = delete::call(&ctx, serde_json::json!({"id": main_id}))
            .await
            .unwrap_err();
        assert!(
            err.to_string().contains("worktree"),
            "refusal names the worktree overlay: {err}"
        );
    }

    #[tokio::test]
    async fn delete_of_worktree_born_artifact_is_allowed() {
        // /repo/.worktrees/feat is the worktree's OWN root — an artifact born
        // there is not a main-checkout artifact and must not be refused, even
        // though its path also starts with /repo (main_root).
        let tmp = tempfile::tempdir().unwrap();
        let main_root = tmp.path().to_path_buf();
        let wt_root = main_root.join(".worktrees/feat");
        std::fs::create_dir_all(wt_root.join("docs")).unwrap();
        let file_path = wt_root.join("docs/new.md");
        std::fs::write(
            &file_path,
            "---\nid: wtbornwtbornwtb1\nkind: tracker\n---\n# New\n",
        )
        .unwrap();

        let id = "wtbornwtbornwtb1";
        let cat = Catalog::open_in_memory().unwrap();
        artifact::upsert(
            &cat,
            &ArtifactRow {
                id: id.into(),
                abs_path: file_path.clone(),
                kind: "tracker".into(),
                status: "active".into(),
                title: Some("Worktree-born".into()),
                owners: vec![],
                tags: vec![],
                topic: None,
                time_scope: None,
                source: None,
                created_at: 0,
                updated_at: 0,
                file_mtime: 0,
                file_sha256: String::new(),
                confidence: 1.0,
            },
        )
        .unwrap();

        let ctx = TestToolContextBuilder::new(cat)
            .with_current_project(Arc::new(
                crate::librarian::current_project::CurrentProject {
                    abs_path: wt_root.clone(),
                    git_root: wt_root.clone(),
                    main_root: Some(main_root.clone()),
                    umbrella: None,
                },
            ))
            .build();

        let result = delete::call(&ctx, serde_json::json!({"id": id, "force": true}))
            .await
            .unwrap();
        assert_eq!(result["deleted"], true);
        assert!(
            !file_path.exists(),
            "worktree-born artifact must actually be deleted, not refused"
        );
    }
}
