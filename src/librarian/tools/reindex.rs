use anyhow::Result;
use futures::{stream, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::librarian::artifact_store::UPSERT_BATCH;
use crate::librarian::embedding::CachedEmbed;
use crate::librarian::indexer;
use crate::librarian::reindex_progress::{self, ReindexProgress};

use super::ToolContext;

/// How many entries the `embed_errors` sample shows (in the response and in the persisted
/// `last_reindex_embed_errors_sample`), and the derived phase's `errors` with it, so the two caps
/// cannot drift. The count beside each sample is exact.
pub(super) const ERROR_SAMPLE: usize = 20;

#[derive(Deserialize)]
struct Args {
    repo: Option<String>,
    /// When true, the upsert walk ignores cached file hashes and re-processes
    /// every file (re-classification + re-embedding). Plumbed through
    /// `index_repo_sync` as `force_rewalk` (task #31). Default false — files
    /// matching their stored hash are skipped via the early-return path.
    ///
    /// Historically this also issued a destructive pre-walk DELETE that
    /// cascade-removed augmentations on subsequent failure (bug-tracker #7).
    /// That DELETE was removed in commit `d482ca8a`; force is now a safe
    /// hash-cache-bypass with no destructive side-effect.
    force: Option<bool>,
    /// When true, queues every walked file for re-embedding even when its
    /// content hash is unchanged (`force_embed` in `index_repo_sync`). Default
    /// false. Use this after enabling embeddings for the first time, or after
    /// switching embedding models/backends, on a project that was already
    /// indexed — otherwise unchanged content is silently never (re-)embedded,
    /// since `content_unchanged` alone gates the embed queue. Independent of
    /// `force`: `force` alone bypasses the unchanged-ROW skip (metadata is
    /// still re-derived) but does not by itself force re-embedding.
    reembed: Option<bool>,
    /// Scope of the reindex. Defaults to `project` when a current project is
    /// resolved, else `all`. Mirrors the read-tool scope semantics.
    scope: Option<super::scope::Scope>,
}

/// Write the buffered `(item, vector, from_cache)` triples to `store` and fold the outcome into
/// the counters, leaving `unwritten` empty.
///
/// Counts exactly as the one-at-a-time loop did: an item that lands is `total_embedded` and one
/// more `landed` for its artifact (the stamp is written only for an artifact with every chunk
/// landed), and one that does not is an `upsert failed` entry that leaves its artifact
/// unstamped, so the next run retries it. A vector that came from the vector cache (`from_cache`)
/// is the one exception: it lands, is marked and counts toward the stamp, but it is not
/// `total_embedded` and not in `embedded_by_artifact`, which count only what the embedder made.
/// A batch that fails says only that SOME item did not
/// land, so it is retried item by item: a single bad vector is then the only one reported,
/// never the 63 that were fine.
#[allow(clippy::too_many_arguments)] // one run's counters, passed as before; a struct would only rename them
async fn flush_vectors<'q>(
    store: &dyn crate::librarian::artifact_store::ArtifactVectorStore,
    project_id: &str,
    unwritten: &mut Vec<(&'q indexer::EmbedQueueItem, Vec<f32>, bool)>,
    landed: &mut std::collections::HashMap<&'q str, usize>,
    marks: &mut Vec<(&'q str, &'q str)>,
    total_embedded: &mut usize,
    embedded_by_artifact: &mut std::collections::HashMap<String, usize>,
    embed_errors: &mut Vec<String>,
) {
    use crate::librarian::artifact_store::ChunkVector;
    if unwritten.is_empty() {
        return;
    }
    let batch: Vec<ChunkVector<'_>> = unwritten
        .iter()
        .map(|(item, vector, _)| ChunkVector {
            chunk_id: &item.chunk_id,
            artifact_id: &item.artifact_id,
            vector,
        })
        .collect();
    let outcomes: Vec<Result<()>> = match store.upsert_many(project_id, &batch).await {
        Ok(()) => batch.iter().map(|_| Ok(())).collect(),
        Err(_) => {
            let mut singly = Vec::with_capacity(batch.len());
            for b in &batch {
                singly.push(
                    store
                        .upsert(project_id, b.chunk_id, b.artifact_id, b.vector)
                        .await,
                );
            }
            singly
        }
    };
    for ((item, _, from_cache), outcome) in unwritten.iter().zip(outcomes) {
        match outcome {
            Ok(()) => {
                // A vector the cache supplied is not the embedder's work (C3-R14): it is not
                // `embedded`, but it landed all the same, so it counts toward the stamp and is
                // marked below.
                if !*from_cache {
                    *total_embedded += 1;
                    *embedded_by_artifact
                        .entry(item.artifact_id.clone())
                        .or_insert(0) += 1;
                }
                *landed.entry(item.artifact_id.as_str()).or_insert(0) += 1;
                // Marked only now that the vector is in the store, so a failed upsert leaves
                // the chunk unmarked and the next run lands it again: from the cache when a
                // cache is attached and the row was flushed, from the embedder otherwise.
                marks.push((item.chunk_id.as_str(), item.input_hash.as_str()));
            }
            Err(e) => embed_errors.push(format!("{}: upsert failed: {e}", item.chunk_id)),
        }
    }
    unwritten.clear();
}

/// Re-attach augmentation shape from committed sidecars, for artifacts that declare one
/// and currently have no augmentation row.
///
/// This is the half of the cross-machine gap that a reindex can actually close. Bodies,
/// frontmatter and catalog rows already rebuild from disk here; augmentation did not,
/// because it had no on-disk form — so a fresh clone came up with the artifacts present and
/// their `append_entry` / `entry_filter` workflows broken, and `reindex` reported healthy.
///
/// **Attach-only-when-absent, never overwrite.** A live augmentation's `params` are this
/// machine's state and move on independently of the committed shape, so syncing in either
/// direction would eventually clobber real work. Repair is the whole contract: if a row
/// exists, this function does nothing to it.
///
/// `params` are not carried (see `augmentation_sidecar`), so a restored tracker comes back
/// working and empty rather than holding another machine's rows.
fn restore_declared_augmentations(
    catalog: &crate::librarian::catalog::Catalog,
    targets: &[std::path::PathBuf],
) -> (usize, Vec<String>) {
    use crate::librarian::augmentation_sidecar as sidecar;
    use crate::librarian::tools::doctor::{parse_declaration, Declaration};

    let mut restored = 0usize;
    let mut errors: Vec<String> = Vec::new();

    // Same LEFT JOIN as the doctor check, and for the same reason: an artifact that already
    // has a row is never opened from disk.
    let Ok(mut stmt) = catalog.conn.prepare(
        "SELECT a.id, a.abs_path FROM artifact a \
         LEFT JOIN artifact_augmentation g ON g.artifact_id = a.id \
         WHERE g.artifact_id IS NULL AND a.missing_since IS NULL \
         ORDER BY a.abs_path",
    ) else {
        return (
            0,
            vec!["could not prepare augmentation-restore query".to_string()],
        );
    };
    let Ok(rows) = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .and_then(|m| m.collect::<rusqlite::Result<Vec<(String, String)>>>())
    else {
        return (
            0,
            vec!["could not read augmentation-restore candidates".to_string()],
        );
    };

    // Through the read door, judged against the reindex targets: the walk that just ran
    // reclaimed (or kept and cleared) every row this door refuses, so a refused row is skipped.
    let door = crate::librarian::read_door::ReadDoor::new(targets.to_vec());
    for (id, abs_path) in rows {
        let path = std::path::Path::new(&abs_path);
        // Component-boundary containment, not a prefix match — `/repo-backup` must not
        // pass as `/repo`. Reindex is scoped, and so is its repair.
        if !targets.iter().any(|t| path.starts_with(t)) {
            continue;
        }
        let Ok(content) = door.text(path) else {
            continue;
        };
        let Ok((Some(fm), _)) = crate::librarian::frontmatter::parse(&content) else {
            continue;
        };
        let Some(raw) = fm.extra.get("expects_augmentation") else {
            continue;
        };
        let Declaration::Declared { sidecar: Some(rel) } = parse_declaration(raw) else {
            // `true` with no sidecar, absent, or unparseable: nothing on disk to attach.
            // The doctor check reports those; this pass has no opinion.
            continue;
        };
        let Some(root) = crate::librarian::current_project::lookup_git_root(path) else {
            continue;
        };
        match sidecar::read_in(&root, &rel) {
            Ok(s) => match super::old_row::attach_declared_augmentation(catalog, &id, &s) {
                Ok(true) => restored += 1,
                Ok(false) => {}
                Err(e) => errors.push(format!("{abs_path}: attach failed: {e}")),
            },
            // A declared-but-unreadable sidecar is surfaced, never swallowed: it is the
            // one case where the shape was supposed to travel and did not.
            Err(e) => errors.push(format!("{abs_path}: {rel}: {e:#}")),
        }
    }
    (restored, errors)
}

fn backfill_commits(
    catalog: &crate::librarian::catalog::Catalog,
    repo_path: &std::path::Path,
) -> anyhow::Result<()> {
    use git2::{Repository, Sort};

    let repo = match Repository::open(repo_path) {
        Ok(r) => r,
        Err(e) => {
            tracing::debug!("skipping {}: not a git repo ({})", repo_path.display(), e);
            return Ok(());
        }
    };
    let mut walk = repo.revwalk()?;
    walk.set_sorting(Sort::TOPOLOGICAL | Sort::REVERSE)?;
    if let Err(e) = walk.push_head() {
        tracing::debug!(
            "revwalk push_head failed for {}: {}",
            repo_path.display(),
            e
        );
        return Ok(());
    }

    let git_root_str = crate::util::fs::RepoPath::from(repo_path).into_string();
    let rows: anyhow::Result<Vec<_>> = walk
        .enumerate()
        .map(|(order, oid_result)| {
            let oid = oid_result?;
            let commit = repo.find_commit(oid)?;
            Ok(crate::librarian::catalog::commits::CommitRow {
                hash: oid.to_string(),
                git_root: git_root_str.clone(),
                authored_at: Some(commit.time().seconds() * 1000),
                subject: commit.summary().map(String::from),
                topo_order: Some(order as i64),
            })
        })
        .collect();
    crate::librarian::catalog::commits::upsert_many(catalog, &rows?)?;
    Ok(())
}
// Ruling 1/2 (Task 4 brief): `ctx.project_root()` does not exist — `project_root()`
// lives on the *agent* and is async. Duplicated from gather.rs:294 rather than made
// `pub` mid-run. A shard is a per-REPO committed artifact, so export runs once
// against the current project's root, never once per reindex target.
//
// Task 6: `abs_path` is a sub-project inside a repo (e.g. a monorepo member),
// never the export destination — `.codescout/audit/` belongs at the repo
// root so every sub-project's shard lands in the one place `read_shards`
// looks. Use `main_root` (linked worktree → its main checkout) or else
// `git_root`, and drop the `ctx.workspace.roots.first()` fallback entirely:
// guessing an unrelated configured root is worse than skipping export this
// call, which is what `None` now means to every caller.
//
// KNOWN GAP (Important 4, task-6 review) — same helper, same limitation as
// audit_log.rs's copy: `main_root` assumes a linked worktree lives UNDER its
// main checkout, which is this repo's convention, not a git guarantee.
// `git worktree add ../elsewhere` breaks it — `/elsewhere`'s own rows then
// attribute outside whatever `repo_root` this function returns, land in
// `ExportReport::foreign` on every export, and are never claimed by any
// export call this codebase issues. Documented, not handled — see the fuller
// note on audit_log.rs's `project_root()`.
fn project_root(ctx: &ToolContext) -> Option<std::path::PathBuf> {
    ctx.current_project
        .as_ref()
        .map(|cp| cp.main_root.clone().unwrap_or_else(|| cp.git_root.clone()))
}

/// Best-effort write of the durable progress row.
///
/// **Never propagates.** A diagnostic surface must not be able to fail the run
/// it describes: this row exists so an observer can tell a working reindex from
/// a wedged one, and a reindex that aborted because its own progress row could
/// not be written would be strictly worse than the ambiguity it removes.
///
/// Scoping the lock inside this function is load-bearing, not style — the
/// caller is an `async` loop, and a `parking_lot` guard held across an `.await`
/// does not compile. Keeping the guard here makes that impossible by shape.
pub(super) fn publish_progress(ctx: &ToolContext, p: &ReindexProgress) {
    let cat = ctx.catalog.lock();
    if let Err(e) = reindex_progress::publish(&cat.conn, p) {
        tracing::warn!("publishing reindex progress failed: {e}");
    }
}

/// Per target of a reindex: its name and whether it has no git repository, when the context reads
/// derived and the target's checkout has not opted in (or has no repository to opt in); `None`
/// for an opted-in target, for a checkout whose opt-in git cannot read (the old phase's own
/// rule applies there), and for every target of a context that does not read derived (E7e-1).
/// Names are checkout names ([`checkout_name`]) or a directory's, never a path.
///
/// [`checkout_name`]: crate::librarian::derived::fanout::checkout_name
fn unopted_targets(
    ctx: &ToolContext,
    targets: &[std::path::PathBuf],
) -> Vec<Option<(String, bool)>> {
    use crate::librarian::derived::fanout::{checkout_name, dir_name};
    targets
        .iter()
        .map(|target| {
            if ctx.derived != super::DerivedSource::Checkout {
                return None;
            }
            match crate::librarian::current_project::lookup_git_root(target) {
                Some(git_root) => matches!(
                    crate::librarian::derived::guard::opted_in(&git_root),
                    Ok(false)
                )
                .then(|| (checkout_name(&git_root), false)),
                None => Some((dir_name(target), true)),
            }
        })
        .collect()
}

/// The refusal of a reindex none of whose targets has opted in: for one checkout the shared
/// what, why and where instead of a checkout that has not opted in; for several, the members'
/// form naming each by name. One line, never a path.
fn reindex_refusal(
    scope: super::scope::Scope,
    unopted: &[Option<(String, bool)>],
) -> anyhow::Error {
    use super::scope::Scope;
    let named: Vec<&(String, bool)> = unopted.iter().flatten().collect();
    if let ([(_, no_git)], Scope::Project | Scope::Repo) = (named.as_slice(), scope) {
        return super::LibrarianRecoverableError::new(super::not_opted_in_refusal(
            *no_git,
            "reindex fills its derived index",
        ));
    }
    let names: Vec<String> = named.iter().map(|(name, _)| name.clone()).collect();
    let no_git: Vec<String> = named
        .iter()
        .filter(|(_, no_git)| *no_git)
        .map(|(name, _)| name.clone())
        .collect();
    let scope = match scope {
        Scope::Project => "project",
        Scope::Repo => "repo",
        Scope::Umbrella => "umbrella",
        Scope::All => "all",
    };
    super::LibrarianRecoverableError::new(super::members_refusal(
        scope,
        "reindex fills it",
        &names,
        &no_git,
    ))
}

pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    use super::scope::Scope;

    let a: Args = serde_json::from_value(args)?;

    // A cache whose file failed to open is tried again by this call: the server keeps one cache
    // for its life, and a failed open must not turn it off for good (C3-R13). The guard writes what
    // the call staged however it ends. A cancelled call (the client went away mid-drain) would
    // otherwise leave its rows in that shared cache for the next call to write and count.
    let _flush_on_exit = ctx.embedding.as_ref().map(|svc| {
        svc.rearm_cache();
        svc.flush_on_drop()
    });

    let effective_scope = a.scope.unwrap_or_else(|| {
        if ctx.current_project.is_some() {
            Scope::Project
        } else {
            Scope::All
        }
    });

    // targets: abs_root paths to walk.
    let targets: Vec<std::path::PathBuf> = match effective_scope {
        Scope::All => {
            if let Some(ref repo_name) = a.repo {
                let root = ctx
                    .workspace
                    .roots
                    .iter()
                    .find(|r| &r.name == repo_name)
                    .ok_or_else(|| anyhow::anyhow!("unknown repo `{}`", repo_name))?;
                vec![root.path.clone()]
            } else {
                ctx.workspace.roots.iter().map(|r| r.path.clone()).collect()
            }
        }
        Scope::Repo => {
            let cp = ctx.current_project.as_deref().ok_or_else(|| {
                anyhow::anyhow!(
                    "scope=repo requires a resolved current project; cwd is outside all \
                     workspace roots. Pass scope=\"all\" to reindex everything."
                )
            })?;
            vec![cp.git_root.clone()]
        }
        Scope::Project => {
            let cp = ctx.current_project.as_deref().ok_or_else(|| {
                anyhow::anyhow!(
                    "scope=project requires a resolved current project; cwd is outside all \
                     workspace roots. Pass scope=\"all\" to reindex everything."
                )
            })?;
            vec![cp.abs_path.clone()]
        }
        Scope::Umbrella => {
            let cp = ctx.current_project.as_deref().ok_or_else(|| {
                anyhow::anyhow!("scope=umbrella requires a resolved current project")
            })?;
            let umbrella_name = cp.umbrella.as_deref().ok_or_else(|| {
                anyhow::anyhow!(
                    "scope=umbrella but no umbrella declared for {}",
                    cp.abs_path.display(),
                )
            })?;
            let umbrella = ctx
                .workspace
                .umbrellas
                .iter()
                .find(|u| u.name == umbrella_name)
                .ok_or_else(|| {
                    anyhow::anyhow!("umbrella `{umbrella_name}` not found in workspace config")
                })?;
            umbrella.members.clone()
        }
    };

    // E7e-1: a reindex fills the derived index of a checkout that has opted in. When no target
    // has (a checkout without the committed line, or no git repository), it is refused here,
    // before anything is written to the old catalog; a target that has not, among others that
    // have, is skipped below and named in `old_phase_skipped`.
    let unopted = unopted_targets(ctx, &targets);
    if !targets.is_empty() && unopted.iter().all(Option::is_some) {
        return Err(reindex_refusal(effective_scope, &unopted));
    }

    // Prevention: refuse indexing a temp-dir root into the real shared catalog.
    {
        let cat = ctx.catalog.lock();
        for target in &targets {
            super::temp_write_guard::guard_temp_workspace_write(
                target,
                &cat.conn,
                &ctx.temp_guard,
            )?;
        }
    }

    // NOTE: previously, `force=true` issued
    // `DELETE FROM artifact WHERE abs_path LIKE <root>/%` here, *before* the
    // re-walk. That was destructive: `artifact_augmentation` is declared
    // `ON DELETE CASCADE` (catalog/schema.sql), so the DELETE cascade-wiped
    // augmentations. When the subsequent embedding INSERT failed (e.g.
    // dim mismatch — bug-tracker #6), the DELETE was already committed.
    // Removed 2026-05-17 per bug-tracker #7 (F-9 in
    // docs/trackers/archive/artifact-code-linkage-session-log.md). `force=true`
    // now means "ignore cached file hashes during the upsert walk"; the
    // walk's own deletion logic still removes rows for files no longer
    // on disk (the `removed` count in the response).

    let mut orphan_removed = 0usize;
    if effective_scope == Scope::All && a.repo.is_none() {
        let cat = ctx.catalog.lock();
        let active: Vec<&std::path::Path> = ctx
            .workspace
            .roots
            .iter()
            .map(|r| r.path.as_path())
            .collect();
        // Bound the orphan sweep to THIS workspace's own roots (scope == the
        // walked roots): the catalog is a single machine-global DB, so an
        // unbounded "delete rows not under the active roots" would wipe other
        // workspaces' rows (3ea49090). Within-workspace file deletions are
        // already handled by the per-file walk above; pruning a de-registered
        // root or a renamed repo is the job of an explicit scoped prune
        // (7ca71bf7), not this reindex side-effect.
        orphan_removed =
            crate::librarian::catalog::artifact::delete_orphan_repos(&cat, &active, &active)?;
    }

    let ignore = crate::librarian::workspace::compile_ignore(&ctx.workspace.ignore)?;

    let mut total_added = 0usize;
    let mut total_updated = 0usize;
    let mut total_removed = 0usize;
    let mut total_unchanged = 0usize;
    let mut all_unknown_ids: Vec<String> = Vec::new();
    // Rows reclaimed because their path RESOLVES OUTSIDE the repository (a link in a parent
    // directory), and escaping rows kept because they carry history: a policy deletion needs a
    // stated reason in the response, not just a bumped `removed`.
    let mut total_reclaimed_escaping = 0usize;
    let mut reclaimed_escaping_ids: Vec<String> = Vec::new();
    let mut escaping_kept_ids: Vec<String> = Vec::new();
    let mut reclaimed_escaping_paths: Vec<String> = Vec::new();
    let mut escaping_kept_paths: Vec<String> = Vec::new();
    let mut escaping_skipped_paths: Vec<String> = Vec::new();
    // Vanished rows kept because they carry history: not in `removed`, so a count of removals
    // alone would hide that a file's row is still in the catalog.
    let mut vanished_kept_ids: Vec<String> = Vec::new();
    let mut vanished_kept_paths: Vec<String> = Vec::new();
    let mut backfill_errors: Vec<String> = Vec::new();
    // Roots the walk deliberately did NOT enter, with the reason. Without this the response for
    // such a root is `added: 0, updated: 0, removed: 0, unchanged: 0` and
    // `unknown_sample_note: "complete"`, the same bytes as an empty root, and a file created
    // there stays unfindable with nothing saying why (f4f0929b). Always emitted, empty when
    // nothing was skipped, so "no skips" is distinguishable from a build that predates it.
    let mut skipped_roots: Vec<Value> = Vec::new();
    // Reported in the response envelope. Without it, `unchanged: N` renders
    // identically whether N files legitimately needed no work or N files were
    // skipped by mistake — which is exactly how the `reembed` no-op stayed
    // invisible (docs/issues/archive/2026-07-25-reindex-reembed-noop-without-force.md).
    let mut total_embedded = 0usize;
    // Chunks the drain did not embed because their stored marker matched their current input.
    let mut total_skipped = 0usize;
    // Wall time of the embedding phase, summed over the targets, and the chunks each artifact cost.
    // `embedded: N` alone could not attribute a slow run: it named no artifact and no duration.
    let mut total_embed_ms = 0u64;
    let mut embedded_by_artifact: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    // Fix (c) of docs/issues/archive/2026-09-02-indexer-stamps-content-seen-before-it-embeds.md.
    // `None` until some target actually measures it, so "embeddings disabled"
    // stays distinguishable from "measured, nothing missing". A count that
    // reaches no observer is decoration, so it is surfaced in the response
    // envelope below rather than only carried on `IndexReport`.
    let mut total_vectorless: Option<usize> = None;
    // Embed failures are COLLECTED, not propagated. A bare `?` on the embed call
    // below escaped the `for abs_root in &targets` loop, so one transport error
    // meant every later target was never walked at all, the succeeded catalog
    // counters were discarded, and `backfill_commits` was skipped — while the
    // catalog writes for earlier targets had already committed. The caller then saw
    // an error and could not tell which half had happened.
    // docs/issues/archive/2026-08-26-catalog-reindex-fails-closed-on-embedding-error.md
    //
    // Same shape as `backfill_errors` above, deliberately: that field exists
    // because F-5 swallowed a failure silently, and the remedy — keep going, report
    // what broke — is identical here.
    let mut embed_errors: Vec<String> = Vec::new();
    // External-store vector deletes that FAILED, one `<artifact id>: <error>` entry each. By the
    // time a delete runs, `index_repo_sync` has already committed the row's removal, so a bare
    // `?` here would strand the vectors of every id after the failing one (no row remains to
    // trigger a retry), discard the counts, and skip every later target and the embed phase.
    // Collected and reported instead, the same shape and for the same reason as `embed_errors`.
    let mut vector_delete_errors: Vec<String> = Vec::new();
    // What this call did with the vector cache: hits, rows stored, items the cache failed on, and
    // (set once the drain is done) whether it is on. Reported as `embed_cache`; `embedded` counts
    // only what the embedder made (C3-R14).
    let mut cache_tally = crate::librarian::vector_cache::CacheTally::default();

    let want_embeddings = ctx.embedding.is_some();

    // E6b-R11, R18: a target whose checkout keeps no old-catalog rows skips the old phase (the old
    // indexer, its embeds and the sidecar restore below), and the answer names it in
    // `old_phase_skipped`; the commit backfill and the derived phase still run for it. A target
    // that has not opted in (E7e-1) is skipped too, with what to commit as its reason, and gets
    // no commit backfill: it writes nothing to the old catalog. A target with no git repository,
    // in a context that does not read derived, has no checkout to ask about and is indexed as
    // before. Asked once per target, with no catalog lock held: the rule opens umbrella members
    // with git.
    let mut old_phase_skipped: Vec<Value> = Vec::new();
    let mut old_phase_runs: Vec<bool> = Vec::with_capacity(targets.len());
    for (target, unopted) in targets.iter().zip(&unopted) {
        let runs = match (
            unopted,
            crate::librarian::current_project::lookup_git_root(target),
        ) {
            (Some((name, no_git)), _) => {
                old_phase_skipped.push(json!({
                    "checkout": name,
                    "reason": format!(
                        "has not opted in to the derived index; {}",
                        super::opt_in_remedy(*no_git)
                    ),
                }));
                false
            }
            (None, Some(git_root)) if !super::row_upkeep::old_rows_maintained(ctx, &git_root) => {
                old_phase_skipped.push(json!({
                    "checkout": crate::librarian::derived::fanout::checkout_name(&git_root),
                    "reason": super::row_upkeep::ROWS_NOT_MAINTAINED,
                }));
                false
            }
            _ => true,
        };
        old_phase_runs.push(runs);
    }
    let old_phase_targets: Vec<std::path::PathBuf> = targets
        .iter()
        .zip(&old_phase_runs)
        .filter(|(_, runs)| **runs)
        .map(|(target, _)| target.clone())
        .collect();
    // The `commits` table backs `state_at(commit=)` and the derived `update`'s provenance, so it is
    // filled for every target, whether its old phase runs or not.
    let backfill = |abs_root: &std::path::Path, errors: &mut Vec<String>| {
        let cat = ctx.catalog.lock();
        // Derive a git_root for git backfill from the abs_root path.
        if let Err(e) = backfill_commits(&cat, abs_root) {
            // F-5 fix: surface the failure instead of swallowing it. The
            // backfill populates the `commits` table that `state_at(commit=)`
            // depends on; silent failure produced the "commit not indexed"
            // error that misleads callers into running reindex over and over.
            let msg = format!("{}: {}", abs_root.display(), e);
            tracing::warn!("backfill_commits failed for {}", msg);
            errors.push(msg);
        }
    };

    for ((abs_root, runs), unopted) in targets.iter().zip(&old_phase_runs).zip(&unopted) {
        if unopted.is_some() {
            continue; // nothing is written to the old catalog for it, the commit backfill included
        }
        if !runs {
            backfill(abs_root, &mut backfill_errors);
            continue;
        }
        let (report, embed_queue) = {
            let cat = ctx.catalog.lock();
            indexer::index_repo_sync(
                &cat,
                &ctx.rules,
                abs_root,
                &ignore,
                want_embeddings,
                a.force.unwrap_or(false),
                a.reembed.unwrap_or(false),
            )?
        };

        total_added += report.added;
        total_updated += report.updated;
        total_removed += report.removed;
        total_unchanged += report.unchanged;
        if let Some(reason) = report.skipped {
            skipped_roots.push(json!({
                "root": abs_root.display().to_string(),
                "reason": reason,
            }));
        }
        if let Some(n) = report.vectorless {
            total_vectorless = Some(total_vectorless.unwrap_or(0) + n);
        }
        all_unknown_ids.extend(report.unknown_ids);
        total_reclaimed_escaping += report.reclaimed_escaping;
        // The vectors of every row the walk dropped, and of every KEPT escaping row, leave the
        // store with it. `removed_ids` is every deleted row (a vanished file, a skipped duplicate,
        // a reclaimed escaping row: `reclaimed_escaping_ids` is a subset of it). A kept escaping
        // row still has its catalog row, so it is not in `removed_ids`, and its vectors were
        // computed from bytes the read door now refuses (decision D4). On sqlite the chunk delete
        // already took them through `artifact_vec_v2_cascade_delete`; an external store has no
        // foreign keys, so it is told here. `indexer::index_repo` (the CLI) does the same for
        // `removed_ids` only; it never tells the store about `escaping_kept_ids`. A kept vanished
        // row has its chunk rows dropped the same way, so its vectors leave the store too.
        if let Some(store) = ctx.artifact_store.as_ref() {
            for id in report
                .removed_ids
                .iter()
                .chain(report.escaping_kept_ids.iter())
                .chain(report.vanished_kept_ids.iter())
            {
                if let Err(e) = store.delete(id).await {
                    vector_delete_errors.push(format!("{id}: {e}"));
                }
            }
        }
        reclaimed_escaping_ids.extend(report.reclaimed_escaping_ids);
        escaping_kept_ids.extend(report.escaping_kept_ids);
        reclaimed_escaping_paths.extend(report.reclaimed_escaping_paths);
        escaping_kept_paths.extend(report.escaping_kept_paths);
        escaping_skipped_paths.extend(report.escaping_skipped_paths);
        vanished_kept_ids.extend(report.vanished_kept_ids);
        vanished_kept_paths.extend(report.vanished_kept_paths);

        if let (Some(svc), Some(store)) = (ctx.embedding.as_ref(), ctx.artifact_store.as_ref()) {
            // project_id = the target being indexed, which IS the project. Still
            // stable and batch-uniform — every file under this target shares it, by
            // construction rather than by lookup. `Scope::Project` resolves `targets`
            // to `current_project.abs_path`, which `derive_ctx` rebuilds per call from
            // the `workspace=` pin, so a pinned reindex names the project it was
            // pinned to; every other scope iterates roots that are themselves project
            // boundaries.
            //
            // This used to look `abs_root` up in `ctx.workspace.roots` and fall back to
            // `""`, and both halves were wrong. `[[roots]]` is DEPRECATED —
            // `workspace::load` warns that roots "are no longer consulted at query
            // time" — and a project under the `[[project]]`/`[[umbrella]]` model is
            // absent from it, so the lookup returned None for every project on the
            // host that found this. `collection_for` then read the empty id as "the
            // ACTIVE project's collection", so every reindex whose target was not the
            // active project filed its vectors under the active one and reported
            // `vectorless: 0, embed_error_count: 0`. The answer was already in hand and
            // was being thrown away for a lookup in a list the project tells users to
            // delete.
            // docs/issues/2026-09-03-per-project-vector-collections-follow-the-server-cwd-not-the-workspace-param.md
            let project_id = abs_root.to_string_lossy().into_owned();

            // The queue is CHUNK-grained and `artifact.embedded_sha256` is
            // ARTIFACT-grained, so the stamp needs both halves of a per-artifact
            // tally. Stamping on the first successful chunk would rebuild the
            // trap this column exists to close, one level down: the artifact
            // would read as embedded while most of its chunks had no vector,
            // and no ordinary run would ever retry them. ~20 chunks per
            // artifact on this corpus, so that is not a corner case.
            let mut queued: std::collections::HashMap<&str, (usize, Option<&str>)> =
                std::collections::HashMap::new();
            for item in &embed_queue {
                let entry = queued
                    .entry(item.artifact_id.as_str())
                    .or_insert((0, item.file_sha256.as_deref()));
                entry.0 += 1;
            }
            let mut landed: std::collections::HashMap<&str, usize> =
                std::collections::HashMap::new();

            // Report progress to the CALLER as the loop runs. Without this a large
            // re-embed emitted nothing for many minutes, the client's idle timeout
            // aborted the call, and this loop kept going regardless — the caller paying
            // for work whose result it then discarded.
            //
            // Per-item is correct and needs no batching of its own: `report()` throttles
            // itself to 2 Hz and silently drops calls inside the window. And `progress`
            // is `None` whenever the client sent no `_meta.progressToken`, which makes
            // every call below a no-op — the required behaviour, since an unsolicited
            // notification crashed Claude Code 2.x. Never synthesize a token.
            // docs/issues/archive/2026-06-14-progress-notifications-unsolicited-token.md
            let embed_total = embed_queue.len() as u32;
            let mut embed_done: u32 = 0;

            // The DURABLE twin of the `ctx.progress` reporting below, for every
            // observer that is not this caller. `ctx.progress` is `None` unless the
            // client sent a `_meta.progressToken`, and Claude Code sends
            // `meta: None` — so on the client this project is developed against
            // that path is a no-op, and a 40-minute re-embed emits nothing anyone
            // can read. Nor is there a side effect to fall back on: `upsert` is
            // idempotent on `chunk_id`, no new `artifact_chunk` rows appear for
            // unchanged content, and the `embedded_sha256` stamp lands only after
            // this loop. `librarian::reindex_progress` documents each dead proxy
            // and the 2026-09-04 run that was called wedged from six of them.
            let pid = std::process::id();
            let started_ms = reindex_progress::now_ms();
            let progress_row = |done: u32, at: i64| ReindexProgress {
                pid,
                started_ms,
                heartbeat_ms: at,
                done,
                total: embed_total,
                scope: project_id.clone(),
            };

            {
                // Repair on the path that happens anyway: a run killed mid-loop
                // leaves a row nothing else removes, and a stale row read as
                // current is the very defect class this fix belongs to.
                let cat = ctx.catalog.lock();
                if let Err(e) = reindex_progress::prune_dead(&cat.conn) {
                    tracing::warn!("pruning dead reindex-progress rows failed: {e}");
                }
            }
            // Published BEFORE the first embed, so a run whose first item is slow
            // is still visible. Left to the throttle below, the row would be absent
            // for exactly the opening of the window an observer looks in.
            let embed_started = std::time::Instant::now();
            let mut last_published_ms = started_ms;
            publish_progress(ctx, &progress_row(0, started_ms));

            // Embedded vectors wait here and land in ONE store request per `UPSERT_BATCH`.
            //
            // How many embeds run at once is `svc.concurrency()`: 1 unless the operator set
            // `LIBRARIAN_EMBED_CONCURRENCY`, so the default is the sequential loop this replaced
            // (a local llama-server did not scale with concurrency: 17-20 ms per text
            // sequentially, 29-32 ms at 8 and 16 workers; measured again 2026-11-07, 12.2 ms at 1
            // and 16.6 ms at 8). The flush below is awaited inside this loop, so while a store
            // write runs no new embed starts: the cost is about one store write per batch, the same
            // as sequentially.
            //
            // The `bool` is `from_cache`: the vector came from the vector cache, not the embedder.
            let mut unwritten: Vec<(&indexer::EmbedQueueItem, Vec<f32>, bool)> = Vec::new();
            // `(chunk_id, input_hash)` of every chunk whose vector landed; written to the catalog
            // after the loop, in one commit.
            let mut marks: Vec<(&str, &str)> = Vec::new();
            // `reembed=true` ignores every marker: it is the escape for a marker that lies
            // (a store that lost its points, a model or backend switch).
            let reembed = a.reembed.unwrap_or(false);
            // One cache transaction per store batch holds at any concurrency: a future stages its
            // row in the poll that returns its result, and `next()` returns one result per poll,
            // so a flush in the loop body sees only the rows of results already taken.
            let queue = &embed_queue;
            let embeddings = stream::iter(0..queue.len())
                .map(|index| async move {
                    let item = &queue[index];
                    let embedded = if item.up_to_date && !reembed {
                        None
                    } else {
                        // Through the vector cache. `reembed=true` skips the cache READ, as it
                        // skips every marker: it is the escape for a row that lies. The fresh
                        // vector is still staged, so it refreshes the row (C3-R9).
                        Some(
                            svc.embed_artifact_cached(item.title.as_deref(), &item.text, !reembed)
                                .await,
                        )
                    };
                    (item, embedded)
                })
                .buffer_unordered(svc.concurrency());
            futures::pin_mut!(embeddings);
            while let Some((item, embedded)) = embeddings.next().await {
                if let Some(embedded) = embedded {
                    let CachedEmbed {
                        vector,
                        from_cache,
                        cache_failed,
                    } = embedded;
                    cache_tally.note_item(from_cache, cache_failed);
                    match vector {
                        Ok(vec) => {
                            unwritten.push((item, vec, from_cache));
                            if unwritten.len() >= UPSERT_BATCH {
                                flush_vectors(
                                    store.as_ref(),
                                    &project_id,
                                    &mut unwritten,
                                    &mut landed,
                                    &mut marks,
                                    &mut total_embedded,
                                    &mut embedded_by_artifact,
                                    &mut embed_errors,
                                )
                                .await;
                                // One cache transaction beside each store batch. Nothing in this
                                // loop returns early, so every staged row reaches this flush or
                                // the one after the loop.
                                cache_tally.note_flush(svc.flush_cache());
                            }
                        }
                        Err(e) => {
                            embed_errors.push(format!("{}: embed failed: {e}", item.chunk_id))
                        }
                    }
                } else {
                    // The chunk already has a vector embedded from exactly this input. Counted
                    // as landed so the per-artifact stamp below sees every chunk covered, and
                    // not as `embedded`, which counts only the embedder's work.
                    *landed.entry(item.artifact_id.as_str()).or_insert(0) += 1;
                    total_skipped += 1;
                }

                // Counted per item PROCESSED, not per item embedded: a run that is
                // failing every embed is still making progress through the queue, and a
                // counter that stalled on failure would report a working-but-erroring
                // run as wedged — the exact confusion this exists to remove.
                embed_done += 1;
                if let Some(p) = ctx.progress.as_ref() {
                    p.report(embed_done, Some(embed_total)).await;
                }

                // Throttled, unlike the line above: `report()` costs a channel
                // send, this costs a write transaction. One per item would be
                // ~28k of them on this repo's corpus, all competing with the
                // upserts for the same 5000 ms `busy_timeout` budget — the fix
                // causing the contention the bug file could only speculate about.
                let now = reindex_progress::now_ms();
                if reindex_progress::should_publish(last_published_ms, now) {
                    last_published_ms = now;
                    publish_progress(ctx, &progress_row(embed_done, now));
                }
            }

            // The last, partial batch.
            flush_vectors(
                store.as_ref(),
                &project_id,
                &mut unwritten,
                &mut landed,
                &mut marks,
                &mut total_embedded,
                &mut embedded_by_artifact,
                &mut embed_errors,
            )
            .await;
            cache_tally.note_flush(svc.flush_cache());
            total_embed_ms += embed_started.elapsed().as_millis() as u64;

            // Record which input each landed vector was embedded from, so the next run can skip
            // those chunks. One commit for the whole batch of rows, not one fsync per chunk.
            if !marks.is_empty() {
                let cat = ctx.catalog.lock();
                if let Err(e) = indexer::in_one_commit(&cat.conn, || {
                    crate::librarian::catalog::chunk::mark_embedded(&cat, &marks)
                }) {
                    // Not fatal: unmarked chunks are embedded again next run, which costs time
                    // and nothing else.
                    embed_errors.push(format!("embed markers not recorded: {e}"));
                }
            }
            // The loop is over, so the row's claim — "a reindex is embedding right
            // now" — has stopped being true. Cleared here rather than at the end of
            // `call` so the row's meaning is exactly the loop's extent; the stamping
            // and backfill below are fast, and a row outliving the loop would report
            // a wedge-shaped tail that does not exist.
            {
                let cat = ctx.catalog.lock();
                if let Err(e) = reindex_progress::clear(&cat.conn, pid) {
                    tracing::warn!("clearing reindex progress row failed: {e}");
                }
            }

            // Record what is now embedded. An artifact short even one chunk is
            // deliberately left unstamped, so the next ordinary run retries it:
            // re-embedding the chunks that already landed is wasted work, not
            // wrong work, because `upsert` is keyed by `chunk_id`. Under-claiming
            // costs a re-embed; over-claiming costs a permanent hole, and this
            // whole column exists because the two were confused.
            {
                let cat = ctx.catalog.lock();
                for (artifact_id, (n_queued, sha)) in &queued {
                    if landed.get(*artifact_id).copied().unwrap_or(0) != *n_queued {
                        continue;
                    }
                    // No hash means the caller never established which content
                    // these vectors represent — see `EmbedQueueItem::file_sha256`.
                    let Some(sha) = sha else { continue };
                    if let Err(e) = crate::librarian::catalog::artifact::set_embedded_sha256(
                        &cat,
                        artifact_id,
                        sha,
                    ) {
                        embed_errors.push(format!("{artifact_id}: embed stamp failed: {e}"));
                    }
                }
            }
        }

        backfill(abs_root, &mut backfill_errors);
    }

    // Re-attach augmentation shape from committed sidecars. Runs after the walk, because
    // an artifact indexed for the first time in THIS call must be eligible — the fresh-clone
    // case is exactly one where the row and its restore both land in the same reindex. A target
    // whose old phase is skipped is not repaired: its rows are not kept.
    let (augmentations_restored, augmentation_restore_errors) = {
        let cat = ctx.catalog.lock();
        restore_declared_augmentations(&cat, &old_phase_targets)
    };

    // Persist the durable half of the degraded signal. `embed_note` above is an
    // envelope field — gone the moment this call returns — so a later
    // `doc(action="find")` has no way to know the last refresh was partial.
    // Written unconditionally whenever embeddings were attempted this run
    // (including a clean 0/[] run, which is what clears a stale marker left by
    // an earlier failure) — never when `want_embeddings` is false, since a run
    // with no embedder configured has no evidence about embed health either way.
    // docs/issues/archive/2026-08-26-catalog-reindex-fails-closed-on-embedding-error.md
    if want_embeddings {
        let cat = ctx.catalog.lock();
        let embed_error_sample: Vec<&String> = embed_errors.iter().take(ERROR_SAMPLE).collect();
        crate::librarian::catalog::gc::set_meta(
            &cat.conn,
            "last_reindex_embed_error_count",
            &embed_errors.len().to_string(),
        )?;
        crate::librarian::catalog::gc::set_meta(
            &cat.conn,
            "last_reindex_embed_errors_sample",
            &serde_json::to_string(&embed_error_sample)?,
        )?;
    }

    // The derived phase (E5a): after the old phase, which it leaves exactly as it was. It runs for
    // a checkout that has opted in to the derived index, at a scope that names that one checkout,
    // with an embedder and a derived store attached; at scope `umbrella` it runs for each opted-in
    // member in turn (E5c-R4, `derived_embed` is then `{members, not_opted_in}`), and scope `all`
    // has none (its targets are the workspace roots, not checkouts); otherwise `derived_embed` is
    // absent and the output is the old phase's alone. A phase that cannot start, and an opt-in that cannot be
    // read (git cannot open the repository, or read its `HEAD` or committed `.gitignore`), are
    // reported in `derived_embed.errors`, never as a failed reindex: the old phase's writes are
    // committed by now, and its counts must reach the caller (the reason `embed_errors` collects
    // rather than propagates).
    let derived_embed = match (
        effective_scope,
        ctx.embedding.as_ref(),
        ctx.derived_vectors.as_ref(),
    ) {
        (Scope::Project | Scope::Repo, Some(svc), Some(_)) => match super::derived_checkout(ctx) {
            Ok(Some(project)) => Some(serde_json::to_value(
                super::reindex_derived::run(ctx, project, svc, a.reembed.unwrap_or(false))
                    .await
                    .unwrap_or_else(|e| {
                        super::reindex_derived::DerivedEmbedReport::did_not_run(&e)
                    }),
            )?),
            Ok(None) => None,
            Err(e) => Some(serde_json::to_value(
                super::reindex_derived::DerivedEmbedReport::did_not_run(&e),
            )?),
        },
        (Scope::Umbrella, Some(svc), Some(_)) => {
            match super::reindex_derived::run_umbrella(ctx, svc, a.reembed.unwrap_or(false)).await {
                Some(report) => Some(serde_json::to_value(report)?),
                None => None,
            }
        }
        _ => None,
    };

    let unknown_count = all_unknown_ids.len();
    const UNKNOWN_SAMPLE: usize = 20;
    let sample: Vec<&String> = all_unknown_ids.iter().take(UNKNOWN_SAMPLE).collect();

    // Fold-in, best effort: an export failure must never fail a reindex. The
    // envelope reports it so a silently-never-exporting machine is visible
    // (a committed replica that quietly stops updating is the IC-13 this
    // whole phase exists to avoid). Ruling 2: export runs once against the
    // CURRENT PROJECT's root, never once per reindex target — a shard is a
    // per-repo committed artifact, and `targets` may span several repos.
    //
    // Ruling 18 (task-6 round-3 review): gated on the DESTINATION repo's own
    // `.gitattributes` opt-in — writing `.codescout/audit/*.jsonl` into a repo
    // that has not declared `merge=union` for it turns the next branch merge
    // into a plain-text conflict instead of a clean union. A manual
    // `export=true` call (audit_log.rs) is a deliberate, individually-reviewed
    // action and stays ungated; this automatic every-reindex path is exactly
    // the one where nobody is watching each write, so it is the one that
    // needs the check.
    let audit_export = match project_root(ctx) {
        Some(root)
            if crate::librarian::catalog::audit::shard::gitattributes_declares_shard_union(
                &root,
            ) =>
        {
            match crate::librarian::catalog::audit::shard::export(&ctx.catalog.lock().conn, &root) {
                Ok(r) => json!({"exported": r.exported, "through_seq": r.through_seq}),
                Err(e) => {
                    tracing::warn!("audit shard export failed: {e}");
                    json!({"error": e.to_string()})
                }
            }
        }
        Some(_) => json!({
            "skipped": "repo has not opted in — .gitattributes lacks `.codescout/audit/*.jsonl merge=union` (Ruling 18)"
        }),
        None => json!({"skipped": "no current project"}),
    };

    // The artifacts that cost the most embeds, so a slow run can be attributed from its own response.
    // `embedded_artifacts` and `embedded` carry the full count and total beside this window, so the
    // list never reads as the whole set.
    let embedded_artifacts = embedded_by_artifact.len();
    let embedded_top: Vec<Value> = {
        const EMBEDDED_TOP: usize = 5;
        let mut ranked: Vec<(&String, &usize)> = embedded_by_artifact.iter().collect();
        ranked.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let cat = ctx.catalog.lock();
        ranked
            .into_iter()
            .take(EMBEDDED_TOP)
            .map(|(id, chunks)| {
                let path: Option<String> = cat
                    .conn
                    .query_row(
                        "SELECT abs_path FROM artifact WHERE id = ?1",
                        rusqlite::params![id],
                        |r| r.get(0),
                    )
                    .ok();
                json!({ "path": path.unwrap_or_else(|| id.clone()), "chunks": chunks })
            })
            .collect()
    };

    // Read at the END of the call: the cache file opens at the first lookup, so a failed open
    // shows only now. `Off` when no service, or a service without a cache, is attached.
    cache_tally.status = ctx
        .embedding
        .as_ref()
        .map_or(crate::librarian::vector_cache::CacheStatus::Off, |svc| {
            svc.cache_status()
        });

    let mut out = json!({
        "added": total_added,
        "updated": total_updated,
        "removed": total_removed,
        "reclaimed_escaping": total_reclaimed_escaping,
        "reclaimed_escaping_ids": reclaimed_escaping_ids,
        "reclaimed_escaping_paths": reclaimed_escaping_paths,
        "escaping_kept_ids": escaping_kept_ids,
        "escaping_kept_paths": escaping_kept_paths,
        "escaping_skipped_paths": escaping_skipped_paths,
        "vanished_kept_ids": vanished_kept_ids,
        "vanished_kept_paths": vanished_kept_paths,
        "vanished_kept_note": if vanished_kept_ids.is_empty() {
            Value::Null
        } else {
            json!("Rows whose file no longer exists but that carry an augmentation or events were \
                 KEPT (`vanished_kept_ids`, `vanished_kept_paths`), not removed. The artifact id \
                 is the hash of the path, so a move or archive made outside this catalog (for \
                 example a `git pull` that brings another host's rename) leaves the old row \
                 without a file. Each kept row is cleared of everything its file supplied \
                 (title, fields, chunk text, vectors) and is reported on every reindex while the \
                 file stays gone.")
        },
        "escaping_note": if total_reclaimed_escaping > 0
            || !escaping_kept_ids.is_empty()
            || !escaping_skipped_paths.is_empty()
        {
            json!("Some paths resolve OUTSIDE their repository through a symbolic link (or into a \
                 protected location), so the librarian does not read them: nothing of the file \
                 behind the link is catalogued, chunked or embedded (`escaping_skipped_paths`). \
                 Their rows without an augmentation or events were reclaimed \
                 (`reclaimed_escaping`); rows that carry either were KEPT (`escaping_kept_ids`) \
                 with everything read from the file cleared (title, fields, chunk text, vectors), \
                 and are reported on every reindex while the link stands. Removing or \
                 re-pointing the link makes the file vanish from that path, and the next \
                 reindex then keeps the row as a vanished row (`vanished_kept_ids`) with its \
                 augmentation and events. Text an embedder already received before this was \
                 fixed cannot be recalled.")
        } else {
            Value::Null
        },
        "unchanged": total_unchanged,
        "embedded": total_embedded,
        "embed_skipped_chunks": total_skipped,
        // Always present: `off` when no cache is attached. `embedded` above counts only what the
        // embedder made; a vector the cache supplied is a hit here (C3-R14).
        "embed_cache": cache_tally.to_json(),
        "embed_ms": total_embed_ms,
        "embedded_artifacts": embedded_artifacts,
        "embedded_top": embedded_top,
        "skipped_roots": skipped_roots,
        "vectorless": total_vectorless,
        "vectorless_note": match total_vectorless {
            None if want_embeddings && !old_phase_skipped.is_empty() => {
                "not measured -- the old phase of the target(s) in `old_phase_skipped` did not run"
                    .to_string()
            }
            None => "not measured -- embeddings are disabled for this run".to_string(),
            Some(0) => "every indexed artifact has a vector".to_string(),
            Some(n) => format!(
                "{n} artifact(s) under the indexed root(s) have NO searchable \
                 representation, and no reindex of ANY kind will give them one -- \
                 including reembed=true, which requeues existing chunk rows while \
                 these artifacts have none, so it walks the whole corpus and changes \
                 nothing. Their content is stamped as seen while unembedded, which is \
                 an ABSORBING state. Escape it from a shell: `codescout \
                 backfill-chunks` (a CLI, not an MCP action, because it holds the \
                 catalog lock for the run). It is scoped to --project by default; pass \
                 --all for every artifact in the catalog. \
                 docs/issues/archive/2026-09-02-indexer-stamps-content-seen-before-it-embeds.md"
            ),
        },
        "embeddings_enabled": want_embeddings,
        "orphans_removed": orphan_removed,
        // Reported even when zero, and distinguishable from "nothing needed restoring" by
        // the note below. The bug this closes was invisible precisely because a reindex
        // that repaired nothing looked identical to one with nothing to repair.
        "augmentations_restored": augmentations_restored,
        "augmentation_restore_error_count": augmentation_restore_errors.len(),
        "augmentation_restore_errors": augmentation_restore_errors.iter().take(20).collect::<Vec<_>>(),
        "unknown_count": unknown_count,
        "unknown_sample": sample,
        "backfill_error_count": backfill_errors.len(),
        "backfill_errors": backfill_errors,
        "embed_error_count": embed_errors.len(),
        // Capped at the same 20 as `unknown_sample`, and for the same reason: one
        // entry per queued artifact could be thousands. The COUNT is exact.
        "embed_errors": embed_errors.iter().take(ERROR_SAMPLE).collect::<Vec<_>>(),
        "vector_delete_error_count": vector_delete_errors.len(),
        // Capped at 20 like `embed_errors`; the COUNT is exact.
        "vector_delete_errors": vector_delete_errors.iter().take(20).collect::<Vec<_>>(),
        "vector_delete_note": if vector_delete_errors.is_empty() {
            Value::Null
        } else {
            json!(format!(
                "{} external-store vector delete(s) FAILED. The catalog row of each is already \
                 gone and nothing will retry, so those vectors are ORPHANED in the external \
                 store (answered by KNN, unresolvable at hydration) until removed by hand. \
                 The ids are in `vector_delete_errors`.",
                vector_delete_errors.len()
            ))
        },
        // Name the ambiguous case out loud rather than leaving the caller to
        // infer it from a bare `unchanged: N`.
        // A partial embed is the case worth naming first: the catalog IS refreshed
        // (classification runs before embedding and commits independently), so
        // artifact discovery works — but the un-vectored artifacts are invisible to
        // semantic search, and nothing marks them for retry.
        "embed_note": if !embed_errors.is_empty() {
            format!(
                "DEGRADED: {total_embedded} embedded, {} failed. The catalog is \
                 refreshed and `doc(action=\"find\")` is accurate, but the failed \
                 artifacts have no vector, so semantic search will not surface them. \
                 Re-run reindex once the embedder is healthy.",
                embed_errors.len()
            )
        } else if want_embeddings
            && total_embedded == 0
            && total_unchanged > 0
            && cache_tally.hits == 0
        {
            format!(
                "0 embedded, {total_unchanged} unchanged — nothing needed a new vector. \
                 If you meant to backfill (embeddings newly enabled, or model/backend \
                 changed), pass reembed=true."
            )
        } else if cache_tally.hits > 0 {
            format!(
                "{total_embedded} embedded, {} reused from the vector cache",
                cache_tally.hits
            )
        } else {
            format!("{total_embedded} embedded")
        },
        "unknown_sample_note": if unknown_count > UNKNOWN_SAMPLE {
            format!("showing first {UNKNOWN_SAMPLE} of {unknown_count}; run CLI reindex for full list")
        } else {
            "complete".to_string()
        },
        "audit_export": audit_export,
        "scope": match effective_scope {
            Scope::Project => "project",
            Scope::Repo => "repo",
            Scope::Umbrella => "umbrella",
            Scope::All => "all",
        },
        "targets": targets.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
    });
    if let Some(report) = derived_embed {
        out["derived_embed"] = report;
    }
    if !old_phase_skipped.is_empty() {
        out["old_phase_skipped"] = json!(old_phase_skipped);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::Catalog;
    use crate::librarian::classify::load_rules;
    use crate::librarian::tools::TestToolContextBuilder;
    use crate::librarian::workspace::Root;
    use std::sync::Arc;
    use tempfile::TempDir;

    fn mk_ctx(tmp_root: std::path::PathBuf, rules_toml: &str) -> ToolContext {
        let rules = load_rules(rules_toml).unwrap();
        TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: tmp_root,
            })
            .with_rules(rules)
            .build()
    }

    /// The response envelope must be able to express "embedded nothing".
    ///
    /// Before these fields existed, `unchanged: N` rendered identically whether
    /// N files legitimately needed no work or N files were skipped by mistake —
    /// which is how the `reembed` no-op stayed invisible through two apparently
    /// clean reindexes (docs/issues/archive/2026-07-25-reindex-reembed-noop-without-force.md).
    ///
    /// Covers the no-embedder branch only. Asserting a NON-zero `embedded`
    /// needs a mock `EmbeddingService` + artifact store, and
    /// `TestToolContextBuilder` has no `with_embedding` setter today; the
    /// populated path is covered at the layer below by
    /// `indexer::tests::index_repo_sync_force_embed_alone_requeues_without_force_rewalk`,
    /// which asserts on the embed QUEUE rather than the envelope.
    #[tokio::test]
    async fn envelope_reports_embedding_state() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        std::fs::write(root.join("docs/specs/a.md"), "# a\nbody\n").unwrap();

        let ctx = mk_ctx(
            root.to_path_buf(),
            "[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n",
        );

        let v = call(&ctx, json!({})).await.unwrap();
        assert_eq!(v["added"].as_u64().unwrap(), 1);
        assert!(
            !v["embeddings_enabled"].as_bool().unwrap(),
            "no embedder configured in the test context"
        );
        assert_eq!(v["embedded"].as_u64().unwrap(), 0);
        assert_eq!(
            v["embed_cache"],
            json!({"status": "off", "hits": 0, "stored": 0, "errors": 0}),
            "the field is always present, and `off` when no cache is attached: {v}"
        );
        assert_eq!(
            v["embed_note"].as_str().unwrap(),
            "0 embedded",
            "with embeddings disabled the note must not suggest reembed=true — \
             passing it would change nothing"
        );

        // Second pass: nothing changed, so the row is `unchanged`. The note must
        // still not nag about reembed, because no embedder is configured.
        let v2 = call(&ctx, json!({})).await.unwrap();
        assert_eq!(v2["unchanged"].as_u64().unwrap(), 1);
        assert_eq!(v2["embedded"].as_u64().unwrap(), 0);
        assert_eq!(v2["embed_note"].as_str().unwrap(), "0 embedded");
    }

    /// A failing embedder must not stop the walk — the loop-abort fix.
    ///
    /// TWO roots, so the default `scope="all"` yields two targets. Before the fix the
    /// bare `?` on the embed call escaped `for abs_root in &targets`, so the second
    /// target was never walked at all: its artifacts simply absent from the catalog,
    /// while the caller held a transport error with no way to tell which half had
    /// run. The reported issue diagnosed this as "fails before refreshing the
    /// catalog", which is the opposite of true — `index_repo_sync` commits first —
    /// so the assertions below pin the real contract: catalog work completes for
    /// EVERY target, and the embedding failure is reported rather than fatal.
    ///
    /// `docs/issues/archive/2026-08-26-catalog-reindex-fails-closed-on-embedding-error.md`
    #[tokio::test]
    async fn an_embed_failure_still_walks_every_target_and_reports_it() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;

        struct FailingEmbedder;
        #[async_trait::async_trait]
        impl codescout_embed::Embedder for FailingEmbedder {
            fn dimensions(&self) -> usize {
                4
            }
            async fn embed(&self, _texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
                anyhow::bail!("connection refused")
            }
        }

        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("one/docs/specs")).unwrap();
        std::fs::create_dir_all(root.join("two/docs/specs")).unwrap();
        std::fs::write(root.join("one/docs/specs/a.md"), "# A\nbody\n").unwrap();
        std::fs::write(root.join("two/docs/specs/b.md"), "# B\nbody\n").unwrap();

        let rules =
            load_rules("[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n").unwrap();
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "one".into(),
                path: root.join("one"),
            })
            .with_root(Root {
                name: "two".into(),
                path: root.join("two"),
            })
            .with_rules(rules)
            .with_embedding(std::sync::Arc::new(
                crate::librarian::embedding::EmbeddingService::new(std::sync::Arc::new(
                    FailingEmbedder,
                )),
            ))
            .with_artifact_store(std::sync::Arc::new(InMemoryArtifactStore::default()))
            .build();

        let v = call(&ctx, json!({})).await.expect(
            "an embedder outage must not fail the whole reindex — the catalog half \
             succeeds and must be reported",
        );

        assert_eq!(
            v["targets"].as_array().unwrap().len(),
            2,
            "test setup: both roots must resolve as targets, or this proves nothing \
             about the loop the `?` used to escape"
        );
        assert_eq!(
            v["added"].as_u64().unwrap(),
            2,
            "BOTH targets' artifacts must be classified into the catalog — the second \
             is the one the abort used to skip entirely"
        );
        assert_eq!(
            v["embedded"].as_u64().unwrap(),
            0,
            "nothing embeds against a dead embedder"
        );
        assert_eq!(
            v["embed_error_count"].as_u64().unwrap(),
            2,
            "every failure is counted, not just the first"
        );
        let note = v["embed_note"].as_str().unwrap();
        assert!(
            note.contains("DEGRADED"),
            "a partial embed must announce itself, not read as an ordinary success: {note}"
        );
        assert_eq!(
            v["backfill_error_count"].as_u64().unwrap(),
            0,
            "backfill_commits sits AFTER the embed block and the `?` used to skip it, \
             so it must now run for every target"
        );
    }

    /// A reindex must file its vectors under the TARGET it indexed, not under
    /// whatever the workspace registry happens to contain.
    ///
    /// Regression for
    /// `docs/issues/2026-09-03-per-project-vector-collections-follow-the-server-cwd-not-the-workspace-param.md`.
    /// The old code looked `abs_root` up in `ctx.workspace.roots` and fell back to
    /// `""`; under the `[[project]]`/`[[umbrella]]` model a project is absent from that
    /// list, so the lookup missed and the empty id meant "the ACTIVE project's
    /// collection" downstream. Vectors for any non-active target were filed under the
    /// active project.
    ///
    /// THE SETUP IS THE TEST. No root containing the target is registered — that is
    /// precisely the live condition, not an artificial one — so a derivation that
    /// consults the registry can only produce `""` here.
    ///
    /// And the assertion is on the project_id, deliberately, because every
    /// count-shaped assertion PASSED while the defect was live: the misfiling reindex
    /// reported `embedded: 1` and `embed_error_count: 0`. Asserting "a vector was
    /// written" cannot fail on this; only asserting WHERE can.
    #[tokio::test]
    async fn embedded_vectors_are_filed_under_the_target_not_the_workspace_registry() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;

        struct OkEmbedder;
        #[async_trait::async_trait]
        impl codescout_embed::Embedder for OkEmbedder {
            fn dimensions(&self) -> usize {
                4
            }
            async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
                Ok(texts.iter().map(|_| vec![1.0, 0.0, 0.0, 0.0]).collect())
            }
        }

        let tmp = TempDir::new().unwrap();
        let proj = tmp.path().join("proj");
        std::fs::create_dir_all(proj.join("docs/specs")).unwrap();
        std::fs::write(proj.join("docs/specs/a.md"), "# A\nbody\n").unwrap();

        let rules =
            load_rules("[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n").unwrap();
        let store = std::sync::Arc::new(InMemoryArtifactStore::default());
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_rules(rules)
            .with_current_project(std::sync::Arc::new(
                crate::librarian::current_project::CurrentProject {
                    abs_path: proj.clone(),
                    git_root: proj.clone(),
                    main_root: None,
                    umbrella: None,
                },
            ))
            .with_embedding(std::sync::Arc::new(
                crate::librarian::embedding::EmbeddingService::new(std::sync::Arc::new(OkEmbedder)),
            ))
            .with_artifact_store(store.clone())
            .build();

        let v = call(&ctx, json!({"scope": "project"})).await.unwrap();

        assert_eq!(
            v["embedded"].as_u64().unwrap(),
            1,
            "test setup: exactly one artifact must reach the embed path, or the \
             project_id assertion below is vacuous"
        );
        assert_eq!(
            store.project_ids(),
            vec![proj.to_string_lossy().into_owned()],
            "vectors must be filed under the indexed project's own path. An empty id \
             here is the original defect: it routed the write to the ACTIVE project's \
             collection while reporting success."
        );
    }
    /// `librarian(reindex)` must drop the external-store vectors of a row whose file vanished.
    ///
    /// `index_repo_sync` drops the catalog row and reports its id in `IndexReport.removed_ids`;
    /// only an async caller can tell the vector store, because its `delete` is async. The CLI
    /// path (`indexer::index_repo`) does. This tool read `reclaimed_escaping_ids` and
    /// `escaping_kept_ids` but never `removed_ids`, so on a Qdrant-backed install the points of
    /// every vanished file stayed behind: answered by KNN, unresolvable at hydration. sqlite-vec
    /// hides it (the `artifact_chunk` cascade takes them), which is why the in-memory store, with
    /// no foreign keys, is the right fixture.
    /// `docs/issues/archive/2026-10-18-librarian-reindex-drops-a-vanished-rows-catalog-entry-but-never-its-external-store-vectors.md`
    ///
    /// Asserts the SURVIVORS keep their vectors too: a sweep that deleted every id, or selected
    /// rows by path prefix, would pass a vanished-file-only assertion.
    #[tokio::test]
    async fn a_vanished_file_has_its_vectors_dropped_from_the_external_store() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;

        struct OkEmbedder;
        #[async_trait::async_trait]
        impl codescout_embed::Embedder for OkEmbedder {
            fn dimensions(&self) -> usize {
                4
            }
            async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
                Ok(texts.iter().map(|_| vec![1.0, 0.0, 0.0, 0.0]).collect())
            }
        }

        let tmp = TempDir::new().unwrap();
        let proj = std::fs::canonicalize(tmp.path()).unwrap().join("proj");
        std::fs::create_dir_all(proj.join("docs/specs")).unwrap();
        std::fs::write(proj.join("docs/specs/keep.md"), "# Keep\nbody\n").unwrap();
        std::fs::write(proj.join("docs/specs/gone.md"), "# Gone\nbody\n").unwrap();
        // Shares a path prefix with `gone.md`: it catches a fix that selects the rows to delete by
        // path prefix. (An id prefix cannot collide: ids are fixed-length sha256 hex.)
        std::fs::write(proj.join("docs/specs/gone-not.md"), "# Gone not\nbody\n").unwrap();

        let rules =
            load_rules("[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n").unwrap();
        let store = std::sync::Arc::new(InMemoryArtifactStore::default());
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_rules(rules)
            .with_current_project(std::sync::Arc::new(
                crate::librarian::current_project::CurrentProject {
                    abs_path: proj.clone(),
                    git_root: proj.clone(),
                    main_root: None,
                    umbrella: None,
                },
            ))
            .with_embedding(std::sync::Arc::new(
                crate::librarian::embedding::EmbeddingService::new(std::sync::Arc::new(OkEmbedder)),
            ))
            .with_artifact_store(store.clone())
            .build();

        let id_of = |name: &str| {
            crate::librarian::ids::artifact_id_from_abs(&proj.join("docs/specs").join(name))
        };
        let (keep, gone, gone_not) = (id_of("keep.md"), id_of("gone.md"), id_of("gone-not.md"));

        call(&ctx, json!({"scope": "project"})).await.unwrap();
        assert!(
            store.chunks_under(&gone) > 0
                && store.chunks_under(&keep) > 0
                && store.chunks_under(&gone_not) > 0,
            "precondition: all three files have vectors in the store, or the assertions below \
             are vacuous"
        );

        std::fs::remove_file(proj.join("docs/specs/gone.md")).unwrap();
        let v = call(&ctx, json!({"scope": "project"})).await.unwrap();

        assert_eq!(
            v["removed"].as_u64().unwrap(),
            1,
            "test setup: exactly the vanished file's row is dropped"
        );
        assert_eq!(
            store.chunks_under(&gone),
            0,
            "vectors survived their artifact -- returned by KNN, unresolvable at hydration"
        );
        assert!(
            store.chunks_under(&keep) > 0,
            "a surviving file lost its vectors"
        );
        assert!(
            store.chunks_under(&gone_not) > 0,
            "a file sharing the vanished file's name prefix lost its vectors"
        );
    }
    /// An external store whose `delete` FAILS for chosen artifact ids and otherwise behaves as
    /// the in-memory store. A real Qdrant outage is transient and per call, which a store that
    /// always fails cannot model: the point is that ids AFTER the failing one are still told.
    struct FlakyDeleteStore {
        inner: Arc<crate::librarian::artifact_store::test_support::InMemoryArtifactStore>,
        failing: std::collections::HashSet<String>,
    }

    #[async_trait::async_trait]
    impl crate::librarian::artifact_store::ArtifactVectorStore for FlakyDeleteStore {
        async fn upsert(
            &self,
            project_id: &str,
            chunk_id: &str,
            artifact_id: &str,
            vector: &[f32],
        ) -> Result<()> {
            self.inner
                .upsert(project_id, chunk_id, artifact_id, vector)
                .await
        }

        async fn delete(&self, artifact_id: &str) -> Result<()> {
            if self.failing.contains(artifact_id) {
                anyhow::bail!("qdrant unavailable");
            }
            self.inner.delete(artifact_id).await
        }

        async fn refile(&self, old_artifact_id: &str, new_artifact_id: &str) -> Result<u64> {
            self.inner.refile(old_artifact_id, new_artifact_id).await
        }

        async fn knn(
            &self,
            project_id: Option<&str>,
            query: &[f32],
            k: usize,
        ) -> Result<Vec<(String, f32)>> {
            self.inner.knn(project_id, query, k).await
        }
    }

    /// A context with no current project (so `call` reindexes every root) that embeds into
    /// `store`. Rule: every `docs/specs/*.md` is a spec.
    fn external_store_ctx(
        roots: &[(&str, &std::path::Path)],
        store: Arc<dyn crate::librarian::artifact_store::ArtifactVectorStore>,
    ) -> ToolContext {
        struct UnitEmbedder;
        #[async_trait::async_trait]
        impl codescout_embed::Embedder for UnitEmbedder {
            fn dimensions(&self) -> usize {
                4
            }
            async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
                Ok(texts.iter().map(|_| vec![1.0, 0.0, 0.0, 0.0]).collect())
            }
        }
        external_store_ctx_with(
            roots,
            store,
            crate::librarian::embedding::EmbeddingService::new(Arc::new(UnitEmbedder)),
        )
    }

    /// [`external_store_ctx`] with the embedding service the test chooses (a counting embedder,
    /// a vector cache).
    fn external_store_ctx_with(
        roots: &[(&str, &std::path::Path)],
        store: Arc<dyn crate::librarian::artifact_store::ArtifactVectorStore>,
        svc: crate::librarian::embedding::EmbeddingService,
    ) -> ToolContext {
        let rules =
            load_rules("[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n").unwrap();
        let mut b = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap());
        for (name, path) in roots {
            b = b.with_root(Root {
                name: (*name).into(),
                path: path.to_path_buf(),
            });
        }
        b.with_rules(rules)
            .with_embedding(Arc::new(svc))
            .with_artifact_store(store)
            .build()
    }

    /// A failed external-store delete must not abort the reindex.
    ///
    /// By the time the store is told, `index_repo_sync` has already COMMITTED the row's removal,
    /// so nothing remains to trigger a retry. A bare `?` on the delete therefore stranded the
    /// vectors of every id after the failing one, lost the counts, and skipped every later
    /// target and the embed phase, with the caller seeing only an error. The failures are
    /// collected and reported, the way `embed_errors` are
    /// (`docs/issues/archive/2026-08-26-catalog-reindex-fails-closed-on-embedding-error.md`).
    ///
    /// Two targets, and the failing ids are the first and third of three vanished files in the
    /// first target: the id between them, and the vanished file of the SECOND target, must still
    /// be deleted. The failing ids' vectors must still be there, or the injection did nothing.
    #[tokio::test]
    async fn a_failed_vector_delete_is_reported_and_does_not_abort_the_reindex() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;

        let tmp = TempDir::new().unwrap();
        let base = std::fs::canonicalize(tmp.path()).unwrap();
        let (one, two) = (base.join("one"), base.join("two"));
        for (root, files) in [
            (&one, &["gone1.md", "gone2.md", "gone3.md", "keep.md"][..]),
            (&two, &["gone.md", "keep.md"][..]),
        ] {
            std::fs::create_dir_all(root.join("docs/specs")).unwrap();
            for f in files {
                std::fs::write(root.join("docs/specs").join(f), format!("# {f}\nbody\n")).unwrap();
            }
        }
        let id_of = |root: &std::path::Path, name: &str| {
            crate::librarian::ids::artifact_id_from_abs(&root.join("docs/specs").join(name))
        };
        let (fail1, ok2, fail3) = (
            id_of(&one, "gone1.md"),
            id_of(&one, "gone2.md"),
            id_of(&one, "gone3.md"),
        );
        let (two_gone, one_keep, two_keep) = (
            id_of(&two, "gone.md"),
            id_of(&one, "keep.md"),
            id_of(&two, "keep.md"),
        );

        let inner = Arc::new(InMemoryArtifactStore::default());
        let store = Arc::new(FlakyDeleteStore {
            inner: inner.clone(),
            failing: [fail1.clone(), fail3.clone()].into_iter().collect(),
        });
        let ctx = external_store_ctx(&[("one", &one), ("two", &two)], store);

        let first = call(&ctx, json!({})).await.unwrap();
        assert_eq!(
            first["vector_delete_error_count"].as_u64().unwrap(),
            0,
            "a run that deletes nothing reports no failures"
        );
        assert!(
            first["vector_delete_note"].is_null(),
            "no failures, no note: {}",
            first["vector_delete_note"]
        );
        for id in [&fail1, &ok2, &fail3, &two_gone, &one_keep, &two_keep] {
            assert!(
                inner.chunks_under(id) > 0,
                "precondition: every file has vectors in the store, or the assertions below are \
                 vacuous"
            );
        }

        for (root, name) in [
            (&one, "gone1.md"),
            (&one, "gone2.md"),
            (&one, "gone3.md"),
            (&two, "gone.md"),
        ] {
            std::fs::remove_file(root.join("docs/specs").join(name)).unwrap();
        }
        let v = call(&ctx, json!({})).await.expect(
            "a failed vector delete must not fail the whole reindex: the catalog rows are \
             already gone and the counts must reach the caller",
        );

        assert_eq!(
            v["removed"].as_u64().unwrap(),
            4,
            "the rows of BOTH targets are dropped; the second target is the one an abort skips"
        );
        assert_eq!(v["vector_delete_error_count"].as_u64().unwrap(), 2);
        let mut reported: Vec<String> = v["vector_delete_errors"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                let e = e.as_str().unwrap();
                assert!(
                    e.ends_with(": qdrant unavailable"),
                    "an entry names its cause: {e}"
                );
                e.split(": ").next().unwrap().to_string()
            })
            .collect();
        reported.sort();
        let mut expected = vec![fail1.clone(), fail3.clone()];
        expected.sort();
        assert_eq!(reported, expected, "exactly the failing ids are reported");
        let note = v["vector_delete_note"].as_str().unwrap();
        assert!(
            note.contains("ORPHANED") && note.contains("nothing will retry"),
            "the note names the consequence: {note}"
        );

        assert_eq!(
            inner.chunks_under(&ok2),
            0,
            "an id AFTER a failed delete was never told: the loop stopped at the first error"
        );
        assert_eq!(
            inner.chunks_under(&two_gone),
            0,
            "the second target's vanished file kept its vectors"
        );
        assert!(
            inner.chunks_under(&fail1) > 0 && inner.chunks_under(&fail3) > 0,
            "test setup: the injected failures must leave their vectors behind"
        );
        assert!(
            inner.chunks_under(&one_keep) > 0 && inner.chunks_under(&two_keep) > 0,
            "a surviving file lost its vectors"
        );
    }

    /// A store that records HOW it was written to: single `upsert` calls, `upsert_many` calls and
    /// their sizes, and every chunk that landed. With `bad_artifact` set it refuses any request
    /// that contains that artifact, whole, as Qdrant refuses a request holding one bad point.
    struct RecordingStore {
        inner: Arc<crate::librarian::artifact_store::test_support::InMemoryArtifactStore>,
        single_calls: std::sync::atomic::AtomicUsize,
        batch_sizes: parking_lot::Mutex<Vec<usize>>,
        landed: parking_lot::Mutex<Vec<(String, String)>>,
        bad_artifact: Option<String>,
    }

    impl RecordingStore {
        fn new(bad_artifact: Option<String>) -> Arc<Self> {
            Arc::new(Self {
                inner: Arc::new(Default::default()),
                single_calls: Default::default(),
                batch_sizes: Default::default(),
                landed: Default::default(),
                bad_artifact,
            })
        }
    }

    #[async_trait::async_trait]
    impl crate::librarian::artifact_store::ArtifactVectorStore for RecordingStore {
        async fn upsert(
            &self,
            project_id: &str,
            chunk_id: &str,
            artifact_id: &str,
            vector: &[f32],
        ) -> Result<()> {
            self.single_calls
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if self.bad_artifact.as_deref() == Some(artifact_id) {
                anyhow::bail!("point refused");
            }
            self.landed
                .lock()
                .push((chunk_id.to_string(), artifact_id.to_string()));
            self.inner
                .upsert(project_id, chunk_id, artifact_id, vector)
                .await
        }

        async fn upsert_many(
            &self,
            project_id: &str,
            items: &[crate::librarian::artifact_store::ChunkVector<'_>],
        ) -> Result<()> {
            self.batch_sizes.lock().push(items.len());
            if items
                .iter()
                .any(|i| self.bad_artifact.as_deref() == Some(i.artifact_id))
            {
                anyhow::bail!("request refused: it holds a bad point");
            }
            for i in items {
                self.landed
                    .lock()
                    .push((i.chunk_id.to_string(), i.artifact_id.to_string()));
                self.inner
                    .upsert(project_id, i.chunk_id, i.artifact_id, i.vector)
                    .await?;
            }
            Ok(())
        }

        async fn delete(&self, artifact_id: &str) -> Result<()> {
            self.inner.delete(artifact_id).await
        }

        async fn refile(&self, old_artifact_id: &str, new_artifact_id: &str) -> Result<u64> {
            self.inner.refile(old_artifact_id, new_artifact_id).await
        }

        async fn knn(
            &self,
            project_id: Option<&str>,
            query: &[f32],
            k: usize,
        ) -> Result<Vec<(String, f32)>> {
            self.inner.knn(project_id, query, k).await
        }
    }

    fn write_specs(root: &std::path::Path, names: &[String]) {
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        for n in names {
            std::fs::write(
                root.join("docs/specs").join(n),
                format!("# {n}\nbody of {n}\n"),
            )
            .unwrap();
        }
    }

    /// A reindex that embeds more chunks than one batch holds must write them in batches, not
    /// one request per chunk: each single durable write costs a sync (24.7 ms per point against
    /// 0.66 ms in a batch of 64, measured on this host's Qdrant), which was over half of the
    /// ~34 ms the logged reindexes spent per chunk. The last, partial batch must still be
    /// written, and every chunk must land exactly once.
    #[tokio::test]
    async fn a_reindex_writes_vectors_in_batches_not_one_request_per_chunk() {
        let tmp = TempDir::new().unwrap();
        let proj = std::fs::canonicalize(tmp.path()).unwrap().join("proj");
        let names: Vec<String> = (0..70).map(|i| format!("spec-{i:02}.md")).collect();
        write_specs(&proj, &names);

        let store = RecordingStore::new(None);
        let ctx = external_store_ctx(&[("proj", &proj)], store.clone());
        let v = call(&ctx, json!({})).await.unwrap();

        let embedded = v["embedded"].as_u64().unwrap() as usize;
        assert!(
            embedded >= 65,
            "fixture must exceed one batch, got {embedded}"
        );
        assert_eq!(v["embed_error_count"].as_u64().unwrap(), 0);
        let sizes = store.batch_sizes.lock().clone();
        assert_eq!(
            sizes.iter().sum::<usize>(),
            embedded,
            "every chunk is in a batch"
        );
        assert_eq!(sizes[0], 64, "a full batch is written when it fills");
        assert_eq!(
            *sizes.last().unwrap(),
            embedded % 64,
            "and the remainder is flushed"
        );
        assert_eq!(
            store.single_calls.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "no per-chunk request when every batch lands"
        );
        let mut ids: Vec<String> = store.landed.lock().iter().map(|(c, _)| c.clone()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), embedded, "each chunk landed exactly once");
    }

    /// A batch the store refuses says only that SOME point did not land. The run must then retry
    /// the chunks one by one, so exactly the bad one is reported and its artifact left unstamped,
    /// while the good ones still land. Reporting the whole batch would turn one bad vector into
    /// dozens of false failures and re-embed all of them on the next run.
    #[tokio::test]
    async fn a_refused_batch_is_retried_singly_and_only_the_bad_chunk_is_reported() {
        let tmp = TempDir::new().unwrap();
        let proj = std::fs::canonicalize(tmp.path()).unwrap().join("proj");
        let names: Vec<String> = ["a.md", "b.md", "bad.md", "c.md", "d.md"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        write_specs(&proj, &names);
        let bad_id = crate::librarian::ids::artifact_id_from_abs(&proj.join("docs/specs/bad.md"));

        let store = RecordingStore::new(Some(bad_id.clone()));
        let ctx = external_store_ctx(&[("proj", &proj)], store.clone());
        let v = call(&ctx, json!({})).await.unwrap();

        assert_eq!(
            v["embed_error_count"].as_u64().unwrap(),
            1,
            "only the bad chunk: {v}"
        );
        assert!(
            v["embed_errors"][0]
                .as_str()
                .unwrap()
                .contains("upsert failed"),
            "{v}"
        );
        assert_eq!(
            v["embedded"].as_u64().unwrap(),
            4,
            "the other four still landed"
        );
        assert_eq!(
            store.batch_sizes.lock().clone(),
            vec![5],
            "one refused batch of five"
        );
        assert_eq!(
            store.single_calls.load(std::sync::atomic::Ordering::SeqCst),
            5,
            "then each chunk was asked singly"
        );
        assert!(
            store.landed.lock().iter().all(|(_, a)| a != &bad_id),
            "the bad artifact's vector must not be in the store"
        );
    }

    /// A ledger body for `docs/specs/`: an H1, then one `## <token> — <title>` section per entry,
    /// each with `paragraphs` paragraphs of about 1,500 characters. Two of them overflow the
    /// 2,048-character chunk budget, so the entry spans two chunks and its second chunk does not
    /// open with a heading, which is the chunk that carries the entry title in its embed input.
    fn ledger_text(entries: &[(&str, &str, usize)]) -> String {
        let mut s = String::from("# Ledger\n\nintro\n\n");
        for (token, title, paragraphs) in entries {
            s.push_str(&format!("## {token} — {title}\n\n"));
            for k in 0..*paragraphs {
                let unit = format!("{token}-{k} ");
                s.push_str(&unit.repeat(1500 / unit.len()));
                s.push_str("\n\n");
            }
        }
        s
    }

    fn marked_chunks(ctx: &ToolContext) -> i64 {
        ctx.catalog
            .lock()
            .conn
            .query_row(
                "SELECT COUNT(*) FROM artifact_chunk WHERE embedded_input_hash IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap()
    }

    /// A slow reindex must say what it spent its time on. `embedded: 3042` named no artifact and no
    /// duration, so a 46 s run (2026-11-07) could not be attributed from its own response: the 40
    /// artifacts touched in its window held 543 chunks, not 3042, and nothing recorded where the
    /// rest came from. The response now carries the embedding phase's wall time and the artifacts
    /// that cost the most embeds.
    #[tokio::test]
    async fn a_reindex_names_the_artifacts_that_cost_its_embeds() {
        let tmp = TempDir::new().unwrap();
        let proj = std::fs::canonicalize(tmp.path()).unwrap().join("proj");
        let big = proj.join("docs/specs/big.md");
        let small = proj.join("docs/specs/small.md");
        std::fs::create_dir_all(big.parent().unwrap()).unwrap();
        let entries = [
            ("W-1", "alpha", 1),
            ("W-2", "beta", 1),
            ("W-3", "gamma", 1),
            ("W-4", "delta", 1),
        ];
        std::fs::write(&big, ledger_text(&entries)).unwrap();
        std::fs::write(&small, ledger_text(&[("S-1", "one", 1)])).unwrap();

        let store = RecordingStore::new(None);
        let ctx = external_store_ctx(&[("proj", &proj)], store.clone());
        let first = call(&ctx, json!({})).await.unwrap();

        let top = first["embedded_top"]
            .as_array()
            .unwrap_or_else(|| panic!("the response must name its costliest artifacts: {first}"));
        assert_eq!(top.len(), 2, "both artifacts were embedded: {first}");
        assert!(
            top[0]["path"]
                .as_str()
                .unwrap()
                .ends_with("docs/specs/big.md"),
            "the costliest artifact comes first: {first}"
        );
        let big_chunks = top[0]["chunks"].as_u64().unwrap();
        let small_chunks = top[1]["chunks"].as_u64().unwrap();
        assert!(big_chunks > small_chunks, "{first}");
        assert_eq!(
            big_chunks + small_chunks,
            first["embedded"].as_u64().unwrap(),
            "the named artifacts account for every embed: {first}"
        );
        assert_eq!(first["embedded_artifacts"].as_u64().unwrap(), 2, "{first}");
        assert!(
            first["embed_ms"].is_u64(),
            "the embedding phase's wall time is reported: {first}"
        );

        // Nothing changed, so nothing was embedded and no artifact is named.
        let again = call(&ctx, json!({})).await.unwrap();
        assert_eq!(again["embedded_top"].as_array().map(Vec::len), Some(0));
        assert_eq!(again["embedded_artifacts"].as_u64(), Some(0));
    }

    /// Appending one entry to a ledger must embed that entry and nothing else. Before the
    /// per-chunk marker, `embedded_sha256` was per artifact, so one appended entry re-embedded
    /// every chunk of the file (499 for the largest tracker, about 8 s of embedder time).
    ///
    /// The third run is the other half: an artifact whose chunks were mostly SKIPPED must still
    /// get its stamp, or it would be queued, and re-walked, on every run for ever.
    #[tokio::test]
    async fn appending_an_entry_embeds_only_the_chunk_that_is_new() {
        let tmp = TempDir::new().unwrap();
        let proj = std::fs::canonicalize(tmp.path()).unwrap().join("proj");
        let path = proj.join("docs/specs/ledger.md");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut entries = vec![
            ("W-1", "alpha", 1),
            ("W-2", "beta", 1),
            ("W-3", "gamma", 1),
            ("W-4", "delta", 1),
        ];
        std::fs::write(&path, ledger_text(&entries)).unwrap();

        let store = RecordingStore::new(None);
        let ctx = external_store_ctx(&[("proj", &proj)], store.clone());
        let first = call(&ctx, json!({})).await.unwrap();
        let n = first["embedded"].as_u64().unwrap();
        assert!(n >= 5, "fixture must hold several chunks, got {n}: {first}");
        assert_eq!(
            first["embed_skipped_chunks"].as_u64().unwrap(),
            0,
            "{first}"
        );
        assert_eq!(
            marked_chunks(&ctx) as u64,
            n,
            "every landed chunk is marked"
        );

        entries.push(("W-5", "epsilon", 1));
        std::fs::write(&path, ledger_text(&entries)).unwrap();
        let second = call(&ctx, json!({})).await.unwrap();
        assert_eq!(
            second["embedded"].as_u64().unwrap(),
            1,
            "only the appended entry is embedded: {second}"
        );
        assert_eq!(
            second["embed_skipped_chunks"].as_u64().unwrap(),
            n,
            "every earlier chunk was skipped: {second}"
        );
        assert_eq!(second["embed_error_count"].as_u64().unwrap(), 0, "{second}");

        let third = call(&ctx, json!({})).await.unwrap();
        assert_eq!(
            (
                third["embedded"].as_u64().unwrap(),
                third["embed_skipped_chunks"].as_u64().unwrap()
            ),
            (0, 0),
            "the artifact was stamped, so nothing is queued at all: {third}"
        );
    }

    /// Renaming an entry's heading changes the embed input of its MID-entry chunks while every
    /// `content_hash` stays the same, so a skip keyed on `content_hash` would leave them embedded
    /// under a title that no longer exists. Both chunks of the renamed entry must be embedded:
    /// the heading chunk (new bytes) and the second chunk (same bytes, new title).
    ///
    /// Mutation target: keying the skip on `ChunkRow::content_hash`. That embeds 1 here, not 2.
    #[tokio::test]
    async fn renaming_an_entry_re_embeds_its_mid_entry_chunks() {
        let tmp = TempDir::new().unwrap();
        let proj = std::fs::canonicalize(tmp.path()).unwrap().join("proj");
        let path = proj.join("docs/specs/ledger.md");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            ledger_text(&[("W-1", "alpha", 2), ("W-2", "beta", 1), ("W-3", "gamma", 1)]),
        )
        .unwrap();

        let store = RecordingStore::new(None);
        let ctx = external_store_ctx(&[("proj", &proj)], store.clone());
        let first = call(&ctx, json!({})).await.unwrap();
        let n = first["embedded"].as_u64().unwrap();
        let w1_chunks: i64 = ctx
            .catalog
            .lock()
            .conn
            .query_row(
                "SELECT COUNT(*) FROM artifact_chunk WHERE entry_token = 'W-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            w1_chunks, 2,
            "fixture: W-1 must span two chunks or the rename proves nothing"
        );

        std::fs::write(
            &path,
            ledger_text(&[
                ("W-1", "renamed", 2),
                ("W-2", "beta", 1),
                ("W-3", "gamma", 1),
            ]),
        )
        .unwrap();
        let second = call(&ctx, json!({})).await.unwrap();
        assert_eq!(
            second["embedded"].as_u64().unwrap(),
            2,
            "the heading chunk and the second chunk of the renamed entry: {second}"
        );
        assert_eq!(
            second["embed_skipped_chunks"].as_u64().unwrap(),
            n - 2,
            "every other chunk was skipped: {second}"
        );
    }

    /// `reembed=true` is the escape for a marker that lies (a store that lost its points, a model
    /// switch), so it must ignore every marker.
    #[tokio::test]
    async fn reembed_ignores_the_markers() {
        let tmp = TempDir::new().unwrap();
        let proj = std::fs::canonicalize(tmp.path()).unwrap().join("proj");
        let path = proj.join("docs/specs/ledger.md");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            ledger_text(&[("W-1", "alpha", 1), ("W-2", "beta", 1), ("W-3", "gamma", 1)]),
        )
        .unwrap();

        let store = RecordingStore::new(None);
        let ctx = external_store_ctx(&[("proj", &proj)], store.clone());
        let n = call(&ctx, json!({})).await.unwrap()["embedded"]
            .as_u64()
            .unwrap();

        let again = call(&ctx, json!({"reembed": true})).await.unwrap();
        assert_eq!(
            (
                again["embedded"].as_u64().unwrap(),
                again["embed_skipped_chunks"].as_u64().unwrap()
            ),
            (n, 0),
            "every chunk is embedded again and none is skipped: {again}"
        );
    }
    use crate::librarian::embedding::test_support::CountingEmbedder;
    use crate::librarian::embedding::EmbeddingService;
    use crate::librarian::vector_cache::VectorCache;

    /// A service over a counting embedder that reads and writes `cache` under `"test-model"`.
    fn caching_service(emb: &Arc<CountingEmbedder>, cache: &Arc<VectorCache>) -> EmbeddingService {
        EmbeddingService::new(emb.clone()).with_vector_cache("test-model", cache.clone())
    }

    /// A ledger of four entries (several chunks) with no file name inside, so a moved file keeps
    /// every chunk text. `token` keeps the texts of two ledgers apart. The titles differ in
    /// length, so with an embedder whose vector tells the length of its text, every chunk has a
    /// vector of its own and a vector filed under the wrong chunk id shows.
    fn cached_ledger(token: &str) -> String {
        let tokens: Vec<String> = (1..=4).map(|i| format!("{token}-{i}")).collect();
        let titles: Vec<String> = (1..=4).map(|i| format!("title{}", "x".repeat(i))).collect();
        let entries: Vec<(&str, &str, usize)> = tokens
            .iter()
            .zip(&titles)
            .map(|(t, title)| (t.as_str(), title.as_str(), 1))
            .collect();
        ledger_text(&entries)
    }

    /// A count in the response.
    fn num(v: &Value, key: &str) -> usize {
        v[key]
            .as_u64()
            .unwrap_or_else(|| panic!("`{key}` is not a count in {v}")) as usize
    }

    /// A count of the `embed_cache` object in the response.
    fn cache_num(v: &Value, field: &str) -> usize {
        v["embed_cache"][field]
            .as_u64()
            .unwrap_or_else(|| panic!("`embed_cache.{field}` is not a count in {v}"))
            as usize
    }

    /// The chunk ids `ctx`'s catalog holds for the file at `file`.
    fn chunk_ids_in(ctx: &ToolContext, file: &std::path::Path) -> Vec<String> {
        let id = crate::librarian::ids::artifact_id_from_abs(file);
        let cat = ctx.catalog.lock();
        crate::librarian::catalog::chunk::chunks_for(&cat, &id)
            .unwrap()
            .into_iter()
            .map(|row| row.chunk_id)
            .collect()
    }

    /// `docs/specs/old.md` holds a ledger, and the reindex runs through a counting embedder and a
    /// vector cache the test keeps.
    struct Ledger {
        _tmp: TempDir,
        proj: std::path::PathBuf,
        emb: Arc<CountingEmbedder>,
        cache: Arc<VectorCache>,
        store: Arc<RecordingStore>,
        ctx: ToolContext,
    }

    impl Ledger {
        fn with_cache(cache: Arc<VectorCache>) -> Self {
            let emb = CountingEmbedder::lengths(4);
            let store = RecordingStore::new(None);
            let service = caching_service(&emb, &cache);
            Self::over(emb, cache, store, Some(service))
        }

        /// The service of `external_store_ctx`: no cache attached. The cache the test keeps is
        /// attached later by `attach_cache`.
        fn cacheless() -> Self {
            let emb = CountingEmbedder::lengths(4);
            let store = RecordingStore::new(None);
            Self::over(emb, Arc::new(VectorCache::in_memory()), store, None)
        }

        fn over(
            emb: Arc<CountingEmbedder>,
            cache: Arc<VectorCache>,
            store: Arc<RecordingStore>,
            service: Option<EmbeddingService>,
        ) -> Self {
            let tmp = TempDir::new().unwrap();
            let proj = std::fs::canonicalize(tmp.path()).unwrap().join("proj");
            std::fs::create_dir_all(proj.join("docs/specs")).unwrap();
            std::fs::write(proj.join("docs/specs/old.md"), cached_ledger("W")).unwrap();
            let ctx = match service {
                Some(svc) => external_store_ctx_with(&[("proj", &proj)], store.clone(), svc),
                None => external_store_ctx(&[("proj", &proj)], store.clone()),
            };
            Self {
                _tmp: tmp,
                proj,
                emb,
                cache,
                store,
                ctx,
            }
        }

        /// Attach the cache to a context whose content is already embedded, as a build that
        /// gains the cache does to a project it indexed before.
        fn attach_cache(&mut self) {
            self.ctx.embedding = Some(Arc::new(caching_service(&self.emb, &self.cache)));
        }

        fn file(&self, name: &str) -> std::path::PathBuf {
            self.proj.join("docs/specs").join(name)
        }

        fn mv(&self, from: &str, to: &str) {
            std::fs::rename(self.file(from), self.file(to)).unwrap();
        }

        async fn run(&self, args: Value) -> Value {
            call(&self.ctx, args).await.unwrap()
        }

        fn artifact_id(&self, name: &str) -> String {
            crate::librarian::ids::artifact_id_from_abs(&self.file(name))
        }

        fn chunk_ids(&self, name: &str) -> Vec<String> {
            chunk_ids_in(&self.ctx, &self.file(name))
        }

        /// `(chunk_id, content)` of the file's catalogued chunks, in chunk order.
        fn chunk_rows(&self, name: &str) -> Vec<(String, String)> {
            let id = self.artifact_id(name);
            let cat = self.ctx.catalog.lock();
            crate::librarian::catalog::chunk::chunks_for(&cat, &id)
                .unwrap()
                .into_iter()
                .map(|row| (row.chunk_id, row.content))
                .collect()
        }
    }

    /// The one text in `seen` that ends with `content`: what the embedder was given for the chunk
    /// that holds `content` (a title or an entry heading may come before it, nothing after).
    fn embedded_text_for<'a>(seen: &'a [String], content: &str) -> &'a str {
        let hits: Vec<&String> = seen.iter().filter(|t| t.ends_with(content)).collect();
        assert_eq!(
            hits.len(),
            1,
            "exactly one embedded text ends with the chunk's content: {hits:?}"
        );
        hits[0]
    }

    /// A file moved by git changes its path and so its artifact id and chunk ids, and keeps its
    /// text. Every chunk text is in the cache from the first run, so the second run must make no
    /// embed call and must file each cached vector under the chunk's NEW id, with the vector made
    /// from that chunk's own text (the fixture's vector tells the length of its text).
    ///
    /// Mutations: a seam that reads the cache and never upserts the hit leaves the store without
    /// the new chunk ids (the store assertion); a drain that still calls `embed_artifact` fails
    /// `calls()`; a drain that files each cached vector under the next chunk's id fails the
    /// per-chunk vector assertion.
    #[tokio::test]
    async fn a_moved_file_is_not_embedded_again_and_its_vectors_land_under_the_new_chunk_ids() {
        let l = Ledger::with_cache(Arc::new(VectorCache::in_memory()));
        let first = l.run(json!({})).await;
        let n = num(&first, "embedded");
        assert!(n >= 5, "fixture must hold several chunks, got {n}: {first}");
        assert_eq!(cache_num(&first, "hits"), 0, "{first}");
        assert_eq!(cache_num(&first, "stored"), n, "{first}");
        assert_eq!(first["embed_cache"]["status"], "on", "{first}");
        assert_eq!(l.emb.calls(), n);
        let old_ids = l.chunk_ids("old.md");
        assert_eq!(old_ids.len(), n);

        l.mv("old.md", "new.md");
        let second = l.run(json!({})).await;
        assert_eq!(
            l.emb.calls(),
            n,
            "the moved file made an embed call: {second}"
        );
        assert_eq!(num(&second, "embedded"), 0, "{second}");
        assert_eq!(cache_num(&second, "hits"), n, "{second}");
        assert_eq!(num(&second, "embed_error_count"), 0, "{second}");

        let new_artifact = l.artifact_id("new.md");
        let new_ids = l.chunk_ids("new.md");
        assert_eq!(
            new_ids.len(),
            n,
            "every chunk of the moved file is catalogued"
        );
        // The counting embedder's vector tells the length of the text it was made from, so a
        // vector stored under another chunk's id is a different vector. The expected length of
        // each chunk comes from the text the embedder saw for that chunk's content in run 1.
        let seen = l.emb.seen();
        let mut lengths = std::collections::HashSet::new();
        for (chunk_id, content) in l.chunk_rows("new.md") {
            let chars = embedded_text_for(&seen, &content).chars().count();
            lengths.insert(chars);
            assert_eq!(
                l.store.inner.chunk(&chunk_id),
                Some((new_artifact.clone(), vec![chars as f32, 1.0, 0.0, 0.0])),
                "the cached vector of this chunk's text is filed under the new chunk id and the \
                 new artifact"
            );
        }
        assert_eq!(
            lengths.len(),
            n,
            "precondition: every chunk has its own length, so a vector under another chunk's \
             id shows"
        );
        for old in &old_ids {
            assert!(
                !new_ids.contains(old),
                "precondition: a move changes every chunk id"
            );
            assert!(
                l.store.inner.chunk(old).is_none(),
                "the old chunk id is still in the store"
            );
        }
    }

    /// The spec's "a rebuild reuses them" for text embedded after the cache existed: a fresh
    /// catalog and a fresh store, the same cache and embedder.
    #[tokio::test]
    async fn a_rebuilt_catalog_reuses_the_cache() {
        let l = Ledger::with_cache(Arc::new(VectorCache::in_memory()));
        let first = l.run(json!({})).await;
        let n = num(&first, "embedded");
        assert!(n >= 5, "fixture must hold several chunks, got {n}: {first}");

        let rebuilt_store = RecordingStore::new(None);
        let rebuilt = external_store_ctx_with(
            &[("proj", &l.proj)],
            rebuilt_store.clone(),
            caching_service(&l.emb, &l.cache),
        );
        let v = call(&rebuilt, json!({})).await.unwrap();
        assert_eq!(l.emb.calls(), n, "a rebuild made an embed call: {v}");
        assert_eq!(cache_num(&v, "hits"), n, "{v}");
        assert_eq!(num(&v, "embedded"), 0, "{v}");
        assert_eq!(num(&v, "embed_error_count"), 0, "{v}");
        let rebuilt_ids = chunk_ids_in(&rebuilt, &l.file("old.md"));
        assert_eq!(
            rebuilt_ids.len(),
            n,
            "the rebuilt catalog holds every chunk"
        );
        for chunk_id in &rebuilt_ids {
            assert!(
                rebuilt_store.inner.chunk(chunk_id).is_some(),
                "the rebuilt store holds no vector for chunk {chunk_id}"
            );
        }
    }

    /// F-20: the cache is not seeded, and the `embedded_input_hash` skip is unchanged. Content
    /// that was embedded before a cache was attached is stamped, so an ordinary reindex queues
    /// nothing and the cache stays empty. `reembed=true` is what fills it, and then a moved file
    /// hits.
    ///
    /// Mutation D: an attached cache makes a stamped artifact queue again (`needs_embed` is true
    /// although the stamp matches). Run 2 then embeds every chunk, so `embedded` is not 0.
    ///
    /// The chunk-marker skip is not reachable here: a stamped artifact is never queued, so no
    /// marker is read in run 2. `appending_an_entry_embeds_only_the_chunk_that_is_new` and
    /// `renaming_an_entry_re_embeds_its_mid_entry_chunks` pin that skip.
    #[tokio::test]
    async fn a_cache_attached_after_the_content_was_embedded_stays_empty_until_reembed() {
        let mut l = Ledger::cacheless();
        let first = l.run(json!({})).await;
        let n = num(&first, "embedded");
        assert!(n >= 5, "fixture must hold several chunks, got {n}: {first}");
        assert_eq!(
            first["embed_cache"]["status"], "off",
            "a service without a cache reports `off`: {first}"
        );
        // A catalog embedded before chunk markers existed holds none (the corpus this cache meets
        // on its first day mostly does). Clearing them leaves the artifact stamp as the only
        // thing that keeps an ordinary reindex from queueing every chunk.
        let cleared = l
            .ctx
            .catalog
            .lock()
            .conn
            .execute("UPDATE artifact_chunk SET embedded_input_hash = NULL", [])
            .unwrap();
        assert_eq!(cleared, n, "precondition: every chunk was marked");

        l.attach_cache();
        let second = l.run(json!({})).await;
        assert_eq!(num(&second, "embedded"), 0, "{second}");
        assert_eq!(cache_num(&second, "hits"), 0, "{second}");
        assert_eq!(cache_num(&second, "stored"), 0, "{second}");
        assert_eq!(second["embed_cache"]["status"], "on", "{second}");
        assert_eq!(l.cache.len(), 0, "an ordinary reindex seeds nothing");
        assert_eq!(l.emb.calls(), 0);

        let third = l.run(json!({"reembed": true})).await;
        assert_eq!(num(&third, "embedded"), n, "{third}");
        assert_eq!(cache_num(&third, "stored"), n, "{third}");
        assert_eq!(l.cache.len(), n);
        assert_eq!(l.emb.calls(), n);

        l.mv("old.md", "new.md");
        let fourth = l.run(json!({})).await;
        assert_eq!(cache_num(&fourth, "hits"), n, "{fourth}");
        assert_eq!(num(&fourth, "embedded"), 0, "{fourth}");
        assert_eq!(
            l.emb.calls(),
            n,
            "the moved file made an embed call: {fourth}"
        );
    }

    /// A vector that came from the cache is marked like any landed vector and counts toward the
    /// artifact stamp, so the next run queues nothing for the moved file.
    ///
    /// The stamp is what keeps run 3 from queueing the artifact at all; the chunk markers alone
    /// would still skip every chunk and leave the other counts at zero, so the stamp and
    /// `embed_skipped_chunks == 0` are what pin that a hit counts in `landed`.
    ///
    /// Mutation M1: a hit is not counted in `landed`. The artifact is then not stamped, run 3
    /// queues it, and the markers skip every chunk (`embed_skipped_chunks == n`).
    #[tokio::test]
    async fn a_hit_chunk_is_marked_embedded_so_the_next_run_skips_it() {
        let l = Ledger::with_cache(Arc::new(VectorCache::in_memory()));
        let n = num(&l.run(json!({})).await, "embedded");
        l.mv("old.md", "new.md");
        let second = l.run(json!({})).await;
        assert_eq!(cache_num(&second, "hits"), n, "{second}");
        assert_eq!(
            marked_chunks(&l.ctx) as usize,
            n,
            "every landed chunk of the moved file is marked, hit or not"
        );
        let stamp = {
            let cat = l.ctx.catalog.lock();
            crate::librarian::catalog::artifact::embedded_sha256(&cat, &l.artifact_id("new.md"))
                .unwrap()
        };
        assert!(
            stamp.is_some(),
            "every chunk of the moved file landed from the cache, so the artifact is stamped: \
             {second}"
        );

        let third = l.run(json!({})).await;
        assert_eq!(num(&third, "embedded"), 0, "{third}");
        assert_eq!(cache_num(&third, "hits"), 0, "{third}");
        assert_eq!(cache_num(&third, "stored"), 0, "{third}");
        assert_eq!(
            num(&third, "embed_skipped_chunks"),
            0,
            "a stamped artifact is not queued, so no chunk is even skipped: {third}"
        );
        assert_eq!(l.emb.calls(), n);
    }

    /// `embedded` and `embedded_top` count what the embedder made; the hits are counted apart.
    #[tokio::test]
    async fn embedded_counts_the_embedders_work_and_hits_are_counted_apart() {
        let l = Ledger::with_cache(Arc::new(VectorCache::in_memory()));
        let n = num(&l.run(json!({})).await, "embedded");
        let calls_before = l.emb.calls();

        l.mv("old.md", "new.md");
        write_specs(&l.proj, &["fresh.md".to_string()]);
        let v = l.run(json!({})).await;
        let fresh_chunks = l.chunk_ids("fresh.md").len();
        assert!(fresh_chunks >= 1, "fixture: the new file has chunks");
        assert_eq!(num(&v, "embedded"), fresh_chunks, "{v}");
        assert_eq!(cache_num(&v, "hits"), n, "{v}");
        assert_eq!(l.emb.calls() - calls_before, fresh_chunks, "{v}");
        assert_eq!(num(&v, "embedded_artifacts"), 1, "{v}");
        let top = v["embedded_top"].as_array().unwrap();
        assert_eq!(top.len(), 1, "only the new file cost an embed: {v}");
        assert!(
            top[0]["path"]
                .as_str()
                .unwrap()
                .ends_with("docs/specs/fresh.md"),
            "{v}"
        );
        assert_eq!(top[0]["chunks"].as_u64().unwrap() as usize, fresh_chunks);
    }

    /// With an unchanged sibling, a run that moved a file embeds nothing new but still reused
    /// vectors, and the note must say so instead of "nothing needed a new vector".
    ///
    /// Mutation: dropping the `hits == 0` condition of the "nothing needed" branch fails the
    /// negative half.
    #[tokio::test]
    async fn the_note_names_reused_vectors() {
        let l = Ledger::with_cache(Arc::new(VectorCache::in_memory()));
        std::fs::write(l.file("keep.md"), cached_ledger("K")).unwrap();
        let first = l.run(json!({})).await;
        let n_old = l.chunk_ids("old.md").len();
        assert!(num(&first, "embedded") > n_old, "keep.md was embedded too");

        l.mv("old.md", "new.md");
        let second = l.run(json!({})).await;
        assert!(
            num(&second, "unchanged") > 0,
            "precondition: keep.md: {second}"
        );
        assert_eq!(num(&second, "embedded"), 0, "{second}");
        assert_eq!(cache_num(&second, "hits"), n_old, "{second}");
        let note = second["embed_note"].as_str().unwrap();
        assert!(
            note.contains("reused from the vector cache"),
            "the note names the reused vectors: {note}"
        );
        assert!(
            !note.contains("nothing needed a new vector"),
            "vectors were reused, so something did need one: {note}"
        );
        assert_eq!(
            note,
            format!("0 embedded, {n_old} reused from the vector cache"),
            "the note gives the count"
        );

        // The branch stays reachable: an unchanged run reuses nothing.
        let third = l.run(json!({})).await;
        assert!(
            third["embed_note"]
                .as_str()
                .unwrap()
                .contains("nothing needed a new vector"),
            "{third}"
        );
    }

    /// One cache transaction per store batch: the cache is flushed beside each of the two
    /// `flush_vectors` calls, so a 70-file run is two of each and the cache holds every vector.
    #[tokio::test]
    async fn the_cache_is_written_in_one_transaction_per_store_batch() {
        let tmp = TempDir::new().unwrap();
        let proj = std::fs::canonicalize(tmp.path()).unwrap().join("proj");
        let names: Vec<String> = (0..70).map(|i| format!("spec-{i:02}.md")).collect();
        write_specs(&proj, &names);

        let emb = CountingEmbedder::new(4);
        let cache = Arc::new(VectorCache::in_memory());
        let store = RecordingStore::new(None);
        let ctx = external_store_ctx_with(
            &[("proj", &proj)],
            store.clone(),
            caching_service(&emb, &cache),
        );
        let v = call(&ctx, json!({})).await.unwrap();

        let embedded = num(&v, "embedded");
        assert!(
            embedded >= 65,
            "fixture must exceed one batch, got {embedded}"
        );
        let batches = store.batch_sizes.lock().len();
        assert!(
            batches >= 2,
            "fixture: a full batch and a remainder, got {batches}"
        );
        assert_eq!(
            cache.transactions(),
            batches,
            "one cache transaction for each store batch"
        );
        assert_eq!(
            cache.len(),
            embedded,
            "every embedded vector is in the cache"
        );
        assert_eq!(cache_num(&v, "stored"), embedded, "{v}");
    }
    /// An embedder that answers `after` texts, then reports that it stalled and never answers
    /// again: a reindex that is cancelled while it waits on its embedding server.
    struct StallingEmbedder {
        after: usize,
        asked: std::sync::atomic::AtomicUsize,
        stalled: Arc<tokio::sync::Notify>,
    }

    #[async_trait::async_trait]
    impl codescout_embed::Embedder for StallingEmbedder {
        fn dimensions(&self) -> usize {
            4
        }
        async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
            let before = self
                .asked
                .fetch_add(texts.len(), std::sync::atomic::Ordering::SeqCst);
            if before >= self.after {
                self.stalled.notify_one();
                std::future::pending::<()>().await;
            }
            Ok(texts.iter().map(|_| vec![1.0, 0.0, 0.0, 0.0]).collect())
        }
    }

    /// A reindex that is cancelled after it embedded some chunks and before its first store
    /// batch is full still writes the vectors it staged: the server keeps one cache for its life,
    /// so rows left staged would be written, and counted, by the next call.
    ///
    /// Mutation: removing the flush-on-drop guard from `call` leaves the cache empty.
    #[tokio::test]
    async fn a_reindex_that_is_dropped_mid_run_writes_the_vectors_it_staged() {
        let tmp = TempDir::new().unwrap();
        let proj = std::fs::canonicalize(tmp.path()).unwrap().join("proj");
        std::fs::create_dir_all(proj.join("docs/specs")).unwrap();
        std::fs::write(proj.join("docs/specs/old.md"), cached_ledger("W")).unwrap();
        let answered = 2;
        let stalled = Arc::new(tokio::sync::Notify::new());
        let emb = Arc::new(StallingEmbedder {
            after: answered,
            asked: Default::default(),
            stalled: stalled.clone(),
        });
        let cache = Arc::new(VectorCache::in_memory());
        let svc = EmbeddingService::new(emb.clone()).with_vector_cache("test-model", cache.clone());
        let ctx = external_store_ctx_with(&[("proj", &proj)], RecordingStore::new(None), svc);
        assert_eq!(cache.len(), 0, "precondition: the cache starts empty");

        tokio::select! {
            biased;
            r = call(&ctx, json!({})) => panic!("the run must stall in the embedder, got {r:?}"),
            _ = stalled.notified() => {}
        }

        assert_eq!(
            emb.asked.load(std::sync::atomic::Ordering::SeqCst),
            answered + 1,
            "precondition: the run stalled on the embed after the ones it answered"
        );
        assert_eq!(
            cache.len(),
            answered,
            "the vectors staged before the cancel are in the cache after the run is dropped"
        );
    }

    /// A cache file that is not a database must not fail the reindex: every vector comes from the
    /// embedder, nothing else changes, the report counts each item the cache failed on, and the
    /// file is left as it was.
    ///
    /// The status is read at the END of the call: the open fails lazily, at the first lookup.
    #[tokio::test]
    async fn a_cache_that_cannot_open_never_fails_the_reindex_and_the_report_counts_it() {
        let dir = TempDir::new().unwrap();
        let file = dir
            .path()
            .join(crate::librarian::vector_cache::VECTOR_CACHE_FILE);
        let garbage: Vec<u8> = (0..200u32).map(|i| (i * 7 + 3) as u8).collect();
        std::fs::write(&file, &garbage).unwrap();

        let l = Ledger::with_cache(Arc::new(VectorCache::open(&file)));
        let v = l.run(json!({})).await;
        let n = l.chunk_ids("old.md").len();
        assert!(n >= 5, "fixture must hold several chunks, got {n}: {v}");
        assert_eq!(num(&v, "embedded"), n, "{v}");
        assert_eq!(num(&v, "embed_error_count"), 0, "{v}");
        assert_eq!(v["embed_cache"]["status"], "unavailable", "{v}");
        assert_eq!(cache_num(&v, "errors"), n, "{v}");
        assert_eq!(cache_num(&v, "hits"), 0, "{v}");
        assert_eq!(cache_num(&v, "stored"), 0, "{v}");
        assert_eq!(
            std::fs::read(&file).unwrap(),
            garbage,
            "a corrupt cache file is left untouched"
        );
    }

    /// The MCP server keeps one cache for its life, so a failed open must not stick: the next
    /// reindex tries again. Here the bad file is gone, so the retry opens a new one.
    #[tokio::test]
    async fn a_cache_that_failed_to_open_is_retried_by_the_next_reindex() {
        let dir = TempDir::new().unwrap();
        let file = dir
            .path()
            .join(crate::librarian::vector_cache::VECTOR_CACHE_FILE);
        std::fs::write(&file, vec![0x5a_u8; 200]).unwrap();

        let l = Ledger::with_cache(Arc::new(VectorCache::open(&file)));
        let first = l.run(json!({})).await;
        assert_eq!(first["embed_cache"]["status"], "unavailable", "{first}");
        let n = num(&first, "embedded");

        std::fs::remove_file(&file).unwrap();
        let second = l.run(json!({"reembed": true})).await;
        assert_eq!(second["embed_cache"]["status"], "on", "{second}");
        assert_eq!(cache_num(&second, "stored"), n, "{second}");
        assert_eq!(cache_num(&second, "errors"), 0, "{second}");
        assert_eq!(l.cache.len(), n);
    }

    /// `reembed=true` is the escape for a row that lies, so it never reads the cache, and it still
    /// refreshes every row it embeds.
    ///
    /// Mutation: passing `true` as `read_cache` makes the second run a hit for every chunk.
    #[tokio::test]
    async fn reembed_skips_cache_reads_and_refreshes_the_rows() {
        let l = Ledger::with_cache(Arc::new(VectorCache::in_memory()));
        let first = l.run(json!({})).await;
        let n = num(&first, "embedded");
        assert!(n >= 5, "fixture must hold several chunks, got {n}: {first}");

        let again = l.run(json!({"reembed": true})).await;
        assert_eq!(
            l.emb.calls(),
            2 * n,
            "reembed must embed every chunk again: {again}"
        );
        assert_eq!(cache_num(&again, "hits"), 0, "{again}");
        assert_eq!(cache_num(&again, "stored"), n, "{again}");
        assert_eq!(num(&again, "embedded"), n, "{again}");
        assert_eq!(l.cache.len(), n, "the rows are replaced, not added");
    }

    /// A marker says a vector landed, so it must be written only for a chunk whose upsert
    /// succeeded. Written first, a refused upsert would become a permanent hole: the next run
    /// would skip a chunk that has no vector.
    #[tokio::test]
    async fn a_chunk_whose_upsert_failed_is_not_marked_embedded() {
        let tmp = TempDir::new().unwrap();
        let proj = std::fs::canonicalize(tmp.path()).unwrap().join("proj");
        let names: Vec<String> = ["a.md", "b.md", "bad.md", "c.md"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        write_specs(&proj, &names);
        let bad_id = crate::librarian::ids::artifact_id_from_abs(&proj.join("docs/specs/bad.md"));

        let store = RecordingStore::new(Some(bad_id.clone()));
        let ctx = external_store_ctx(&[("proj", &proj)], store.clone());
        let v = call(&ctx, json!({})).await.unwrap();
        assert_eq!(v["embed_error_count"].as_u64().unwrap(), 1, "{v}");

        assert_eq!(marked_chunks(&ctx), 3, "the three that landed are marked");
        let bad_marked: i64 = ctx
            .catalog
            .lock()
            .conn
            .query_row(
                "SELECT COUNT(*) FROM artifact_chunk
                  WHERE artifact_id = ?1 AND embedded_input_hash IS NOT NULL",
                [&bad_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(bad_marked, 0, "the refused chunk must stay unmarked");
    }

    /// A row dropped as an in-root symlink ALIAS (keyed `sha256(link path)`) takes only its OWN
    /// vectors: the file it points at keeps its.
    ///
    /// Built the way the real state arises: `alias.md` is indexed as a regular file, then replaced
    /// by a link back to `real.md`, whose row the walk now drops as a duplicate name.
    #[cfg(unix)]
    #[tokio::test]
    async fn dropping_a_symlink_alias_row_leaves_its_targets_vectors() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;

        let tmp = TempDir::new().unwrap();
        let proj = std::fs::canonicalize(tmp.path()).unwrap().join("proj");
        std::fs::create_dir_all(proj.join("docs/specs")).unwrap();
        std::fs::write(proj.join("docs/specs/real.md"), "# Real\nbody\n").unwrap();
        std::fs::write(proj.join("docs/specs/alias.md"), "# Alias\nother body\n").unwrap();

        let store = Arc::new(InMemoryArtifactStore::default());
        let ctx = external_store_ctx(&[("proj", &proj)], store.clone());
        let real = crate::librarian::ids::artifact_id_from_abs(&proj.join("docs/specs/real.md"));
        let alias = crate::librarian::ids::artifact_id_from_abs(&proj.join("docs/specs/alias.md"));

        call(&ctx, json!({})).await.unwrap();
        let real_chunks = store.chunks_under(&real);
        assert!(
            real_chunks > 0 && store.chunks_under(&alias) > 0,
            "precondition: both files have vectors, or the assertions below are vacuous"
        );

        std::fs::remove_file(proj.join("docs/specs/alias.md")).unwrap();
        std::os::unix::fs::symlink("real.md", proj.join("docs/specs/alias.md")).unwrap();
        let v = call(&ctx, json!({})).await.unwrap();

        assert_eq!(
            v["removed"].as_u64().unwrap(),
            1,
            "test setup: the alias row, and only it, is dropped as a duplicate name"
        );
        assert_eq!(v["vector_delete_error_count"].as_u64().unwrap(), 0);
        assert_eq!(store.chunks_under(&alias), 0, "the alias kept its vectors");
        assert_eq!(
            store.chunks_under(&real),
            real_chunks,
            "dropping the alias took its target's vectors"
        );
    }

    /// A long re-embed must tell its CALLER it is alive.
    ///
    /// Before the librarian `ToolContext` carried a progress reporter this was not a
    /// missing call but an unreachable one: `ProgressReporter`'s own doc says *"Tools
    /// call `ctx.progress.as_ref()`"*, which was true of core tools and impossible here,
    /// so `grep progress src/librarian/tools/reindex.rs` returned zero matches. A large
    /// `reindex(reembed=true)` therefore emitted nothing for many minutes, the client's
    /// idle timeout aborted the call, and the loop kept running — the caller paying for
    /// work whose result it discarded.
    /// `docs/issues/archive/2026-09-05-librarian-tools-cannot-emit-progress-so-a-long-reindex-times-the-caller-out.md`
    ///
    /// **Asserts `>= 1` rather than one-per-item, and that is not laziness.**
    /// `report()` throttles to one emission per 500 ms and silently drops the rest; a
    /// test whose embeds complete in microseconds delivers exactly the first call, so
    /// `== queue_len` would be asserting the throttle away. What discriminates instead is
    /// the reported **total**: it can only be right if the real queue length was passed.
    ///
    /// The `progress: None` path needs no test of its own — every other reindex test in
    /// this module runs it, and would panic on any `.unwrap()` added to that field.
    #[tokio::test]
    async fn a_reindex_reports_progress_to_a_caller_that_asked_for_it() {
        struct OkEmbedder;
        #[async_trait::async_trait]
        impl codescout_embed::Embedder for OkEmbedder {
            fn dimensions(&self) -> usize {
                4
            }
            async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
                Ok(texts.iter().map(|_| vec![1.0, 0.0, 0.0, 0.0]).collect())
            }
        }

        /// Records the values, not just a count — the count alone cannot tell a correct
        /// `total` from a wrong one, and the total is the half a fast test can check.
        #[derive(Default)]
        struct RecordingSink {
            events: std::sync::Mutex<Vec<(f64, Option<f64>)>>,
        }
        #[async_trait::async_trait]
        impl crate::tools::progress::ProgressSink for RecordingSink {
            async fn emit_progress(
                &self,
                step: f64,
                total: Option<f64>,
                _token: &rmcp::model::NumberOrString,
            ) {
                self.events.lock().unwrap().push((step, total));
            }
            async fn emit_text(&self, _text: &str) {}
        }

        let tmp = TempDir::new().unwrap();
        let proj = tmp.path().join("proj");
        std::fs::create_dir_all(proj.join("docs/specs")).unwrap();
        // Three, so the reported total is a value that could be wrong. With one
        // artifact `total == 1` is also what an off-by-one or a hardcoded literal
        // produces, and the assertion would not discriminate.
        for name in ["a", "b", "c"] {
            std::fs::write(
                proj.join(format!("docs/specs/{name}.md")),
                format!("# {name}\nbody\n"),
            )
            .unwrap();
        }

        let rules =
            load_rules("[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n").unwrap();
        let sink = std::sync::Arc::new(RecordingSink::default());
        let mut ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_rules(rules)
            .with_current_project(std::sync::Arc::new(
                crate::librarian::current_project::CurrentProject {
                    abs_path: proj.clone(),
                    git_root: proj.clone(),
                    main_root: None,
                    umbrella: None,
                },
            ))
            .with_embedding(std::sync::Arc::new(
                crate::librarian::embedding::EmbeddingService::new(std::sync::Arc::new(OkEmbedder)),
            ))
            .with_artifact_store(std::sync::Arc::new(
                crate::librarian::artifact_store::test_support::InMemoryArtifactStore::default(),
            ))
            .build();
        ctx.progress = Some(crate::tools::progress::ProgressReporter::with_sink(
            sink.clone(),
            rmcp::model::NumberOrString::Number(1),
        ));

        let v = call(&ctx, json!({"scope": "project"})).await.unwrap();

        let embedded = v["embedded"].as_u64().unwrap();
        assert_eq!(
            embedded, 3,
            "test setup: all three artifacts must reach the embed loop, or the progress \
             assertions below are vacuous"
        );

        let events = sink.events.lock().unwrap().clone();
        assert!(
            !events.is_empty(),
            "a reindex that embedded {embedded} artifacts reported no progress at all — \
             which is exactly what the caller saw before this field existed"
        );
        for (step, total) in &events {
            assert_eq!(
                *total,
                Some(embedded as f64),
                "every emission must carry the real queue length as its total, got {total:?}"
            );
            assert!(
                *step >= 1.0 && *step <= embedded as f64,
                "step {step} outside 1..={embedded}"
            );
        }
    }

    /// The bug's own acceptance criterion: **a second connection reads progress
    /// while the first is mid-loop.**
    ///
    /// The sibling test above proves the *caller* can be told. This proves an
    /// observer who is not the caller can, which is the half that was missing:
    /// `ctx.progress` is `None` whenever the client sent no `_meta.progressToken`
    /// — Claude Code sends `meta: None` — so on this project's own client the
    /// reporting path above is a no-op and a 40-minute run is silent. Every other
    /// observable is flat during a re-embed (`upsert` overwrites by `chunk_id`,
    /// no new chunk rows for unchanged content, the `embedded_sha256` stamp lands
    /// after the loop), which is how a healthy 28,379-vector run came to be
    /// diagnosed "wedged" from six separate proxies on 2026-09-04.
    /// `docs/issues/archive/2026-09-03-a-long-reindex-cannot-be-distinguished-from-a-wedged-one.md`
    /// `reconnaissance-patterns:R-182`
    ///
    /// **Three fixture details are load-bearing.**
    ///
    /// 1. **A file-backed catalog and a genuinely separate `Catalog::open`.** A read
    ///    through the writer's own handle passes even if the value never leaves this
    ///    process, which is the exact claim under test. An in-memory catalog cannot
    ///    express the failure at all.
    /// 2. **The one-shot sleep past `HEARTBEAT_INTERVAL_MS`.** Without it every
    ///    embed finishes inside the throttle window, every observation is the
    ///    pre-loop `done: 0` publish, and a loop publishing a hardcoded zero passes.
    ///    The sleep is what lets a later observation see the counter *move*.
    /// 3. **`total` is compared against the run's own `embedded`**, not a literal:
    ///    a hardcoded or off-by-one total would otherwise satisfy the assertion.
    ///
    /// Mutations this kills: deleting the pre-loop publish → no observation at all;
    /// moving either publish after the loop → same; publishing `0` instead of
    /// `embed_done` → the advance assertion fails; deleting the post-loop `clear`
    /// → the final assertion fails.
    #[tokio::test]
    async fn a_running_reindex_publishes_progress_a_separate_connection_can_read() {
        use std::sync::atomic::{AtomicBool, Ordering};

        struct ObservingEmbedder {
            db: std::path::PathBuf,
            seen: std::sync::Mutex<Vec<(u32, u32, u32)>>,
            slept: AtomicBool,
        }
        #[async_trait::async_trait]
        impl codescout_embed::Embedder for ObservingEmbedder {
            fn dimensions(&self) -> usize {
                4
            }
            async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
                let reader = Catalog::open(&self.db).unwrap();
                let snap = crate::librarian::reindex_progress::read_all(&reader.conn).unwrap();
                for p in &snap.runs {
                    self.seen.lock().unwrap().push((p.pid, p.done, p.total));
                }
                if !self.slept.swap(true, Ordering::SeqCst) {
                    tokio::time::sleep(std::time::Duration::from_millis(
                        crate::librarian::reindex_progress::HEARTBEAT_INTERVAL_MS as u64 + 200,
                    ))
                    .await;
                }
                Ok(texts.iter().map(|_| vec![1.0, 0.0, 0.0, 0.0]).collect())
            }
        }

        let tmp = TempDir::new().unwrap();
        let proj = tmp.path().join("proj");
        std::fs::create_dir_all(proj.join("docs/specs")).unwrap();
        for name in ["a", "b", "c", "d"] {
            std::fs::write(
                proj.join(format!("docs/specs/{name}.md")),
                format!("# {name}\nbody\n"),
            )
            .unwrap();
        }

        // Catalog on disk, beside the project and under the same temp root, so the
        // temp-write guard sees an inside-temp catalog and does not refuse.
        let db = tmp.path().join("catalog.db");
        let embedder = std::sync::Arc::new(ObservingEmbedder {
            db: db.clone(),
            seen: std::sync::Mutex::new(Vec::new()),
            slept: AtomicBool::new(false),
        });

        let rules =
            load_rules("[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n").unwrap();
        let ctx = TestToolContextBuilder::new(Catalog::open(&db).unwrap())
            .with_rules(rules)
            .with_current_project(std::sync::Arc::new(
                crate::librarian::current_project::CurrentProject {
                    abs_path: proj.clone(),
                    git_root: proj.clone(),
                    main_root: None,
                    umbrella: None,
                },
            ))
            .with_embedding(std::sync::Arc::new(
                crate::librarian::embedding::EmbeddingService::new(embedder.clone()),
            ))
            .with_artifact_store(std::sync::Arc::new(
                crate::librarian::artifact_store::test_support::InMemoryArtifactStore::default(),
            ))
            .build();

        let v = call(&ctx, json!({"scope": "project"})).await.unwrap();
        let embedded = v["embedded"].as_u64().unwrap() as u32;
        assert!(
            embedded >= 4,
            "test setup: the embed loop must actually run, got {embedded}"
        );

        let seen = embedder.seen.lock().unwrap().clone();
        assert!(
            !seen.is_empty(),
            "a separate connection saw NO progress row at any point during the run — \
             this is the bug: a working run and a wedged one are the same observation"
        );
        assert!(
            seen.iter().all(|(pid, _, _)| *pid == std::process::id()),
            "every row must name the writing process, or liveness cannot be resolved: {seen:?}"
        );
        assert!(
            seen.iter().all(|(_, _, total)| *total == embedded),
            "the published total must be the real queue length ({embedded}): {seen:?}"
        );
        let max_done = seen.iter().map(|(_, done, _)| *done).max().unwrap();
        assert!(
            max_done > 0,
            "the counter never advanced past its initial publish — an observer could \
             see a row but not that work was happening: {seen:?}"
        );

        // Cleared on the way out: a row outliving its loop is a stale record read as
        // current, which is the defect class this fix belongs to.
        let after = Catalog::open(&db).unwrap();
        let snap = crate::librarian::reindex_progress::read_all(&after.conn).unwrap();
        assert!(
            snap.runs.is_empty(),
            "the progress row must be cleared when the loop ends: {:?}",
            snap.runs
        );
    }

    /// Step 2 of docs/issues/archive/2026-08-26-catalog-reindex-fails-closed-on-embedding-error.md:
    /// the envelope's `embed_error_count` does not outlive the call — a later
    /// `doc(action="find")` has no way to know the last refresh was partial.
    /// This pins the durable half: a failed embed run must persist a marker in
    /// `catalog_meta`, the same key-value table `gc.rs` already uses for
    /// `gc_grace_days`.
    #[tokio::test]
    async fn an_embed_failure_persists_a_durable_catalog_meta_marker() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
        use crate::librarian::catalog::gc;

        struct FailingEmbedder;
        #[async_trait::async_trait]
        impl codescout_embed::Embedder for FailingEmbedder {
            fn dimensions(&self) -> usize {
                4
            }
            async fn embed(&self, _texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
                anyhow::bail!("connection refused")
            }
        }

        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        std::fs::write(root.join("docs/specs/a.md"), "# A\nbody\n").unwrap();
        std::fs::write(root.join("docs/specs/b.md"), "# B\nbody\n").unwrap();

        let rules =
            load_rules("[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n").unwrap();
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: root.to_path_buf(),
            })
            .with_rules(rules)
            .with_embedding(std::sync::Arc::new(
                crate::librarian::embedding::EmbeddingService::new(std::sync::Arc::new(
                    FailingEmbedder,
                )),
            ))
            .with_artifact_store(std::sync::Arc::new(InMemoryArtifactStore::default()))
            .build();

        let v = call(&ctx, json!({})).await.unwrap();
        assert_eq!(
            v["embed_error_count"].as_u64().unwrap(),
            2,
            "test setup sanity"
        );

        let cat = ctx.catalog.lock();
        let count = gc::get_meta(&cat.conn, "last_reindex_embed_error_count").unwrap();
        assert_eq!(
            count.as_deref(),
            Some("2"),
            "the embed failure count must survive past the call, in catalog_meta"
        );
        let sample = gc::get_meta(&cat.conn, "last_reindex_embed_errors_sample")
            .unwrap()
            .expect("sample marker must be written alongside the count");
        let parsed: Vec<String> = serde_json::from_str(&sample).unwrap();
        assert_eq!(
            parsed.len(),
            2,
            "both failures' messages must be sampled: {parsed:?}"
        );
    }

    /// A fixed embedder must clear the marker, not just stop adding to it — a
    /// stuck-true degraded flag would misreport a healthy catalog forever, same
    /// invariant as `sync_project_clears_a_previously_recorded_skip_count_on_a_clean_run`
    /// in `src/retrieval/sync.rs` for the sibling code-index bug.
    #[tokio::test]
    async fn a_clean_reindex_after_a_failure_clears_the_persisted_marker() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
        use crate::librarian::catalog::gc;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;

        struct FlakyEmbedder(Arc<AtomicBool>);
        #[async_trait::async_trait]
        impl codescout_embed::Embedder for FlakyEmbedder {
            fn dimensions(&self) -> usize {
                4
            }
            async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
                if self.0.load(Ordering::SeqCst) {
                    anyhow::bail!("connection refused")
                } else {
                    Ok(texts.iter().map(|_| vec![0.0f32; 4]).collect())
                }
            }
        }

        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        std::fs::write(root.join("docs/specs/a.md"), "# A\nbody\n").unwrap();

        let rules =
            load_rules("[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n").unwrap();
        let should_fail = Arc::new(AtomicBool::new(true));
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: root.to_path_buf(),
            })
            .with_rules(rules)
            .with_embedding(std::sync::Arc::new(
                crate::librarian::embedding::EmbeddingService::new(std::sync::Arc::new(
                    FlakyEmbedder(should_fail.clone()),
                )),
            ))
            .with_artifact_store(std::sync::Arc::new(InMemoryArtifactStore::default()))
            .build();

        call(&ctx, json!({})).await.unwrap();
        {
            let cat = ctx.catalog.lock();
            assert_eq!(
                gc::get_meta(&cat.conn, "last_reindex_embed_error_count")
                    .unwrap()
                    .as_deref(),
                Some("1"),
                "marker must be set after the failing run"
            );
        }

        should_fail.store(false, Ordering::SeqCst);
        call(&ctx, json!({})).await.unwrap();

        let cat = ctx.catalog.lock();
        assert_eq!(
            gc::get_meta(&cat.conn, "last_reindex_embed_error_count")
                .unwrap()
                .as_deref(),
            Some("0"),
            "a clean run must reset the marker, not just leave it stuck at the last failure"
        );
    }

    #[tokio::test]
    async fn indexes_two_files_one_unknown() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();

        // Create 2 fixture .md files
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        std::fs::write(
            root.join("docs/specs/auth.md"),
            "---\ntitle: Auth Spec\n---\nbody\n",
        )
        .unwrap();
        std::fs::write(root.join("README.md"), "# README\n").unwrap();

        // Rules match only docs/specs/*.md as "spec"; README.md stays "unknown"
        let rules_toml = "[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n";
        let ctx = mk_ctx(root.to_path_buf(), rules_toml);

        let v = call(&ctx, json!({})).await.unwrap();

        assert_eq!(
            v["added"].as_u64().unwrap(),
            2,
            "should index both .md files"
        );
        assert_eq!(
            v["unknown_count"].as_u64().unwrap(),
            1,
            "README.md should be unknown"
        );
    }

    /// M-B: the reclaim reporting reaches the TOOL response, not just `IndexReport`: the three
    /// ids/counts and the note, with the note saying the kept rows were KEPT, not removed. A rename
    /// of a response key, or dropping the accumulation, would leave every indexer-level test green.
    #[cfg(unix)]
    #[tokio::test]
    async fn reindex_response_reports_reclaimed_and_kept_escaping_rows() {
        use crate::librarian::catalog::artifact::TestArtifactRowBuilder;
        let outside = TempDir::new().unwrap();
        std::fs::write(outside.path().join("plain.md"), "---\ntitle: P\n---\nb\n").unwrap();
        std::fs::write(outside.path().join("rich.md"), "---\ntitle: R\n---\nb\n").unwrap();
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::os::unix::fs::symlink(outside.path(), root.join("docs")).unwrap();
        let rules_toml = "[[rule]]\nglob = \"**/*.md\"\nkind = \"doc\"\n";
        let ctx = mk_ctx(root.to_path_buf(), rules_toml);
        let mut ids = Vec::new();
        for name in ["plain", "rich"] {
            let path = root.join(format!("docs/{name}.md"));
            let id = crate::librarian::ids::artifact_id_from_abs(&path);
            crate::librarian::catalog::artifact::upsert(
                &ctx.catalog.lock(),
                &TestArtifactRowBuilder::new(&id)
                    .with_abs_path(&path)
                    .with_kind("doc")
                    .with_status("draft")
                    .build(),
            )
            .unwrap();
            ids.push(id);
        }
        let (plain, rich) = (ids[0].clone(), ids[1].clone());
        crate::librarian::catalog::augmentation::upsert(
            &ctx.catalog.lock(),
            &crate::librarian::catalog::augmentation::AugmentationRow {
                artifact_id: rich.clone(),
                prompt: "p".into(),
                params: "{}".into(),
                last_refreshed_at: None,
                refresh_count: 0,
                created_at: "2026-08-01T00:00:00Z".into(),
                updated_at: "2026-08-01T00:00:00Z".into(),
                render_template: None,
                params_schema: None,
                append_mode: false,
                history_cap: None,
                entry_collection: None,
                refreshed_at_commit: None,
            },
        )
        .unwrap();

        let v = call(&ctx, json!({})).await.unwrap();

        assert_eq!(v["reclaimed_escaping"].as_u64(), Some(1), "{v}");
        assert_eq!(v["reclaimed_escaping_ids"], json!([plain]), "{v}");
        assert_eq!(v["escaping_kept_ids"], json!([rich]), "{v}");
        let note = v["escaping_note"]
            .as_str()
            .expect("a note when rows were reclaimed or kept");
        assert!(note.contains("KEPT"), "{note}");
        assert!(!note.contains("graft"), "no verb folds a kept row: {note}");
    }
    /// The kept-vanished report reaches the TOOL response: the ids, the paths, the count of removals
    /// left at zero, and a note that says the row was KEPT. Dropping the accumulation or renaming a
    /// key would leave every indexer-level test green.
    #[tokio::test]
    async fn reindex_response_reports_a_kept_vanished_row() {
        use crate::librarian::catalog::events::TestEventRowBuilder;
        let tmp = TempDir::new().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        std::fs::write(root.join("docs/specs/a.md"), "# a\n").unwrap();
        let ctx = mk_ctx(
            root.clone(),
            "[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n",
        );
        call(&ctx, json!({})).await.unwrap();
        let id = crate::librarian::ids::artifact_id_from_abs(&root.join("docs/specs/a.md"));
        crate::librarian::catalog::events::insert(
            &ctx.catalog.lock(),
            &TestEventRowBuilder::new(&id, "note")
                .with_id("e-history")
                .with_payload("{\"text\":\"local history\"}")
                .build(),
        )
        .unwrap();
        std::fs::rename(root.join("docs/specs/a.md"), root.join("docs/specs/a2.md")).unwrap();

        let v = call(&ctx, json!({})).await.unwrap();

        assert_eq!(v["vanished_kept_ids"], json!([id]), "{v}");
        assert_eq!(v["removed"].as_u64(), Some(0), "{v}");
        assert!(
            v["vanished_kept_paths"][0]
                .as_str()
                .is_some_and(|p| p.ends_with("docs/specs/a.md")),
            "{v}"
        );
        let note = v["vanished_kept_note"]
            .as_str()
            .expect("a note when a vanished row was kept");
        assert!(note.contains("KEPT"), "{note}");
        assert!(!note.contains("graft"), "no verb folds a kept row: {note}");
    }

    /// The control: a root where nothing vanished has an empty id list and a null note.
    #[tokio::test]
    async fn reindex_response_has_no_vanished_note_when_nothing_vanished() {
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("a.md"), "# a\n").unwrap();
        let ctx = mk_ctx(
            tmp.path().to_path_buf(),
            "[[rule]]\nglob = \"**/*.md\"\nkind = \"doc\"\n",
        );

        let v = call(&ctx, json!({})).await.unwrap();

        assert_eq!(v["vanished_kept_ids"], json!([]), "{v}");
        assert!(v["vanished_kept_note"].is_null(), "{v}");
    }

    /// The control: a root with no escaping rows has a null note and empty id lists.
    #[tokio::test]
    async fn reindex_response_has_no_escaping_note_when_nothing_escapes() {
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("a.md"), "# a\n").unwrap();
        let ctx = mk_ctx(
            tmp.path().to_path_buf(),
            "[[rule]]\nglob = \"**/*.md\"\nkind = \"doc\"\n",
        );

        let v = call(&ctx, json!({})).await.unwrap();

        assert_eq!(v["reclaimed_escaping"].as_u64(), Some(0));
        assert_eq!(v["reclaimed_escaping_ids"], json!([]));
        assert_eq!(v["escaping_kept_ids"], json!([]));
        assert!(v["escaping_note"].is_null());
    }

    /// `restore_declared_augmentations` attaches a shape from the sidecar a document DECLARES. A
    /// declared `../outside.yaml` was opened and its `prompt:` became a catalog row; and a parse
    /// failure echoed the file's content into `errors`. Refused now, naming the declared path and
    /// not the content. The control: an in-repo declared sidecar is still restored.
    #[test]
    fn a_declared_sidecar_outside_the_repo_is_neither_attached_nor_echoed() {
        use crate::librarian::catalog::artifact::{self, TestArtifactRowBuilder};
        const TOKEN: &str = "ghp_FAKE_TOKEN_DO_NOT_ECHO";
        let base = tempfile::tempdir().unwrap();
        let repo = base.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("docs/augmentations")).unwrap();
        std::fs::write(base.path().join("secret.yaml"), format!("{TOKEN}\n")).unwrap();
        std::fs::write(base.path().join("shape.yaml"), "prompt: OUTSIDE-PROMPT\n").unwrap();
        std::fs::write(repo.join("docs/augmentations/ok.yaml"), "prompt: IN-REPO\n").unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        for (name, decl) in [
            ("bad1", "../secret.yaml"),
            ("bad2", "../shape.yaml"),
            ("good", "docs/augmentations/ok.yaml"),
        ] {
            let p = repo.join(format!("{name}.md"));
            std::fs::write(
                &p,
                format!("---\nkind: tracker\nexpects_augmentation: {decl}\n---\n\n# {name}\n"),
            )
            .unwrap();
            artifact::upsert(
                &cat,
                &TestArtifactRowBuilder::new(name)
                    .with_abs_path(&p)
                    .with_kind("tracker")
                    .build(),
            )
            .unwrap();
        }

        let (restored, errors) = restore_declared_augmentations(&cat, std::slice::from_ref(&repo));

        assert_eq!(
            restored, 1,
            "only the in-repo sidecar is attached: {errors:?}"
        );
        let joined = errors.join("\n");
        assert!(!joined.contains(TOKEN), "leaked file content: {joined}");
        assert_eq!(
            errors.len(),
            2,
            "both outside declarations are reported: {joined}"
        );
        let attached = |id: &str| {
            crate::librarian::catalog::augmentation::get(&cat, id)
                .unwrap()
                .map(|r| r.prompt)
        };
        assert_eq!(attached("good").as_deref(), Some("IN-REPO"));
        assert_eq!(
            attached("bad2"),
            None,
            "an outside shape must not become a row"
        );
    }

    /// The seeded tracker's path. Spelling is free here — the LOOKUPS normalise.
    ///
    /// The catalog stores `abs_path` in forward-slash form on every platform:
    /// `RepoPath` (src/util/fs.rs) is the write/storage type and guarantees no backslash
    /// byte, which is the invariant `doctor`'s `backslash_in_abs_path` check enforces. So
    /// a lookup must normalise the same way the writer did, and `aug_for` now does.
    ///
    /// Recorded because the obvious fix is the wrong one, and was tried: spelling this
    /// path with NATIVE separators (`join("docs").join("trackers")`) makes the Windows
    /// lookup ask for `C:\...\docs\trackers\t.md` against a stored
    /// `C:/.../docs/trackers/t.md` — further from matching, not closer. Native joins are
    /// right for touching the filesystem and wrong for addressing the catalog.
    fn tracker_path(root: &std::path::Path) -> std::path::PathBuf {
        root.join("docs/trackers/t.md")
    }

    /// Build a repo whose single tracker declares a sidecar, and write that sidecar.
    /// `.git` matters: the declared path is repo-relative and `lookup_git_root` is what
    /// resolves it, so without the marker the restore silently finds nothing.
    fn seed_sidecar_repo(root: &std::path::Path) {
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("docs/trackers")).unwrap();
        std::fs::write(
            tracker_path(root),
            "---\nkind: tracker\nstatus: active\n\
             expects_augmentation: docs/augmentations/t.yaml\n---\n\n# t\n",
        )
        .unwrap();
        crate::librarian::augmentation_sidecar::write(
            &root.join("docs/augmentations/t.yaml"),
            &crate::librarian::augmentation_sidecar::AugmentationSidecar {
                schema_version: 1,
                prompt: "committed prompt".into(),
                entry_collection: Some("rows".into()),
                params_schema: None,
                render_template: None,
                append_mode: false,
                history_cap: None,
                owner: None,
            },
        )
        .unwrap();
    }

    /// Look an augmentation up by path, normalising the way the WRITER does.
    ///
    /// `abs_path` is stored via `RepoPath`, i.e. forward-slash form on every platform, and
    /// this compares it as an exact string. Passing `to_string_lossy()` straight through
    /// therefore matched only where the native separator already IS `/` — green on Linux
    /// and macOS, and on Windows it asked for `C:\...\docs\trackers\t.md` against a stored
    /// `C:/.../docs/trackers/t.md`, so the row read as absent: `row must exist`, on three
    /// tests, on all three Windows lanes and wine (CI runs 33433055755 and 33435797552).
    fn aug_for(
        cat: &Catalog,
        abs: &std::path::Path,
    ) -> Option<crate::librarian::catalog::augmentation::AugmentationRow> {
        let id: String = cat
            .conn
            .query_row(
                "SELECT id FROM artifact WHERE abs_path = ?1",
                [crate::util::fs::RepoPath::from(abs).as_str().to_string()],
                |r| r.get(0),
            )
            .ok()?;
        crate::librarian::catalog::augmentation::get(cat, &id)
            .ok()
            .flatten()
    }

    const TRACKER_RULES: &str = "[[rule]]\nglob = \"**/docs/trackers/*.md\"\nkind = \"tracker\"\n";

    #[tokio::test]
    async fn reindex_reattaches_a_declared_sidecar_when_the_row_is_absent() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        seed_sidecar_repo(root);
        let ctx = mk_ctx(root.to_path_buf(), TRACKER_RULES);

        let v = call(&ctx, json!({})).await.unwrap();
        assert_eq!(
            v["augmentations_restored"].as_u64().unwrap(),
            1,
            "the declared sidecar must be attached in the same run that indexed the \
             artifact — the fresh-clone case is exactly that one: {v}"
        );

        let cat = ctx.catalog.lock();
        let row = aug_for(&cat, &tracker_path(root)).expect("row must exist");
        assert_eq!(row.prompt, "committed prompt");
        assert_eq!(row.entry_collection.as_deref(), Some("rows"));
        assert_eq!(
            row.params, "{}",
            "params are data and must NOT travel — a restored tracker comes back working \
             and empty, never holding another machine's rows"
        );
    }

    /// The one that matters. `params` are live state that moves on independently of the
    /// committed shape, so a restore that behaved like a sync would silently destroy real
    /// work every time someone reindexed a machine whose tracker had advanced.
    ///
    /// Written as mutate-then-reindex rather than two fixtures, because the dangerous
    /// version of this code is indistinguishable from the correct one until a row that
    /// ALREADY EXISTS meets a sidecar that disagrees with it.
    #[tokio::test]
    async fn reindex_never_overwrites_a_live_augmentation() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        seed_sidecar_repo(root);
        let ctx = mk_ctx(root.to_path_buf(), TRACKER_RULES);
        let art = tracker_path(root);

        call(&ctx, json!({})).await.unwrap();

        // Simulate the tracker being used: params fill up, and the prompt is edited live.
        {
            let cat = ctx.catalog.lock();
            let mut row = aug_for(&cat, &art).unwrap();
            row.prompt = "locally edited prompt".into();
            row.params = r#"{"rows":[{"id":"R-1"}]}"#.into();
            crate::librarian::catalog::augmentation::upsert(&cat, &row).unwrap();
        }

        let v = call(&ctx, json!({})).await.unwrap();
        assert_eq!(
            v["augmentations_restored"].as_u64().unwrap(),
            0,
            "a row that already exists is not a restore candidate: {v}"
        );

        let cat = ctx.catalog.lock();
        let row = aug_for(&cat, &art).unwrap();
        assert_eq!(
            row.prompt, "locally edited prompt",
            "the committed sidecar must not clobber a live prompt"
        );
        assert_eq!(
            row.params, r#"{"rows":[{"id":"R-1"}]}"#,
            "and it must not clobber live params — this is the data-loss case"
        );
    }

    /// The bug, end to end, in one test: export on the machine that HAS the augmentation,
    /// then come up augmented on a catalog that never held it.
    ///
    /// `mk_ctx` builds a fresh in-memory catalog per call, so the second context on the same
    /// root is precisely the fresh-clone case — same files, no rows. Before this change that
    /// second catalog came up with the artifact present, its augmentation absent, and
    /// `reindex` reporting healthy; every documented `append_entry` / `entry_filter` call
    /// against it failed one caller at a time.
    ///
    /// What this adds over the unit tests, stated no more strongly than it can be shown:
    /// it exercises the COMPOSITION — export writes a sidecar, stamps a declaration,
    /// `parse_declaration` accepts that exact spelling, `lookup_git_root` resolves it, and
    /// the attach lands a usable row. Each link is pinned separately elsewhere; this is the
    /// only test that fails if two of them agree with their own unit test and not with each
    /// other. It is deliberately NOT claimed that some specific mutation escapes the unit
    /// suite and dies here — the path helpers are pinned together by
    /// `the_default_sidecar_name_is_injective_over_paths`, so the obvious candidate does
    /// not, and an unverified claim about one's own coverage is the failure this comment
    /// would otherwise be an example of.
    #[tokio::test]
    async fn a_catalog_that_never_held_the_augmentation_comes_up_augmented() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("docs/trackers")).unwrap();
        // No declaration and no sidecar — the state every augmented tracker was in.
        std::fs::write(
            tracker_path(root),
            "---\nkind: tracker\nstatus: active\n---\n\n# t\n",
        )
        .unwrap();

        // --- machine A: has the row, exports it -------------------------------------
        let a = mk_ctx(root.to_path_buf(), TRACKER_RULES);
        call(&a, json!({})).await.unwrap();
        {
            let cat = a.catalog.lock();
            let id: String = cat
                .conn
                .query_row(
                    "SELECT id FROM artifact WHERE abs_path = ?1",
                    [crate::util::fs::RepoPath::from(&tracker_path(root))
                        .as_str()
                        .to_string()],
                    |r| r.get(0),
                )
                .unwrap();
            crate::librarian::catalog::augmentation::upsert(
                &cat,
                &crate::librarian::augmentation_sidecar::AugmentationSidecar {
                    schema_version: 1,
                    prompt: "the only copy of this prompt".into(),
                    entry_collection: Some("rows".into()),
                    params_schema: None,
                    render_template: Some("{{ rows | length }}".into()),
                    append_mode: true,
                    history_cap: Some(9),
                    owner: None,
                }
                .to_row(&id),
            )
            .unwrap();
        }
        let exported = crate::librarian::tools::doctor::call(
            &a,
            json!({
                "fix": "export_augmentations",
                "root": root.to_string_lossy(),
                "confirm": true,
            }),
        )
        .await
        .unwrap();
        assert_eq!(exported["totals"]["exported"], json!(1), "{exported:#?}");

        // --- machine B: never held the row ------------------------------------------
        let b = mk_ctx(root.to_path_buf(), TRACKER_RULES);
        let v = call(&b, json!({})).await.unwrap();
        assert_eq!(
            v["augmentations_restored"].as_u64().unwrap(),
            1,
            "a catalog that never held this augmentation must come up with it: {v}"
        );

        let cat = b.catalog.lock();
        let row = aug_for(&cat, &tracker_path(root))
            .expect("the augmentation must exist on the second catalog");
        assert_eq!(row.prompt, "the only copy of this prompt");
        assert_eq!(row.entry_collection.as_deref(), Some("rows"));
        assert_eq!(row.render_template.as_deref(), Some("{{ rows | length }}"));
        assert!(row.append_mode);
        assert_eq!(row.history_cap, Some(9));
        assert_eq!(
            row.params, "{}",
            "shape travels, data does not — the restored tracker is working and empty"
        );
    }

    #[tokio::test]
    async fn force_wipes_then_reindexes() {
        // History (kept verbatim — see bug-tracker #7 / F-9):
        //   pre-bug-tracker-#7 → force=true issued a destructive DELETE +
        //     re-INSERT; expected added=1, unchanged=0.
        //   commit d482ca8a → DELETE removed; force=true was a no-op
        //     pending proper plumbing.
        //   task #31 → force_rewalk plumbed through index_repo_sync;
        //     force=true now bypasses the hash-equal early-return, so the
        //     row is re-walked → upsert path → counts as updated (not added).
        //
        // Today's expectation: force=true on an existing-unchanged file →
        // updated=1, added=0, unchanged=0.
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(root.join("docs/a.md"), "# A\n").unwrap();

        let ctx = mk_ctx(
            root.to_path_buf(),
            "[[rule]]\nglob = \"**/*.md\"\nkind = \"doc\"\n",
        );

        // First index
        call(&ctx, json!({})).await.unwrap();

        // Second index without force → unchanged (hash matches)
        let v2 = call(&ctx, json!({})).await.unwrap();
        assert_eq!(v2["unchanged"].as_u64().unwrap(), 1);
        assert_eq!(v2["added"].as_u64().unwrap(), 0);

        // Third index with force=true → re-walks regardless of hash,
        // re-runs the upsert → counts as updated (id pre-existed).
        let v3 = call(&ctx, json!({"force": true})).await.unwrap();
        assert_eq!(v3["updated"].as_u64().unwrap(), 1);
        assert_eq!(v3["added"].as_u64().unwrap(), 0);
        assert_eq!(v3["unchanged"].as_u64().unwrap(), 0);
    }

    fn mk_ctx_with_project(tmp_root: std::path::PathBuf, project_subdir: &str) -> ToolContext {
        TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: tmp_root.clone(),
            })
            .with_rules(
                crate::librarian::classify::load_rules(
                    "[[rule]]\nglob = \"**/*.md\"\nkind = \"doc\"\n",
                )
                .unwrap(),
            )
            .with_current_project(Arc::new(
                crate::librarian::current_project::CurrentProject {
                    abs_path: tmp_root.join(project_subdir),
                    git_root: tmp_root.clone(),
                    main_root: None,
                    umbrella: None,
                },
            ))
            .build()
    }

    /// **Fix (c) has to reach an OBSERVER, not merely exist on an `IndexReport`.**
    /// A count nothing renders is exactly as informative as no count — which is
    /// the state this replaces, where 53% of a corpus was invisible to semantic
    /// search and no number anywhere said so.
    ///
    /// The absorbing state is INDUCED here by removing the chunk rows rather than
    /// by racing the stamp/gate ordering, and that is deliberate: the bug file
    /// records the ENTRY path as unestablished (`unverified: "The ENTRY path is
    /// not established"`), while the resulting STATE — content stamped as seen, no
    /// chunk rows, no requeue — is measured and exact. This asserts about the
    /// half that is known.
    ///
    /// Both branches are covered, because `null` and a number are different
    /// claims: a run with no embedder must say it did not measure, and must not
    /// report `0`, which reads as a clean corpus.
    #[tokio::test]
    async fn a_reindex_reports_artifacts_it_can_never_embed() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;

        struct OkEmbedder;
        #[async_trait::async_trait]
        impl codescout_embed::Embedder for OkEmbedder {
            fn dimensions(&self) -> usize {
                4
            }
            async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
                Ok(texts.iter().map(|_| vec![1.0, 0.0, 0.0, 0.0]).collect())
            }
        }
        fn rules() -> Vec<crate::librarian::classify::CompiledRule> {
            crate::librarian::classify::load_rules("[[rule]]\nglob = \"**/*.md\"\nkind = \"doc\"\n")
                .unwrap()
        }

        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::write(root.join("note.md"), "# Note\n\nbody\n").unwrap();

        // No embedder — the run measured nothing, and must say that rather than 0.
        let bare = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: root.to_path_buf(),
            })
            .with_rules(rules())
            .build();
        let v0 = call(&bare, json!({})).await.unwrap();
        assert!(
            v0["vectorless"].is_null(),
            "a run with embeddings off measured nothing: {v0}"
        );
        assert!(v0["vectorless_note"]
            .as_str()
            .unwrap()
            .contains("not measured"));

        // With an embedder the artifact is queued, so its chunk rows exist.
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: root.to_path_buf(),
            })
            .with_rules(rules())
            .with_embedding(Arc::new(
                crate::librarian::embedding::EmbeddingService::new(Arc::new(OkEmbedder)),
            ))
            .with_artifact_store(Arc::new(InMemoryArtifactStore::default()))
            .build();
        let v1 = call(&ctx, json!({})).await.unwrap();
        assert_eq!(
            v1["vectorless"].as_u64().unwrap(),
            0,
            "freshly queued and embedded: {v1}"
        );
        assert!(v1["vectorless_note"]
            .as_str()
            .unwrap()
            .contains("every indexed artifact has a vector"));

        // Induce the absorbing state: chunk rows gone, file content unchanged.
        {
            let cat = ctx.catalog.lock();
            cat.conn.execute("DELETE FROM artifact_chunk", []).unwrap();
        }
        let v2 = call(&ctx, json!({})).await.unwrap();
        assert_eq!(
            v2["unchanged"].as_u64().unwrap(),
            1,
            "the row is unchanged, which is exactly what traps it"
        );
        assert_eq!(
            v2["embedded"].as_u64().unwrap(),
            0,
            "and nothing was re-queued"
        );
        assert_eq!(
            v2["vectorless"].as_u64().unwrap(),
            1,
            "THE POINT: `unchanged: 1, embedded: 0` is also what a perfectly healthy \
             no-op reindex reports. Only this field separates the two, and before it \
             existed nothing did: {v2}"
        );
        // THE NOTE MUST NAME A REMEDY THAT WORKS, not merely a remedy.
        //
        // This assertion used to be `.contains("reembed=true")`, with the comment "the note
        // must name the ESCAPE, not only the condition". The instinct was right and the value
        // was wrong: `reembed=true` requeues EXISTING chunk rows, and this population's defect
        // is the absence of chunk rows, so the two objects never meet. Running it end to end
        // 2026-09-07 gave `embedded: 28881, embed_error_count: 0, vectorless: 10` -- unchanged,
        // ~8 minutes, note repeated verbatim. The test passed throughout, because it checked
        // that AN escape was named rather than that the named escape reaches this state.
        //
        // The note predates its own correction by 14 minutes: 98eb5adc (22:23:49) added the
        // count and this text; 488192e8 (22:37:48) added `backfill_chunk_vectors`, in a commit
        // whose subject is this note's own phrase -- "escapes the indexer's absorbing state".
        // docs/issues/archive/2026-09-07-vectorless-note-prescribes-a-reembed-that-cannot-reach-it.md
        //
        // Two assertions, because either alone is satisfiable by the wrong text: the first
        // reds if the working escape is dropped, the second if the broken one comes back.
        // Pinning the whole sentence would red on every rewording and is deliberately avoided.
        let note = v2["vectorless_note"].as_str().unwrap();
        assert!(
            note.contains("backfill-chunks"),
            "the note must name the escape that WORKS: {note}"
        );
        assert!(
            !note.contains("Escape it with librarian"),
            "the note must not prescribe reembed=true as the escape -- it cannot reach a \
             population that has no chunk rows: {note}"
        );
    }

    #[tokio::test]
    async fn project_scope_walks_only_subdir() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("p1/docs")).unwrap();
        std::fs::create_dir_all(root.join("p2/docs")).unwrap();
        std::fs::write(root.join("p1/docs/a.md"), "# A\n").unwrap();
        std::fs::write(root.join("p2/docs/b.md"), "# B\n").unwrap();

        let ctx = mk_ctx_with_project(root.to_path_buf(), "p1");

        let v = call(&ctx, json!({})).await.unwrap();

        assert_eq!(v["added"].as_u64().unwrap(), 1, "only p1/docs/a.md indexed");
        assert_eq!(v["scope"].as_str().unwrap(), "project");
        let targets = v["targets"].as_array().unwrap();
        assert_eq!(targets.len(), 1);
        let target = targets[0].as_str().unwrap();
        assert!(
            target.ends_with("p1"),
            "target should end with p1, got: {target}"
        );
    }

    // Task 6, required test 5/6: the reindex fold-in export must target the
    // current project's git_root (via `project_root`), never its `abs_path`
    // when the current project is a sub-project inside a larger repo.
    // Mutation this catches: reverting `project_root` to read `cp.abs_path`
    // (or to fall back to `ctx.workspace.roots.first()`) instead of
    // `cp.main_root.unwrap_or(cp.git_root)` — the shard directory would then
    // land at `root/p1/.codescout/audit` instead of `root/.codescout/audit`,
    // and a later reindex of a sibling sub-project would never find it.
    #[tokio::test]
    async fn audit_export_targets_the_repo_root_not_the_sub_projects_abs_path() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("p1/docs")).unwrap();
        std::fs::write(root.join("p1/docs/a.md"), "# A\n").unwrap();
        // Ruling 18 (task-6 round-3 review): the fold-in export is gated on the
        // destination repo's own opt-in — without this file the call would be
        // skipped entirely and `exported` would stay 0 regardless of whether
        // `project_root` resolves correctly, defeating this test's own point.
        std::fs::write(
            root.join(".gitattributes"),
            ".codescout/audit/*.jsonl merge=union\n",
        )
        .unwrap();

        let ctx = mk_ctx_with_project(root.to_path_buf(), "p1");

        let v = call(&ctx, json!({})).await.unwrap();

        let exported = v["audit_export"]["exported"].as_u64().unwrap_or(0);
        assert!(exported >= 1, "{v}");
        assert!(
            root.join(".codescout").join("audit").is_dir(),
            "the shard must land at the git root"
        );
        assert!(
            !root.join("p1").join(".codescout").join("audit").exists(),
            "export must never use the sub-project's abs_path as its destination"
        );
    }

    // Ruling 18 (task-6 round-3 review): the automatic fold-in export must NOT
    // write into a repo that has not declared `merge=union` for the shard
    // path — writing anyway would arm the very branch-merge conflict the
    // attribute exists to prevent, in the one path (automatic, every-reindex)
    // where nobody reviews the individual write. Mutation this catches:
    // dropping the `gitattributes_declares_shard_union` guard from the
    // `Some(root)` match arm — this test's directory would then gain a
    // `.codescout/audit/` the same way the opted-in sibling test does.
    #[tokio::test]
    async fn audit_export_is_skipped_when_the_repo_has_not_opted_in_via_gitattributes() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("p1/docs")).unwrap();
        std::fs::write(root.join("p1/docs/a.md"), "# A\n").unwrap();
        // Deliberately no `.gitattributes` at all.

        let ctx = mk_ctx_with_project(root.to_path_buf(), "p1");
        let v = call(&ctx, json!({})).await.unwrap();

        assert!(
            v["audit_export"]["skipped"].is_string(),
            "must report a skip, not attempt the export: {v}"
        );
        assert!(
            !root.join(".codescout").join("audit").exists(),
            "no shard directory may be created for a repo that has not opted in"
        );
    }

    #[tokio::test]
    async fn project_scope_force_does_not_nuke_sibling_rows() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("p1/docs")).unwrap();
        std::fs::create_dir_all(root.join("p2/docs")).unwrap();
        std::fs::write(root.join("p1/docs/a.md"), "# A\n").unwrap();
        std::fs::write(root.join("p2/docs/b.md"), "# B\n").unwrap();

        // First, index everything (scope=all)
        let ctx_all = mk_ctx(
            root.to_path_buf(),
            "[[rule]]\nglob = \"**/*.md\"\nkind = \"doc\"\n",
        );
        call(&ctx_all, json!({"scope": "all"})).await.unwrap();
        let total_before: i64 = ctx_all
            .catalog
            .lock()
            .conn
            .query_row("SELECT COUNT(*) FROM artifact", [], |r| r.get(0))
            .unwrap();
        assert_eq!(total_before, 2);

        // Reuse same catalog for project-scoped force reindex from p1
        let ctx_p1 = ToolContext {
            lsp: crate::lsp::MockLspProvider::with_client(crate::lsp::MockLspClient::default()),
            catalog: ctx_all.catalog.clone(),
            workspace: ctx_all.workspace.clone(),
            rules: ctx_all.rules.clone(),
            temp_guard: ctx_all.temp_guard.clone(),
            progress: None,
            derived: crate::librarian::tools::DerivedSource::Absent,
            tool_timeout_secs: crate::config::project::DEFAULT_TOOL_TIMEOUT_SECS,
            write_lock_timeout_secs: crate::config::project::DEFAULT_WRITE_LOCK_TIMEOUT_SECS,
            embedding: None,
            artifact_store: None,
            derived_vectors: None,
            current_project: Some(Arc::new(
                crate::librarian::current_project::CurrentProject {
                    abs_path: root.join("p1"),
                    git_root: root.to_path_buf(),
                    main_root: None,
                    umbrella: None,
                },
            )),
        };
        call(&ctx_p1, json!({"force": true})).await.unwrap();

        let total_after: i64 = ctx_p1
            .catalog
            .lock()
            .conn
            .query_row("SELECT COUNT(*) FROM artifact", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            total_after, 2,
            "p2 row must survive a project-scoped force reindex of p1"
        );

        // Forward-slash LIKE pattern — catalog stores abs_paths in forward-slash
        // form (artifact::upsert via to_forward_slash); a native-separator pattern
        // would not match any rows on Windows.
        let p2_pattern = format!("%{}/p2/%", crate::util::fs::RepoPath::from(root));
        let p2_count: i64 = ctx_p1
            .catalog
            .lock()
            .conn
            .query_row(
                "SELECT COUNT(*) FROM artifact WHERE abs_path LIKE ?1",
                rusqlite::params![p2_pattern],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(p2_count, 1);
    }

    #[tokio::test]
    async fn project_scope_errors_without_current_project() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf(), "");
        let err = call(&ctx, json!({"scope": "project"})).await.unwrap_err();
        assert!(err.to_string().contains("scope=project"));
    }

    #[tokio::test]
    async fn defaults_to_all_when_no_current_project() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::write(root.join("a.md"), "# A\n").unwrap();
        let ctx = mk_ctx(root.to_path_buf(), "");
        let v = call(&ctx, json!({})).await.unwrap();
        assert_eq!(v["scope"].as_str().unwrap(), "all");
        assert_eq!(v["added"].as_u64().unwrap(), 1);
    }
    #[tokio::test]
    async fn a_reindex_of_a_linked_worktree_names_the_root_it_skipped() {
        // f4f0929b: the tool answered `added: 0, updated: 0, removed: 0, unchanged: 0` with
        // `unknown_sample_note: "complete"` for a root it had deliberately not walked, which
        // reads exactly like an empty root and made a file created in a worktree permanently
        // unfindable with nothing saying why. The response must name the skipped root.
        let tmp = TempDir::new().unwrap();
        let main = tmp.path().join("main");
        let wt = tmp.path().join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::create_dir_all(main.join(".git/worktrees/feat")).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}/.git/worktrees/feat\n", main.display()),
        )
        .unwrap();
        std::fs::write(wt.join("a.md"), "# A\n").unwrap();
        let ctx = mk_ctx(wt.clone(), "");

        let v = call(&ctx, json!({})).await.unwrap();

        assert_eq!(
            v["added"].as_u64().unwrap(),
            0,
            "the worktree is not walked"
        );
        let skipped = v["skipped_roots"]
            .as_array()
            .expect("the response must carry skipped_roots, even when it is the only evidence");
        assert_eq!(
            skipped.len(),
            1,
            "exactly the one root was skipped: {skipped:?}"
        );
        assert_eq!(
            skipped[0]["root"].as_str().unwrap(),
            wt.display().to_string()
        );
        assert!(
            skipped[0]["reason"]
                .as_str()
                .unwrap()
                .contains("linked git worktree"),
            "the entry must say why: {:?}",
            skipped[0]
        );
    }

    #[tokio::test]
    async fn a_reindex_that_walks_every_root_reports_no_skipped_roots() {
        // Control for the test above, and the guard for the opposite change: an always-populated
        // field would satisfy it. Present and EMPTY, so a caller can tell "nothing skipped" from
        // a build that predates the field.
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("a.md"), "# A\n").unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf(), "");

        let v = call(&ctx, json!({})).await.unwrap();

        assert_eq!(
            v["added"].as_u64().unwrap(),
            1,
            "the root really was walked"
        );
        assert_eq!(v["skipped_roots"], json!([]));
    }

    #[tokio::test]
    async fn reindex_refuses_temp_root_into_real_catalog() {
        // Catalog outside the guard's temp root; workspace root under it. With no current
        // project, reindex defaults to scope=All and walks the workspace roots — so the
        // guard fires on the temp root before any file walk. (No rules / fixtures needed:
        // the refusal happens before classification.)
        //
        // Both dirs are physically under the OS temp dir; `synthetic_temp` explains why the
        // guard's notion of temp is injected rather than inherited.
        let (_scratch, env, inside, outside) =
            crate::librarian::tools::temp_write_guard::synthetic_temp();
        let cat = Catalog::open(&outside.join("catalog.db")).unwrap();
        let ws = inside.join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        let ctx = TestToolContextBuilder::new(cat)
            .with_root(Root {
                name: "r".into(),
                path: ws,
            })
            .with_temp_guard(env)
            .build();

        let err = call(&ctx, json!({})).await.expect_err(
            "reindexing a temp root into a real (outside-temp) catalog must be refused",
        );
        assert!(
            err.to_string().contains("temp dir"),
            "unexpected error: {err}"
        );
    }

    #[tokio::test]
    async fn reindex_backfills_commits_table() {
        use std::process::Command;

        let tmp = TempDir::new().unwrap();
        let repo_path = tmp.path().join("r1");
        std::fs::create_dir_all(&repo_path).unwrap();

        let run = |args: &[&str], cwd: &std::path::Path| {
            Command::new("git")
                .args(args)
                .current_dir(cwd)
                .output()
                .unwrap()
        };

        // git init (plain — avoid -b flag for older git compatibility)
        run(&["init", "-q"], &repo_path);
        run(&["config", "user.email", "test@test.com"], &repo_path);
        run(&["config", "user.name", "Test User"], &repo_path);

        // 3 commits
        for i in 1..=3u32 {
            std::fs::write(repo_path.join("f.md"), format!("v{i}")).unwrap();
            run(&["add", "."], &repo_path);
            run(&["commit", "-q", "-m", &format!("c{i}")], &repo_path);
        }

        // Build a ToolContext pointing at this repo as "r1"
        let rules = crate::librarian::classify::load_rules("").unwrap();
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r1".into(),
                path: repo_path.clone(),
            })
            .with_rules(rules)
            .build();

        // Run reindex — this should backfill the commits table
        call(&ctx, json!({})).await.unwrap();

        // Assert 3 rows in commits table for "r1"
        let n: i64 = {
            let cat = ctx.catalog.lock();
            cat.conn
                .query_row(
                    "SELECT COUNT(*) FROM commits WHERE git_root=?1",
                    rusqlite::params![crate::util::fs::RepoPath::from(&repo_path)],
                    |r| r.get(0),
                )
                .unwrap()
        };
        assert_eq!(n, 3, "should have 3 commit rows");

        // newest commit = highest topo_order = 2 (0-indexed: c1=0, c2=1, c3=2)
        let max_order: i64 = {
            let cat = ctx.catalog.lock();
            cat.conn
                .query_row(
                    "SELECT MAX(topo_order) FROM commits WHERE git_root=?1",
                    rusqlite::params![crate::util::fs::RepoPath::from(&repo_path)],
                    |r| r.get(0),
                )
                .unwrap()
        };
        assert_eq!(max_order, 2, "newest commit should have topo_order=2");

        // topo_order is monotonically increasing (all distinct 0,1,2)
        let min_order: i64 = {
            let cat = ctx.catalog.lock();
            cat.conn
                .query_row(
                    "SELECT MIN(topo_order) FROM commits WHERE git_root=?1",
                    rusqlite::params![crate::util::fs::RepoPath::from(&repo_path)],
                    |r| r.get(0),
                )
                .unwrap()
        };
        assert_eq!(min_order, 0, "oldest commit should have topo_order=0");
    }
    // ---------------------------------------------------------------------------------------------
    // E5c Task 3: `reindex` at scope `umbrella` runs the derived phase per opted-in member (R4).
    // ---------------------------------------------------------------------------------------------

    /// A factory with one in-memory store per checkout root, recording which roots asked, and
    /// refusing the roots in `refuse`.
    struct PerRootFactory {
        stores: parking_lot::Mutex<
            Vec<(
                std::path::PathBuf,
                Arc<crate::librarian::derived_vectors::test_support::InMemoryDerivedStore>,
            )>,
        >,
        refuse: Vec<std::path::PathBuf>,
    }

    impl PerRootFactory {
        fn new(refuse: Vec<std::path::PathBuf>) -> Arc<Self> {
            Arc::new(Self {
                stores: parking_lot::Mutex::new(Vec::new()),
                refuse,
            })
        }

        fn roots(&self) -> Vec<std::path::PathBuf> {
            self.stores.lock().iter().map(|(r, _)| r.clone()).collect()
        }

        fn stored(&self, root: &std::path::Path) -> usize {
            self.stores
                .lock()
                .iter()
                .find(|(r, _)| r == root)
                .map_or(0, |(_, s)| s.chunk_ids().len())
        }
    }

    impl crate::librarian::derived_vectors::DerivedVectorsFactory for PerRootFactory {
        fn for_checkout(
            &self,
            root: &std::path::Path,
        ) -> anyhow::Result<Arc<dyn crate::librarian::derived_vectors::DerivedVectorStore>>
        {
            if self.refuse.iter().any(|r| r == root) {
                anyhow::bail!("the derived store of {} is unreadable", root.display());
            }
            let store = Arc::new(
                crate::librarian::derived_vectors::test_support::InMemoryDerivedStore::new(),
            );
            self.stores.lock().push((root.to_path_buf(), store.clone()));
            Ok(store)
        }
    }

    /// An umbrella `u` of `alpha` and `beta` (opted in, directories `a-dir` and `b-dir`) and
    /// `gamma` (not opted in), the session in `alpha`; an embedder and `factory` attached.
    fn umbrella_fixture(
        derived: bool,
        factory: Option<Arc<PerRootFactory>>,
        refuse: &[&str],
    ) -> (
        TempDir,
        ToolContext,
        Arc<PerRootFactory>,
        Vec<std::path::PathBuf>,
    ) {
        use crate::librarian::tools::find_derived::find_derived_tests::{
            base_of, in_umbrella, md, member, member_not_opted_in, umbrella_ctx,
        };
        let tmp = TempDir::new().unwrap();
        let base = base_of(&tmp);
        let doc = md("plan", "active", "A", "");
        let alpha = member(&base, "a-dir", "alpha", &[("docs/a.md", &doc)]);
        let beta = member(&base, "b-dir", "beta", &[("docs/b.md", &doc)]);
        let gamma = member_not_opted_in(&base, "g-dir", "gamma");
        let refused: Vec<_> = refuse.iter().map(|d| base.join(d)).collect();
        let factory = factory.unwrap_or_else(|| PerRootFactory::new(refused));
        let mut ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &beta, &gamma], &[], derived);
        ctx.embedding = Some(Arc::new(
            crate::librarian::embedding::EmbeddingService::new(
                crate::librarian::embedding::test_support::CountingEmbedder::new(4),
            ),
        ));
        ctx.derived_vectors = Some(factory.clone());
        (tmp, ctx, factory, vec![alpha, beta, gamma])
    }

    #[tokio::test]
    async fn an_umbrella_reindex_embeds_every_opted_in_member() {
        let (_tmp, ctx, factory, roots) = umbrella_fixture(true, None, &[]);
        let out = call(&ctx, json!({"scope": "umbrella"})).await.unwrap();
        let d = &out["derived_embed"];
        let members = d["members"].as_array().unwrap_or_else(|| panic!("{out}"));
        let names: Vec<&str> = members
            .iter()
            .map(|m| m["checkout"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["alpha", "beta"], "named by repo name: {d}");
        for m in members {
            let chunks = m["chunks"].as_u64().unwrap();
            assert!(chunks > 0, "{m}");
            assert_eq!(m["embedded"].as_u64().unwrap(), chunks, "{m}");
            assert_eq!(m["error_count"].as_u64().unwrap(), 0, "{m}");
        }
        assert_eq!(d["not_opted_in"], json!(["gamma"]), "{d}");
        let mut seen = factory.roots();
        seen.sort();
        let mut want = vec![roots[0].clone(), roots[1].clone()];
        want.sort();
        assert_eq!(
            seen, want,
            "the factory saw both opted-in member roots only"
        );
        assert!(factory.stored(&roots[0]) > 0 && factory.stored(&roots[1]) > 0);
        assert!(
            !d.to_string().contains('/'),
            "no path in derived_embed: {d}"
        );
    }

    #[tokio::test]
    async fn an_umbrella_reindex_with_no_opted_in_member_has_no_derived_embed() {
        use crate::librarian::tools::find_derived::find_derived_tests::{
            base_of, in_umbrella, member_not_opted_in, umbrella_ctx,
        };
        let tmp = TempDir::new().unwrap();
        let base = base_of(&tmp);
        let one = member_not_opted_in(&base, "one", "one");
        let two = member_not_opted_in(&base, "two", "two");
        let build = |derived: bool| {
            let mut ctx = umbrella_ctx(in_umbrella(&one), &[&one, &two], &[], derived);
            ctx.embedding = Some(Arc::new(
                crate::librarian::embedding::EmbeddingService::new(
                    crate::librarian::embedding::test_support::CountingEmbedder::new(4),
                ),
            ));
            ctx.derived_vectors = Some(PerRootFactory::new(vec![]));
            ctx
        };
        // E7e-1: no member has opted in, so a context that reads derived refuses; the
        // context that does not (`Absent`, the old arm) answers as it did, with no `derived_embed`.
        let err = call(&build(true), json!({"scope": "umbrella"}))
            .await
            .expect_err("no member has opted in");
        assert!(
            err.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
                .is_some_and(|e| e.message.contains("`one`") && e.message.contains("`two`")),
            "{err:#}"
        );
        let base_out = call(&build(false), json!({"scope": "umbrella"}))
            .await
            .unwrap();
        assert!(base_out.get("derived_embed").is_none(), "{base_out}");
    }

    #[tokio::test]
    async fn a_member_that_cannot_start_is_its_entrys_error() {
        let (_tmp, ctx, factory, roots) = umbrella_fixture(true, None, &["a-dir"]);
        let out = call(&ctx, json!({"scope": "umbrella"})).await.unwrap();
        let members = out["derived_embed"]["members"].as_array().unwrap();
        assert_eq!(members.len(), 2, "{out}");
        let alpha = &members[0];
        assert_eq!(alpha["checkout"], "alpha");
        assert_eq!(alpha["embedded"], 0, "{alpha}");
        assert_eq!(alpha["error_count"], 1, "{alpha}");
        assert!(
            alpha["errors"][0].as_str().unwrap().contains("did not run"),
            "{alpha}"
        );
        let beta = &members[1];
        assert_eq!(beta["checkout"], "beta");
        assert!(beta["embedded"].as_u64().unwrap() > 0, "{beta}");
        assert_eq!(beta["error_count"], 0, "{beta}");
        assert!(factory.stored(&roots[1]) > 0, "beta is embedded");
    }

    #[tokio::test]
    async fn scope_all_runs_no_derived_phase() {
        let (_tmp, ctx, factory, _roots) = umbrella_fixture(true, None, &[]);
        let out = call(&ctx, json!({"scope": "all"})).await.unwrap();
        assert!(out.get("derived_embed").is_none(), "{out}");
        assert!(factory.roots().is_empty(), "no store was asked for");
    }
}
