//! Fork-on-first-write for the worktree overlay. See
//! docs/superpowers/specs/2026-07-17-worktree-overlay-design.md §3.
//!
//! Wired into every mutating artifact handler (append_entry/update/
//! event_create/augment/link/delete/mv/create) — see the
//! `resolve_write_target`/`ensure_registration` call sites in
//! `librarian::tools::*`.

use anyhow::Result;
use serde_json::json;

use super::ToolContext;
use crate::librarian::catalog::{artifact, augmentation, events, links, worktree as reg, Catalog};
use crate::librarian::current_project::CurrentProject;
use crate::librarian::ids;
use crate::util::fs::RepoPath;

pub(crate) const FORK_EVENT_KIND: &str = "worktree_fork";
pub(crate) const LINEAGE_REL: &str = "worktree_of";

fn under(path: &str, root: &str) -> bool {
    path == root || path.starts_with(&format!("{root}/"))
}
/// True iff `row_abs_path` belongs to the MAIN checkout as seen from session `cp`:
/// the session is a worktree (`main_root.is_some()`), and the path is under
/// `main_root` but NOT under the worktree's own root. False for non-worktree
/// sessions, worktree-born rows (under the worktree root), and foreign-repo rows.
pub(crate) fn is_main_checkout_artifact(
    cp: &CurrentProject,
    row_abs_path: &std::path::Path,
) -> bool {
    let Some(main_root) = cp.main_root.as_ref() else {
        return false;
    };
    let main_s = RepoPath::from(main_root.as_path()).into_string();
    let wt_s = RepoPath::from(cp.git_root.as_path()).into_string();
    let row = RepoPath::from(row_abs_path).into_string();
    under(&row, &main_s) && !under(&row, &wt_s)
}

/// True iff the catalog records `row` as a fork of a main-checkout artifact: a
/// `worktree_of` lineage link, or a `worktree_fork` event ([`resolve_write_target`] writes
/// both). Needs no session: the records belong to the row, not to the caller.
pub(crate) fn has_fork_record(cat: &Catalog, row: &artifact::ArtifactRow) -> Result<bool> {
    if links::outgoing(cat, &row.id)?
        .iter()
        .any(|l| l.rel == LINEAGE_REL)
    {
        return Ok(true);
    }
    let forked: i64 = cat.conn.query_row(
        "SELECT COUNT(*) FROM events WHERE artifact_id = ?1 AND kind = ?2",
        rusqlite::params![row.id, FORK_EVENT_KIND],
        |r| r.get(0),
    )?;
    Ok(forked > 0)
}

/// True iff `row` is this worktree session's OVERLAY SHADOW of a main-checkout artifact:
/// the session is a worktree, the row sits under the worktree root, and the catalog
/// records its fork ([`has_fork_record`]).
///
/// [`is_main_checkout_artifact`] is false for such a row (its path is under the worktree),
/// so a guard that only asks that question lets a caller who names the shadow's id past a
/// rule that exists for the main row. A ledger BORN in the worktree has neither record,
/// has no main twin to collide with, and is not a shadow.
///
/// Scope: only WORKTREE sessions are covered (`cp.main_root` is `Some`); for any other
/// session this returns `false` without looking at the row. Callers that must refuse a
/// shadow whatever the session (a main-checkout session, a call with no current project)
/// ask [`has_fork_record`] directly.
pub(crate) fn is_worktree_shadow(
    cat: &Catalog,
    cp: &CurrentProject,
    row: &artifact::ArtifactRow,
) -> Result<bool> {
    if cp.main_root.is_none() {
        return Ok(false);
    }
    let wt_s = RepoPath::from(cp.git_root.as_path()).into_string();
    let row_s = RepoPath::from(row.abs_path.as_path()).into_string();
    if !under(&row_s, &wt_s) {
        return Ok(false);
    }
    has_fork_record(cat, row)
}

/// Best-effort branch name: worktree `.git` file → gitdir → `<gitdir>/HEAD`
/// → `ref: refs/heads/<branch>`. Filesystem-only, like current_project.rs.
fn read_branch(worktree_root: &std::path::Path) -> Option<String> {
    let gitfile = crate::util::fs::read_git_pointer(&worktree_root.join(".git"))?;
    let gitdir = gitfile.strip_prefix("gitdir:")?.trim();
    let head = crate::util::fs::read_git_pointer(&std::path::Path::new(gitdir).join("HEAD"))?;
    head.trim()
        .strip_prefix("ref: refs/heads/")
        .map(String::from)
}

