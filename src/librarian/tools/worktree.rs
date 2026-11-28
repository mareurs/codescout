//! The read side of the old-catalog worktree overlay: which shadow rows a worktree holds
//! (`shadow_main_pairs`), which main rows they replace (`shadowed_main_ids`) and which registered
//! worktree roots a session must not see (`overlay_exclusions`, `is_under_any`). The rows and
//! registrations it reads are already in the catalog; nothing here writes them.

use anyhow::Result;
use rusqlite::OptionalExtension;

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

/// Roots of the linked worktrees git lists for the main checkout of the session `cp`, read from
/// `<main>/.git/worktrees/*/gitdir` (no git subprocess). The main checkout is `cp.main_root` in a
/// worktree session and `cp.git_root` otherwise. A main checkout whose `.git` is a file, or one
/// whose listing cannot be read, lists nothing. Each root is given as git wrote it and, when it
/// resolves to another spelling, as canonicalised too.
fn git_listed_worktree_roots(cp: &CurrentProject) -> Vec<String> {
    let main = cp.main_root.as_deref().unwrap_or(cp.git_root.as_path());
    let mut roots = Vec::new();
    for root in crate::util::path_security::list_git_worktrees(main) {
        if let Ok(real) = std::fs::canonicalize(&root) {
            roots.push(RepoPath::from(real.as_path()).into_string());
        }
        roots.push(RepoPath::from(root.as_path()).into_string());
    }
    roots
}

/// Worktree roots whose rows this session must NOT see, ready to hand to
/// [`apply_scope`](super::scope::apply_scope)'s `exclude_worktrees`.
///
/// The roots of the worktrees git lists for the session's main checkout, and every ACTIVE
/// registration, except the caller's own root: a session sees its own worktree's rows and nobody
/// else's. This matters for **every** session, not only worktree ones: an in-repo layout
/// (`<main>/.worktrees/<n>`) puts another worktree's rows underneath the main checkout's own path
/// prefix, so a plain main-checkout query pulls them in unless they are excluded here. A row at a
/// worktree path needs no registration to be excluded.
pub(crate) fn overlay_exclusions(
    cat: &Catalog,
    current: Option<&CurrentProject>,
) -> Result<Vec<String>> {
    let own = current
        .filter(|c| c.main_root.is_some())
        .map(|c| RepoPath::from(c.git_root.as_path()).into_string());
    let mut roots: std::collections::BTreeSet<String> =
        reg::active_roots(cat)?.into_iter().collect();
    if let Some(cp) = current {
        roots.extend(git_listed_worktree_roots(cp));
    }
    Ok(roots
        .into_iter()
        .filter(|r| own.as_deref() != Some(r.as_str()))
        .collect())
}

