//! The read side of the old-catalog worktree overlay: which shadow rows a worktree holds
//! (`shadow_main_pairs`), which main rows they replace (`shadowed_main_ids`) and which registered
//! worktree roots a session must not see (`overlay_exclusions`, `is_under_any`). The rows and
//! registrations it reads are already in the catalog; nothing here writes them.

use anyhow::Result;

use crate::librarian::catalog::{worktree as reg, Catalog};
use crate::librarian::current_project::CurrentProject;
use crate::util::fs::RepoPath;

pub(crate) const LINEAGE_REL: &str = "worktree_of";

fn under(path: &str, root: &str) -> bool {
    path == root || path.starts_with(&format!("{root}/"))
}

/// Every (main_id, shadow_id) lineage pair whose SHADOW lives under
/// `worktree_root`. The LIKE pattern is wildcard-escaped (via
/// `descendant_path_like`), so a root containing `%`/`_` never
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
    use crate::librarian::catalog::{links, worktree as reg, Catalog};
    use crate::librarian::current_project::CurrentProject;
    use crate::librarian::ids;
    use crate::librarian::tools::{TestToolContextBuilder, ToolContext};
    use crate::util::fs::RepoPath;
    use std::sync::Arc;

    /// A `ToolContext` whose `current_project` simulates a linked-worktree
    /// session (`git_root` under `/repo/.worktrees/feat`, `main_root` =
    /// `/repo`). Shared by the read-side overlay tests.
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
    /// `/repo/docs/trackers/t.md` and returns its id. Shared by the read-side
    /// overlay tests.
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

    /// Seeds the `worktree_fork` event of a shadow, as a fork recorded it: the main row's fields
    /// (`base_frontmatter`) and its augmentation params (`base_params`) at fork time. Catalogs
    /// made before writers stopped forking hold such events, and their audit trigger and cascade
    /// are still live; the tests of those paths seed them here.
    pub(crate) fn seed_fork_event(
        cat: &Catalog,
        shadow_id: &str,
        main_row: &artifact::ArtifactRow,
    ) {
        let base_aug = augmentation::get(cat, &main_row.id).unwrap();
        crate::librarian::catalog::events::insert(
            cat,
            &crate::librarian::catalog::events::EventRow {
                id: ulid::Ulid::new().to_string(),
                artifact_id: shadow_id.to_string(),
                kind: "worktree_fork".into(),
                payload: serde_json::json!({
                    "main_id": main_row.id,
                    "branch": serde_json::Value::Null,
                    "base_params": base_aug.as_ref()
                        .and_then(|a| serde_json::from_str::<serde_json::Value>(&a.params).ok()),
                    "base_frontmatter": {
                        "status": main_row.status, "title": main_row.title,
                        "tags": main_row.tags, "topic": main_row.topic,
                        "time_scope": main_row.time_scope, "owners": main_row.owners,
                    },
                })
                .to_string(),
                anchor_commit: None,
                head_commit: None,
                author: Some("worktree-overlay".into()),
                created_at: chrono::Utc::now().timestamp_millis(),
            },
        )
        .unwrap();
    }

    /// Seeds the overlay state a read-side test needs for the main row `main_id`, as the session
    /// `ctx` (a linked worktree) sees it, and returns the shadow's id: the shadow row at the same
    /// relative path under the worktree root (copied from the main row, `created_at` and
    /// `updated_at` now), a copy of the main row's augmentation, the `worktree_of` link from the
    /// shadow to the main row, and the worktree's `active` registration.
    ///
    /// Left out: the `worktree_fork` event and the branch name. No read-side query looks at
    /// either. Idempotent: a second call returns the same id and inserts nothing.
    pub(crate) fn seed_shadow(cat: &Catalog, ctx: &ToolContext, main_id: &str) -> String {
        let cp = ctx
            .current_project
            .as_deref()
            .expect("seed_shadow needs a worktree session");
        let main_root = cp
            .main_root
            .as_ref()
            .expect("seed_shadow needs a linked-worktree session");
        let row = artifact::get(cat, main_id)
            .unwrap()
            .expect("seed_shadow: the main row must exist");
        let main_s = RepoPath::from(main_root.as_path()).into_string();
        let wt_s = RepoPath::from(cp.git_root.as_path()).into_string();
        let row_path = RepoPath::from(row.abs_path.as_path()).into_string();
        let rel = row_path
            .strip_prefix(&format!("{main_s}/"))
            .unwrap_or(&row_path);
        let shadow_path = format!("{wt_s}/{rel}");
        let shadow_id = ids::artifact_id_from_abs(std::path::Path::new(&shadow_path));
        if artifact::get(cat, &shadow_id).unwrap().is_some() {
            return shadow_id;
        }
        let now = chrono::Utc::now().timestamp_millis();
        reg::upsert_active(cat, &wt_s, &main_s, None, now).unwrap();
        artifact::upsert(
            cat,
            &artifact::ArtifactRow {
                id: shadow_id.clone(),
                abs_path: std::path::PathBuf::from(&shadow_path),
                created_at: now,
                updated_at: now,
                ..row
            },
        )
        .unwrap();
        if let Some(mut aug) = augmentation::get(cat, main_id).unwrap() {
            aug.artifact_id = shadow_id.clone();
            augmentation::upsert(cat, &aug).unwrap();
        }
        links::insert(
            cat,
            &links::LinkRow {
                src_id: shadow_id.clone(),
                dst_id: main_id.to_string(),
                rel: super::LINEAGE_REL.into(),
                created_at: now,
            },
        )
        .unwrap();
        shadow_id
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{seed_main_tracker, seed_shadow, wt_ctx};
    use super::*;
    use crate::librarian::catalog::artifact::{self, TestArtifactRowBuilder};
    use crate::librarian::catalog::links;

    /// What `seed_shadow` writes is exactly what the read side reads: the pair, the exclusion of
    /// every OTHER registered worktree, and the shadowed main id of the session's own worktree.
    #[test]
    fn a_seeded_shadow_is_what_the_read_side_reads() {
        let ctx = wt_ctx(Catalog::open_in_memory().unwrap());
        let (main_id, shadow_id) = {
            let cat = ctx.catalog.lock();
            let main_id = seed_main_tracker(&cat);
            let shadow_id = seed_shadow(&cat, &ctx, &main_id);
            assert_eq!(seed_shadow(&cat, &ctx, &main_id), shadow_id, "idempotent");
            (main_id, shadow_id)
        };
        let cat = ctx.catalog.lock();
        let shadow = artifact::get(&cat, &shadow_id).unwrap().unwrap();
        assert_eq!(
            shadow.abs_path.to_string_lossy(),
            "/repo/.worktrees/feat/docs/trackers/t.md"
        );
        assert_eq!(
            shadow_main_pairs(&cat, "/repo/.worktrees/feat").unwrap(),
            vec![(main_id.clone(), shadow_id)]
        );
        let cp = ctx.current_project.as_deref();
        assert_eq!(
            shadowed_main_ids(&cat, cp).unwrap(),
            std::collections::HashSet::from([main_id])
        );
        assert!(
            overlay_exclusions(&cat, cp).unwrap().is_empty(),
            "the session's own worktree is never excluded"
        );
        assert_eq!(
            overlay_exclusions(&cat, None).unwrap(),
            vec!["/repo/.worktrees/feat".to_string()],
            "a main-checkout session excludes the registered worktree"
        );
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
}
