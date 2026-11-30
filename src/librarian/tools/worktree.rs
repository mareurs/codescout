//! Test support for the old catalog's worktree overlay: the shadow rows an earlier session wrote
//! for a linked worktree (`test_support::seed_shadow`), which the tests of what a read ignores
//! seed. Nothing reads the overlay: no query looks at a shadow row, a `worktree_of` link or a
//! registration.

/// The `rel` of the link from a shadow row to the main row it replaces.
#[cfg(test)]
pub(crate) const LINEAGE_REL: &str = "worktree_of";

#[cfg(test)]
pub(crate) mod test_support {
    use crate::librarian::catalog::artifact;
    use crate::librarian::catalog::augmentation;
    use crate::librarian::catalog::{links, worktree as reg, Catalog};
    use crate::librarian::ids;
    use crate::librarian::tools::ToolContext;
    use crate::util::fs::RepoPath;

    /// Seeds the `worktree_fork` event of a shadow, as a fork recorded it: the main row's fields
    /// (`base_frontmatter`) and its augmentation params (`base_params`) at fork time. Catalogs
    /// made before writers stopped forking hold such events, and their audit trigger and cascade
    /// are still live; the tests of those paths seed them here.
    #[cfg(unix)]
    pub(crate) fn seed_fork_event(
        cat: &Catalog,
        shadow_id: &str,
        main_row: &crate::librarian::preview::row::ArtifactRow,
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
            &crate::librarian::preview::row::ArtifactRow {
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