/// Upsert the durable registration for a worktree session. No-op otherwise.
pub(crate) fn ensure_registration(cat: &Catalog, cp: &CurrentProject) -> Result<()> {
    let Some(main_root) = cp.main_root.as_ref() else {
        return Ok(());
    };
    reg::upsert_active(
        cat,
        &RepoPath::from(cp.git_root.as_path()).into_string(),
        &RepoPath::from(main_root.as_path()).into_string(),
        read_branch(&cp.git_root).as_deref(),
        chrono::Utc::now().timestamp_millis(),
    )
}

/// Where the overlay fork of a main-checkout artifact lives: its id and path under the
/// worktree root. One computation, shared by [`resolve_write_target`] (which forks),
/// [`peek_write_target`] (which must not) and `old_row::planned_old_row` (a dry run's preview), so
/// they cannot disagree about which row a write lands on.
pub(crate) fn shadow_coordinates(
    cp: &CurrentProject,
    main_root: &std::path::Path,
    row: &artifact::ArtifactRow,
) -> (String, String) {
    let main_s = RepoPath::from(main_root).into_string();
    let wt_s = RepoPath::from(cp.git_root.as_path()).into_string();
    let row_path = RepoPath::from(row.abs_path.as_path()).into_string();
    let rel = row_path
        .strip_prefix(&format!("{main_s}/"))
        .unwrap_or(&row_path);
    let shadow_path = format!("{wt_s}/{rel}");
    let shadow_id = ids::artifact_id_from_abs(std::path::Path::new(&shadow_path));
    (shadow_id, shadow_path)
}

/// The id a write to `id` lands on, read WITHOUT forking anything.
///
/// [`resolve_write_target`] answers "which row must this write go to, forking it if need be";
/// this answers "which row does it go to (or did it go to)", for a caller that must judge or name
/// the file before, or after, the write. In a worktree session a write to a main-checkout artifact
/// lands on its overlay shadow, so the artifact the caller passed and the one that changes are
/// different rows at different paths. Returns the shadow's id when it exists, otherwise `id`
/// unchanged, which is also the answer outside a worktree session and for an unknown id. Before the
/// first write the shadow does not exist yet: [`write_landing`] names the file it will be written at.
pub(crate) fn peek_write_target(cat: &Catalog, ctx: &ToolContext, id: &str) -> Result<String> {
    Ok(write_landing(cat, ctx, id)?.0)
}

/// Where a write to `id` lands, without forking: the id of the row and, when that row does not exist
/// yet (a main-checkout artifact not yet forked into this worktree session), the path of the
/// worktree's copy the fork will give it. `(shadow_id, None)` when the shadow exists,
/// `(id, Some(shadow_path))` when no shadow exists yet, and `(id, None)` outside a worktree
/// session or for a row that is not in the main checkout.
pub(crate) fn write_landing(
    cat: &Catalog,
    ctx: &ToolContext,
    id: &str,
) -> Result<(String, Option<std::path::PathBuf>)> {
    let Some(cp) = ctx.current_project.as_deref() else {
        return Ok((id.to_string(), None));
    };
    let Some(main_root) = cp.main_root.as_ref() else {
        return Ok((id.to_string(), None));
    };
    let Some(row) = artifact::get(cat, id)? else {
        return Ok((id.to_string(), None));
    };
    if !is_main_checkout_artifact(cp, &row.abs_path) {
        return Ok((id.to_string(), None));
    }
    let (shadow_id, shadow_path) = shadow_coordinates(cp, main_root.as_path(), &row);
    if artifact::get(cat, &shadow_id)?.is_some() {
        Ok((shadow_id, None))
    } else {
        Ok((id.to_string(), Some(std::path::PathBuf::from(shadow_path))))
    }
}