/// The (main id, shadow id) pairs of the worktree session `cp`, empty for a session that is not in
/// a linked worktree. A pair is a `worktree_of` link whose shadow lives under the session's root
/// ([`shadow_main_pairs`]), or a row under that root whose relative path names a row of the main
/// checkout (matched on its path). The second needs no link: a write in the worktree makes a row at the worktree path
/// and nothing else.
pub(crate) fn session_shadow_pairs(
    cat: &Catalog,
    cp: &CurrentProject,
) -> Result<Vec<(String, String)>> {
    let Some(main_root) = cp.main_root.as_ref() else {
        return Ok(Vec::new());
    };
    let wt = RepoPath::from(cp.git_root.as_path()).into_string();
    let main = RepoPath::from(main_root.as_path()).into_string();
    let mut pairs = shadow_main_pairs(cat, &wt)?;
    let under_root = crate::librarian::util::descendant_path_like("?1");
    let mut own = cat.conn.prepare(&format!(
        "SELECT id, abs_path FROM artifact WHERE abs_path {under_root}"
    ))?;
    let rows = own
        .query_map([&wt], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut main_row = cat
        .conn
        .prepare("SELECT id FROM artifact WHERE abs_path = ?1")?;
    for (shadow_id, abs_path) in rows {
        let Some(rel) = abs_path.strip_prefix(&format!("{wt}/")) else {
            continue;
        };
        let main_id: Option<String> = main_row
            .query_row([format!("{main}/{rel}")], |r| r.get(0))
            .optional()?;
        if let Some(main_id) = main_id {
            if main_id != shadow_id && !pairs.iter().any(|(_, s)| *s == shadow_id) {
                pairs.push((main_id, shadow_id));
            }
        }
    }
    Ok(pairs)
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
    Ok(session_shadow_pairs(cat, cp)?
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
    #[cfg(unix)]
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

    /// A real repository with one linked worktree, `.worktrees/registered`, and a catalog that
    /// holds no registration and no link. Returns the temp dir, the main checkout, the worktree.
    fn git_listed_worktree() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let (tmp, root, wt) = crate::librarian::tools::testfixture::repo_with_worktree();
        (
            tmp,
            std::fs::canonicalize(root).unwrap(),
            std::fs::canonicalize(wt).unwrap(),
        )
    }

    fn session(git_root: &std::path::Path, main_root: Option<&std::path::Path>) -> CurrentProject {
        CurrentProject {
            abs_path: git_root.to_path_buf(),
            git_root: git_root.to_path_buf(),
            main_root: main_root.map(|m| m.to_path_buf()),
            umbrella: None,
        }
    }

    /// Both kinds of session exclude every worktree git lists for the main checkout, without a
    /// registration, except their own.
    #[test]
    fn overlay_exclusions_lists_the_worktrees_git_knows_without_a_registration() {
        let (_tmp, root, wt) = git_listed_worktree();
        let cat = Catalog::open_in_memory().unwrap();
        let wt_s = RepoPath::from(wt.as_path()).into_string();
        assert_eq!(
            overlay_exclusions(&cat, Some(&session(&root, None))).unwrap(),
            vec![wt_s.clone()],
            "a main-checkout session excludes the listed worktree"
        );
        assert!(
            overlay_exclusions(&cat, Some(&session(&wt, Some(&root))))
                .unwrap()
                .is_empty(),
            "a worktree session never excludes its own root"
        );
        // A registration for a root git does not list is still honoured, once.
        reg::upsert_active(
            &cat,
            &wt_s,
            &RepoPath::from(root.as_path()).into_string(),
            None,
            1,
        )
        .unwrap();
        reg::upsert_active(&cat, "/gone/.worktrees/x", "/gone", None, 1).unwrap();
        assert_eq!(
            overlay_exclusions(&cat, Some(&session(&root, None))).unwrap(),
            vec![wt_s, "/gone/.worktrees/x".to_string()],
        );
    }

    /// A row under the session's own root for a document main has is that document's shadow, with
    /// no link; a document main has no row for shadows nothing.
    #[test]
    fn shadowed_main_ids_follow_the_relative_path_of_the_sessions_own_rows() {
        let (_tmp, root, wt) = git_listed_worktree();
        let cat = Catalog::open_in_memory().unwrap();
        let mut ids = Vec::new();
        for (path, name) in [
            (root.join("docs/a.md"), "main-a"),
            (wt.join("docs/a.md"), "wt-a"),
            (wt.join("docs/only-here.md"), "wt-only"),
        ] {
            let id = crate::librarian::ids::artifact_id_from_abs(&path);
            artifact::upsert(
                &cat,
                &TestArtifactRowBuilder::new(&id)
                    .with_abs_path(path.to_string_lossy().to_string())
                    .with_title(name)
                    .build(),
            )
            .unwrap();
            ids.push(id);
        }
        let cp = session(&wt, Some(&root));
        assert_eq!(
            shadowed_main_ids(&cat, Some(&cp)).unwrap(),
            std::collections::HashSet::from([ids[0].clone()])
        );
        assert_eq!(
            session_shadow_pairs(&cat, &cp).unwrap(),
            vec![(ids[0].clone(), ids[1].clone())]
        );
        assert!(
            shadowed_main_ids(&cat, Some(&session(&root, None)))
                .unwrap()
                .is_empty(),
            "a main-checkout session shadows nothing"
        );
    }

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
