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
/// [`preflight`] runs it alone so the worktree write guard can sit behind it.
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
    // E6b-R25: with the write gate open, a 16-hex `into_id` the old catalog has no row for and the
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
/// it and the write gate is open (E6b-R25): `Some` for a document of the session's checkout,
/// `None` otherwise (the gate is closed, the text is not a 16-hex id, or the index does not hold
/// it), and the caller then refuses it as an unknown `into_id`. A derived index that cannot be
/// read is an error, never `None`.
async fn rowless_destination(
    ctx: &ToolContext,
    into_id: &str,
) -> Result<Option<super::write_target::WriteTarget>> {
    use super::write_target::{resolve_in, WriteResolution};
    if !crate::librarian::identity::repo_name::is_hex16(into_id) {
        return Ok(None);
    }
    let Some(project) = super::derived_writes_open(ctx)? else {
        return Ok(None);
    };
    // Read with no catalog lock held (E4a-R20); an index that cannot be read refuses.
    let fresh = super::get_derived::read_fresh(project, Ok).await?;
    match resolve_in(ctx, project, &fresh, "into_id", into_id) {
        Ok(WriteResolution::Derived(target)) => Ok(Some(target)),
        Ok(WriteResolution::OldArm) => Ok(None),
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

    /// Global Constraint 1, E6b-R25: with the write gate closed (a checkout that has not opted in,
    /// the rollback switch, a linked worktree with the switch), a 16-hex `into_id` of a file that
    /// exists and has no row is today's unknown `into_id`, dry run and force, and the graft makes no
    /// row: the catalog is byte-identical before and after. Every leg is run before the one
    /// assertion, so a failure shows each leg's answer.
    // mutation: drop the `derived_writes_open` early return in `rowless_destination` (take the
    // session's project instead); the switch legs then make the row and graft into it.
    #[tokio::test]
    async fn a_closed_gate_graft_into_an_id_with_no_row_makes_no_row() {
        use crate::librarian::tools::artifact::Artifact;
        use crate::librarian::tools::testfixture::{catalog_snapshot, id_at, old_arm_legs};
        use crate::librarian::tools::Tool;

        const NEW: &str = "docs/new.md";
        let (mut got, mut expected) = (Vec::new(), Vec::new());
        for leg in old_arm_legs(&[("docs/plan.md", "# Plan\n")]) {
            let session_root = leg.ctx.current_project.as_deref().unwrap().git_root.clone();
            std::fs::write(session_root.join(NEW), "# New\n").unwrap();
            let (from, into) = (id_at(&leg.root, "docs/plan.md"), id_at(&leg.root, NEW));
            let before = catalog_snapshot(&leg.ctx, &leg.root);

            for force in [false, true] {
                let answer = match Artifact
                    .call(
                        &leg.ctx,
                        json!({"action": "graft", "from_id": from, "into_id": into,
                               "force": force}),
                    )
                    .await
                {
                    Ok(out) => format!("answered: {out}"),
                    Err(e) => match e.downcast_ref::<LibrarianRecoverableError>() {
                        Some(rec) => rec.message.clone(),
                        None => format!("not recoverable: {e:#}"),
                    },
                };
                got.push(format!("{} force={force}: {answer}", leg.label));
                let refusal = if force {
                    format!("graft: unknown into_id `{into}`")
                } else {
                    format!("unknown into_id `{into}`")
                };
                expected.push(format!("{} force={force}: {refusal}", leg.label));
            }
            let unchanged = catalog_snapshot(&leg.ctx, &leg.root) == before;
            got.push(format!("{}: catalog unchanged={unchanged}", leg.label));
            expected.push(format!("{}: catalog unchanged=true", leg.label));
        }
        assert_eq!(got, expected);
    }
}