/// Refuse, BEFORE anything is forked, a write whose overlay shadow could not hold the file.
///
/// [`resolve_write_target`] commits a shadow row on the assumption that the file at the shadow
/// path is git's checkout copy of the main file. When the main file is untracked in main, or was
/// added to main after the worktree's branch point, no such copy exists: the later file write
/// fails with "deleted or moved" and the committed fork stays behind. A caller that is about to
/// WRITE THE FILE (a `supersedes` destination) calls this first, so the refusal names the real
/// cause and the catalog is untouched. Passes (`Ok`) for every case `resolve_write_target` would
/// pass through, and for a target that is already forked (its file is the update path's to find).
pub(crate) fn require_shadow_file(cat: &Catalog, ctx: &ToolContext, id: &str) -> Result<()> {
    let Some(cp) = ctx.current_project.as_deref() else {
        return Ok(());
    };
    let Some(main_root) = cp.main_root.as_ref() else {
        return Ok(());
    };
    let Some(row) = artifact::get(cat, id)? else {
        return Ok(());
    };
    if !is_main_checkout_artifact(cp, &row.abs_path) {
        return Ok(());
    }
    let (shadow_id, shadow_path) = shadow_coordinates(cp, main_root.as_path(), &row);
    if artifact::get(cat, &shadow_id)?.is_some() || std::path::Path::new(&shadow_path).exists() {
        return Ok(());
    }
    Err(super::LibrarianRecoverableError::with_hint(
        format!(
            "`{}` exists in the main checkout only: this worktree has no file at {shadow_path}",
            row.abs_path.display()
        ),
        "a worktree session never writes the main checkout. Commit the file on this worktree's \
         branch (or copy it there) and retry, or run the call from the main checkout.",
    ))
}

