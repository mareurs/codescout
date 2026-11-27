//! `doc(action="graft")` — fold one catalog row's history into another.
use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{LibrarianRecoverableError, ToolContext};

#[derive(Deserialize)]
struct Args {
    from_id: String,
    into_id: String,
    /// Omitted or false = dry run. See the gate in `call`.
    #[serde(default)]
    force: Option<bool>,
}

/// Argument parse for `graft`: pure, no catalog or filesystem access. `call` runs it first, and
/// [`preflight`] runs it alone so a malformed call is refused before anything resolves.
fn parse_args(args: Value) -> Result<Args> {
    serde_json::from_value(args).map_err(|e| {
        super::deser_error(
            e,
            "graft",
            "doc(action=\"graft\") requires 'from_id' and 'into_id'",
            "e.g. doc(action=\"graft\", from_id=\"<16-hex>\", into_id=\"<16-hex>\") previews; add force=true to apply. from_id is DELETED and its history moves to into_id.",
        )
    })
}

/// The part of `call` that cannot write: refuses a malformed call with the tool's own error.
/// See `artifact::preflight`.
pub(crate) fn preflight(args: &Value) -> Result<()> {
    parse_args(args.clone()).map(|_| ())
}

pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    use super::old_row::{ensure_old_row, planned_old_row, OldRowFacts, RowMade};
    use crate::librarian::catalog::artifact;

    let a = parse_args(args)?;

    // Every refusal that needs no row runs before anything is written (E6b-R17). A `from_id` with
    // no row, on a checkout whose rows are not kept, is refused with the plain reason (E6b-R25);
    // the upkeep rule opens git, so it is asked with no catalog lock held.
    let (from_held, into_held) = {
        let cat = ctx.catalog.lock();
        (
            artifact::get(&cat, &a.from_id)?.is_some(),
            artifact::get(&cat, &a.into_id)?.is_some(),
        )
    };
    if !from_held {
        super::old_row::refuse_rowless_if_stopped(ctx, "graft", &a.from_id)?;
    }
    // E6b-R25: a 16-hex `into_id` the old catalog has no row for and the
    // derived index holds (the id `box end` names for a moved file) gets its row through
    // `ensure_old_row`, and the graft goes into the id that returns.
    let destination = if from_held && !into_held {
        rowless_destination(ctx, &a.into_id).await?
    } else {
        None
    };
    let facts = match &destination {
        Some(target) => Some(OldRowFacts::read(
            ctx,
            &target.abs_path,
            &target.rel_path,
            "repo",
        )?),
        None => None,
    };

    let mut cat = ctx.catalog.lock();

    // Dry-run gate. `graft` DELETES `from_id` — its events, links, observations and
    // augmentation move to `into_id` first, but the row itself is gone and the id stops
    // resolving. That is not visible from the call shape, where both ids read
    // symmetrically. Preview first; `force=true` applies.
    //
    // Measured 2026-09-03: `graft` ran once in 30 days. The round-trip is free and the
    // mistake it prevents is not — a graft in the wrong direction folds the row you meant
    // to keep into the one you meant to discard, and nothing rebuilds it.
    if !a.force.unwrap_or(false) {
        use crate::librarian::catalog::{augmentation, events, links, observations};
        let from = artifact::get(&cat, &a.from_id)?.ok_or_else(|| {
            LibrarianRecoverableError::new(format!("unknown from_id `{}`", a.from_id))
        })?;
        let would_move = json!({
            "augmentation": augmentation::get(&cat, &a.from_id)?.is_some(),
            "links_out": links::outgoing(&cat, &a.from_id)?.len(),
            "links_in": links::incoming(&cat, &a.from_id)?.len(),
            "observations": observations::list_for_artifact(&cat, &a.from_id)?.len(),
            "has_events": events::latest_for_artifact(&cat, &a.from_id)?.is_some(),
        });
        let would_delete_row = json!({
            "id": a.from_id,
            "title": from.title,
            "abs_path": from.abs_path.display().to_string(),
        });
        if let (Some(target), Some(facts)) = (&destination, &facts) {
            // No row is made by a preview: it names the row `force=true` would graft into.
            let (into_id, made) = planned_old_row(&cat, ctx, facts)?;
            let would_make_row = if made == "found" {
                Value::Null
            } else {
                json!({"id": into_id, "rel_path": target.rel_path, "made": made})
            };
            // The source row by `key` and `rel_path`, never its absolute path (E4a-R10).
            let (from_rel, from_key) = names_of_row(ctx, &from.abs_path);
            return Ok(json!({
                "dry_run": true,
                "grafted": false,
                "from_id": a.from_id,
                "into_id": into_id,
                "requested_into_id": a.into_id,
                "would_delete_row": {
                    "id": a.from_id,
                    "key": from_key,
                    "rel_path": from_rel,
                    "title": from.title,
                },
                "would_survive": {
                    "id": into_id,
                    "key": target.key,
                    "rel_path": target.rel_path,
                    "title": facts.meta.title,
                },
                "would_make_row": would_make_row,
                "would_move": would_move,
                "hint": format!(
                    "check the direction — `{}` disappears. The old catalog has no row for \
                     `{}`: force=true makes the row `{into_id}` for `{}` and grafts into it. \
                     Re-run with force=true to apply.",
                    a.from_id, a.into_id, target.rel_path
                ),
            }));
        }
        let into = artifact::get(&cat, &a.into_id)?.ok_or_else(|| {
            LibrarianRecoverableError::new(format!("unknown into_id `{}`", a.into_id))
        })?;
        return Ok(json!({
            "dry_run": true,
            "grafted": false,
            "from_id": a.from_id,
            "into_id": a.into_id,
            "would_delete_row": would_delete_row,
            "would_survive": {
                "id": a.into_id,
                "title": into.title,
                "abs_path": into.abs_path.display().to_string(),
            },
            "would_move": would_move,
            "hint": format!(
                "check the direction — `{}` disappears. Re-run with force=true to apply.",
                a.from_id
            ),
        }));
    }

    if let (Some(target), Some(facts)) = (&destination, &facts) {
        let ensured = ensure_old_row(&mut cat, ctx, facts)?;
        let report =
            crate::librarian::catalog::graft::graft_rows(&mut cat, &a.from_id, &ensured.id)?;
        drop(cat);
        let made = match ensured.made {
            RowMade::Found => "found",
            RowMade::Forked => "forked",
            RowMade::Inserted(_) => "inserted",
        };
        return Ok(json!({
            "grafted": true,
            "from_id": a.from_id,
            "into_id": ensured.id,
            "requested_into_id": a.into_id,
            "key": target.key,
            "rel_path": target.rel_path,
            "row": made,
            "report": report,
        }));
    }

    let report = crate::librarian::catalog::graft::graft_rows(&mut cat, &a.from_id, &a.into_id)?;
    drop(cat);

    Ok(json!({
        "grafted": true,
        "from_id": a.from_id,
        "into_id": a.into_id,
        "report": report,
    }))
}