/// True when a write to `id` from a worktree session lands on an overlay shadow whose file is not
/// in the worktree: `id` is a main-checkout artifact and no file exists at its shadow path. Unlike
/// [`require_shadow_file`] it does not pass a target that is already forked, because a committed
/// shadow row does not put the file on disk. False outside a worktree session, for an unknown id
/// and for a row that is not the main checkout's, so a missing file there stays the caller's
/// error. Reads only; forks nothing.
pub(crate) fn shadow_file_missing(cat: &Catalog, ctx: &ToolContext, id: &str) -> Result<bool> {
    let Some(cp) = ctx.current_project.as_deref() else {
        return Ok(false);
    };
    let Some(main_root) = cp.main_root.as_ref() else {
        return Ok(false);
    };
    let Some(row) = artifact::get(cat, id)? else {
        return Ok(false);
    };
    if !is_main_checkout_artifact(cp, &row.abs_path) {
        return Ok(false);
    }
    let (_, shadow_path) = shadow_coordinates(cp, main_root.as_path(), &row);
    // Only an absent path: a dangling symlink or an unreadable directory is the read door's to
    // refuse, as an error.
    Ok(matches!(
        std::fs::symlink_metadata(&shadow_path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound
    ))
}

/// The overlay write gate. A mutating action targeting a MAIN-root artifact
/// from a worktree session forks it: shadow row at the worktree path (seeded
/// from the main row), `worktree_fork` event carrying the base snapshot,
/// `worktree_of` lineage link, durable registration. Returns the id the write
/// must proceed against. Everything else passes through unchanged.
///
/// NOTE (F-2, session log): the shadow's params are a base COPY + the
/// worktree's delta. merge_worktree extracts the delta against the fork
/// event's base — never bare-graft a seeded shadow.
pub(crate) fn resolve_write_target(
    cat: &mut Catalog,
    ctx: &ToolContext,
    id: &str,
) -> Result<String> {
    let Some(cp) = ctx.current_project.as_deref() else {
        return Ok(id.to_string());
    };
    let Some(main_root) = cp.main_root.as_ref() else {
        return Ok(id.to_string());
    };
    let Some(row) = artifact::get(cat, id)? else {
        return Ok(id.to_string()); // unknown id: let the caller produce its own error
    };
    if !is_main_checkout_artifact(cp, &row.abs_path) {
        return Ok(id.to_string()); // already shadow, or foreign repo — no isolation (spec non-goal)
    }

    let (shadow_id, shadow_path) = shadow_coordinates(cp, main_root.as_path(), &row);
    if artifact::get(cat, &shadow_id)?.is_some() {
        return Ok(shadow_id); // already forked
    }

    let now = chrono::Utc::now().timestamp_millis();
    let base_aug = augmentation::get(cat, id)?;
    let tx = cat.conn.unchecked_transaction()?;
    ensure_registration(cat, cp)?;
    // Seed the shadow from the main row. The FILE at the shadow path is git's
    // checkout copy — identical at fork — so file_mtime/file_sha256 carry over.
    let shadow_row = artifact::ArtifactRow {
        id: shadow_id.clone(),
        abs_path: std::path::PathBuf::from(&shadow_path),
        created_at: now,
        updated_at: now,
        ..row.clone()
    };
    artifact::upsert(cat, &shadow_row)?;
    if let Some(aug) = &base_aug {
        let mut shadow_aug = aug.clone();
        shadow_aug.artifact_id = shadow_id.clone();
        augmentation::upsert(cat, &shadow_aug)?;
    }
    events::insert(
        cat,
        &events::EventRow {
            id: ulid::Ulid::new().to_string(),
            artifact_id: shadow_id.clone(),
            kind: FORK_EVENT_KIND.into(),
            payload: json!({
                "main_id": id,
                "branch": read_branch(&cp.git_root),
                "base_params": base_aug.as_ref()
                    .and_then(|a| serde_json::from_str::<serde_json::Value>(&a.params).ok()),
                "base_frontmatter": {
                    "status": row.status, "title": row.title, "tags": row.tags,
                    "topic": row.topic, "time_scope": row.time_scope, "owners": row.owners,
                },
            })
            .to_string(),
            anchor_commit: None,
            head_commit: None,
            author: Some("worktree-overlay".into()),
            created_at: now,
        },
    )?;
    links::insert(
        cat,
        &links::LinkRow {
            src_id: shadow_id.clone(),
            dst_id: id.to_string(),
            rel: LINEAGE_REL.into(),
            created_at: now,
        },
    )?;
    tx.commit()?;
    Ok(shadow_id)
}

/// Every (main_id, shadow_id) lineage pair whose SHADOW lives under
/// `worktree_root`. The LIKE pattern is wildcard-escaped (mirrors
/// `catalog::worktree::covering`), so a root containing `%`/`_` never
/// false-matches a sibling (e.g. `.worktrees/fix_1` vs `.worktrees/fixe1`).
/// Shared by `find`'s overlay dedup and `get`'s `overlay_hint` so this
/// escaping lives in exactly one place.
pub(crate) fn shadow_main_pairs(
    cat: &Catalog,
    worktree_root: &str,
) -> Result<Vec<(String, String)>> {
    // `?2` is the caller-supplied worktree root, bound as a LIKE *pattern*, so
    // its own `%`/`_` must be escaped. Shares one spelling with every other
    // strict-descendant query via `descendant_path_like`.
    let under_root = crate::librarian::util::descendant_path_like("?2");
    let mut stmt = cat.conn.prepare(&format!(
        "SELECT l.dst_id, l.src_id FROM artifact_link l \
         JOIN artifact s ON s.id = l.src_id \
         WHERE l.rel = ?1 AND (s.abs_path = ?2 OR s.abs_path {under_root})"
    ))?;
    let pairs = stmt
        .query_map(rusqlite::params![LINEAGE_REL, worktree_root], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?
        .collect::<rusqlite::Result<Vec<(String, String)>>>()?;
    Ok(pairs)
}

/// Worktree roots whose shadow rows this session must NOT see, ready to hand
/// to [`apply_scope`](super::scope::apply_scope)'s `exclude_worktrees`.
///
/// Every ACTIVE registration except the caller's own: a session sees its own
/// overlay and nobody else's. This matters for **every** session, not only
/// worktree ones — an in-repo layout (`<main>/.worktrees/<n>`) puts foreign
/// shadow rows underneath the main checkout's own path prefix, so a plain
/// main-checkout query pulls them in unless they are excluded here.
pub(crate) fn overlay_exclusions(
    cat: &Catalog,
    current: Option<&CurrentProject>,
) -> Result<Vec<String>> {
    let own = current
        .filter(|c| c.main_root.is_some())
        .map(|c| RepoPath::from(c.git_root.as_path()).into_string());
    Ok(reg::active_roots(cat)?
        .into_iter()
        .filter(|r| own.as_deref() != Some(r.as_str()))
        .collect())
}

/// True iff `abs_path` sits inside any of `roots` (as produced by
/// [`overlay_exclusions`]). For candidate paths that never went through a
/// scope clause — the anchor-graph and semantic paths in `context` — this is
/// the only thing standing between a foreign worktree's shadow row and the
/// caller's result set.
pub(crate) fn is_under_any(abs_path: &std::path::Path, roots: &[String]) -> bool {
    if roots.is_empty() {
        return false;
    }
    let p = RepoPath::from(abs_path).into_string();
    roots.iter().any(|r| under(&p, r))
}

/// Main-checkout ids that THIS session's worktree already shadows — drop them
/// from any result set, or the same artifact is returned twice (once as the
/// main row, once as the shadow that supersedes it).
///
/// Empty for a non-worktree session, which has no shadows of its own.
pub(crate) fn shadowed_main_ids(
    cat: &Catalog,
    current: Option<&CurrentProject>,
) -> Result<std::collections::HashSet<String>> {
    let Some(cp) = current.filter(|c| c.main_root.is_some()) else {
        return Ok(Default::default());
    };
    let wt = RepoPath::from(cp.git_root.as_path()).into_string();
    Ok(shadow_main_pairs(cat, &wt)?
        .into_iter()
        .map(|(main_id, _)| main_id)
        .collect())
}

#[cfg(test)]
pub(crate) mod test_support {
    use crate::librarian::catalog::artifact::{self, TestArtifactRowBuilder};
    use crate::librarian::catalog::augmentation::{self, AugmentationRow};
    use crate::librarian::catalog::Catalog;
    use crate::librarian::current_project::CurrentProject;
    use crate::librarian::ids;
    use crate::librarian::tools::{TestToolContextBuilder, ToolContext};
    use std::sync::Arc;

    /// A `ToolContext` whose `current_project` simulates a linked-worktree
    /// session (`git_root` under `/repo/.worktrees/feat`, `main_root` =
    /// `/repo`). Shared by later worktree-overlay task tests.
    pub(crate) fn wt_ctx(cat: Catalog) -> ToolContext {
        TestToolContextBuilder::new(cat)
            .with_current_project(Arc::new(CurrentProject {
                abs_path: "/repo/.worktrees/feat".into(),
                git_root: "/repo/.worktrees/feat".into(),
                main_root: Some("/repo".into()),
                umbrella: None,
            }))
            .build()
    }

    /// Seeds a main-root tracker artifact (with augmentation params) at
    /// `/repo/docs/trackers/t.md` and returns its id. Shared by later
    /// worktree-overlay task tests.
    pub(crate) fn seed_main_tracker(cat: &Catalog) -> String {
        let id = ids::artifact_id_from_abs(std::path::Path::new("/repo/docs/trackers/t.md"));
        artifact::upsert(
            cat,
            &TestArtifactRowBuilder::new(&id)
                .with_abs_path("/repo/docs/trackers/t.md")
                .with_kind("tracker")
                .build(),
        )
        .unwrap();
        augmentation::upsert(
            cat,
            &AugmentationRow {
                artifact_id: id.clone(),
                prompt: "p".into(),
                params: r#"{"items":[{"id":"F-1","t":"a"}],"note":"base"}"#.into(),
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
            },
        )
        .unwrap();
        id
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{seed_main_tracker, wt_ctx};
    use super::*;
    use crate::librarian::catalog::artifact::TestArtifactRowBuilder;
    use crate::librarian::tools::TestToolContextBuilder;
    use std::sync::Arc;

    #[test]
    fn fork_creates_shadow_with_lineage_registration_and_base() {
        let ctx = wt_ctx(Catalog::open_in_memory().unwrap());
        let main_id = {
            let cat = ctx.catalog.lock();
            seed_main_tracker(&cat)
        };
        let shadow_id = {
            let mut cat = ctx.catalog.lock();
            resolve_write_target(&mut cat, &ctx, &main_id).unwrap()
        };
        assert_ne!(shadow_id, main_id);
        let cat = ctx.catalog.lock();
        let shadow = artifact::get(&cat, &shadow_id).unwrap().unwrap();
        assert_eq!(
            shadow.abs_path.to_string_lossy(),
            "/repo/.worktrees/feat/docs/trackers/t.md"
        );
        // params seeded from base
        let aug = augmentation::get(&cat, &shadow_id).unwrap().unwrap();
        assert!(aug.params.contains(r#""F-1""#));
        // lineage link
        let out = links::outgoing(&cat, &shadow_id).unwrap();
        assert!(out
            .iter()
            .any(|l| l.rel == "worktree_of" && l.dst_id == main_id));
        // fork event with base snapshot
        let ev = events::latest_for_artifact(&cat, &shadow_id)
            .unwrap()
            .unwrap();
        assert_eq!(ev.kind, "worktree_fork");
        assert!(ev.payload.contains(r#""main_id""#));
        // base_params VALUE must be the full base snapshot — not a hash, not a
        // subset, not an empty object. Task 8's merge extracts the worktree
        // delta by diffing against this exact value, so a mutation that
        // shrinks/replaces it must fail here.
        let payload: serde_json::Value = serde_json::from_str(&ev.payload).unwrap();
        let base = &payload["base_params"];
        assert_eq!(base["items"][0]["id"], "F-1");
        assert_eq!(base["note"], "base");
        // durable registration
        assert!(
            reg::get(&cat, "/repo/.worktrees/feat")
                .unwrap()
                .unwrap()
                .status
                == "active"
        );
    }

    #[test]
    fn fork_is_idempotent() {
        let ctx = wt_ctx(Catalog::open_in_memory().unwrap());
        let main_id = {
            let cat = ctx.catalog.lock();
            seed_main_tracker(&cat)
        };
        let a = {
            let mut c = ctx.catalog.lock();
            resolve_write_target(&mut c, &ctx, &main_id).unwrap()
        };
        let b = {
            let mut c = ctx.catalog.lock();
            resolve_write_target(&mut c, &ctx, &main_id).unwrap()
        };
        assert_eq!(a, b);
        let cat = ctx.catalog.lock();
        // exactly one fork event
        let n: i64 = cat
            .conn
            .query_row(
                "SELECT COUNT(*) FROM events WHERE artifact_id=?1 AND kind='worktree_fork'",
                [&a],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn passthrough_for_non_worktree_session_and_foreign_targets() {
        // Non-worktree session: id unchanged.
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_current_project(Arc::new(CurrentProject {
                abs_path: "/repo".into(),
                git_root: "/repo".into(),
                main_root: None,
                umbrella: None,
            }))
            .build();
        let main_id = {
            let cat = ctx.catalog.lock();
            seed_main_tracker(&cat)
        };
        let got = {
            let mut c = ctx.catalog.lock();
            resolve_write_target(&mut c, &ctx, &main_id).unwrap()
        };
        assert_eq!(got, main_id);

        // Worktree session, target OUTSIDE main_root (umbrella peer): unchanged.
        let ctx = wt_ctx(Catalog::open_in_memory().unwrap());
        let peer_id = {
            let cat = ctx.catalog.lock();
            let id =
                crate::librarian::ids::artifact_id_from_abs(std::path::Path::new("/other/doc.md"));
            artifact::upsert(
                &cat,
                &TestArtifactRowBuilder::new(&id)
                    .with_abs_path("/other/doc.md")
                    .build(),
            )
            .unwrap();
            id
        };
        let got = {
            let mut c = ctx.catalog.lock();
            resolve_write_target(&mut c, &ctx, &peer_id).unwrap()
        };
        assert_eq!(got, peer_id);
    }

    #[test]
    fn worktree_born_target_passes_through() {
        let ctx = wt_ctx(Catalog::open_in_memory().unwrap());
        let id = {
            let cat = ctx.catalog.lock();
            let id = crate::librarian::ids::artifact_id_from_abs(std::path::Path::new(
                "/repo/.worktrees/feat/docs/new.md",
            ));
            artifact::upsert(
                &cat,
                &TestArtifactRowBuilder::new(&id)
                    .with_abs_path("/repo/.worktrees/feat/docs/new.md")
                    .build(),
            )
            .unwrap();
            id
        };
        let got = {
            let mut cat = ctx.catalog.lock();
            resolve_write_target(&mut cat, &ctx, &id).unwrap()
        };
        assert_eq!(got, id);
        // pure passthrough: no fork, no new shadow row, no lineage link
        let cat = ctx.catalog.lock();
        let count: i64 = cat
            .conn
            .query_row("SELECT COUNT(*) FROM artifact", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
        assert!(events::latest_for_artifact(&cat, &id).unwrap().is_none());
        assert!(links::outgoing(&cat, &id).unwrap().is_empty());
    }

    #[test]
    fn shadow_main_pairs_escapes_like_wildcards() {
        let cat = Catalog::open_in_memory().unwrap();
        // Main tracker + its shadow forked under a root containing `_`.
        let main_id = crate::librarian::ids::artifact_id_from_abs(std::path::Path::new(
            "/repo/docs/trackers/t.md",
        ));
        artifact::upsert(
            &cat,
            &TestArtifactRowBuilder::new(&main_id)
                .with_abs_path("/repo/docs/trackers/t.md")
                .build(),
        )
        .unwrap();
        let shadow_id = crate::librarian::ids::artifact_id_from_abs(std::path::Path::new(
            "/repo/.worktrees/fix_1/docs/trackers/t.md",
        ));
        artifact::upsert(
            &cat,
            &TestArtifactRowBuilder::new(&shadow_id)
                .with_abs_path("/repo/.worktrees/fix_1/docs/trackers/t.md")
                .build(),
        )
        .unwrap();
        links::insert(
            &cat,
            &links::LinkRow {
                src_id: shadow_id.clone(),
                dst_id: main_id.clone(),
                rel: LINEAGE_REL.into(),
                created_at: 0,
            },
        )
        .unwrap();

        // A sibling shadow under a DIFFERENT root that would false-match if
        // `_` were read as a single-char wildcard: /repo/.worktrees/fixe1/...
        let other_main_id = crate::librarian::ids::artifact_id_from_abs(std::path::Path::new(
            "/repo/docs/trackers/other.md",
        ));
        artifact::upsert(
            &cat,
            &TestArtifactRowBuilder::new(&other_main_id)
                .with_abs_path("/repo/docs/trackers/other.md")
                .build(),
        )
        .unwrap();
        let sibling_shadow_id = crate::librarian::ids::artifact_id_from_abs(std::path::Path::new(
            "/repo/.worktrees/fixe1/docs/trackers/other.md",
        ));
        artifact::upsert(
            &cat,
            &TestArtifactRowBuilder::new(&sibling_shadow_id)
                .with_abs_path("/repo/.worktrees/fixe1/docs/trackers/other.md")
                .build(),
        )
        .unwrap();
        links::insert(
            &cat,
            &links::LinkRow {
                src_id: sibling_shadow_id.clone(),
                dst_id: other_main_id.clone(),
                rel: LINEAGE_REL.into(),
                created_at: 0,
            },
        )
        .unwrap();

        let pairs = shadow_main_pairs(&cat, "/repo/.worktrees/fix_1").unwrap();
        assert_eq!(
            pairs,
            vec![(main_id, shadow_id)],
            "must not false-match the fixe1 sibling via unescaped `_` wildcard"
        );
    }

    /// A move re-keys its artifact (`id = sha256(abs_path)`) and grafts the
    /// history onto the new id. The overlay pairs shadow to main through a
    /// `worktree_of` link, so the question this answers is whether that lineage
    /// survives the main twin being archived mid-session.
    ///
    /// It does, because `graft::repoint_history` re-points `artifact_link` on
    /// BOTH endpoints (`src_id` and `dst_id`) — the shadow keeps pointing at the
    /// main row under its new id, and `merge_worktree` still finds the pair.
    /// docs/issues/archive/2026-08-16-reindex-rekeys-moved-artifacts-and-cascades-away-their-events.md
    #[test]
    fn shadow_main_pairs_follows_a_main_twin_re_keyed_by_a_move() {
        let mut cat = Catalog::open_in_memory().unwrap();

        let main_id = crate::librarian::ids::artifact_id_from_abs(std::path::Path::new(
            "/repo/docs/trackers/t.md",
        ));
        artifact::upsert(
            &cat,
            &TestArtifactRowBuilder::new(&main_id)
                .with_abs_path("/repo/docs/trackers/t.md")
                .build(),
        )
        .unwrap();

        let shadow_id = crate::librarian::ids::artifact_id_from_abs(std::path::Path::new(
            "/repo/.worktrees/feat/docs/trackers/t.md",
        ));
        artifact::upsert(
            &cat,
            &TestArtifactRowBuilder::new(&shadow_id)
                .with_abs_path("/repo/.worktrees/feat/docs/trackers/t.md")
                .build(),
        )
        .unwrap();

        links::insert(
            &cat,
            &links::LinkRow {
                src_id: shadow_id.clone(),
                dst_id: main_id.clone(),
                rel: LINEAGE_REL.into(),
                created_at: 0,
            },
        )
        .unwrap();

        assert_eq!(
            shadow_main_pairs(&cat, "/repo/.worktrees/feat").unwrap(),
            vec![(main_id.clone(), shadow_id.clone())],
            "baseline: the pair resolves before the move"
        );

        // Archive the MAIN twin, exactly as `mv::call` now does it: seed a row at
        // the path-derived id, then graft the old row's history onto it.
        let archived_id = crate::librarian::ids::artifact_id_from_abs(std::path::Path::new(
            "/repo/docs/trackers/archive/t.md",
        ));
        artifact::upsert(
            &cat,
            &TestArtifactRowBuilder::new(&archived_id)
                .with_abs_path("/repo/docs/trackers/archive/t.md")
                .build(),
        )
        .unwrap();
        crate::librarian::catalog::graft::graft_rows(&mut cat, &main_id, &archived_id).unwrap();

        assert_eq!(
            shadow_main_pairs(&cat, "/repo/.worktrees/feat").unwrap(),
            vec![(archived_id, shadow_id)],
            "the lineage edge must follow the main twin's new id, or merge_worktree \
             silently stops seeing the shadow it is supposed to fold"
        );
    }
}
/// `read_branch` follows the worktree's `.git` file (no type check) to the `HEAD` it names; both
/// can be a FIFO, or a link to one.
/// docs/issues/2026-10-20-reads-of-repository-files-that-remain-unbounded-after-the-config-loader-fix.md
#[cfg(test)]
#[cfg(unix)]
mod read_branch_bounded_tests {
    use super::*;
    use crate::util::fs::special_file_fixtures::{make_fifo, within_deadline};

    /// `<tmp>/wt/.git` -> `gitdir: <tmp>/admin`; returns (tmp, wt, admin).
    fn worktree() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let wt = tmp.path().join("wt");
        let admin = tmp.path().join("admin");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::create_dir_all(&admin).unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();
        (tmp, wt, admin)
    }

    #[test]
    fn a_fifo_dot_git_or_a_link_to_one_is_no_branch_and_never_a_hang() {
        for linked in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let wt = tmp.path().join("wt");
            std::fs::create_dir_all(&wt).unwrap();
            if linked {
                let fifo = tmp.path().join("elsewhere-pipe");
                make_fifo(&fifo);
                std::os::unix::fs::symlink(&fifo, wt.join(".git")).unwrap();
            } else {
                make_fifo(&wt.join(".git"));
            }
            let got = within_deadline("read_branch, .git a FIFO", move || {
                let _keep = tmp;
                read_branch(&wt)
            });
            assert_eq!(got, None, "linked={linked}");
        }
    }

    #[test]
    fn a_fifo_head_or_a_link_to_one_is_no_branch_and_never_a_hang() {
        for linked in [false, true] {
            let (tmp, wt, admin) = worktree();
            if linked {
                let fifo = tmp.path().join("elsewhere-pipe");
                make_fifo(&fifo);
                std::os::unix::fs::symlink(&fifo, admin.join("HEAD")).unwrap();
            } else {
                make_fifo(&admin.join("HEAD"));
            }
            let got = within_deadline("read_branch, HEAD a FIFO", move || {
                let _keep = tmp;
                read_branch(&wt)
            });
            assert_eq!(got, None, "linked={linked}");
        }
    }

    /// Control: a regular pointer and `HEAD` name the branch; a detached `HEAD`, a missing
    /// `HEAD` and an oversized `HEAD` give none. (The oversized one starts with a valid
    /// `ref:` line and is then extended sparse, so only the length check refuses it.)
    #[test]
    fn a_regular_head_names_the_branch_and_an_oversized_one_does_not() {
        let (_tmp, wt, admin) = worktree();
        std::fs::write(admin.join("HEAD"), "ref: refs/heads/feat/x\n").unwrap();
        assert_eq!(read_branch(&wt).as_deref(), Some("feat/x"));

        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(admin.join("HEAD"))
            .unwrap();
        file.set_len(crate::util::fs::MAX_GIT_POINTER_BYTES + 1)
            .unwrap();
        drop(file);
        assert_eq!(read_branch(&wt), None, "oversized HEAD");

        std::fs::write(admin.join("HEAD"), "0123456789abcdef\n").unwrap();
        assert_eq!(read_branch(&wt), None, "detached");
        std::fs::remove_file(admin.join("HEAD")).unwrap();
        assert_eq!(read_branch(&wt), None, "missing");
    }
}