/// The document of the derived index a 16-hex `into_id` names when the old catalog has no row for
/// it (E6b-R25): `Some` for a document of the session's checkout, `None` otherwise (the checkout
/// has not opted in, the text is not a 16-hex id, or the index does not hold it), and the caller
/// then refuses it as an unknown `into_id`. A derived index that cannot be read is an error, never
/// `None`.
async fn rowless_destination(
    ctx: &ToolContext,
    into_id: &str,
) -> Result<Option<super::write_target::WriteTarget>> {
    use super::write_target::resolve_in;
    if !crate::librarian::identity::repo_name::is_hex16(into_id) {
        return Ok(None);
    }
    let Some(project) = super::derived_checkout(ctx)? else {
        return Ok(None);
    };
    // Read with no catalog lock held (E4a-R20); an index that cannot be read refuses.
    let fresh = super::get_derived::read_fresh(project, Ok).await?;
    match resolve_in(ctx, project, &fresh, "into_id", into_id) {
        Ok(target) => Ok(Some(target)),
        Err(e) if e.downcast_ref::<LibrarianRecoverableError>().is_some() => Ok(None),
        Err(e) => Err(e),
    }
}

/// `(rel_path, key)` of the old row whose path is `abs_path`: the path below the session's git
/// root, or its main checkout in a linked worktree, and the key that path gives; both `None` for a
/// row outside both, which is then named by its id alone. Never an absolute path (E4a-R10).
fn names_of_row(ctx: &ToolContext, abs_path: &std::path::Path) -> (Option<String>, Option<String>) {
    use crate::librarian::derived::diff::{scope_of, Scope};
    let Some(project) = ctx.current_project.as_deref() else {
        return (None, None);
    };
    let rel = abs_path.to_str().and_then(|abs_path| {
        std::iter::once(project.git_root.as_path())
            .chain(project.main_root.as_deref())
            .find_map(|root| match scope_of(root, abs_path) {
                Scope::Inside(rel) => Some(rel),
                Scope::OtherRoot | Scope::Worktree => None,
            })
    });
    let key = rel.as_deref().and_then(|rel| {
        crate::librarian::identity::key::key_of(rel)
            .ok()
            .map(|k| k.as_str().to_string())
    });
    (rel, key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::TestArtifactRowBuilder;
    use crate::librarian::catalog::events::{self, TestEventRowBuilder};
    use crate::librarian::catalog::Catalog;
    use crate::librarian::tools::TestToolContextBuilder;
    use serde_json::json;

    #[tokio::test]
    async fn graft_action_folds_and_reports() {
        let cat = Catalog::open_in_memory().unwrap();
        for (id, p) in [("from", "/wt/x.md"), ("into", "/main/x.md")] {
            let row = TestArtifactRowBuilder::new(id)
                .with_abs_path(p)
                .with_kind("tracker")
                .with_title(id)
                .build();
            crate::librarian::catalog::artifact::upsert(&cat, &row).unwrap();
        }
        events::insert(
            &cat,
            &TestEventRowBuilder::new("from", "note")
                .with_id("e1")
                .build(),
        )
        .unwrap();
        let ctx = TestToolContextBuilder::new(cat).build();

        let out = call(
            &ctx,
            json!({"from_id":"from","into_id":"into","force":true}),
        )
        .await
        .unwrap();
        assert_eq!(out["grafted"], true);
        assert_eq!(out["report"]["events_repointed"], 1);
    }

    /// The gate, asserted on the EFFECT — `from_id` must still resolve afterwards.
    ///
    /// The preview names which row disappears because the call shape does not: `from_id`
    /// and `into_id` read symmetrically, and a graft in the wrong direction folds the row
    /// you meant to keep into the one you meant to discard.
    #[tokio::test]
    async fn graft_without_force_is_a_dry_run_and_names_the_row_that_disappears() {
        let cat = Catalog::open_in_memory().unwrap();
        for (id, p) in [("from", "/wt/x.md"), ("into", "/main/x.md")] {
            let row = TestArtifactRowBuilder::new(id)
                .with_abs_path(p)
                .with_kind("tracker")
                .with_title(id)
                .build();
            crate::librarian::catalog::artifact::upsert(&cat, &row).unwrap();
        }
        let ctx = TestToolContextBuilder::new(cat).build();

        let out = call(&ctx, json!({"from_id":"from","into_id":"into"}))
            .await
            .unwrap();

        assert_eq!(out["dry_run"], true);
        assert_eq!(out["grafted"], false);
        assert_eq!(
            out["would_delete_row"]["id"], "from",
            "the preview's whole job is naming which of two symmetric ids disappears"
        );
        assert_eq!(out["would_survive"]["id"], "into");

        let cat = ctx.catalog.lock();
        assert!(
            crate::librarian::catalog::artifact::get(&cat, "from")
                .unwrap()
                .is_some(),
            "dry run must not delete the source row"
        );
    }

    #[tokio::test]
    async fn graft_action_requires_both_ids() {
        let cat = Catalog::open_in_memory().unwrap();
        let ctx = TestToolContextBuilder::new(cat).build();
        let err = call(&ctx, json!({"from_id":"a"})).await.unwrap_err();
        assert!(err.to_string().contains("into_id"));
    }

    /// Global Constraint 1, E6b-R25: on a checkout that has not opted in, a 16-hex `into_id` of a
    /// file that exists and has no row is the unknown `into_id`, dry run and force, and the graft
    /// makes no row: the catalog is byte-identical before and after.
    // mutation: drop the `derived_checkout` early return in `rowless_destination` (take the
    // session's project instead); the graft then makes the row and grafts into it.
    #[tokio::test]
    async fn a_graft_into_an_id_with_no_row_on_a_checkout_that_has_not_opted_in_makes_no_row() {
        use crate::librarian::catalog::artifact;
        use crate::librarian::derived::testkit::committed_checkout;
        use crate::librarian::tools::artifact::Artifact;
        use crate::librarian::tools::testfixture::{catalog_snapshot, id_at, indexed_row, plain};
        use crate::librarian::tools::Tool;

        const NEW: &str = "docs/new.md";
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        committed_checkout(&root, &[("docs/plan.md", "# Plan\n")]);
        std::fs::write(root.join(NEW), "# New\n").unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        artifact::upsert(&cat, &indexed_row(&root, "docs/plan.md")).unwrap();
        let ctx = TestToolContextBuilder::new(cat)
            .with_root(crate::librarian::workspace::Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_current_project(std::sync::Arc::new(plain(&root)))
            .with_derived_reads()
            .build();
        assert!(
            crate::librarian::tools::derived_checkout(&ctx)
                .unwrap()
                .is_none(),
            "precondition: the checkout has not opted in"
        );
        let (from, into) = (id_at(&root, "docs/plan.md"), id_at(&root, NEW));
        let before = catalog_snapshot(&ctx, &root);

        let (mut got, mut expected) = (Vec::new(), Vec::new());
        for force in [false, true] {
            let answer = match Artifact
                .call(
                    &ctx,
                    json!({"action": "graft", "from_id": from, "into_id": into, "force": force}),
                )
                .await
            {
                Ok(out) => format!("answered: {out}"),
                Err(e) => match e.downcast_ref::<LibrarianRecoverableError>() {
                    Some(rec) => rec.message.clone(),
                    None => format!("not recoverable: {e:#}"),
                },
            };
            got.push(format!("force={force}: {answer}"));
            let refusal = if force {
                format!("graft: unknown into_id `{into}`")
            } else {
                format!("unknown into_id `{into}`")
            };
            expected.push(format!("force={force}: {refusal}"));
        }
        got.push(format!(
            "catalog unchanged={}",
            catalog_snapshot(&ctx, &root) == before
        ));
        expected.push("catalog unchanged=true".to_string());
        assert_eq!(got, expected);
    }
}

/// The graft of a file whose path changed (E6b-R25): the new path has no row in the old catalog,
/// and the derived index holds the file. A path changes when a file is moved by hand or by `git
/// mv`; these tests move one themselves.
#[cfg(test)]
mod moved_file_tests {
    use super::*;
    use crate::librarian::catalog::artifact::{self, upsert, TestArtifactRowBuilder};
    use crate::librarian::catalog::events::{self, insert, EventRow};
    use crate::librarian::catalog::Catalog;
    use crate::librarian::ids::artifact_id_from_abs;
    use std::path::PathBuf;

    const README: &str = "---\ntitle: S\nlifetime: stream\nentry_kinds: [f]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nexit_when: it ships\n---\nThe readme body.\n";
    const ENTRY: &str = "---\nentry_kind: f\ntitle: one\nstatus: done\nstatus_since: 2026-11-17\ncreated: 2026-11-17\n---\nBody of one.\n";
    const OLD: &str = "docs/boxes/s/s/2026-11-17-one.md";
    const NEW: &str = "docs/boxes/s/s/2026-11-17-moved.md";

    fn event(id: &str, artifact_id: &str) -> EventRow {
        EventRow {
            id: id.into(),
            artifact_id: artifact_id.into(),
            kind: "note".into(),
            payload: "{}".into(),
            anchor_commit: None,
            head_commit: None,
            author: None,
            created_at: 1,
        }
    }

    /// An opted-in checkout whose old catalog holds a row and one typed event for `OLD`, with the
    /// file then moved to `NEW`, and a context that reads its derived index.
    fn moved_fixture() -> (tempfile::TempDir, PathBuf, ToolContext) {
        use crate::librarian::derived::testkit::opted_in;
        use crate::librarian::tools::testfixture::plain;
        use crate::librarian::tools::TestToolContextBuilder;
        use crate::librarian::workspace::Root;
        let (tmp, root) = opted_in(&[("docs/boxes/s/s/readme.md", README), (OLD, ENTRY)]);
        let cat = Catalog::open_in_memory().unwrap();
        let from = artifact_id_from_abs(&root.join(OLD));
        upsert(&cat, &TestArtifactRowBuilder::new(&from).build()).unwrap();
        insert(&cat, &event("01H", &from)).unwrap();
        let ctx = TestToolContextBuilder::new(cat)
            .with_root(Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_current_project(std::sync::Arc::new(plain(&root)))
            .with_derived_reads()
            .build();
        std::fs::rename(root.join(OLD), root.join(NEW)).unwrap();
        (tmp, root, ctx)
    }

    /// The `doc` tool's answer to `args` on `ctx`, as an agent's call reaches it.
    async fn doc_call(ctx: &ToolContext, args: Value) -> Result<Value> {
        let doc = crate::librarian::tools::all_tools()
            .into_iter()
            .find(|t| t.name() == "doc")
            .unwrap();
        doc.call(ctx, args).await
    }

    #[tokio::test]
    async fn graft_into_a_new_path_with_no_row_rows_it_and_carries_the_events() {
        let (_tmp, root, ctx) = moved_fixture();
        assert!(
            !crate::librarian::tools::row_upkeep::old_rows_maintained(&ctx, &root),
            "precondition: a checkout whose rows are not kept"
        );
        let from = artifact_id_from_abs(&root.join(OLD));
        let into = artifact_id_from_abs(&root.join(NEW));
        assert!(
            artifact::get(&ctx.catalog.lock(), &into).unwrap().is_none(),
            "precondition: the new path has no row"
        );

        let done = doc_call(
            &ctx,
            json!({"action": "graft", "from_id": from, "into_id": into, "force": true}),
        )
        .await
        .unwrap();

        assert_eq!(done["grafted"], json!(true), "{done}");
        assert_eq!(done["into_id"], json!(into), "{done}");
        assert_eq!(done["requested_into_id"], json!(into), "{done}");
        assert_eq!(done["rel_path"], json!(NEW), "{done}");
        assert_eq!(done["row"], json!("inserted"), "{done}");
        assert_eq!(done["report"]["events_repointed"], json!(1), "{done}");
        assert!(!done.to_string().contains(&root.display().to_string()));
        let cat = ctx.catalog.lock();
        let row = artifact::get(&cat, &into)
            .unwrap()
            .expect("the new path has its row");
        assert_eq!(row.abs_path, root.join(NEW));
        assert!(
            artifact::get(&cat, &from).unwrap().is_none(),
            "the old row is folded"
        );
        assert_eq!(
            events::latest_for_artifact(&cat, &into)
                .unwrap()
                .map(|e| e.id),
            Some("01H".to_string()),
            "the typed event moved to the new id"
        );
    }

    /// A dry run of that graft makes no row, and says which row `force=true` would make (its id,
    /// its `rel_path`, how it comes by it) and that it grafts into it.
    // mutation: call `ensure_old_row` in the dry run instead of `planned_old_row`.
    #[tokio::test]
    async fn a_graft_dry_run_into_a_path_with_no_row_creates_no_row() {
        use crate::librarian::tools::testfixture::catalog_snapshot;
        let (_tmp, root, ctx) = moved_fixture();
        let from = artifact_id_from_abs(&root.join(OLD));
        let into = artifact_id_from_abs(&root.join(NEW));
        let before = catalog_snapshot(&ctx, &root);

        let dry = doc_call(
            &ctx,
            json!({"action": "graft", "from_id": from, "into_id": into}),
        )
        .await
        .unwrap();

        assert_eq!(dry["dry_run"], json!(true), "{dry}");
        assert_eq!(dry["grafted"], json!(false), "{dry}");
        assert_eq!(dry["into_id"], json!(into), "{dry}");
        assert_eq!(dry["requested_into_id"], json!(into), "{dry}");
        assert_eq!(
            dry["would_make_row"],
            json!({"id": into, "rel_path": NEW, "made": "inserted"}),
            "{dry}"
        );
        assert_eq!(dry["would_survive"]["rel_path"], json!(NEW), "{dry}");
        assert_eq!(dry["would_delete_row"]["id"], json!(from), "{dry}");
        assert_eq!(dry["would_move"]["has_events"], json!(true), "{dry}");
        assert!(
            dry["hint"]
                .as_str()
                .unwrap()
                .contains(&format!("force=true makes the row `{into}` for `{NEW}`")),
            "{dry}"
        );
        assert_eq!(
            catalog_snapshot(&ctx, &root),
            before,
            "a dry run creates no row"
        );
    }

    /// M-4: in a linked worktree the id a derived read gives a file is the main path's hash. The
    /// graft given that id rows the worktree's own path through `ensure_old_row` and grafts into
    /// the id that returns, the worktree path's hash, and answers both: `into_id` the row it
    /// grafted into, `requested_into_id` the id it was given. No row is made at the main
    /// checkout's path.
    // mutation: graft into `a.into_id` instead of `ensured.id` (the graft then refuses "unknown
    // into_id").
    #[tokio::test]
    async fn graft_in_a_worktree_grafts_into_the_id_ensure_old_row_returns_and_answers_both() {
        use crate::librarian::tools::testfixture::derived_ctx;
        let (_tmp, main, wt, project) = crate::librarian::derived::testkit::linked_worktree(&[
            ("docs/boxes/s/s/readme.md", README),
            (OLD, ENTRY),
        ]);
        let ctx = derived_ctx(project, &[]);
        // The worktree holds a row at its own path, and an event sits under that id.
        let from = artifact_id_from_abs(&wt.join(OLD));
        {
            let cat = ctx.catalog.lock();
            upsert(
                &cat,
                &TestArtifactRowBuilder::new(&from)
                    .with_abs_path(wt.join(OLD))
                    .build(),
            )
            .unwrap();
            insert(&cat, &event("01B", &from)).unwrap();
        }
        std::fs::rename(wt.join(OLD), wt.join(NEW)).unwrap();
        let requested = artifact_id_from_abs(&main.join(NEW));

        let done = doc_call(
            &ctx,
            json!({"action": "graft", "from_id": from, "into_id": requested, "force": true}),
        )
        .await
        .unwrap();

        let grafted_into = artifact_id_from_abs(&wt.join(NEW));
        assert_ne!(grafted_into, requested, "precondition: two different ids");
        assert_eq!(done["grafted"], json!(true), "{done}");
        assert_eq!(done["into_id"], json!(grafted_into), "{done}");
        assert_eq!(done["requested_into_id"], json!(requested), "{done}");
        assert_eq!(done["rel_path"], json!(NEW), "{done}");
        let cat = ctx.catalog.lock();
        assert_eq!(
            artifact::get(&cat, &grafted_into)
                .unwrap()
                .map(|row| row.abs_path),
            Some(wt.join(NEW)),
            "the row is the worktree path's"
        );
        assert!(
            artifact::get(&cat, &requested).unwrap().is_none(),
            "no row at the main checkout's path"
        );
        assert_eq!(
            events::latest_for_artifact(&cat, &grafted_into)
                .unwrap()
                .map(|e| e.id),
            Some("01B".to_string())
        );
    }
}
